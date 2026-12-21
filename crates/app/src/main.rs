//! Entry point for the Typeon Windows desktop application.
//!
//! Loads `config.toml`, `macros.toml`, `exceptions.txt`, and `state.toml`
//! (portable or `%APPDATA%\Typeon\`), keeps Windows login autostart in sync,
//! runs silently in the system tray in release builds, and never logs keystrokes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

#[cfg(windows)]
fn main() {
    use std::path::PathBuf;

    use ime_config::{
        EXCEPTIONS_FILE_NAME, LoadOutcome, MACROS_FILE_NAME, STATE_FILE_NAME, load_config,
        load_exceptions, load_macros, load_state, resolve_config_path, save_config, save_state,
    };
    use ime_platform_windows::autostart::set_autostart;
    use ime_platform_windows::tray::{TrayPreferences, run_tray_app};

    let exe_path = std::env::current_exe().ok();
    let exe_dir = exe_path.as_deref().and_then(|p| p.parent());
    let appdata_dir = std::env::var_os("APPDATA").map(PathBuf::from);
    let config_path = resolve_config_path(exe_dir, appdata_dir.as_deref());
    let data_dir = config_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let mut app_config = match load_config(&config_path) {
        LoadOutcome::Loaded(cfg) => cfg,
        LoadOutcome::CreatedDefault(cfg) => {
            let _ = save_config(&config_path, &cfg);
            cfg
        }
        LoadOutcome::RecoveredFromCorrupt {
            config,
            backup_path,
            reason,
        } => {
            eprintln!("Typeon recovered from corrupted config ({reason}); backup: {backup_path:?}");
            let _ = save_config(&config_path, &config);
            config
        }
    };

    let exceptions = load_exceptions(&data_dir.join(EXCEPTIONS_FILE_NAME));
    let macros = load_macros(&data_dir.join(MACROS_FILE_NAME));
    let state_path = data_dir.join(STATE_FILE_NAME);
    let remembered_modes = load_state(&state_path);

    if let Some(ref exe) = exe_path
        && let Err(err) = set_autostart(app_config.general.autostart, exe)
    {
        eprintln!("Typeon failed to sync autostart: {err}");
    }

    let session_config = app_config.to_session_config_with_data(exceptions, macros);
    let initial_autostart = app_config.general.autostart;
    let save_path = config_path.clone();
    let exe_for_cb = exe_path.clone();

    let on_prefs_changed = Box::new(move |prefs: TrayPreferences| {
        app_config.general.input_method = prefs.input_method.into();
        app_config.general.tone_style = prefs.tone_style.into();
        if app_config.typing.spell_check != prefs.spell_check {
            app_config.typing.spell_check = prefs.spell_check;
            app_config.typing.restore_invalid = prefs.spell_check;
        }
        if app_config.general.autostart != prefs.autostart
            && let Some(ref exe) = exe_for_cb
        {
            match set_autostart(prefs.autostart, exe) {
                Ok(()) => app_config.general.autostart = prefs.autostart,
                Err(err) => eprintln!("Typeon failed to update autostart: {err}"),
            }
        }
        if let Err(err) = save_config(&save_path, &app_config) {
            eprintln!("Typeon failed to save config: {err}");
        }
    });

    match run_tray_app(
        session_config,
        remembered_modes,
        initial_autostart,
        Some(on_prefs_changed),
    ) {
        Ok(final_modes) => {
            if let Err(err) = save_state(&state_path, &final_modes) {
                eprintln!("Typeon failed to save state: {err}");
            }
        }
        Err(err) => {
            eprintln!("Typeon failed to start: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Typeon desktop app is currently supported on Windows only.");
}
