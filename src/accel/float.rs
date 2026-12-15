pub fn exponent_of(x: f64) -> i32 {
    ((x.to_bits() >> 52) & 0x7ff) as i32 - 0x3ff
}

pub fn times_power_of_two(x: f64, n: i32) -> f64 {
    x * f64::from_bits(((0x3ff + n) as u64) << 52)
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    let x = a + t * (b - a);
    if (t > 1.0) == (a < b) { x.max(b) } else { x.min(b) }
}
