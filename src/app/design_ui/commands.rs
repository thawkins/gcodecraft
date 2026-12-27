//! Everything the Design page can do, by name: for the command search (Ctrl+K), the keys
//! and the favourites bar.

use super::edges::Treat;
use super::viewing::Screen;
use super::*;
use crate::design::cut::Keep;
use crate::design::drawing::Pen;
use crate::design::parts::{Sort, SORTS};
use crate::design::place::Part;
use crate::design::shortcut::Shortcut;
use crate::design::sketch::Vec2;
use crate::design::snap::Axis;
use crate::design::units::Units;
use eframe::egui::Key;

/// How much larger the zoom keys make things.
const ZOOM_STEP: f32 = 1.2;

/// Something to do on the Design page.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Command {
    Search,
    Shape(Primitive),
    Part(&'static Sort),
    /// A shape the person saved, by its name.
    Own(String),
    Tool(Tool),
    Treat(Treat),
    Pen(Pen),
    Group(GroupOp),
    Punch,
    Bundle,
    Ungroup,
    Merge,
    MakeExact,
    Mirror(usize),
    /// Of what is selected, seen from above.
    OutlineToSketch,
    ToRectangle,
    Split,
    Mold,
    /// To the left by so many degrees, or to the right when below 0.
    Turn(i16),
    /// With the shape that was selected first.
    Align(Axis, Part),
    Cut,
    Copy,
    /// Beside where the shapes were.
    Paste,
    Duplicate,
    Delete,
    Hole,
    SaveShape,
    /// Asks for a picture to make a relief of.
    Relief,
    Export(io::Format),
    ExportFlat(FlatFormat),
    /// As a PDF, or else as an SVG file.
    ExportDrawing(bool),
    Send,
    SendAll,
    Slice,
    Undo,
    Redo,
    LookBack,
    Units(Units),
    LessDetail,
    MoreDetail,
    /// Shows all of what is selected, or else of all shapes.
    Fit,
    ZoomIn,
    ZoomOut,
    Screen(Screen),
}

impl Command {
    /// The turns, all about the middle of what is selected.
    pub(super) const TURNS: [Self; 5] = [
        Self::Turn(45),
        Self::Turn(-45),
        Self::Turn(90),
        Self::Turn(-90),
        Self::Turn(180),
    ];

    /// All of them, with the person's own shapes.
    fn all(own: &[String]) -> Vec<Self> {
        let mut all = vec![Self::Search];
        all.extend(Primitive::DEFAULTS.map(Self::Shape));
        all.push(Self::Relief);
        all.extend(SORTS.iter().copied().map(Self::Part));
        all.extend(own.iter().cloned().map(Self::Own));
        all.extend(tools::TOOLS.map(Self::Tool));
        all.extend(Treat::ALL.map(Self::Treat));
        all.extend(Pen::ALL.map(Self::Pen));
        let groups = [
            GroupOp::Join,
            GroupOp::Intersect,
            GroupOp::Hull,
            GroupOp::Adapter,
        ];
        all.extend(groups.map(Self::Group));
        all.extend([
            Self::Punch,
            Self::Bundle,
            Self::Ungroup,
            Self::Merge,
            Self::MakeExact,
        ]);
        all.extend([0, 1, 2].map(Self::Mirror));
        all.extend(Self::TURNS);
        for axis in [Axis::X, Axis::Y] {
            all.extend([Part::Low, Part::Middle, Part::High].map(|p| Self::Align(axis, p)));
        }
        all.extend([
            Self::OutlineToSketch,
            Self::ToRectangle,
            Self::Split,
            Self::Mold,
            Self::Cut,
            Self::Copy,
            Self::Paste,
            Self::Duplicate,
            Self::Delete,
            Self::Hole,
            Self::SaveShape,
        ]);
        all.extend(io::Format::ALL.map(Self::Export));
        all.extend(FlatFormat::ALL.map(Self::ExportFlat));
        all.extend([true, false].map(Self::ExportDrawing));
        all.extend([
            Self::Send,
            Self::SendAll,
            Self::Slice,
            Self::Undo,
            Self::Redo,
            Self::LookBack,
        ]);
        all.extend(Units::ALL.map(Self::Units));
        all.extend([
            Self::LessDetail,
            Self::MoreDetail,
            Self::Fit,
            Self::ZoomIn,
            Self::ZoomOut,
            Self::Screen(Screen::Focus),
            Self::Screen(Screen::Presentation),
        ]);
        all
    }

    /// What it is called; no two have the same name.
    pub(super) fn name(&self) -> String {
        let name = match self {
            Self::Search => "Find a command",
            Self::Shape(shape) => shape.label(),
            Self::Part(sort) => sort.label,
            Self::Own(name) => return format!("My {name}"),
            Self::Tool(tool) => return format!("{} tool", tool.label()),
            Self::Treat(treat) => treat.label(),
            Self::Pen(pen) => return format!("Sketch: {}", pen.label().to_lowercase()),
            Self::Group(op) => match op {
                GroupOp::Join => "Group",
                GroupOp::Intersect => "Intersect",
                GroupOp::Hull => "Hull",
                GroupOp::Adapter => "Adapter",
                GroupOp::Array(_) => "Repeat",
                GroupOp::Simplify(_) => "Simplify",
                GroupOp::Offset(_) => "Offset",
                GroupOp::Stretch(_) => "Stretch",
            },
            Self::Punch => "Punch",
            Self::Bundle => "Bundle",
            Self::Ungroup => "Ungroup",
            Self::Merge => "Merge",
            Self::MakeExact => "Make exact",
            Self::Mirror(0) => "Mirror left to right",
            Self::Mirror(1) => "Mirror front to back",
            Self::Mirror(_) => "Mirror top to bottom",
            Self::OutlineToSketch => "Outline to sketch",
            Self::ToRectangle => "To rectangle",
            Self::Split => "Split",
            Self::Mold => "Mold",
            Self::Turn(180) => "Turn 180\u{b0}",
            Self::Turn(by) => {
                let side = if *by > 0 { "left" } else { "right" };
                return format!("Turn {}\u{b0} {side}", by.abs());
            }
            Self::Align(axis, part) => match (axis, part) {
                (Axis::X, Part::Low) => "Align left",
                (Axis::X, Part::Middle) => "Align middles left to right",
                (Axis::X, Part::High) => "Align right",
                (Axis::Y, Part::Low) => "Align front",
                (Axis::Y, Part::Middle) => "Align middles front to back",
                (Axis::Y, Part::High) => "Align back",
                (Axis::Z, Part::Low) => "Align bottom",
                (Axis::Z, Part::Middle) => "Align middles bottom to top",
                (Axis::Z, Part::High) => "Align top",
            },
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::Duplicate => "Duplicate",
            Self::Delete => "Delete",
            Self::Hole => "Hole or solid",
            Self::SaveShape => "Save as my shape",
            Self::Relief => "Relief from a picture",
            Self::Export(format) => return format!("Export {}", format.label()),
            Self::ExportFlat(format) => {
                return format!("Export {}", format.label().to_lowercase());
            }
            Self::ExportDrawing(true) => "Export drawing PDF",
            Self::ExportDrawing(false) => "Export drawing SVG",
            Self::Send => "Send to Prepare",
            Self::SendAll => "Send all plates to Prepare",
            Self::Slice => "Slice plate",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::LookBack => "Look back",
            Self::Units(units) => return format!("Lengths in {}", units.label().to_lowercase()),
            Self::LessDetail => "Show less detail",
            Self::MoreDetail => "Show more detail",
            Self::Fit => "Fit to shapes",
            Self::ZoomIn => "Zoom in",
            Self::ZoomOut => "Zoom out",
            Self::Screen(Screen::All) => "All panels",
            Self::Screen(Screen::Focus) => "Focus",
            Self::Screen(Screen::Presentation) => "Presentation",
        };
        name.into()
    }

    /// Other words that find it.
    fn also(&self) -> &'static str {
        match self {
            Self::Search => "search palette",
            Self::Shape(_) => "add shape",
            Self::Part(_) => "add part",
            Self::Own(_) => "add own custom shape",
            Self::Treat(Treat::Fillet) => "round edges",
            Self::Treat(Treat::Chamfer) => "bevel edges",
            Self::Treat(Treat::Hollow) => "shell",
            Self::Treat(Treat::Delete) => "fill",
            Self::Group(GroupOp::Join) => "union join combine cut",
            Self::Merge => "bake",
            Self::OutlineToSketch => "convert path shadow from above",
            Self::ToRectangle => "convert box around",
            Self::Turn(_) => "rotate degrees",
            Self::Align(..) => "line up centre",
            Self::Cut | Self::Copy | Self::Paste => "clipboard",
            Self::Duplicate => "copy",
            Self::Delete => "remove",
            Self::Hole => "cut",
            Self::SaveShape => "library custom",
            Self::Relief => "image photo height map lithophane",
            Self::LookBack => "history earlier states",
            Self::LessDetail | Self::MoreDetail => "hide aids grid notes",
            Self::Fit => "zoom all selection view",
            Self::ZoomIn => "closer view",
            Self::ZoomOut => "further view",
            Self::Screen(_) => "hide panels view",
            Self::Units(_) => "units",
            Self::Tool(_)
            | Self::Pen(_)
            | Self::Group(_)
            | Self::Punch
            | Self::Bundle
            | Self::Ungroup
            | Self::MakeExact
            | Self::Mirror(_)
            | Self::Split
            | Self::Mold
            | Self::Export(_)
            | Self::ExportFlat(_)
            | Self::ExportDrawing(_)
            | Self::Send
            | Self::SendAll
            | Self::Slice
            | Self::Undo
            | Self::Redo => "",
        }
    }

    /// Its keys unless the person changed them.
    fn usual_keys(&self) -> Option<Shortcut> {
        Some(match self {
            Self::Search => Shortcut::ctrl(Key::K),
            Self::Tool(tool) => Shortcut::key(Key::from_name(tool.key())?),
            Self::Group(GroupOp::Join) => Shortcut::key(Key::G),
            Self::Bundle => Shortcut::ctrl(Key::G),
            Self::Ungroup => Shortcut::ctrl_shift(Key::G),
            Self::Align(Axis::X, Part::Low) => Shortcut::alt(Key::L),
            Self::Align(Axis::X, Part::Middle) => Shortcut::alt(Key::C),
            Self::Align(Axis::X, Part::High) => Shortcut::alt(Key::R),
            Self::Align(Axis::Y, Part::Low) => Shortcut::alt(Key::O),
            Self::Align(Axis::Y, Part::Middle) => Shortcut::alt(Key::V),
            Self::Align(Axis::Y, Part::High) => Shortcut::alt(Key::T),
            Self::Cut => Shortcut::ctrl(Key::X),
            Self::Copy => Shortcut::ctrl(Key::C),
            Self::Paste => Shortcut::ctrl(Key::V),
            Self::Duplicate => Shortcut::ctrl(Key::D),
            Self::Delete => Shortcut::key(Key::Delete),
            Self::Hole => Shortcut::key(Key::H),
            Self::Undo => Shortcut::ctrl(Key::Z),
            Self::Redo => Shortcut::ctrl(Key::Y),
            Self::LookBack => Shortcut::ctrl(Key::H),
            Self::LessDetail => Shortcut::key(Key::OpenBracket),
            Self::MoreDetail => Shortcut::key(Key::CloseBracket),
            Self::ZoomIn => Shortcut::key(Key::Plus),
            Self::ZoomOut => Shortcut::key(Key::Minus),
            Self::Screen(Screen::Focus) => Shortcut::key(Key::F11),
            Self::Screen(Screen::Presentation) => Shortcut::key(Key::F5),
            _ => return None,
        })
    }

    /// Whether its keys are the whole program's, which can't be changed here.
    fn has_fixed_keys(&self) -> bool {
        matches!(self, Self::Undo | Self::Redo)
    }
}

/// The commands that a search finds, the best ones first. Every word must be in the name
/// or in the other words for it.
fn found(commands: Vec<Command>, text: &str) -> Vec<Command> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let rank = |command: &Command| {
        let name = command.name().to_lowercase();
        let all = format!("{name} {}", command.also());
        if !words.iter().all(|w| all.contains(w.as_str())) {
            return None;
        }
        let first = words.first().map_or("", String::as_str);
        Some(if name == words.join(" ") {
            0
        } else if name.starts_with(first) {
            1
        } else if name.split_whitespace().any(|w| w.starts_with(first)) {
            2
        } else if name.contains(first) {
            3
        } else {
            4
        })
    };
    let ranked = commands.into_iter().filter_map(|c| Some((rank(&c)?, c)));
    let mut ranked: Vec<(u8, Command)> = ranked.collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, command)| command).collect()
}

/// The command search while it is open.
#[derive(Debug, Default)]
pub(super) struct Finder {
    text: String,
    /// Which line Enter runs.
    at: usize,
    /// The command whose new keys are waited for.
    rebinding: Option<Command>,
}

impl DesignTab {
    /// Whether the command search is open.
    pub(in crate::app) fn is_searching(&self) -> bool {
        self.finder.is_some()
    }
}

/// What was clicked on a line of the search.
enum Clicked {
    Run,
    Star,
    Keys,
}

impl GcodeCraftApp {
    fn commands(&self) -> Vec<Command> {
        Command::all(self.own_shapes.names())
    }

    /// The keys that run a command now.
    pub(super) fn keys_of(&self, command: &Command) -> Option<Shortcut> {
        let chosen = &self.design_settings.shortcuts;
        chosen.get(&command.name()).copied().unwrap_or_else(|| {
            // Unless the person gave them to another command that is still there.
            let taken = |k: &Shortcut| {
                let by = |c: &Command| chosen.get(&c.name()) == Some(&Some(*k));
                chosen.values().any(|c| *c == Some(*k)) && self.commands().iter().any(by)
            };
            command.usual_keys().filter(|k| !taken(k))
        })
    }

    /// Gives a command other keys, or none. A command that had them loses them.
    fn set_keys(&mut self, command: &Command, keys: Option<Shortcut>) {
        let taken = keys.is_some().then(|| {
            let mut others = self.commands().into_iter();
            others.find(|c| c != command && self.keys_of(c) == keys)
        });
        let changed = &mut self.design_settings.shortcuts;
        for (command, keys) in [(taken.flatten(), None), (Some(command.clone()), keys)] {
            let Some(command) = command else { continue };
            if keys == command.usual_keys() {
                changed.remove(&command.name());
            } else {
                changed.insert(command.name(), keys);
            }
        }
        self.save_design_settings();
    }

    /// Runs the command whose keys were pressed, if any.
    pub(in crate::app) fn run_design_keys(&mut self, ctx: &egui::Context) {
        let Some(pressed) = ctx.input(Shortcut::pressed) else {
            return;
        };
        // It is part of the size being typed.
        if pressed == Shortcut::key(Key::Minus) && self.design.takes_sizes() {
            return;
        }
        let mut commands = self.commands().into_iter();
        let command = commands.find(|c| self.keys_of(c) == Some(pressed));
        // Undo and redo are the whole program's.
        if let Some(command) = command.filter(|c| !c.has_fixed_keys()) {
            self.run_command(&command);
        }
    }

    /// Why a command can't do anything now, if it can't.
    pub(super) fn why_not(&self, command: &Command) -> Option<&'static str> {
        const SELECT: &str = "Select a shape first.";
        const SELECT_TWO: &str = "Select two or more shapes first.";
        const LOCKED: &str = "What is selected is locked.";
        let tab = &self.design;
        let selected = tab.selection.ids().len();
        let looks = matches!(
            command,
            Command::Search
                | Command::LookBack
                | Command::Units(_)
                | Command::LessDetail
                | Command::MoreDetail
                | Command::Fit
                | Command::ZoomIn
                | Command::ZoomOut
                | Command::Screen(_)
                | Command::Export(_)
                | Command::ExportFlat(_)
                | Command::ExportDrawing(_)
        );
        let sends = matches!(command, Command::Send | Command::SendAll | Command::Slice);
        if tab.unread().is_some() && !looks && !sends {
            return Some("Start a new design first: this one could not be read.");
        }
        if tab.is_looking_back() {
            return (!looks).then_some("Go back to the latest state first.");
        }
        let (least, why) = match command {
            Command::Cut | Command::Copy | Command::Paste if tab.tool == Tool::Sketch => {
                return Some("This works on shapes. Pick another tool first.");
            }
            Command::Paste if self.design_clipboard.is_empty() => {
                return Some("Cut or copy a shape first.");
            }
            Command::Group(_) | Command::Punch | Command::Bundle | Command::Align(..) => {
                (2, SELECT_TWO)
            }
            Command::Delete if tab.tool == Tool::Sketch => (0, SELECT),
            Command::Ungroup
            | Command::Merge
            | Command::MakeExact
            | Command::OutlineToSketch
            | Command::ToRectangle
            | Command::Mirror(_)
            | Command::Split
            | Command::Mold
            | Command::Turn(_)
            | Command::Cut
            | Command::Copy
            | Command::Duplicate
            | Command::Delete
            | Command::Hole
            | Command::SaveShape => (1, SELECT),
            Command::Undo if !tab.can_undo() => return Some("There is nothing to undo."),
            Command::Redo if !tab.can_redo() => return Some("There is nothing to redo."),
            _ => return None,
        };
        // These change no shape that is locked.
        let copies = matches!(
            command,
            Command::Copy
                | Command::Duplicate
                | Command::SaveShape
                | Command::OutlineToSketch
                | Command::Align(..)
        );
        let is_locked = |id: &BodyId| tab.doc.design().body(*id).is_some_and(|b| b.locked);
        // The first one stays where it is anyway.
        let mut aligned = tab.selection.ids().iter().skip(1);
        let stuck = matches!(command, Command::Align(..)) && aligned.all(is_locked);
        if selected < least {
            Some(why)
        } else if stuck || least > 0 && !copies && !tab.all_selected(|b| !b.locked) {
            Some(LOCKED)
        } else {
            None
        }
    }

    /// Does what a command says, or says in the status bar why it can't.
    pub(super) fn run_command(&mut self, command: &Command) {
        if let Some(why) = self.why_not(command) {
            self.status = why.into();
            return;
        }
        let tab = &mut self.design;
        let mut why = None;
        match command {
            Command::Search => tab.finder = Some(Finder::default()),
            Command::Shape(shape) => self.add_shape(*shape),
            Command::Part(sort) => why = tab.add_part(sort).err(),
            Command::Own(name) => self.add_own_shape(name),
            Command::Tool(tool) => tab.pick_tool(*tool),
            Command::Treat(treat) => why = tab.treat(*treat),
            Command::Pen(pen) => tab.pick_pen(*pen),
            Command::Group(op) => tab.group_selected(*op),
            Command::Punch => tab.punch_selected(),
            Command::Bundle => tab.bundle_selected(),
            Command::Ungroup => tab.ungroup_selected(),
            Command::Merge => tab.merge_selected(),
            Command::MakeExact => tab.make_exact(),
            Command::Mirror(axis) => tab.mirror_selected(*axis),
            Command::OutlineToSketch => why = tab.outline_selected(),
            Command::ToRectangle => why = tab.selected_to_rectangle(),
            Command::Split => tab.split_selected(Keep::Both),
            Command::Mold => tab.mold_selected(),
            Command::Turn(degrees) => tab.turn_selected(f32::from(*degrees)),
            Command::Align(axis, part) => tab.align_selected(*axis, *part),
            Command::Cut => {
                self.copy_shapes();
                self.design.remove_selected();
            }
            Command::Copy => self.copy_shapes(),
            Command::Paste => self.paste_shapes(None),
            Command::Duplicate => tab.duplicate_selected(),
            Command::Delete => tab.delete_selected(),
            Command::Hole => tab.toggle_hole(),
            Command::SaveShape => self.save_own_shape(),
            Command::Relief => self.ask_picture(),
            Command::Export(format) => self.export_design(*format),
            Command::ExportFlat(format) => self.export_flat(*format),
            Command::ExportDrawing(pdf) => self.export_drawing(*pdf),
            Command::Send => drop(self.send_design(false)),
            Command::SendAll => drop(self.send_design(true)),
            Command::Slice => self.slice_design(),
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::LookBack if tab.is_looking_back() => tab.stop_looking(),
            Command::LookBack => why = tab.look_back(),
            Command::Units(units) => {
                self.design_settings.units = *units;
                self.save_design_settings();
            }
            Command::LessDetail => self.change_detail(-1),
            Command::MoreDetail => self.change_detail(1),
            Command::Fit => self.fit_view(),
            Command::ZoomIn => self.camera.zoom_by(ZOOM_STEP),
            Command::ZoomOut => self.camera.zoom_by(1.0 / ZOOM_STEP),
            Command::Screen(screen) if tab.screen == *screen => tab.screen = Screen::All,
            Command::Screen(screen) => tab.screen = *screen,
        }
        if let Some(why) = why {
            self.status = why;
        }
    }

    /// Keeps copies of what is selected, to paste.
    fn copy_shapes(&mut self) {
        let design = self.design.doc.design();
        self.design_clipboard = design.copy(self.design.selection.ids());
        // The system only passes Ctrl+V on when it has a text to paste.
        self.egui_ctx.copy_text(self.design_clipboard.names());
    }

    /// Adds what was cut or copied, around a place or else beside where it was.
    pub(super) fn paste_shapes(&mut self, place: Option<Vec3>) {
        let middle = place.map(|p| Vec2::new(p.x.into(), p.y.into()));
        match self.design.paste(&self.design_clipboard, middle) {
            Ok(()) => {}
            Err(why) => self.status = why.to_string(),
        }
    }

    /// What the Edit menu has besides undo and redo.
    pub(in crate::app) fn design_edit_entries(&mut self, ui: &mut Ui) {
        ui.separator();
        for command in [
            Command::LookBack,
            Command::Search,
            Command::Screen(Screen::Focus),
            Command::Screen(Screen::Presentation),
        ] {
            let keys = self.keys_of(&command).map(|k| k.to_string());
            let button = egui::Button::new(command.name()).right_text(keys.unwrap_or_default());
            if ui.add(button).clicked() {
                self.run_command(&command);
                ui.close();
            }
        }
    }

    /// The favourites, beside the menus of the top bar.
    pub(in crate::app) fn favourites_bar(&mut self, ui: &mut Ui) {
        let favourites = &self.design_settings.favourites;
        if favourites.is_empty() {
            return;
        }
        let mut commands = self.commands();
        commands.retain(|c| favourites.contains(&c.name()));
        let mut run = None;
        egui::ScrollArea::horizontal()
            .id_salt("favourites")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    for command in &commands {
                        if ui.small_button(command.name()).clicked() {
                            run = Some(command.clone());
                        }
                    }
                });
            });
        if let Some(command) = run {
            self.run_command(&command);
        }
    }

    /// The command search, while it is open.
    pub(super) fn show_finder(&mut self, ctx: &egui::Context) {
        let Some(mut finder) = self.design.finder.take() else {
            return;
        };
        if let Some(command) = finder.rebinding.clone() {
            self.take_new_keys(ctx, &mut finder, &command);
        }
        let waiting = finder.rebinding.is_some();
        let step = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let (mut enter, mut close) = (false, false);
        if !waiting {
            close = step(Key::Escape);
            enter = step(Key::Enter);
            if step(Key::ArrowDown) {
                finder.at += 1;
            }
            if step(Key::ArrowUp) {
                finder.at = finder.at.saturating_sub(1);
            }
        }
        let mut lines = found(self.commands(), &finder.text);
        let starred = |c: &Command| self.design_settings.favourites.contains(&c.name());
        if finder.text.trim().is_empty() {
            lines.sort_by_key(|c| !starred(c));
        }
        finder.at = finder.at.min(lines.len().saturating_sub(1));
        let mut clicked = None;
        let window = egui::Window::new("Commands")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 60.0])
            .frame(crate::widgets::dialog_frame(ctx));
        let shown = window.show(ctx, |ui| {
            ui.set_width(460.0);
            let field = egui::TextEdit::singleline(&mut finder.text)
                .hint_text("Find a tool, shape or command")
                .desired_width(f32::INFINITY);
            let field = ui.add_enabled(!waiting, field);
            if field.changed() {
                finder.at = 0;
            }
            if !waiting {
                field.request_focus();
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if lines.is_empty() {
                        dim(ui, "Nothing has that name.");
                    }
                    for (i, command) in lines.iter().enumerate() {
                        let keys = match finder.rebinding.as_ref() == Some(command) {
                            true => "Press keys…".to_string(),
                            false => self.keys_of(command).map_or("–".into(), |k| k.to_string()),
                        };
                        let line = Line {
                            command,
                            keys,
                            starred: starred(command),
                            current: i == finder.at,
                            why_not: self.why_not(command),
                        };
                        if let Some(what) = line.show(ui) {
                            clicked = Some((what, command.clone()));
                        }
                    }
                });
            dim(
                ui,
                "Enter runs it · the star puts it beside the menus · click its keys to change them",
            );
        });
        let outside = shown.is_some_and(|w| w.response.clicked_elsewhere());
        let run = match clicked {
            Some((Clicked::Run, command)) => Some(command),
            Some((Clicked::Star, command)) => {
                let name = command.name();
                let favourites = &mut self.design_settings.favourites;
                match favourites.iter().position(|f| *f == name) {
                    Some(i) => drop(favourites.remove(i)),
                    None => favourites.push(name),
                }
                self.save_design_settings();
                None
            }
            Some((Clicked::Keys, command)) => {
                if command.has_fixed_keys() {
                    self.status = "The program uses those keys itself.".into();
                } else {
                    finder.rebinding = Some(command);
                }
                None
            }
            None => lines.get(finder.at).filter(|_| enter).cloned(),
        };
        if let Some(command) = run {
            // The search is closed before it runs, as it may be the search itself.
            return self.run_command(&command);
        }
        if !close && !outside {
            self.design.finder = Some(finder);
        }
    }

    /// Takes the keys pressed for the command that waits for new ones.
    fn take_new_keys(&mut self, ctx: &egui::Context, finder: &mut Finder, command: &Command) {
        let Some(keys) = ctx.input(Shortcut::pressed) else {
            return;
        };
        finder.rebinding = None;
        let plain = keys == Shortcut::key(keys.key);
        match keys.key {
            Key::Escape => {}
            Key::Backspace if plain => self.set_keys(command, None),
            _ => match keys.taken() {
                Some(why) => self.status = why.into(),
                None => self.set_keys(command, Some(keys)),
            },
        }
        // The key must not do anything else as well.
        ctx.input_mut(|i| i.events.clear());
    }
}

/// One line of the search.
struct Line<'a> {
    command: &'a Command,
    keys: String,
    starred: bool,
    /// Whether Enter runs it.
    current: bool,
    why_not: Option<&'static str>,
}

impl Line<'_> {
    fn show(self, ui: &mut Ui) -> Option<Clicked> {
        const KEYS_WIDTH: f32 = 110.0;
        let mut clicked = None;
        ui.push_id(self.command.name(), |ui| {
            ui.horizontal(|ui| {
                let star = if self.starred { "★" } else { "☆" };
                let star = ui.add(egui::Button::new(star).frame(false));
                if star.on_hover_text("Show it beside the menus").clicked() {
                    clicked = Some(Clicked::Star);
                }
                let mut name = RichText::new(self.command.name());
                if self.why_not.is_some() {
                    name = name.color(theme::TEXT_DIM);
                }
                let wide = ui.available_width() - KEYS_WIDTH;
                let name = egui::Button::selectable(self.current, name)
                    .min_size(egui::vec2(wide, 24.0))
                    .right_text("");
                let mut name = ui.add(name);
                if let Some(why) = self.why_not {
                    name = name.on_hover_text(why);
                }
                if name.clicked() {
                    clicked = Some(Clicked::Run);
                }
                if self.current {
                    name.scroll_to_me(None);
                }
                let keys = egui::Button::new(RichText::new(self.keys).color(theme::TEXT_DIM));
                let keys = keys
                    .frame(false)
                    .min_size(egui::vec2(KEYS_WIDTH - 20.0, 24.0));
                let keys = ui.add(keys);
                if keys
                    .on_hover_text("Click, then press its new keys; Backspace takes them away")
                    .clicked()
                {
                    clicked = Some(Clicked::Keys);
                }
            });
        });
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::body::Body;

    fn app() -> GcodeCraftApp {
        let mut app = GcodeCraftApp::for_tests();
        app.mode = Mode::Design;
        app
    }

    fn names(text: &str) -> Vec<String> {
        let found = found(Command::all(&[]), text);
        found.iter().map(Command::name).collect()
    }

    #[test]
    fn test_names_are_their_own() {
        let mut names = names("");
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        let keys = |c: &Command| c.usual_keys();
        let keys: Vec<Shortcut> = Command::all(&[]).iter().filter_map(keys).collect();
        for (i, k) in keys.iter().enumerate() {
            assert!(!keys[..i].contains(k), "{k} is used twice");
        }
    }

    #[test]
    fn test_the_search_finds_by_name_and_by_other_words() {
        assert_eq!(names("fillet")[0], "Fillet");
        assert_eq!(names("round ed")[0], "Fillet");
        assert_eq!(names("box")[0], "Box");
        assert_eq!(names("EXPORT stl")[0], "Export STL");
        assert!(names("no such thing").is_empty());
    }

    #[test]
    fn test_commands_run_or_say_why_not() {
        let mut app = app();
        app.run_command(&Command::Group(GroupOp::Join));
        assert_eq!(app.status, "Select two or more shapes first.");
        let cube = found(app.commands(), "box").remove(0);
        app.run_command(&cube);
        assert_eq!(app.design.doc.design().bodies.len(), 1);
        app.run_command(&Command::Hole);
        assert!(app.design.doc.design().bodies[0].hole);
        app.run_command(&Command::Undo);
        app.run_command(&Command::Undo);
        assert!(app.design.doc.design().bodies.is_empty());
        // Fillet without a picked edge goes to the tool that picks them.
        app.run_command(&Command::Redo);
        let id = app.design.doc.design().bodies[0].id;
        app.design.selection.set(Some(id));
        app.run_command(&Command::Treat(Treat::Fillet));
        assert_eq!(app.design.tool, Tool::Edges);
    }

    #[test]
    fn test_keys_can_be_changed_and_move_from_one_command_to_another() {
        let mut app = app();
        let hull = Command::Group(GroupOp::Hull);
        assert_eq!(app.keys_of(&hull), None);
        let h = Shortcut::key(Key::H);
        app.set_keys(&hull, Some(h));
        assert_eq!(app.keys_of(&hull), Some(h));
        assert_eq!(app.keys_of(&Command::Hole), None);
        app.set_keys(&Command::Hole, Some(h));
        assert_eq!(app.keys_of(&hull), None);
        assert!(app.design_settings.shortcuts.is_empty(), "all as usual");
    }

    fn bodies(app: &GcodeCraftApp) -> &[Body] {
        &app.design.doc.design().bodies
    }

    /// An app with two boxes, both selected.
    fn with_two() -> GcodeCraftApp {
        let mut app = app();
        for x in [-30.0, 50.0] {
            app.add_shape(Primitive::DEFAULTS[0]);
            app.design.change(|d| {
                if let Some(body) = d.bodies.last_mut() {
                    body.position.x = x;
                }
            });
        }
        app.design.settle();
        let ids: Vec<BodyId> = bodies(&app).iter().map(|b| b.id).collect();
        app.design.selection.set(None);
        ids.into_iter()
            .for_each(|id| app.design.selection.toggle(id));
        app
    }

    #[test]
    fn test_no_two_commands_have_the_same_keys() {
        let app = app();
        let keys = |c: &Command| Some((app.keys_of(c)?, c.name()));
        let keys: Vec<(Shortcut, String)> = app.commands().iter().filter_map(keys).collect();
        for (i, (key, name)) in keys.iter().enumerate() {
            let other = keys[..i].iter().find(|(k, _)| k == key);
            assert!(other.is_none(), "{key} runs {name} and {other:?}");
            assert!(key.taken().is_none() || name == "Undo" || name == "Redo");
        }
    }

    #[test]
    fn test_keys_a_person_chose_win_from_new_ones() {
        let mut app = app();
        let hull = Command::Group(GroupOp::Hull);
        let g = Shortcut::ctrl(Key::G);
        // As saved before bundling had keys.
        app.design_settings.shortcuts.insert(hull.name(), Some(g));
        assert_eq!(app.keys_of(&hull), Some(g));
        assert_eq!(app.keys_of(&Command::Bundle), None);
    }

    #[test]
    fn test_cut_then_paste() {
        let mut app = with_two();
        assert_eq!(
            app.why_not(&Command::Paste),
            Some("Cut or copy a shape first.")
        );
        app.run_command(&Command::Cut);
        assert!(bodies(&app).is_empty());
        app.run_command(&Command::Paste);
        assert_eq!(bodies(&app).len(), 2);
        assert_eq!(app.design.selection.ids().len(), 2);
        app.run_command(&Command::Undo);
        assert!(bodies(&app).is_empty());
        app.run_command(&Command::Undo);
        assert_eq!(bodies(&app).len(), 2);
        // A locked shape can be copied, not cut.
        app.design.change(|d| d.bodies[0].locked = true);
        app.design.settle();
        let ids: Vec<BodyId> = bodies(&app).iter().map(|b| b.id).collect();
        app.design.selection.set(Some(ids[0]));
        app.run_command(&Command::Cut);
        assert_eq!(bodies(&app).len(), 2);
        app.run_command(&Command::Copy);
        app.run_command(&Command::Paste);
        assert_eq!(bodies(&app).len(), 3);
    }

    #[test]
    fn test_pasting_again_does_not_hide_the_last_copy() {
        let mut app = with_two();
        let id = bodies(&app)[0].id;
        app.design.selection.set(Some(id));
        app.run_command(&Command::Copy);
        app.run_command(&Command::Paste);
        app.run_command(&Command::Paste);
        let xs: Vec<f32> = bodies(&app).iter().map(|b| b.position.x).collect();
        assert_eq!(xs, [-30.0, 50.0, -20.0, -10.0]);
    }

    #[test]
    fn test_shapes_go_to_another_project() {
        let mut app = with_two();
        app.run_command(&Command::Copy);
        app.design = DesignTab::default();
        app.run_command(&Command::Paste);
        assert_eq!(bodies(&app).len(), 2);
    }

    #[test]
    fn test_the_sketch_tool_keeps_the_clipboard_from_shapes() {
        let mut app = with_two();
        app.run_command(&Command::Copy);
        app.design.tool = Tool::Sketch;
        for command in [Command::Cut, Command::Copy, Command::Paste] {
            app.run_command(&command);
            assert_eq!(bodies(&app).len(), 2);
        }
    }

    #[test]
    fn test_turns_and_aligning_are_a_step_each() {
        let mut app = with_two();
        app.run_command(&Command::Turn(90));
        assert!(bodies(&app).iter().all(|b| b.rotation.z == 90.0));
        assert!(bodies(&app)
            .iter()
            .all(|b| (b.position.x - 10.0).abs() < 1e-3));
        app.run_command(&Command::Undo);
        app.design.scene.settle(&app.design.doc);
        app.run_command(&Command::Align(Axis::X, Part::High));
        assert_eq!(bodies(&app)[1].position.x, -30.0);
        app.run_command(&Command::Undo);
        assert_eq!(bodies(&app)[1].position.x, 50.0);
        let id = bodies(&app)[0].id;
        app.design.selection.set(Some(id));
        app.run_command(&Command::Align(Axis::Y, Part::Low));
        assert_eq!(app.status, "Select two or more shapes first.");
    }

    #[test]
    fn test_copying_puts_text_on_the_systems_clipboard() {
        // Without any there, Ctrl+V does not reach the program.
        let mut app = with_two();
        let ctx = app.egui_ctx.clone();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {
            app.run_command(&Command::Copy);
        });
        out.textures_delta.clear();
        let copied = out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text == "Box\nBox"));
        assert!(copied);
    }

    #[test]
    fn test_keys_of_a_shape_that_is_gone_are_free() {
        let mut app = app();
        let h = Shortcut::key(Key::H);
        app.design_settings
            .shortcuts
            .insert("My lost shape".into(), Some(h));
        assert_eq!(app.keys_of(&Command::Hole), Some(h));
    }

    #[test]
    fn test_pasting_after_undo_goes_to_the_same_place() {
        let mut app = with_two();
        app.run_command(&Command::Copy);
        app.run_command(&Command::Paste);
        let first = bodies(&app)[2].position;
        app.run_command(&Command::Undo);
        app.run_command(&Command::Paste);
        assert_eq!(bodies(&app)[2].position, first);
    }

    #[test]
    fn test_aligning_only_locked_shapes_says_why_not() {
        let mut app = with_two();
        app.design.change(|d| d.bodies[1].locked = true);
        app.run_command(&Command::Align(Axis::X, Part::Low));
        assert_eq!(app.status, "What is selected is locked.");
    }

    #[test]
    fn test_outline_to_sketch_opens_it_and_to_rectangle_is_one_step() {
        let mut app = with_two();
        let sketches = |app: &GcodeCraftApp| app.design.doc.design().sketches.len();
        app.run_command(&Command::OutlineToSketch);
        assert_eq!((sketches(&app), bodies(&app).len()), (0, 2));
        assert!(app.status.contains("still being worked out"));
        app.design.scene.settle(&app.design.doc);
        app.run_command(&Command::OutlineToSketch);
        assert_eq!((sketches(&app), bodies(&app).len()), (1, 2));
        assert_eq!(app.design.tool, Tool::Sketch);
        app.run_command(&Command::Undo);
        assert_eq!(sketches(&app), 0);
        app.design.pick_tool(Tool::Move);
        app.design.scene.settle(&app.design.doc);
        app.run_command(&Command::ToRectangle);
        assert_eq!(bodies(&app).len(), 1);
        assert_eq!(app.design.selection.ids(), [bodies(&app)[0].id]);
        app.run_command(&Command::Undo);
        assert_eq!(bodies(&app).len(), 2);
    }

    #[test]
    fn test_a_locked_shape_gives_its_outline_but_stays() {
        let mut app = with_two();
        app.design.change(|d| d.bodies[0].locked = true);
        app.design.settle();
        app.design.scene.settle(&app.design.doc);
        assert_eq!(app.why_not(&Command::OutlineToSketch), None);
        app.run_command(&Command::ToRectangle);
        assert_eq!(app.status, "What is selected is locked.");
        assert_eq!(bodies(&app).len(), 2);
    }

    #[test]
    fn test_a_refused_rectangle_changes_nothing() {
        let mut app = with_two();
        app.design.change(|d| d.bodies[1].position.x = 5000.0);
        app.design.settle();
        app.design.scene.settle(&app.design.doc);
        let revision = app.design.doc.revision();
        app.run_command(&Command::ToRectangle);
        assert!(app.status.contains("1000 mm"), "{}", app.status);
        assert_eq!(app.design.doc.revision(), revision);
        app.run_command(&Command::Undo);
        app.design.scene.settle(&app.design.doc);
        app.run_command(&Command::ToRectangle);
        assert_eq!(
            app.design.undo_name().as_deref(),
            Some("Replaced 2 objects")
        );
    }

    #[test]
    fn test_the_search_is_seen_while_presenting() {
        use super::super::several::tests::{three_boxes, Whole};
        let escape = || {
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]
        };
        let mut whole = Whole::new(three_boxes());
        whole.app.design.screen = Screen::Presentation;
        whole.app.run_command(&Command::Search);
        whole.frame(Vec::new());
        whole.frame(Vec::new());
        whole.row("Find a tool, shape or command");
        // Esc closes the search first, and then the presentation.
        whole.frame(escape());
        assert!(!whole.app.design.is_searching());
        assert_eq!(whole.app.design.screen, Screen::Presentation);
        whole.frame(Vec::new());
        whole.frame(escape());
        assert_eq!(whole.app.design.screen, Screen::All);
    }
}
