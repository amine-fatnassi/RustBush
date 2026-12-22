//! Post-game: what went well, how you did against your opponent, and the full scoreboard.
use super::{common::*, App};
use crate::{net::{Got, Net}, theme::*};
use egui::*;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Performance,
    Comparison,
    Scoreboard,
}

#[derive(Default)]
pub struct State {
    tab: Tab,
}

impl State {
    pub fn open(&mut self, sub: &str) {
        self.tab = match sub { "comparison" => Tab::Comparison, "scoreboard" => Tab::Scoreboard, _ => Tab::Performance };
    }
}

fn sentiment(s: &Value) -> Color32 {
    match s.as_str() {
        Some("good") => pal::win(),
        Some("bad") => pal::loss(),
        _ => pal::muted(),
    }
}

impl App {
    pub(super) fn post_game(&mut self, ui: &mut Ui) {
        let me = self.me();
        let region = self.cfg.region.clone();
        let Got::Ready(me) = me else {
            let why = if self.cfg.riot_id.is_empty() { Got::Failed("Add your Riot ID on the Home tab first.".into()) } else { me };
            return self.look.show(ui, &why, |_, _| {});
        };
        let history = self.look.net.url(Net::region_url(&region, &format!("matchHistory/{region}/{}", me["fcId"])));
        if self.match_id.is_empty() {
            let last = self.look.net.url(Net::region_url(&region, &format!("lastGame/by-puuid/{region}/{}", me["puuid"].as_str().unwrap_or(""))));
            match &last {
                Got::Ready(v) => self.match_id = v["gameId"].as_str().map(String::from).unwrap_or_else(|| v["gameId"].to_string()),
                other => return self.look.show(ui, other, |_, _| {}),
            }
        }
        let regions = self.look.net.table("regions");
        let platform = regions.ok().and_then(|t| t["regions"].as_array()).into_iter().flatten().find(|r| r["host"] == region.as_str())
            .and_then(|r| r["platform"].as_str()).unwrap_or("").to_string();
        if platform.is_empty() {
            return self.look.show(ui, &regions, |ui, _| drop(ui.label(text("Post-game isn't available in this region."))));
        }
        let (name, tag) = self.cfg.riot_id.split_once('#').unwrap_or_default();
        let got = self.look.net.url(format!("https://fc-pga.convexapps.com/matches/{platform}_{}?game_name={}&tag_line={}", self.match_id, encode(name), encode(tag)));

        // Recent matches, to step between reports
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for m in history.ok().and_then(|h| h["data"].as_array()).into_iter().flatten().take(((ui.available_width() / 42.0) as usize).min(20)) {
                let id = m["matchId"].as_str().unwrap_or("");
                let r = self.look.champ_pic(ui, u(&m["championId"]), 36.0).on_hover_cursor(CursorIcon::PointingHand);
                let line = Rect::from_min_size(r.rect.left_bottom() + vec2(0.0, 5.0), vec2(36.0, 2.0));
                ui.painter().rect_filled(line, 1.0, if m["win"] == true { pal::win() } else { pal::loss() });
                if id == self.match_id {
                    ui.painter().rect_stroke(r.rect.expand(2.0), 7.0, Stroke::new(2.0, pal::ink()), StrokeKind::Outside);
                }
                if r.clicked() {
                    self.match_id = id.into();
                }
            }
        });
        ui.add_space(PAD);
        match &got {
            Got::Ready(v) => self.report(ui, &v["results"]),
            other => self.look.show(ui, other, |_, _| {}),
        }
    }

    fn report(&mut self, ui: &mut Ui, r: &Value) {
        let g = &r["general"];
        let mine = g["teamId"].to_string().replace('"', "");
        let role = g["role"].as_str().unwrap_or("").to_string();
        let foes = if mine == "100" { "200" } else { "100" };
        let me = &r["summoners"][&mine][&role];
        if !me.is_object() {
            ui.label(text("There's no report for this match. Remakes, Arena and custom games don't have one."));
            return;
        }
        let win = g["win"].as_bool().unwrap_or(r["teams"][&mine]["win"] == true);
        ui.horizontal(|ui| {
            self.look.champ_pic(ui, u(&me["championId"]), 56.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(if win { "You won" } else { "You lost" }).font(title(DISPLAY)).color(if win { pal::win() } else { pal::loss() }));
                let s = g["gameDuration"].as_i64().unwrap_or(0);
                ui.label(quiet(format!("{} as {}, {}:{:02}", queue_name(g["queueId"].as_u64().unwrap_or(0)), self.look.champ_name(u(&me["championId"])), s / 60, s % 60)));
            });
            ui.add_space(EDGE);
            for t in me["goldTags"].as_array().into_iter().flatten() {
                chip(ui, t["tag_name"].as_str().unwrap_or(""), pal::accent()).on_hover_text(t["description"].as_str().unwrap_or(""));
            }
        });
        ui.add_space(GAP);
        tabs(ui, &mut self.postgame.tab, &[(Tab::Performance, "Performance"), (Tab::Comparison, "You and your opponent"), (Tab::Scoreboard, "Scoreboard")]);
        ui.add_space(12.0);
        scroll(ui, self.postgame.tab as u8, |ui| {
            match self.postgame.tab {
                Tab::Performance => performance(ui, me),
                Tab::Comparison => self.comparison(ui, me, &r["summoners"][foes][&role]),
                Tab::Scoreboard => self.scoreboard(ui, r, &mine, &role),
            }
            ui.add_space(EDGE);
        });
    }

    fn comparison(&mut self, ui: &mut Ui, a: &Value, b: &Value) {
        if !b.is_object() {
            ui.label(text("Your lane opponent couldn't be worked out for this match."));
            return;
        }
        let w = ui.available_width();
        let (mid, half) = (w / 2.0, w / 2.0 - 190.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
        for (p, x, dir) in [(a, mid - 100.0, -1.0), (b, mid + 100.0, 1.0)] {
            let c = pos2(r.left() + x + dir * 24.0, r.center().y);
            self.look.pic_at(ui, Rect::from_center_size(c, Vec2::splat(48.0)), &self.look.champ_url(u(&p["championId"])), 9.0);
            let al = if dir < 0.0 { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
            ui.painter().text(c + vec2(dir * 36.0, 0.0), al, p["gameName"].as_str().unwrap_or(""), strong(LARGE), if dir < 0.0 { pal::accent() } else { pal::ink() });
        }
        for (k, name, more, digits) in [
            ("kills", "Kills", true, 0), ("deaths", "Deaths", false, 0), ("assists", "Assists", true, 0), ("killParticipation", "Kill participation", true, 9),
            ("damagePerMinute", "Damage per minute", true, 0), ("damageDealtToObjectives", "Damage to objectives", true, 0), ("cs", "CS", true, 0),
            ("csPerMinute", "CS per minute", true, 1), ("goldPerMinute", "Gold per minute", true, 0), ("visionScore", "Vision score", true, 0),
        ] {
            let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
            let (va, vb) = (f(&a[k]), f(&b[k]));
            let top = va.max(vb).max(0.001);
            let show = |v: f32| match digits { 9 => format!("{:.0}%", v * 100.0), 1 => format!("{v:.1}"), _ => thousands(v) };
            ui.painter().text(pos2(r.left() + mid, r.center().y), Align2::CENTER_CENTER, name, body(BODY), pal::muted());
            for (v, dir, won) in [(va, -1.0, va == vb || (va > vb) == more), (vb, 1.0, va == vb || (vb > va) == more)] {
                let x = r.left() + mid + dir * 90.0;
                let al = if dir < 0.0 { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
                ui.painter().text(pos2(x, r.center().y), al, show(v), strong(BODY), if won { pal::ink() } else { pal::muted() });
                let x = x + dir * 64.0;
                let end = x + dir * half * v / top;
                ui.painter().rect_filled(Rect::from_two_pos(pos2(x, r.center().y - 3.0), pos2(end, r.center().y + 3.0)), 2.0, if won { if dir < 0.0 { pal::win() } else { pal::loss() } } else { pal::line() });
            }
        }
        ui.add_space(PAD);
        ui.label(RichText::new("When each item was finished").font(strong(LARGE)));
        let end = [a, b].iter().flat_map(|p| p["itemsTimeline"].as_array().into_iter().flatten()).map(|i| f(&i["timestamp"])).fold(1.0, f32::max);
        for p in [a, b] {
            let (r, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
            self.look.pic_at(ui, Rect::from_min_size(r.min, Vec2::splat(34.0)), &self.look.champ_url(u(&p["championId"])), 7.0);
            if p["itemsTimeline"].as_array().is_none_or(|i| i.is_empty()) {
                ui.painter().text(pos2(r.left() + 52.0, r.top() + 17.0), Align2::LEFT_CENTER, "No finished items recorded", body(BODY), pal::muted());
                continue;
            }
            let line = (r.left() + 52.0, r.right() - 40.0);
            ui.painter().hline(line.0..=line.1, r.top() + 17.0, Stroke::new(2.0, pal::raised()));
            let mut last = f32::MIN;
            for i in p["itemsTimeline"].as_array().into_iter().flatten() {
                let t = f(&i["timestamp"]);
                let x = (line.0 + (line.1 - line.0) * t / end).max(last + 40.0);
                last = x;
                self.look.pic_at(ui, Rect::from_min_size(pos2(x, r.top() + 2.0), Vec2::splat(30.0)), &self.look.net.item_url(u(&i["itemId"])), 5.0);
                ui.painter().text(pos2(x + 15.0, r.top() + 36.0), Align2::CENTER_TOP, format!("{:.0} min", t / 60000.0), body(SMALL), pal::muted());
            }
        }
    }

    fn scoreboard(&mut self, ui: &mut Ui, r: &Value, mine: &str, role: &str) {
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = 0.0;
        let xs = [206.0, 256.0, 346.0, 396.0, 448.0, 556.0, 626.0];
        let top = ["100", "200"].iter().flat_map(|t| r["summoners"][*t].as_object().into_iter().flatten()).map(|(_, p)| f(&p["totalDamageDealtToChampions"])).fold(1.0, f32::max);
        for side in [mine, if mine == "100" { "200" } else { "100" }] {
            let t = &r["teams"][side];
            let (h, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
            ui.painter().hline(h.x_range(), h.bottom() - 0.5, Stroke::new(1.0, pal::hair()));
            let color = if side == "100" { pal::win() } else { pal::loss() };
            ui.painter().text(h.left_center(), Align2::LEFT_CENTER, format!("{}, {}", if side == "100" { "Blue side" } else { "Red side" }, if t["win"] == true { "won" } else { "lost" }), strong(LARGE), color);
            for (x, s) in xs.iter().zip(["Runes", "KDA", "CS", "KP", "Damage", "Gold", "Items"]) {
                ui.painter().text(pos2(h.left() + x, h.center().y), Align2::LEFT_CENTER, s, body(SMALL), pal::muted());
            }
            for (key, _) in ROLES {
                let p = &r["summoners"][side][key.to_lowercase()];
                if !p.is_object() {
                    continue;
                }
                let me = side == mine && key.eq_ignore_ascii_case(role);
                let (row, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
                if me {
                    ui.painter().rect_filled(row.expand2(vec2(8.0, 0.0)), ROUND, pal::surface());
                }
                ui.painter().hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, pal::hair()));
                let at = |x: f32| pos2(row.left() + x, row.center().y);
                self.look.pic_at(ui, Rect::from_min_size(row.min + vec2(0.0, 6.0), Vec2::splat(30.0)), &self.look.champ_url(u(&p["championId"])), 6.0);
                let clip = ui.painter().with_clip_rect(Rect::from_min_max(row.min, pos2(at(xs[0]).x - 8.0, row.max.y)));
                clip.text(row.min + vec2(40.0, 5.0), Align2::LEFT_TOP, p["gameName"].as_str().unwrap_or(""), strong(BODY), if me { pal::accent() } else { pal::ink() });
                let sub = format!("{}, level {}{}", role_name(key), p["champLevel"], if p["mvp"] == true { ", MVP" } else { "" });
                clip.text(row.min + vec2(40.0, 22.0), Align2::LEFT_TOP, sub, body(SMALL), pal::muted());
                self.look.pic_at(ui, Rect::from_min_size(at(xs[0]) - vec2(0.0, 13.0), Vec2::splat(26.0)), &self.look.net.rune_url(u(&p["runes"]["ids"][0])), 0.0);
                let q = ui.painter().clone();
                q.text(at(xs[1]), Align2::LEFT_CENTER, format!("{} / {} / {}", p["kills"], p["deaths"], p["assists"]), strong(BODY), pal::ink());
                q.text(at(xs[2]), Align2::LEFT_CENTER, p["cs"].to_string(), body(BODY), pal::ink());
                q.text(at(xs[3]), Align2::LEFT_CENTER, format!("{:.0}%", 100.0 * f(&p["killParticipation"])), body(BODY), pal::ink());
                let d = f(&p["totalDamageDealtToChampions"]);
                q.text(at(xs[4]) - vec2(0.0, 4.0), Align2::LEFT_CENTER, thousands(d), body(BODY), pal::ink());
                q.rect_filled(Rect::from_min_size(at(xs[4]) + vec2(0.0, 8.0), vec2(80.0, 3.0)), 1.5, pal::raised());
                q.rect_filled(Rect::from_min_size(at(xs[4]) + vec2(0.0, 8.0), vec2(80.0 * d / top, 3.0)), 1.5, color);
                q.text(at(xs[5]), Align2::LEFT_CENTER, thousands(f(&p["goldEarned"])), body(BODY), pal::ink());
                for (i, it) in p["build"].as_array().into_iter().flatten().map(u).filter(|i| *i > 0).enumerate() {
                    let x = xs[6] + i as f32 * 29.0;
                    if x + 26.0 > w {
                        break;
                    }
                    self.look.pic_at(ui, Rect::from_min_size(at(x) - vec2(0.0, 13.0), Vec2::splat(26.0)), &self.look.net.item_url(it), 4.0);
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(quiet(format!("{} dragons, {} barons, {} towers", t["dragonKills"], t["baronKills"], t["towerKills"])));
                ui.add_space(PAD);
                ui.label(quiet("Banned"));
                ui.spacing_mut().item_spacing.x = 4.0;
                for b in t["bans"].as_array().into_iter().flatten().map(|b| u(&b["championId"])).filter(|b| *b > 0 && *b < 100_000) {
                    self.look.champ_pic(ui, b, 24.0);
                }
            });
            ui.add_space(20.0);
        }
    }
}

fn performance(ui: &mut Ui, me: &Value) {
    let w = (ui.available_width() - 2.0 * PAD) / 3.0;
    let id = ui.scope_id().with(("tallest", w as u32));
    let tall = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let mut most = 0.0_f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = PAD;
        for (key, name) in [("Income", "Income"), ("Fighting", "Fighting"), ("Map Control", "Map control")] {
            ui.vertical(|ui| {
                ui.set_width(w);
                Frame::new().fill(pal::surface()).corner_radius(ROUND_CARD as u8).inner_margin(PAD).show(ui, |ui| {
                    ui.set_width(w - 2.0 * PAD);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let from = ui.cursor().top();
                    ui.label(label(name));
                    let mut tags: Vec<&Value> = me["tags"][key].as_array().into_iter().flatten().collect();
                    tags.sort_by_key(|t| match t["sentiment"].as_str() { Some("good") => 0, Some("bad") => 1, _ => 2 });
                    if tags.is_empty() {
                        ui.label(quiet("Nothing stood out here."));
                    }
                    for t in tags {
                        ui.add_space(8.0);
                        let r = ui.horizontal_top(|ui| {
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().interact_size.y = 18.0;
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(bold(t["tag_name"].as_str().unwrap_or("")));
                                ui.label(text(t["description"].as_str().unwrap_or("")).color(pal::muted()));
                            });
                        }).response.rect;
                        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0.0, 2.0), vec2(3.0, r.height() - 4.0)), 1.5, sentiment(&t["sentiment"]));
                    }
                    let used = ui.min_rect().bottom() - from;
                    most = most.max(used);
                    if tall > used {
                        ui.allocate_space(vec2(1.0, tall - used - 4.0));
                    }
                });
            });
        }
    });
    if (most - tall).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, most));
        ui.ctx().request_repaint();
    }
}
