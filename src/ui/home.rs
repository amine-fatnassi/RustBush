//! Home: who you are and how it's going.
use super::{common::*, App, Screen};
use crate::{net::{Got, Net}, theme::*};
use egui::*;
use serde_json::Value;

#[derive(Default)]
pub struct State {
    name: String,
    region: String,
    tier_role: usize,
}

fn kda(m: &Value) -> f32 {
    (f(&m["kills"]) + f(&m["assists"])) / f(&m["deaths"]).max(1.0)
}

impl App {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        if self.cfg.riot_id.is_empty() {
            return self.sign_in(ui);
        }
        let me = self.me();
        if let Got::Failed(e) = &me {
            ui.label(heading("Couldn't load your profile"));
            ui.label(text(e));
            ui.horizontal(|ui| {
                if primary(ui, "Try again").clicked() {
                    self.look.net.forget("");
                }
                if button(ui, "Change Riot ID").clicked() {
                    self.cfg.riot_id.clear();
                }
            });
            return;
        }
        scroll(ui, "home", |ui| {
            let blank = Value::Null;
            let me = me.ok().map_or(&blank, |v| &**v);
            let region = self.cfg.region.clone();
            let (id, puuid) = (me["fcId"].as_u64().unwrap_or(0), me["puuid"].as_str().unwrap_or("").to_string());
            let wait = |ok: bool, path: String| if ok { self.look.net.url(Net::region_url(&region, &path)) } else { Got::Loading };
            let season = wait(id > 0, format!("seasonPerformance/{id}/420"));
            let history = wait(id > 0, format!("matchHistory/{region}/{id}"));
            let games: Vec<Value> = history.ok().and_then(|h| h["data"].as_array()).into_iter().flatten().take(20).cloned().collect();

            // Who you are, over the art of the champion you play most
            let top = season.ok().and_then(|s| s["topChamps"][0]["championId"].as_u64()).or_else(|| games.first()?["championId"].as_u64());
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 146.0), Sense::hover());
            let page = self.page;
            ui.scope(|ui| {
                ui.set_clip_rect(page);
                let wide = if page.width() < 1080.0 { 620.0 } else if page.width() < 1400.0 { 920.0 } else { 1240.0 };
                self.look.hero(ui, top.unwrap_or(0) as u32, Rect::from_x_y_ranges(page.x_range(), row.top()..=row.bottom() + 34.0), wide);
            });
            let face = Rect::from_center_size(pos2(row.left() + 24.0 + 40.0, row.center().y), Vec2::splat(80.0));
            glow(ui.painter(), face, 40.0, pal::accent().gamma_multiply(0.3), 20);
            self.look.pic_at(ui, face, &me["profileIconId"].as_u64().map(|i| self.look.net.profile_url(i)).unwrap_or_default(), 40.0);
            ui.painter().circle_stroke(face.center(), 41.0, Stroke::new(2.0, pal::accent()));
            let (name, tag) = self.cfg.riot_id.split_once('#').unwrap_or((&self.cfg.riot_id, ""));
            let x = face.right() + 20.0;
            let n = fit(ui, pos2(x, row.center().y - 2.0), Align2::LEFT_BOTTOM, 330.0, name, title(28.0), pal::ink());
            ui.painter().text(pos2(n.right() + 8.0, n.bottom() - 5.0), Align2::LEFT_BOTTOM, format!("#{tag}"), body(LARGE), pal::muted());
            // The client's own word on rank first; FaceCheck's record only until League has been opened once.
            let rank = match self.cfg.rank.as_object() {
                Some(r) => rank_text(&self.cfg.rank["RANKED_SOLO_5x5"]).unwrap_or(if r.is_empty() { "Unranked".into() } else { "Unranked in Solo/Duo".into() }),
                None => {
                    let r = wait(!puuid.is_empty(), format!("rank/by-puuid/{region}/{puuid}"));
                    r.ok().and_then(|r| rank_text(&r["RANKED_SOLO_5x5"])).map(|r| format!("{r} on FaceCheck's record")).unwrap_or_default()
                }
            };
            let mut at = pos2(x, row.center().y + 16.0);
            // Without the client's word the tier comes from the text itself, whoever it's from.
            let tier = rank.split([' ', ',']).next().unwrap_or("").to_ascii_uppercase();
            if emblem(ui, &tier, Rect::from_center_size(pos2(x + 14.0, at.y), Vec2::splat(30.0))) {
                at.x += 36.0;
            }
            if !rank.is_empty() {
                at.x = ui.painter().text(at, Align2::LEFT_CENTER, &rank, strong(LARGE), pal::accent()).right() + 12.0;
            }
            if let Some(l) = me["summonerLevel"].as_u64() {
                if !rank.is_empty() {
                    ui.painter().vline(at.x, at.y - 6.0..=at.y + 6.0, Stroke::new(1.0, pal::line()));
                    at.x += 12.0;
                }
                ui.painter().text(at, Align2::LEFT_CENTER, format!("Level {l}"), body(LARGE), pal::ink());
            }
            ui.add_space(4.0);

            if let Some(id) = stat_cards(ui, &self.look, &games, &history, &season) {
                self.match_id = id;
                self.screen = Screen::Postgame;
            }
            ui.add_space(4.0);

            let side = (ui.available_width() * 0.3).clamp(292.0, 380.0);
            columns(ui, side, |left, right| {
                left.set_width(left.available_width() + 4.0); // the same gap as between the cards above
                card(left, 14.0, |ui| {
                    let head = panel_head(ui, ic::DRAFT, "Match History");
                    if more(ui, head, "View all") {
                        self.match_id.clear();
                        self.screen = Screen::Postgame;
                    }
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut open = None;
                    self.look.show(ui, &history, |ui, _| {
                        if games.is_empty() {
                            ui.label(quiet("No recent matches on record."));
                            return;
                        }
                        let c = Cols::of(ui.available_width());
                        heads(ui, &[("Champion", 0.0), ("Result", c.result), ("KDA", c.kda), ("CS", c.cs), ("Items", c.items), ("Length", -28.0)]);
                        for m in &games {
                            if self.match_row(ui, m, &c) {
                                open = m["matchId"].as_str().map(String::from);
                            }
                        }
                    });
                    if let Some(id) = open {
                        self.match_id = id;
                        self.screen = Screen::Postgame;
                    }
                });
                left.add_space(PAD);

                card(right, 14.0, |ui| {
                    ui.scope(|ui| self.best_champions(ui, &season));
                    ui.add_space(10.0);
                    self.tier_list(ui);
                });
                right.add_space(PAD);
            });
        });
    }

    /// The champions you play most this season: win rate and games, side by side.
    fn best_champions(&mut self, ui: &mut Ui, season: &Got) {
        let head = panel_head(ui, ic::TROPHY, "Your Champions");
        ui.painter().text(head.right_center(), Align2::RIGHT_CENTER, "This season", body(SMALL), pal::muted());
        self.look.show(ui, season, |ui, s| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let list = s["topChamps"].as_array();
            if list.is_none_or(|l| l.is_empty()) {
                ui.label(quiet("No ranked games recorded yet."));
            }
            for c in list.into_iter().flatten().take(5) {
                let (id, n) = (u(&c["championId"]), f(&c["games"]));
                let wr = 100.0 * f(&c["wins"]) / n.max(1.0);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r.expand2(vec2(8.0, 0.0)), ROUND, mix(pal::surface(), pal::raised(), 0.6));
                }
                self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(0.0, 8.0), Vec2::splat(38.0)), &self.look.champ_url(id), 19.0);
                let x = r.left() + 50.0;
                let says = format!("{n:.0} game{}", if n == 1.0 { "" } else { "s" });
                let right = ui.painter().text(r.right_top() + vec2(0.0, 7.0), Align2::RIGHT_TOP, format!("{wr:.0}%"), title(16.0), pal::accent()).left();
                let below = ui.painter().text(r.right_top() + vec2(0.0, 25.0), Align2::RIGHT_TOP, says, body(SMALL), pal::muted()).left();
                fit(ui, pos2(x, r.top() + 7.0), Align2::LEFT_TOP, right - x - 8.0, &self.look.champ_name(id), strong(BODY), pal::ink());
                let k = (f(&c["kills"]) + f(&c["assists"])) / f(&c["deaths"]).max(0.1);
                fit(ui, pos2(x, r.top() + 25.0), Align2::LEFT_TOP, below - x - 8.0, &format!("{k:.1} KDA · {:.1} CS/min", f(&c["csPerMinute"])), body(SMALL), pal::muted());
                bar(ui.painter(), Rect::from_min_max(pos2(x, r.bottom() - 8.0), pos2(r.right(), r.bottom() - 5.0)), wr / 100.0, pal::accent());
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, self.look.champ_name(id)));
                if focus_in(ui, resp, ROUND).clicked() {
                    self.champ = id;
                    self.screen = Screen::Stats;
                }
            }
        });
    }

    fn match_row(&self, ui: &mut Ui, m: &Value, c: &Cols) -> bool {
        let win = m["win"] == true;
        let (r, resp) = line(ui, 46.0, Sense::click());
        if !ui.is_rect_visible(r) {
            return false;
        }
        let p = ui.painter().clone();
        let champ = u(&m["championId"]);
        let name = self.look.champ_name(champ);
        self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(0.0, 7.0), Vec2::splat(32.0)), &self.look.champ_url(champ), 5.0);
        let two = |x: f32, room: f32, big: &str, small: &str| {
            fit(ui, pos2(r.left() + x, r.top() + 7.0), Align2::LEFT_TOP, room, big, strong(BODY), pal::ink());
            fit(ui, pos2(r.left() + x, r.top() + 24.0), Align2::LEFT_TOP, room, small, body(SMALL), pal::muted());
        };
        two(42.0, c.result - 48.0, &name, queue_name(m["queueId"].as_u64().unwrap_or(0)));
        let ink = if win { pal::win() } else { pal::loss() };
        let badge = Rect::from_min_size(pos2(r.left() + c.result, r.center().y - 11.0), vec2(44.0, 22.0));
        p.rect_filled(badge, 5.0, mix(pal::surface(), ink, 0.2));
        p.text(badge.center(), Align2::CENTER_CENTER, if win { "Win" } else { "Loss" }, strong(SMALL), ink);
        two(c.kda, c.cs - c.kda - 6.0, &format!("{} / {} / {}", m["kills"], m["deaths"], m["assists"]), &format!("{:.1} KDA", kda(m)));
        two(c.cs, c.items - c.cs - 6.0, &m["cs"].to_string(), &format!("{:.1} / min", f(&m["csPerMinute"])));
        let secs = m["gameDuration"].as_i64().unwrap_or(0);
        p.text(pos2(r.right() - 28.0, r.center().y), Align2::RIGHT_CENTER, format!("{} min", secs / 60), body(BODY), pal::muted());
        let go = pos2(r.right() - 10.0, r.center().y);
        p.circle_filled(go, 10.0, if resp.hovered() { mix(pal::surface(), pal::accent(), 0.35) } else { pal::raised() });
        p.text(go, Align2::CENTER_CENTER, ic::RIGHT, icons(13.0), pal::ink());
        let items: Vec<u32> = m["items"].as_array().into_iter().flatten().map(u).filter(|i| *i > 0).collect();
        for i in 0..7 {
            let at = Rect::from_min_size(pos2(r.left() + c.items + i as f32 * (c.item + 3.0), r.center().y - c.item / 2.0), Vec2::splat(c.item));
            match items.get(i) {
                Some(id) => self.look.pic_at(ui, at, &self.look.net.item_url(*id), 4.0),
                None => drop(p.rect_filled(at, 4.0, mix(pal::surface(), pal::raised(), 0.5))),
            }
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} with {name}, open the report", if win { "Win" } else { "Loss" })));
        resp.clicked()
    }

    fn tier_list(&mut self, ui: &mut Ui) {
        ui.label(label("Strongest right now"));
        let options: Vec<(usize, &str)> = ROLES.iter().enumerate().map(|(i, r)| (i, r.1)).chain([(5, "ARAM")]).collect();
        tabs_wide(ui, &mut self.home.tier_role, &options);
        let table = self.look.net.table("champTiers");
        self.look.show(ui, &table, |ui, t| {
            let t = &t["data"];
            let t = if self.home.tier_role == 5 { &t["ARAM"] } else { &t["RANKED_SOLO_5x5"][ROLES[self.home.tier_role].0] };
            ui.spacing_mut().item_spacing.y = 6.0;
            for tier in ["S+", "S", "A"] {
                let ids: Vec<u32> = t[tier].as_array().into_iter().flatten().map(u).collect();
                if ids.is_empty() {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 34.0), Sense::hover());
                    let top = tier == "S+";
                    ui.painter().circle_filled(r.center(), 12.0, if top { mix(pal::surface(), pal::accent(), 0.3) } else { pal::raised() });
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, tier, strong(11.5), if top { pal::accent() } else { pal::ink() });
                    for id in ids.iter().take(((ui.available_width() + 6.0) / 40.0) as usize) {
                        if self.look.champ_tile(ui, *id, 34.0, false).clicked() {
                            self.champ = *id;
                            self.screen = Screen::Champions;
                        }
                    }
                });
            }
        });
    }

    fn sign_in(&mut self, ui: &mut Ui) {
        ui.add_space(70.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 420.0) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(420.0);
                let (r, _) = ui.allocate_exact_size(vec2(88.0, 88.0), Sense::hover());
                mark(ui, r);
                ui.add_space(GAP);
                ui.label(RichText::new("Who's playing?").font(title(DISPLAY)));
                ui.label(text("Open the League client and RustBush picks up your account by itself. Or type your Riot ID to look around first."));
                ui.add_space(PAD);
                let table = self.look.net.table("regions");
                let regions: Vec<String> = table.ok().and_then(|t| t["regions"].as_array()).into_iter().flatten()
                    .filter_map(|r| r["host"].as_str().map(String::from)).collect();
                if self.home.region.is_empty() {
                    self.home.region = "EUW".into();
                }
                let mut go = false;
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("region").selected_text(bold(&self.home.region)).width(76.0).show_ui(ui, |ui| {
                        for r in regions {
                            ui.selectable_value(&mut self.home.region, r.clone(), r);
                        }
                    });
                    let e = ui.add(field(&mut self.home.name, "Name#TAG").desired_width(220.0));
                    go = e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    go |= primary(ui, "Continue").clicked();
                });
                if go {
                    let id = self.home.name.trim().to_string();
                    if id.split_once('#').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) {
                        (self.cfg.region, self.cfg.riot_id) = (self.home.region.clone(), id);
                        self.save();
                    } else {
                        self.note("Include the tag after your name, like Name#EUW", false);
                    }
                }
            });
        });
    }
}

/// Where a match's columns start, from the room there is.
struct Cols {
    result: f32,
    kda: f32,
    cs: f32,
    items: f32,
    item: f32,
}
impl Cols {
    fn of(w: f32) -> Self {
        let result = (w * 0.235).max(148.0);
        let kda = result + (w * 0.1).max(60.0);
        let cs = kda + (w * 0.13).max(86.0);
        let items = cs + (w * 0.11).max(70.0);
        Self { result, kda, cs, items, item: ((w - 82.0 - items) / 7.0 - 3.0).clamp(18.0, 28.0).floor() }
    }
}

/// A link at the right end of a panel's head.
fn more(ui: &mut Ui, head: Rect, words: &str) -> bool {
    let g = ui.painter().layout_no_wrap(words.into(), strong(BODY), pal::accent());
    let r = Rect::from_min_max(pos2(head.right() - g.size().x - 26.0, head.top()), head.max);
    let resp = ui.interact(r, ui.scope_id().with(words), Sense::click());
    let ink = if resp.hovered() { mix(pal::accent(), pal::ink(), 0.35) } else { pal::accent() };
    ui.painter().text(r.left_center() + vec2(2.0, 0.0), Align2::LEFT_CENTER, words, strong(BODY), ink);
    ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::CENTER_CENTER, ic::ARROW, icons(14.0), ink);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    focus_in(ui, resp, ROUND).clicked()
}

/// One chart: a value for each game, oldest first, and the game it belongs to.
struct Trend<'a> {
    points: Vec<(f32, &'a Value)>,
    ink: Color32,
    bars: bool,
    says: &'static str,
}

/// Averages over a few games in a row, so one odd game doesn't hide which way things go.
fn rolling<'a>(games: &'a [Value], over: usize, value: impl Fn(&Value) -> f32) -> Vec<(f32, &'a Value)> {
    let old: Vec<&Value> = games.iter().rev().collect();
    (0..old.len()).map(|i| {
        let some = &old[i.saturating_sub(over - 1)..=i];
        (some.iter().map(|g| value(g)).sum::<f32>() / some.len() as f32, old[i])
    }).skip(if old.len() > 2 * over { over - 1 } else { 0 }).collect()
}

/// The season's win rate after each of your latest ranked games: today's totals, with the games taken back one by one.
fn season_line(games: &[Value], (mut w, mut l): (f32, f32)) -> Vec<(f32, &Value)> {
    let mut out = vec![];
    for g in games.iter().filter(|g| g["queueId"] == 420) {
        if w + l < 1.0 {
            break;
        }
        out.push((100.0 * w / (w + l), g));
        let side = if g["win"] == true { &mut w } else { &mut l };
        *side = (*side - 1.0).max(0.0);
    }
    out.reverse();
    out
}

/// Four equal cards, each with your latest games drawn beside its number. Returns the match pressed in a chart.
fn stat_cards(ui: &mut Ui, look: &Look, games: &[Value], history: &Got, season: &Got) -> Option<String> {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
    let n = games.len() as f32;
    let sum = |k: &str| games.iter().map(|g| f(&g[k])).sum::<f32>();
    let wins = games.iter().filter(|g| g["win"] == true).count();
    let last = if games.is_empty() { "Last games".to_string() } else if n == 1.0 { "Last game".into() } else { format!("Last {n:.0} games") };
    let some = |s: String| if games.is_empty() { "–".to_string() } else { s };
    // Nothing to show yet isn't the same as nothing on record.
    let why = |got: &Got, empty: &str| match got { Got::Loading => "Loading", Got::Failed(_) => "Couldn't load", Got::Ready(_) => empty }.to_string();
    let none = |s: String| if games.is_empty() { why(history, "No games on record") } else { s };
    let total = season.ok().map(|s| &s["summary"]).map(|s| (f(&s["wins"]), f(&s["losses"]))).filter(|t| t.0 + t.1 > 0.0);
    let (hot, cool) = (pal::accent(), pal::cool());
    let cards = [
        (ic::BARS, "This season".to_string(), total.map_or("–".into(), |(w, l)| format!("{:.0}%", 100.0 * w / (w + l))),
         total.map_or(why(season, "No ranked games on record"), |(w, l)| format!("{w:.0}W · {l:.0}L")),
         Trend { points: total.map(|t| season_line(games, t)).unwrap_or_default(), ink: hot, bars: false, says: "Season win rate after this game" }),
        (ic::GAMEPAD, last, some(format!("{:.0}%", 100.0 * wins as f32 / n)), none(format!("{wins}W · {}L", games.len() - wins)),
         Trend { points: rolling(games, 5, |g| if g["win"] == true { 100.0 } else { 0.0 }), ink: cool, bars: false, says: "Win rate over 5 games up to this one" }),
        (ic::STAR, "KDA".into(), some(format!("{:.1}", (sum("kills") + sum("assists")) / sum("deaths").max(1.0))),
         none(format!("{:.1} / {:.1} / {:.1}", sum("kills") / n, sum("deaths") / n, sum("assists") / n)),
         Trend { points: rolling(games, 3, kda), ink: cool, bars: false, says: "KDA over 3 games up to this one" }),
        (ic::CLOCK, "CS / min".into(), some(format!("{:.1}", sum("csPerMinute") / n)), none(format!("{:.0} a game", sum("cs") / n)),
         Trend { points: rolling(games, 1, |g| f(&g["csPerMinute"])), ink: cool, bars: true, says: "CS a minute" }),
    ];
    const APART: f32 = 12.0;
    let w = (all.width() - 3.0 * APART) / 4.0;
    let mut hit = None;
    for (i, (icon, name, big, small, trend)) in cards.into_iter().enumerate() {
        let r = Rect::from_min_size(all.min + vec2(i as f32 * (w + APART), 0.0), vec2(w, all.height()));
        let p = ui.painter().clone();
        p.rect(r, ROUND_CARD + 2.0, pal::surface(), Stroke::new(1.0, pal::line()), StrokeKind::Inside);
        let r = r.shrink2(vec2(16.0, 13.0));
        let at = r.min + vec2(8.0, 8.0);
        glow(&p, Rect::from_center_size(at, Vec2::splat(8.0)), 4.0, pal::accent().gamma_multiply(0.3), 16);
        p.text(at, Align2::CENTER_CENTER, icon, icons(16.0), pal::accent());
        p.text(r.min + vec2(26.0, 8.0), Align2::LEFT_CENTER, name, strong(BODY), pal::ink());
        p.text(r.min + vec2(0.0, 23.0), Align2::LEFT_TOP, big, title(26.0), pal::ink());
        let s = p.text(r.left_bottom() + vec2(0.0, 2.0), Align2::LEFT_BOTTOM, small, body(SMALL), pal::muted());
        if trend.points.len() > 1 {
            let left = (s.right() + 18.0).max(r.right() - 130.0);
            hit = chart(ui, look, Rect::from_min_max(pos2(left, r.top() + 24.0), r.max), &trend, i).or(hit);
        }
    }
    hit
}

/// A curve through all the points.
fn smooth(q: &[Pos2], area: Rect) -> Vec<Pos2> {
    let at = |i: isize| q[i.clamp(0, q.len() as isize - 1) as usize].to_vec2();
    let mut out = vec![];
    for i in 0..q.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for s in 0..8 {
            let t = s as f32 / 8.0;
            let v = 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push(pos2(v.x, v.y.clamp(area.top(), area.bottom())));
        }
    }
    out.extend(q.last());
    out
}

/// Oldest on the left. Pointing at a game names it, pressing it opens its report.
fn chart(ui: &Ui, look: &Look, area: Rect, t: &Trend, id: usize) -> Option<String> {
    let p = ui.painter();
    let step = area.width() / t.points.len() as f32;
    let half = ((step - 2.5) / 2.0).clamp(1.0, 5.0);
    let top = t.points.iter().map(|v| v.0).fold(f32::MIN, f32::max);
    // Bars stand on zero; a line shows the way it moves.
    let low = if t.bars { 0.0 } else { t.points.iter().map(|v| v.0).fold(f32::MAX, f32::min) };
    let y = |v: f32| area.bottom() - 4.0 - (area.height() - 8.0) * (v - low) / (top - low).max(0.001);
    let at: Vec<Pos2> = t.points.iter().enumerate().map(|(i, v)| pos2(area.left() + (i as f32 + 0.5) * step, y(v.0))).collect();
    if !t.bars {
        let line = smooth(&at, area);
        let mut m = Mesh::default();
        for (i, q) in line.iter().enumerate() {
            m.colored_vertex(*q, t.ink.gamma_multiply(0.35));
            m.colored_vertex(pos2(q.x, area.bottom() + 2.0), Color32::TRANSPARENT);
            if i > 0 {
                let k = 2 * i as u32;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(m);
        p.add(Shape::line(line.clone(), Stroke::new(5.0, t.ink.gamma_multiply(0.16))));
        p.add(Shape::line(line, Stroke::new(2.0, t.ink)));
    }
    let mut hit = None;
    for (i, (v, g)) in t.points.iter().enumerate() {
        let col = Rect::from_min_size(pos2(area.left() + i as f32 * step, area.top()), vec2(step, area.height()));
        let r = ui.interact(col, ui.scope_id().with(("game", id, i)), Sense::CLICK);
        if t.bars {
            let b = Rect::from_min_max(pos2(at[i].x - half, at[i].y.min(area.bottom() - 3.0)), pos2(at[i].x + half, area.bottom()));
            let ink = if r.hovered() { mix(t.ink, pal::ink(), 0.4) } else { t.ink };
            p.rect_filled(b, 2.0, mix(pal::surface(), ink, 0.62 + 0.38 * i as f32 / t.points.len() as f32));
        } else if r.hovered() {
            p.circle(at[i], 4.0, t.ink, Stroke::new(1.5, pal::ink()));
        }
        let r = r.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui_at_pointer(|ui| {
            ui.label(bold(format!("{} with {}", if g["win"] == true { "Won" } else { "Lost" }, look.champ_name(u(&g["championId"])))));
            ui.label(text(format!("{} / {} / {}, {:.1} KDA, {:.1} CS a minute", g["kills"], g["deaths"], g["assists"], kda(g), f(&g["csPerMinute"]))));
            let v = if top > 20.0 { format!("{v:.1}%") } else { format!("{v:.1}") };
            ui.label(quiet(format!("{}: {v}. Click for the full report", t.says)));
        });
        if r.clicked() {
            hit = g["matchId"].as_str().map(String::from);
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn season_line_ends_at_todays_rate() {
        let g = |win: bool, q: u32| json!({"win": win, "queueId": q});
        let games = [g(true, 420), g(false, 450), g(false, 420), g(true, 420)]; // newest first, one ARAM
        let line: Vec<f32> = season_line(&games, (5.0, 5.0)).iter().map(|p| p.0.round()).collect();
        assert_eq!(line, [50.0, 44.0, 50.0]); // 4-4, 4-5, 5-5
    }
}
