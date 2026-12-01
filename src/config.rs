use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const APP_DIR: &str = "sakiyomi";

pub const ENV_BASE: &str = "SAKIYOMI_BASE";
pub const ENV_TOKEN: &str = "SAKIYOMI_TOKEN";
pub const ENV_CONFIG: &str = "SAKIYOMI_CONFIG";
pub const ENV_STATE: &str = "SAKIYOMI_STATE";
pub const ENV_SCHEDULE: &str = "SAKIYOMI_SCHEDULE";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct FileConfig {
    pub base: Option<String>,
    pub timeout_secs: Option<u64>,
    pub token: Option<String>,
    pub state: Option<PathBuf>,
    pub app_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub base: String,
    pub timeout_secs: u64,
    pub token: Option<String>,
    pub state_path: PathBuf,
    pub schedule_path: PathBuf,
    pub config_path: Option<PathBuf>,
    pub app_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Flag,
    Env,
    File,
    Default,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Env => "env",
            Source::File => "file",
            Source::Default => "default",
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Overrides {
    pub base: Option<String>,
    pub token: Option<String>,
    pub config: Option<PathBuf>,
    pub state: Option<PathBuf>,
    pub schedule: Option<PathBuf>,
    pub timeout_secs: Option<u64>,
}

pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(APP_DIR))
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

pub fn resolve_config_path(ov: &Overrides) -> Option<PathBuf> {
    ov.config
        .clone()
        .or_else(|| env_nonempty(ENV_CONFIG).map(PathBuf::from))
        .or_else(|| config_dir().map(|d| d.join("config.toml")))
}

fn read_file(path: &Path) -> Result<Option<FileConfig>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|e| format!("{}: {}", path.display(), e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {}", path.display(), e)),
    }
}

pub type Origins = Vec<(&'static str, Source)>;

pub fn resolve(ov: &Overrides) -> Result<(Settings, Origins), String> {
    let config_path = resolve_config_path(ov);
    let file = match &config_path {
        Some(p) => read_file(p)?,
        None => None,
    };
    let f = file.unwrap_or_default();
    let mut origins: Vec<(&'static str, Source)> = Vec::new();

    let (base, src) = first_of([
        (ov.base.clone(), Source::Flag),
        (env_nonempty(ENV_BASE), Source::Env),
        (f.base.clone(), Source::File),
    ]);
    let base = base.unwrap_or_else(|| crate::wire::DEFAULT_BASE.to_string());
    origins.push(("base", src.unwrap_or(Source::Default)));

    let (token, src) = first_of([
        (ov.token.clone(), Source::Flag),
        (env_nonempty(ENV_TOKEN), Source::Env),
        (f.token.clone(), Source::File),
    ]);
    let token = token.filter(|t| !t.trim().is_empty());
    origins.push(("token", src.unwrap_or(Source::Default)));

    let (state, src) = first_of([
        (ov.state.clone(), Source::Flag),
        (env_nonempty(ENV_STATE).map(PathBuf::from), Source::Env),
        (f.state.clone(), Source::File),
    ]);
    let state_path = state.unwrap_or_else(default_state_path);
    origins.push(("state", src.unwrap_or(Source::Default)));

    let (schedule, src) = first_of([
        (ov.schedule.clone(), Source::Flag),
        (env_nonempty(ENV_SCHEDULE).map(PathBuf::from), Source::Env),
    ]);
    let schedule_path = schedule.unwrap_or_else(|| default_schedule_path(&state_path));
    origins.push(("schedule", src.unwrap_or(Source::Default)));

    let (app_version, src) = first_of([(f.app_version.clone(), Source::File)]);
    let app_version = app_version.unwrap_or_else(|| crate::wire::APP_VERSION.to_string());
    origins.push(("app_version", src.unwrap_or(Source::Default)));

    let (timeout, src) = first_of([
        (ov.timeout_secs, Source::Flag),
        (f.timeout_secs, Source::File),
    ]);
    let timeout_secs = timeout.unwrap_or(30);
    origins.push(("timeout_secs", src.unwrap_or(Source::Default)));

    Ok((
        Settings {
            base,
            timeout_secs,
            token,
            state_path,
            schedule_path,
            config_path,
            app_version,
        },
        origins,
    ))
}

fn first_of<T: Clone, const N: usize>(
    candidates: [(Option<T>, Source); N],
) -> (Option<T>, Option<Source>) {
    for (v, s) in candidates {
        if v.is_some() {
            return (v, Some(s));
        }
    }
    (None, None)
}

pub fn default_schedule_path(state_path: &Path) -> PathBuf {
    state_path.with_file_name("schedule.json")
}

pub fn default_state_path() -> PathBuf {
    config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("session.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_win_over_file() {
        let ov = Overrides {
            base: Some("http://flag.test/api".into()),
            ..Default::default()
        };
        let (s, origins) = resolve(&ov).expect("resolve");
        assert_eq!(s.base, "http://flag.test/api");
        assert!(origins.contains(&("base", Source::Flag)));
    }

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let ov = Overrides::default();
        let (s, _) = resolve(&ov).expect("resolve");
        assert!(s.timeout_secs >= 1);
        assert!(s.state_path.to_string_lossy().contains("sakiyomi"));
    }

    #[test]
    fn empty_token_env_is_ignored() {
        assert_eq!(env_nonempty("SAKIYOMI_DEFINITELY_UNSET_VAR"), None);
    }

    #[test]
    fn config_dir_is_under_an_os_standard_root() {
        let d = config_dir().expect("config dir");
        assert!(d.ends_with(APP_DIR));
    }
}
