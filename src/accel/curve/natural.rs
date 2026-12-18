use crate::accel::AccelArgs;

pub fn curve(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (offset, limit, gain) = (args.input_offset, args.limit - 1.0, args.gain);
    let rate = args.decay_rate / limit.abs();
    let constant = -limit / rate;
    move |x| {
        if x <= offset {
            return 1.0;
        }
        let offset_x = offset - x;
        let decay = (rate * offset_x).exp();
        if gain {
            (limit * (decay / rate - offset_x) + constant) / x + 1.0
        } else {
            limit * (1.0 - (offset - decay * offset_x) / x) + 1.0
        }
    }
}
