use crate::accel::AccelArgs;

const SHARPNESS_FOR_LINEAR_CLAMP: f64 = 16.0;

pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (log_sync_speed, log_motivity) = (args.sync_speed.ln(), args.motivity.ln());
    let gamma_constant = args.gamma / log_motivity;
    let sharpness = if args.smooth == 0.0 { SHARPNESS_FOR_LINEAR_CLAMP } else { 0.5 / args.smooth };
    let linear_clamp = sharpness >= SHARPNESS_FOR_LINEAR_CLAMP;
    move |x: f64| {
        let log_space = gamma_constant * (x.ln() - log_sync_speed);
        let exponent = if linear_clamp {
            log_space.clamp(-1.0, 1.0)
        } else {
            log_space.abs().powf(sharpness).tanh().powf(sharpness.recip()).copysign(log_space)
        };
        (exponent * log_motivity).exp()
    }
}
