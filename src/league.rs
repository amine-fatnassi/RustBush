//! Everything local: the League client's API, the in-game API, the game process, and pushing builds.
use serde_json::{json, Map, Value};
use std::{fs, path::{Path, PathBuf}, sync::OnceLock, time::Duration};
use windows::Win32::{Foundation::*, System::{Diagnostics::ToolHelp::*, Threading::*}, UI::WindowsAndMessaging::*};

#[derive(Clone, PartialEq, Debug)]
pub struct Client {
    pub port: u16,
    pub password: String,
    pub dir: PathBuf,
}

pub fn data_dir() -> PathBuf {
    let d = std::env::var_os("RUSTBUSH_DATA").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(&std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("RustBush"));
    let _ = fs::create_dir_all(&d);
    d
}

/// Running against tools/mock-league.js: nothing seen there may ever be uploaded.
pub fn mock() -> bool {
    std::env::var_os("RUSTBUSH_LEAGUE_DIR").is_some()
}

/// Riot's local servers use self-signed certificates. This agent only ever talks to 127.0.0.1.
fn local() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).disable_verification(true).build();
        ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(5))).build().into()
    })
}

pub fn request(agent: &ureq::Agent, method: &str, url: &str, auth: Option<&str>, body: Option<&Value>) -> Result<(u16, String), String> {
    request_within(agent, agent.config().timeouts().global, method, url, auth, body)
}

fn request_within(agent: &ureq::Agent, wait: Option<Duration>, method: &str, url: &str, auth: Option<&str>, body: Option<&Value>) -> Result<(u16, String), String> {
    let mut b = ureq::http::Request::builder().method(method).uri(url);
    if let Some(a) = auth {
        b = b.header("Authorization", a);
    }
    let r = match body {
        Some(v) => {
            let r = b.header("Content-Type", "application/json").body(v.to_string()).map_err(|e| e.to_string())?;
            agent.run(agent.configure_request(r).timeout_global(wait).build())
        }
        None => {
            let r = b.body(()).map_err(|e| e.to_string())?;
            agent.run(agent.configure_request(r).timeout_global(wait).build())
        }
    };
    let mut r = r.map_err(|e| e.to_string())?;
    let text = r.body_mut().with_config().limit(32 << 20).read_to_string().map_err(|e| e.to_string())?;
    Ok((r.status().as_u16(), text))
}

fn basic(password: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("Basic ");
    for c in format!("riot:{password}").as_bytes().chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

impl Client {
    pub fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        self.call_within(5000, method, path, body)
    }
    fn call_within(&self, ms: u64, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let url = format!("https://127.0.0.1:{}{path}", self.port);
        let (status, text) = request_within(local(), Some(Duration::from_millis(ms)), method, &url, Some(&basic(&self.password)), body)
            .map_err(|e| if e.contains("timeout") { NO_ANSWER.to_string() } else { e })?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(v);
        }
        Err(v["message"].as_str().filter(|m| !m.is_empty()).map_or(format!("League answered {status}"), String::from))
    }
    pub fn get(&self, path: &str) -> Option<Value> {
        self.call("GET", path, None).ok()
    }
    /// League saves rune pages through its settings service, which sometimes freezes soon after the client starts.
    /// From then on a rune page sent to it never gets an answer, and takes League's own rune editor down with it.
    pub fn frozen(&self) -> bool {
        self.call_within(2500, "GET", "/lol-settings/v2/account/PerksPreferences/page-settings", None).is_err_and(|e| e == NO_ANSWER)
    }
    pub fn phase(&self) -> Option<String> {
        self.get("/lol-gameflow/v1/gameflow-phase")?.as_str().map(String::from)
    }
}

const NO_ANSWER: &str = "League didn't answer in time";
/// What to say while `Client::frozen`.
pub const FROZEN: &str = "League has frozen and can't save rune pages. Restart the League client to fix it";

/// League's install folder, from the Riot Client's own list of installs.
pub fn league_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("RUSTBUSH_LEAGUE_DIR") {
        return Some(d.into());
    }
    let base = std::env::var("ProgramData").ok()?;
    let v: Value = serde_json::from_str(&fs::read_to_string(Path::new(&base).join("Riot Games\\RiotClientInstalls.json")).ok()?).ok()?;
    v["associated_client"].as_object()?.keys()
        .map(|k| PathBuf::from(k.trim_end_matches('/').replace('/', "\\")))
        .find(|p| p.join("LeagueClient.exe").exists())
}

/// The running client, if any. A crash leaves its lockfile behind, so its process is checked too.
pub fn find_client() -> Option<Client> {
    let dir = league_dir()?;
    let text = fs::read_to_string(dir.join("lockfile")).ok()?;
    let p: Vec<_> = text.trim().split(':').collect(); // name:pid:port:password:protocol
    if p.len() != 5 || !(mock() || alive(p[1].parse().ok()?)) {
        return None;
    }
    Some(Client { port: p[2].parse().ok()?, password: p[3].into(), dir })
}

fn alive(pid: u32) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0;
        let ok = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(h);
        ok
    }
}

/// Riot's in-game API: only answers once the match has loaded.
pub fn live() -> Option<Value> {
    let (status, text) = request(local(), "GET", "https://127.0.0.1:2999/liveclientdata/allgamedata", None, None).ok()?;
    (status == 200).then(|| serde_json::from_str(&text).ok())?
}

pub fn find_game() -> Option<u32> {
    let name = std::env::var("RUSTBUSH_GAME_EXE").unwrap_or("League of Legends.exe".into());
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more && found.is_none() {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(&name) {
                found = Some(e.th32ProcessID);
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// The window in front with its screen rectangle, if it belongs to this process.
pub fn in_front(pid: u32) -> Option<RECT> {
    unsafe {
        let h = GetForegroundWindow();
        let (mut of, mut r) = (0, RECT::default());
        GetWindowThreadProcessId(h, Some(&mut of));
        (of == pid && GetWindowRect(h, &mut r).is_ok()).then_some(r)
    }
}

/// ARAM and its variants, Mayhem (Riot calls it KIWI) among them, by Riot's map number and mode.
pub fn is_aram(map: &Value, mode: &Value) -> bool {
    *map == 12 || mode.as_str().is_some_and(|m| m == "ARAM" || m.starts_with("KIWI"))
}

pub fn role(s: &str) -> &'static str {
    match s.to_ascii_uppercase().as_str() {
        "TOP" => "TOP",
        "JUNGLE" => "JUNGLE",
        "MIDDLE" | "MID" => "MIDDLE",
        "BOTTOM" | "ADC" => "BOTTOM",
        "SUPPORT" | "UTILITY" => "SUPPORT",
        _ => "",
    }
}

// ---- Builds -------------------------------------------------------------------

/// A playstyle: runes, spells, items and skill order. Yours and FaceCheck's share one format.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Build {
    pub title: String,
    pub desc: String,
    pub map: u32,
    pub roles: Vec<String>,
    pub spells: Vec<u32>,
    pub start: Vec<(u32, u32)>,
    pub items: Vec<u32>,
    pub primary: Vec<u32>,   // style, keystone, three runes
    pub secondary: Vec<u32>, // style, two runes
    pub shards: Vec<u32>,
    pub skills: String, // "QEWQ…" by level
    pub order: String,
    pub wr: f32,
    pub pr: f32,
    pub games: u32,
    pub custom: bool,
}

/// Items League lets you own only one of: armour penetration, magic penetration, Spellblade, Hydra, Lifeline, Manaflow.
const ONE_OF: [&[u32]; 6] = [&[3033, 3036, 6694, 3071, 3302], &[3135, 3137, 3302], &[3078, 3100, 6662, 2510], &[3074, 3748, 6698, 6631],
    &[3156, 3053, 6673], &[3003, 3004, 3119]];

/// Tear items turn into another item once full: the one you buy.
pub fn bought(id: u32) -> u32 {
    match id { 3040 => 3003, 3042 => 3004, 3121 => 3119, _ => id }
}

fn num(v: &Value) -> Option<u32> {
    v.as_u64().map(|n| n as u32).or_else(|| v.as_str()?.parse().ok())
}
/// FaceCheck sends lists either as arrays or as objects keyed "0", "1"…
fn nums(v: &Value) -> Vec<u32> {
    match v {
        Value::Array(a) => a.iter().filter_map(num).collect(),
        Value::Object(o) => o.values().filter_map(num).collect(),
        _ => vec![],
    }
}

impl Build {
    pub fn parse(v: &Value) -> Self {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let trinket = |id: &u32| ![3340, 3363, 3364].contains(id);
        Self {
            title: s("title"),
            desc: s("description"),
            map: num(&v["mapId"]).unwrap_or(11),
            roles: v["roles"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).map(|r| role(r).to_string()).filter(|r| !r.is_empty()).collect(),
            spells: nums(&v["spells"]),
            start: v["startingBuild"].as_object().into_iter().flatten().filter_map(|(k, n)| Some((k.parse().ok()?, num(n)?))).filter(|i| trinket(&i.0)).collect(),
            items: nums(&v["recommendBuild"]).into_iter().filter(trinket).collect(),
            primary: nums(&v["runesPrimary"]),
            secondary: nums(&v["runesSecondary"]),
            shards: nums(&v["statsShards"]),
            skills: (1..=18).filter_map(|l| v["skillOrder"][l.to_string()].as_str()).collect(),
            order: s("qweOrder"),
            wr: v["wr"].as_f64().unwrap_or(0.0) as f32,
            pr: v["pr"].as_f64().unwrap_or(0.0) as f32,
            games: num(&v["totalMatches"]).unwrap_or(0),
            custom: v["custom"] == true,
        }
    }

    /// The most played ARAM build in OP.GG's statistics.
    pub fn parse_aram(v: &Value) -> Option<Self> {
        let d = &v["data"];
        let page = &d["runes"][0];
        let of = |style: &Value, runes: &Value| num(style).into_iter().chain(nums(runes)).collect::<Vec<_>>();
        // Boots and the most built three, then what else is built with at least two of those.
        // A Tear is on the way to one of them, not a purchase to keep.
        let cores: Vec<Vec<u32>> = d["core_items"].as_array()?.iter().map(|c| nums(&c["ids"]).into_iter().filter(|i| *i != 3070).map(bought).collect()).collect();
        let core = cores.first()?;
        let mut items: Vec<u32> = nums(&d["boots"][0]["ids"]).into_iter().chain(core.iter().copied()).collect();
        let alike = cores.iter().filter(|c| c.iter().filter(|i| core.contains(i)).count() >= 2).flatten();
        let popular: Vec<u32> = d["last_items"].as_array().into_iter().flatten().flat_map(|i| nums(&i["ids"])).map(bought).collect();
        // The popular ones last, and only those that show up in someone's three: the list has components in it too.
        for i in alike.chain(popular.iter().filter(|i| cores.iter().any(|c| c.contains(i)))) {
            if items.len() < 6 && !items.contains(i) && !items.iter().any(|o| ONE_OF.iter().any(|g| g.contains(i) && g.contains(o))) {
                items.push(*i);
            }
        }
        let mut start: Vec<(u32, u32)> = vec![];
        for i in nums(&d["starter_items"][0]["ids"]) {
            match start.iter_mut().find(|s| s.0 == i) {
                Some(s) => s.1 += 1,
                None => start.push((i, 1)),
            }
        }
        let max = &d["skill_masteries"][0];
        let mut skills: String = max["builds"][0]["order"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
        // They stop at level 15; the points left over are the only ones that still fit.
        // Udyr's R is a skill like the others: he goes on in the order he maxes them.
        let order: Vec<&str> = max["ids"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
        let left: Vec<(&str, usize)> = if order.contains(&"R") { order.iter().map(|s| (*s, 6)).collect() } else { vec![("R", 3), ("Q", 5), ("W", 5), ("E", 5)] };
        while (15..18).contains(&skills.len()) {
            let Some(next) = left.iter().find(|(s, n)| skills.matches(*s).count() < *n) else { break };
            skills.push_str(next.0);
        }
        let played = page["play"].as_f64().unwrap_or(0.0);
        let b = Self {
            title: "Most played".into(), desc: "The most played runes and items".into(), map: 12, spells: nums(&d["summoner_spells"][0]["ids"]), start, items,
            primary: of(&page["primary_page_id"], &page["primary_rune_ids"]), secondary: of(&page["secondary_page_id"], &page["secondary_rune_ids"]),
            shards: nums(&page["stat_mod_ids"]), skills, order: order.join(","),
            wr: (100.0 * page["win"].as_f64().unwrap_or(0.0) / played.max(1.0)) as f32, pr: (100.0 * page["pick_rate"].as_f64().unwrap_or(0.0)) as f32,
            games: played as u32, ..Default::default()
        };
        b.complete_runes().then_some(b)
    }

    pub fn to_json(&self) -> Value {
        let start: Map<_, _> = self.start.iter().map(|(i, n)| (i.to_string(), json!(n))).collect();
        let skills: Map<_, _> = self.skills.chars().enumerate().map(|(i, c)| ((i + 1).to_string(), json!(c.to_string()))).collect();
        json!({"title": self.title, "description": self.desc, "mapId": self.map, "roles": self.roles, "spells": self.spells,
               "startingBuild": start, "recommendBuild": self.items, "runesPrimary": self.primary, "runesSecondary": self.secondary,
               "statsShards": self.shards, "skillOrder": skills, "qweOrder": self.order, "custom": self.custom})
    }

    pub fn complete_runes(&self) -> bool {
        self.primary.len() == 5 && self.secondary.len() == 3 && self.shards.len() == 3
    }

    fn rune_page(&self, champion: &str) -> Value {
        let perks: Vec<_> = self.primary[1..].iter().chain(&self.secondary[1..]).chain(&self.shards).collect();
        json!({"name": format!("{PAGE}{champion} {}", self.title), "current": true, "primaryStyleId": self.primary[0],
               "subStyleId": self.secondary[0], "selectedPerkIds": perks})
    }

    fn item_set(&self, champion_id: u32, champion: &str) -> Value {
        let block = |title: &str, items: Vec<(u32, u32)>| {
            json!({"type": title, "items": items.iter().map(|(i, n)| json!({"id": i.to_string(), "count": n})).collect::<Vec<_>>()})
        };
        let one = |v: &[u32]| v.iter().map(|i| (*i, 1)).collect::<Vec<_>>();
        json!({"title": format!("{PAGE}{champion} {}", self.title), "type": "custom", "map": "any", "mode": "any", "sortrank": 99999,
               "associatedChampions": [champion_id], "associatedMaps": [], "isGlobalForChampions": false, "isGlobalForMaps": true,
               "preferredItemSlots": [], "blocks": [
                   block("Start", self.start.clone()), block("Build", one(&self.items)),
                   block("Wards and elixirs", one(&[2055, 3340, 3363, 3364, 2138, 2139, 2140]))]})
    }
}

/// Marks the rune page and item sets this app owns.
pub const PAGE: &str = "RB: ";
fn ours(name: &str) -> bool {
    name.starts_with(PAGE)
}

#[derive(Debug, PartialEq)]
enum Target {
    Own(i64),
    New,
    Borrow(i64),
}

/// Our own page, else a free slot, else the page in use. The same order as FaceCheck, and like it, no questions.
fn target(pages: &[Value], owned: usize) -> Option<Target> {
    let mine: Vec<&Value> = pages.iter().filter(|p| p["isDeletable"] == true && p["id"].is_i64()).collect();
    let id = |p: &&Value| p["id"].as_i64().unwrap();
    if let Some(p) = mine.iter().find(|p| ours(p["name"].as_str().unwrap_or(""))) {
        return Some(Target::Own(id(p)));
    }
    if mine.len() < owned {
        return Some(Target::New);
    }
    mine.iter().find(|p| p["current"] == true).or(mine.first()).map(|p| Target::Borrow(id(p)))
}

fn borrowed() -> PathBuf {
    data_dir().join("borrowed-page.json")
}
fn note_borrowed(page: &Value, played: bool) -> Result<(), String> {
    fs::write(borrowed(), json!({"page": page, "played": played}).to_string()).map_err(|e| format!("Couldn't keep a copy of your page: {e}"))
}

/// Returns the name of the player's page if theirs had to be borrowed. It's kept on disk until `give_back`.
pub fn push_runes(c: &Client, b: &Build, champion: &str, drafting: bool) -> Result<Option<String>, String> {
    if !b.complete_runes() {
        return Err("This playstyle's rune page is incomplete".into());
    }
    if c.frozen() {
        return Err(FROZEN.into());
    }
    let page = b.rune_page(champion);
    // League passes the page on to Riot's server before it answers, and gives that five seconds.
    let send = |method: &str, path: &str| c.call_within(10_000, method, path, Some(&page));
    let pages = c.call("GET", "/lol-perks/v1/pages", None)?;
    let pages = pages.as_array().map(Vec::as_slice).unwrap_or_default();
    let owned = c.call("GET", "/lol-perks/v1/inventory", None)?["ownedPageCount"].as_u64().unwrap_or(0) as usize;
    let mut name = None;
    match target(pages, owned).ok_or("League has no rune page to use")? {
        Target::New => drop(send("POST", "/lol-perks/v1/pages")?),
        Target::Own(id) => {
            send("PUT", &format!("/lol-perks/v1/pages/{id}"))?;
        }
        Target::Borrow(id) => {
            let theirs = pages.iter().find(|p| p["id"] == id).unwrap();
            // The copy first: if it can't be kept, the page isn't touched.
            note_borrowed(theirs, drafting)?;
            send("PUT", &format!("/lol-perks/v1/pages/{id}"))?;
            name = Some(theirs["name"].as_str().unwrap_or("your page").to_string());
        }
    }
    Ok(name)
}

/// Called as the client moves between phases: once the match (or the draft) is over, the player's page goes back.
pub fn give_back(c: &Client, phase: &str) {
    let Some(v) = fs::read_to_string(borrowed()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    let page = &v["page"];
    match phase {
        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect" | "WaitForStats" => {
            if v["played"] != true {
                let _ = note_borrowed(page, true);
            }
            return;
        }
        "" => return, // the client is closing or busy
        _ if v["played"] != true => return, // pushed outside a draft, for the next match
        _ => {}
    }
    if c.frozen() {
        return; // tried again on the next round
    }
    let Ok(pages) = c.call("GET", "/lol-perks/v1/pages", None) else { return };
    let still = pages.as_array().into_iter().flatten().find(|p| p["id"] == page["id"]).is_some_and(|p| ours(p["name"].as_str().unwrap_or("")));
    let back = json!({"name": page["name"], "primaryStyleId": page["primaryStyleId"], "subStyleId": page["subStyleId"],
                      "selectedPerkIds": page["selectedPerkIds"], "current": page["current"]});
    // If the page was renamed or deleted since, it's the player's again and stays as it is.
    if !still || c.call("PUT", &format!("/lol-perks/v1/pages/{}", page["id"]), Some(&back)).is_ok() {
        let _ = fs::remove_file(borrowed());
    }
}

/// Which draft was already pushed on lock-in. On disk, so closing or opening a window mid-draft never pushes over a later choice.
fn auto_pushed() -> PathBuf {
    data_dir().join("auto-pushed.txt")
}
pub fn was_auto_pushed(draft: &str) -> bool {
    fs::read_to_string(auto_pushed()).is_ok_and(|t| t == draft)
}
pub fn set_auto_pushed(draft: &str) {
    let _ = fs::write(auto_pushed(), draft);
}
/// The draft is over: the next one starts fresh.
pub fn draft_over() {
    let _ = fs::remove_file(auto_pushed());
}

/// The build in play, for the in-game overlay.
pub fn remember(champ: u32, b: &Build) {
    let _ = fs::write(data_dir().join("last-build.json"), json!({"champ": champ, "build": b.to_json()}).to_string());
}
pub fn remembered(champ: u32, aram: bool) -> Option<Build> {
    let v: Value = serde_json::from_str(&fs::read_to_string(data_dir().join("last-build.json")).ok()?).ok()?;
    (v["champ"] == champ).then(|| Build::parse(&v["build"])).filter(|b| (b.map == 12) == aram) // not one from an earlier match on the other map
}

pub fn push_items(c: &Client, b: &Build, champion_id: u32, key: &str, champion: &str) -> Result<(), String> {
    if b.items.is_empty() {
        return Err("This playstyle has no items".into());
    }
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Unknown champion".into());
    }
    let dir = c.dir.join("Config\\Champions").join(key).join("Recommended");
    fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create the item set folder: {e}"))?;
    fs::write(dir.join("RustBush.json"), b.item_set(champion_id, champion).to_string()).map_err(|e| format!("Couldn't save the item set: {e}"))
}

pub fn push_spells(c: &Client, b: &Build, flash_on_d: bool) -> Result<(), String> {
    let [mut d, mut f] = b.spells[..] else { return Err("This playstyle has no spells".into()) };
    if (f == 4 && flash_on_d) || (d == 4 && !flash_on_d) {
        std::mem::swap(&mut d, &mut f);
    }
    c.call("PATCH", "/lol-champ-select/v1/session/my-selection", Some(&json!({"spell1Id": d, "spell2Id": f}))).map(|_| ())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> Value {
        json!({"mapId": "11", "roles": ["Bottom"], "title": "True damage attacks", "description": "Extended Fighting", "spells": ["4", "14"],
               "startingBuild": {"1055": 1, "2003": 1, "3340": 1}, "recommendBuild": ["6672", "3008", "3340"],
               "runesPrimary": ["8000", "8010", "9111", "9104", "8014"], "runesSecondary": ["8100", "8105", "8143"],
               "skillOrder": {"1": "Q", "2": "E", "3": "W"}, "qweOrder": "Q,E,W", "wr": 50.9, "pr": 44.6, "totalMatches": 8398,
               "statsShards": ["5008", "5008", "5001"]})
    }

    #[test]
    fn rune_page_has_nine_perks_without_the_style_ids() {
        let page = Build::parse(&sample()).rune_page("Katarina");
        assert_eq!(page["selectedPerkIds"], json!([8010, 9111, 9104, 8014, 8105, 8143, 5008, 5008, 5001]));
        assert_eq!((page["primaryStyleId"].as_u64(), page["subStyleId"].as_u64()), (Some(8000), Some(8100)));
    }

    #[test]
    fn pushing_never_needs_to_ask() {
        let p = |id: i64, name: &str, current: bool, mine: bool| json!({"id": id, "name": name, "current": current, "isDeletable": mine});
        let (a, b, preset) = (p(1, "Mine", false, true), p(2, "Also mine", true, true), p(50, "Preset", true, false));
        assert_eq!(target(&[a.clone(), p(3, "RB: Zed", false, true)], 2), Some(Target::Own(3)));
        assert_eq!(target(&[a.clone(), preset.clone()], 2), Some(Target::New));
        assert_eq!(target(&[a.clone(), b], 2), Some(Target::Borrow(2)));
        assert_eq!(target(&[preset, a.clone(), p(4, "Third", false, true)], 2), Some(Target::Borrow(1)));
        assert_eq!(target(&[], 0), None);
    }

    #[test]
    fn aram_builds_are_whole_and_can_be_pushed() {
        // Jinx, cut down: 1038 is a component, and 3036 and 3033 can't be owned together.
        let v = json!({"data": {"summoner_spells": [{"ids": [4, 6]}], "boots": [{"ids": [3006]}],
            "core_items": [{"ids": [3032, 3085, 3031]}, {"ids": [3032, 3085, 3036]}, {"ids": [3032, 3085, 3033]}, {"ids": [6676, 3072, 3094]}],
            "last_items": [{"ids": [3085]}, {"ids": [1038]}, {"ids": [6676]}], "starter_items": [{"ids": [1038, 2003, 2003]}],
            "runes": [{"primary_page_id": 8000, "primary_rune_ids": [8008, 8009, 9103, 8014], "secondary_page_id": 8100, "secondary_rune_ids": [8135, 8139],
                       "stat_mod_ids": [5005, 5008, 5001], "play": 200, "win": 101, "pick_rate": 0.6}],
            "skill_masteries": [{"ids": ["Q", "W", "E"], "builds": [{"order": ["Q", "W", "E", "Q", "Q", "R", "Q", "W", "Q", "W", "R", "W", "W", "E", "E"]}]}]}});
        let b = Build::parse_aram(&v).unwrap();
        assert_eq!((b.map, &b.items[..], &b.start[..]), (12, &[3006, 3032, 3085, 3031, 3036, 6676][..], &[(1038, 1), (2003, 2)][..]));
        assert_eq!((b.skills.as_str(), b.order.as_str(), b.wr, b.games), ("QWEQQRQWQWRWWEEREE", "Q,W,E", 50.5, 200));
        assert_eq!(b.rune_page("Jinx")["selectedPerkIds"].as_array().unwrap().len(), 9);
        assert_eq!(Build::parse(&b.to_json()).map, 12, "the overlay reads it back from disk");
        assert!(Build::parse_aram(&json!({"data": {"core_items": []}})).is_none());
        // Ryze and Udyr.
        let mut tear = v.clone();
        tear["data"]["core_items"] = json!([{"ids": [3070, 6657, 3040, 2522]}]);
        tear["data"]["skill_masteries"] = json!([{"ids": ["R", "W", "E", "Q"], "builds": [{"order": ["W", "E", "R", "R", "R", "W", "R", "W", "R", "W", "R", "W", "W", "E", "E"]}]}]);
        let b = Build::parse_aram(&tear).unwrap();
        assert_eq!((&b.items[..], &b.skills[15..]), (&[3006, 6657, 3003, 2522][..], "EEE"));
    }

    #[test]
    fn aram_is_told_from_the_rift() {
        assert!(is_aram(&json!(12), &json!("KIWI")) && is_aram(&json!(12), &json!("ARAM")) && is_aram(&Value::Null, &json!("KIWI_JADE")));
        assert!(!is_aram(&json!(11), &json!("CLASSIC")) && !is_aram(&json!(30), &json!("CHERRY")));
    }

    #[test]
    fn builds_survive_saving() {
        let b = Build::parse(&sample());
        assert_eq!((b.roles[0].as_str(), b.items.len(), b.skills.as_str()), ("BOTTOM", 2, "QEW"));
        let again = Build::parse(&b.to_json());
        assert_eq!((again.primary, again.start, again.skills, again.roles), (b.primary, b.start, b.skills, b.roles));
    }

    #[test]
    fn basic_auth_matches_reference_values() {
        assert_eq!(basic("abc"), "Basic cmlvdDphYmM=");
        assert_eq!(basic("abcd"), "Basic cmlvdDphYmNk");
        assert_eq!(basic("ab"), "Basic cmlvdDphYg==");
    }
}
