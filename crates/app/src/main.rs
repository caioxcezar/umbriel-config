mod app;
mod arrange;
mod control;
mod sidebar;
mod text;
mod trial;
mod watch;
mod worker;

use std::path::PathBuf;
use std::process::ExitCode;

use umbriel_config_core::store::Store;
use umbriel_config_core::umbriel::Umbriel;

fn main() -> ExitCode {
    let text = text::Text::from_environment();
    let title = text.get("app-title");
    let (store, preview) = match parse(std::env::args().skip(1), &text) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("umbriel-config")
            .with_inner_size([960.0, 680.0]),
        // Handle Ctrl+C/X/V in App::raw_input_hook so the shortcut recorder still sees Ctrl+V
        // even when the clipboard is empty.
        clipboard_shortcuts: false,
        ..Default::default()
    };
    let result = eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            sidebar::install_icons(&cc.egui_ctx);
            Ok(Box::new(app::App::new(
                Umbriel::default(),
                store,
                preview,
                text,
            )?))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn parse(
    mut args: impl Iterator<Item = String>,
    text: &text::Text,
) -> Result<(Store, bool), String> {
    let (mut config_dir, mut state_dir) = (None, None);
    while let Some(arg) = args.next() {
        let slot = match arg.as_str() {
            "--config-dir" => &mut config_dir,
            "--state-dir" => &mut state_dir,
            _ => return Err(text.get("usage")),
        };
        let folder = args.next().ok_or_else(|| text.get("usage"))?;
        *slot = Some(std::path::absolute(folder).map_err(|e| e.to_string())?);
    }
    if config_dir.is_some() && state_dir.is_none() {
        return Err(text.get("usage"));
    }
    let preview = config_dir.is_none();
    let xdg = |variable: &str, fallback: &str| -> Result<PathBuf, String> {
        match std::env::var_os(variable).map(PathBuf::from) {
            Some(path) if path.is_absolute() => Ok(path),
            _ => std::env::home_dir()
                .map(|home| home.join(fallback))
                .ok_or_else(|| text.get("error-no-home")),
        }
    };
    let store = Store {
        config_dir: match config_dir {
            Some(folder) => folder,
            None => xdg("XDG_CONFIG_HOME", ".config")?.join("umbriel"),
        },
        state_dir: match state_dir {
            Some(folder) => folder,
            None => xdg("XDG_STATE_HOME", ".local/state")?.join("umbriel-config"),
        },
    };
    Ok((store, preview))
}
