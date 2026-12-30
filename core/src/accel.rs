mod curves;
mod profile;

pub use curves::{Curve, CurvePoint, sample_curve};
pub use glam::DVec2 as Vec2;
pub use profile::{AccelArgs, Axis, CapMode, Mode, Profile, SpeedArgs};
