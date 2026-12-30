mod curves;
mod profile;
mod validation;

pub use curves::{Curve, CurvePoint, sample_curve};
pub use glam::DVec2 as Vec2;
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
pub(crate) use validation::non_finite;
pub use validation::validate_profile;
