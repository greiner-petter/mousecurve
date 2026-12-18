mod accelerator;
mod curves;
mod pipeline;
mod plot;
mod profile;
mod smoothing;
#[cfg(test)]
mod tests;
mod validation;

pub use curves::Curve;
pub use glam::DVec2 as Vec2;
pub use pipeline::{DeviceTiming, Motion, Pipeline};
pub use plot::{CurvePoint, sample_curve};
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub use validation::{validate_profile, validate_timing};

pub const NORMALIZED_DPI: f64 = 1000.0;
