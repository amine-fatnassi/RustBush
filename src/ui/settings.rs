//! Settings. Every change saves at once; the overlay picks changes up at the next match.
use super::{common::{columns, rank_text, scroll}, App};
use crate::{config::Hotkey, theme::*, tray};
use egui::*;

#[derive(Default)]
pub struct State {
    start: Option<bool>,
    editing: Option<(bool, String)>, // the page key rather than the overlay key, and what's typed
    confirm: bool,
}

/// One setting: what it does on the left, its control on the right.
fn row(ui: &mut Ui, name: &str, hint: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(if hint.is_empty() { 36.0 } else { 44.0 });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 158.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 18.0;
            ui.add_space(if hint.is_empty() { 9.0 } else { 3.0 });
            ui.label(text(name));
            if !hint.is_empty() {
                ui.label(quiet(hint));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}
fn flip(ui: &mut Ui, on: &mut bool, name: &str, hint: &str) {
    row(ui, name, hint, |ui| drop(switch(ui, on, name)));
}

impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        let before = self.cfg.clone();
        ui.label(RichText::new("Settings").font(title(DISPLAY)));
        ui.add_space(4.0);
        scroll(ui, "settings", |ui| {
            let half = (ui.available_width() - PAD) / 2.0;
            columns(ui, half, |a, b| {
                b.set_width(half);
                let c = &mut self.cfg;
                panel(a, |ui| {
                    ui.label(label("Theme"));
                    ui.horizontal(|ui| for t in &pal::THEMES {
                        let (r, resp) = ui.allocate_exact_size(vec2((half - 32.0 - 24.0) / 4.0, 84.0), Sense::click());
                        let [bg, mid, accent] = t.sample();
                        let shot = r.with_max_y(r.bottom() - 26.0);
                        ui.painter().rect_filled(shot, ROUND, bg);
                        ui.painter().rect_filled(Rect::from_min_size(shot.min + vec2(9.0, 10.0), vec2(shot.width() * 0.55, 8.0)), 4.0, mid);
                        ui.painter().rect_filled(Rect::from_min_size(shot.min + vec2(9.0, 24.0), vec2(shot.width() * 0.35, 8.0)), 4.0, mid);
                        ui.painter().circle_filled(shot.right_bottom() - vec2(15.0, 15.0), 7.0, accent);
                        let on = c.theme == t.key;
                        let edge = if on { Stroke::new(2.0, pal::ink()) } else { Stroke::new(1.0, pal::line()) };
                        ui.painter().rect_stroke(shot, ROUND, edge, StrokeKind::Inside);
                        ui.painter().text(pos2(r.center().x, r.bottom() - 9.0), Align2::CENTER_CENTER, t.name, strong(SMALL), if on { pal::ink() } else { pal::muted() });
                        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t.name));
                        if focus_ring(resp).clicked() {
                            c.theme = t.key.into();
                        }
                    });
                });
                a.add_space(PAD - 8.0);
                panel(a, |ui| {
                    ui.label(label("Champ select"));
                    flip(ui, &mut c.open_select, "Open the side window by itself", "It sits next to League and closes when the match starts");
                    flip(ui, &mut c.auto_runes, "Push runes when you lock in", "Your own page is put back after the match");
                    flip(ui, &mut c.auto_items, "Push items when you lock in", "They show up in the in-game shop");
                    flip(ui, &mut c.auto_spells, "Push summoner spells when you lock in", "");
                    row(ui, "Flash key", "", |ui| { segment(ui, &mut c.flash_on_d, &[(true, "D"), (false, "F")]); });
                });
                a.add_space(PAD - 8.0);
                panel(a, |ui| {
                    ui.label(label("App"));
                    flip(ui, &mut c.open_end, "Open the report after a match", "");
                    let start = self.settings.start.get_or_insert_with(tray::starts_with_windows);
                    let was = *start;
                    flip(ui, start, "Start with Windows", "Waits quietly in the tray");
                    if *start != was {
                        if let Err(e) = tray::set_start_with_windows(*start) {
                            self.notes.lock().unwrap().push((e, false, std::time::Instant::now()));
                            self.settings.start = None;
                        }
                    }
                });

                panel(b, |ui| {
                    ui.label(label("In-game overlay"));
                    ui.label(quiet("Hidden until you press the key. League must be Borderless or Windowed."));
                    for (page, name, hint) in [(false, "Open and close", "Teams, your build, timers and matchup tips"), (true, "Next page", "Or click a tab in the overlay")] {
                        row(ui, name, hint, |ui| {
                            let key = if page { &mut c.page_key } else { &mut c.hotkey };
                            let Some((_, t)) = self.settings.editing.as_mut().filter(|e| e.0 == page) else {
                                if button_icon(ui, ic::KEY, key, vec2(0.0, 28.0)).on_hover_text("Click to change").clicked() {
                                    self.settings.editing = Some((page, key.clone()));
                                }
                                return;
                            };
                            let save = primary(ui, "Save").clicked();
                            let r = ui.add(field(t, "Ctrl+X").desired_width(86.0));
                            if save || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                                if Hotkey::parse(t).is_some() {
                                    *key = t.trim().into();
                                    self.settings.editing = None;
                                } else {
                                    self.notes.lock().unwrap().push(("That key isn't recognised. Try something like Ctrl+X, Alt+F2 or Tab".into(), false, std::time::Instant::now()));
                                }
                            }
                        });
                    }
                    row(ui, "The key works by", if c.hold { "Hides as soon as you let go" } else { "Press again to hide" }, |ui| { segment(ui, &mut c.hold, &[(false, "Pressing"), (true, "Holding")]); });
                });
                b.add_space(PAD - 8.0);
                panel(b, |ui| {
                    ui.label(label("Account"));
                    row(ui, if c.riot_id.is_empty() { "No Riot ID yet" } else { &c.riot_id }, if c.riot_id.is_empty() { "" } else { &c.region }, |ui| if button(ui, "Change").clicked() {
                        self.screen = super::Screen::Home;
                    });
                    if self.screen == super::Screen::Home {
                        c.riot_id.clear();
                        c.rank = serde_json::Value::Null;
                    }
                });
                b.add_space(GAP);
                self.rank_record(b);
            });
            ui.add_space(EDGE);
        });
        if self.cfg != before {
            pal::set(&self.cfg.theme);
            apply(ui.ctx());
            self.save();
        }
    }

    /// FaceCheck normally uploads your rank by itself. RustBush uploads nothing unless asked here.
    fn rank_record(&mut self, ui: &mut Ui) {
        let me = self.me();
        let Some(me) = me.ok() else { return };
        let (region, puuid) = (self.cfg.region.clone(), me["puuid"].as_str().unwrap_or("").to_string());
        let url = crate::net::Net::region_url(&region, &format!("rank/by-puuid/{region}/{puuid}"));
        let theirs = self.look.net.url(url).ok().and_then(|r| rank_text(&r["RANKED_SOLO_5x5"])).unwrap_or("Unranked".into());
        panel(ui, |ui| {
        ui.label(label("Your rank on FaceCheck"));
        ui.label(text(format!("FaceCheck's server has you as {theirs}. RustBush never changes that by itself.")));
        let ranks = self.now.rank.clone();
        let real = rank_text(&ranks["RANKED_SOLO_5x5"]).unwrap_or("Unranked".into());
        if self.now.client.is_none() || !ranks.is_object() {
            ui.label(quiet("Open the League client to send your current rank."));
        } else if real == theirs {
            ui.label(quiet("It matches your League client."));
        } else if !self.settings.confirm {
            ui.horizontal(|ui| self.settings.confirm = button(ui, &format!("Replace it with {real}")).clicked());
        } else {
            ui.horizontal(|ui| {
                if primary(ui, "Send my rank").clicked() {
                    self.settings.confirm = false;
                    let notes = self.notes.clone();
                    let ranks = if ranks.as_object().is_some_and(|r| r.is_empty()) {
                        serde_json::json!({"UNRANKED": {"tier": "UNRANKED", "level": "I", "leaguePoints": "0"}})
                    } else { ranks };
                    self.look.net.run(move |n| {
                        let r = n.send_rank(&region, &puuid, ranks);
                        n.forget("https://");
                        notes.lock().unwrap().push(match r {
                            Ok(()) => ("FaceCheck now has your real rank".into(), true, std::time::Instant::now()),
                            Err(e) => (format!("Rank not sent. {e}"), false, std::time::Instant::now()),
                        });
                    });
                }
                if button(ui, "Cancel").clicked() {
                    self.settings.confirm = false;
                }
            });
        }
        });
    }
}
