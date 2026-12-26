//! The window's contents. One `App` holds the state; each screen is a file.
pub mod common;
pub mod player;
mod champions;
mod home;
mod kit;
mod patch;
mod playstyles;
mod postgame;
mod select;
mod settings;
mod stats;

use crate::{config::Config, league::{self, Build, Client}, net::Net, theme::*, tray, window::Ask};
use common::Look;
use egui::*;
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Home, Select, Champions, Stats, Playstyles, Postgame, Patch, Settings, Kit }

const NAV: [(Screen, &str, &str); 7] = [
    (Screen::Home, ic::HOME, "Home"), (Screen::Select, ic::DRAFT, "Draft"), (Screen::Champions, ic::BOOK, "Champions"), (Screen::Stats, ic::CHART, "My stats"),
    (Screen::Playstyles, ic::TUNE, "Playstyles"), (Screen::Postgame, ic::MATCHES, "Matches"), (Screen::Patch, ic::NEWS, "Patch"),
];
const BAR: f32 = 46.0;
const RAIL: f32 = 196.0;
/// On a narrow window the navigation shrinks to its icons, which keeps the page as wide as it was.
const RAIL_SMALL: f32 = 60.0;
const NARROW: f32 = 1220.0;

/// What the League client is doing, refreshed by a background thread.
#[derive(Default, Clone)]
pub struct League {
    pub client: Option<Client>,
    pub phase: String,
    pub region: String,
    pub riot_id: String,
    pub puuid: String,
    pub rank: Value,
    pub session: Value,
    pub queue: u32,
    pub aram: Option<bool>, // whether this draft is for ARAM or a variant; None until League says
    pub can_pick: Vec<u32>, // empty until League says
    pub frozen: bool, // League can't save rune pages until it's restarted
}

fn follow_league(state: Arc<Mutex<League>>, ctx: Context) {
    let mut now = League::default();
    loop {
        let old = (now.client.clone(), now.phase.clone(), now.session.clone(), now.riot_id.clone(), now.rank.clone(), now.frozen, now.aram);
        now.client = now.client.take().filter(|c| c.phase().is_some()).or_else(league::find_client);
        if let Some(c) = now.client.clone() {
            now.phase = c.phase().unwrap_or_default();
            if now.riot_id.is_empty() || (now.phase != old.1 && now.phase != "ChampSelect") {
                if let Some(me) = c.get("/lol-summoner/v1/current-summoner").filter(|m| m["gameName"].is_string()) {
                    now.riot_id = format!("{}#{}", me["gameName"].as_str().unwrap(), me["tagLine"].as_str().unwrap_or(""));
                    now.puuid = me["puuid"].as_str().unwrap_or("").into();
                    now.region = c.get("/riotclient/region-locale").and_then(|r| r["region"].as_str().map(String::from)).unwrap_or_default();
                    if let Some(r) = c.get(&format!("/lol-ranked/v1/ranked-stats/{}", now.puuid)) {
                        let ranks: serde_json::Map<_, _> = r["queues"].as_array().into_iter().flatten()
                            .filter(|q| !matches!(q["tier"].as_str(), None | Some("" | "NONE")))
                            .map(|q| (q["queueType"].as_str().unwrap_or("").to_string(),
                                      json!({"tier": q["tier"], "level": q["division"], "leaguePoints": q["leaguePoints"]}))).collect();
                        now.rank = Value::Object(ranks);
                    }
                }
            }
            if now.phase == "ChampSelect" {
                let mut s = c.get("/lol-champ-select/v1/session").unwrap_or_default();
                s["timer"] = s["timer"]["phase"].take(); // the countdown changes on every read
                now.session = s;
                if now.can_pick.is_empty() {
                    now.can_pick = c.get("/lol-champ-select/v1/pickable-champion-ids").and_then(|v| Some(v.as_array()?.iter().map(common::u).collect())).unwrap_or_default();
                }
                if old.1 != "ChampSelect" || now.aram.is_none() {
                    let g = c.get("/lol-gameflow/v1/session").filter(|g| g["map"]["id"].is_u64());
                    now.queue = g.as_ref().map_or(0, |g| common::u(&g["gameData"]["queue"]["id"]));
                    now.aram = g.map(|g| league::is_aram(&g["map"]["id"], &g["map"]["gameMode"]));
                }
            } else {
                now.session = Value::Null;
                now.aram = None;
                now.can_pick.clear();
            }
            // Said early, while there's still time to restart before the draft.
            if now.phase != old.1 && matches!(now.phase.as_str(), "Lobby" | "Matchmaking" | "ChampSelect") {
                *state.lock().unwrap() = now.clone(); // the draft doesn't wait for the answer
                ctx.request_repaint();
                now.frozen = c.frozen();
            }
        } else {
            now = League::default();
        }
        if old != (now.client.clone(), now.phase.clone(), now.session.clone(), now.riot_id.clone(), now.rank.clone(), now.frozen, now.aram) {
            *state.lock().unwrap() = now.clone();
            ctx.request_repaint();
        }
        std::thread::sleep(Duration::from_millis(match (&now.client, now.phase.as_str()) {
            (None, _) => 4000,
            (_, "ChampSelect") => 600,
            _ => 2000,
        }));
    }
}

type Note = (String, bool, Instant);

pub struct App {
    pub look: Look,
    pub cfg: Config,
    pub league: Arc<Mutex<League>>,
    pub now: League,
    pub screen: Screen,
    pub asks: Vec<Ask>,
    pub notes: Arc<Mutex<Vec<Note>>>,
    pushing: Arc<AtomicBool>,
    page: Rect, // where the current screen goes
    dark: &'static str, // the dark theme to come back to from Daylight
    side: bool, // the narrow champ select window
    read_at: (Option<std::time::SystemTime>, Instant),
    search: String,
    pub champ: u32, // chosen on Champions, My stats and My playstyles
    pub match_id: String,
    select: select::State,
    champions: champions::State,
    stats: stats::State,
    playstyles: playstyles::State,
    postgame: postgame::State,
    home: home::State,
    patch: patch::State,
    settings: settings::State,
}

impl App {
    pub fn new(ctx: Context, screen: Option<&str>, side: bool) -> Self {
        let league = Arc::new(Mutex::new(League::default()));
        std::thread::spawn({ let (l, c) = (league.clone(), ctx.clone()); move || follow_league(l, c) });
        let (name, sub) = screen.unwrap_or("home").split_once(':').unwrap_or((screen.unwrap_or("home"), ""));
        let screen = match name {
            _ if side => Screen::Select,
            "select" => Screen::Select,
            "champions" => Screen::Champions,
            "stats" => Screen::Stats,
            "playstyles" => Screen::Playstyles,
            "postgame" => Screen::Postgame,
            "patch" => Screen::Patch,
            "settings" => Screen::Settings,
            "kit" => Screen::Kit,
            _ => Screen::Home,
        };
        let mut app = Self {
            look: Look::new(Net::new(ctx)), cfg: Config::load(), league, now: League::default(), screen, asks: vec![],
            notes: Default::default(), pushing: Default::default(), page: Rect::NOTHING, dark: "ember", side, read_at: (crate::config::changed_at(), Instant::now()), search: String::new(), champ: 0, match_id: String::new(), select: Default::default(),
            champions: Default::default(), stats: Default::default(), playstyles: Default::default(), postgame: Default::default(),
            home: Default::default(), patch: Default::default(), settings: Default::default(),
        };
        app.open_part(sub);
        app
    }

    /// `--screen champions:abilities` and the like, for screenshots.
    fn open_part(&mut self, sub: &str) {
        if sub.is_empty() {
            return;
        }
        match self.screen {
            Screen::Champions => self.champions.open(sub),
            Screen::Postgame => self.postgame.open(sub),
            Screen::Playstyles => self.playstyles.open(sub),
            Screen::Select => self.select.open(sub),
            _ => {}
        }
    }

    pub fn note(&self, text: impl Into<String>, good: bool) {
        self.notes.lock().unwrap().push((text.into(), good, Instant::now()));
    }

    pub fn save(&mut self) {
        let done = self.cfg.save();
        self.read_at.0 = crate::config::changed_at();
        if let Err(e) = done {
            self.note(e, false);
        }
    }

    pub fn go(&mut self, s: Screen) {
        self.screen = s;
    }

    pub fn me(&self) -> crate::net::Got {
        self.look.me(&self.cfg.region, &self.cfg.riot_id)
    }

    // ---- Pushing --------------------------------------------------------------

    /// Send parts of a build to the League client in the background and report how it went.
    pub fn push(&self, b: &Build, champ: u32, runes: bool, items: bool, spells: bool) {
        let Some(client) = self.now.client.clone() else {
            return self.note("Open the League client first, then push", false);
        };
        let Some((key, name)) = self.look.champ(champ) else { return };
        let drafting = self.now.phase == "ChampSelect";
        // Swiftplay takes its runes from the lobby, so a page pushed here would do nothing.
        let swift = drafting && self.now.queue == 480;
        if swift && runes && !items && !spells {
            return self.note("Swiftplay takes its runes from the lobby, so they can't be pushed here", false);
        }
        let runes = runes && !swift;
        if self.pushing.swap(true, Relaxed) {
            return self.note("Still pushing the last one", false);
        }
        let (b, notes, on_d, busy, ctx) = (b.clone(), self.notes.clone(), self.cfg.flash_on_d, self.pushing.clone(), self.look.net.ctx.clone());
        // On its own thread: the shared ones can all be waiting for a slow download.
        std::thread::spawn(move || {
            let (mut done, mut failed, mut lent) = (vec![], vec![], None);
            if items {
                match league::push_items(&client, &b, champ, &key, &name) {
                    Ok(()) => done.push("items"),
                    Err(e) => failed.push(format!("Items not pushed. {e}")),
                }
            }
            if spells {
                match league::push_spells(&client, &b, on_d) {
                    Ok(()) => done.push("spells"),
                    Err(e) => failed.push(format!("Spells not pushed. {e}")),
                }
            }
            // Last, because League can take its time over a rune page.
            if runes {
                match league::push_runes(&client, &b, &name, drafting) {
                    Ok(page) => {
                        lent = page;
                        done.push("runes");
                    }
                    Err(e) => failed.push(format!("Runes not pushed. {e}")),
                }
            }
            if !done.is_empty() {
                league::remember(champ, &b);
                let mut says = format!("Pushed {} for {name}", done.join(", "));
                if let Some(page) = lent {
                    says += &format!(". \u{201c}{page}\u{201d} comes back after the match");
                }
                notes.lock().unwrap().push((says, true, Instant::now()));
            }
            notes.lock().unwrap().extend(failed.into_iter().map(|e| (e, false, Instant::now())));
            busy.store(false, Relaxed);
            ctx.request_repaint();
        });
    }

    // ---- Frame ----------------------------------------------------------------

    pub fn ui(&mut self, ui: &mut Ui) {
        let (before, froze) = (self.now.phase.clone(), self.now.frozen);
        self.now = self.league.lock().unwrap().clone();
        if self.now.frozen && !froze {
            self.note(league::FROZEN, false);
        }
        if self.now.phase != before {
            if !self.now.phase.is_empty() && self.now.phase != "ChampSelect" {
                league::draft_over();
            }
            match self.now.phase.as_str() {
                "GameStart" | "InProgress" if self.side && before == "ChampSelect" => self.asks.push(Ask::Close),
                "EndOfGame" if !self.side => {
                    self.look.net.forget("https://");
                    self.match_id.clear();
                    self.go(Screen::Postgame);
                }
                _ => {}
            }
        }
        // The other window may have changed a setting.
        if self.read_at.1.elapsed() > Duration::from_millis(700) {
            let at = crate::config::changed_at();
            if at != self.read_at.0 {
                self.cfg = Config::load();
                pal::set(&self.cfg.theme);
                apply(ui.ctx());
            }
            self.read_at = (at, Instant::now());
        }
        let l = &self.now;
        if !l.riot_id.is_empty() && !l.region.is_empty()
            && (self.cfg.riot_id != l.riot_id || self.cfg.region != l.region || self.cfg.rank != l.rank) {
            (self.cfg.riot_id, self.cfg.region, self.cfg.rank) = (l.riot_id.clone(), l.region.clone(), l.rank.clone());
            self.save();
        }
        let all = ui.max_rect();
        if self.side {
            ui.painter().rect_filled(all, 0.0, pal::bg());
            self.side_window(ui, all);
        } else {
            let wide = if all.width() < NARROW { RAIL_SMALL } else { RAIL };
            ui.painter().rect_filled(all, 0.0, pal::bg());
            self.bar(ui, Rect::from_min_size(all.min, vec2(all.width(), BAR)), wide);
            self.rail(ui, Rect::from_min_max(all.min + vec2(0.0, BAR), pos2(all.left() + wide, all.bottom())));
            let page = Rect::from_min_max(all.min + vec2(wide, BAR), all.max);
            self.page = page;
            // Home's artwork reaches the page's edges.
            let area = if self.screen == Screen::Home { Rect::from_min_max(page.min + vec2(14.0, 0.0), page.max - vec2(14.0, 0.0)) } else { Rect::from_min_max(page.min + vec2(EDGE, PAD), page.max - vec2(EDGE, 0.0)) };
            // On a big screen the page stays a readable width, in the middle.
            let most = if self.screen == Screen::Home { 1480.0 } else { 1200.0 };
            let area = area.shrink2(vec2(((area.width() - most) / 2.0).max(0.0).floor(), 0.0));
            ui.scope_builder(UiBuilder::new().max_rect(area).id_salt(self.screen as u8), |ui| { ui.set_clip_rect(page); match self.screen {
                Screen::Home => self.home(ui),
                Screen::Select => self.champ_select(ui),
                Screen::Champions => self.champions(ui),
                Screen::Stats => self.my_stats(ui),
                Screen::Playstyles => self.my_playstyles(ui),
                Screen::Postgame => self.post_game(ui),
                Screen::Patch => self.patch_notes(ui),
                Screen::Settings => self.settings(ui),
                Screen::Kit => self.kit(ui),
            }});
            let edge = Stroke::new(1.0, pal::hair());
            ui.painter().vline(page.left() - 0.5, page.y_range(), edge);
            ui.painter().hline(all.x_range(), page.top() - 0.5, edge);
        }
        // One window pushes on lock-in: the side one if it's open, else this one.
        if self.side || self.now.phase != "ChampSelect" || !tray::side_is_open() {
            self.auto_push();
        }
        self.toasts(ui.ctx());
    }

    fn status(&self) -> (&'static str, Color32) {
        match (&self.now.client, self.now.phase.as_str()) {
            (None, _) => ("League is closed", pal::muted()),
            (_, "ChampSelect") => ("In champ select", pal::accent()),
            (_, "InProgress") => ("In a match", pal::accent()),
            (_, "Matchmaking") => ("In queue", pal::win()),
            _ => ("Connected", Color32::from_rgb(0x3C, 0xC4, 0x5E)),
        }
    }

    fn drag(&mut self, ui: &Ui, rect: Rect, big: bool) {
        let drag = ui.interact(rect, Id::unique("bar"), Sense::click_and_drag());
        if drag.drag_started() {
            self.asks.push(Ask::Drag);
        }
        if big && drag.double_clicked() {
            self.asks.push(Ask::Maximize);
        }
    }

    /// Minimise, maximise and close, laid out right to left.
    fn window_buttons(&mut self, ui: &mut Ui, h: f32, big: bool) {
        for (what, icon, name) in [(Ask::Close, ic::CLOSE, "Close"), (Ask::Maximize, ic::SQUARE, "Maximize"), (Ask::Minimize, ic::MINUS, "Minimize")] {
            if matches!(what, Ask::Maximize) && !big {
                continue;
            }
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, h), Sense::click());
            let hot = resp.hovered();
            if hot {
                ui.painter().rect_filled(r, 0.0, if matches!(what, Ask::Close) { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { pal::raised() });
            }
            let ink = match (&what, hot) { (Ask::Close, true) => Color32::WHITE, (_, true) => pal::ink(), _ => pal::muted() };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, icons(if matches!(what, Ask::Maximize) { 11.5 } else { 14.5 }), ink);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            if focus_in(ui, resp, ROUND).clicked() {
                self.asks.push(what);
            }
        }
    }

    fn bar(&mut self, ui: &mut Ui, rect: Rect, rail: f32) {
        self.drag(ui, rect, true);
        self.find_champion(ui, Rect::from_min_size(pos2(rect.left() + rail + EDGE, rect.top() + 8.0), vec2(280.0, 30.0)));
        let right = rect.with_min_x(rect.left() + rail + EDGE + 300.0);
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            self.window_buttons(ui, BAR - 8.0, true);
            ui.add_space(12.0);
            let live = self.now.phase == "ChampSelect";
            let open = if live { primary_icon(ui, ic::SIDE, "Champion select", vec2(0.0, 30.0)) } else { icon_button(ui, ic::SIDE, "Champion select window") };
            if open.clicked() {
                tray::open_side(false);
            }
            ui.add_space(8.0);
            let dark = pal::now().dark;
            if dark {
                self.dark = pal::now().key;
            }
            if icon_button(ui, if dark { ic::MOON } else { ic::SUN }, if dark { "Switch to the light theme" } else { "Switch to the dark theme" }).clicked() {
                self.cfg.theme = if dark { "day" } else { self.dark }.into();
                pal::set(&self.cfg.theme);
                apply(ui.ctx());
                self.save();
            }
        });
    }

    /// Who you are, and whether League is there.
    fn account(&mut self, ui: &mut Ui, r: Rect) {
        let resp = ui.interact(r, Id::unique("account"), Sense::click());
        let small = r.width() < 100.0;
        ui.painter().rect(r, ROUND_CARD, if resp.hovered() { pal::raised() } else { pal::surface() }, Stroke::new(1.0, pal::hair()), StrokeKind::Inside);
        let (says, color) = self.status();
        let known = !self.cfg.riot_id.is_empty();
        let icon = if small { Rect::from_center_size(r.center(), Vec2::splat(30.0)) } else { Rect::from_min_size(r.min + vec2(10.0, 11.0), Vec2::splat(32.0)) };
        let me = if known { self.me() } else { crate::net::Got::Loading };
        match me.ok().and_then(|m| m["profileIconId"].as_u64()) {
            Some(i) => self.look.pic_at(ui, icon, &self.look.net.profile_url(i), 16.0),
            None => {
                ui.painter().circle_filled(icon.center(), icon.width() / 2.0, pal::raised());
                ui.painter().text(icon.center(), Align2::CENTER_CENTER, ic::USER, icons(14.0), pal::muted());
            }
        }
        let name = if known { self.cfg.riot_id.split('#').next().unwrap_or("") } else { "Not signed in" };
        if small {
            ui.painter().circle(icon.right_bottom() - vec2(3.0, 3.0), 4.5, color, Stroke::new(2.0, pal::surface()));
        } else {
            let x = icon.right() + 10.0;
            fit(ui, pos2(x, r.top() + 10.0), Align2::LEFT_TOP, r.right() - x - 8.0, name, strong(BODY), pal::ink());
            ui.painter().circle_filled(pos2(x + 3.0, r.top() + 36.0), 3.0, color);
            fit(ui, pos2(x + 11.0, r.top() + 36.0), Align2::LEFT_CENTER, r.right() - x - 17.0, says, body(SMALL), pal::muted());
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Your profile"));
        let tip = if small { format!("{name}. {says}") } else { "Your profile".into() };
        if focus_ring(resp).on_hover_text(tip).clicked() {
            self.screen = Screen::Home;
        }
    }

    /// Jump to a champion from anywhere. Ctrl+K puts the cursor here.
    fn find_champion(&mut self, ui: &mut Ui, rect: Rect) {
        let r = search_box(ui, rect, &mut self.search, "Search for a champion");
        if self.search.is_empty() && !r.has_focus() {
            ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, "Ctrl K", body(SMALL), pal::muted());
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            r.request_focus();
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.search.clear();
        }
        let q = common::squash(&self.search);
        if q.is_empty() {
            return;
        }
        let mut found = self.look.find(&q);
        found.truncate(7);
        let mut go = found.first().copied().filter(|_| r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        Area::new(Id::unique("found")).order(Order::Foreground).fixed_pos(rect.left_bottom() + vec2(0.0, 6.0)).show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).inner_margin(6).show(ui, |ui| {
                ui.set_width(rect.width() - 12.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                if found.is_empty() {
                    ui.label(quiet("No champion by that name"));
                }
                for id in &found {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, ROUND, pal::line());
                    }
                    self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(5.0, 5.0), Vec2::splat(24.0)), &self.look.champ_url(*id), 5.0);
                    ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, self.look.champ_name(*id), strong(BODY), pal::ink());
                    if focus_ring(resp).clicked() {
                        go = Some(*id);
                    }
                }
            });
        });
        if let Some(id) = go {
            self.champ = id;
            self.screen = Screen::Champions;
            self.search.clear();
        }
    }

    fn rail(&mut self, ui: &mut Ui, rect: Rect) {
        // Dusk over the brush, between the links and you.
        let links = rect.top() + 12.0 + (NAV.len() + 1) as f32 * 42.0;
        let art = Rect::from_min_max(pos2(rect.left(), links - 30.0), pos2(rect.right() - 1.0, rect.bottom() - 66.0));
        if rect.width() > 100.0 && pal::now().key == "ember" && art.height() > 120.0 {
            let id = Id::unique("dusk");
            let t = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
                let img = image::load_from_memory(include_bytes!("../../assets/dusk.jpg")).unwrap().to_rgba8();
                let t = ui.ctx().load_texture("dusk", ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img), TextureOptions::LINEAR);
                ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
                t
            });
            let p = ui.painter().with_clip_rect(art);
            let tall = art.width() * 870.0 / 414.0;
            let mut m = Mesh::with_texture(t.id());
            m.add_rect_with_uv(Rect::from_min_max(pos2(art.left(), art.bottom() - tall), art.max), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            p.add(m);
            let top = art.top().max(art.bottom() - tall);
            fade(&p, Rect::from_min_max(pos2(art.left(), top), pos2(art.right(), top + art.height().min(tall) * 0.45)), pal::bg(), Color32::TRANSPARENT, true);
            fade(&p, art.with_min_y(art.bottom() - 40.0), Color32::TRANSPARENT, pal::bg(), true);
        }
        // The logo sits in the top bar's band, above the links.
        let small = rect.width() < 100.0;
        let top = rect.top() - BAR / 2.0;
        mark(ui, Rect::from_center_size(pos2(rect.left() + 30.0, top), Vec2::splat(26.0)));
        if !small {
            ui.painter().text(pos2(rect.left() + 51.0, top), Align2::LEFT_CENTER, "RustBush", title(16.0), pal::ink());
        }
        for (i, (s, icon, name)) in NAV.into_iter().chain([(Screen::Settings, ic::GEAR, "Settings")]).enumerate() {
            let r = Rect::from_min_size(pos2(rect.left(), rect.top() + 12.0 + i as f32 * 42.0), vec2(rect.width() - 10.0, 38.0));
            let resp = ui.interact(r, Id::unique(("rail", i)), Sense::click());
            let on = self.screen == s;
            let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.12);
            let right = CornerRadius { nw: 0, sw: 0, ne: ROUND as u8, se: ROUND as u8 };
            if t > 0.0 || resp.hovered() {
                ui.painter().rect_filled(r, right, mix(if resp.hovered() { pal::surface() } else { pal::bg() }, mix(pal::bg(), pal::accent(), 0.15), t));
            }
            if t > 0.0 {
                let h = r.height() * t;
                fade(ui.painter(), r.with_max_x(r.left() + r.width() * 0.6), pal::accent().gamma_multiply(0.22 * t), Color32::TRANSPARENT, false);
                let edge = Rect::from_center_size(pos2(r.left() + 1.5, r.center().y), vec2(3.0, h));
                glow(ui.painter(), edge, 1.0, pal::accent().gamma_multiply(0.6), 14);
                glow(ui.painter(), Rect::from_center_size(pos2(r.left() + 30.0, r.center().y), Vec2::splat(8.0)), 4.0, pal::accent().gamma_multiply(0.35), 18);
                ui.painter().rect_filled(edge, 0.0, pal::accent());
            }
            let ink = if on || resp.hovered() { pal::ink() } else { pal::muted() };
            ui.painter().text(pos2(r.left() + 30.0, r.center().y), Align2::CENTER_CENTER, icon, icons(17.0), if on { pal::accent() } else { ink });
            if !small {
                ui.painter().text(pos2(r.left() + 51.0, r.center().y), Align2::LEFT_CENTER, name, strong(LARGE), ink);
            }
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
            let resp = focus_ring(resp);
            let resp = if small { resp.on_hover_text(name) } else { resp };
            if resp.clicked() {
                self.screen = s;
            }
        }
        self.account(ui, Rect::from_min_max(pos2(rect.left() + 8.0, rect.bottom() - 62.0), rect.max - vec2(8.0, 8.0)));
    }

    fn toasts(&mut self, ctx: &Context) {
        let mut notes = self.notes.lock().unwrap();
        notes.retain(|n| n.2.elapsed() < Duration::from_secs(if n.1 { 4 } else { 9 }));
        if notes.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        let up = if self.side { -126.0 } else { -EDGE };
        Area::new(Id::unique("notes")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, up)).order(Order::Foreground).show(ctx, |ui| {
            ui.set_max_width(if self.side { 380.0 } else { 620.0 });
            for (says, good, _) in notes.iter() {
                let (icon, ink) = if *good { (ic::CHECK, pal::win()) } else { (ic::CLOSE, pal::loss()) };
                Frame::popup(ui.style()).fill(pal::raised()).corner_radius(8).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().interact_size.y = 18.0;
                        ui.label(RichText::new(icon).font(icons(17.0)).color(ink));
                        ui.add(Label::new(bold(says)).wrap());
                    });
                });
            }
        });
    }

    /// Search box plus a grid of champions. Returns the one clicked.
    pub fn champion_grid(&self, ui: &mut Ui, search: &mut String, size: f32) -> Option<u32> {
        ui.add(field(search, "Search champions").desired_width(f32::INFINITY));
        let found = self.look.find(search);
        ScrollArea::vertical().auto_shrink([false, false]).id_salt("champions").show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 8.0);
            self.look.roster(ui, &found, size, 0)
        }).inner
    }
}
