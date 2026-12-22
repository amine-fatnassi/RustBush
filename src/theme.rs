//! The RustBush design kit: every colour, size, icon and shared control lives here.
//! `RustBush --ui --screen kit` shows all of it.
use egui::{epaint::CornerRadius, *};

/// Colours by role. Read at runtime, so the theme can change while the app is open.
pub mod pal {
    use egui::Color32;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    pub struct Theme {
        pub key: &'static str,
        pub name: &'static str,
        pub dark: bool,
        deep: u32,
        bg: u32,
        surface: u32,
        raised: u32,
        line: u32,
        ink: u32,
        muted: u32,
        accent: u32,
        fill: u32,
        win: u32,
        loss: u32,
    }
    pub const THEMES: [Theme; 4] = [
        Theme { key: "ember", name: "Ember", dark: true, deep: 0x0E0E0F, bg: 0x151516, surface: 0x1B1B1D, raised: 0x262628, line: 0x343437, ink: 0xEEEEF0,
                muted: 0x9A9AA0, accent: 0xF08A5D, fill: 0xC4501F, win: 0x6FA8F2, loss: 0xE8707F },
        Theme { key: "tide", name: "Tide", dark: true, deep: 0x0B0F12, bg: 0x11161A, surface: 0x171D22, raised: 0x212930, line: 0x2F3A42, ink: 0xECF1F4,
                muted: 0x93A0A8, accent: 0x5CC8B8, fill: 0x147A6D, win: 0x74ABF5, loss: 0xEB7480 },
        Theme { key: "orchid", name: "Orchid", dark: true, deep: 0x100E12, bg: 0x171519, surface: 0x1E1B21, raised: 0x2A262E, line: 0x3A343F, ink: 0xF0EDF2,
                muted: 0xA19AA7, accent: 0xCF9AE6, fill: 0x8547A3, win: 0x74A8F2, loss: 0xEA7284 },
        Theme { key: "day", name: "Daylight", dark: false, deep: 0xF0F0F1, bg: 0xFFFFFF, surface: 0xF7F7F8, raised: 0xE3E3E6, line: 0xD6D6DA, ink: 0x1A1A1C,
                muted: 0x66666C, accent: 0xB4440F, fill: 0xC04A14, win: 0x1F62C2, loss: 0xC22F4B },
    ];
    static NOW: AtomicUsize = AtomicUsize::new(0);

    pub fn set(key: &str) {
        NOW.store(THEMES.iter().position(|t| t.key == key).unwrap_or(0), Relaxed);
    }
    pub fn now() -> &'static Theme {
        &THEMES[NOW.load(Relaxed)]
    }
    impl Theme {
        /// Window, panel and accent, for the theme picker.
        pub fn sample(&self) -> [Color32; 3] {
            [rgb(self.bg), rgb(self.raised), rgb(self.accent)]
        }
    }
    const fn rgb(c: u32) -> Color32 {
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    }
    /// Behind everything: title bar and navigation.
    pub fn deep() -> Color32 { rgb(now().deep) }
    pub fn bg() -> Color32 { rgb(now().bg) }
    /// Cards and rows.
    pub fn surface() -> Color32 { rgb(now().surface) }
    /// Controls, hover, tracks.
    pub fn raised() -> Color32 { rgb(now().raised) }
    pub fn line() -> Color32 { rgb(now().line) }
    pub fn ink() -> Color32 { rgb(now().ink) }
    pub fn muted() -> Color32 { rgb(now().muted) }
    /// Only for what you can act on now, and for you.
    pub fn accent() -> Color32 { rgb(now().accent) }
    /// Behind white words: the main button and switches.
    pub fn fill() -> Color32 { rgb(now().fill) }
    /// The faint line between things.
    pub fn hair() -> Color32 { super::mix(bg(), ink(), 0.085) }
    /// Blue side, wins, better than average.
    pub fn win() -> Color32 { rgb(now().win) }
    /// Red side, losses, worse than average.
    pub fn loss() -> Color32 { rgb(now().loss) }
}

/// Icons from Lucide, cut down to the ones used here.
#[allow(dead_code)]
pub mod ic {
    pub const HOME: &str = "\u{e0f5}";
    pub const DRAFT: &str = "\u{e2b4}";
    pub const BOOK: &str = "\u{e05f}";
    pub const CHART: &str = "\u{e2a3}";
    pub const TUNE: &str = "\u{e29a}";
    pub const MATCHES: &str = "\u{e1f5}";
    pub const NEWS: &str = "\u{e348}";
    pub const GEAR: &str = "\u{e154}";
    pub const SIDE: &str = "\u{e21d}";
    pub const SEARCH: &str = "\u{e151}";
    pub const LEFT: &str = "\u{e06e}";
    pub const RIGHT: &str = "\u{e06f}";
    pub const DOWN: &str = "\u{e06d}";
    pub const CLOSE: &str = "\u{e1b2}";
    pub const MINUS: &str = "\u{e11c}";
    pub const SQUARE: &str = "\u{e167}";
    pub const ZAP: &str = "\u{e1b4}";
    pub const CHECK: &str = "\u{e06c}";
    pub const EXPAND: &str = "\u{e113}";
    pub const BAN: &str = "\u{e051}";
    pub const USERS: &str = "\u{e1a4}";
    pub const LOCK: &str = "\u{e10b}";
    pub const CLOCK: &str = "\u{e087}";
    pub const PLUS: &str = "\u{e13d}";
    pub const PENCIL: &str = "\u{e1f9}";
    pub const TRASH: &str = "\u{e18e}";
    pub const PLAY: &str = "\u{e13c}";
    pub const USER: &str = "\u{e19f}";
    pub const LEAF: &str = "\u{e412}";
    pub const PALETTE: &str = "\u{e1dd}";
    pub const KEY: &str = "\u{e284}";
    pub const ROCKET: &str = "\u{e286}";
    pub const EYE: &str = "\u{e0ba}";
    pub const WINDOW: &str = "\u{e426}";
}

pub const GAP: f32 = 8.0;
pub const PAD: f32 = 16.0;
pub const EDGE: f32 = 24.0;
pub const SMALL: f32 = 12.0;
pub const BODY: f32 = 13.0;
pub const LARGE: f32 = 14.0;
pub const TITLE: f32 = 17.0;
pub const DISPLAY: f32 = 25.0;
/// Controls have small corners, the things that hold them larger ones.
pub const ROUND: f32 = 6.0;
pub const ROUND_CARD: f32 = 8.0;
/// Every ordinary button and field.
pub const TALL: f32 = 32.0;

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Windows' own fonts, for names in scripts ours don't cover. The files are
/// mapped, not read, so only the few pages with the glyphs in use take up memory.
fn system_font(file: &str) -> Option<&'static [u8]> {
    let path = std::path::Path::new(&std::env::var_os("WINDIR")?).join("Fonts").join(file);
    let map = unsafe { memmap2::Mmap::map(&std::fs::File::open(path).ok()?).ok()? };
    Some(Box::leak(Box::new(map)))
}

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    let own: [(&str, &'static [u8]); 4] = [
        ("body", include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        ("strong", include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        ("title", include_bytes!("../assets/fonts/Geist-SemiBold.ttf")),
        ("icons", include_bytes!("../assets/fonts/icons.ttf")),
    ];
    let mut fallback = vec![];
    for file in ["segoeui.ttf", "malgun.ttf", "msyh.ttc", "seguisym.ttf"] {
        if let Some(b) = system_font(file) {
            f.font_data.insert(file.into(), std::sync::Arc::new(FontData::from_static(b)));
            fallback.push(file.to_string());
        }
    }
    for (name, bytes) in own {
        f.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(bytes)));
        let mut list = vec![name.to_string()];
        list.extend(fallback.iter().cloned());
        let family = if name == "body" { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        f.families.insert(family, list);
    }
    let mono = f.families[&FontFamily::Proportional].clone();
    f.families.insert(FontFamily::Monospace, mono);
    ctx.set_fonts(f);
    apply(ctx);
}

/// Put the current theme's colours and our sizes into egui.
pub fn apply(ctx: &Context) {
    ctx.set_theme(if pal::now().dark { Theme::Dark } else { Theme::Light });
    ctx.all_styles_mut(|s| {
        s.animation_time = 0.14;
        s.spacing.item_spacing = vec2(GAP, GAP);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.scroll = style::ScrollStyle::thin();
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.25;
        s.text_styles = [
            (TextStyle::Small, body(SMALL)), (TextStyle::Body, body(BODY)), (TextStyle::Button, strong(BODY)),
            (TextStyle::Heading, title(TITLE)), (TextStyle::Monospace, body(BODY)),
        ].into();
        let v = &mut s.visuals;
        v.panel_fill = pal::bg();
        v.window_fill = pal::raised();
        v.window_stroke = Stroke::new(1.0, pal::line());
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(if pal::now().dark { 120 } else { 40 }) };
        v.extreme_bg_color = pal::raised();
        v.override_text_color = None;
        v.selection.bg_fill = mix(pal::raised(), pal::accent(), 0.25);
        v.selection.stroke = Stroke::new(1.5, pal::accent());
        v.hyperlink_color = pal::accent();
        for (w, fill, text) in [
            (&mut v.widgets.noninteractive, pal::surface(), pal::ink()), (&mut v.widgets.inactive, pal::raised(), pal::ink()),
            (&mut v.widgets.hovered, pal::line(), pal::ink()), (&mut v.widgets.active, pal::line(), pal::accent()),
            (&mut v.widgets.open, pal::line(), pal::ink()),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, if text == pal::ink() { mix(pal::raised(), pal::ink(), 0.07) } else { pal::line() });
            w.fg_stroke = Stroke::new(1.5, text);
            w.corner_radius = CornerRadius::same(ROUND as u8);
            w.expansion = 0.0;
        }
    });
}

pub fn text(s: impl Into<String>) -> RichText {
    RichText::new(s).font(body(BODY)).color(pal::ink())
}
pub fn quiet(s: impl Into<String>) -> RichText {
    RichText::new(s).font(body(SMALL)).color(pal::muted())
}
pub fn bold(s: impl Into<String>) -> RichText {
    RichText::new(s).font(strong(BODY)).color(pal::ink())
}
pub fn heading(s: impl Into<String>) -> RichText {
    RichText::new(s).font(title(TITLE)).color(pal::ink())
}
pub fn label(s: impl Into<String>) -> RichText {
    RichText::new(s).font(title(LARGE)).color(pal::ink())
}

fn press(ui: &mut Ui, fills: [Color32; 3], edge: Color32, ink: Color32, icon: &str, words: &str, size: Vec2) -> Response {
    let g = ui.painter().layout_no_wrap(words.into(), strong(BODY), ink);
    let i = ui.painter().layout_no_wrap(icon.into(), icons(15.0), ink);
    let gap = if icon.is_empty() || words.is_empty() { 0.0 } else { 7.0 };
    let need = i.size().x + gap + g.size().x;
    let (r, resp) = ui.allocate_exact_size(vec2(size.x.max(need + 24.0), size.y), Sense::click());
    let on = ui.ctx().animate_bool(resp.id, resp.hovered());
    let fill = if resp.is_pointer_button_down_on() { fills[2] } else { mix(fills[0], fills[1], on) };
    ui.painter().rect(r, ROUND, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let x = r.center().x - need / 2.0;
    ui.painter().galley(pos2(x, r.center().y - i.size().y / 2.0), i.clone(), ink);
    ui.painter().galley(pos2(x + i.size().x + gap, r.center().y - g.size().y / 2.0), g, ink);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    focus_ring(resp)
}

/// The main action on a screen: at most one per view.
pub fn primary(ui: &mut Ui, words: &str) -> Response {
    primary_icon(ui, "", words, vec2(0.0, TALL))
}
pub fn primary_icon(ui: &mut Ui, icon: &str, words: &str, size: Vec2) -> Response {
    let a = pal::fill();
    press(ui, [a, mix(a, Color32::WHITE, 0.1), mix(a, Color32::BLACK, 0.12)], mix(a, Color32::WHITE, 0.14), Color32::WHITE, icon, words, size)
}
pub fn button(ui: &mut Ui, words: &str) -> Response {
    button_icon(ui, "", words, vec2(0.0, TALL))
}
pub fn button_icon(ui: &mut Ui, icon: &str, words: &str, size: Vec2) -> Response {
    press(ui, [pal::raised(), pal::line(), pal::surface()], mix(pal::raised(), pal::ink(), 0.07), pal::ink(), icon, words, size)
}

/// A bare icon. It must carry a tooltip saying what it does.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, ROUND, pal::raised());
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, icons(15.0), if resp.hovered() { pal::ink() } else { pal::muted() });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    focus_ring(resp).on_hover_text(tip)
}

pub fn focus_ring(r: Response) -> Response {
    if r.has_focus() {
        r.ctx.layer_painter(r.layer_id).rect_stroke(r.rect.expand(1.0), ROUND + 1.0, Stroke::new(2.0, pal::accent()), StrokeKind::Outside);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// One of several choices that wrap over lines, like playstyles.
pub fn tab(ui: &mut Ui, words: &str, on: bool, size: f32) -> Response {
    let g = ui.painter().layout_no_wrap(words.into(), strong(size), pal::ink());
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 28.0), Sense::click());
    if on || r.hovered() {
        ui.painter().rect_filled(rect, ROUND, if on { pal::raised() } else { pal::surface() });
    }
    ui.painter().rect_stroke(rect, ROUND, Stroke::new(1.0, if on { mix(pal::raised(), pal::ink(), 0.16) } else { pal::hair() }), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, words, strong(size), if on || r.hovered() { pal::ink() } else { pal::muted() });
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, words));
    focus_ring(r)
}

/// Views of one thing: plain words over a hairline, the chosen one underlined. The line slides to the new choice.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    const APART: f32 = 22.0;
    if options.is_empty() {
        return false; // still loading
    }
    let w: Vec<f32> = options.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), strong(BODY), pal::ink()).size().x).collect();
    let (all, base) = ui.allocate_exact_size(vec2(w.iter().sum::<f32>() + APART * (w.len() - 1) as f32, 34.0), Sense::hover());
    let edge = ui.max_rect().right().max(all.right());
    ui.painter().hline(all.left()..=edge, all.bottom() - 0.5, Stroke::new(1.0, pal::hair()));
    let at = |i: usize| Rect::from_min_size(all.min + vec2(w[..i].iter().sum::<f32>() + APART * i as f32, 0.0), vec2(w[i], 34.0));
    let now = options.iter().position(|o| o.0 == *value).unwrap_or(0);
    let x = ui.ctx().animate_value_with_time(base.id.with("x"), at(now).left() - all.left(), 0.14);
    let bw = ui.ctx().animate_value_with_time(base.id.with("w"), w[now], 0.14);
    ui.painter().rect_filled(Rect::from_min_size(pos2(all.left() + x, all.bottom() - 2.0), vec2(bw, 2.0)), 1.0, pal::accent());
    pick(ui, value, options, now, base.id, |i| at(i).expand2(vec2(APART / 2.0 - 1.0, 0.0)))
}
fn pick<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], now: usize, id: Id, at: impl Fn(usize) -> Rect) -> bool {
    let mut changed = false;
    for (i, (v, words)) in options.iter().enumerate() {
        let r = ui.interact(at(i), id.with(i), Sense::click());
        let color = if i == now || r.hovered() { pal::ink() } else { pal::muted() };
        ui.painter().text(at(i).center(), Align2::CENTER_CENTER, words, strong(BODY), color);
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == now, *words));
        if focus_ring(r).clicked() && i != now {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// A small either/or control.
pub fn segment<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let w: Vec<f32> = options.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), strong(BODY), pal::ink()).size().x + 22.0).collect();
    segments(ui, value, options, &w)
}
/// The same, sharing the full width.
pub fn tabs_wide<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let need: Vec<f32> = options.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), strong(BODY), pal::ink()).size().x + 6.0).collect();
    let spare = (ui.available_width() - 4.0 - need.iter().sum::<f32>()).max(0.0) / options.len().max(1) as f32;
    segments(ui, value, options, &need.iter().map(|n| n + spare).collect::<Vec<_>>())
}
fn segments<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], w: &[f32]) -> bool {
    if options.is_empty() {
        return false;
    }
    let (all, base) = ui.allocate_exact_size(vec2(w.iter().sum::<f32>() + 4.0, 30.0), Sense::hover());
    ui.painter().rect(all, ROUND + 1.0, pal::surface(), Stroke::new(1.0, pal::hair()), StrokeKind::Inside);
    let at = |i: usize| Rect::from_min_size(all.min + vec2(2.0 + w[..i].iter().sum::<f32>(), 2.0), vec2(w[i], 26.0));
    let now = options.iter().position(|o| o.0 == *value).unwrap_or(0);
    let x = ui.ctx().animate_value_with_time(base.id.with("x"), at(now).left() - all.left(), 0.14);
    let bw = ui.ctx().animate_value_with_time(base.id.with("w"), w[now], 0.14);
    ui.painter().rect(Rect::from_min_size(pos2(all.left() + x, all.top() + 2.0), vec2(bw, 26.0)), ROUND - 1.0, pal::raised(), Stroke::new(1.0, mix(pal::raised(), pal::ink(), 0.1)), StrokeKind::Inside);
    pick(ui, value, options, now, base.id, at)
}

pub fn switch(ui: &mut Ui, on: &mut bool, words: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let t = ui.ctx().animate_bool(r.id, *on);
    ui.painter().rect_filled(rect, 10.0, mix(pal::line(), pal::fill(), t));
    ui.painter().circle_filled(pos2(rect.left() + 10.0 + 14.0 * t, rect.center().y), 7.0, if *on || !pal::now().dark { Color32::WHITE } else { mix(pal::muted(), pal::ink(), 0.4) });
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, words));
    focus_ring(r)
}

pub fn card<R>(ui: &mut Ui, inner: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(pal::surface()).stroke(Stroke::new(1.0, pal::hair())).corner_radius(ROUND_CARD as u8).inner_margin(inner - 1.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card(ui, PAD, add)
}

pub fn field<'a>(value: &'a mut String, hint: &str) -> TextEdit<'a> {
    TextEdit::singleline(value).hint_text(quiet(hint)).font(body(BODY)).margin(vec2(10.0, 8.0)).background_color(pal::surface())
}

/// The faint line between two parts of a page.
pub fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal::hair());
}

/// A note about something: tinted text on its own tint.
pub fn chip(ui: &mut Ui, words: &str, color: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(words.into(), strong(SMALL), color);
    let (rect, r) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 5.0, mix(pal::bg(), color, 0.14));
    ui.painter().galley(rect.min + vec2(7.0, 3.0), g, color);
    r
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Win rates read as better or worse than even, never as decoration.
pub fn rate_color(wr: f32) -> Color32 {
    if wr >= 51.5 { pal::win() } else if wr < 48.5 { pal::loss() } else { pal::ink() }
}

pub fn meter(ui: &mut Ui, width: f32, fraction: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    bar(ui.painter(), rect, fraction, color);
}
pub fn bar(p: &Painter, rect: Rect, fraction: f32, color: Color32) {
    p.rect_filled(rect, rect.height() / 2.0, pal::raised());
    let mut fill = rect;
    fill.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    p.rect_filled(fill, rect.height() / 2.0, color);
}

/// A blend from one colour to another across a rectangle.
pub fn fade(p: &Painter, r: Rect, from: Color32, to: Color32, down: bool) {
    let mut m = Mesh::default();
    let (b, c) = if down { (from, to) } else { (to, from) };
    m.colored_vertex(r.left_top(), from);
    m.colored_vertex(r.right_top(), b);
    m.colored_vertex(r.right_bottom(), to);
    m.colored_vertex(r.left_bottom(), c);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}

/// The mark: eyes in the brush, in the theme's accent. Drawn from the same SVG as the app icon.
pub fn mark(ui: &Ui, rect: Rect) {
    let id = Id::unique("mark");
    let t = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let img = image::load_from_memory(include_bytes!("../assets/mark.png")).unwrap().to_rgba8();
        // Averaged down to the size it's mostly shown at, or thin parts would shimmer.
        let img = image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Triangle);
        let t = ui.ctx().load_texture("mark", ColorImage::from_rgba_unmultiplied([64, 64], &img), TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    Image::new((t.id(), rect.size())).tint(pal::accent()).paint_at(ui, rect);
}
