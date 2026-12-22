//! RustBush: a League of Legends companion.
//! With no arguments this is the tray process: it watches the League client and draws the
//! in-game overlay. `--ui` is the main window and
//! `--side` the narrow champ select one, each a separate process, so closing them frees everything.
#![windows_subsystem = "windows"]

mod config;
mod league;
mod net;
mod overlay;
mod raster;
mod theme;
mod tray;
mod ui;
mod window;

fn main() {
    std::panic::set_hook(Box::new(|p| {
        let _ = std::fs::write(league::data_dir().join("crash.log"), format!("{p}\n{}", std::backtrace::Backtrace::force_capture()));
    }));
    if league::mock() && std::env::var_os("RUSTBUSH_DATA").is_none() {
        return; // a test client must never write into the real settings
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--ui") || has("--side") {
        window::run(window::Start {
            side: has("--side"), quiet: has("--quiet"), screen: value("--screen"),
            shot: value("--shot").map(|f| (f, value("--after").and_then(|s| s.parse().ok()).unwrap_or(8.0))),
        });
    } else if let Some(file) = value("--overlay-shot") {
        overlay::shot(&file, value("--view").as_deref().unwrap_or("teams"));
    } else {
        tray::run(has("--background"));
    }
}
