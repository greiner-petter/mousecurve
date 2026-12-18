mod accelerator;
mod curve;
mod pipeline;
mod plot;
mod profile;
mod smoothing;
mod speed;
pub mod validation;

pub use accelerator::Accelerator;
pub use curve::Curve;
/// A 2D vector, saved as `[x, y]`.
pub use glam::DVec2 as Vec2;
pub use pipeline::{DeviceTiming, Motion, Pipeline};
pub use plot::{CurvePoint, sample_curve};
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub use validation::{validate_profile, validate_timing};

pub const NORMALIZED_DPI: f64 = 1000.0;
pub const MAX_LP_NORM: f64 = 16.0;
pub const LOOKUP_CAPACITY: usize = 257;
pub const DEFAULT_TIME_MIN_MS: f64 = 1000.0 / 8000.0 / 2.0;
pub const DEFAULT_TIME_MAX_MS: f64 = 100.0;
