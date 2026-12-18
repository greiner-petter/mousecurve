use crate::accel::AccelArgs;

pub fn curve(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let points: Vec<(f64, f64)> =
        args.lookup_points.iter().map(|&[x, y]| (f64::from(x as f32), f64::from(y as f32))).collect();
    // In gain mode the points give output speed rather than sensitivity.
    let velocity = args.gain;
    let finish = move |y: f64, x: f64| if velocity { y / x } else { y };
    move |x| {
        let Some(&(first_x, first_y)) = points.first() else { return 1.0 };
        if x <= 0.0 {
            return 0.0;
        }
        // Like Raw Accel, the last point is only ever the end of a segment.
        let searched = &points[..points.len() - 1];
        let index = searched.partition_point(|&(px, _)| px < x);
        match searched.get(index) {
            Some(&(px, py)) if px == x => finish(py, x),
            _ if index == 0 => finish(first_y, first_x),
            _ => {
                let ((ax, ay), (bx, by)) = (points[index - 1], points[index]);
                let t = (x - ax) / (bx - ax);
                // Never past the next point, as C++'s std::lerp guarantees.
                let y = ay + t * (by - ay);
                finish(if (t > 1.0) == (ay < by) { y.max(by) } else { y.min(by) }, x)
            }
        }
    }
}
