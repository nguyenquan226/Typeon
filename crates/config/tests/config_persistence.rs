//! Tests for M2.5: atomic TOML config save/load, corrupted file recovery with backup,
//! schema_version validation, and portable vs AppData path resolution.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ime_config::{
    AppConfig, AppRuleConfig, CONFIG_FILE_NAME, ConfigInputMethod, ConfigInputMode,
    ConfigOutputStrategy, ConfigToggleHotkey, ConfigToneStyle, EXCEPTIONS_FILE_NAME, LoadOutcome,
    MACROS_FILE_NAME, PORTABLE_MARKER_NAME, STATE_FILE_NAME, load_config, load_exceptions,
    load_macros, load_state, resolve_config_path, save_config, save_exceptions, save_macros,
    save_state,
};
use ime_core::{InputMode, MacroTable, OutputStrategy, ToggleHotkey};
use ime_engine::{InputMethodKind, ToneStyle};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "typeon_cfg_test_{label}_{}_{nanos}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn missing_file_returns_default_and_atomic_save_roundtrips() {
    let tmp = TempDirGuard::new("roundtrip");
    let path = tmp.0.join("nested").join(CONFIG_FILE_NAME);

    let first = load_config(&path);
    assert!(matches!(first, LoadOutcome::CreatedDefault(_)));

    let mut cfg = AppConfig::default();
    cfg.general.input_method = ConfigInputMethod::Vni;
    cfg.general.tone_style = ConfigToneStyle::New;
    cfg.general.toggle_hotkey = ConfigToggleHotkey::AltZ;
    cfg.general.default_mode = ConfigInputMode::English;
    cfg.general.autostart = true;
    cfg.typing.spell_check = false;
    cfg.typing.restore_invalid = false;
    cfg.apps.push(AppRuleConfig {
        process: "Code.exe".to_string(),
        excluded: false,
        mode: Some(ConfigInputMode::English),
        output_strategy: Some(ConfigOutputStrategy::AutocompleteFix),
    });

    assert!(save_config(&path, &cfg).is_ok());

    // Ensure no leftover .tmp file remains after atomic rename.
    let tmp_file = tmp.0.join("nested").join("config.toml.tmp");
    assert!(!tmp_file.exists());

    let loaded = load_config(&path);
    assert_eq!(loaded, LoadOutcome::Loaded(cfg.clone()));

    let session_cfg = cfg.to_session_config();
    assert_eq!(session_cfg.engine.input_method, InputMethodKind::Vni);
    assert_eq!(session_cfg.engine.tone_style, ToneStyle::New);
    assert!(!session_cfg.engine.spell_check);
    assert!(!session_cfg.engine.restore_invalid);
    assert_eq!(session_cfg.toggle_hotkey, ToggleHotkey::AltZ);
    assert_eq!(session_cfg.default_mode, InputMode::English);
    assert_eq!(session_cfg.app_rules.len(), 1);
    assert_eq!(
        session_cfg
            .app_rules
            .first()
            .and_then(|r| r.output_strategy),
        Some(OutputStrategy::AutocompleteFix)
    );
}

#[test]
fn corrupted_toml_is_backed_up_and_recovers_to_default() {
    let tmp = TempDirGuard::new("corrupt");
    let path = tmp.0.join(CONFIG_FILE_NAME);
    let bad_content = "schema_version = [not valid toml";
    assert!(fs::write(&path, bad_content).is_ok());

    let outcome = load_config(&path);
    match outcome {
        LoadOutcome::RecoveredFromCorrupt {
            config,
            backup_path,
            reason,
        } => {
            assert_eq!(config, AppConfig::default());
            assert!(reason.contains("TOML"));
            let Some(backup) = backup_path else {
                assert!(backup_path.is_some(), "expected backup path");
                return;
            };
            assert!(backup.exists());
            assert_eq!(
                fs::read_to_string(&backup).ok().as_deref(),
                Some(bad_content)
            );
        }
        other => assert!(
            matches!(other, LoadOutcome::RecoveredFromCorrupt { .. }),
            "expected recovery, got {other:?}"
        ),
    }
}

#[test]
fn unsupported_schema_version_triggers_recovery() {
    let tmp = TempDirGuard::new("schema");
    let path = tmp.0.join(CONFIG_FILE_NAME);
    assert!(fs::write(&path, "schema_version = 999\n").is_ok());

    let outcome = load_config(&path);
    assert!(matches!(
        outcome,
        LoadOutcome::RecoveredFromCorrupt {
            backup_path: Some(_),
            ..
        }
    ));
}

#[test]
fn resolve_config_path_prefers_portable_over_appdata() {
    let tmp = TempDirGuard::new("portable");
    let exe_dir = tmp.0.join("bin");
    let appdata = tmp.0.join("appdata");
    let _ = fs::create_dir_all(&exe_dir);
    let _ = fs::create_dir_all(&appdata);

    // Without portable marker -> uses AppData\Typeon\config.toml.
    let normal = resolve_config_path(Some(&exe_dir), Some(&appdata));
    assert_eq!(normal, appdata.join("Typeon").join(CONFIG_FILE_NAME));

    // With portable.flag next to executable -> uses exe_dir\config.toml.
    assert!(fs::write(exe_dir.join(PORTABLE_MARKER_NAME), "").is_ok());
    let portable = resolve_config_path(Some(&exe_dir), Some(&appdata));
    assert_eq!(portable, exe_dir.join(CONFIG_FILE_NAME));
}

#[test]
fn macros_and_exceptions_files_roundtrip_atomically() {
    let tmp = TempDirGuard::new("macros_exc");
    let macros_path = tmp.0.join(MACROS_FILE_NAME);
    let exc_path = tmp.0.join(EXCEPTIONS_FILE_NAME);

    let mut table = MacroTable::new();
    table.insert("vn", "Việt Nam");
    table.insert("sig", "Trân trọng,\nTypeon");
    assert!(save_macros(&macros_path, &table).is_ok());
    let loaded_macros = load_macros(&macros_path);
    assert_eq!(loaded_macros.expand("vn").as_deref(), Some("Việt Nam"));
    assert_eq!(loaded_macros.expand("VN").as_deref(), Some("VIỆT NAM"));
    assert_eq!(
        loaded_macros.expand("sig").as_deref(),
        Some("Trân trọng,\nTypeon")
    );

    let words = vec!["Đắk".to_string(), "Lắk".to_string()];
    assert!(save_exceptions(&exc_path, &words).is_ok());
    let loaded_exc = load_exceptions(&exc_path);
    assert_eq!(loaded_exc, words);

    let state_path = tmp.0.join(STATE_FILE_NAME);
    let mut modes = std::collections::HashMap::new();
    modes.insert("Code.exe".to_string(), InputMode::English);
    modes.insert("Zalo.exe".to_string(), InputMode::Vietnamese);
    assert!(save_state(&state_path, &modes).is_ok());
    let loaded_state = load_state(&state_path);
    assert_eq!(loaded_state.get("code.exe"), Some(&InputMode::English));
    assert_eq!(loaded_state.get("zalo.exe"), Some(&InputMode::Vietnamese));
}

#[test]
fn bundled_config_example_loads_with_current_schema() {
    let example = include_str!("../../../config.example.toml");
    let tmp = TempDirGuard::new("example");
    let path = tmp.0.join(CONFIG_FILE_NAME);
    assert!(fs::write(&path, example).is_ok());

    match load_config(&path) {
        LoadOutcome::Loaded(cfg) => {
            assert_eq!(cfg.schema_version, ime_config::CURRENT_SCHEMA_VERSION);
            assert!(
                !cfg.apps.is_empty(),
                "example config should include app rules"
            );
        }
        other => assert!(
            matches!(other, LoadOutcome::Loaded(_)),
            "config.example.toml failed to load cleanly: {other:?}"
        ),
    }
}
