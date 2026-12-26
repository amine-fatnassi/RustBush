//! Lookups and pieces shared by several screens and by the overlay.
use crate::{league::Build, net::{plain, Got, Net}, theme::*};
use egui::*;
use serde_json::Value;
use std::{sync::Arc, time::Instant};

pub const ROLES: [(&str, &str); 5] = [("TOP", "Top"), ("JUNGLE", "Jungle"), ("MIDDLE", "Mid"), ("BOTTOM", "Bot"), ("SUPPORT", "Support")];
pub const QUEUES: [(u32, &str); 5] = [(420, "Ranked Solo/Duo"), (440, "Ranked Flex"), (400, "Normal Draft"), (480, "Swiftplay"), (450, "ARAM")];

pub fn role_name(role: &str) -> &'static str {
    ROLES.iter().find(|r| r.0 == role).map_or("", |r| r.1)
}
pub fn queue_name(id: u64) -> &'static str {
    match id {
        430 | 490 => "Normal",
        700 => "Clash",
        1700 | 1710 => "Arena",
        2400 => "ARAM: Mayhem",
        3200 => "ARAM (custom)",
        900 | 1010 | 1900 => "URF",
        _ => QUEUES.iter().find(|q| q.0 as u64 == id).map_or("Other mode", |q| q.1),
    }
}

/// "GOLD", "II", 40 → "Gold II, 40 LP"
pub fn rank_text(r: &Value) -> Option<String> {
    let tier = r["tier"].as_str().filter(|t| !t.is_empty() && *t != "NONE" && *t != "UNRANKED")?;
    let tier = tier[..1].to_string() + &tier[1..].to_ascii_lowercase();
    let level = r["level"].as_str().or(r["division"].as_str()).unwrap_or("");
    let lp = r["leaguePoints"].as_i64().or_else(|| r["leaguePoints"].as_str()?.parse().ok()).unwrap_or(0);
    Some(match tier.as_str() {
        "Master" | "Grandmaster" | "Challenger" => format!("{tier}, {lp} LP"),
        _ => format!("{tier} {level}, {lp} LP"),
    })
}

pub const TIERS: [(&str, &[u8]); 10] = [
    ("IRON", include_bytes!("../../assets/ranks/iron.png")), ("BRONZE", include_bytes!("../../assets/ranks/bronze.png")),
    ("SILVER", include_bytes!("../../assets/ranks/silver.png")), ("GOLD", include_bytes!("../../assets/ranks/gold.png")),
    ("PLATINUM", include_bytes!("../../assets/ranks/platinum.png")), ("EMERALD", include_bytes!("../../assets/ranks/emerald.png")),
    ("DIAMOND", include_bytes!("../../assets/ranks/diamond.png")), ("MASTER", include_bytes!("../../assets/ranks/master.png")),
    ("GRANDMASTER", include_bytes!("../../assets/ranks/grandmaster.png")), ("CHALLENGER", include_bytes!("../../assets/ranks/challenger.png")),
];
/// A rank's own colour, for its name.
pub fn tier_color(tier: &str) -> Color32 {
    let c = match tier {
        "IRON" => 0xA59A98, "BRONZE" => 0xC98B62, "SILVER" => 0xB4C3CE, "GOLD" => 0xF0C05A, "PLATINUM" => 0x5CD0C6,
        "EMERALD" => 0x3FD083, "DIAMOND" => 0x86A8FF, "MASTER" => 0xC77DF2, "GRANDMASTER" => 0xFF6B66, "CHALLENGER" => 0xF6D98A, _ => return pal::muted(),
    };
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
/// A rank's emblem. They ship with the app, so none has to load during a match. False if there's none for the tier.
pub fn emblem(ui: &Ui, tier: &str, r: Rect) -> bool {
    let Some((name, png)) = TIERS.iter().find(|t| t.0 == tier) else { return false };
    let px = (r.width() * ui.ctx().pixels_per_point()).round().max(1.0) as u32;
    let id = Id::unique(("rank", *name, px));
    let t = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        // Scaled once to the size it's shown at, or thin parts would shimmer.
        let img = image::load_from_memory(png).unwrap().resize_exact(px, px, image::imageops::FilterType::Triangle).to_rgba8();
        let t = ui.ctx().load_texture(*name, ColorImage::from_rgba_unmultiplied([px as usize; 2], &img), TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    Image::new((t.id(), r.size())).paint_at(ui, r);
    true
}

/// "Kai'Sa" and "kaisa" should find each other.
pub fn squash(s: &str) -> String {
    s.to_lowercase().replace([' ', '\'', '.', '&'], "")
}
pub fn f(v: &Value) -> f32 {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0) as f32
}
pub fn u(v: &Value) -> u32 {
    v.as_u64().map(|n| n as u32).or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}
pub fn thousands(n: f32) -> String {
    let s = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct Look {
    pub net: Arc<Net>,
    pub born: Instant,
}

impl Look {
    pub fn new(net: Arc<Net>) -> Self {
        for t in ["realms", "champions", "item", "runes", "spells"] {
            net.table(match t { "realms" => "realms", "champions" => "champions", "item" => "item", "runes" => "runes", _ => "spells" });
        }
        Self { net, born: Instant::now() }
    }

    /// FaceCheck's record of a player: puuid, fcId, profileIconId, summonerLevel.
    pub fn me(&self, region: &str, riot_id: &str) -> Got {
        let Some((name, tag)) = riot_id.split_once('#').filter(|_| !region.is_empty()) else {
            return Got::Failed("No Riot ID yet".into());
        };
        self.net.insist(Net::region_url(region, &format!("summoner/by-riotId/{region}/{}/{}", encode(name), encode(tag))))
    }

    pub fn champ(&self, id: u32) -> Option<(String, String)> {
        let t = self.net.table("champions");
        let c = &t.ok()?[id.to_string()];
        Some((c["key"].as_str()?.into(), c["name"].as_str()?.into()))
    }
    pub fn champ_name(&self, id: u32) -> String {
        self.champ(id).map(|c| c.1).unwrap_or_default()
    }
    /// All champions as (id, name), by name.
    pub fn champs(&self) -> Vec<(u32, String)> {
        let t = self.net.table("champions");
        let mut v: Vec<_> = t.ok().and_then(|t| t.as_object()).into_iter().flatten()
            .filter_map(|(k, c)| Some((k.parse().ok()?, c["name"].as_str()?.to_string()))).collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    }
    /// Champions whose name has these words in it, those that start with them first.
    pub fn find(&self, words: &str) -> Vec<u32> {
        let q = squash(words);
        let mut found: Vec<(bool, u32)> = self.champs().into_iter().map(|(id, name)| (id, squash(&name)))
            .filter(|c| c.1.contains(&q)).map(|(id, name)| (!name.starts_with(&q), id)).collect();
        found.sort_by_key(|c| c.0);
        found.into_iter().map(|c| c.1).collect()
    }
    pub fn champ_by_key(&self, key: &str) -> u32 {
        let t = self.net.table("champions");
        t.ok().and_then(|t| t.as_object()).into_iter().flatten()
            .find(|(_, c)| c["key"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(key))).and_then(|(k, _)| k.parse().ok()).unwrap_or(0)
    }

    pub fn pic(&self, ui: &mut Ui, url: &str, size: f32, radius: f32) -> Response {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        self.pic_at(ui, rect, url, radius);
        r
    }
    pub fn pic_at(&self, ui: &Ui, rect: Rect, url: &str, radius: f32) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        // Round pictures stay round; the rest share one corner, in step with their size.
        let radius = if radius == 0.0 || radius >= rect.width() / 2.0 { radius } else { (rect.width() * 0.14).clamp(3.0, 8.0) };
        match self.net.picture(url, (rect.width() * ui.ctx().pixels_per_point()).round() as u32) {
            Some(t) => {
                Image::new((t, rect.size())).corner_radius(radius).paint_at(ui, rect);
                if radius > 0.0 {
                    // A hint of an edge, so dark art doesn't bleed into the page.
                    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, Color32::from_white_alpha(18)), StrokeKind::Inside);
                }
            }
            None => drop(ui.painter().rect_filled(rect, radius, pal::raised())),
        }
    }
    pub fn champ_url(&self, id: u32) -> String {
        self.champ(id).map(|c| self.net.champion_url(&c.0)).unwrap_or_default()
    }
    pub fn champ_pic(&self, ui: &mut Ui, id: u32, size: f32) -> Response {
        let r = self.pic(ui, &self.champ_url(id), size, size * 0.18);
        if id == 0 { r } else { r.on_hover_text(self.champ_name(id)) }
    }
    /// Champion artwork that melts into the page on the left and at the bottom.
    pub fn art(&self, ui: &Ui, id: u32, r: Rect) {
        let Some((key, _)) = self.champ(id) else { return };
        let k = ui.ctx().pixels_per_point();
        let Some(t) = self.net.cover(&self.net.art_url(&key), (r.width() * k) as u32, (r.height() * k) as u32) else { return };
        let p = ui.painter();
        Image::new((t, r.size())).paint_at(ui, r);
        let (bg, none) = (pal::bg(), Color32::TRANSPARENT);
        p.rect_filled(r, 0.0, bg.gamma_multiply(if pal::now().dark { 0.45 } else { 0.6 }));
        fade(p, Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.75, r.bottom())), bg, none, false);
        fade(p, Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.3), r.max), none, bg, true);
    }
    /// Champion artwork as a card of its own, dark on the left where words go. The picture keeps one
    /// width and hangs from the right, so resizing the window doesn't decode it again.
    pub fn banner(&self, ui: &Ui, id: u32, r: Rect, wide: f32) {
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let (base, none) = (pal::surface(), Color32::TRANSPARENT);
        p.rect_filled(r, 0.0, base);
        let at = Rect::from_min_max(pos2(r.right() - wide, r.top()), r.max);
        let k = ui.ctx().pixels_per_point();
        if let Some(t) = self.champ(id).and_then(|c| self.net.cover(&self.net.art_url(&c.0), (wide * k) as u32, (r.height() * k) as u32)) {
            let mut m = Mesh::with_texture(t);
            m.add_rect_with_uv(at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            p.add(m);
            let from = at.left().max(r.left());
            // Solid under the words, then clearing towards the face.
            fade(&p, Rect::from_min_max(pos2(from, r.top()), pos2(from + (r.right() - from) * 0.75, r.bottom())), base, none, false);
            fade(&p, Rect::from_min_max(pos2(from, r.top()), pos2(from + (r.right() - from) * 0.6, r.bottom())), base, none, false);
            fade(&p, Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * 0.4), r.max), none, base.gamma_multiply(0.55), true);
        }
        round_off(&p, r, ROUND_CARD, pal::bg());
        p.rect_stroke(r, ROUND_CARD, Stroke::new(1.0, pal::hair()), StrokeKind::Inside);
    }
    /// Artwork behind the top of a page, melting into it on the left and at the bottom.
    pub fn hero(&self, ui: &Ui, id: u32, r: Rect, wide: f32) {
        let p = ui.painter();
        let (base, none, k) = (pal::bg(), Color32::TRANSPARENT, ui.ctx().pixels_per_point());
        let left = mix(base, pal::cool(), if pal::now().dark { 0.12 } else { 0.0 });
        p.rect_filled(r, 0.0, left);
        let at = Rect::from_min_max(pos2(r.right() - wide, r.top()), r.max);
        if let Some(t) = self.champ(id).and_then(|c| self.net.cover(&self.net.art_url(&c.0), (wide * k) as u32, (r.height() * k) as u32)) {
            let mut m = Mesh::with_texture(t);
            m.add_rect_with_uv(at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            p.add(m);
            fade(p, at.with_max_x(at.left() + at.width() * 0.62), left, none, false);
        }
        fade(p, r.with_min_y(r.top() + r.height() * 0.45), none, base, true);
    }
    /// A champion's portrait you can press, by mouse or keyboard.
    pub fn champ_tile(&self, ui: &mut Ui, id: u32, size: f32, on: bool) -> Response {
        let r = self.champ_pic(ui, id, size);
        let round = (size * 0.14).clamp(3.0, 8.0);
        if on || r.hovered() {
            ui.painter().rect_stroke(r.rect, round, Stroke::new(2.0, if on { pal::accent() } else { pal::ink() }), StrokeKind::Inside);
        }
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, self.champ_name(id)));
        focus_in(ui, r, round)
    }
    /// Champions in as many columns as fit, spread over the full width. Returns the one pressed.
    pub fn roster(&self, ui: &mut Ui, ids: &[u32], size: f32, on: u32) -> Option<u32> {
        let w = ui.available_width();
        let n = (((w + 6.0) / (size + 6.0)) as usize).max(1);
        let gap = if n > 1 { ((w - n as f32 * size) / (n - 1) as f32).min(24.0) } else { 6.0 };
        let mut hit = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap - 0.01, gap.min(10.0));
            for row in ids.chunks(n) {
                ui.horizontal(|ui| for id in row {
                    if self.champ_tile(ui, *id, size, *id == on).clicked() {
                        hit = Some(*id);
                    }
                });
            }
        });
        hit
    }
    pub fn item_pic(&self, ui: &mut Ui, id: u32, size: f32) -> Response {
        let r = self.pic(ui, &self.net.item_url(id), size, size * 0.2);
        if id == 0 {
            return r;
        }
        r.on_hover_ui(|ui| {
            let t = self.net.table("item");
            let Some(i) = t.ok().map(|t| &t[id.to_string()]) else { return };
            ui.set_max_width(300.0);
            ui.label(bold(i["name"].as_str().unwrap_or("")));
            ui.label(quiet(format!("{} gold", i["total"])));
            ui.label(text(plain(i["description"].as_str().unwrap_or(""))));
        })
    }
    pub fn rune_pic(&self, ui: &mut Ui, id: u32, size: f32) -> Response {
        self.pic(ui, &self.net.rune_url(id), size, 0.0).on_hover_ui(|ui| {
            let t = self.net.table("runes");
            let Some(i) = t.ok().map(|t| &t[id.to_string()]) else { return };
            ui.set_max_width(300.0);
            ui.label(bold(i["name"].as_str().unwrap_or("")));
            ui.label(text(plain(i["description"].as_str().unwrap_or(""))));
        })
    }
    pub fn rune_name(&self, id: u32) -> String {
        self.net.table("runes").ok().and_then(|t| t[id.to_string()]["name"].as_str()).unwrap_or("").into()
    }
    pub fn spell_pic(&self, ui: &mut Ui, id: u32, size: f32) -> Response {
        let t = self.net.table("spells");
        let s = t.ok().map(|t| &t[id.to_string()]);
        let r = self.pic(ui, &s.map(|s| self.net.spell_url(s["image"].as_str().unwrap_or(""))).unwrap_or_default(), size, size * 0.2);
        match s.and_then(|s| s["name"].as_str()) {
            Some(n) => r.on_hover_text(n),
            None => r,
        }
    }

    /// Show a value, or say what's happening instead.
    pub fn show(&self, ui: &mut Ui, got: &Got, add: impl FnOnce(&mut Ui, &Value)) {
        match got {
            Got::Ready(v) => add(ui, v),
            Got::Loading => drop(ui.label(quiet("Loading"))),
            Got::Failed(e) => {
                ui.horizontal(|ui| {
                    ui.label(quiet(e));
                    if button(ui, "Try again").clicked() {
                        self.net.forget("");
                    }
                });
            }
        }
    }

    pub fn builds(&self, champ: u32) -> Vec<Build> {
        let got = self.net.part("playStyles", &[], champ.to_string());
        got.ok().and_then(|v| v.as_array()).into_iter().flatten().map(Build::parse).collect()
    }

    /// The ARAM build to use when there's none of your own. Mayhem uses it too: nobody publishes its runes.
    pub fn aram(&self, champ: u32) -> Option<Build> {
        self.net.aram(champ).ok().and_then(|v| Build::parse_aram(v))
    }

    /// Playstyle names for tabs. Twins are told apart by their second rune tree, then by role.
    pub fn style_names(&self, all: &[Build]) -> Vec<String> {
        let tree = |b: &Build| b.secondary.first().copied().unwrap_or(0);
        all.iter().map(|b| {
            let twins: Vec<_> = all.iter().filter(|o| o.title == b.title && o.map == b.map).collect();
            let mut extra = vec![];
            if twins.len() > 1 {
                extra.push(self.rune_name(tree(b)));
                if twins.iter().filter(|o| tree(o) == tree(b)).count() > 1 {
                    extra.extend(b.roles.iter().map(|r| role_name(r).to_string()));
                }
            }
            if b.map == 12 {
                extra.push("ARAM".into());
            }
            if extra.is_empty() { b.title.clone() } else { format!("{} ({})", b.title, extra.join(", ")) }
        }).collect()
    }

    // ---- Build pieces ---------------------------------------------------------

    /// The rune page as three labelled groups on one centre line.
    pub fn runes(&self, ui: &mut Ui, b: &Build) {
        let k = (ui.available_width() / 364.0).min(1.0);
        let (all, _) = ui.allocate_exact_size(vec2(364.0 * k, 20.0 + 48.0 * k), Sense::hover());
        let mid = all.bottom() - 24.0 * k;
        let mut x = all.left();
        let groups = [(&b.primary, 1, self.rune_name(*b.primary.first().unwrap_or(&0))), (&b.secondary, 1, self.rune_name(*b.secondary.first().unwrap_or(&0))), (&b.shards, 0, "Shards".to_string())];
        for (g, (ids, skip, name)) in groups.into_iter().enumerate() {
            ui.painter().text(pos2(x, all.top()), Align2::LEFT_TOP, name, body(SMALL), pal::muted());
            for (i, id) in ids.iter().skip(skip).enumerate() {
                let size = k * match (g, i) { (0, 0) => 48.0, (2, _) => 24.0, _ => 34.0 };
                let at = Rect::from_min_size(pos2(x, mid - size / 2.0), Vec2::splat(size));
                if g == 2 {
                    ui.painter().circle_filled(at.center(), size / 2.0, pal::raised());
                }
                self.rune_pic(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt((g, i))), *id, size);
                x += size + 5.0 * k;
            }
            x += 14.0 * k;
        }
    }

    /// What to start with, then what to build, at one size across the card.
    pub fn items(&self, ui: &mut Ui, b: &Build) {
        let n = (b.start.len() + b.items.len()).max(1) as f32;
        let (gap, apart) = (5.0, if b.start.is_empty() { 0.0 } else { 14.0 });
        let size = ((ui.available_width() - gap * (n - 1.0) - apart) / n).clamp(24.0, if n > 6.0 { 42.0 } else { 38.0 }).floor();
        let (all, _) = ui.allocate_exact_size(vec2(n * (size + gap) - gap + apart, 21.0 + size), Sense::hover());
        let mut x = all.left();
        let put = |ui: &mut Ui, x: f32, i: usize, id: u32| {
            let at = Rect::from_min_size(pos2(x, all.bottom() - size), Vec2::splat(size));
            self.item_pic(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(("item", i))), id, size);
            at
        };
        if !b.start.is_empty() {
            ui.painter().text(all.min, Align2::LEFT_TOP, "Start", body(SMALL), pal::muted());
        }
        for (i, (id, n)) in b.start.iter().enumerate() {
            let at = put(ui, x, i, *id);
            if *n > 1 {
                let c = Rect::from_min_size(at.right_bottom() - vec2(15.0, 15.0), Vec2::splat(15.0));
                ui.painter().rect_filled(c, 5.0, pal::deep());
                ui.painter().text(c.center(), Align2::CENTER_CENTER, n.to_string(), strong(11.5), pal::ink());
            }
            x += size + gap;
        }
        x += apart;
        ui.painter().text(pos2(x, all.top()), Align2::LEFT_TOP, "Then, in this order", body(SMALL), pal::muted());
        for (i, id) in b.items.iter().enumerate() {
            put(ui, x, 10 + i, *id);
            x += size + gap;
        }
    }

    /// The order to max skills in, with the summoner spells at the other end of the line.
    pub fn skill_head(&self, ui: &mut Ui, b: &Build) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let says = if b.order.is_empty() { "Skills".into() } else { format!("Max {}", b.order.replace(',', ", then ")) };
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, says, body(SMALL), pal::muted());
        for (i, s) in b.spells.iter().rev().enumerate() {
            let at = Rect::from_min_size(pos2(r.right() - 28.0 - i as f32 * 33.0, r.top()), Vec2::splat(28.0));
            self.spell_pic(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(("spell", i))), *s, 28.0);
        }
    }

    /// Which skill to take at each level.
    pub fn skills(&self, ui: &mut Ui, b: &Build) {
        let (cell, row) = (((ui.available_width() - 24.0) / 18.0).min(34.0), 21.0);
        let (rect, r) = ui.allocate_exact_size(vec2(24.0 + cell * 18.0, row * 4.0), Sense::hover());
        for (y, skill) in ["Q", "W", "E", "R"].iter().enumerate() {
            let top = rect.top() + y as f32 * row;
            ui.painter().text(pos2(rect.left(), top + row / 2.0), Align2::LEFT_CENTER, skill, strong(SMALL), pal::muted());
            for (x, c) in b.skills.chars().enumerate() {
                let q = Rect::from_min_size(pos2(rect.left() + 24.0 + x as f32 * cell, top), vec2(cell, row)).shrink(1.5);
                let on = c.to_string() == *skill;
                let level = if *skill == "R" { pal::accent() } else { pal::ink() };
                ui.painter().rect_filled(q, 3.0, if on { mix(pal::surface(), level, 0.2) } else { mix(pal::bg(), pal::ink(), 0.035) });
                if on {
                    ui.painter().text(q.center(), Align2::CENTER_CENTER, (x + 1).to_string(), strong(if cell < 18.0 { 11.0 } else { SMALL }), if *skill == "R" { pal::accent() } else { pal::ink() });
                }
            }
        }
        r.on_hover_text("Numbers are the level at which to take the skill");
    }
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The names over a table's columns, on a hairline. A negative position counts from the right and aligns there.
pub fn heads(ui: &mut Ui, names: &[(&str, f32)]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    for (name, x) in names {
        let (at, side) = if *x < 0.0 { (r.right() + x, Align2::RIGHT_CENTER) } else { (r.left() + x, Align2::LEFT_CENTER) };
        ui.painter().text(pos2(at, r.center().y), side, name, body(SMALL), pal::muted());
    }
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, pal::hair()));
}
/// A table row: a hairline below, a soft fill under the pointer that reaches a little past the text.
pub fn line(ui: &mut Ui, h: f32, sense: Sense) -> (Rect, Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), sense);
    if resp.hovered() && sense.senses_click() {
        ui.painter().rect_filled(r.expand2(vec2(8.0, 0.0)), ROUND, mix(pal::surface(), pal::raised(), 0.6));
    } else {
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, pal::hair()));
    }
    let resp = if sense.senses_click() { focus_in(ui, resp, ROUND) } else { resp };
    (r, resp)
}

/// Scrolls with its bar at the window's edge, so what's inside keeps the page's own edges.
pub fn scroll<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let page = ui.available_rect_before_wrap();
    let wide = page.with_max_x(ui.clip_rect().right() - 5.0);
    let mut c = ui.new_child(UiBuilder::new().max_rect(wide).id_salt("scroll"));
    c.set_clip_rect(wide.expand2(vec2(12.0, 0.0)).intersect(ui.clip_rect()));
    let r = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut c, |ui| {
        ui.set_max_width(page.width());
        add(ui)
    });
    ui.advance_cursor_after_rect(page);
    r.inner
}

/// Two sections side by side, sized from the space there is.
pub fn columns<R>(ui: &mut Ui, right: f32, add: impl FnOnce(&mut Ui, &mut Ui) -> R) -> R {
    let all = ui.available_rect_before_wrap();
    let split = all.right() - right;
    let mut a = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(all.min, pos2(split - PAD, all.max.y))).layout(Layout::top_down(Align::Min)));
    let mut b = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(pos2(split, all.min.y), all.max)).layout(Layout::top_down(Align::Min)));
    let r = add(&mut a, &mut b);
    let used = a.min_rect().union(b.min_rect());
    ui.advance_cursor_after_rect(used);
    r
}
