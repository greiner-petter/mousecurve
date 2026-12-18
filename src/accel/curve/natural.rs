use crate::accel::AccelArgs;

/// Rises quickly past the offset, then levels off at the limit.
pub fn shape(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let (offset, limit, gain) = (args.input_offset, args.limit - 1.0, args.gain);
    let rate = args.decay_rate / limit.abs();
    move |x| {
        if x <= offset {
            return 1.0;
        }
        let rise = limit * (1.0 - (rate * (offset - x)).exp());
        // Without gain the rise only counts for the speed past the offset.
        if gain { 1.0 + rise } else { 1.0 + rise * (x - offset) / x }
    }
}
