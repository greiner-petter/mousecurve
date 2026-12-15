mod accelerator;
mod curve;
mod float;
mod pipeline;
mod plot;
mod profile;
mod smoothing;
mod speed;
mod validation;
mod vec2;

pub use accelerator::Accelerator;
pub use curve::Curve;
pub use pipeline::{DeviceTiming, Motion, Pipeline};
pub use plot::{CurvePoint, sample_curve};
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub use validation::{CurveProblem, ValidationError, validate_profile, validate_timing};
pub use vec2::Vec2;

pub const NORMALIZED_DPI: f64 = 1000.0;
pub const MAX_LP_NORM: f64 = 16.0;
pub const LOOKUP_CAPACITY: usize = 257;
pub const DEFAULT_TIME_MIN_MS: f64 = 1000.0 / 8000.0 / 2.0;
pub const DEFAULT_TIME_MAX_MS: f64 = 100.0;
