//! Learn a champion: builds, abilities, combos, tips and matchups.
use super::{common::*, App};
use crate::{net::plain, theme::*};
use egui::*;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Builds,
    Abilities,
    Combos,
    Tips,
    Matchups,
}

#[derive(Default)]
pub struct State {
    tab: Tab,
    search: String,
    style: usize,
    against: bool,
    role: String,
    last: u32,
}

impl State {
    pub fn open(&mut self, sub: &str) {
        self.tab = match sub { "abilities" => Tab::Abilities, "combos" => Tab::Combos, "tips" => Tab::Tips, "matchups" => Tab::Matchups, _ => Tab::Builds };
    }
}

impl App {
    /// Something sensible before you've chosen: the first champion in the list.
    pub(super) fn default_champ(&mut self) {
        if self.champ == 0 {
            self.champ = self.look.champs().first().map_or(0, |c| c.0);
        }
    }

    pub(super) fn champions(&mut self, ui: &mut Ui) {
        self.default_champ();
        let all = ui.available_rect_before_wrap();
        let split = all.left() + 252.0;
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(all.min, pos2(split, all.max.y - PAD))), |ui| {
            let mut search = std::mem::take(&mut self.champions.search);
            if let Some(id) = self.champion_grid(ui, &mut search, 42.0) {
                self.champ = id;
            }
            self.champions.search = search;
        });
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(pos2(split + EDGE, all.top()), all.max)), |ui| {
            if self.champ > 0 {
                self.champion(ui);
            }
        });
    }

    fn champion(&mut self, ui: &mut Ui) {
        let id = self.champ;
        let table = self.look.net.table("champions");
        let Some(c) = table.ok().map(|t| t[id.to_string()].clone()) else { return };
        if self.champions.last != id {
            self.champions.last = id;
            self.champions.style = 0;
            self.champions.role = c["position"]["main"].as_str().unwrap_or("MIDDLE").into();
        }
        let edge = ui.available_rect_before_wrap();
        ui.scope(|ui| {
            ui.set_clip_rect(self.page);
            self.look.art(ui, id, Rect::from_min_max(pos2(self.page.right() - 640.0, self.page.top()), pos2(self.page.right(), edge.top() + 150.0)));
        });
        ui.horizontal(|ui| {
            self.look.champ_pic(ui, id, 56.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(c["name"].as_str().unwrap_or("")).font(title(DISPLAY)));
                let kind = c["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(" and ").to_lowercase();
                let role = role_name(c["position"]["main"].as_str().unwrap_or("")).to_lowercase();
                let a = &c["attacks"];
                let name = c["title"].as_str().unwrap_or("").replacen("the ", "The ", 1);
                ui.label(quiet(format!("{name}. {:.0}% physical, {:.0}% magic and {:.0}% true damage. Mostly a {role} {kind}.",
                    f(&a["attack_damage"]), f(&a["ability_power"]), f(&a["true_damage"]))));
            });
        });
        ui.add_space(GAP);
        ui.horizontal(|ui| {
            tabs(ui, &mut self.champions.tab, &[(Tab::Builds, "Builds"), (Tab::Abilities, "Abilities"), (Tab::Combos, "Combos"), (Tab::Tips, "Tips"), (Tab::Matchups, "Matchups")]);
        });
        ui.add_space(GAP);
        ScrollArea::vertical().auto_shrink([false, false]).id_salt((id, self.champions.tab as u8)).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 8.0);
            match self.champions.tab {
                Tab::Builds => self.champion_builds(ui, id),
                Tab::Abilities => self.champion_abilities(ui, id),
                Tab::Combos => self.champion_combos(ui, id),
                Tab::Tips => self.champion_tips(ui, id, c["key"].as_str().unwrap_or("")),
                Tab::Matchups => self.champion_matchups(ui, id),
            }
            ui.add_space(EDGE);
        });
    }

    fn champion_builds(&mut self, ui: &mut Ui, id: u32) {
        let mut all: Vec<_> = self.cfg.builds.get(&id).cloned().unwrap_or_default();
        all.extend(self.look.builds(id));
        all.extend(self.look.aram(id));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, name) in self.look.style_names(&all).iter().enumerate() {
                if tab(ui, name, i == self.champions.style, BODY).clicked() {
                    self.champions.style = i;
                }
            }
        });
        let Some(b) = all.get(self.champions.style) else {
            let got = self.look.net.part("playStyles", &[], id.to_string());
            return self.look.show(ui, &got, |ui, _| drop(ui.label(quiet("FaceCheck has no playstyles for this champion yet."))));
        };
        ui.add_space(4.0);
        if !b.custom {
            ui.label(text(format!("{:.1}% win rate over {} games, played in {:.0}% of them. {}", b.wr, thousands(b.games as f32), b.pr,
                b.roles.iter().map(|r| role_name(r)).collect::<Vec<_>>().join(", "))).color(pal::muted()));
        }
        self.build_card(ui, b);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if primary(ui, "Push runes and items").clicked() {
                self.push(b, id, true, true, false);
            }
            if button(ui, "Copy to my playstyles").clicked() {
                self.edit_copy(id, b.clone());
            }
        });
    }

    fn champion_abilities(&mut self, ui: &mut Ui, id: u32) {
        let got = self.look.net.part("champAbilities", &["data"], id.to_string());
        self.look.show(ui, &got, |ui, v| {
            for key in ["P", "Q", "W", "E", "R"] {
                let a = &v[key];
                if !a.is_object() {
                    continue;
                }
                ui.horizontal_top(|ui| {
                    self.look.pic(ui, a["img"].as_str().unwrap_or(""), 48.0, 8.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{}  {}", if key == "P" { "Passive" } else { key }, a["name"].as_str().unwrap_or(""))).font(title(LARGE)));
                        let say = |k: &str| match &a[k] { serde_json::Value::String(s) if !s.is_empty() && s != "0" => Some(s.clone()), n if f(n) > 0.0 => Some(n.to_string()), _ => None };
                        let facts: Vec<String> = [("cDown", "Cooldown"), ("cost", "Cost"), ("tRange", "Range")].iter().filter_map(|(k, n)| say(k).map(|v| format!("{n} {v}"))).collect();
                        if !facts.is_empty() {
                            ui.label(quiet(facts.join("     ")));
                        }
                        ui.label(text(plain(a["desc"].as_str().unwrap_or(""))));
                    });
                });
                ui.add_space(PAD);
            }
        });
    }

    fn champion_combos(&mut self, ui: &mut Ui, id: u32) {
        let got = self.look.net.part("champCombos", &["data", "champs"], id.to_string());
        self.look.show(ui, &got, |ui, v| {
            let list = v.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                ui.label(quiet("FaceCheck has no combos for this champion yet."));
            }
            for c in &list {
                let s = |k: &str| plain(c[k].as_str().unwrap_or(""));
                panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for k in s("combo").split(',').map(str::trim).filter(|k| !k.is_empty()) {
                            // Numbers stand for a summoner spell or an item.
                            if let Ok(n) = k.parse::<u32>() {
                                if n < 100 { self.look.spell_pic(ui, n, 32.0) } else { self.look.item_pic(ui, n, 32.0) };
                                continue;
                            }
                            let g = ui.painter().layout_no_wrap(k.into(), strong(BODY), pal::ink());
                            let (r, _) = ui.allocate_exact_size(vec2((g.size().x + 16.0).max(32.0), 32.0), Sense::hover());
                            ui.painter().rect(r, ROUND, pal::raised(), Stroke::new(1.0, pal::line()), StrokeKind::Inside);
                            ui.painter().galley(r.center() - g.size() / 2.0, g, pal::ink());
                        }
                        ui.add_space(GAP);
                        ui.label(quiet(s("difficulty")));
                        if let Some(yt) = c["ytId"].as_str().filter(|y| !y.is_empty() && y.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))) {
                            ui.add_space(GAP);
                            if ui.link(bold("Watch it").color(pal::accent())).clicked() {
                                let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &format!("https://www.youtube.com/watch?v={yt}")]).spawn();
                            }
                        }
                    });
                    ui.label(text(s("whenToUse")));
                    ui.label(text(s("notes")).color(pal::muted()));
                });
            }
        });
    }

    fn champion_tips(&mut self, ui: &mut Ui, id: u32, key: &str) {
        segment(ui, &mut self.champions.against, &[(false, "Playing it"), (true, "Playing against it")]);
        ui.add_space(4.0);
        let got = self.look.net.part("champTips", &[], key.to_string());
        self.look.show(ui, &got, |ui, v| {
            for t in v[if self.champions.against { "Countering" } else { "Playing" }].as_array().into_iter().flatten() {
                ui.label(text(plain(t["tip"].as_str().unwrap_or(""))));
                if let Some(by) = t["submittedBy"].as_str().filter(|b| !b.is_empty()) {
                    ui.label(quiet(format!("Tip by {by}")));
                }
                ui.add_space(6.0);
            }
        });
        if self.champions.against {
            let vs = self.look.net.part("counterTips", &["tips"], id.to_string());
            for (k, tips) in vs.ok().and_then(|v| v.as_object()).into_iter().flatten() {
                let foe = k.parse().unwrap_or(0);
                ui.horizontal_top(|ui| {
                    self.look.champ_pic(ui, foe, 40.0);
                    ui.vertical(|ui| {
                        ui.label(bold(format!("As {}", self.look.champ_name(foe))));
                        for t in tips.as_array().into_iter().flatten() {
                            ui.label(text(plain(t.as_str().unwrap_or(""))));
                        }
                    });
                });
                ui.add_space(GAP);
            }
        }
    }

    fn champion_matchups(&mut self, ui: &mut Ui, id: u32) {
        let mut r = ROLES.iter().position(|r| r.0 == self.champions.role).unwrap_or(2);
        let options: Vec<(usize, &str)> = ROLES.iter().enumerate().map(|(i, r)| (i, r.1)).collect();
        segment(ui, &mut r, &options);
        self.champions.role = ROLES[r].0.into();
        ui.add_space(4.0);
        let mut found = vec![];
        let got = self.matchups(id, &self.champions.role.clone(), &mut found);
        self.look.show(ui, &got, |ui, _| {
            let Some((_, mut all)) = found.pop() else { return };
            let half = all.len() / 2;
            let easy = all.split_off(half);
            let right = (ui.available_width() - PAD) / 2.0;
            columns(ui, right, |a, b| {
                for (ui, name, list) in [(a, "Hardest", all), (b, "Easiest", easy.into_iter().rev().collect())] {
                    ui.label(label(name));
                    for (foe, wr) in list.into_iter().take(14) {
                        ui.horizontal(|ui| {
                            if self.look.champ_pic(ui, foe, 34.0).clicked() {
                                self.champ = foe;
                            }
                            ui.allocate_ui_with_layout(vec2(104.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                ui.set_min_width(104.0);
                                ui.add(Label::new(bold(self.look.champ_name(foe))).truncate());
                            });
                            meter(ui, (ui.available_width() - 70.0).max(40.0), (wr - 40.0) / 20.0, rate_color(wr));
                            ui.label(bold(format!("{wr:.1}%")).color(rate_color(wr)));
                        });
                    }
                }
            });
        });
    }
}
