use crate::accel::Profile;
use anyhow::{Context, bail, ensure};
use std::collections::BTreeMap;

const DEFAULT_NAME: &str = "Default";

/// The profile in use is always one of `all`.
#[derive(Clone, Debug, PartialEq)]
pub struct Profiles {
    name: String,
    all: BTreeMap<String, Profile>,
}

impl Default for Profiles {
    fn default() -> Self {
        let name = DEFAULT_NAME.to_owned();
        Self { all: BTreeMap::from([(name.clone(), Profile::default())]), name }
    }
}

impl Profiles {
    pub(super) fn new(all: BTreeMap<String, Profile>, wanted: Option<&str>) -> anyhow::Result<Self> {
        let name = match (wanted, all.len()) {
            (Some(name), _) => name.to_owned(),
            (None, 0) => return Ok(Self::default()),
            (None, 1) => all.keys().next().cloned().unwrap_or_default(),
            (None, count) => bail!("there are {count} profiles; choose one with profile = \"name\""),
        };
        ensure!(all.contains_key(&name), "profile = \"{name}\", but there is no [profiles.{name}]");
        Ok(Self { name, all })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn current(&self) -> &Profile {
        &self.all[&self.name]
    }

    pub fn current_mut(&mut self) -> &mut Profile {
        self.all.get_mut(&self.name).expect("the profile in use exists")
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &Profile)> {
        self.all.iter().map(|(name, profile)| (name.as_str(), profile))
    }

    pub fn select(&mut self, name: &str) -> anyhow::Result<()> {
        ensure!(self.all.contains_key(name), "there is no profile \"{name}\"");
        self.name = name.to_owned();
        Ok(())
    }

    pub fn add(&mut self, wanted: &str, profile: Profile) -> String {
        let mut name = wanted.to_owned();
        let mut number = 2;
        while self.all.contains_key(&name) {
            name = format!("{wanted} {number}");
            number += 1;
        }
        self.all.insert(name.clone(), profile);
        name
    }

    /// Takes the place of a profile by that name only if nothing is lost.
    pub(super) fn import(&mut self, name: &str, profile: Profile) -> String {
        match self.all.get_mut(name) {
            Some(own) if *own == profile || *own == Profile::default() => {
                *own = profile;
                name.to_owned()
            }
            _ => self.add(name, profile),
        }
    }

    pub fn rename(&mut self, from: &str, to: &str) -> anyhow::Result<()> {
        ensure!(from == to || !self.all.contains_key(to), "there is already a profile \"{to}\"");
        let profile = self.all.remove(from).with_context(|| format!("there is no profile \"{from}\""))?;
        self.all.insert(to.to_owned(), profile);
        if self.name == from {
            self.name = to.to_owned();
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> anyhow::Result<()> {
        ensure!(name != self.name, "\"{name}\" is in use; switch to another profile first");
        self.all.remove(name).map(drop).with_context(|| format!("there is no profile \"{name}\""))
    }
}
