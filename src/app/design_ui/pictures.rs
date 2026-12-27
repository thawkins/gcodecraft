//! Pictures brought into the design: asking for a file, asking what to make of it, and
//! placing the relief made of it with the mouse.

use super::viewing::units_of;
use super::*;
use crate::design::relief::{Relief, Settings, LEAST_HEIGHT, MOST_MM};
use crate::design::sketch::Vec2;
use crate::design::underlay::{Picture, Underlay};
use std::collections::VecDeque;
use std::sync::Arc;

/// Shown at the bottom of the view while a relief is being placed.
pub(super) const PLACE_HINT: &str = "Click where the picture goes · Enter puts it in the middle · Esc leaves it out · Alt leaves out the grid · drag to turn the view · scroll to zoom";

/// What to make of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Use {
    #[default]
    Relief,
    Trace,
}

/// A picture that was read, and what is chosen for it so far.
struct Asked {
    name: String,
    picture: Arc<Picture>,
    make: Use,
    settings: Settings,
    texture: Option<egui::TextureHandle>,
}

/// A relief that goes where the view is clicked next.
struct Placing {
    name: String,
    relief: Relief,
    texture: egui::TextureHandle,
}

/// The pictures that are not in the design yet.
#[derive(Default)]
pub(super) struct Pictures {
    /// Those still to be asked about, the first one now.
    asked: VecDeque<Asked>,
    placing: Option<Placing>,
}

impl Pictures {
    pub(super) fn is_placing(&self) -> bool {
        self.placing.is_some()
    }

    /// Whether the window about a picture is open.
    fn is_asking(&self) -> bool {
        self.placing.is_none() && !self.asked.is_empty()
    }

    /// Leaves out the relief that is being placed.
    pub(super) fn let_go(&mut self) {
        self.placing = None;
    }
}

/// A picture as the graphics card needs it.
pub(super) fn texture_for(picture: &Picture, ctx: &egui::Context) -> egui::TextureHandle {
    let pixels = picture.pixels();
    let size = [pixels.width() as usize, pixels.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels);
    ctx.load_texture("design picture", image, egui::TextureOptions::LINEAR)
}

impl DesignTab {
    /// Shows where the relief being placed would go, and gives that place on the sheet.
    pub(super) fn draw_placing(
        &self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
        free: bool,
    ) -> Option<Vec2> {
        let placing = self.pictures.placing.as_ref()?;
        let at = self.drawing_place(cam, rect, mouse?, free)?;
        // Near the horizon it is anywhere.
        if at.length() > f64::from(MAX_SIZE_MM) {
            return None;
        }
        let underlay = Underlay {
            picture: placing.relief.picture().clone(),
            middle: at,
            width: placing.relief.settings().x,
            opacity: 0.8,
        };
        let sheet = self.doc.design().blank_sketch();
        view::draw_underlay(painter, cam, rect, &sheet, &underlay, placing.texture.id());
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)];
        let edge = corners.map(|(across, down)| sheet.placed(underlay.placed(across, down)));
        view::draw_edge(painter, cam, rect, &edge, true);
        Some(at)
    }
}

impl GcodeCraftApp {
    /// Asks for a picture to make a relief of.
    pub(super) fn ask_picture(&mut self) {
        self.ask_file(|| {
            let path = rfd::FileDialog::new()
                .add_filter(
                    "Pictures (PNG, JPEG)",
                    &["png", "PNG", "jpg", "JPG", "jpeg", "JPEG"],
                )
                .pick_file()?;
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            Some(match Picture::read(&path) {
                Ok(picture) => dialogs::Picked::Picture(name.into(), picture),
                Err(why) => dialogs::Picked::Failed(format!("Could not use {name}: {why}")),
            })
        });
    }

    /// Opens the window that asks what to make of a picture, after those already waiting.
    pub(in crate::app) fn ask_about_picture(&mut self, name: String, picture: Picture) {
        let tab = &mut self.design;
        let refused = match (tab.is_looking_back(), tab.unread.is_some()) {
            (true, _) => Some(DesignError::LookingBack),
            (_, true) => Some(DesignError::Unread),
            _ => None,
        };
        if let Some(why) = refused {
            self.status = why.to_string();
            return;
        }
        tab.pictures.asked.push_back(Asked {
            name,
            picture: Arc::new(picture),
            make: Use::default(),
            settings: Settings::default(),
            texture: None,
        });
    }

    /// Whether the window about a picture is open, which keeps keys from what is behind it.
    pub(in crate::app) fn is_asking_about_picture(&self) -> bool {
        self.mode == Mode::Design && self.design.pictures.is_asking()
    }

    /// The window that asks what to make of a picture.
    pub(super) fn show_picture_window(&mut self, ctx: &egui::Context) {
        if !self.design.pictures.is_asking() || self.is_asking_to_save() {
            return;
        }
        let Some(mut asked) = self.design.pictures.asked.pop_front() else {
            return;
        };
        // Enter in a field only takes in the number.
        let typing = ctx.memory(|m| m.focused().is_some());
        let mut done = !typing && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("picture"))
            .frame(crate::widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading("Add a picture");
                dim(ui, &asked.name);
                ui.add_space(6.0);
                picture_choices(ui, &mut asked);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let name = match asked.make {
                        Use::Relief => "Place it",
                        Use::Trace => "Put it under a sketch",
                    };
                    let button = egui::Button::new(RichText::new(name).color(Color32::WHITE))
                        .fill(theme::ACCENT_DARK);
                    done |= ui.add(button).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel || modal.should_close() {
            return;
        }
        if done {
            self.use_picture(asked, ctx);
        } else {
            self.design.pictures.asked.push_front(asked);
        }
    }

    /// Does with a picture what was chosen for it.
    fn use_picture(&mut self, asked: Asked, ctx: &egui::Context) {
        let Asked { name, picture, .. } = asked;
        if asked.make == Use::Trace {
            self.status = match self.design.add_picture(picture) {
                None => format!("{name} lies under the sketch."),
                Some(why) => format!("Could not use {name}: {why}"),
            };
            return;
        }
        // The presentation shows nothing that can be clicked.
        if self.design.screen == Screen::Presentation {
            self.design.screen = Screen::All;
        }
        self.design.pick_tool(Tool::Move);
        self.status = format!("Click where {name} goes.");
        let texture = asked.texture;
        self.design.pictures.placing = Some(Placing {
            texture: texture.unwrap_or_else(|| texture_for(&picture, ctx)),
            relief: Relief::of(picture, asked.settings),
            name,
        });
    }

    /// Puts the relief being placed here on the sheet.
    pub(super) fn place_picture(&mut self, at: Vec2) {
        if let Some(placing) = self.design.pictures.placing.take() {
            self.add_relief(placing.name, placing.relief, at);
        }
    }

    /// Enter puts the relief being placed in the middle, and Escape leaves it out. Whether
    /// one of them was pressed.
    pub(in crate::app) fn take_placing_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.design.pictures.is_placing() {
            return false;
        }
        // Taken, or it would also answer the window about the next picture.
        let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if pressed(egui::Key::Escape) {
            self.design.pictures.let_go();
            self.status = "The picture was left out.".into();
        } else if pressed(egui::Key::Enter) {
            self.place_picture(Vec2::default());
        } else {
            return false;
        }
        true
    }
}

/// The picture, what to make of it, and the sizes of a relief.
fn picture_choices(ui: &mut Ui, asked: &mut Asked) {
    const HIGHEST: f32 = 200.0;
    let picture = &asked.picture;
    let texture = asked
        .texture
        .get_or_insert_with(|| texture_for(picture, ui.ctx()));
    let room = egui::vec2(ui.available_width(), HIGHEST);
    ui.vertical_centered(|ui| ui.add(egui::Image::new(&*texture).max_size(room)));
    ui.add_space(8.0);
    ui.radio_value(&mut asked.make, Use::Relief, "Make a relief")
        .on_hover_text("A solid to print, as high as the picture is dark");
    ui.radio_value(&mut asked.make, Use::Trace, "Trace in a sketch")
        .on_hover_text("The picture lies under a sketch, to draw over or to trace");
    if asked.make == Use::Trace {
        return;
    }
    let new = &mut asked.settings;
    ui.add_space(6.0);
    settings_grid(ui, "new_relief", |ui| {
        ui.label("Width");
        length_value(ui, &mut new.x, 0.5, 2, 1.0..=MOST_MM);
        ui.end_row();
        ui.label("Depth");
        let form = f64::from(picture.pixels().height()) / f64::from(picture.pixels().width());
        dim(ui, &units_of(ui.ctx()).text((new.x * form) as f32, 2));
        ui.end_row();
        ui.label("Minimum height");
        length_value(ui, &mut new.low, 0.05, 2, LEAST_HEIGHT..=MOST_MM)
            .on_hover_text("Where the picture is lightest");
        ui.end_row();
        ui.label("Maximum height");
        length_value(ui, &mut new.high, 0.05, 2, new.low..=MOST_MM)
            .on_hover_text("Where the picture is darkest");
        ui.end_row();
    });
    dim(
        ui,
        "Resolution, dithering and inverting are on the Properties card afterwards.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::relief::tests::picture;

    const SIZE: egui::Vec2 = egui::vec2(1000.0, 800.0);

    /// The app with its Design view, a mouse and keys.
    struct Page {
        ctx: egui::Context,
        app: GcodeCraftApp,
        texts: Vec<(String, egui::Pos2)>,
    }

    fn take_texts(shape: &egui::Shape, texts: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(text) => {
                let middle = text.visual_bounding_rect().center();
                texts.push((text.galley.text().into(), middle));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| take_texts(s, texts)),
            _ => {}
        }
    }

    impl Page {
        fn new() -> Self {
            let mut app = GcodeCraftApp::for_tests();
            app.mode = Mode::Design;
            let ctx = egui::Context::default();
            let texts = Vec::new();
            Self { ctx, app, texts }
        }

        /// With the window about a picture, twice as wide as deep, open.
        fn asking() -> Self {
            let mut page = Self::new();
            page.ask("Slope");
            page.rest();
            page
        }

        fn ask(&mut self, name: &str) {
            let slope = picture(40, 20, |x, _| (x * 6) as u8);
            self.app.ask_about_picture(name.into(), slope);
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut drawn = self.ctx.run_ui(input, |ui| {
                app.handle_keys_and_drops(&ui.ctx().clone());
                app.design_viewport(ui);
            });
            drawn.textures_delta.clear();
            self.texts.clear();
            for clipped in &drawn.shapes {
                take_texts(&clipped.shape, &mut self.texts);
            }
        }

        fn rest(&mut self) {
            (0..3).for_each(|_| self.frame(Vec::new()));
        }

        fn place_of(&self, text: &str) -> Option<egui::Pos2> {
            self.texts.iter().find(|(t, _)| t == text).map(|t| t.1)
        }

        fn click_at(&mut self, pos: egui::Pos2) {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.rest();
        }

        fn click(&mut self, text: &str) {
            let at = self.place_of(text);
            self.click_at(at.unwrap_or_else(|| panic!("no {text}")));
        }

        fn key(&mut self, key: egui::Key) {
            for pressed in [true, false] {
                self.frame(vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.rest();
        }

        fn is_open(&self) -> bool {
            self.place_of("Add a picture").is_some()
        }

        fn bodies(&self) -> &[Body] {
            &self.app.design.doc.design().bodies
        }
    }

    /// Where the middle of its foot is, seen from above.
    fn foot(body: &Body) -> (f32, f32) {
        let bounds = body.bounds();
        assert!(bounds.min.z.abs() < 1e-3, "not on the plate");
        (body.position.x, body.position.y)
    }

    #[test]
    fn test_a_relief_stands_where_the_view_is_clicked() {
        let mut page = Page::asking();
        assert!(page.is_open());
        page.click("Place it");
        assert!(!page.is_open() && page.app.design.pictures.is_placing());
        assert!(page.bodies().is_empty());
        let hint = |(t, _): &(String, _)| t.contains("Click where the picture");
        assert!(page.texts.iter().any(hint), "no hint");
        let on_plate = Vec3::new(30.0, -40.0, 0.0);
        let view = view3d::View::new(&page.app.camera, page.app.design.view_rect);
        let (at, _) = view.project(on_plate).expect("in sight");
        page.click_at(at);
        let (x, y) = foot(&page.bodies()[0]);
        // To the grid's nearest line.
        assert!((x - 30.0).abs() < 1.0 && (y + 40.0).abs() < 1.0, "{x}, {y}");
        assert!(!page.app.design.pictures.is_placing());
        assert_eq!(page.app.status, "Slope is a relief now.");
        assert_eq!(page.app.design.selection.ids().len(), 1);
        page.app.design.undo();
        assert!(page.bodies().is_empty(), "one step");
    }

    #[test]
    fn test_enter_puts_it_in_the_middle_and_escape_leaves_it_out() {
        let mut page = Page::asking();
        page.key(egui::Key::Enter);
        assert!(page.app.design.pictures.is_placing() && page.bodies().is_empty());
        page.key(egui::Key::Enter);
        assert_eq!(foot(&page.bodies()[0]), (0.0, 0.0));

        let mut page = Page::asking();
        page.key(egui::Key::Escape);
        assert!(!page.is_open() && !page.app.design.pictures.is_placing());
        page.ask("Again");
        page.rest();
        page.click("Place it");
        page.key(egui::Key::Escape);
        assert!(!page.app.design.pictures.is_placing() && page.bodies().is_empty());
        assert!(!page.app.design.can_undo());
    }

    #[test]
    fn test_each_picture_is_asked_about_after_the_last_is_placed() {
        let mut page = Page::asking();
        page.ask("Second");
        page.click("Place it");
        assert!(!page.is_open());
        page.key(egui::Key::Enter);
        assert!(page.is_open() && page.place_of("Second").is_some());
        page.click("Cancel");
        assert!(!page.is_open());
        assert_eq!(page.bodies().len(), 1);
    }

    #[test]
    fn test_a_picture_can_be_traced_instead() {
        let mut page = Page::asking();
        page.click("Trace in a sketch");
        page.click("Put it under a sketch");
        assert_eq!(page.app.status, "Slope lies under the sketch.");
        assert!(page.app.design.tool == Tool::Sketch && page.bodies().is_empty());
        assert!(page.app.design.doc.design().sketches[0].underlay.is_some());
    }

    #[test]
    fn test_another_tool_leaves_it_out() {
        let mut page = Page::asking();
        page.click("Place it");
        page.app.design.pick_tool(Tool::Draw);
        assert!(!page.app.design.pictures.is_placing());
    }

    #[test]
    fn test_it_goes_on_the_workplane() {
        let mut page = Page::asking();
        let plane = Workplane::facing(Vec3::new(0.0, 0.0, 50.0), Vec3::new(0.0, -1.0, 0.0));
        page.app.design.change(|d| d.workplane = Some(plane));
        page.app.design.settle();
        page.click("Place it");
        let sheet = page.app.design.doc.design().blank_sketch();
        page.app.place_picture(Vec2::new(10.0, 20.0));
        let bounds = page.bodies()[0].bounds();
        let middle = (bounds.min + bounds.max) * 0.5;
        let on_sheet = sheet.on_sheet(middle);
        assert!((on_sheet - Vec2::new(10.0, 20.0)).length() < 1e-3);
        // It touches the plane and stands out from it.
        assert!(bounds.max.y.abs() < 1e-3 && bounds.min.y < -1.0);
    }

    #[test]
    fn test_a_dropped_picture_is_asked_about_unless_a_sketch_is_open() {
        let name = format!("gcodecraft-picture-{}.png", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, picture(8, 8, |_, _| 0).png()).expect("written");
        for sketching in [false, true] {
            let mut page = Page::new();
            if sketching {
                page.app.design.pick_tool(Tool::Sketch);
            }
            page.app.load_paths(std::slice::from_ref(&path));
            let start = std::time::Instant::now();
            while page.app.file_dialog.is_some() {
                page.app.poll_file_dialog();
                assert!(start.elapsed().as_secs() < 20, "still reading");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            page.rest();
            assert_eq!(page.is_open(), !sketching);
            let sketches = &page.app.design.doc.design().sketches;
            assert_eq!(sketches.len(), usize::from(sketching));
        }
        std::fs::remove_file(&path).expect("deleted");
    }
}
