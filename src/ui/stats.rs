//! My stats: you on one champion, next to the average player on it.
use super::{common::*, App};
use crate::{net::{Got, Net}, theme::*};
use egui::*;
use serde_json::Value;

#[derive(Default)]
pub struct State {
    queue: usize,
    search: String,
}

const LINES: [(&str, &str, bool); 9] = [
    ("csPerMin", "CS per minute", true), ("goldPerMin", "Gold per minute", true), ("killParticipationPercent", "Kill participation", true),
    ("kills", "Kills", true), ("deaths", "Deaths", false), ("assists", "Assists", true), ("damagePerSec", "Damage per second", true),
    ("visionScore", "Vision score", true), ("wardsPlaced", "Wards placed", true),
];

impl App {
    pub(super) fn my_stats(&mut self, ui: &mut Ui) {
        let me = self.me();
        let region = self.cfg.region.clone();
        let puuid = me.ok().and_then(|m| m["puuid"].as_str()).unwrap_or("").to_string();
        let queue = [420, 440, 400, 450][self.stats.queue];
        let played = if puuid.is_empty() { Got::Loading } else { self.look.net.url(Net::region_url(&region, &format!("playedChampions/by-puuid/{region}/{puuid}/{queue}"))) };
        let recent: Vec<u32> = played.ok().and_then(|p| p["champions"].as_array()).into_iter().flatten().map(u).collect();
        if self.champ == 0 {
            self.champ = recent.first().copied().unwrap_or(0);
        }
        let all = ui.available_rect_before_wrap();
        let split = all.left() + 252.0;
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(all.min, pos2(split, all.max.y - PAD))), |ui| {
            if !recent.is_empty() {
                ui.label(RichText::new("Played lately").font(strong(LARGE)));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    for id in recent.iter().take(10) {
                        if self.look.champ_pic(ui, *id, 42.0).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.champ = *id;
                        }
                    }
                });
                ui.add_space(PAD);
            }
            ui.label(RichText::new("All champions").font(strong(LARGE)));
            let mut search = std::mem::take(&mut self.stats.search);
            if let Some(id) = self.champion_grid(ui, &mut search, 42.0, None) {
                self.champ = id;
            }
            self.stats.search = search;
        });
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(pos2(split + EDGE, all.top()), all.max)), |ui| {
            if let Got::Failed(e) = &me {
                ui.label(text(if self.cfg.riot_id.is_empty() { "Add your Riot ID on the Home tab to see your stats." } else { e }));
                return;
            }
            let id = self.champ;
            ui.horizontal(|ui| {
                self.look.champ_pic(ui, id, 64.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(if id == 0 { "Choose a champion".into() } else { format!("You on {}", self.look.champ_name(id)) }).font(title(DISPLAY)));
                    segment(ui, &mut self.stats.queue, &[(0, "Solo/Duo"), (1, "Flex"), (2, "Normal"), (3, "ARAM")]);
                });
            });
            ui.add_space(GAP);
            if id == 0 || puuid.is_empty() {
                return;
            }
            let mine = self.look.net.url(Net::region_url(&region, &format!("myStats/by-puuid/{region}/{puuid}/{id}/{queue}")));
            let mastery = self.look.net.url(Net::region_url(&region, &format!("mastery/{region}/{puuid}/{id}")));
            let average = self.look.net.url(format!("{}/api/v1/tierAvg/{queue}/{id}", crate::net::STATIC));
            let tier = self.cfg.rank["RANKED_SOLO_5x5"]["tier"].as_str().unwrap_or("ALL").to_string();
            self.look.show(ui, &mine, |ui, m| {
                let n = f(&m["games"]);
                if n == 0.0 {
                    ui.label(text("No games on record here. Try another queue or champion."));
                    return;
                }
                let wr = f(&m["winRate"]);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{wr:.0}%")).font(title(DISPLAY)).color(rate_color(wr)));
                    let points = mastery.ok().map(|m| format!(" Mastery {} with {} points.", m["championLevel"], thousands(f(&m["championPoints"])))).unwrap_or_default();
                    ui.label(text(format!("{} won, {} lost.{points}", m["wins"], m["losses"])).color(pal::muted()));
                });
                ui.add_space(4.0);
                let empty = Value::Null;
                let avg = average.ok().map_or(&empty, |a| if a[&tier].is_object() { &a[&tier] } else { &a["ALL"] });
                let avg = &avg["averages"]["all"];
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 10.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let xs = [0.0, 190.0, 280.0, 380.0];
                    let who = if avg.is_null() { "" } else if tier == "ALL" { "Average" } else { "Your rank" };
                    heads(ui, &[("Average a game", xs[0]), ("You", xs[1]), (who, xs[2]), ("Game by game", xs[3])]);
                    for (key, name, more) in LINES {
                        let (r, _) = line(ui, 48.0, Sense::hover());
                        let (mine, other) = (f(&m["averages"][key]), f(&avg[key]));
                        let y = r.center().y;
                        let show = |v: f32| if key.ends_with("Percent") { format!("{v:.0}%") } else if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
                        ui.painter().text(pos2(r.left(), y), Align2::LEFT_CENTER, name, body(BODY), pal::ink());
                        let better = if more { mine >= other } else { mine <= other };
                        let color = if other == 0.0 { pal::ink() } else if better { pal::win() } else { pal::loss() };
                        ui.painter().text(pos2(r.left() + xs[1], y), Align2::LEFT_CENTER, show(mine), strong(LARGE), color);
                        if other > 0.0 {
                            ui.painter().text(pos2(r.left() + xs[2], y), Align2::LEFT_CENTER, show(other), body(BODY), pal::muted());
                        }
                        let games: Vec<f32> = m["graphData"][key].as_array().into_iter().flatten().map(f).collect();
                        let area = Rect::from_min_max(pos2(r.left() + xs[3], r.top() + 10.0), pos2(r.right(), r.bottom() - 9.0));
                        spark(ui, area, &games, other, more);
                    }
                    ui.add_space(EDGE);
                });
            });
        });
    }
}

/// One bar per game, oldest first, with the average as a line across. Games better than average are lit.
fn spark(ui: &Ui, r: Rect, games: &[f32], average: f32, more: bool) {
    let top = games.iter().fold(average, |m, g| m.max(*g)).max(0.001);
    let step = (r.width() / games.len().max(1) as f32).min(44.0);
    for (i, g) in games.iter().rev().enumerate() {
        let h = (r.height() * g / top).max(2.0);
        let b = Rect::from_min_max(pos2(r.left() + i as f32 * step, r.bottom() - h), pos2(r.left() + (i + 1) as f32 * step - 4.0, r.bottom()));
        let lit = average > 0.0 && (*g >= average) == more;
        ui.painter().rect_filled(b, 2.0, if lit { mix(pal::bg(), pal::win(), 0.7) } else { pal::line() });
    }
    if average > 0.0 {
        let y = r.bottom() - r.height() * average / top;
        ui.painter().hline(r.left()..=(r.left() + games.len() as f32 * step - 4.0), y, Stroke::new(1.0, pal::muted()));
    }
}
