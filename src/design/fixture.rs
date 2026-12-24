//! Built-in demo designs, opened with `--design-fixture NAME` to check the Design view.

use super::primitive::Primitive;
use super::Design;

/// Adds a fixture's bodies to an empty design.
pub type Build = fn(&mut Design);

/// Every fixture and its name.
const FIXTURES: [(&str, Build); 1] = [("box", one_box)];

/// The fixture with this name, or a message listing the names there are.
pub fn named(name: &str) -> Result<Build, String> {
    let found = FIXTURES.iter().find(|(n, _)| *n == name);
    found.map(|(_, build)| *build).ok_or_else(|| {
        let names = FIXTURES.map(|(n, _)| n).join(", ");
        format!("--design-fixture expects one of: {names}; got \"{name}\"")
    })
}

fn one_box(design: &mut Design) {
    design.add_primitive(Primitive::Box {
        x: 40.0,
        y: 40.0,
        z: 20.0,
    });
}

#[cfg(test)]
mod tests {
    use super::super::DesignDoc;
    use super::*;

    #[test]
    fn test_every_fixture_makes_a_valid_design() {
        for (name, _) in FIXTURES {
            let mut doc = DesignDoc::default();
            let build = named(name).expect("a known name");
            doc.edit(build).expect("valid");
            assert!(!doc.design().bodies.is_empty(), "{name}");
        }
    }

    #[test]
    fn test_an_unknown_name_lists_the_known_ones() {
        let message = named("teapot").expect_err("no such fixture");
        assert!(message.contains("box") && message.contains("teapot"));
    }
}
