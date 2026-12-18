use crate::accel::{AccelArgs, Vec2};

pub fn sensitivity(args: &AccelArgs) -> impl Fn(f64) -> f64 + Send + Sync + use<> {
    let points: Vec<Vec2> = args.lookup_points.iter().copied().map(Vec2::from).collect();
    let velocity = args.gain;
    let sensitivity = move |point: Vec2| if velocity { point.y / point.x } else { point.y };
    move |x| {
        let Some(&first) = points.first() else { return 1.0 };
        if points.len() == 1 || x <= first.x {
            return sensitivity(first);
        }
        let next = points.partition_point(|p| p.x < x).clamp(1, points.len() - 1);
        let (a, b) = (points[next - 1], points[next]);
        sensitivity(a.lerp(b, (x - a.x) / (b.x - a.x)))
    }
}
