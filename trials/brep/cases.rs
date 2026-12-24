use std::f64::consts::PI;
/// Volume between a sharp circular edge and a rolling ball of radius r. sign +1: wall side grows outward.
pub fn rim(rad: f64, r: f64, sign: f64) -> f64 {
    let n = 20000;
    (0..n)
        .map(|i| {
            let u = (i as f64 + 0.5) / n as f64 * r;
            (r - (r * r - (r - u) * (r - u)).sqrt()) * 2.0 * PI * (rad + sign * u) * r / n as f64
        })
        .sum()
}
pub const Q: f64 = 1.0 - PI / 4.0;
pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}
