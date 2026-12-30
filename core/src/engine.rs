mod devices;
mod params;

use crate::config::{Config, MouseIdentity};
use anyhow::{Context, bail};
use bytemuck::Zeroable;
use libbpf_rs::btf::{Btf, types::Struct};
use libbpf_rs::libbpf_sys::BPF_F_RDONLY;
use libbpf_rs::{MapCore, MapFlags, MapHandle};
use serde::Serialize;
use std::fmt;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub use devices::{HID_DEVICES, identity, is_mouse, is_trackpad};
pub(crate) use params::table_positions;
pub use params::{MouseId, MouseParams, Params, Stats};

pub const PIN_ROOT: &str = "/sys/fs/bpf/mousecurve";
pub const PARAMS_PIN: &str = "/sys/fs/bpf/mousecurve/params";
pub const MICE_PIN: &str = "/sys/fs/bpf/mousecurve/mice";
pub const STATS_PIN: &str = "/sys/fs/bpf/mousecurve/stats";
pub const LINKS: &str = "/sys/fs/bpf/mousecurve/links";
pub const FAILURES: &str = "/run/mousecurve";
const KEY: [u8; 4] = [0; 4];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mouse {
    pub device: String,
    #[serde(flatten)]
    pub identity: MouseIdentity,
    pub problem: Option<String>,
}

impl Mouse {
    fn new(device: String, problem: Option<String>) -> Self {
        let identity = identity(&Path::new(HID_DEVICES).join(&device)).unwrap_or_default();
        Self { device, identity, problem }
    }

    pub fn works(&self) -> bool {
        self.problem.is_none()
    }
}

// The BPF filesystem refuses names with dots.
pub fn link(device: &str) -> PathBuf {
    Path::new(LINKS).join(device.replace('.', "_"))
}

pub fn failure(device: &str) -> PathBuf {
    Path::new(FAILURES).join(device)
}

fn file_names(folder: &str) -> impl Iterator<Item = String> {
    fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok())
}

pub fn mice() -> Vec<Mouse> {
    let attached = file_names(LINKS).map(|name| Mouse::new(name.replace('_', "."), None));
    let failed = file_names(FAILURES).filter_map(|device| {
        let problem = fs::read_to_string(failure(&device)).ok()?;
        Some(Mouse::new(device, Some(problem)))
    });
    let mut mice: Vec<Mouse> = attached.chain(failed).collect();
    mice.sort_by(|a, b| a.device.cmp(&b.device));
    mice
}

#[derive(Debug)]
pub struct NotAtSeat;

impl fmt::Display for NotAtSeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("someone else is using this computer; your curve comes back when you switch back")
    }
}

impl std::error::Error for NotAtSeat {}

fn ensure_at_seat(path: &Path) -> anyhow::Result<()> {
    let owner = fs::metadata(path).with_context(|| format!("reading {}", path.display()))?.uid();
    // /proc/self belongs to the effective user.
    let me = fs::metadata("/proc/self").context("reading /proc/self")?.uid();
    if me != 0 && me != owner {
        return Err(NotAtSeat.into());
    }
    Ok(())
}

fn open(pin: &str, value_size: usize, flags: u32) -> anyhow::Result<MapHandle> {
    ensure_at_seat(Path::new(pin))?;
    let map = MapHandle::from_pinned_path_with_file_flags(pin, flags).with_context(|| format!("opening {pin}"))?;
    if map.value_size() as usize != value_size {
        bail!("the running engine is a different version; run `sudo /usr/lib/udev/mousecurve-engine attach-all`");
    }
    Ok(map)
}

fn open_params() -> anyhow::Result<MapHandle> {
    open(PARAMS_PIN, size_of::<Params>(), 0)
}

fn write(params: &Params, mice: &[(MouseId, MouseParams)]) -> anyhow::Result<()> {
    let map = open(MICE_PIN, size_of::<MouseParams>(), 0)?;
    for (id, mouse) in mice {
        map.update(bytemuck::bytes_of(id), bytemuck::bytes_of(mouse), MapFlags::ANY).context("updating the mice")?;
    }
    let stale: Vec<_> =
        map.keys().filter(|key| !mice.iter().any(|(id, _)| bytemuck::bytes_of(id) == key.as_slice())).collect();
    for key in stale {
        map.delete(&key).context("updating the mice")?;
    }
    open_params()?.update(&KEY, bytemuck::bytes_of(params), MapFlags::ANY).context("updating the curve")
}

pub fn apply(config: &Config) -> anyhow::Result<usize> {
    if !Path::new(PARAMS_PIN).exists() {
        return Ok(0);
    }
    let mut mice: Vec<(MouseId, MouseParams)> = Vec::new();
    for mouse in &config.mice {
        let id = MouseId::from(&mouse.identity);
        if !mice.iter().any(|(other, _)| *other == id) {
            mice.push((id, mouse.into()));
        }
    }
    write(&Params::new(config.profiles.current(), config.active), &mice)?;
    Ok(file_names(LINKS).count())
}

pub fn switch_off() -> anyhow::Result<()> {
    write(&Params::zeroed(), &[])
}

/// What the kernel program does right now, whatever the settings file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub active: bool,
    pub disabled: Vec<MouseId>,
}

impl From<&Config> for Applied {
    fn from(config: &Config) -> Self {
        let disabled = config.mice.iter().filter(|mouse| !mouse.enabled).map(|mouse| MouseId::from(&mouse.identity));
        Self { active: config.active, disabled: disabled.collect() }
    }
}

pub fn applied() -> anyhow::Result<Applied> {
    let params = open_params()?.lookup(&KEY, MapFlags::ANY)?.context("the params map is empty")?;
    let map = open(MICE_PIN, size_of::<MouseParams>(), 0)?;
    let mut disabled = Vec::new();
    for id in map.keys() {
        let mouse = map.lookup(&id, MapFlags::ANY).context("reading the mice")?;
        if mouse.is_some_and(|mouse| bytemuck::pod_read_unaligned::<MouseParams>(&mouse).enabled == 0) {
            disabled.push(bytemuck::pod_read_unaligned(&id));
        }
    }
    Ok(Applied { active: bytemuck::pod_read_unaligned::<Params>(&params).active != 0, disabled })
}

pub fn stats() -> anyhow::Result<Stats> {
    let map = open(STATS_PIN, size_of::<Stats>(), BPF_F_RDONLY)?;
    let value = map.lookup(&KEY, MapFlags::ANY)?.context("the stats map is empty")?;
    Ok(bytemuck::pod_read_unaligned(&value))
}

pub fn supported() -> bool {
    static SUPPORTED: LazyLock<bool> =
        LazyLock::new(|| Btf::from_vmlinux().is_ok_and(|btf| btf.type_by_name::<Struct>("hid_bpf_ops").is_some()));
    *SUPPORTED
}
