//! The ten players of a match, from the spectator data and/or Riot's in-game API.
use super::common::*;
use crate::{league::role, net::{Got, Net}, theme::*};
use egui::*;
use serde_json::Value;

#[derive(Default, Clone)]
pub struct Row {
    pub red: bool,
    pub role: String,
    pub champ: u32,
    pub name: String,
    pub puuid: String,
    pub me: bool,
    pub bot: bool,
    pub score: [i64; 4], // kills, deaths, assists, cs
    pub vision: f32,
    pub items: Vec<u32>,
    pub keystone: u32,
    pub spells: [u32; 2],
}

/// The local player's entry in the in-game data.
pub fn local(live: &Value) -> Option<&Value> {
    let a = &live["activePlayer"];
    live["allPlayers"].as_array()?.iter()
        .find(|p| (p["riotId"].is_string() && p["riotId"] == a["riotId"]) || p["summonerName"] == a["summonerName"])
}

/// `mine` is your own Riot ID: before the match starts, nothing else says which player you are.
pub fn rows(look: &Look, info: Option<&Value>, live: Option<&Value>, mine: &str) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for p in info.and_then(|i| i["participants"].as_array()).into_iter().flatten() {
        let puuid = p["puuid"].as_str().unwrap_or("").to_string();
        let team = p["teamId"].to_string().replace('"', "");
        let role = info.unwrap()["positions"][&team].as_object().into_iter().flatten()
            .find(|(_, id)| id.as_str() == Some(&puuid)).map(|(r, _)| r.clone()).unwrap_or_default();
        out.push(Row {
            red: team == "200", role, champ: u(&p["championId"]), name: p["riotId"].as_str().unwrap_or("Hidden").into(), puuid,
            keystone: u(&p["perks"]["perkIds"][0]), spells: [u(&p["spell1Id"]), u(&p["spell2Id"])], ..Default::default()
        });
    }
    let me = live.and_then(local).map(|m| m["riotId"].clone());
    for p in live.and_then(|l| l["allPlayers"].as_array()).into_iter().flatten() {
        let name = p["riotId"].as_str().filter(|n| !n.is_empty()).or(p["summonerName"].as_str()).unwrap_or("").to_string();
        let champ = look.champ_by_key(p["rawChampionName"].as_str().unwrap_or("").rsplit('_').next().unwrap_or(""));
        let red = p["team"] == "CHAOS";
        let i = out.iter().position(|r| r.name == name || (r.champ == champ && champ > 0 && r.red == red)).unwrap_or_else(|| {
            out.push(Row { red, role: role(p["position"].as_str().unwrap_or("")).into(), champ, name: name.clone(), ..Default::default() });
            out.len() - 1
        });
        let (r, s) = (&mut out[i], &p["scores"]);
        r.score = ["kills", "deaths", "assists", "creepScore"].map(|k| s[k].as_i64().unwrap_or(0));
        r.vision = f(&s["wardScore"]);
        r.items = p["items"].as_array().into_iter().flatten().map(|i| u(&i["itemID"])).filter(|i| ![3340, 3363, 3364].contains(i)).collect();
        r.bot = p["isBot"] == true;
        r.me = me.as_ref().is_some_and(|m| p["riotId"] == *m);
    }
    if !out.iter().any(|r| r.me) {
        out.iter_mut().for_each(|r| r.me = !mine.is_empty() && r.name.to_lowercase() == mine.to_lowercase());
    }
    out.sort_by_key(|r| (r.red, ROLES.iter().position(|x| x.0 == r.role).unwrap_or(9)));
    out
}

const ACROSS: usize = 5;
const APART: f32 = 8.0;

/// The board both the loading screen and the overlay show: a card for each player, a team to a row.
pub fn board(ui: &mut Ui, look: &Look, region: &str, rows: &[Row], live: bool) {
    let w = ui.available_width();
    let size = vec2(((w - APART * (ACROSS - 1) as f32) / ACROSS as f32).floor(), if live { 336.0 } else { 278.0 });
    for red in [false, true] {
        let team: Vec<_> = rows.iter().filter(|r| r.red == red).collect();
        if team.is_empty() {
            continue;
        }
        let side = if red { pal::loss() } else { pal::win() };
        let kills: i64 = team.iter().map(|r| r.score[0]).sum();
        let (head, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        ui.painter().rect_filled(Rect::from_min_size(pos2(head.left(), head.center().y - 7.0), vec2(3.0, 14.0)), 1.5, side);
        let name = if red { "Red side" } else { "Blue side" };
        ui.painter().text(head.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, if live { format!("{name}, {kills} kills") } else { name.into() }, strong(LARGE), side);
        damage(ui, look, head, &team.iter().map(|r| r.champ).collect::<Vec<_>>());
        for some in team.chunks(ACROSS) {
            let (all, _) = ui.allocate_exact_size(vec2(w, size.y), Sense::hover());
            for (i, r) in some.iter().enumerate() {
                player(ui, look, region, r, Rect::from_min_size(all.min + vec2(i as f32 * (size.x + APART), 0.0), size), kills, live);
            }
            ui.add_space(2.0);
        }
    }
}

/// One player, like the cards on League's loading screen: artwork, rank, then how the match goes for them.
fn player(ui: &mut Ui, look: &Look, region: &str, r: &Row, card: Rect, kills: i64, live: bool) {
    const ART: f32 = 128.0;
    let p = ui.painter().clone();
    let side = if r.red { pal::loss() } else { pal::win() };
    let fill = if r.me { mix(pal::surface(), pal::accent(), 0.09) } else { pal::surface() };
    if r.me {
        glow(&p, card, ROUND_CARD, pal::accent().gamma_multiply(0.4), 16);
    }
    p.rect_filled(card, ROUND_CARD, fill);
    let art = card.with_max_y(card.top() + ART);
    let k = ui.ctx().pixels_per_point();
    if let Some(t) = look.champ(r.champ).and_then(|c| look.net.cover(&look.net.loading_url(&c.0), (art.width() * k) as u32, (ART * k) as u32)) {
        let mut m = Mesh::with_texture(t);
        m.add_rect_with_uv(art, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        p.add(m);
    }
    fade(&p, art.with_max_y(art.top() + 44.0), Color32::from_black_alpha(150), Color32::TRANSPARENT, true);
    fade(&p, art.with_min_y(art.top() + 38.0), Color32::TRANSPARENT, fill, true);
    round_off(&p, card, ROUND_CARD, pal::bg());
    p.rect_stroke(card, ROUND_CARD, if r.me { Stroke::new(2.0, pal::accent()) } else { Stroke::new(1.0, pal::line()) }, StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(card.min + vec2(ROUND_CARD, 0.0), vec2(card.width() - 2.0 * ROUND_CARD, 2.0)), 0.0, side);

    let c = card.shrink(12.0);
    let mid = c.center().x;
    let y = |v: f32| card.top() + v;
    let tag = |right: bool, words: String| {
        let g = p.layout_no_wrap(words, strong(11.5), Color32::WHITE);
        let b = if right { Align2::RIGHT_TOP.anchor_size(pos2(card.right() - 9.0, y(10.0)), g.size() + vec2(12.0, 6.0)) } else { Align2::LEFT_TOP.anchor_size(pos2(card.left() + 9.0, y(10.0)), g.size() + vec2(12.0, 6.0)) };
        p.rect_filled(b, 5.0, Color32::from_black_alpha(170));
        p.galley(b.min + vec2(6.0, 3.0), g, Color32::WHITE);
    };
    if !r.role.is_empty() {
        tag(false, if r.me { format!("{} · You", role_name(&r.role)) } else { role_name(&r.role).into() });
    }
    // FaceCheck's record has the account's level and, when Riot's spectator data is missing, the ID behind the name.
    let who = (!r.bot).then(|| look.me(region, &r.name));
    let found = who.as_ref().and_then(|w| w.ok());
    if let Some(l) = found.map(|w| u(&w["summonerLevel"])).filter(|l| *l > 0) {
        tag(true, format!("Level {l}"));
    }

    // The rank's emblem sits where the artwork ends.
    let puuid = if r.puuid.is_empty() { found.and_then(|w| w["puuid"].as_str()).unwrap_or("") } else { &r.puuid };
    let ask = |path: String| (!puuid.is_empty()).then(|| look.net.insist(Net::region_url(region, &path)));
    let rank = ask(format!("rank/by-puuid/{region}/{puuid}")).or(who.clone().filter(|w| w.ok().is_none()));
    let solo = rank.as_ref().and_then(|g| g.ok()).map(|v| &v["RANKED_SOLO_5x5"]);
    let says = match (&rank, solo.and_then(rank_text)) {
        (_, Some(t)) => t.replace(", ", " · "),
        (Some(Got::Ready(_)), None) => "Unranked".into(),
        (Some(Got::Loading), None) => "Loading".into(),
        _ if r.bot => "Bot".into(),
        _ => "Rank unknown".into(),
    };
    let tier = solo.and_then(|s| s["tier"].as_str()).unwrap_or("");
    let ink = tier_color(tier);
    let crest = Rect::from_center_size(pos2(mid, y(108.0)), Vec2::splat(76.0));
    glow(&p, Rect::from_center_size(crest.center(), Vec2::splat(24.0)), 12.0, ink.gamma_multiply(0.35), 40);
    if !emblem(ui, tier, crest) {
        p.circle(crest.center(), 22.0, pal::raised(), Stroke::new(1.5, pal::line()));
        p.text(crest.center(), Align2::CENTER_CENTER, ic::USER, icons(18.0), pal::muted());
    }
    fit(ui, pos2(mid, y(150.0)), Align2::CENTER_TOP, c.width(), r.name.split('#').next().unwrap_or(""), title(16.0), if r.me { pal::accent() } else { pal::ink() });
    fit(ui, pos2(mid, y(171.0)), Align2::CENTER_TOP, c.width(), &look.champ_name(r.champ), body(SMALL), pal::muted());
    fit(ui, pos2(mid, y(191.0)), Align2::CENTER_TOP, c.width(), &says, strong(LARGE), ink);
    if let Some(g) = ask(format!("champMatches/by-puuid/{region}/{puuid}/{}/420", r.champ)).as_ref().and_then(|g| g.ok()) {
        let (n, wr) = (u(&g["games"]), f(&g["winRate"]));
        let (big, small) = if n == 0 { (String::new(), "First ranked game on this".to_string()) } else { (format!("{wr:.0}% "), format!("in {n} game{}", if n == 1 { "" } else { "s" })) };
        let (big, small) = (p.layout_no_wrap(big, strong(SMALL), rate_color(wr)), p.layout_no_wrap(small, body(SMALL), pal::muted()));
        let x = mid - (big.size().x + small.size().x) / 2.0;
        let after = x + big.size().x;
        p.galley(pos2(x, y(211.0)), big, pal::ink());
        p.galley(pos2(after, y(211.0)), small, pal::muted());
    }

    let small = |x: f32, y: f32, size: f32| Rect::from_min_size(pos2(x, y - size / 2.0), Vec2::splat(size));
    p.hline(c.x_range(), y(234.0), Stroke::new(1.0, pal::line()));
    let row = y(254.0);
    if r.keystone > 0 {
        // Beside the score in the match, in the middle before it.
        let x = if live { c.left() } else { mid - 43.0 };
        look.pic_at(ui, small(x, row, 30.0), &look.net.rune_url(r.keystone), 0.0);
        let spells = look.net.table("spells");
        for (i, s) in r.spells.iter().enumerate() {
            let file = spells.ok().and_then(|t| t[s.to_string()]["image"].as_str()).unwrap_or("").to_string();
            look.pic_at(ui, small(x + 35.0 + i as f32 * 27.0, row, 24.0), &look.net.spell_url(&file), 6.0);
        }
    }
    if !live {
        return;
    }
    let [k, d, a, cs] = r.score;
    let (x, at) = if r.keystone > 0 { (c.right(), Align2::RIGHT_CENTER) } else { (mid, Align2::CENTER_CENTER) };
    p.text(pos2(x, row), at, format!("{k} / {d} / {a}"), title(17.0), pal::ink());
    for (at, side, what, n) in [(c.left(), Align2::LEFT_CENTER, "KP", format!("{:.0}%", 100.0 * (k + a) as f32 / kills.max(1) as f32)), (mid, Align2::CENTER_CENTER, "CS", cs.to_string()),
        (c.right(), Align2::RIGHT_CENTER, "Vision", format!("{:.0}", r.vision))] {
        let words = p.layout_no_wrap(format!("{what} "), body(SMALL), pal::muted());
        let number = p.layout_no_wrap(n, strong(SMALL), pal::ink());
        let r = side.anchor_size(pos2(at, y(281.0)), vec2(words.size().x + number.size().x, words.size().y));
        let x = r.left() + words.size().x;
        p.galley(r.min, words, pal::muted());
        p.galley(pos2(x, r.top()), number, pal::ink());
    }
    let size = ((c.width() - 5.0 * 4.0) / 6.0).floor();
    for i in 0..6 {
        let at = small(c.left() + i as f32 * (size + 4.0), c.bottom() - size / 2.0, size);
        match r.items.get(i) {
            Some(id) => look.pic_at(ui, at, &look.net.item_url(*id), 6.0),
            None => drop(p.rect_filled(at, 4.0, mix(fill, pal::raised(), 0.7))),
        }
    }
}

/// What kind of damage to buy resistances against, at the right end of the team's name.
fn damage(ui: &Ui, look: &Look, head: Rect, team: &[u32]) {
    let t = look.net.table("champions");
    let sum = |k: &str| team.iter().map(|c| t.ok().map_or(0.0, |t| f(&t[c.to_string()]["attacks"][k]))).sum::<f32>();
    let (ad, ap, tr) = (sum("attack_damage"), sum("ability_power"), sum("true_damage"));
    let total = ad + ap + tr;
    if total <= 0.0 {
        return;
    }
    let b = Rect::from_min_size(pos2(head.right() - 160.0, head.center().y - 2.0), vec2(160.0, 4.0));
    bar(ui.painter(), b, 1.0, pal::win());
    bar(&ui.painter().with_clip_rect(b.with_max_x(b.left() + b.width() * ad / total)), b, 1.0, pal::accent());
    ui.painter().text(b.left_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER,
        format!("Damage: {:.0}% physical, {:.0}% magic", 100.0 * ad / total, 100.0 * ap / total), body(SMALL), pal::muted());
}
