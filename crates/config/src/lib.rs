//! OS-independent configuration schema, atomic TOML persistence, portable-mode resolution,
//! and safe recovery when a config file is corrupted.

#![forbid(unsafe_code)]

use core::fmt;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use ime_core::{AppRule, InputMode, MacroTable, OutputStrategy, SessionConfig, ToggleHotkey};
use ime_engine::{EngineConfig, InputMethodKind, ToneStyle};
use serde::{Deserialize, Serialize};

/// Current configuration schema version.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Configuration file name.
pub const CONFIG_FILE_NAME: &str = "config.toml";

/// Macro table file name stored alongside `config.toml`.
pub const MACROS_FILE_NAME: &str = "macros.toml";

/// Remembered per-app V/E state file name stored alongside `config.toml`.
pub const STATE_FILE_NAME: &str = "state.toml";

/// Spell-check exception word list file name stored alongside `config.toml`.
pub const EXCEPTIONS_FILE_NAME: &str = "exceptions.txt";

/// Marker file next to the executable that enables portable mode.
pub const PORTABLE_MARKER_NAME: &str = "portable.flag";

/// Serializable input method choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigInputMethod {
    /// Telex input method.
    #[default]
    Telex,
    /// VNI input method.
    Vni,
}

impl From<ConfigInputMethod> for InputMethodKind {
    fn from(value: ConfigInputMethod) -> Self {
        match value {
            ConfigInputMethod::Telex => Self::Telex,
            ConfigInputMethod::Vni => Self::Vni,
        }
    }
}

impl From<InputMethodKind> for ConfigInputMethod {
    fn from(value: InputMethodKind) -> Self {
        match value {
            InputMethodKind::Telex => Self::Telex,
            InputMethodKind::Vni => Self::Vni,
        }
    }
}

/// Serializable tone placement rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigToneStyle {
    /// Traditional style (`hòa`, `thúy`).
    #[default]
    Old,
    /// Modern style (`hoà`, `thuý`).
    New,
}

impl From<ConfigToneStyle> for ToneStyle {
    fn from(value: ConfigToneStyle) -> Self {
        match value {
            ConfigToneStyle::Old => Self::Old,
            ConfigToneStyle::New => Self::New,
        }
    }
}

impl From<ToneStyle> for ConfigToneStyle {
    fn from(value: ToneStyle) -> Self {
        match value {
            ToneStyle::Old => Self::Old,
            ToneStyle::New => Self::New,
        }
    }
}

/// Serializable V/E toggle hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConfigToggleHotkey {
    /// `Ctrl+Shift` on release.
    #[default]
    #[serde(rename = "ctrl+shift")]
    CtrlShift,
    /// `Alt+Z` on press.
    #[serde(rename = "alt+z")]
    AltZ,
}

impl From<ConfigToggleHotkey> for ToggleHotkey {
    fn from(value: ConfigToggleHotkey) -> Self {
        match value {
            ConfigToggleHotkey::CtrlShift => Self::CtrlShift,
            ConfigToggleHotkey::AltZ => Self::AltZ,
        }
    }
}

impl From<ToggleHotkey> for ConfigToggleHotkey {
    fn from(value: ToggleHotkey) -> Self {
        match value {
            ToggleHotkey::CtrlShift => Self::CtrlShift,
            ToggleHotkey::AltZ => Self::AltZ,
        }
    }
}

/// Serializable V/E typing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigInputMode {
    /// Vietnamese typing enabled.
    #[default]
    Vietnamese,
    /// English passthrough.
    English,
}

impl From<ConfigInputMode> for InputMode {
    fn from(value: ConfigInputMode) -> Self {
        match value {
            ConfigInputMode::Vietnamese => Self::Vietnamese,
            ConfigInputMode::English => Self::English,
        }
    }
}

impl From<InputMode> for ConfigInputMode {
    fn from(value: InputMode) -> Self {
        match value {
            InputMode::Vietnamese => Self::Vietnamese,
            InputMode::English => Self::English,
        }
    }
}

/// `[general]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Active input method (`telex` or `vni`).
    pub input_method: ConfigInputMethod,
    /// Tone placement rule (`old` or `new`).
    pub tone_style: ConfigToneStyle,
    /// Hotkey to toggle V/E (`ctrl+shift` or `alt+z`).
    pub toggle_hotkey: ConfigToggleHotkey,
    /// Default global V/E mode on startup.
    pub default_mode: ConfigInputMode,
    /// Whether Typeon should start automatically at user login.
    pub autostart: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            input_method: ConfigInputMethod::Telex,
            tone_style: ConfigToneStyle::Old,
            toggle_hotkey: ConfigToggleHotkey::CtrlShift,
            default_mode: ConfigInputMode::Vietnamese,
            autostart: false,
        }
    }
}

/// Serializable per-app output strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigOutputStrategy {
    /// Default Backspace + Unicode replacement.
    #[default]
    Backspace,
    /// Sentinel character + extra Backspace for autocomplete inputs (Chrome, Edge, Excel).
    AutocompleteFix,
    /// `Shift+Left` selection + overwrite.
    ShiftLeft,
}

impl From<ConfigOutputStrategy> for OutputStrategy {
    fn from(value: ConfigOutputStrategy) -> Self {
        match value {
            ConfigOutputStrategy::Backspace => Self::Backspace,
            ConfigOutputStrategy::AutocompleteFix => Self::AutocompleteFix,
            ConfigOutputStrategy::ShiftLeft => Self::ShiftLeft,
        }
    }
}

impl From<OutputStrategy> for ConfigOutputStrategy {
    fn from(value: OutputStrategy) -> Self {
        match value {
            OutputStrategy::Backspace => Self::Backspace,
            OutputStrategy::AutocompleteFix => Self::AutocompleteFix,
            OutputStrategy::ShiftLeft => Self::ShiftLeft,
        }
    }
}

/// `[[apps]]` entry in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRuleConfig {
    /// Target executable name (e.g. `"Code.exe"`), matched case-insensitively.
    pub process: String,
    /// When `true`, Vietnamese typing is always disabled for this app.
    #[serde(default)]
    pub excluded: bool,
    /// Optional explicit V/E mode for this app.
    #[serde(default)]
    pub mode: Option<ConfigInputMode>,
    /// Optional per-application text output strategy (`backspace`, `autocomplete_fix`, `shift_left`).
    #[serde(default)]
    pub output_strategy: Option<ConfigOutputStrategy>,
}

/// `[typing]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TypingConfig {
    /// Validate syllables against Vietnamese spelling rules.
    pub spell_check: bool,
    /// Restore raw keystrokes when a word is invalid (or incomplete at commit).
    pub restore_invalid: bool,
    /// Enable text-expansion macros.
    pub macro_enabled: bool,
    /// Allow macros to expand in English mode as well (never in password fields).
    pub macro_in_english_mode: bool,
}

impl Default for TypingConfig {
    fn default() -> Self {
        Self {
            spell_check: true,
            restore_invalid: true,
            macro_enabled: true,
            macro_in_english_mode: false,
        }
    }
}

/// Top-level `config.toml` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Schema version number (currently `1`).
    pub schema_version: u32,
    /// General user preferences.
    pub general: GeneralConfig,
    /// Typing behavior preferences (spell checking, restore).
    pub typing: TypingConfig,
    /// Per-application typing rules.
    pub apps: Vec<AppRuleConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            general: GeneralConfig::default(),
            typing: TypingConfig::default(),
            apps: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Converts this persistent configuration into a runtime [`SessionConfig`] with empty
    /// exception and macro tables.
    #[must_use]
    pub fn to_session_config(&self) -> SessionConfig {
        self.to_session_config_with_data(Vec::new(), MacroTable::new())
    }

    /// Converts this persistent configuration into a runtime [`SessionConfig`], attaching
    /// loaded spell-check `exceptions` and `macros`.
    #[must_use]
    pub fn to_session_config_with_data(
        &self,
        exceptions: Vec<String>,
        macros: MacroTable,
    ) -> SessionConfig {
        SessionConfig {
            engine: EngineConfig {
                input_method: self.general.input_method.into(),
                tone_style: self.general.tone_style.into(),
                spell_check: self.typing.spell_check,
                restore_invalid: self.typing.restore_invalid,
                exceptions,
            },
            default_mode: self.general.default_mode.into(),
            toggle_hotkey: self.general.toggle_hotkey.into(),
            app_rules: self
                .apps
                .iter()
                .map(|r| AppRule {
                    process_name: r.process.clone(),
                    excluded: r.excluded,
                    mode: r.mode.map(Into::into),
                    output_strategy: r.output_strategy.map(Into::into),
                })
                .collect(),
            macro_enabled: self.typing.macro_enabled,
            macro_in_english_mode: self.typing.macro_in_english_mode,
            macros,
        }
    }
}

/// Outcome of loading `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// Configuration was parsed and validated from disk.
    Loaded(AppConfig),
    /// No config file existed yet; defaults were returned.
    CreatedDefault(AppConfig),
    /// The existing file was corrupted or had an unsupported `schema_version`;
    /// the broken file was preserved at `backup_path` and defaults were returned.
    RecoveredFromCorrupt {
        /// Safe default configuration to use.
        config: AppConfig,
        /// Path where the broken file was preserved (if moving succeeded).
        backup_path: Option<PathBuf>,
        /// Human-readable reason for recovery.
        reason: String,
    },
}

impl LoadOutcome {
    /// Consumes the outcome and returns the effective [`AppConfig`].
    #[must_use]
    pub fn into_config(self) -> AppConfig {
        match self {
            Self::Loaded(cfg)
            | Self::CreatedDefault(cfg)
            | Self::RecoveredFromCorrupt { config: cfg, .. } => cfg,
        }
    }
}

/// Errors returned while saving `config.toml`.
#[derive(Debug)]
pub enum ConfigError {
    /// Failed to serialize configuration to TOML.
    Serialize(String),
    /// Failed to perform filesystem I/O.
    Io(std::io::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serialize(msg) => write!(f, "failed to serialize config: {msg}"),
            Self::Io(err) => write!(f, "config I/O error: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Resolves the `config.toml` path, honoring portable mode when either `config.toml`
/// or `portable.flag` exists next to the executable.
#[must_use]
pub fn resolve_config_path(exe_dir: Option<&Path>, appdata_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = exe_dir {
        let portable_cfg = dir.join(CONFIG_FILE_NAME);
        let portable_flag = dir.join(PORTABLE_MARKER_NAME);
        if portable_cfg.exists() || portable_flag.exists() {
            return portable_cfg;
        }
    }

    if let Some(appdata) = appdata_dir {
        return appdata.join("Typeon").join(CONFIG_FILE_NAME);
    }

    PathBuf::from(CONFIG_FILE_NAME)
}

/// Loads `config.toml` from `path`. If the file is missing, returns defaults.
/// If the file is unreadable, invalid TOML, or has an unsupported `schema_version`,
/// preserves the broken file at `<path>.broken` and returns defaults.
#[must_use]
pub fn load_config(path: &Path) -> LoadOutcome {
    if !path.exists() {
        return LoadOutcome::CreatedDefault(AppConfig::default());
    }

    let raw = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            return recover_corrupt(path, format!("could not read config file: {err}"));
        }
    };

    let parsed: AppConfig = match toml::from_str(&raw) {
        Ok(cfg) => cfg,
        Err(err) => {
            return recover_corrupt(path, format!("invalid TOML syntax: {err}"));
        }
    };

    if parsed.schema_version != CURRENT_SCHEMA_VERSION {
        return recover_corrupt(
            path,
            format!(
                "unsupported schema_version {} (expected {})",
                parsed.schema_version, CURRENT_SCHEMA_VERSION
            ),
        );
    }

    LoadOutcome::Loaded(parsed)
}

fn recover_corrupt(path: &Path, reason: String) -> LoadOutcome {
    let backup = backup_path_for(path);
    let preserved = fs::rename(path, &backup).ok().map(|()| backup);
    LoadOutcome::RecoveredFromCorrupt {
        config: AppConfig::default(),
        backup_path: preserved,
        reason,
    }
}

fn backup_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".broken");
    PathBuf::from(os)
}

fn temp_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

/// Atomically writes `config` to `path` by writing and syncing a sibling `.tmp` file
/// before renaming it into place.
pub fn save_config(path: &Path, config: &AppConfig) -> Result<(), ConfigError> {
    let serialized =
        toml::to_string_pretty(config).map_err(|e| ConfigError::Serialize(e.to_string()))?;

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(ConfigError::Io)?;
    }

    let tmp_path = temp_path_for(path);
    {
        let mut file = File::create(&tmp_path).map_err(ConfigError::Io)?;
        file.write_all(serialized.as_bytes())
            .map_err(ConfigError::Io)?;
        file.sync_all().map_err(ConfigError::Io)?;
    }

    fs::rename(&tmp_path, path).map_err(ConfigError::Io)?;
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct MacrosFile {
    #[serde(default)]
    macros: BTreeMap<String, String>,
}

/// Loads `macros.toml` from `path`. Missing or unreadable files return an empty [`MacroTable`].
#[must_use]
pub fn load_macros(path: &Path) -> MacroTable {
    let Ok(raw) = fs::read_to_string(path) else {
        return MacroTable::new();
    };
    let Ok(parsed) = toml::from_str::<MacrosFile>(&raw) else {
        return MacroTable::new();
    };
    let mut table = MacroTable::new();
    for (k, v) in parsed.macros {
        table.insert(k, v);
    }
    table
}

/// Atomically writes `table` to `macros.toml` at `path`.
pub fn save_macros(path: &Path, table: &MacroTable) -> Result<(), ConfigError> {
    let mut map = BTreeMap::new();
    for (k, v) in table.iter() {
        map.insert(k.to_string(), v.to_string());
    }
    let doc = MacrosFile { macros: map };
    let serialized =
        toml::to_string_pretty(&doc).map_err(|e| ConfigError::Serialize(e.to_string()))?;

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(ConfigError::Io)?;
    }

    let tmp_path = temp_path_for(path);
    {
        let mut file = File::create(&tmp_path).map_err(ConfigError::Io)?;
        file.write_all(serialized.as_bytes())
            .map_err(ConfigError::Io)?;
        file.sync_all().map_err(ConfigError::Io)?;
    }

    fs::rename(&tmp_path, path).map_err(ConfigError::Io)?;
    Ok(())
}

/// Loads line-separated spell-check exception words from `exceptions.txt`
/// (blank lines and `#` comments are ignored).
#[must_use]
pub fn load_exceptions(path: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(ToString::to_string)
        .collect()
}

/// Atomically writes spell-check exception words to `exceptions.txt` at `path`.
pub fn save_exceptions(path: &Path, words: &[String]) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(ConfigError::Io)?;
    }

    let mut content = String::from("# Custom Vietnamese spell-check exceptions (one per line)\n");
    for word in words {
        let trimmed = word.trim();
        if !trimmed.is_empty() {
            content.push_str(trimmed);
            content.push('\n');
        }
    }

    let tmp_path = temp_path_for(path);
    {
        let mut file = File::create(&tmp_path).map_err(ConfigError::Io)?;
        file.write_all(content.as_bytes())
            .map_err(ConfigError::Io)?;
        file.sync_all().map_err(ConfigError::Io)?;
    }

    fs::rename(&tmp_path, path).map_err(ConfigError::Io)?;
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    remembered_modes: BTreeMap<String, ConfigInputMode>,
}

/// Loads remembered per-app V/E modes from `state.toml`. Missing or invalid files return empty.
#[must_use]
pub fn load_state(path: &Path) -> HashMap<String, InputMode> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(parsed) = toml::from_str::<StateFile>(&raw) else {
        return HashMap::new();
    };
    parsed
        .remembered_modes
        .into_iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into()))
        .collect()
}

/// Atomically writes remembered per-app V/E modes to `state.toml` at `path`.
pub fn save_state(path: &Path, modes: &HashMap<String, InputMode>) -> Result<(), ConfigError> {
    let mut map = BTreeMap::new();
    for (k, &v) in modes {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            map.insert(trimmed.to_ascii_lowercase(), v.into());
        }
    }
    let doc = StateFile {
        remembered_modes: map,
    };
    let serialized =
        toml::to_string_pretty(&doc).map_err(|e| ConfigError::Serialize(e.to_string()))?;

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(ConfigError::Io)?;
    }

    let tmp_path = temp_path_for(path);
    {
        let mut file = File::create(&tmp_path).map_err(ConfigError::Io)?;
        file.write_all(serialized.as_bytes())
            .map_err(ConfigError::Io)?;
        file.sync_all().map_err(ConfigError::Io)?;
    }

    fs::rename(&tmp_path, path).map_err(ConfigError::Io)?;
    Ok(())
}
