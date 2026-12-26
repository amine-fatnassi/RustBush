//! What you see in the match: a click-through window on top of the game. Nothing is injected
//! into League; everything shown comes from Riot's own in-game API and the scoreboard's data.
use crate::{config::{Config, Hotkey}, league, net::{plain, Got, Net, STATIC}, raster::Raster, theme::{self, *}, ui::{common::*, player}, window::bitmap_info};
use egui::*;
use serde_json::Value;
use std::{sync::{atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed}, mpsc::TryRecvError, Arc}, time::{Duration, Instant}};
use windows::{core::w, Win32::{Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM}, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging::*}}};

struct Layer {
    hwnd: HWND,
    ctx: Context,
    raster: Raster,
    size: Vec2,
    shown: bool,
    solid: bool,
    at: (i32, i32),
}

/// Where the overlay was last clicked, as Windows packs it; -1 when nothing is waiting.
static CLICK: AtomicIsize = AtomicIsize::new(-1);

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => CLICK.store(l.0 & 0xffff_ffff, Relaxed),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // the game keeps the keyboard
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

impl Layer {
    fn new(cfg: &Config) -> Self {
        let ctx = Context::default();
        pal::set(&cfg.theme);
        if !pal::now().dark {
            pal::set("ember"); // a bright panel over a dark map would blind you
        }
        theme::install(&ctx);
        let hwnd = unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let inst = GetModuleHandleW(None).unwrap_or_default().into();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("RustBushOverlay"),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&class); // fails harmlessly from the second match on
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("RustBushOverlay"),
                w!("RustBush overlay"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None).unwrap_or_default()
        };
        Self { hwnd, ctx, raster: Raster::default(), size: vec2(10.0, 10.0), shown: false, solid: false, at: (0, 0) }
    }

    /// Lay out once to learn the size, then paint at exactly that size.
    fn draw(&mut self, scale: f32, mut add: impl FnMut(&mut Ui)) {
        let mut size = self.size;
        for last in [false, true] {
            let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, if last { size } else { vec2(1200.0, 1000.0) })), ..Default::default() };
            raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
            let mut used = Vec2::ZERO;
            let out = self.ctx.run_ui(raw, |ui| {
                used = ui.scope_builder(UiBuilder::new().max_rect(ui.ctx().content_rect()), |ui| {
                    let c = pal::bg();
                    Frame::new().fill(Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 240)).corner_radius(10).inner_margin(14)
                        .stroke(Stroke::new(1.0, mix(pal::line(), pal::accent(), 0.25)))
                        .show(ui, |ui| add(ui)).response.rect.size()
                }).inner;
            });
            if last {
                self.raster.resize((size.x * scale).ceil() as usize, (size.y * scale).ceil() as usize);
                let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
                self.raster.paint(&prims, &out.textures_delta, out.pixels_per_point, 0);
            } else {
                self.raster.update(&out.textures_delta);
                self.raster.free(&out.textures_delta);
                size = used;
            }
        }
        self.size = size;
    }

    fn show(&mut self, x: i32, y: i32) {
        let (w, h) = (self.raster.w, self.raster.h);
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let mut bits = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(Some(dc), &bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(self.raster.px.as_ptr(), bits.cast(), w * h);
                let old = SelectObject(dc, bmp.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ = UpdateLayeredWindow(self.hwnd, Some(screen), Some(&POINT { x, y }), Some(&SIZE { cx: w as i32, cy: h as i32 }),
                    Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
                let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        (self.shown, self.at) = (true, (x, y));
    }

    /// Clicks go to the game, except while the pointer is on a tab.
    fn set_solid(&mut self, on: bool) {
        if self.solid != on {
            let through = if on { 0 } else { WS_EX_TRANSPARENT.0 };
            unsafe { SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, (WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize | through as isize); }
            self.solid = on;
        }
    }

    /// The tab under a point given in the overlay's own pixels.
    fn tab_at(&self, x: i32, y: i32, scale: f32) -> Option<usize> {
        let tabs = self.ctx.data(|d| d.get_temp::<Vec<Rect>>(Id::unique("tabs"))).unwrap_or_default();
        tabs.iter().position(|r| r.contains(pos2(x as f32, y as f32) / scale))
    }

    fn hide(&mut self) {
        self.set_solid(false);
        if self.shown {
            unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
            self.shown = false;
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

const PAGES: [&str; 3] = ["Teams", "Your build", "Matchups"];

/// Lets the game go first while it runs: everything here can wait a moment for a free core.
struct Aside;
impl Aside {
    fn step() -> Self {
        unsafe { let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS); }
        Self
    }
}
impl Drop for Aside {
    fn drop(&mut self) {
        unsafe { let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS); }
    }
}

/// Lives as long as the game process does. Nothing shows until the shortcut is pressed.
pub fn run(pid: u32) {
    let _aside = Aside::step();
    let cfg = Config::load();
    let mut layer = Layer::new(&cfg);
    let look = Look::new(Net::new(layer.ctx.clone()));
    let (key, page_key) = (Hotkey::parse(&cfg.hotkey), Hotkey::parse(&cfg.page_key));
    let (mut live, mut open, mut held, mut drawn, mut shown) = (None::<Value>, false, false, None::<Instant>, None::<usize>);
    let (mut page, mut turned, mut scale) = (0, false, 1.0);
    let (mut hot, mut lit) = (None::<usize>, None::<usize>);
    // League can take a while to answer, and a click shouldn't wait for it.
    // The game itself puts the answer together, so once the match runs it's only asked while the overlay is up.
    let (tx, news) = std::sync::mpsc::channel();
    let watched = Arc::new(AtomicBool::new(false));
    let asker = std::thread::spawn({ let watched = watched.clone(); move || {
        let mut started = false;
        while league::find_game() == Some(pid) {
            let on = watched.load(Relaxed);
            if on || !started {
                let new = league::live();
                started |= new.is_some();
                if tx.send(new).is_err() {
                    return;
                }
            }
            std::thread::park_timeout(Duration::from_secs(if on { 1 } else { 3 })); // opening the overlay ends the wait
        }
    } });
    let mut stale = true; // what's on screen is from the last time it was open
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, Some(layer.hwnd), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        loop {
            match news.try_recv() {
                Ok(Some(new)) => {
                    live = Some(new);
                    if std::mem::take(&mut stale) {
                        drawn = None;
                    }
                }
                Ok(None) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return, // the match is over
            }
        }
        let window = league::in_front(pid);
        let focused = window.is_some();
        let pressed = |k: &Option<Hotkey>, held: bool| focused && k.as_ref().is_some_and(|k| {
            let is = |vk: u32| unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 };
            is(k.vk) && (held || (k.ctrl == is(17) && k.alt == is(18) && k.shift == is(16)))
        });
        let click = CLICK.swap(-1, Relaxed);
        if let Some(i) = (click >= 0 && open).then(|| layer.tab_at((click & 0xffff) as i32, (click >> 16) as i32, scale)).flatten() {
            page = i;
        }
        let down = pressed(&key, held);
        let turn = pressed(&page_key, turned);
        if turn && !turned && open {
            page = (page + 1) % PAGES.len();
        }
        turned = turn;
        if cfg.hold {
            open = down;
        } else if down && !held {
            open = !open;
        }
        held = down;

        let view = (focused && open).then_some(if live.is_none() { 0 } else { page });
        if watched.swap(view.is_some(), Relaxed) != view.is_some() && view.is_some() {
            stale = true;
            asker.thread().unpark();
        }
        if view.is_none() {
            layer.hide();
            (shown, hot) = (None, None);
        } else if view != shown || hot != lit || drawn.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            let r = window.unwrap_or_default();
            let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
            scale = (h / 1080.0).clamp(0.8, 2.5);
            layer.draw(scale, |ui| overlay(ui, &look, &cfg, live.as_ref(), view.unwrap_or(0), hot));
            let (pw, ph) = (layer.raster.w as f32, layer.raster.h as f32);
            // The same top on every page, so the tabs stay under the pointer.
            let (x, y) = ((w - pw) / 2.0, (h * 0.08).min(h - ph).max(0.0));
            layer.show(r.left + x as i32, r.top + y as i32);
            (drawn, shown, lit) = (Some(Instant::now()), view, hot);
        }
        if layer.shown {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            hot = layer.tab_at(p.x - layer.at.0, p.y - layer.at.1, scale);
            layer.set_solid(hot.is_some());
        }
        std::thread::sleep(Duration::from_millis(if layer.shown { 15 } else { 40 }));
    }
}

fn clock(s: f64) -> String {
    format!("{}:{:02}", s as i64 / 60, s as i64 % 60)
}

/// (name, seconds until it's up; zero or less means it's up now). Gone for good is left out.
fn objectives(d: &Value) -> Vec<(&'static str, f64)> {
    if d["gameData"]["mapNumber"].as_i64() != Some(11) {
        return vec![];
    }
    let now = d["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
    let kills = |name: &str| -> Vec<f64> {
        d["events"]["Events"].as_array().into_iter().flatten().filter(|e| e["EventName"] == name).filter_map(|e| e["EventTime"].as_f64()).collect()
    };
    let mut out = vec![("Dragon", kills("DragonKill").last().map_or(300.0, |t| t + 300.0) - now)];
    if now < 885.0 && kills("HordeKill").len() < 3 {
        out.push(("Voidgrubs", 480.0 - now));
    }
    if (600.0..1185.0).contains(&now) && kills("HeraldKill").is_empty() {
        out.push(("Herald", 900.0 - now));
    }
    if now > 900.0 {
        out.push(("Baron", kills("BaronKill").last().map_or(1200.0, |t| t + 360.0) - now));
    }
    out
}

/// Which players to hold yourself against: one tier above yours, as FaceCheck does.
fn next_tier(rank: &Value) -> &'static str {
    const T: [&str; 10] = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"];
    match T.iter().position(|t| rank["RANKED_SOLO_5x5"]["tier"] == *t) {
        Some(i) => T[(i + 1).min(T.len() - 1)],
        None => "ALL",
    }
}

fn aram(d: &Value) -> bool {
    league::is_aram(&d["gameData"]["mapNumber"], &d["gameData"]["gameMode"])
}

fn champ_of(look: &Look, p: &Value) -> u32 {
    look.champ_by_key(p["rawChampionName"].as_str().unwrap_or("").rsplit('_').next().unwrap_or(""))
}

/// KDA, CS and kill participation next to the average on your champion, then the objectives.
fn pace(ui: &mut Ui, look: &Look, cfg: &Config, d: &Value) {
    let wide = ui.available_width();
    ui.spacing_mut().item_spacing.y = 6.0;
    let now = d["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
    if let Some(me) = player::local(d) {
        let n = |k: &str| f(&me["scores"][k]);
        let team: f32 = d["allPlayers"].as_array().into_iter().flatten().filter(|p| p["team"] == me["team"]).map(|p| f(&p["scores"]["kills"])).sum();
        let tier = next_tier(&cfg.rank);
        let table = look.net.url(format!("{STATIC}/api/v1/tierAvg/{}/{}", if aram(d) { 450 } else { 420 }, champ_of(look, me)));
        let (avg, tier) = match table.ok() {
            Some(t) if t[tier].is_object() => (t[tier]["averages"]["all"].clone(), tier),
            Some(t) => (t["ALL"]["averages"]["all"].clone(), "ALL"),
            None => (Value::Null, ""),
        };
        let a = |k: &str| f(&avg[k]);
        let minutes = (now / 60.0).max(1.0) as f32;
        let cells = [
            ("KDA", (n("kills") + n("assists")) / n("deaths").max(1.0), (a("kills") + a("assists")) / a("deaths").max(1.0), ""),
            ("CS/min", n("creepScore") / minutes, a("csPerMin"), ""),
            ("KP", 100.0 * (n("kills") + n("assists")) / team.max(1.0), a("killParticipationPercent"), "%"),
        ];
        let who = match tier { "" => String::new(), "ALL" => "You against the average player".into(), t => format!("You against {}{} players", &t[..1], t[1..].to_lowercase()) };
        ui.label(quiet(who));
        const TALL: f32 = 78.0;
        let (r, _) = ui.allocate_exact_size(vec2(wide, TALL), Sense::hover());
        let w = (wide - 16.0) / 3.0;
        for (i, ((name, mine, other, unit), icon)) in cells.into_iter().zip([ic::STAR, ic::CLOCK, ic::USERS]).enumerate() {
            let c = Rect::from_min_size(r.min + vec2(i as f32 * (w + 8.0), 0.0), vec2(w, TALL));
            let p = ui.painter();
            p.rect(c, ROUND_CARD, pal::surface(), Stroke::new(1.0, pal::line()), StrokeKind::Inside);
            let c = c.shrink2(vec2(14.0, 11.0));
            let show = |v: f32| if unit == "%" { format!("{v:.0}%") } else { format!("{v:.1}") };
            let color = if other == 0.0 { pal::ink() } else if mine >= other { pal::win() } else { pal::loss() };
            let at = c.min + vec2(7.0, 8.0);
            glow(p, Rect::from_center_size(at, Vec2::splat(8.0)), 4.0, pal::accent().gamma_multiply(0.3), 16);
            p.text(at, Align2::CENTER_CENTER, icon, icons(15.0), pal::accent());
            p.text(c.min + vec2(23.0, 8.0), Align2::LEFT_CENTER, name, strong(BODY), pal::ink());
            p.text(c.left_bottom() + vec2(0.0, 3.0), Align2::LEFT_BOTTOM, show(mine), title(26.0), color);
            if other > 0.0 {
                p.text(c.right_bottom(), Align2::RIGHT_BOTTOM, format!("Average {}", show(other)), body(SMALL), pal::muted());
            }
        }
    }
    let list = objectives(d);
    if !list.is_empty() {
        ui.add_space(2.0);
        let (r, _) = ui.allocate_exact_size(vec2(wide, 38.0), Sense::hover());
        let w = (wide - 8.0 * (list.len() - 1) as f32) / list.len() as f32;
        for (i, (name, left)) in list.into_iter().enumerate() {
            let c = Rect::from_min_size(r.min + vec2(i as f32 * (w + 8.0), 0.0), vec2(w, 38.0));
            // Lit while it's up, warm in the last minute before, quiet otherwise.
            let (up, soon) = (left <= 0.0, left <= 60.0);
            let p = ui.painter();
            if up {
                glow(p, c, ROUND, pal::accent().gamma_multiply(0.22), 10);
            }
            let (fill, edge) = if up { (mix(pal::surface(), pal::accent(), 0.14), mix(pal::surface(), pal::accent(), 0.7)) } else { (pal::surface(), pal::line()) };
            p.rect(c, ROUND, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            p.text(c.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, name, strong(BODY), if up { pal::ink() } else { pal::muted() });
            let says = if up { "Up".into() } else { clock(left.ceil()) };
            p.text(c.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, says, title(15.0), if soon { pal::accent() } else { pal::ink() });
        }
    }
}

/// The full panel: a header, then the chosen page.
fn overlay(ui: &mut Ui, look: &Look, cfg: &Config, live: Option<&Value>, page: usize, hot: Option<usize>) {
    let w = match (page, live) { (1, Some(_)) => 640.0, (2, Some(_)) => 760.0, _ => 1110.0 };
    ui.set_width(w);
    ui.spacing_mut().item_spacing.y = 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
    let p = ui.painter().clone();
    mark(ui, Rect::from_min_size(r.min + vec2(2.0, 5.0), Vec2::splat(26.0)));
    p.text(r.left_center() + vec2(37.0, 0.0), Align2::LEFT_CENTER, "RustBush", title(16.0), pal::ink());
    let mut tabs = vec![];
    if let Some(d) = live {
        let names = PAGES.map(|n| p.layout_no_wrap(n.into(), strong(BODY), Color32::PLACEHOLDER));
        let mut x = (r.center().x - (names.iter().map(|g| g.size().x + 24.0).sum::<f32>() + 10.0) / 2.0).floor();
        for (i, g) in names.into_iter().enumerate() {
            let c = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(g.size().x + 24.0, 32.0));
            let on = i == page;
            if on {
                let under = Rect::from_min_max(pos2(c.left() + 6.0, c.bottom() - 2.5), pos2(c.right() - 6.0, c.bottom()));
                glow(&p, under, 1.0, pal::accent().gamma_multiply(0.5), 14);
                p.rect_filled(under, 1.0, pal::accent());
            } else if hot == Some(i) {
                p.rect_filled(c, ROUND, pal::raised());
            }
            tabs.push(c);
            p.galley(c.center() - g.size() / 2.0, g, if on || hot == Some(i) { pal::ink() } else { pal::muted() });
            x = c.right() + 5.0;
        }
        p.text(r.right_center(), Align2::RIGHT_CENTER, clock(d["gameData"]["gameTime"].as_f64().unwrap_or(0.0)), title(16.0), pal::ink());
    } else {
        p.text(r.right_center(), Align2::RIGHT_CENTER, "Match loading", body(SMALL), pal::muted());
    }
    ui.data_mut(|d| d.insert_temp(Id::unique("tabs"), tabs));
    ui.add_space(4.0);
    match (page, live) {
        (1, Some(d)) => {
            ui.scope(|ui| pace(ui, look, cfg, d));
            ui.add_space(4.0);
            my_build(ui, look, d)
        }
        (2, Some(d)) => matchups(ui, look, d),
        _ => stats(ui, look, cfg, live),
    }
    if live.is_some() {
        let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        ui.painter().text(r.center_bottom(), Align2::CENTER_BOTTOM, format!("Click a tab or press {}. {} closes this.", cfg.page_key, cfg.hotkey), body(SMALL), pal::muted());
    }
}

/// The build you pushed, with what you own ticked off and what to level next.
fn my_build(ui: &mut Ui, look: &Look, d: &Value) {
    let Some(me) = player::local(d) else { return };
    let champ = champ_of(look, me);
    let role = league::role(me["position"].as_str().unwrap_or(""));
    let aram = aram(d);
    let Some(b) = league::remembered(champ, aram).or_else(|| {
        let mut all = look.builds(champ);
        all.retain(|b| (b.map == 12) == aram);
        if aram {
            all.extend(look.aram(champ));
        }
        all.iter().find(|b| b.roles.iter().any(|r| r == role)).or(all.first()).cloned()
    }) else {
        ui.label(quiet("No build for this champion yet."));
        return;
    };
    let own: Vec<u32> = me["items"].as_array().into_iter().flatten().map(|i| league::bought(u(&i["itemID"]))).collect();
    let level = me["level"].as_u64().unwrap_or(1) as usize;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    look.banner(ui, champ, r, 620.0);
    fit(ui, r.left_center() + vec2(16.0, 2.0), Align2::LEFT_BOTTOM, r.width() * 0.6, &look.champ_name(champ), title(24.0), pal::ink());
    fit(ui, r.left_center() + vec2(16.0, 6.0), Align2::LEFT_TOP, r.width() * 0.6, &b.title, strong(BODY), pal::accent());
    ui.add_space(4.0);
    card(ui, 14.0, |ui| {
        let top = ui.cursor().top();
        look.runes(ui, &b);
        // The summoner spells take the empty end of the row.
        let right = ui.max_rect().right();
        ui.painter().text(pos2(right, top), Align2::RIGHT_TOP, "Spells", body(SMALL), pal::muted());
        for (i, s) in b.spells.iter().rev().enumerate() {
            let at = Rect::from_min_size(pos2(right - 38.0 - i as f32 * 44.0, top + 25.0), Vec2::splat(38.0));
            look.spell_pic(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(("spell", i))), *s, 38.0);
        }
    });
    ui.add_space(4.0);
    card(ui, 14.0, |ui| {
        let gold = f(&d["activePlayer"]["currentGold"]);
        let next = b.items.iter().find(|i| !own.contains(i));
        let items = look.net.table("item");
        let name = |id: u32| items.ok().and_then(|t| t[id.to_string()]["name"].as_str()).unwrap_or("").to_string();
        ui.label(label(match next { Some(n) => format!("Next item: {}", name(*n)), None => "Your build is complete".into() }));
        ui.label(quiet(format!("You have {gold:.0} gold to spend")));
        ui.horizontal(|ui| for id in &b.items {
            let r = look.item_pic(ui, *id, 50.0).rect;
            if own.contains(id) {
                let c = r.right_bottom() - vec2(7.0, 7.0);
                ui.painter().circle_filled(c, 9.0, pal::win());
                ui.painter().text(c, Align2::CENTER_CENTER, ic::CHECK, icons(12.0), pal::deep());
            } else if next == Some(id) {
                ui.painter().rect_stroke(r.expand(2.0), 9.0, Stroke::new(2.0, pal::accent()), StrokeKind::Outside);
            }
        });
    });
    ui.add_space(4.0);
    card(ui, 14.0, |ui| {
        ui.label(label(match b.skills.chars().nth(level) { Some(s) => format!("At level {}, take {s}", level + 1), None => "Skill order".into() }));
        look.skills(ui, &b);
    });
}

/// Advice against each enemy, your lane opponent first.
fn matchups(ui: &mut Ui, look: &Look, d: &Value) {
    let Some(me) = player::local(d) else { return };
    let champ = champ_of(look, me);
    let mut foes: Vec<&Value> = d["allPlayers"].as_array().into_iter().flatten().filter(|p| p["team"] != me["team"]).collect();
    foes.sort_by_key(|p| p["position"] != me["position"]);
    for (i, p) in foes.into_iter().take(5).enumerate() {
        let foe = champ_of(look, p);
        let vs = look.net.part("counterTips", &["tips"], foe.to_string());
        let mut tips: Vec<String> = vs.ok().and_then(|v| v[champ.to_string()].as_array()).into_iter().flatten().filter_map(|t| t.as_str()).map(plain).collect();
        if tips.is_empty() {
            let key = look.champ(foe).map(|c| c.0).unwrap_or_default();
            let all = look.net.part("champTips", &[], key);
            tips = all.ok().and_then(|v| v["Countering"].as_array()).into_iter().flatten().filter_map(|t| t["tip"].as_str()).map(plain).collect();
        }
        // Their artwork behind the words. Every frame is laid out twice, so the height is known by the time it's painted.
        let id = Id::unique(("foe", i));
        if let Some(h) = ui.data(|d| d.get_temp::<f32>(id)) {
            let r = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), h));
            look.banner(ui, foe, r, 330.0);
        }
        let done = Frame::new().inner_margin(12).show(ui, |ui| { ui.set_width(ui.available_width()); ui.horizontal_top(|ui| {
            ui.set_max_width(ui.available_width() - 230.0); // the face stays clear
            look.champ_pic(ui, foe, 48.0);
            ui.vertical(|ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                ui.label(label(format!("{}{}", look.champ_name(foe), if i == 0 && !aram(d) { ", your lane" } else { "" })));
                for t in tips.iter().take(if i == 0 { 3 } else { 1 }) {
                    ui.add(Label::new(text(t)).wrap());
                }
            });
        }) });
        ui.data_mut(|d| d.insert_temp(id, done.response.rect.height()));
        ui.add_space(2.0);
    }
}

/// Both teams: the scoreboard once the match runs, scouting while it loads.
fn stats(ui: &mut Ui, look: &Look, cfg: &Config, live: Option<&Value>) {
    let info = match look.me(&cfg.region, &cfg.riot_id) {
        Got::Ready(me) => {
            let id = me["puuid"].as_str().unwrap_or("").to_string();
            // Riot's spectator data can lag behind the loading screen: ask again every ten seconds.
            let t = Instant::now().duration_since(look.born).as_secs() / 10;
            let url = format!("https://lol-{}.convexapps.com/api/v2/currentMatch/{}/{id}", cfg.region.to_ascii_lowercase(), cfg.region);
            let key = |t: u64| format!("current/{id}/{t}");
            let mut got = look.net.get(&key(0), { let u = url.clone(); move |n| n.fetch(&u) });
            for i in 1..=t.min(12) {
                if matches!(got, Got::Failed(_)) {
                    let u = url.clone();
                    got = look.net.get(&key(i), move |n| n.fetch(&u));
                }
            }
            got
        }
        other => other,
    };
    let info = match std::env::var("RUSTBUSH_MATCH") {
        Ok(f) => Got::Ready(std::sync::Arc::new(serde_json::from_str(&std::fs::read_to_string(f).unwrap_or_default()).unwrap_or_default())), // saved spectator data, for testing
        Err(_) => info,
    };
    let rows = player::rows(look, info.ok().map(|v| &**v), live, &cfg.riot_id);
    if rows.is_empty() {
        ui.label(heading("Looking up the players in this match"));
        ui.label(quiet(match (&info, cfg.riot_id.is_empty()) {
            (_, true) => "Open RustBush once with the League client running so it knows who you are.".to_string(),
            (Got::Failed(e), _) => format!("{e}. This usually appears after a few seconds."),
            _ => "This usually takes a few seconds.".to_string(),
        }));
        return;
    }
    player::board(ui, look, &cfg.region, &rows, live.is_some());
}

/// `--overlay-shot file --view teams|build|matchups|loading`: draw one overlay to a file, for checking the design.
pub fn shot(file: &str, view: &str) {
    let cfg = Config::load();
    let mut layer = Layer::new(&cfg);
    let look = Look::new(Net::new(layer.ctx.clone()));
    let live = std::env::var("RUSTBUSH_LIVE").ok().and_then(|f| serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()).or_else(league::live);
    for _ in 0..16 {
        layer.draw(1.0, |ui| match view {
            "loading" => overlay(ui, &look, &cfg, None, 0, None),
            v => overlay(ui, &look, &cfg, live.as_ref(), ["teams", "build", "matchups"].iter().position(|p| *p == v).unwrap_or(0), None),
        });
        std::thread::sleep(Duration::from_millis(500));
    }
    crate::window::save(&layer.raster, file);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn objective_timers() {
        let at = |t: f64, ev: Value| objectives(&json!({"gameData": {"gameTime": t, "mapNumber": 11}, "events": {"Events": ev}}));
        assert_eq!(at(60.0, json!([])), [("Dragon", 240.0), ("Voidgrubs", 420.0)]);
        let d = json!([{"EventName": "DragonKill", "EventTime": 400.0}, {"EventName": "BaronKill", "EventTime": 1300.0}]);
        assert_eq!(at(1310.0, d), [("Dragon", -610.0), ("Baron", 350.0)]);
        assert!(objectives(&json!({"gameData": {"gameTime": 60.0, "mapNumber": 12}})).is_empty(), "ARAM has none");
    }
}
