//! FaceCheck's servers and Riot's picture CDN, fetched in the background and cached on disk.
//! Read-only: the one upload, `send_rank`, runs only when the user presses its button.
use crate::league::{data_dir, request};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

pub const STATIC: &str = "https://lol-static.convexapps.com";
/// OP.GG's ARAM statistics: FaceCheck has ARAM builds for only a few champions.
const ARAM: &str = "https://lol-api-champion.op.gg/api/global/champions/aram";
const CDN: &str = "https://cdn.convexapps.com/facecheck/images";
type Job = Box<dyn FnOnce(&Net) + Send>;

#[derive(Clone)]
pub enum Got {
    Loading,
    Ready(Arc<Value>),
    Failed(String),
}
impl Got {
    pub fn ok(&self) -> Option<&Arc<Value>> {
        match self {
            Got::Ready(v) => Some(v),
            _ => None,
        }
    }
}

enum Pic {
    Loading,
    Decoded(ColorImage),
    Ready(TextureHandle, u64),
    Missing,
}

pub struct Net {
    web: ureq::Agent,
    tx: mpsc::Sender<Job>,
    pic_tx: mpsc::Sender<Job>, // its own queue: a wall of icons must not hold up data
    slots: Mutex<HashMap<String, (Got, Instant)>>,
    pics: Mutex<HashMap<(String, u32, u32), Pic>>,
    status: OnceLock<Value>,
    pub ctx: Context,
}

/// Static tables and where each lives.
const TABLES: [(&str, &str); 18] = [
    ("champions", "/api/v3/champions"), ("playStyles", "/api/v1/playStyles"), ("runes", "/api/v2/runes"), ("runesTree", "/api/v2/runesTree"),
    ("item", "/api/v2/item"), ("spells", "/api/v1/spells"), ("matchups", "/api/v1/matchups"), ("champTiers", "/api/v1/champTiers"),
    ("champPositions", "/api/v1/champPositions"), ("champTips", "/api/v1/champTips"), ("counterTips", "/api/v1/counterTips"),
    ("champCombos", "/api/v1/champCombos"), ("champAbilities", "/api/v1/champAbilities"), ("champTags", "/api/v1/champTags"),
    ("patchNotes", "/api/v1/patchNotes"), ("trends", "/api/v1/trends"), ("realms", "/api/v1/realms"), ("regions", "/api/v1/regions"),
];

impl Net {
    pub fn new(ctx: Context) -> Arc<Self> {
        let ((tx, rx), (pic_tx, pic_rx)) = (mpsc::channel::<Job>(), mpsc::channel::<Job>());
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier).build(); // Windows' own certificate store
        let web = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false)
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) RustBush")
            .timeout_global(Some(Duration::from_secs(20))).build().into();
        let net = Arc::new(Self { web, tx, pic_tx, slots: Default::default(), pics: Default::default(), status: OnceLock::new(), ctx });
        let (rx, pic_rx) = (Arc::new(Mutex::new(rx)), Arc::new(Mutex::new(pic_rx)));
        for rx in [&rx, &rx, &rx, &rx, &pic_rx, &pic_rx, &pic_rx, &pic_rx] {
            let (net, rx) = (Arc::downgrade(&net), rx.clone());
            std::thread::Builder::new().stack_size(512 << 10).spawn(move || loop {
                let Ok(job) = rx.lock().unwrap().recv() else { return };
                let Some(net) = net.upgrade() else { return };
                job(&net);
                net.ctx.request_repaint();
            }).unwrap();
        }
        net
    }

    /// Run something in the background and repaint when it's done.
    pub fn run(&self, job: impl FnOnce(&Net) + Send + 'static) {
        let _ = self.tx.send(Box::new(job));
    }

    /// The value for `key`, starting `job` to produce it the first time it's asked for.
    pub fn get(&self, key: &str, job: impl FnOnce(&Net) -> Result<Value, String> + Send + 'static) -> Got {
        let mut slots = self.slots.lock().unwrap();
        if let Some((got, _)) = slots.get(key) {
            return got.clone();
        }
        slots.insert(key.into(), (Got::Loading, Instant::now()));
        drop(slots);
        let key = key.to_string();
        self.run(move |net| {
            let got = match job(net) {
                Ok(v) => Got::Ready(Arc::new(v)),
                Err(e) => Got::Failed(e),
            };
            net.slots.lock().unwrap().insert(key, (got, Instant::now()));
        });
        Got::Loading
    }

    /// Drop finished answers whose key starts with `prefix`, so they are asked for again.
    pub fn forget(&self, prefix: &str) {
        self.slots.lock().unwrap().retain(|k, v| !k.starts_with(prefix) || matches!(v.0, Got::Loading));
    }

    pub fn fetch(&self, url: &str) -> Result<Value, String> {
        let who = if url.starts_with(ARAM) { "OP.GG" } else { "FaceCheck" };
        let (status, text) = request(&self.web, "GET", url, None, None).map_err(|_| format!("Couldn't reach {who}'s server"))?;
        match status {
            200 => serde_json::from_str(&text).map_err(|_| format!("{who}'s server sent something unreadable")),
            404 => Err("Nothing found".into()),
            s => Err(format!("{who}'s server answered {s}")),
        }
    }

    pub fn url(&self, url: String) -> Got {
        let u = url.clone();
        self.get(&url, move |n| n.fetch(&u))
    }

    /// The same for something that matters right now: after a failure it's asked for again every ten seconds.
    pub fn insist(&self, url: String) -> Got {
        self.slots.lock().unwrap().retain(|k, (got, at)| *k != url || !matches!(got, Got::Failed(_)) || at.elapsed() < Duration::from_secs(10));
        self.url(url)
    }

    pub fn aram(&self, champ: u32) -> Got {
        self.insist(format!("{ARAM}/{champ}/none"))
    }

    /// Pick and ban suggestions are asked for with POST, but store nothing.
    pub fn suggest(&self, kind: &'static str, tier: &str, body: Value) -> Got {
        let url = format!("https://fc-csr.convexapps.com/{kind}?max_items=25&readable=false&pick_rate_offset=1&rank_tier={tier}");
        self.get(&format!("suggest/{kind}{tier}{body}"), move |n| {
            let (status, text) = request(&n.web, "POST", &url, None, Some(&body)).map_err(|_| "Couldn't reach FaceCheck's server".to_string())?;
            if status != 200 {
                return Err(format!("FaceCheck's server answered {status}"));
            }
            serde_json::from_str(&text).map_err(|e| e.to_string())
        })
    }

    fn status(&self) -> &Value {
        self.status.get_or_init(|| self.fetch(&format!("{STATIC}/api/v7/status")).unwrap_or(Value::Null))
    }

    fn load_table(&self, name: &str) -> Result<Value, String> {
        let path = TABLES.iter().find(|t| t.0 == name).ok_or("unknown table")?.1;
        let dir = data_dir().join("cache");
        let saved = || fs::read_dir(&dir).ok()?.flatten().map(|e| e.path())
            .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&format!("{name}."))));
        let read = |p: &std::path::Path| serde_json::from_str::<Value>(&fs::read_to_string(p).ok()?).ok();
        // Checked within the hour: use it as is, so opening the window doesn't wait for the network.
        let fresh = |p: &std::path::Path| fs::metadata(p).and_then(|m| m.modified()).ok()
            .is_some_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(3600)));
        if let Some(d) = saved().filter(|p| fresh(p)).and_then(|p| read(&p)) {
            return Ok(d);
        }
        let version = self.status()["staticVersions"][name].as_i64();
        let file = |v: &str| dir.join(format!("{name}.{v}.json"));
        match version {
            Some(v) => {
                let path = file(&v.to_string());
                if let Some(d) = read(&path) {
                    let _ = fs::File::options().append(true).open(&path).and_then(|f| f.set_modified(std::time::SystemTime::now()));
                    return Ok(d);
                }
            }
            // Offline: whatever was saved last is better than nothing.
            None => if let Some(d) = saved().and_then(|p| read(&p)) {
                return Ok(d);
            },
        }
        let d = match self.fetch(&format!("{STATIC}{path}")) {
            Ok(d) => d,
            Err(e) => return saved().and_then(|p| read(&p)).ok_or(e),
        };
        let _ = fs::create_dir_all(&dir);
        while let Some(old) = saved() {
            if fs::remove_file(old).is_err() {
                break;
            }
        }
        let _ = fs::write(file(&version.unwrap_or(0).to_string()), d.to_string());
        Ok(d)
    }

    pub fn table(&self, name: &'static str) -> Got {
        self.get(&format!("table/{name}"), move |n| n.load_table(name))
    }

    /// One champion's part of a big table, so the rest doesn't stay in memory.
    pub fn part(&self, name: &'static str, path: &'static [&'static str], id: String) -> Got {
        self.get(&format!("part/{name}/{id}"), move |n| {
            let t = n.load_table(name)?;
            Ok(path.iter().fold(&t, |v, k| &v[*k])[&id].clone())
        })
    }

    pub fn region_url(region: &str, path: &str) -> String {
        format!("https://lol-{}.convexapps.com/api/v1/{path}", region.to_ascii_lowercase())
    }

    /// Replace the rank FaceCheck has on file with the one the real League client reports.
    pub fn send_rank(&self, region: &str, puuid: &str, ranks: Value) -> Result<(), String> {
        if crate::league::mock() {
            return Err("Not sent: this is the test client".into());
        }
        let body = json!({"region": region, "puuid": puuid, "ranks": ranks});
        match request(&self.web, "POST", &Self::region_url(region, "rank/by-puuid/"), None, Some(&body))? {
            (200..=299, _) => Ok(()),
            (s, _) => Err(format!("FaceCheck's server answered {s}")),
        }
    }

    // ---- Pictures -------------------------------------------------------------

    fn version(&self, kind: &str) -> String {
        match self.table("realms") {
            Got::Ready(r) => r["realms"][kind].as_str().unwrap_or("").into(),
            _ => String::new(),
        }
    }
    pub fn champion_url(&self, key: &str) -> String {
        let v = self.version("champion");
        if v.is_empty() || key.is_empty() { String::new() } else { format!("https://ddragon.leagueoflegends.com/cdn/{v}/img/champion/{key}.png") }
    }
    pub fn item_url(&self, id: u32) -> String {
        let v = self.version("item");
        if v.is_empty() || id == 0 { String::new() } else { format!("https://ddragon.leagueoflegends.com/cdn/{v}/img/item/{id}.png") }
    }
    pub fn spell_url(&self, file: &str) -> String {
        let v = self.version("summoner");
        if v.is_empty() || file.is_empty() { String::new() } else { format!("https://ddragon.leagueoflegends.com/cdn/{v}/img/spell/{file}") }
    }
    pub fn profile_url(&self, id: u64) -> String {
        let v = self.version("profileicon");
        if v.is_empty() { String::new() } else { format!("https://ddragon.leagueoflegends.com/cdn/{v}/img/profileicon/{id}.png") }
    }
    pub fn rune_url(&self, id: u32) -> String {
        if id == 0 { String::new() } else { format!("{CDN}/runes/{id}.png") }
    }

    /// A picture scaled to `px` device pixels, or None while it loads (or if there isn't one).
    pub fn picture(&self, url: &str, px: u32) -> Option<egui::TextureId> {
        self.cover(url, px, px)
    }

    /// The champion's artwork, for banners.
    pub fn art_url(&self, key: &str) -> String {
        format!("https://ddragon.leagueoflegends.com/cdn/img/champion/centered/{key}_0.jpg")
    }

    /// The tall artwork from League's loading screen.
    pub fn loading_url(&self, key: &str) -> String {
        format!("https://ddragon.leagueoflegends.com/cdn/img/champion/loading/{key}_0.jpg")
    }

    /// A picture cropped to fill `w` by `h` pixels.
    pub fn cover(&self, url: &str, w: u32, h: u32) -> Option<egui::TextureId> {
        if url.is_empty() {
            return None;
        }
        let frame = self.ctx.cumulative_pass_nr();
        let mut pics = self.pics.lock().unwrap();
        let key = (url.to_string(), w, h);
        match pics.get_mut(&key) {
            Some(Pic::Ready(t, used)) => {
                *used = frame;
                return Some(t.id());
            }
            Some(p @ Pic::Decoded(_)) => {
                let Pic::Decoded(img) = std::mem::replace(p, Pic::Missing) else { unreachable!() };
                let t = self.ctx.load_texture("pic", img, TextureOptions::LINEAR);
                let id = t.id();
                *p = Pic::Ready(t, frame);
                return Some(id);
            }
            Some(_) => return None,
            None => {}
        }
        if pics.len() > 500 {
            pics.retain(|_, p| !matches!(p, Pic::Ready(_, used) if *used + 2 < frame));
        }
        pics.insert(key.clone(), Pic::Loading);
        drop(pics);
        let _ = self.pic_tx.send(Box::new(move |net: &Net| {
            let pic = net.load_picture(&key.0, key.1, key.2).map_or(Pic::Missing, Pic::Decoded);
            net.pics.lock().unwrap().insert(key, pic);
        }));
        None
    }

    fn load_picture(&self, url: &str, w: u32, h: u32) -> Option<ColorImage> {
        let name: String = url.split("://").nth(1)?.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
        let file = data_dir().join("cache\\pictures").join(name);
        let bytes = match fs::read(&file) {
            Ok(b) => b,
            Err(_) => {
                let mut r = self.web.get(url).call().ok()?;
                if r.status().as_u16() != 200 {
                    return None;
                }
                let b = r.body_mut().with_config().limit(4 << 20).read_to_vec().ok()?;
                let _ = fs::create_dir_all(file.parent()?);
                let _ = fs::write(&file, &b);
                b
            }
        };
        let img = image::load_from_memory(&bytes).ok()?;
        // Riot's portraits have a black frame drawn into them.
        let inset = if url.contains("/champion/") && url.ends_with(".png") { img.width() / 13 } else if url.contains("/img/item/") || url.contains("/img/spell/") { img.width() / 32 } else { 0 };
        let img = if inset > 0 { img.crop_imm(inset, inset, img.width() - 2 * inset, img.height() - 2 * inset) } else { img };
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let k = (w as f32 / iw).max(h as f32 / ih);
        let (cw, ch) = ((w as f32 / k).min(iw), (h as f32 / k).min(ih));
        // Faces sit in the upper part of the art, so keep more of the top than the bottom.
        let img = img.crop_imm(((iw - cw) / 2.0) as u32, ((ih - ch) * 0.18) as u32, cw as u32, ch as u32);
        let img = img.resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
        Some(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img))
    }
}

/// FaceCheck's texts carry HTML: keep the words, turn breaks and list items into lines.
pub fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        // "<" that opens no tag is just a less-than sign.
        let Some(end) = rest[i..].find('>').filter(|_| rest[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')) else {
            out.push('<');
            rest = &rest[i + 1..];
            continue;
        };
        let tag = rest[i + 1..i + end].to_ascii_lowercase();
        let name = tag.trim_end_matches('/').split_whitespace().next().unwrap_or("").to_string();
        if matches!(name.as_str(), "br" | "/p" | "/li" | "/ul" | "/div" | "/stats") && !out.ends_with('\n') {
            out.push('\n');
        } else if name == "li" {
            out.push_str("• ");
        }
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    let out = out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&");
    let lines: Vec<_> = out.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "•").collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn html_becomes_readable_lines() {
        assert_eq!(super::plain("<ul>\r\n\t<li>Auto the enemy</li>\r\n\t<li>E &amp; Q</li>\r\n</ul>"), "• Auto the enemy\n• E & Q");
        assert_eq!(super::plain("<stats>25 Move Speed</stats><br><br>"), "25 Move Speed");
        assert_eq!(super::plain("4 >> <span>5</span> if hp < 30%"), "4 >> 5 if hp < 30%");
    }
}
