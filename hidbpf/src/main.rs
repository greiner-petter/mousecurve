use anyhow::{Context, anyhow, bail};
use hidreport::{Field, Report, ReportDescriptor, VariableField};
use libbpf_rs::skel::{OpenSkel, SkelBuilder};
use mousecurve_core::accel::{Axis, DeviceTiming, Profile, sample_curve};
use mousecurve_core::config::{self, Config};
use std::mem::MaybeUninit;

mod skel {
    include!(concat!(env!("OUT_DIR"), "/mousecurve.skel.rs"));
}

const STEPS: usize = 64;
const OCTAVES: usize = 13;
const FIRST_OCTAVE: i32 = -4;
const ENTRIES: usize = OCTAVES * STEPS + 1;
const GENERIC_DESKTOP: u16 = 0x01;
const USAGE_X: u16 = 0x30;
const USAGE_Y: u16 = 0x31;
const Q32: f64 = 4_294_967_296.0;
const REPORT_BITS: usize = 64 * 8;
const MAX_FIELD_BITS: usize = 16;

struct Layout {
    report_id: u8,
    x: VariableField,
    y: VariableField,
}

fn layout(descriptor: &[u8]) -> anyhow::Result<Layout> {
    let descriptor = ReportDescriptor::try_from(descriptor).map_err(|error| anyhow!("{error:?}"))?;
    for report in descriptor.input_reports() {
        let field = |usage: u16| {
            report.fields().iter().find_map(|field| match field {
                Field::Variable(variable)
                    if u16::from(variable.usage.usage_page) == GENERIC_DESKTOP
                        && u16::from(variable.usage.usage_id) == usage =>
                {
                    Some(variable.clone())
                }
                _ => None,
            })
        };
        if let (Some(x), Some(y)) = (field(USAGE_X), field(USAGE_Y)) {
            return Ok(Layout { report_id: report.report_id().map_or(0, u8::from), x, y });
        }
    }
    bail!("the device has no input report with X and Y")
}

fn speeds() -> impl Iterator<Item = f64> {
    (0..ENTRIES).map(|k| 2f64.powi(FIRST_OCTAVE + (k / STEPS) as i32) * (1.0 + (k % STEPS) as f64 / STEPS as f64))
}

fn table(profile: &Profile) -> Vec<u64> {
    sample_curve(profile, Axis::X, speeds()).iter().map(|point| (point.sensitivity * Q32).round() as u64).collect()
}

fn ignored(profile: &Profile) -> Vec<&'static str> {
    let defaults = Profile::default();
    [
        (profile.rotation_degrees != 0.0, "rotation"),
        (profile.snap_degrees != 0.0, "angle snapping"),
        (profile.speed_max > 0.0, "speed limits"),
        (profile.lr_ratio != 1.0 || profile.ud_ratio != 1.0, "left/right and up/down ratios"),
        (!profile.speed.whole, "separate horizontal and vertical curves"),
        (profile.speed != defaults.speed, "smoothing and the Lp norm"),
        (profile.domain_weights != defaults.domain_weights, "domain weights"),
    ]
    .into_iter()
    .filter_map(|(ignored, name)| ignored.then_some(name))
    .collect()
}

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let device =
        arguments.next().context("usage: mousecurve-hidbpf <hid device, like 0003:373B:1085.0008> [--dry-run]")?;
    let dry_run = arguments.any(|argument| argument == "--dry-run");
    let hid_id = u32::from_str_radix(device.rsplit('.').next().unwrap_or_default(), 16)
        .with_context(|| format!("{device} is not a HID device name"))?;
    let descriptor = std::fs::read(format!("/sys/bus/hid/devices/{device}/report_descriptor"))
        .with_context(|| format!("reading {device}'s report descriptor"))?;
    let layout = layout(&descriptor)?;
    if [&layout.x, &layout.y].iter().any(|field| field.bits.end > REPORT_BITS || field.bits.len() > MAX_FIELD_BITS) {
        bail!("X or Y lies beyond the first {REPORT_BITS} bits of the report, or is wider than {MAX_FIELD_BITS} bits");
    }
    let config = Config::load(&config::path()?)?;
    let profile = if config.active { config.curve } else { Profile::default() };
    let table = table(&profile);
    let timing = DeviceTiming::default();

    println!("device {device} (HID id {hid_id})");
    println!(
        "report {}: X at bits {:?}, Y at bits {:?}, range {}..{}",
        layout.report_id,
        layout.x.bits,
        layout.y.bits,
        i32::from(layout.x.logical_minimum),
        i32::from(layout.x.logical_maximum)
    );
    for speed in [0.1, 1.0, 5.0, 20.0, 100.0] {
        let index = speeds().position(|s| s >= speed).unwrap_or(ENTRIES - 1);
        println!("  sensitivity at {speed:>5} counts/ms: {:.4}", table[index] as f64 / Q32);
    }
    for name in ignored(&profile) {
        println!("  ignored by the prototype: {name}");
    }
    let mut storage = MaybeUninit::uninit();
    let mut open = skel::MousecurveSkelBuilder::default().open(&mut storage).context("opening the BPF object")?;
    open.struct_ops.mousecurve_mut().hid_id = hid_id as i32;
    let rodata = open.maps.rodata_data.as_deref_mut().context("the BPF object has no .rodata")?;
    rodata.cfg = skel::types::settings {
        report_id: u32::from(layout.report_id),
        x_bit: layout.x.bits.start as u32,
        x_size: layout.x.bits.len() as u32,
        y_bit: layout.y.bits.start as u32,
        y_size: layout.y.bits.len() as u32,
        minimum: i32::from(layout.x.logical_minimum),
        maximum: i32::from(layout.x.logical_maximum),
        y_ratio_q16: (profile.yx_ratio * 65536.0).round() as u32,
        min_ns: ((timing.time_min_ms * 1e6) as u64).max(1),
        max_ns: (timing.time_max_ms * 1e6) as u64,
    };
    let curve: [u64; ENTRIES] = table.try_into().expect("one sensitivity per speed");
    open.maps.bss_data.as_deref_mut().context("the BPF object has no .bss")?.curve = curve;
    if dry_run {
        return Ok(());
    }
    let mut skel = open.load().context("loading the BPF program")?;
    let _link = skel.maps.mousecurve.attach_struct_ops().context("attaching to the device")?;
    println!("the curve now runs in the kernel; press Ctrl+C to stop");
    loop {
        std::thread::park();
    }
}
