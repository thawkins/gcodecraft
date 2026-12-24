//! The fonts installed on this computer, found with `fontdb` once and kept.

use fontdb::{Database, Family, Query, Style, Weight, ID};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The bytes of a font file, and the number of the font in it.
pub type Font = (Arc<Vec<u8>>, u32);

struct Fonts {
    found: Database,
    families: Vec<String>,
    /// The files that were read already.
    read: Mutex<HashMap<ID, Font>>,
}

impl Fonts {
    fn of(found: Database) -> Self {
        // The first name is the English one. The system's own hidden fonts start with a dot.
        let names = found.faces().filter_map(|f| f.families.first());
        let shown = names.filter(|(name, _)| !name.is_empty() && !name.starts_with('.'));
        let mut families: Vec<String> = shown.map(|(name, _)| name.clone()).collect();
        families.sort();
        families.dedup();
        Self {
            found,
            families,
            read: Mutex::default(),
        }
    }

    /// The fonts of this computer. Looking for them takes a moment, the first time.
    fn installed() -> &'static Self {
        static FONTS: OnceLock<Fonts> = OnceLock::new();
        FONTS.get_or_init(|| {
            let mut found = Database::new();
            found.load_system_fonts();
            Self::of(found)
        })
    }

    fn has(&self, family: &str) -> bool {
        let mut names = self.found.faces().flat_map(|f| &f.families);
        names.any(|(name, _)| name == family)
    }

    fn data(&self, family: &str, bold: bool, italic: bool) -> Option<Font> {
        let id = self.found.query(&Query {
            families: &[Family::Name(family)],
            weight: if bold { Weight::BOLD } else { Weight::NORMAL },
            style: if italic { Style::Italic } else { Style::Normal },
            ..Query::default()
        })?;
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(font) = read.get(&id) {
            return Some(font.clone());
        }
        let copy = |bytes: &[u8], face| (Arc::new(bytes.to_vec()), face);
        let font = self.found.with_face_data(id, copy)?;
        read.insert(id, font.clone());
        Some(font)
    }
}

/// The names of the installed font families, sorted.
pub fn families() -> &'static [String] {
    &Fonts::installed().families
}

/// Whether there is an installed font with this family name.
pub fn is_installed(family: &str) -> bool {
    Fonts::installed().has(family)
}

/// The font of this family that is nearest to bold and italic as asked. None when it is not
/// installed or can't be read.
pub fn data(family: &str, bold: bool, italic: bool) -> Option<Font> {
    Fonts::installed().data(family, bold, italic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_font_is_found_by_its_family() {
        let mut found = Database::new();
        found.load_font_data(epaint_default_fonts::HACK_REGULAR.to_vec());
        let fonts = Fonts::of(found);
        assert_eq!(fonts.families, ["Hack"]);
        assert!(fonts.has("Hack") && !fonts.has("No Such Font") && !fonts.has(""));
        // It has no bold or italic, so those are the regular one.
        for (bold, italic) in [(false, false), (true, false), (true, true)] {
            let (bytes, face) = fonts.data("Hack", bold, italic).expect("a font");
            assert_eq!(*bytes, epaint_default_fonts::HACK_REGULAR);
            assert_eq!(face, 0);
        }
        assert!(fonts.data("No Such Font", false, false).is_none());
    }

    #[test]
    fn test_the_installed_families_are_sorted_and_named_once() {
        assert!(families().windows(2).all(|two| two[0] < two[1]));
        assert!(families().iter().all(|name| is_installed(name)));
    }
}
