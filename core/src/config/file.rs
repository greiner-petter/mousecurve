use super::{Config, MouseIdentity, MouseSettings};
use crate::accel::{AccelArgs, CapMode, DeviceTiming, Mode, Profile};
use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: u32 = 1;

fn changed<T: PartialEq + Clone>(value: &T, default: &T) -> Option<T> {
    (value != default).then(|| value.clone())
}

/// A table of optional settings, each read from and written to a place in `$target`; unset means the default.
macro_rules! settings {
    ($name:ident for $target:ty { $($key:ident: $type:ty = $($path:ident).+),* $(,)? }) => {
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name {
            $(
                #[serde(skip_serializing_if = "Option::is_none")]
                $key: Option<$type>,
            )*
        }

        impl $name {
            fn read(value: &$target, default: &$target) -> Self {
                Self { $($key: changed(&value.$($path).+, &default.$($path).+),)* }
            }

            fn write(&self, value: &mut $target) {
                $(
                    if let Some(setting) = &self.$key {
                        value.$($path).+ = setting.clone();
                    }
                )*
            }
        }
    };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Off {}

settings!(Classic for AccelArgs {
    gain: bool = gain,
    acceleration: f64 = acceleration,
    power: f64 = exponent_classic,
    speed_offset: f64 = input_offset,
    cap: CapMode = cap_mode,
    cap_speed: f64 = cap.x,
    cap_sensitivity: f64 = cap.y,
});
settings!(Natural for AccelArgs {
    gain: bool = gain,
    decay_rate: f64 = decay_rate,
    limit: f64 = limit,
    speed_offset: f64 = input_offset,
});
settings!(Synchronous for AccelArgs {
    gain: bool = gain,
    sync_speed: f64 = sync_speed,
    gamma: f64 = gamma,
    smoothness: f64 = smooth,
    motivity: f64 = motivity,
});
settings!(Power for AccelArgs {
    gain: bool = gain,
    scale: f64 = scale,
    exponent: f64 = exponent_power,
    sensitivity_offset: f64 = output_offset,
    cap: CapMode = cap_mode,
    cap_speed: f64 = cap.x,
    cap_sensitivity: f64 = cap.y,
});
settings!(Jump for AccelArgs {
    gain: bool = gain,
    jump_speed: f64 = cap.x,
    jump_sensitivity: f64 = cap.y,
    smoothness: f64 = smooth,
});
settings!(Lookup for AccelArgs {
    gain: bool = gain,
    points: Vec<[f64; 2]> = lookup_points,
});
settings!(Motivity for AccelArgs {
    gain: bool = gain,
    growth_rate: f64 = growth_rate,
    motivity: f64 = motivity,
    midpoint: f64 = midpoint,
});

macro_rules! curves {
    ($($mode:ident),* $(,)?) => {
        /// Each curve type takes only its own settings.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum Curve {
            Off(Off),
            $($mode($mode),)*
        }

        impl Curve {
            fn read(args: &AccelArgs) -> Self {
                let default = AccelArgs::default();
                let mut curve = match args.mode {
                    Mode::NoAccel => Curve::Off(Off {}),
                    $(Mode::$mode => Curve::$mode($mode::read(args, &default)),)*
                };
                curve.drop_unused_cap(args.cap_mode);
                curve
            }

            fn args(&self) -> AccelArgs {
                let mut args = AccelArgs::default();
                args.mode = match self {
                    Curve::Off(_) => Mode::NoAccel,
                    $(
                        Curve::$mode(curve) => {
                            curve.write(&mut args);
                            Mode::$mode
                        }
                    )*
                };
                args
            }
        }
    };
}

curves!(Classic, Natural, Synchronous, Power, Jump, Lookup, Motivity);

impl Curve {
    /// A cap's speed or sensitivity matters only when the cap uses it.
    fn drop_unused_cap(&mut self, mode: CapMode) {
        let (speed, sensitivity) = match self {
            Curve::Classic(curve) => (&mut curve.cap_speed, &mut curve.cap_sensitivity),
            Curve::Power(curve) => (&mut curve.cap_speed, &mut curve.cap_sensitivity),
            _ => return,
        };
        match mode {
            CapMode::Output => *speed = None,
            CapMode::Input => *sensitivity = None,
            CapMode::InputOutput => {}
        }
    }
}

settings!(Direction for Profile {
    vertical: f64 = yx_ratio,
    left_vs_right: f64 = lr_ratio,
    up_vs_down: f64 = ud_ratio,
    rotation: f64 = rotation_degrees,
    angle_snapping: f64 = snap_degrees,
});
settings!(Smoothing for Profile {
    speed: f64 = speed.input_smooth_halflife,
    sensitivity: f64 = speed.scale_smooth_halflife,
    pointer: f64 = speed.output_smooth_halflife,
});
settings!(SpeedLimits for Profile {
    minimum: f64 = speed_min,
    maximum: f64 = speed_max,
});
settings!(Anisotropy for Profile {
    horizontal_speed: f64 = domain_weights.x,
    vertical_speed: f64 = domain_weights.y,
    distance_norm: f64 = speed.lp_norm,
    horizontal_acceleration: f64 = range_weights.x,
    vertical_acceleration: f64 = range_weights.y,
});

fn unless_default<T: Default + PartialEq>(table: T) -> Option<T> {
    (table != T::default()).then_some(table)
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    sensitivity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    curve: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    horizontal: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vertical: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smoothing: Option<Smoothing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_limits: Option<SpeedLimits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    anisotropy: Option<Anisotropy>,
}

impl ProfileFile {
    fn read(profile: &Profile) -> Self {
        let default = Profile::default();
        let separate = !profile.speed.whole;
        let linked = Curve::read(&profile.accel_x);
        Self {
            sensitivity: changed(&profile.sensitivity, &default.sensitivity),
            curve: (!separate && linked != Curve::Off(Off {})).then_some(linked),
            horizontal: separate.then(|| Curve::read(&profile.accel_x)),
            vertical: separate.then(|| Curve::read(&profile.accel_y)),
            direction: unless_default(Direction::read(profile, &default)),
            smoothing: unless_default(Smoothing::read(profile, &default)),
            speed_limits: unless_default(SpeedLimits::read(profile, &default)),
            anisotropy: unless_default(Anisotropy::read(profile, &default)),
        }
    }

    fn profile(&self) -> anyhow::Result<Profile> {
        let mut profile = Profile::default();
        if let Some(sensitivity) = self.sensitivity {
            profile.sensitivity = sensitivity;
        }
        let off = || Curve::Off(Off {});
        match (&self.curve, &self.horizontal, &self.vertical) {
            (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
                bail!("has both curve and horizontal or vertical; use curve, or horizontal and vertical")
            }
            (curve, None, None) => profile.accel_x = curve.clone().unwrap_or_else(off).args(),
            (None, horizontal, vertical) => {
                profile.speed.whole = false;
                profile.accel_x = horizontal.clone().unwrap_or_else(off).args();
                profile.accel_y = vertical.clone().unwrap_or_else(off).args();
            }
        }
        self.direction.as_ref().inspect(|table| table.write(&mut profile));
        self.smoothing.as_ref().inspect(|table| table.write(&mut profile));
        self.speed_limits.as_ref().inspect(|table| table.write(&mut profile));
        self.anisotropy.as_ref().inspect(|table| table.write(&mut profile));
        Ok(profile)
    }
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MouseFile {
    id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dpi: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    polling_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lock_to_polling_rate: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_time_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_time_ms: Option<f64>,
}

fn parse_id(id: &str) -> Option<(u16, u16)> {
    let (vendor, product) = id.split_once(':')?;
    let hex = |part: &str| (part.len() == 4).then(|| u16::from_str_radix(part, 16).ok()).flatten();
    Some((hex(vendor)?, hex(product)?))
}

impl MouseFile {
    fn read(mouse: &MouseSettings) -> Option<Self> {
        let (timing, default) = (&mouse.timing, DeviceTiming::default());
        let MouseIdentity { name, vendor, product } = &mouse.identity;
        let file = Self {
            id: format!("{vendor:04x}:{product:04x}"),
            name: name.clone(),
            enabled: changed(&mouse.enabled, &true),
            dpi: changed(&timing.dpi, &default.dpi),
            polling_rate: changed(&timing.polling_rate, &default.polling_rate),
            lock_to_polling_rate: changed(&timing.lock_to_polling_rate, &default.lock_to_polling_rate),
            min_time_ms: changed(&timing.time_min_ms, &default.time_min_ms),
            max_time_ms: changed(&timing.time_max_ms, &default.time_max_ms),
        };
        let unchanged = Self { id: file.id.clone(), name: file.name.clone(), ..Self::default() };
        (file != unchanged).then_some(file)
    }

    fn mouse(&self) -> anyhow::Result<MouseSettings> {
        let (vendor, product) = parse_id(&self.id)
            .with_context(|| format!("id \"{}\" is not a vendor and product like \"046d:c094\"", self.id))?;
        let default = DeviceTiming::default();
        Ok(MouseSettings {
            identity: MouseIdentity { name: self.name.clone(), vendor, product },
            enabled: self.enabled.unwrap_or(true),
            timing: DeviceTiming {
                dpi: self.dpi.unwrap_or(default.dpi),
                polling_rate: self.polling_rate.unwrap_or(default.polling_rate),
                lock_to_polling_rate: self.lock_to_polling_rate.unwrap_or(default.lock_to_polling_rate),
                time_min_ms: self.min_time_ms.unwrap_or(default.time_min_ms),
                time_max_ms: self.max_time_ms.unwrap_or(default.time_max_ms),
            },
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    #[serde(default = "current_version")]
    version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    profiles: BTreeMap<String, ProfileFile>,
    #[serde(default, rename = "mouse", skip_serializing_if = "Vec::is_empty")]
    mice: Vec<MouseFile>,
}

fn current_version() -> u32 {
    VERSION
}

impl File {
    pub fn read(config: &Config) -> Self {
        Self {
            version: VERSION,
            active: (!config.active).then_some(false),
            profile: None,
            profiles: BTreeMap::from([(config.profile.clone(), ProfileFile::read(&config.curve))]),
            mice: config.mice.iter().filter_map(MouseFile::read).collect(),
        }
    }

    pub fn config(&self) -> anyhow::Result<Config> {
        if self.version > VERSION {
            bail!("the file is version {}, from a newer mousecurve that reads up to version {VERSION}", self.version);
        }
        if self.version != VERSION {
            bail!("there is no version {}; this mousecurve reads version {VERSION}", self.version);
        }
        if self.profiles.len() > 1 {
            bail!("there are {} profiles, and mousecurve can use only one so far", self.profiles.len());
        }
        let empty = ProfileFile::default();
        let (name, profile) = match self.profiles.iter().next() {
            Some((name, profile)) => (name.clone(), profile),
            None => (Config::default().profile, &empty),
        };
        if let Some(wanted) = &self.profile
            && *wanted != name
        {
            bail!("profile = \"{wanted}\", but there is no [profiles.{wanted}]");
        }
        let curve = profile.profile().with_context(|| format!("profiles.{name}"))?;
        let mice = self
            .mice
            .iter()
            .enumerate()
            .map(|(index, mouse)| mouse.mouse().with_context(|| format!("mouse {}", index + 1)))
            .collect::<anyhow::Result<_>>()?;
        Ok(Config { active: self.active.unwrap_or(true), profile: name, curve, mice })
    }
}
