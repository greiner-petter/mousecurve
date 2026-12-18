use crate::accel::AccelArgs;

#[derive(Clone, Debug)]
pub struct Lookup {
    points: Vec<(f32, f32)>,
    velocity: bool,
}

impl Lookup {
    pub fn new(args: &AccelArgs) -> Self {
        Self { points: args.lookup_points.iter().map(|&[x, y]| (x as f32, y as f32)).collect(), velocity: args.gain }
    }

    fn finish(&self, y: f64, x: f64) -> f64 {
        if self.velocity { y / x } else { y }
    }

    pub fn sensitivity(&self, x: f64) -> f64 {
        let Some(&(first_x, first_y)) = self.points.first() else {
            return 1.0;
        };
        if x <= 0.0 {
            return 0.0;
        }
        let mut low = 0isize;
        let mut high = self.points.len() as isize - 2;
        while low <= high {
            let middle = (low + high) / 2;
            let (px, py) = self.points[middle as usize];
            let px = f64::from(px);
            if x < px {
                high = middle - 1;
            } else if x > px {
                low = middle + 1;
            } else {
                return self.finish(f64::from(py), x);
            }
        }
        if low > 0 {
            let (ax, ay) = self.points[low as usize - 1];
            let (bx, by) = self.points[low as usize];
            let (ax, bx) = (f64::from(ax), f64::from(bx));
            let t = (x - ax) / (bx - ax);
            let (ay, by) = (f64::from(ay), f64::from(by));
            // Never past the next point, as C++'s std::lerp guarantees.
            let y = ay + t * (by - ay);
            return self.finish(if (t > 1.0) == (ay < by) { y.max(by) } else { y.min(by) }, x);
        }
        self.finish(f64::from(first_y), f64::from(first_x))
    }
}
