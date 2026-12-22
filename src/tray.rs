//! The small process that stays in the tray.
use crate::{config::Config, league, overlay};
use std::{process::Command, time::Duration};
use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{Foundation::*, System::{Registry::*, Threading::CreateMutexW}, UI::WindowsAndMessaging::*}};

/// Window titles, which is how the processes find each other. Test runs get their own, so they never meet the real app.
pub fn window_title(side: bool) -> String {
    format!("RustBush{}{}", if side { " Champ Select" } else { "" }, if league::mock() { " (test)" } else { "" })
}
fn find(side: bool) -> Option<HWND> {
    unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(window_title(side))).ok() }
}
fn forward(side: bool) -> bool {
    unsafe {
        let Some(h) = find(side) else { return false };
        let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(h);
    }
    true
}

fn start(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).args(args).spawn();
    }
}

/// Open the main window, or bring the open one forward.
pub fn open_window(screen: &str) {
    if !forward(false) {
        start(&["--ui", "--screen", screen]);
    }
}

pub fn side_is_open() -> bool {
    find(true).is_some()
}
/// Open the narrow champ select window. Opened by itself, it never takes the keyboard away from League.
pub fn open_side(by_itself: bool) {
    if by_itself {
        if !side_is_open() {
            start(&["--side", "--quiet"]);
        }
    } else if !forward(true) {
        start(&["--side"]);
    }
}

pub fn run(background: bool) {
    let _only = unsafe { CreateMutexW(None, true, &HSTRING::from(format!("RustBush tray{}", if league::mock() { " test" } else { "" }))) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return open_window("home");
    }
    if !background {
        open_window("home");
    }
    std::thread::spawn(watch);

    let img = image::load_from_memory(include_bytes!("../assets/tray-32.png")).unwrap().to_rgba8();
    let menu = Menu::new();
    let (open, side, quit) = (MenuItem::new("Open RustBush", true, None), MenuItem::new("Champ select window", true, None), MenuItem::new("Quit", true, None));
    let _ = menu.append_items(&[&open, &side, &quit]);
    let _tray = TrayIconBuilder::new().with_tooltip("RustBush").with_menu(Box::new(menu)).with_menu_on_left_click(false)
        .with_icon(Icon::from_rgba(img.to_vec(), img.width(), img.height()).unwrap()).build();
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while let Ok(e) = TrayIconEvent::receiver().try_recv() {
            if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                open_window("home");
            }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            if e.id == quit.id() {
                return;
            } else if e.id == open.id() {
                open_window("home");
            } else if e.id == side.id() {
                open_side(false);
            }
        }
    }
}

fn watch() {
    let mut phase = String::new();
    let mut client = None;
    loop {
        if let Some(pid) = league::find_game() {
            overlay::run(pid); // returns when the game closes
        }
        client = client.filter(|c: &league::Client| c.phase().is_some()).or_else(league::find_client);
        let now = client.as_ref().and_then(|c| c.phase()).unwrap_or_default();
        if let Some(c) = &client {
            league::give_back(c, &now);
        }
        if now != phase {
            if !now.is_empty() && now != "ChampSelect" {
                league::draft_over();
            }
            let cfg = Config::load();
            if now == "ChampSelect" && cfg.open_select {
                open_side(true);
            } else if now == "EndOfGame" && cfg.open_end {
                open_window("postgame");
            }
            phase = now;
        }
        std::thread::sleep(Duration::from_millis(if client.is_some() { 1500 } else { 4000 }));
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn starts_with_windows() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("RustBush"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_start_with_windows(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let r = unsafe {
        if on {
            let v: Vec<u16> = format!("\"{}\" --background\0", exe.display()).encode_utf16().collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("RustBush"), REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("RustBush"))
        }
    };
    r.ok().map_err(|e| format!("Windows refused the change: {}", e.message()))
}
