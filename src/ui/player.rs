//! The ten players of a match, from the spectator data and/or Riot's in-game API.
use super::common::*;
use crate::{league::role, net::Net, theme::*};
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
    pub score: [i64; 4], // kills, deaths, assists, cs
    pub level: i64,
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

pub fn rows(look: &Look, info: Option<&Value>, live: Option<&Value>) -> Vec<Row> {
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
        r.level = p["level"].as_i64().unwrap_or(0);
        r.items = p["items"].as_array().into_iter().flatten().map(|i| u(&i["itemID"])).filter(|i| ![3340, 3363, 3364].contains(i)).collect();
        r.me = me.as_ref().is_some_and(|m| p["riotId"] == *m);
    }
    out.sort_by_key(|r| (r.red, ROLES.iter().position(|x| x.0 == r.role).unwrap_or(9)));
    out
}

/// The board both the loading screen and the overlay show.
pub fn table(ui: &mut Ui, look: &Look, region: &str, rows: &[Row], live: bool) {
    let w = ui.available_width();
    let heads: &[(&str, f32)] = if live {
        &[("Rank", 230.0), ("On this champion", 370.0), ("Runes", 510.0), ("KDA", 630.0), ("KP", 730.0), ("CS", 805.0), ("Vision", 855.0), ("Items", 915.0)]
    } else {
        &[("Rank", 300.0), ("On this champion", 490.0), ("Runes and spells", 700.0)]
    };
    let spells = look.net.table("spells");
    for red in [false, true] {
        let team: Vec<_> = rows.iter().filter(|r| r.red == red).collect();
        let side = if red { pal::loss() } else { pal::win() };
        let kills: i64 = team.iter().map(|r| r.score[0]).sum();
        let (head, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(Rect::from_min_size(pos2(head.left(), head.center().y - 8.0), vec2(3.0, 14.0)), 1.5, side);
        let name = if red { "Red side" } else { "Blue side" };
        p.text(head.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, if live { format!("{name}, {kills} kills") } else { name.into() }, strong(LARGE), side);
        for (h, x) in heads {
            p.text(pos2(head.left() + x, head.center().y), Align2::LEFT_CENTER, h, body(SMALL), pal::muted());
        }
        for r in team {
            let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            if r.me {
                p.rect_filled(rect, ROUND, mix(pal::bg(), pal::accent(), 0.13));
            } else {
                p.hline(rect.x_range(), rect.bottom() + 0.5, Stroke::new(1.0, pal::hair()));
            }
            let at = |i: usize| pos2(rect.left() + heads[i].1, rect.center().y);
            let small = |x: Pos2, i: usize, size: f32| Rect::from_min_size(x + vec2(i as f32 * (size + 4.0), -size / 2.0), Vec2::splat(size));
            look.pic_at(ui, Rect::from_min_size(rect.min + vec2(5.0, 4.0), Vec2::splat(32.0)), &look.champ_url(r.champ), 8.0);
            if r.level > 0 {
                let b = Rect::from_min_size(rect.min + vec2(24.0, 23.0), vec2(18.0, 15.0));
                p.rect_filled(b, 5.0, pal::deep());
                p.text(b.center(), Align2::CENTER_CENTER, r.level.to_string(), strong(11.0), pal::ink());
            }
            let clip = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(at(0).x - 8.0, rect.max.y)));
            clip.text(rect.min + vec2(50.0, 4.0), Align2::LEFT_TOP, r.name.split('#').next().unwrap_or(""), strong(BODY), if r.me { pal::accent() } else { pal::ink() });
            clip.text(rect.min + vec2(50.0, 21.0), Align2::LEFT_TOP, format!("{}  {}", role_name(&r.role), look.champ_name(r.champ)), body(SMALL), pal::muted());
            if !r.puuid.is_empty() {
                let rank = look.net.url(Net::region_url(region, &format!("rank/by-puuid/{region}/{}", r.puuid)));
                let rank = rank.ok().map(|v| rank_text(&v["RANKED_SOLO_5x5"]).unwrap_or("Unranked".into())).unwrap_or_default();
                p.text(at(0), Align2::LEFT_CENTER, rank, body(BODY), pal::ink());
                let g = look.net.url(Net::region_url(region, &format!("champMatches/by-puuid/{region}/{}/{}/420", r.puuid, r.champ)));
                if let Some(g) = g.ok() {
                    let (n, wr) = (u(&g["games"]), f(&g["winRate"]));
                    if n == 0 {
                        p.text(at(1), Align2::LEFT_CENTER, "First ranked game", body(SMALL), pal::muted());
                    } else {
                        let used = p.text(at(1), Align2::LEFT_CENTER, format!("{wr:.0}%"), strong(BODY), rate_color(wr));
                        p.text(pos2(used.right() + 7.0, at(1).y), Align2::LEFT_CENTER, format!("{n} game{}", if n == 1 { "" } else { "s" }), body(SMALL), pal::muted());
                    }
                }
            }
            if r.keystone > 0 {
                look.pic_at(ui, small(at(2), 0, 28.0), &look.net.rune_url(r.keystone), 0.0);
                for (i, s) in r.spells.iter().enumerate() {
                    let file = spells.ok().and_then(|t| t[s.to_string()]["image"].as_str()).unwrap_or("").to_string();
                    look.pic_at(ui, small(at(2) + vec2(36.0, 0.0), i, 24.0), &look.net.spell_url(&file), 6.0);
                }
            }
            if live {
                let [k, d, a, cs] = r.score;
                p.text(at(3), Align2::LEFT_CENTER, format!("{k} / {d} / {a}"), strong(BODY), pal::ink());
                p.text(at(4), Align2::LEFT_CENTER, format!("{:.0}%", 100.0 * (k + a) as f32 / kills.max(1) as f32), body(BODY), pal::ink());
                p.text(at(5), Align2::LEFT_CENTER, cs.to_string(), body(BODY), pal::ink());
                p.text(at(6), Align2::LEFT_CENTER, format!("{:.0}", r.vision), body(BODY), pal::ink());
                for (i, id) in r.items.iter().take(6).enumerate() {
                    look.pic_at(ui, small(at(7), i, 27.0), &look.net.item_url(*id), 6.0);
                }
            }
        }
        damage(ui, look, &rows.iter().filter(|r| r.red == red).map(|r| r.champ).collect::<Vec<_>>());
        ui.add_space(4.0);
    }
}

/// What kind of damage to buy resistances against.
fn damage(ui: &mut Ui, look: &Look, team: &[u32]) {
    let t = look.net.table("champions");
    let sum = |k: &str| team.iter().map(|c| t.ok().map_or(0.0, |t| f(&t[c.to_string()]["attacks"][k]))).sum::<f32>();
    let (ad, ap, tr) = (sum("attack_damage"), sum("ability_power"), sum("true_damage"));
    let total = ad + ap + tr;
    if total <= 0.0 {
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let g = ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER,
        format!("Damage: {:.0}% physical, {:.0}% magic", 100.0 * ad / total, 100.0 * ap / total), body(SMALL), pal::muted());
    let b = Rect::from_min_size(pos2(r.left() + 230.0_f32.max(g.right() - r.left() + 12.0), r.center().y - 2.0), vec2(220.0, 4.0));
    bar(ui.painter(), b, 1.0, pal::win());
    bar(&ui.painter().with_clip_rect(b.with_max_x(b.left() + b.width() * ad / total)), b, 1.0, pal::accent());
}
