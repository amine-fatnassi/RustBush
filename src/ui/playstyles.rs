//! My playstyles: build your own runes, items, spells and skill order, and push them like any other.
use super::{common::*, App, Screen};
use crate::{league::Build, theme::*};
use egui::*;

#[derive(Default)]
pub struct State {
    edit: Option<(u32, Option<usize>, Build)>, // champion, which saved one, draft
    search: String,
    items: String,
    choosing: bool,
}

impl State {
    pub fn open(&mut self, sub: &str) {
        match sub {
            "new" => self.edit = Some((55, None, blank())),
            _ => self.choosing = true,
        }
    }
}

fn blank() -> Build {
    Build { title: "My playstyle".into(), map: 11, spells: vec![4, 14], primary: vec![8000], secondary: vec![8100], shards: vec![5008, 5008, 5011],
            order: "Q,W,E".into(), skills: levels("Q,W,E"), custom: true, ..Default::default() }
}

/// Turn "max Q, then W, then E" into the usual eighteen levels.
fn levels(order: &str) -> String {
    let o: Vec<char> = order.split(',').filter_map(|s| s.trim().chars().next()).collect();
    let [a, b, c] = o[..] else { return String::new() };
    [a, b, c, a, a, 'R', a, b, a, b, 'R', b, b, c, c, 'R', c, c].iter().collect()
}

impl App {
    pub(super) fn edit_copy(&mut self, champ: u32, mut b: Build) {
        b.custom = true;
        self.playstyles.edit = Some((champ, None, b));
        self.screen = Screen::Playstyles;
    }

    pub(super) fn my_playstyles(&mut self, ui: &mut Ui) {
        if let Some((champ, at, b)) = self.playstyles.edit.take() {
            return self.editor(ui, champ, at, b);
        }
        if self.playstyles.choosing {
            ui.horizontal(|ui| {
                ui.label(heading("Which champion is it for?"));
                if button(ui, "Cancel").clicked() {
                    self.playstyles.choosing = false;
                }
            });
            let mut s = std::mem::take(&mut self.playstyles.search);
            if let Some(id) = self.champion_grid(ui, &mut s, 52.0, None) {
                self.playstyles.edit = Some((id, None, blank()));
                self.playstyles.choosing = false;
            }
            self.playstyles.search = s;
            return;
        }
        let empty = self.cfg.builds.values().all(Vec::is_empty);
        ui.horizontal(|ui| {
            ui.label(heading("My playstyles"));
            ui.add_space(PAD);
            if !empty && primary(ui, "New playstyle").clicked() {
                self.playstyles.choosing = true;
            }
        });
        if empty {
            ui.label(text("Make your own runes, items and skill order. They show up first in champ select, ready to push."));
            ui.add_space(GAP);
            if primary(ui, "New playstyle").clicked() {
                self.playstyles.choosing = true;
            }
            return;
        }
        ui.add_space(GAP);
        let (mut remove, mut edit) = (None, None);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (champ, list) in &self.cfg.builds {
                for (i, b) in list.iter().enumerate() {
                    panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            self.look.champ_pic(ui, *champ, 48.0);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.set_width(190.0);
                                ui.label(bold(&b.title));
                                let roles = b.roles.iter().map(|r| role_name(r)).collect::<Vec<_>>().join(", ");
                                ui.label(quiet(format!("{}{}", self.look.champ_name(*champ), if roles.is_empty() { String::new() } else { format!(", {roles}") })));
                            });
                            for id in b.primary.iter().skip(1).take(1) {
                                self.look.rune_pic(ui, *id, 40.0);
                            }
                            ui.add_space(GAP);
                            for id in b.items.iter().take(6) {
                                self.look.item_pic(ui, *id, 34.0);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if button(ui, "Delete").clicked() {
                                    remove = Some((*champ, i));
                                }
                                if button(ui, "Edit").clicked() {
                                    edit = Some((*champ, Some(i), b.clone()));
                                }
                                if button(ui, "Push").clicked() {
                                    self.push(b, *champ, true, true, false);
                                }
                            });
                        });
                    });
                }
            }
        });
        if let Some((c, i)) = remove {
            let gone = self.cfg.builds.get_mut(&c).unwrap().remove(i);
            self.save();
            self.note(format!("Deleted {}", gone.title), true);
        }
        if edit.is_some() {
            self.playstyles.edit = edit;
        }
    }

    fn editor(&mut self, ui: &mut Ui, champ: u32, at: Option<usize>, mut b: Build) {
        let (mut save, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            self.look.champ_pic(ui, champ, 44.0);
            ui.add(TextEdit::singleline(&mut b.title).font(title(TITLE)).margin(vec2(12.0, 7.0)).background_color(pal::raised()).desired_width(320.0).char_limit(40));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = primary(ui, "Save playstyle").clicked();
                cancel = button(ui, "Cancel").clicked();
            });
        });
        ui.add_space(GAP);
        let tree = self.look.net.table("runesTree");
        let items = self.look.net.table("item");
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            columns(ui, 520.0, |left, right| {
                self.look.show(left, &tree, |ui, t| self.rune_editor(ui, t, &mut b));

                right.label(heading("Roles"));
                right.horizontal(|ui| for (key, name) in ROLES {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let on = b.roles.iter().any(|r| r == key);
                    if tab(ui, name, on, BODY).clicked() {
                        if on { b.roles.retain(|r| r != key) } else { b.roles.push(key.into()) }
                    }
                });
                right.label(quiet(if b.roles.is_empty() { "Offered in every role. Choose roles to narrow it down." } else { "Offered only in these roles." }));
                right.add_space(12.0);

                right.label(heading("Items"));
                if b.items.is_empty() {
                    right.label(quiet("Search below and click items in the order you buy them."));
                }
                let mut drop_at = None;
                right.horizontal(|ui| for (i, id) in b.items.iter().enumerate() {
                    if self.look.item_pic(ui, *id, 42.0).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        drop_at = Some(i);
                    }
                });
                if let Some(i) = drop_at {
                    b.items.remove(i);
                }
                right.add(field(&mut self.playstyles.items, "Search items").desired_width(f32::INFINITY));
                self.look.show(right, &items, |ui, t| {
                    let q = self.playstyles.items.to_lowercase();
                    let mut all: Vec<(u32, u32)> = t.as_object().into_iter().flatten().filter(|(_, i)| {
                        i["purchasable"] == true && i["requiredChampion"].is_null() && u(&i["total"]) >= if q.is_empty() { 2000 } else { 0 }
                            && i["maps"].as_array().is_some_and(|m| m.iter().any(|m| u(m) == 11)) && i["name"].as_str().unwrap_or("").to_lowercase().contains(&q)
                    }).filter_map(|(k, i)| Some((k.parse::<u32>().ok().filter(|k| *k < 10_000)?, u(&i["total"])))).collect();
                    all.sort_by_key(|i| (std::cmp::Reverse(i.1), i.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                        for (id, _) in all.into_iter().take(66) {
                            if self.look.item_pic(ui, id, 35.0).on_hover_cursor(CursorIcon::PointingHand).clicked() && b.items.len() < 8 && !b.items.contains(&id) {
                                b.items.push(id);
                            }
                        }
                    });
                });
                right.add_space(12.0);

                right.label(heading("Spells"));
                right.horizontal(|ui| for id in [4, 14, 12, 11, 7, 3, 21, 1, 6] {
                    let r = self.look.spell_pic(ui, id, 40.0).on_hover_cursor(CursorIcon::PointingHand);
                    if b.spells.contains(&id) {
                        ui.painter().rect_stroke(r.rect.expand(1.0), 5.0, Stroke::new(2.5, pal::accent()), StrokeKind::Outside);
                    }
                    if r.clicked() && !b.spells.contains(&id) {
                        b.spells.push(id);
                        if b.spells.len() > 2 {
                            b.spells.remove(0);
                        }
                    }
                });
                right.add_space(12.0);
                right.label(heading("Skill order"));
                right.horizontal(|ui| for o in ["Q,W,E", "Q,E,W", "W,Q,E", "W,E,Q", "E,Q,W", "E,W,Q"] {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if tab(ui, &o.replace(',', " "), b.order == o, BODY).clicked() {
                        b.order = o.into();
                        b.skills = levels(o);
                    }
                });
                right.add_space(EDGE);
            });
        });
        if save {
            if b.title.trim().is_empty() {
                self.note("Give the playstyle a name first", false);
            } else if !b.complete_runes() {
                self.note("Finish the rune page first: a keystone, three runes, two secondary runes and three shards", false);
            } else {
                b.title = b.title.trim().into();
                let list = self.cfg.builds.entry(champ).or_default();
                match at.filter(|i| *i < list.len()) {
                    Some(i) => list[i] = b,
                    None => list.push(b),
                }
                self.save();
                self.note("Playstyle saved", true);
                return;
            }
        }
        if !cancel {
            self.playstyles.edit = Some((champ, at, b));
        }
    }

    fn rune_editor(&self, ui: &mut Ui, t: &serde_json::Value, b: &mut Build) {
        let list = |v: &serde_json::Value| -> Vec<u32> { v.as_array().into_iter().flatten().map(u).collect() };
        let styles = list(&t["start"]);
        // Dimmed until chosen; the chosen one gets full colour and a ring.
        let choice = |ui: &mut Ui, id: u32, size: f32, on: bool| {
            let r = self.look.rune_pic(ui, id, size).on_hover_cursor(CursorIcon::PointingHand);
            if on {
                ui.painter().circle_stroke(r.rect.center(), size / 2.0 + 2.0, Stroke::new(2.5, pal::accent()));
            } else if !r.hovered() {
                ui.painter().rect_filled(r.rect, 0.0, pal::bg().gamma_multiply(0.55));
            }
            r.clicked()
        };
        ui.spacing_mut().item_spacing = vec2(14.0, 10.0);
        ui.label(heading("Main runes"));
        ui.horizontal(|ui| for s in &styles {
            if choice(ui, *s, 34.0, b.primary.first() == Some(s)) && b.primary.first() != Some(s) {
                b.primary = vec![*s];
                if b.secondary.first() == Some(s) {
                    b.secondary = vec![*styles.iter().find(|x| *x != s).unwrap_or(s)];
                }
            }
        });
        let main = &t["runes"][b.primary.first().copied().unwrap_or(0).to_string()];
        for (row, key) in ["keystones", "rune1", "rune2", "rune3"].iter().enumerate() {
            let ids = list(&main[*key]);
            let chosen = b.primary.iter().skip(1).copied().find(|p| ids.contains(p));
            ui.horizontal(|ui| for id in &ids {
                if choice(ui, *id, if row == 0 { 46.0 } else { 34.0 }, chosen == Some(*id)) {
                    b.primary.retain(|p| !ids.contains(p));
                    b.primary.push(*id);
                }
            });
        }
        // League wants them in row order.
        let order: Vec<u32> = ["keystones", "rune1", "rune2", "rune3"].iter().flat_map(|k| list(&main[*k])).collect();
        if b.primary.len() > 1 {
            b.primary[1..].sort_by_key(|p| order.iter().position(|o| o == p));
        }
        ui.add_space(GAP);
        ui.label(heading("Second runes"));
        ui.horizontal(|ui| for s in styles.iter().filter(|s| b.primary.first() != Some(s)) {
            if choice(ui, *s, 34.0, b.secondary.first() == Some(s)) && b.secondary.first() != Some(s) {
                b.secondary = vec![*s];
            }
        });
        let second = &t["runes"][b.secondary.first().copied().unwrap_or(0).to_string()];
        for key in ["rune1", "rune2", "rune3"] {
            let ids = list(&second[key]);
            ui.horizontal(|ui| for id in &ids {
                if choice(ui, *id, 34.0, b.secondary.iter().skip(1).any(|p| p == id)) {
                    let style = b.secondary[0];
                    // Two runes, from two different rows: the oldest makes way.
                    let mut rest: Vec<u32> = b.secondary[1..].iter().copied().filter(|p| !ids.contains(p)).collect();
                    if rest.len() > 1 {
                        rest.remove(0);
                    }
                    rest.push(*id);
                    b.secondary = [vec![style], rest].concat();
                }
            });
        }
        ui.add_space(GAP);
        ui.label(heading("Shards"));
        b.shards.resize(3, 0);
        for (row, ids) in t["shards"].as_array().into_iter().flatten().enumerate().take(3) {
            let ids = list(ids);
            if !ids.contains(&b.shards[row]) {
                b.shards[row] = ids.first().copied().unwrap_or(0);
            }
            ui.horizontal(|ui| for id in &ids {
                if choice(ui, *id, 26.0, b.shards[row] == *id) {
                    b.shards[row] = *id;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn skill_order_spends_every_point_legally() {
        let l = super::levels("Q,E,W");
        assert_eq!(l.len(), 18);
        for (c, n) in [('Q', 5), ('E', 5), ('W', 5), ('R', 3)] {
            assert_eq!(l.matches(c).count(), n, "{c}");
        }
        assert_eq!(l.char_indices().filter(|c| c.1 == 'R').map(|c| c.0 + 1).collect::<Vec<_>>(), [6, 11, 16]);
    }
}
