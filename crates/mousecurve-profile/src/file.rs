use crate::{Settings, SettingsError};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DIRECTORY_NAME: &str = "mousecurve";
pub const FILE_NAME: &str = "settings.toml";

#[derive(Debug, Error)]
pub enum FileError {
    #[error("neither XDG_CONFIG_HOME nor HOME is set")]
    NoConfigDirectory,
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Settings { path: PathBuf, source: SettingsError },
}

fn absolute_variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

pub fn settings_directory() -> Result<PathBuf, FileError> {
    absolute_variable("XDG_CONFIG_HOME")
        .or_else(|| absolute_variable("HOME").map(|home| home.join(".config")))
        .map(|config| config.join(DIRECTORY_NAME))
        .ok_or(FileError::NoConfigDirectory)
}

pub fn settings_path() -> Result<PathBuf, FileError> {
    settings_directory().map(|directory| directory.join(FILE_NAME))
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self, FileError> {
        match fs::read_to_string(path) {
            Ok(text) => Settings::parse(&text).map_err(|source| FileError::Settings { path: path.into(), source }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(source) => Err(FileError::Io { path: path.into(), source }),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), FileError> {
        let io_error = |source| FileError::Io { path: path.into(), source };
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(io_error)?;
        }
        let temporary = path.with_extension("toml.new");
        let mut file = fs::File::create(&temporary).map_err(io_error)?;
        file.write_all(self.to_toml().as_bytes()).and_then(|()| file.sync_all()).map_err(io_error)?;
        fs::rename(&temporary, path).map_err(io_error)
    }
}
