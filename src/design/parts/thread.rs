//! Screw threads as solids: a profile led around the Z axis, up by one pitch each turn.

use super::super::kernel::Kernel;
use super::shaping::{point, solid, turned, Solid, ROUND};
use std::f64::consts::TAU;

/// The kinds of thread, in the order of `FORMS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// ISO metric, UNC and UNF: flanks at 60 degrees.
    Sixty,
    /// G pipe thread: flanks at 55 degrees. Its round crests are cut flat.
    Pipe,
    /// NPT pipe thread: flanks at 60 degrees on a slope of 1 in 16.
    Tapered,
}

pub(super) const FORMS: &[&str] = &["Metric, UNC, UNF", "Pipe G", "Pipe NPT"];

impl Form {
    pub(super) fn of(choice: f64) -> Self {
        match choice as u32 {
            0 => Self::Sixty,
            1 => Self::Pipe,
            _ => Self::Tapered,
        }
    }

    /// The angle of a flank from straight out, in radians.
    fn flank(self) -> f64 {
        match self {
            Self::Sixty | Self::Tapered => 30.0f64,
            Self::Pipe => 27.5,
        }
        .to_radians()
    }

    /// How deep it is and how wide its crest is, for a pitch of 1.
    fn depth_and_crest(self) -> (f64, f64) {
        match self {
            Self::Sixty => (0.625 * 0.75f64.sqrt(), 0.125),
            Self::Pipe => (0.640_327, 1.0 / 6.0),
            Self::Tapered => (0.8, 0.066 * 30.0f64.to_radians().tan()),
        }
    }
}

/// A thread, as a rod standing at Z = 0.
#[derive(Clone, Copy, Debug)]
pub(super) struct Thread {
    pub form: Form,
    /// Over the crests; for a tapered one, that of the pipe.
    pub diameter: f64,
    pub pitch: f64,
    pub length: f64,
    /// How far its whole surface is moved outwards, or inwards when it is less than 0.
    pub grown: f64,
}

/// The profile after growing.
struct Profile {
    /// The radii of the crests and of the bottom of the groove.
    crest: f64,
    root: f64,
    /// Half the width of the flat on the crest, and of that in the groove.
    crest_half: f64,
    root_half: f64,
}

impl Thread {
    fn profile(&self) -> Result<Profile, String> {
        let (depth, crest) = self.form.depth_and_crest();
        let (depth, crest_half) = (depth * self.pitch, crest * self.pitch / 2.0);
        let tan = self.form.flank().tan();
        // A flank moved by `grown` straight out from itself makes the crest this much
        // wider, on each side, though the crest moves out as well.
        let wider = self.grown * (1.0 / self.form.flank().cos() - tan);
        let mut p = Profile {
            crest: self.diameter / 2.0 + self.grown,
            root: self.diameter / 2.0 - depth + self.grown,
            crest_half: crest_half + wider,
            root_half: self.pitch / 2.0 - crest_half - depth * tan - wider,
        };
        // Flanks that meet leave a sharp edge.
        let least = self.pitch * 0.005;
        if p.root_half < least {
            p.root += (least - p.root_half) / tan;
            p.root_half = least;
        }
        if p.crest_half < least {
            p.crest -= (least - p.crest_half) / tan;
            p.crest_half = least;
        }
        if p.crest - p.root < depth * 0.1 {
            return Err("The gap is too large for this thread.".into());
        }
        if p.root < 0.2 * self.pitch.min(self.diameter) {
            return Err("The pitch is too large for this diameter.".into());
        }
        Ok(p)
    }

    /// The radius of the crests, before any taper.
    pub(super) fn crest(&self) -> Result<f64, String> {
        self.profile().map(|p| p.crest)
    }

    /// How much smaller the radius is at this height than the profile says.
    fn taper(&self, z: f64, hole: bool) -> f64 {
        if self.form != Form::Tapered {
            return 0.0;
        }
        match hole {
            // Widest at the mouth, where a pipe of the full diameter would just enter.
            true => (self.length - z) / 32.0,
            false => {
                // The standard's pitch diameter at the thin end, in its own words:
                // D - (0.05 D + 1.1) p, with inches for D and p.
                let d = self.diameter / 25.4;
                let thin = self.diameter - (0.05 * d + 1.1) * self.pitch + 0.8 * self.pitch;
                (self.diameter - thin) / 2.0 - (self.length - z) / 32.0
            }
        }
    }

    /// The thread from `low` to `high`, with flat ends. As a `hole`, a tapered one gets
    /// wider upwards, and otherwise thinner.
    pub(super) fn rod(&self, low: f64, high: f64, hole: bool) -> Result<Solid, String> {
        let p = self.profile()?;
        let rows = [
            (-p.crest_half, p.crest),
            (p.crest_half, p.crest),
            (self.pitch / 2.0 - p.root_half, p.root),
            (self.pitch / 2.0 + p.root_half, p.root),
        ];
        let taper = |z| self.taper(z, hole);
        let led = led(&rows, self.pitch, low, high, taper)?;
        let wide = match (self.form, hole) {
            (Form::Tapered, false) => p.crest,
            _ => 2.0 * p.crest + self.pitch,
        };
        let between = turned(&[(wide, low), (wide, high)], ROUND)?;
        Ok(led.intersection(&between))
    }

    /// The thread on a rod from 0 to its length, bevelled at the top and, unless something
    /// is `below` it, at the foot.
    pub(super) fn stud(&self, below: bool) -> Result<Solid, String> {
        let p = self.profile()?;
        let (high, wide) = (self.length, p.crest + self.pitch);
        let bevel = (wide - p.root).min(high * 0.45);
        let mut side = vec![(wide - bevel, 0.0), (wide, bevel)];
        if below {
            side = vec![(wide, 0.0)];
        }
        let thin = p.root - self.taper(high, false).max(0.0);
        let slope = (wide - thin).min(high * 0.45);
        side.extend([(wide, high - slope), (wide - slope, high)]);
        Ok(self
            .rod(0.0, high, false)?
            .intersection(&turned(&side, ROUND)?))
    }

    /// What to cut away for this thread in something from 0 to its length: the thread, and
    /// a bevel at the top and, when it goes `through`, at the foot.
    pub(super) fn bore(&self, through: bool) -> Result<Solid, String> {
        let p = self.profile()?;
        let deep = p.crest - p.root;
        let over = if through { 1.0 } else { 0.0 };
        let high = self.length;
        let bore = self.rod(-over, high + over, true)?;
        let bevel = [(p.root, high - deep), (p.crest + over, high + over)];
        let mut bore = bore.union(&turned(&bevel, ROUND)?);
        if through {
            let bevel = [(p.crest + over, -over), (p.root, deep)];
            bore = bore.union(&turned(&bevel, ROUND)?);
        }
        Ok(bore)
    }
}

/// A rod with a profile led around it, up by one `pitch` each turn, from somewhat below
/// `low` to somewhat above `high`. The profile is given for one pitch, as heights, upwards,
/// with a radius each; `thinner` is taken off the radius at each height.
pub(super) fn led(
    rows: &[(f64, f64)],
    pitch: f64,
    low: f64,
    high: f64,
    thinner: impl Fn(f64) -> f64,
) -> Result<Solid, String> {
    let count = rows.len();
    let turns = ((high - low) / pitch).ceil() as usize + 3;
    let columns = ROUND as usize;
    // Whole turns below, so that the thread starts at the same angle for any `low`.
    let start = ((low / pitch).floor() - 2.0) * pitch;
    // Rows count upwards along a column. After a full turn, the last column is the first
    // one again, a pitch higher.
    let at = |column: usize, row: usize| {
        let (column, row) = match column == columns {
            true => (0, row + count),
            false => (column, row),
        };
        let share = column as f64 / columns as f64;
        let (off, radius) = rows[row % count];
        let z = start + pitch * ((row / count) as f64 + share) + off;
        let radius = (radius - thinner(z)).max(0.05 * pitch);
        let (sin, cos) = (TAU * share).sin_cos();
        point(radius * cos, radius * sin, z)
    };
    let top = turns * count;
    let foot = point(0.0, 0.0, start);
    let head = point(0.0, 0.0, start + pitch * (turns as f64 + 0.5));
    let mut triangles = Vec::new();
    for column in 0..columns {
        for row in 0..top {
            let [a, b] = [at(column, row), at(column + 1, row)];
            let [c, d] = [at(column + 1, row + 1), at(column, row + 1)];
            triangles.extend([[a, b, c], [a, c, d]]);
        }
        triangles.push([foot, at(column + 1, 0), at(column, 0)]);
        triangles.push([head, at(column, top), at(column + 1, top)]);
    }
    // The steps of one pitch where the ends close.
    for row in 0..count {
        triangles.push([foot, at(0, row), at(0, row + 1)]);
        triangles.push([head, at(0, top + row + 1), at(0, top + row)]);
    }
    solid(triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn thread(form: Form, diameter: f64, pitch: f64) -> Thread {
        Thread {
            form,
            diameter,
            pitch,
            length: 20.0,
            grown: 0.0,
        }
    }

    /// The area of the profile over one pitch, times a full turn at its own radius.
    fn volume(t: &Thread, length: f64) -> f64 {
        let p = t.profile().expect("a profile");
        // Cones between the rows, worked out exactly.
        let cone = |a: f64, b: f64, h: f64| PI * h * (a * a + a * b + b * b) / 3.0;
        let flank = t.pitch / 2.0 - p.crest_half - p.root_half;
        let pitch = cone(p.crest, p.crest, 2.0 * p.crest_half)
            + cone(p.root, p.root, 2.0 * p.root_half)
            + 2.0 * cone(p.crest, p.root, flank);
        // Flat sides hold a little less than a circle.
        let sides = f64::from(ROUND);
        let flat = sides / TAU * (TAU / sides).sin();
        pitch / t.pitch * length * flat
    }

    #[test]
    fn test_profiles_have_the_depth_and_pitch_of_their_standard() {
        // M10: the minor diameter is 8.376 mm.
        let m10 = thread(Form::Sixty, 10.0, 1.5);
        assert!((m10.profile().expect("one").root * 2.0 - 8.376).abs() < 1e-3);
        // G 1/2: 18.631 mm.
        let g = thread(Form::Pipe, 20.955, 25.4 / 14.0);
        assert!((g.profile().expect("one").root * 2.0 - 18.631).abs() < 2e-3);
        // 1/2-20 UNF: 11.329 mm.
        let unf = thread(Form::Sixty, 12.7, 25.4 / 20.0);
        assert!((unf.profile().expect("one").root * 2.0 - 11.325).abs() < 5e-3);
        for t in [m10, g, unf] {
            let rod = t.rod(0.0, 4.0 * t.pitch, false).expect("a rod");
            let expected = volume(&t, 4.0 * t.pitch);
            assert!((rod.volume() / expected - 1.0).abs() < 2e-3);
            // The same thread a pitch higher is the same thread.
            let one = t.rod(0.0, t.pitch, false).expect("a rod").volume();
            assert!((rod.volume() / one - 4.0).abs() < 1e-3);
        }
        assert!(thread(Form::Sixty, 3.0, 3.0).rod(0.0, 5.0, false).is_err());
    }

    #[test]
    fn test_a_tapered_thread_gets_thinner_by_1_in_16() {
        // NPT 1/2: 19.264 mm over the flanks at the thin end, 0.8 of a pitch deep.
        let t = thread(Form::Tapered, 21.336, 25.4 / 14.0);
        let crest = |z: f64| t.crest().expect("a radius") - t.taper(z, false);
        assert!((2.0 * crest(20.0) - 0.8 * t.pitch - 19.264).abs() < 2e-3);
        assert!((2.0 * (crest(4.0) - crest(20.0)) - 1.0).abs() < 1e-9);
        assert!((2.0 * (t.taper(4.0, true) - t.taper(20.0, true)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_a_grown_thread_keeps_its_distance_everywhere() {
        let stud = thread(Form::Sixty, 10.0, 1.5);
        let gap = 0.2;
        let wider = Thread { grown: gap, ..stud };
        let (small, large) = (stud.profile().expect("one"), wider.profile().expect("one"));
        // The flanks as lines: their distance, and that of crests and grooves.
        let tan = stud.form.flank().tan();
        let half = |p: &Profile, r: f64| p.crest_half + (p.crest - r) * tan;
        let along = half(&large, 4.6) - half(&small, 4.6);
        assert!((along * stud.form.flank().cos() - gap).abs() < 1e-9);
        assert!((large.crest - small.crest - gap).abs() < 1e-9);
        assert!(large.root - small.root >= gap - 1e-9);
        // So nothing of the stud is left when the hole is taken out of it.
        let left = stud.rod(0.0, 6.0, false).expect("a rod");
        let left = left.difference(&wider.rod(-1.0, 7.0, false).expect("a rod"));
        assert!(left.volume() < 1e-6);
        assert!(Thread { grown: 1.5, ..stud }.profile().is_err());
    }
}
