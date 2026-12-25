//! The units lengths are shown and typed in. The design itself is always in mm.

/// How to show and read lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Units {
    #[default]
    Millimetres,
    /// Inches with decimals, such as 1.25.
    Inches,
    /// Inches with fractions, such as 1 1/4.
    Fractions,
}

/// How many decimals any number in the window has at most.
pub const MOST_DECIMALS: usize = 3;

const INCH_MM: f64 = 25.4;
/// Fractions are shown to this part of an inch.
const FINEST: i64 = 64;

/// A number for a message, with no more decimals than that and no zeros at its end.
pub fn short(value: f64) -> f64 {
    let parts = 10_f64.powi(MOST_DECIMALS as i32);
    (value * parts).round() / parts
}

impl Units {
    pub const ALL: [Self; 3] = [Self::Millimetres, Self::Inches, Self::Fractions];

    /// What to call them in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::Millimetres => "Millimetres",
            Self::Inches => "Inches, 1.25",
            Self::Fractions => "Inches, 1 1/4",
        }
    }

    /// Their name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Inches => "inch",
            Self::Fractions => "fraction",
        }
    }

    /// What is written behind a number.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Millimetres => " mm",
            Self::Inches | Self::Fractions => " in",
        }
    }

    /// How long one of them is.
    fn mm_each(self) -> f64 {
        match self {
            Self::Millimetres => 1.0,
            Self::Inches | Self::Fractions => INCH_MM,
        }
    }

    /// A length in these units.
    pub fn shown(self, mm: f64) -> f64 {
        mm / self.mm_each()
    }

    /// A length in these units, in mm.
    pub fn in_mm(self, length: f64) -> f64 {
        length * self.mm_each()
    }

    /// The number to show for a length, without the unit. A fraction that is not exact has
    /// a "~" before it.
    pub fn number(self, mm: f64, decimals: usize) -> String {
        match self {
            Self::Millimetres => format!("{mm:.*}", decimals.min(MOST_DECIMALS)),
            Self::Inches => format!("{:.*}", (decimals + 1).min(MOST_DECIMALS), mm / INCH_MM),
            Self::Fractions => fraction(mm / INCH_MM),
        }
    }

    /// A length with its unit.
    pub fn text(self, mm: f32, decimals: usize) -> String {
        self.number(f64::from(mm), decimals) + self.suffix()
    }

    /// The length that was typed, in mm: a number, "3/8" or "1 3/8", in these units or in
    /// the one written behind it.
    pub fn read(self, typed: &str) -> Option<f64> {
        let typed = typed.trim().trim_start_matches('~').to_lowercase();
        let inch = ["inch", "in", "\""]
            .iter()
            .find_map(|s| typed.strip_suffix(s));
        let (number, each) = match (typed.strip_suffix("mm"), inch) {
            (Some(number), _) => (number, 1.0),
            (None, Some(number)) => (number, INCH_MM),
            (None, None) => (typed.as_str(), self.mm_each()),
        };
        Some(read_number(number.trim())? * each)
    }

    /// The nearest length that can be shown exactly while dragging a number.
    pub fn rounded(self, mm: f64) -> f64 {
        match self {
            Self::Millimetres | Self::Inches => mm,
            Self::Fractions => {
                let parts = FINEST as f64;
                (mm / INCH_MM * parts).round() / parts * INCH_MM
            }
        }
    }

    /// The step of the grid that shapes snap to, in mm, which is finer the closer the
    /// view is.
    pub fn snap_step(self, mm_per_point: f32) -> f32 {
        let closeness = match mm_per_point {
            p if p > 0.12 => 0,
            p if p > 0.06 => 1,
            _ => 2,
        };
        match self {
            Self::Millimetres => [1.0, 0.5, 0.1][closeness],
            Self::Inches => [2.54, 1.27, 0.254][closeness],
            Self::Fractions => [25.4 / 8.0, 25.4 / 16.0, 25.4 / 64.0][closeness],
        }
    }

    /// The step of lengths that do not snap, in mm.
    pub fn fine_step(self) -> f32 {
        self.snap_step(0.0)
    }

    /// How far apart the lines on the plate are, in mm, and which of them are stronger.
    pub fn plate_lines(self) -> (f32, usize) {
        match self {
            Self::Millimetres => (10.0, 5),
            Self::Inches | Self::Fractions => (12.7, 2),
        }
    }
}

/// A number of inches as a whole number and a fraction.
fn fraction(inches: f64) -> String {
    let parts = (inches * FINEST as f64).round() as i64;
    let exact = (inches * FINEST as f64 - parts as f64).abs() < 0.01;
    let (mut above, mut below) = (parts.abs() % FINEST, FINEST);
    while above > 0 && above % 2 == 0 {
        (above, below) = (above / 2, below / 2);
    }
    let number = match (parts.abs() / FINEST, above) {
        (whole, 0) => whole.to_string(),
        (0, _) => format!("{above}/{below}"),
        (whole, _) => format!("{whole} {above}/{below}"),
    };
    let about = if exact { "" } else { "~" };
    let sign = if parts < 0 { "-" } else { "" };
    format!("{about}{sign}{number}")
}

fn read_number(typed: &str) -> Option<f64> {
    let Some((before, below)) = typed.split_once('/') else {
        return typed.parse().ok().filter(|v: &f64| v.is_finite());
    };
    let (sign, before) = match before.trim().strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, before.trim()),
    };
    let (whole, above) = before.rsplit_once([' ', '-']).unwrap_or(("0", before));
    let part = |text: &str| text.trim().parse::<u32>().ok().map(f64::from);
    let below = part(below).filter(|b| *b > 0.0)?;
    Some(sign * (part(whole)? + part(above)? / below))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fractions_are_shown_in_their_lowest_terms() {
        let shown = |inches: f64| Units::Fractions.number(inches * INCH_MM, 2);
        assert_eq!(shown(0.375), "3/8");
        assert_eq!(shown(1.1875), "1 3/16");
        assert_eq!(shown(-2.5), "-2 1/2");
        assert_eq!(shown(3.0), "3");
        assert_eq!(shown(0.0), "0");
        // 10 mm is no whole number of 64ths.
        assert_eq!(Units::Fractions.text(10.0, 2), "~25/64 in");
        assert_eq!(Units::Inches.text(12.7, 2), "0.500 in");
        assert_eq!(Units::Millimetres.text(12.7, 2), "12.70 mm");
    }

    #[test]
    fn test_typed_lengths_are_read() {
        // To the nearest millionth.
        let round = |inches: f64| (inches * 1e6).round() / 1e6;
        let inch = |typed: &str| Units::Fractions.read(typed).map(|mm| round(mm / INCH_MM));
        assert_eq!(inch("3/8"), Some(0.375));
        assert_eq!(inch("1 3/8"), Some(1.375));
        assert_eq!(inch("1-3/8"), Some(1.375));
        assert_eq!(inch("-1 3/8\""), Some(-1.375));
        assert_eq!(inch(" .5 in"), Some(0.5));
        assert_eq!(Units::Inches.read("20 mm"), Some(20.0));
        assert_eq!(Units::Millimetres.read("1/2 in"), Some(12.7));
        assert_eq!(Units::Millimetres.read("-7.5"), Some(-7.5));
        for wrong in ["", "3/0", "x", "1/2/3", "/4", "inf"] {
            assert_eq!(Units::Inches.read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn test_what_is_shown_reads_back() {
        for units in Units::ALL {
            for sixteenths in -40..40 {
                let mm = f64::from(sixteenths) * INCH_MM / 16.0;
                let back = units.read(&units.number(mm, 4)).expect("a length");
                // Half of the last decimal of an inch.
                assert!((back - mm).abs() < 0.0128, "{units:?} {mm} {back}");
                assert!((units.in_mm(units.shown(mm)) - mm).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn test_no_more_than_three_decimals_are_shown() {
        for decimals in 0..8 {
            for units in [Units::Millimetres, Units::Inches] {
                let text = units.number(1.234_567_89, decimals);
                let (_, after) = text.split_once('.').unwrap_or_default();
                assert!(after.len() <= 3, "{units:?} {decimals} {text}");
            }
        }
        assert_eq!(Units::Inches.number(25.4, 3), "1.000");
        assert_eq!(short(f64::from(8.466_667_f32)).to_string(), "8.467");
        assert_eq!(short(2.5).to_string(), "2.5");
    }
}
