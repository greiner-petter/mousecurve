use glam::IVec2;
use mousecurve_core::accel::Profile;
use mousecurve_core::config::MouseSettings;
use mousecurve_core::engine::{MouseId, MouseParams, Params, Stats};
use mousecurve_engine as _;

unsafe extern "C" {
    static mousecurve_sizes: [u64; 6];
    fn mousecurve_report(
        params: *const Params,
        mouse: *const MouseParams,
        state: *mut State,
        layout: *const Layout,
        report: *mut u8,
        now_ns: u64,
    ) -> u64;
}

#[repr(C)]
#[derive(Default)]
struct State {
    averages: [i64; 20],
    leftover: [i64; 2],
    last_report_ns: u64,
}

#[repr(C)]
struct Field {
    bit: u32,
    size: u32,
    minimum: i32,
    maximum: i32,
}

#[repr(C)]
struct Layout {
    report_id: u32,
    fields: [Field; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub bit: u32,
    pub size: u32,
}

impl Report {
    pub fn limit(self) -> i32 {
        (1 << (self.size - 1)) - 1
    }
}

pub struct Kernel {
    params: Params,
    mouse: MouseParams,
    state: State,
    layout: Layout,
    report: Report,
    now_ns: u64,
}

impl Kernel {
    pub fn new(profile: &Profile, mouse: &MouseSettings, report: Report) -> Self {
        let field = |bit| Field { bit, size: report.size, minimum: -report.limit(), maximum: report.limit() };
        let now_ns = 1_000_000;
        Self {
            params: Params::new(profile, true),
            mouse: mouse.into(),
            state: State { last_report_ns: now_ns, ..State::default() },
            layout: Layout { report_id: 0, fields: [field(report.bit), field(report.bit + report.size)] },
            report,
            now_ns,
        }
    }

    pub fn process(&mut self, counts: IVec2, elapsed_ms: f64) -> (IVec2, f64) {
        self.now_ns += (elapsed_ms * 1e6) as u64;
        let Report { bit, size } = self.report;
        let mask = (1u64 << size) - 1;
        let other_bits = !((mask | mask << size) << bit);
        let motion = (counts.x as u64 & mask) | (counts.y as u64 & mask) << size;
        let mut bytes = (other_bits | motion << bit).to_le_bytes();
        // SAFETY: params, mouse, state and layout have the layouts of their C structs and outlive the call, and the
        // fields lie within bytes.
        let speed = unsafe {
            mousecurve_report(&self.params, &self.mouse, &mut self.state, &self.layout, bytes.as_mut_ptr(), self.now_ns)
        };
        let report = u64::from_le_bytes(bytes);
        assert_eq!(report & other_bits, other_bits, "bits outside X and Y changed: {:?}", self.report);
        let field = |bit: u32| ((report << (64 - bit - size)) as i64 >> (64 - size)) as i32;
        (IVec2::new(field(bit), field(bit + size)), speed as f64 / 65_536.0)
    }
}

#[test]
fn both_sides_agree_on_sizes() {
    let sizes = [
        size_of::<Params>(),
        size_of::<MouseId>(),
        size_of::<MouseParams>(),
        size_of::<Stats>(),
        size_of::<Layout>(),
        size_of::<State>(),
    ];
    // SAFETY: host.c defines six 64-bit numbers and never changes them.
    assert_eq!(sizes.map(|size| size as u64), unsafe { mousecurve_sizes });
}
