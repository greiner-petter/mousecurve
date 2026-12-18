//! The math: curves, and how a mouse's motion goes through them.

mod accelerator;
mod curve;
mod pipeline;
mod plot;
mod profile;
mod smoothing;
#[cfg(test)]
mod tests;
mod validation;

pub use curve::Curve;
/// A 2D vector, saved as `[x, y]`.
pub use glam::DVec2 as Vec2;
pub use pipeline::{DeviceTiming, Motion, Pipeline};
pub use plot::{CurvePoint, sample_curve};
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub use validation::{validate_profile, validate_timing};

/// The DPI that speeds are given at: counts per millisecond at this DPI.
pub const NORMALIZED_DPI: f64 = 1000.0;
