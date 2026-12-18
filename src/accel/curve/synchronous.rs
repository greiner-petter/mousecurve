use crate::accel::AccelArgs;

const SHARPNESS_FOR_LINEAR_CLAMP: f64 = 16.0;

/// Below the sync speed down toward 1/motivity, above it up toward motivity,
/// symmetric in log space. Gamma sets how fast, smooth how softly it levels off.
pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (sync_speed, log_sync_speed) = (args.sync_speed, args.sync_speed.ln());
    let (minimum, maximum, log_motivity) = (1.0 / args.motivity, args.motivity, args.motivity.ln());
    let gamma_constant = args.gamma / log_motivity;
    let sharpness = if args.smooth == 0.0 { SHARPNESS_FOR_LINEAR_CLAMP } else { 0.5 / args.smooth };
    let linear_clamp = sharpness >= SHARPNESS_FOR_LINEAR_CLAMP;
    move |x: f64| {
        if linear_clamp {
            let log_space = gamma_constant * (x.ln() - log_sync_speed);
            return if log_space < -1.0 {
                minimum
            } else if log_space > 1.0 {
                maximum
            } else {
                (log_space * log_motivity).exp()
            };
        }
        if x == sync_speed {
            return 1.0;
        }
        let log_difference = x.ln() - log_sync_speed;
        let log_space = gamma_constant * log_difference.abs();
        let magnitude = log_space.powf(sharpness).tanh().powf(1.0 / sharpness);
        let exponent = if log_difference > 0.0 { magnitude } else { -magnitude };
        (exponent * log_motivity).exp()
    }
}
