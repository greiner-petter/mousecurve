mod accelerator;
mod curves;
mod pipeline;
mod profile;
mod smoothing;
mod validation;

pub(crate) use accelerator::MAX_LP_NORM;
pub(crate) use curves::Curve;
pub use curves::{CurvePoint, sample_curve};
pub use glam::DVec2 as Vec2;
pub use pipeline::{DeviceTiming, Motion, Pipeline};
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub(crate) use smoothing::{INPUT_TREND_HALFLIFE, OUTPUT_TREND_HALFLIFE, coefficients};
pub use validation::validate_profile;
pub(crate) use validation::{non_finite, validate_timing};
