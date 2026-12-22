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

            // Who you are, over the art of the champion you play most
            let top = season.ok().and_then(|s| s["topChamps"][0]["championId"].as_u64()).or_else(|| history.ok()?["data"][0]["championId"].as_u64());
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
            let sheet = self.page;
            ui.scope(|ui| {
                ui.set_clip_rect(sheet);
                self.look.art(ui, top.unwrap_or(0) as u32, Rect::from_min_max(pos2(sheet.right() - 700.0, row.top() - EDGE + 4.0), pos2(sheet.right(), row.bottom() + 70.0)));
            });
            let face = Rect::from_min_size(row.min + vec2(0.0, 6.0), Vec2::splat(64.0));
            self.look.pic_at(ui, face, &me["profileIconId"].as_u64().map(|i| self.look.net.profile_url(i)).unwrap_or_default(), 8.0);
            let (name, tag) = self.cfg.riot_id.split_once('#').unwrap_or((&self.cfg.riot_id, ""));
            let n = ui.painter().text(face.right_top() + vec2(16.0, 5.0), Align2::LEFT_TOP, name, title(DISPLAY), pal::ink());
            ui.painter().text(pos2(n.right() + 7.0, n.bottom() - 4.0), Align2::LEFT_BOTTOM, format!("#{tag}"), body(LARGE), pal::muted());
            // The client's own word on rank first; FaceCheck's record only until League has been opened once.
            let rank = match self.cfg.rank.as_object() {
                Some(r) => rank_text(&self.cfg.rank["RANKED_SOLO_5x5"]).unwrap_or(if r.is_empty() { "Unranked".into() } else { "Unranked in Solo/Duo".into() }),
                None => {
                    let r = wait(!puuid.is_empty(), format!("rank/by-puuid/{region}/{puuid}"));
                    r.ok().and_then(|r| rank_text(&r["RANKED_SOLO_5x5"])).map(|r| format!("{r} on FaceCheck's record")).unwrap_or_default()
                }
            };
            let at = face.right_top() + vec2(16.0, 40.0);
            let r = ui.painter().text(at, Align2::LEFT_TOP, &rank, strong(LARGE), pal::accent());
            if let Some(l) = me["summonerLevel"].as_u64() {
                ui.painter().text(pos2(if rank.is_empty() { at.x } else { r.right() + 14.0 }, r.center().y), Align2::LEFT_CENTER, format!("Level {l}"), body(LARGE), pal::muted());
            }

            // How it's going, in one strip
            let total = season.ok().map(|s| (f(&s["summary"]["wins"]), f(&s["summary"]["losses"]))).filter(|t| t.0 + t.1 > 0.0);
            self.look.show(ui, &history.clone(), |ui, h| {
                let games: Vec<Value> = h["data"].as_array().into_iter().flatten().take(20).cloned().collect();
                if let Some(id) = form(ui, &self.look, &games, total) {
                    self.match_id = id;
                    self.screen = Screen::Postgame;
                }
            });
            ui.add_space(PAD);

            columns(ui, 316.0, |left, right| {
                left.set_width(left.available_width() - EDGE + PAD);
                left.label(heading("Matches"));
                left.spacing_mut().item_spacing.y = 0.0;
                heads(left, &[("Champion", 0.0), ("Result", 168.0), ("KDA", 238.0), ("CS", 338.0), ("Items", 408.0), ("Length", -1.0)]);
                if let Some(h) = history.ok() {
                    for m in h["data"].as_array().into_iter().flatten().take(20) {
                        if self.match_row(left, m) {
                            self.match_id = m["matchId"].as_str().unwrap_or("").into();
                            self.screen = Screen::Postgame;
                        }
                    }
                }
                left.add_space(EDGE);

                right.label(heading("Your champions this season"));
                self.look.show(right, &season, |ui, s| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    heads(ui, &[("Champion", 0.0), ("Win rate", -1.0)]);
                    let list = s["topChamps"].as_array();
                    if list.is_none_or(|l| l.is_empty()) {
                        ui.label(quiet("No ranked games recorded yet."));
                    }
                    for c in list.into_iter().flatten().take(6) {
                        let (id, n) = (u(&c["championId"]), f(&c["games"]));
                        let wr = 100.0 * f(&c["wins"]) / n.max(1.0);
                        let (r, resp) = line(ui, 44.0, Sense::click());
                        self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(0.0, 7.0), Vec2::splat(30.0)), &self.look.champ_url(id), 5.0);
                        let p = ui.painter();
                        p.text(r.min + vec2(40.0, 6.0), Align2::LEFT_TOP, self.look.champ_name(id), strong(BODY), pal::ink());
                        let k = (f(&c["kills"]) + f(&c["assists"])) / f(&c["deaths"]).max(0.1);
                        p.text(r.min + vec2(40.0, 23.0), Align2::LEFT_TOP, format!("{k:.1} KDA, {:.1} CS a minute", f(&c["csPerMinute"])), body(SMALL), pal::muted());
                        p.text(r.right_top() + vec2(0.0, 6.0), Align2::RIGHT_TOP, format!("{wr:.0}%"), strong(BODY), rate_color(wr));
                        p.text(r.right_top() + vec2(0.0, 23.0), Align2::RIGHT_TOP, format!("{n:.0} game{}", if n == 1.0 { "" } else { "s" }), body(SMALL), pal::muted());
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.champ = id;
                            self.screen = Screen::Stats;
                        }
                    }
                });
                right.add_space(EDGE);
                self.tier_list(right);
                right.add_space(EDGE);
            });
        });
    }

    fn match_row(&self, ui: &mut Ui, m: &Value) -> bool {
        let win = m["win"] == true;
        let (r, resp) = line(ui, 46.0, Sense::click());
        if !ui.is_rect_visible(r) {
            return false;
        }
        let p = ui.painter().clone();
        let champ = u(&m["championId"]);
        self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(0.0, 7.0), Vec2::splat(32.0)), &self.look.champ_url(champ), 5.0);
        let mid = |x: f32| pos2(r.left() + x, r.center().y);
        p.text(r.min + vec2(42.0, 7.0), Align2::LEFT_TOP, self.look.champ_name(champ), strong(BODY), pal::ink());
        p.text(r.min + vec2(42.0, 24.0), Align2::LEFT_TOP, queue_name(m["queueId"].as_u64().unwrap_or(0)), body(SMALL), pal::muted());
        p.text(mid(168.0), Align2::LEFT_CENTER, if win { "Win" } else { "Loss" }, strong(BODY), if win { pal::win() } else { pal::loss() });
        p.text(pos2(r.left() + 238.0, r.top() + 7.0), Align2::LEFT_TOP, format!("{} / {} / {}", m["kills"], m["deaths"], m["assists"]), strong(BODY), pal::ink());
        p.text(pos2(r.left() + 238.0, r.top() + 24.0), Align2::LEFT_TOP, format!("{:.1} KDA", kda(m)), body(SMALL), pal::muted());
        p.text(pos2(r.left() + 338.0, r.top() + 7.0), Align2::LEFT_TOP, m["cs"].to_string(), strong(BODY), pal::ink());
        p.text(pos2(r.left() + 338.0, r.top() + 24.0), Align2::LEFT_TOP, format!("{:.1} a min", f(&m["csPerMinute"])), body(SMALL), pal::muted());
        let secs = m["gameDuration"].as_i64().unwrap_or(0);
        let end = p.text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, format!("{} min", secs / 60), body(BODY), pal::muted()).left().min(r.right() - 42.0) - 10.0;
        let items: Vec<u32> = m["items"].as_array().into_iter().flatten().map(u).filter(|i| *i > 0).collect();
        let size = ((end - r.left() - 408.0) / 7.0 - 3.0).clamp(18.0, 26.0).floor();
        for i in 0..7 {
            let at = Rect::from_min_size(mid(408.0 + i as f32 * (size + 3.0)) - vec2(0.0, size / 2.0), Vec2::splat(size));
            match items.get(i) {
                Some(id) => self.look.pic_at(ui, at, &self.look.net.item_url(*id), 4.0),
                None => drop(p.rect_filled(at, 4.0, pal::surface())),
            }
        }
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn tier_list(&mut self, ui: &mut Ui) {
        ui.label(heading("Strongest right now"));
        let options: Vec<(usize, &str)> = ROLES.iter().enumerate().map(|(i, r)| (i, r.1)).chain([(5, "ARAM")]).collect();
        tabs_wide(ui, &mut self.home.tier_role, &options);
        let table = self.look.net.table("champTiers");
        ui.add_space(4.0);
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
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, 32.0), Sense::hover());
                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tier, strong(LARGE), if tier == "S+" { pal::accent() } else { pal::muted() });
                    for id in ids.iter().take(((ui.available_width() / 36.0) as usize).min(8)) {
                        if self.look.champ_pic(ui, *id, 31.0).on_hover_cursor(CursorIcon::PointingHand).clicked() {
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

/// The season and your last games in one strip: four numbers, then a bar per game. Wins rise from the
/// line and losses hang below it; the longer the bar, the better the KDA.
fn form(ui: &mut Ui, look: &Look, games: &[Value], season: Option<(f32, f32)>) -> Option<String> {
    if games.is_empty() {
        ui.label(quiet("No recent matches on record."));
        return None;
    }
    let n = games.len() as f32;
    let wins = games.iter().filter(|g| g["win"] == true).count();
    let sum = |k: &str| games.iter().map(|g| f(&g[k])).sum::<f32>();
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect(all, ROUND_CARD, pal::surface(), Stroke::new(1.0, pal::hair()), StrokeKind::Inside);
    let wr = 100.0 * wins as f32 / n;
    let mut cells = vec![];
    if let Some((w, l)) = season {
        let wr = 100.0 * w / (w + l);
        cells.push(("This season".to_string(), format!("{wr:.0}%"), format!("{w:.0} won, {l:.0} lost"), rate_color(wr)));
    }
    cells.push((format!("Last {n:.0} games"), format!("{wr:.0}%"), format!("{wins} won, {} lost", games.len() - wins), rate_color(wr)));
    cells.push(("KDA".into(), format!("{:.1}", (sum("kills") + sum("assists")) / sum("deaths").max(1.0)), format!("{:.1} / {:.1} / {:.1}", sum("kills") / n, sum("deaths") / n, sum("assists") / n), pal::ink()));
    cells.push(("CS a minute".into(), format!("{:.1}", sum("csPerMinute") / n), format!("{:.0} a game", sum("cs") / n), pal::ink()));
    const W: f32 = 124.0;
    let mut x = all.left();
    for (name, big, small, ink) in cells {
        let at = pos2(x + PAD, all.top() + 13.0);
        p.text(at, Align2::LEFT_TOP, name, body(SMALL), pal::muted());
        p.text(at + vec2(0.0, 17.0), Align2::LEFT_TOP, big, title(24.0), ink);
        p.text(at + vec2(0.0, 49.0), Align2::LEFT_TOP, small, body(SMALL), pal::muted());
        x += W;
        p.vline(x, all.shrink(PAD).y_range(), Stroke::new(1.0, pal::hair()));
    }
    let mut hit = None;
    let area = Rect::from_min_max(pos2(x + PAD, all.top() + 12.0), all.max - vec2(PAD, 12.0));
    let step = (area.width() / games.len().max(10) as f32).min(24.0);
    let (mid, reach) = (area.center().y, area.height() / 2.0 - 2.0);
    let from = area.right() - step * games.len() as f32;
    p.hline(from..=area.right(), mid, Stroke::new(1.0, pal::line()));
    let top = games.iter().map(kda).fold(4.0, f32::max).min(8.0);
    // Oldest on the left, so the line reads forward in time.
    for (i, g) in games.iter().rev().enumerate() {
        let col = Rect::from_min_size(pos2(from + i as f32 * step, area.top()), vec2(step, area.height()));
        let r = ui.interact(col, ui.scope_id().with(("form", i)), Sense::click());
        if r.hovered() {
            p.rect_filled(col, 4.0, pal::raised());
        }
        let h = 5.0 + (reach - 5.0) * (kda(g) / top).min(1.0);
        let win = g["win"] == true;
        let (a, b) = if win { (mid - 1.0 - h, mid - 1.0) } else { (mid + 1.0, mid + 1.0 + h) };
        let half = (step * 0.3).min(4.0);
        p.rect_filled(Rect::from_min_max(pos2(col.center().x - half, a), pos2(col.center().x + half, b)), 2.0, if win { pal::win() } else { pal::loss() });
        let r = r.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui_at_pointer(|ui| {
            ui.label(bold(format!("{} with {}", if win { "Won" } else { "Lost" }, look.champ_name(u(&g["championId"])))));
            ui.label(text(format!("{} / {} / {}, {:.1} KDA", g["kills"], g["deaths"], g["assists"], kda(g))));
            ui.label(quiet("Click for the full report"));
        });
        if r.clicked() {
            hit = g["matchId"].as_str().map(String::from);
        }
    }
    hit
}
