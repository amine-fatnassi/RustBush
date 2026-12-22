//! Champ select: suggestions, the draft, and pushing your build. Without a draft running it's a planner.
use super::{common::*, App};
use crate::{league::{self, role, Build}, net::{plain, Got}, theme::*};
use egui::*;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Picks,
    Bans,
    Matchups,
}

/// Views of the side window.
#[derive(Clone, Copy, PartialEq, Default)]
enum View {
    #[default]
    Build,
    Picks,
    Teams,
    Tips,
}

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Ally(usize),
    Enemy(usize),
}

#[derive(Default)]
pub struct State {
    role: String,
    mine: u32,
    locked: bool,
    allies: [u32; 5], // by role
    enemies: [u32; 5],
    bans: Vec<u32>,
    tab: Tab,
    style: usize,
    style_for: (u32, String),
    picking: Option<Slot>,
    search: String,
    action: Option<(i64, bool, u32)>, // the action it's my turn for, whether it's a ban, and the champion hovered for it
    pushed_for: String,
    view: View,
}

impl State {
    pub fn open(&mut self, sub: &str) {
        self.mine = 55;
        self.role = "MIDDLE".into();
        self.allies = [0, 64, 0, 222, 412];
        self.enemies = [0, 0, 238, 0, 0];
        self.view = match sub { "picks" | "bans" | "matchups" => View::Picks, "teams" | "picker" => View::Teams, "tips" => View::Tips, _ => View::Build };
        self.tab = match sub { "bans" => Tab::Bans, "matchups" => Tab::Matchups, _ => Tab::Picks };
        if sub == "picker" {
            self.picking = Some(Slot::Enemy(0));
        }
    }

    /// Copy the running draft into the board.
    fn read(&mut self, s: &Value) {
        let cell = &s["localPlayerCellId"];
        let team = |k: &str| s[k].as_array().cloned().unwrap_or_default();
        self.allies = [0; 5];
        self.enemies = [0; 5];
        for (i, p) in team("myTeam").iter().enumerate() {
            let r = role(p["assignedPosition"].as_str().unwrap_or(""));
            let champ = u(&p["championId"]);
            if p["cellId"] == *cell {
                if !r.is_empty() {
                    self.role = r.into();
                }
                self.mine = if champ > 0 { champ } else { u(&p["championPickIntent"]) };
                self.locked = false;
            }
            let at = ROLES.iter().position(|x| x.0 == r).unwrap_or(i.min(4));
            self.allies[at] = if champ > 0 { champ } else { u(&p["championPickIntent"]) };
        }
        for (i, p) in team("theirTeam").iter().enumerate().take(5) {
            self.enemies[i] = u(&p["championId"]);
        }
        self.bans.clear();
        self.action = None;
        for a in s["actions"].as_array().into_iter().flatten().flat_map(|g| g.as_array().into_iter().flatten()) {
            let mine = a["actorCellId"] == *cell;
            let (ban, done, champ) = (a["type"] == "ban", a["completed"] == true, u(&a["championId"]));
            if ban && done && champ > 0 {
                self.bans.push(champ);
            }
            if mine && !ban && done && champ > 0 {
                self.locked = true;
                if self.mine == 0 {
                    self.mine = champ; // the team list is newer: it follows trades
                }
            }
            if mine && !done && a["isInProgress"] == true {
                self.action = a["id"].as_i64().map(|id| (id, ban, champ));
                if !ban && champ > 0 {
                    self.mine = champ;
                }
            }
        }
        // Modes that deal you a champion have no pick to complete.
        if s["actions"].as_array().is_none_or(|a| a.is_empty()) && self.mine > 0 {
            self.locked = s["timer"] == "FINALIZATION";
        }
    }
}

/// One part of the side window's page: room above and below, then a hairline.
fn part(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(13.0);
    ui.scope(add);
    ui.add_space(14.0);
    rule(ui);
}

/// Which bracket's suggestions to ask for: a little above your own, as FaceCheck does.
fn tier(rank: &Value) -> &'static str {
    match rank["RANKED_SOLO_5x5"]["tier"].as_str().unwrap_or("") {
        "IRON" => "bronze",
        "BRONZE" => "silver",
        "SILVER" => "gold",
        "GOLD" => "platinum",
        "EMERALD" | "DIAMOND" | "MASTER" | "GRANDMASTER" | "CHALLENGER" => "diamond%2B",
        _ => "platinum%2B",
    }
}

impl App {
    fn drafting(&self) -> bool {
        self.now.session.is_object() && !self.now.session["myTeam"].is_null()
    }

    /// The playstyles on offer: yours first, then FaceCheck's for this role.
    fn styles(&self, champ: u32, role: &str) -> Vec<Build> {
        let map = if self.now.queue == 450 { 12 } else { 11 };
        let fits = |b: &Build| b.map == map && (map == 12 || role.is_empty() || b.roles.is_empty() || b.roles.iter().any(|r| r == role));
        let mut all: Vec<Build> = self.cfg.builds.get(&champ).into_iter().flatten().filter(|b| fits(b)).cloned().collect();
        let theirs = self.look.builds(champ);
        let good: Vec<Build> = theirs.iter().filter(|b| fits(b)).cloned().collect();
        // Off-role: any build beats none.
        all.extend(if good.is_empty() { theirs.into_iter().filter(|b| b.map == map).collect() } else { good });
        all
    }

    /// Said when nobody plays the champion in your role, so another role's build is on offer.
    fn off_role(&self, b: &Build) -> Option<String> {
        let mine = &self.select.role;
        (b.map == 11 && !b.roles.is_empty() && !b.roles.contains(mine))
            .then(|| format!("No {} build. This one is for {}", role_name(mine), b.roles.iter().map(|r| role_name(r)).collect::<Vec<_>>().join(" or ")))
    }

    /// Push once per game, when your champion is locked.
    pub(super) fn auto_push(&mut self) {
        if !self.drafting() {
            self.select.pushed_for.clear();
            return;
        }
        let s = self.now.session.clone();
        self.select.read(&s);
        let game = format!("{}{}", s["gameId"], self.select.mine);
        if !self.select.locked || self.select.mine == 0 || self.select.pushed_for == game {
            return;
        }
        let styles = self.styles(self.select.mine, &self.select.role);
        let i = if self.select.style_for == (self.select.mine, self.select.role.clone()) { self.select.style } else { 0 };
        let Some(b) = styles.get(i).or(styles.first()) else { return }; // still loading: try again next frame
        self.select.pushed_for = game;
        let c = &self.cfg;
        if (c.auto_runes || c.auto_items || c.auto_spells) && !league::was_auto_pushed(&self.select.pushed_for) {
            league::set_auto_pushed(&self.select.pushed_for);
            self.push(b, self.select.mine, c.auto_runes, c.auto_items, c.auto_spells);
        }
    }

    pub(super) fn champ_select(&mut self, ui: &mut Ui) {
        let live = self.drafting();
        if live {
            let s = self.now.session.clone();
            self.select.read(&s);
        } else {
            (self.select.action, self.select.locked) = (None, false); // left over from the last draft
        }
        if self.select.role.is_empty() {
            self.select.role = "MIDDLE".into();
        }
        ui.horizontal(|ui| {
            ui.label(heading(self.turn(live)));
            ui.add_space(PAD);
            let mut r = ROLES.iter().position(|r| r.0 == self.select.role).unwrap_or(2);
            let options: Vec<(usize, &str)> = ROLES.iter().enumerate().map(|(i, r)| (i, r.1)).collect();
            if segment(ui, &mut r, &options) {
                let old = ROLES.iter().position(|x| x.0 == self.select.role).unwrap_or(2);
                if !live {
                    self.select.allies.swap(old, r);
                }
                self.select.role = ROLES[r].0.into();
            }
            if live {
                ui.add_space(PAD);
                self.lock_button(ui);
            }
        });
        ui.add_space(GAP);
        let all = ui.available_rect_before_wrap();
        let all = Rect::from_min_max(all.min, all.max - vec2(0.0, PAD));
        let col = |x0: f32, x1: f32| UiBuilder::new().max_rect(Rect::from_min_max(pos2(x0, all.top()), pos2(x1, all.bottom())));
        ui.scope_builder(col(all.left(), all.left() + 164.0), |ui| self.board(ui, live));
        let mid = all.left() + 184.0;
        ui.scope_builder(col(mid, mid + 278.0), |ui| self.suggestions(ui, live));
        ui.scope_builder(col(mid + 302.0, all.right()), |ui| self.build(ui, live));
    }

    fn turn(&self, live: bool) -> &'static str {
        match (live, self.select.action, self.select.locked) {
            (false, ..) => "Plan a draft",
            (_, Some((_, true, _)), _) => "Your ban",
            (_, Some((_, false, _)), _) => "Your pick",
            (_, _, true) => "Locked in",
            _ => "Waiting for your turn",
        }
    }

    fn board(&mut self, ui: &mut Ui, live: bool) {
        for enemy in [false, true] {
            self.team(ui, live, enemy);
            ui.add_space(12.0);
        }
        if !live && button(ui, "Clear draft").clicked() {
            self.select.allies = [0; 5];
            self.select.enemies = [0; 5];
            self.select.mine = 0;
        }
    }

    fn team(&mut self, ui: &mut Ui, live: bool, enemy: bool) {
        ui.spacing_mut().item_spacing.y = 2.0;
        {
            ui.label(RichText::new(if enemy { "Their team" } else { "Your team" }).font(strong(LARGE)).color(if enemy { pal::loss() } else { pal::win() }));
            for i in 0..5 {
                let me = !enemy && ROLES[i].0 == self.select.role;
                let champ = if me { self.select.mine } else if enemy { self.select.enemies[i] } else { self.select.allies[i] };
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(190.0), 40.0), Sense::click());
                if resp.hovered() || self.select.picking == Some(if enemy { Slot::Enemy(i) } else { Slot::Ally(i) }) {
                    ui.painter().rect_filled(r.expand2(vec2(6.0, 0.0)), ROUND, pal::surface());
                }
                self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(0.0, 4.0), Vec2::splat(32.0)), &self.look.champ_url(champ), 5.0);
                let name = if champ > 0 { self.look.champ_name(champ) } else if live { "Not picked".into() } else { "Choose".into() };
                ui.painter().text(r.min + vec2(41.0, 5.0), Align2::LEFT_TOP, name, strong(BODY), if me { pal::accent() } else if champ > 0 { pal::ink() } else { pal::muted() });
                let sub = if me { "You" } else if enemy && live { "" } else { ROLES[i].1 };
                ui.painter().text(r.min + vec2(41.0, 21.0), Align2::LEFT_TOP, sub, body(SMALL), pal::muted());
                if !live && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.select.search.clear();
                    self.select.picking = Some(if enemy { Slot::Enemy(i) } else { Slot::Ally(i) });
                }
            }
            ui.add_space(2.0);
            self.damage(ui, enemy);
        }
    }

    /// A team that deals one kind of damage is easy to build against, so show the split.
    fn damage(&self, ui: &mut Ui, enemy: bool) {
        let t = self.look.net.table("champions");
        let team = if enemy { self.select.enemies.to_vec() } else {
            let mut a = self.select.allies.to_vec();
            a[ROLES.iter().position(|r| r.0 == self.select.role).unwrap_or(0)] = self.select.mine;
            a
        };
        let sum = |k: &str| team.iter().filter(|c| **c > 0).map(|c| t.ok().map_or(0.0, |t| f(&t[c.to_string()]["attacks"][k]))).sum::<f32>();
        let (ad, ap, tr) = (sum("attack_damage"), sum("ability_power"), sum("true_damage"));
        let total = ad + ap + tr;
        if total <= 0.0 {
            return;
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(190.0), 4.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, pal::win());
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * ad / total, 4.0)), 2.0, pal::accent());
        ui.label(quiet(format!("{:.0}% physical, {:.0}% magic", 100.0 * ad / total, 100.0 * ap / total)));
    }

    fn suggestions(&mut self, ui: &mut Ui, live: bool) {
        if let Some(slot) = self.select.picking.filter(|_| !live) {
            let who = match slot { Slot::Ally(i) => format!("your {}", ROLES[i].1.to_lowercase()), Slot::Enemy(i) => format!("their {}", ROLES[i].1.to_lowercase()) };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Choose {who}")).font(title(LARGE)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if button(ui, "Cancel").clicked() {
                    self.select.picking = None;
                });
            });
            let mut search = std::mem::take(&mut self.select.search);
            let hit = self.champion_grid(ui, &mut search, 42.0, None);
            self.select.search = search;
            if let Some(id) = hit {
                match slot {
                    Slot::Ally(i) if ROLES[i].0 == self.select.role => self.select.mine = id,
                    Slot::Ally(i) => self.select.allies[i] = id,
                    Slot::Enemy(i) => self.select.enemies[i] = id,
                }
                self.select.picking = None;
            }
            return;
        }
        segment(ui, &mut self.select.tab, &[(Tab::Picks, "Picks"), (Tab::Bans, "Bans"), (Tab::Matchups, "Matchups")]);
        ui.add_space(4.0);
        let tier = tier(&self.cfg.rank);
        let me = self.select.role.clone();
        let low = me.to_lowercase();
        let intents: Vec<u32> = Some(self.select.mine).filter(|c| *c > 0).into_iter().collect();
        let mut sections: Vec<(String, Vec<(u32, f32)>)> = vec![];
        let list = |v: &Value| -> Vec<(u32, f32)> { v.as_array().into_iter().flatten().map(|c| (u(&c["champion"]), f(&c["rating"]))).collect() };
        let got = match self.select.tab {
            Tab::Picks => {
                let allies: Vec<Value> = ROLES.iter().zip(self.select.allies).filter(|(r, c)| *c > 0 && r.0 != me).map(|(r, c)| json!([c, r.0.to_lowercase()])).collect();
                let enemies: Vec<u32> = self.select.enemies.into_iter().filter(|c| *c > 0).collect();
                let (has_a, has_e) = (!allies.is_empty(), !enemies.is_empty());
                let got = self.look.net.suggest("picks", tier, json!({"role": low, "bans": self.select.bans, "ally_picks": allies, "enemy_picks": enemies, "intents": intents}));
                if let Some(v) = got.ok() {
                    if has_e {
                        sections.push(("Against their team".into(), list(&v["enemy_targetted_picks"])));
                    }
                    if has_a {
                        sections.push(("With your team".into(), list(&v["ally_targetted_picks"])));
                    }
                    sections.push(("Strong in general".into(), list(&v["blind_picks"])));
                }
                got
            }
            Tab::Bans => {
                let got = self.look.net.suggest("bans", tier, json!({"role": low, "intents": intents}));
                if let Some(v) = got.ok() {
                    if self.select.mine > 0 {
                        sections.push((format!("Troubles {}", self.look.champ_name(self.select.mine)), list(&v["intent_targetted_bans"][self.select.mine.to_string()])));
                    }
                    sections.push(("Strong in general".into(), list(&v["blind_bans"])));
                }
                got
            }
            Tab::Matchups if self.select.mine == 0 => Got::Failed("Choose your champion to see its matchups.".into()),
            Tab::Matchups => self.matchups(self.select.mine, &me, &mut sections),
        };
        let score = self.select.tab == Tab::Matchups;
        if let (Got::Failed(e), true) = (&got, score && self.select.mine == 0) {
            ui.label(quiet(e));
            return;
        }
        if got.ok().is_none() {
            return self.look.show(ui, &got, |_, _| {});
        }
        {
            let mut hit = None;
            ScrollArea::vertical().auto_shrink([false, false]).id_salt(("sug", self.select.tab as u8)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (name, list) in &sections {
                    if list.is_empty() {
                        continue;
                    }
                    ui.label(label(name));
                    let most = if sections.len() > 1 && !score { 8 } else { 40 };
                    for (id, rating) in list.iter().filter(|c| !self.select.bans.contains(&c.0) && (!live || self.select.tab != Tab::Picks || self.now.can_pick.is_empty() || self.now.can_pick.contains(&c.0))).take(most) {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 34.0), Sense::click());
                        if resp.hovered() || *id == self.select.mine {
                            ui.painter().rect_filled(r, ROUND, if resp.hovered() { pal::raised() } else { pal::surface() });
                        }
                        self.look.pic_at(ui, Rect::from_min_size(r.min + vec2(4.0, 4.0), Vec2::splat(26.0)), &self.look.champ_url(*id), 5.0);
                        ui.painter().text(pos2(r.left() + 39.0, r.center().y), Align2::LEFT_CENTER, self.look.champ_name(*id), strong(BODY), pal::ink());
                        let bar = Rect::from_min_size(pos2(r.right() - 116.0, r.center().y - 1.5), vec2(64.0, 3.0));
                        let (part, color, label) = if score {
                            (((rating - 40.0) / 20.0).clamp(0.05, 1.0), rate_color(*rating), format!("{rating:.1}%"))
                        } else {
                            (rating.clamp(0.0, 1.0), mix(pal::line(), pal::ink(), 0.55), format!("{:.0}", rating * 100.0))
                        };
                        ui.painter().rect_filled(bar, 1.5, pal::raised());
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(64.0 * part, 3.0)), 1.5, color);
                        ui.painter().text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, label, strong(BODY), if score { color } else { pal::ink() });
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            hit = Some(*id);
                        }
                    }
                    ui.add_space(12.0);
                }
            });
            if let Some(id) = hit {
                match (live, self.select.tab) {
                    (true, Tab::Matchups) => {}
                    (true, t) => self.hover(id, t == Tab::Bans),
                    (false, Tab::Picks) => self.select.mine = id,
                    (false, Tab::Bans) => {}
                    (false, Tab::Matchups) => {
                        let i = ROLES.iter().position(|r| r.0 == me).unwrap_or(2);
                        self.select.enemies[i] = id;
                    }
                }
            }
        }
    }

    /// Lane win rates against each opponent, hardest first.
    pub(super) fn matchups(&self, champ: u32, role: &str, sections: &mut Vec<(String, Vec<(u32, f32)>)>) -> Got {
        let got = self.look.net.url(format!("{}/api/v1/csMatchups/{champ}", crate::net::STATIC));
        if let Some(v) = got.ok() {
            let mut all: Vec<(u32, f32)> = v["data"][role].as_object().into_iter().flatten().filter_map(|(k, m)| Some((k.parse().ok()?, f(&m["wr"])))).collect();
            if all.is_empty() {
                // Too few games in this role: use the all-roles table.
                let t = self.look.net.part("matchups", &[], champ.to_string());
                all = t.ok().and_then(|t| t.as_object()).into_iter().flatten().filter_map(|(k, w)| Some((k.parse().ok()?, f(w)))).collect();
            }
            all.sort_by(|a, b| a.1.total_cmp(&b.1));
            sections.push((format!("{} win rate against", self.look.champ_name(champ)), all));
        }
        got
    }

    /// Show a champion as my ban or pick. A pick can be shown before its turn; a ban can't.
    fn hover(&self, champ: u32, ban: bool) {
        let cell = &self.now.session["localPlayerCellId"];
        let mine = self.now.session["actions"].as_array().into_iter().flatten().flat_map(|g| g.as_array().into_iter().flatten())
            .find(|a| a["actorCellId"] == *cell && (a["type"] == "ban") == ban && a["completed"] != true && (!ban || a["isInProgress"] == true));
        match mine.and_then(|a| a["id"].as_i64()) {
            Some(id) => self.act(id, champ, ban, false),
            None => self.note(if ban { "It isn't your turn to ban" } else { "Your pick is already locked in" }, false),
        }
    }

    /// Complete the action that's open, with exactly the champion the button names.
    fn act(&self, id: i64, champ: u32, ban: bool, lock: bool) {
        let Some(c) = self.now.client.clone() else { return };
        let (notes, name) = (self.notes.clone(), self.look.champ_name(champ));
        self.look.net.run(move |_| {
            let mut body = json!({"championId": champ});
            if lock {
                body["completed"] = json!(true);
            }
            if c.call("PATCH", &format!("/lol-champ-select/v1/session/actions/{id}"), Some(&body)).is_err() {
                notes.lock().unwrap().push((format!("League refused {name}. {}", if ban { "It may already be banned" } else { "You may not own it, or it's taken" }), false, std::time::Instant::now()));
            }
        });
    }

    /// The Ban or Lock in button, once a champion is hovered for the turn that's open.
    fn lock_button(&self, ui: &mut Ui) {
        if let Some((id, ban, champ)) = self.select.action.filter(|a| a.2 > 0) {
            let words = if ban { format!("Ban {}", self.look.champ_name(champ)) } else { "Lock in".into() };
            if primary_icon(ui, if ban { ic::BAN } else { ic::LOCK }, &words, vec2(0.0, TALL)).clicked() {
                self.act(id, champ, ban, true);
            }
        }
    }

    fn build(&mut self, ui: &mut Ui, live: bool) {
        let champ = self.select.mine;
        if champ == 0 {
            ui.label(RichText::new("Choose a champion").font(title(TITLE)));
            ui.label(quiet("Pick one from the list to see its runes, items and skill order, ready to push."));
            return;
        }
        let me = (champ, self.select.role.clone());
        if self.select.style_for != me {
            self.select.style_for = me.clone();
            self.select.style = 0;
        }
        let styles = self.styles(champ, &me.1);
        ui.horizontal(|ui| {
            self.look.champ_pic(ui, champ, 48.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(self.look.champ_name(champ)).font(title(DISPLAY)));
                if let Some(b) = styles.get(self.select.style) {
                    match self.off_role(b) {
                        Some(says) => ui.label(quiet(says).color(pal::accent())),
                        None => ui.label(quiet(if b.custom { "Your playstyle".into() } else { format!("{:.1}% win rate over {} games", b.wr, thousands(b.games as f32)) })),
                    };
                }
            });
        });
        ui.add_space(4.0);
        if styles.is_empty() {
            let got = self.look.net.part("playStyles", &[], champ.to_string());
            self.look.show(ui, &got, |ui, _| drop(ui.label(quiet("FaceCheck has no playstyles for this champion here. You can make your own under My playstyles."))));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, name) in self.look.style_names(&styles).iter().enumerate() {
                if tab(ui, name, i == self.select.style, BODY).clicked() {
                    self.select.style = i;
                }
            }
        });
        let Some(b) = styles.get(self.select.style).or(styles.first()).cloned() else { return };
        ui.add_space(GAP);
        self.build_card(ui, &b);
        ui.add_space(12.0);
        self.push_row(ui, &b, champ, live);
        ui.add_space(12.0);
        ScrollArea::vertical().id_salt("tips").auto_shrink([false, false]).show(ui, |ui| self.advice(ui, champ));
    }

    /// How to play into the champions you're facing, your lane first.
    fn advice(&self, ui: &mut Ui, champ: u32) -> bool {
        let i = ROLES.iter().position(|r| r.0 == self.select.role).unwrap_or(2);
        let mut foes: Vec<u32> = self.select.enemies.into_iter().filter(|e| *e > 0).collect();
        foes.sort_by_key(|e| *e != self.select.enemies[i]);
        let mut any = false;
        for e in foes {
            let vs = self.look.net.part("counterTips", &["tips"], e.to_string());
            let Some(list) = vs.ok().and_then(|v| v[champ.to_string()].as_array()) else { continue };
            any = true;
            ui.label(label(format!("Against {}", self.look.champ_name(e))));
            for t in list.iter().take(3) {
                ui.label(text(plain(t.as_str().unwrap_or(""))));
            }
            ui.add_space(GAP);
        }
        any
    }

    /// The push buttons. In the side window each has its on-lock-in switch right below it.
    fn push_row(&mut self, ui: &mut Ui, b: &Build, champ: u32, live: bool) {
        let gap = 6.0;
        let w = ui.available_width().min(420.0);
        let first = (w * 0.36).min(w - 3.0 * (68.0 + gap));
        let rest = (w - first - 3.0 * gap) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if primary_icon(ui, ic::ZAP, "Push all", vec2(first, 34.0)).clicked() {
                self.push(b, champ, true, true, live);
            }
            for (name, what) in [("Runes", 0), ("Items", 1), ("Spells", 2)] {
                let r = button_icon(ui, "", name, vec2(rest, 34.0));
                let r = if what == 2 { r.on_hover_text("Spells can only be changed during champ select") } else { r };
                if r.clicked() {
                    self.push(b, champ, what == 0, what == 1, what == 2);
                }
            }
        });
        if !self.side {
            return;
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "When I lock in", body(SMALL), pal::muted());
        let c = &mut self.cfg;
        let mut touched = false;
        for (i, (on, name)) in [(&mut c.auto_runes, "Runes"), (&mut c.auto_items, "Items"), (&mut c.auto_spells, "Spells")].into_iter().enumerate() {
            let x = r.left() + first + gap + i as f32 * (rest + gap) + rest / 2.0;
            let at = Rect::from_center_size(pos2(x, r.center().y), vec2(34.0, 20.0));
            touched |= switch(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(name)), on, name).on_hover_text(format!("Push {} by itself when you lock in", name.to_lowercase())).changed();
        }
        if touched {
            self.save();
        }
    }

    // ---- The side window --------------------------------------------------------

    pub(super) fn side_window(&mut self, ui: &mut Ui, all: Rect) {
        const HEAD: f32 = 42.0;
        const FOOT: f32 = 88.0;
        let live = self.drafting();
        if live {
            let s = self.now.session.clone();
            self.select.read(&s);
        } else {
            (self.select.action, self.select.locked) = (None, false); // left over from the last draft
        }
        if self.select.role.is_empty() {
            self.select.role = "MIDDLE".into();
        }
        let champ = self.select.mine;
        let me = (champ, self.select.role.clone());
        if self.select.style_for != me {
            self.select.style_for = me.clone();
            self.select.style = 0;
        }
        let styles = if champ > 0 { self.styles(champ, &me.1) } else { vec![] };
        self.select.style = self.select.style.min(styles.len().saturating_sub(1));
        let chosen = styles.get(self.select.style).cloned();

        // The champion's own artwork carries the header.
        let hero = Rect::from_min_size(all.min + vec2(0.0, HEAD), vec2(all.width(), 78.0));
        if champ > 0 {
            self.look.art(ui, champ, Rect::from_min_max(pos2(all.left() + 60.0, all.top()), pos2(all.right(), hero.bottom())));
        }
        let bar = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
        fade(ui.painter(), bar, pal::bg().gamma_multiply(0.85), Color32::TRANSPARENT, true); // the buttons stay readable over bright art
        self.drag(ui, bar, false);
        mark(ui, Rect::from_center_size(pos2(bar.left() + 27.0, bar.center().y), Vec2::splat(22.0)));
        ui.painter().text(pos2(bar.left() + 44.0, bar.center().y), Align2::LEFT_CENTER, "RustBush", title(LARGE), pal::ink());
        ui.scope_builder(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            self.window_buttons(ui, HEAD, false);
            ui.add_space(4.0);
            if icon_button(ui, ic::EXPAND, "Open the main window").clicked() {
                crate::tray::open_window("home");
            }
        });

        let inner = hero.shrink2(vec2(PAD, 0.0));
        let p = ui.painter().clone();
        p.text(inner.min + vec2(0.0, 0.0), Align2::LEFT_TOP, if champ > 0 { self.look.champ_name(champ) } else { "Choose a champion".into() }, title(DISPLAY), pal::ink());
        // Your role, then where the draft stands.
        let at = Rect::from_min_size(inner.min + vec2(0.0, 36.0), vec2(inner.width(), 28.0));
        ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            let old = ROLES.iter().position(|r| r.0 == self.select.role).unwrap_or(2);
            let mut now = old;
            ComboBox::from_id_salt("role").width(84.0).selected_text(bold(ROLES[old].1)).show_ui(ui, |ui| for (i, r) in ROLES.iter().enumerate() {
                ui.selectable_value(&mut now, i, r.1);
            });
            if now != old {
                if !live {
                    self.select.allies.swap(old, now);
                }
                self.select.role = ROLES[now].0.into();
            }
            ui.label(RichText::new(if live { self.turn(live) } else { "Not in champ select" }).font(strong(BODY)).color(if self.select.action.is_some() { pal::accent() } else { pal::muted() }));
        });
        if live {
            let at = Rect::from_min_max(pos2(inner.left() + 130.0, inner.top() + 34.0), pos2(inner.right(), inner.top() + 66.0));
            ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::right_to_left(Align::Center)), |ui| self.lock_button(ui));
        }

        let page = Rect::from_min_max(pos2(inner.left(), inner.bottom()), pos2(inner.right(), all.bottom()));
        let foot = chosen.is_some() && self.select.view == View::Build;
        let page = page.with_max_y(all.bottom() - if foot { FOOT } else { 0.0 });
        ui.scope_builder(UiBuilder::new().max_rect(page), |ui| {
            if !live && self.select.picking.is_some() {
                return self.suggestions(ui, live);
            }
            tabs(ui, &mut self.select.view, &[(View::Build, "Build"), (View::Picks, "Picks"), (View::Teams, "Teams"), (View::Tips, "Tips")]);
            match self.select.view {
                View::Build if champ == 0 => {
                    ui.label(quiet("Pick from the list to see runes and items, or wait: your pick in League shows up here by itself."));
                    let mut search = std::mem::take(&mut self.select.search);
                    if let Some(id) = self.champion_grid(ui, &mut search, 44.0, None) {
                        self.select.mine = id;
                    }
                    self.select.search = search;
                }
                View::Build => self.side_build(ui, champ, &styles, chosen.as_ref()),
                View::Picks => self.suggestions(ui, live),
                View::Teams => {
                    ui.columns(2, |c| {
                        self.team(&mut c[0], live, false);
                        self.team(&mut c[1], live, true);
                    });
                    ui.add_space(GAP);
                    if !self.select.bans.is_empty() {
                        ui.label(label("Banned"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                            for b in &self.select.bans {
                                self.look.champ_pic(ui, *b, 32.0);
                            }
                        });
                    }
                }
                View::Tips => {
                    scroll(ui, "tips", |ui| {
                        if champ == 0 || !self.advice(ui, champ) {
                            ui.label(quiet("Tips appear once you and an enemy have picked, for matchups FaceCheck has written about."));
                        }
                        ui.add_space(EDGE);
                    });
                }
            }
        });

        if let (true, Some(b)) = (foot, chosen) {
            let r = Rect::from_min_max(pos2(all.left(), all.bottom() - FOOT), all.max);
            ui.painter().rect_filled(r, 0.0, pal::surface());
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, pal::hair()));
            ui.scope_builder(UiBuilder::new().max_rect(r.shrink2(vec2(PAD, 12.0))), |ui| self.push_row(ui, &b, champ, live));
        }
    }

    /// The lanes to look for and the ones to respect, five each.
    fn easy_and_hard(&self, ui: &mut Ui, champ: u32) {
        let mut all = vec![];
        self.matchups(champ, &self.select.role, &mut all);
        let Some((_, list)) = all.first().filter(|l| l.1.len() >= 10) else { return };
        part(ui, |ui| {
            let half = (ui.available_width() - 16.0) / 2.0;
            let size = ((half - 16.0) / 5.0).min(34.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0 + size), Sense::hover());
            for (side, name, ink) in [(0, "Good against", pal::win()), (1, "Careful against", pal::loss())] {
                let x = r.left() + side as f32 * (half + 16.0);
                ui.painter().text(pos2(x, r.top()), Align2::LEFT_TOP, name, strong(SMALL), ink);
                for i in 0..5 {
                    let (id, wr) = if side == 0 { list[list.len() - 1 - i] } else { list[i] };
                    let at = Rect::from_min_size(pos2(x + i as f32 * (size + 4.0), r.bottom() - size), Vec2::splat(size));
                    self.look.champ_pic(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt((side, i))), id, size).on_hover_text(format!("{wr:.1}% win rate"));
                }
            }
        });
    }

    fn side_build(&mut self, ui: &mut Ui, champ: u32, styles: &[Build], b: Option<&Build>) {
        let Some(b) = b else {
            let got = self.look.net.part("playStyles", &[], champ.to_string());
            return self.look.show(ui, &got, |ui, _| drop(ui.label(quiet("FaceCheck has no playstyles for this champion here. You can make your own under Playstyles in the main window."))));
        };
        scroll(ui, "build", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // Step through playstyles, like FaceCheck's arrows.
            let n = styles.len();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, pal::hair()));
            for (icon, x, step, tip) in [(ic::LEFT, r.left() + 8.0, n - 1, "Previous playstyle"), (ic::RIGHT, r.right() - 8.0, 1, "Next playstyle")] {
                if n > 1 {
                    let at = Rect::from_center_size(pos2(x, r.center().y), Vec2::splat(28.0));
                    if icon_button(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(tip)), icon, tip).clicked() {
                        self.select.style = (self.select.style + step) % n;
                    }
                }
            }
            let name = &self.look.style_names(styles)[self.select.style];
            let p = ui.painter().with_clip_rect(r.shrink2(vec2(26.0, 0.0)));
            p.text(pos2(r.center().x, r.top() + 9.0), Align2::CENTER_TOP, name, title(15.0), pal::ink());
            let facts = if b.custom { "Your playstyle".into() } else { format!("{:.1}% win rate, {} games", b.wr, thousands(b.games as f32)) };
            let off = self.off_role(b);
            let ink = if off.is_some() { pal::accent() } else { pal::muted() };
            p.text(pos2(r.center().x, r.top() + 29.0), Align2::CENTER_TOP, off.unwrap_or(facts), body(SMALL), ink);
            // Where you are among them.
            for i in 0..if n > 1 { n } else { 0 } {
                let at = pos2(r.center().x + (i as f32 - (n - 1) as f32 / 2.0) * 9.0, r.bottom() - 9.0);
                p.circle_filled(at, if i == self.select.style { 2.5 } else { 2.0 }, if i == self.select.style { pal::accent() } else { pal::line() });
            }

            part(ui, |ui| self.look.runes(ui, b));
            part(ui, |ui| self.look.items(ui, b));
            part(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                self.look.skill_head(ui, b);
                self.look.skills(ui, b);
            });
            self.easy_and_hard(ui, champ);
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            self.advice(ui, champ);
        });
    }

    pub(super) fn build_card(&self, ui: &mut Ui, b: &Build) {
        ui.scope(|ui| { ui.set_max_width(ui.available_width().min(680.0)); panel(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            self.look.runes(ui, b);
            self.look.items(ui, b);
            self.look.skill_head(ui, b);
            self.look.skills(ui, b);
        }) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_is_read_from_the_client() {
        let s = json!({"localPlayerCellId": 2, "gameId": 1, "timer": "BAN_PICK",
            "myTeam": [{"cellId": 1, "championId": 64, "assignedPosition": "jungle"}, {"cellId": 2, "championId": 0, "championPickIntent": 55, "assignedPosition": "utility"}],
            "theirTeam": [{"cellId": 6, "championId": 238}],
            "actions": [[{"id": 1, "actorCellId": 1, "type": "ban", "completed": true, "championId": 7}],
                        [{"id": 9, "actorCellId": 2, "type": "pick", "completed": false, "isInProgress": true, "championId": 0}]]});
        let mut d = State::default();
        d.read(&s);
        assert_eq!((d.role.as_str(), d.mine, d.allies[1], d.enemies[0], d.locked), ("SUPPORT", 55, 64, 238, false));
        assert_eq!((d.bans.clone(), d.action), (vec![7], Some((9, false, 0))));
        let mut done = s;
        done["actions"][1][0]["completed"] = json!(true);
        done["actions"][1][0]["championId"] = json!(55);
        d.read(&done);
        assert!(d.locked && d.action.is_none());
        // Traded after locking in: the team list knows, the finished action doesn't.
        done["myTeam"][1]["championId"] = json!(99);
        d.read(&done);
        assert!(d.locked && d.mine == 99);
        // My ban: the hovered champion is banned, never the one I mean to play.
        done["myTeam"][1]["championId"] = json!(0);
        done["actions"] = json!([[{"id": 3, "actorCellId": 2, "type": "ban", "completed": false, "isInProgress": true, "championId": 238}]]);
        d.read(&done);
        assert_eq!((d.action, d.mine, d.locked), (Some((3, true, 238)), 55, false));
    }
}
