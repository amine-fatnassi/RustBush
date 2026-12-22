//! The main window: winit for input, egui for layout, our rasteriser and GDI for pixels.
use crate::{raster::Raster, theme, ui::App};
use std::time::{Duration, Instant};
use windows::{core::w, Win32::{Foundation::{HWND, POINT, RECT}, Graphics::Gdi::*, UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsIconic, IsWindowVisible}}};
use winit::{
    application::ApplicationHandler, dpi::LogicalSize, event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop}, platform::windows::{IconExtWindows, WindowAttributesExtWindows},
    raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::{CursorIcon, Icon, ResizeDirection, Window, WindowId},
};

/// What the title bar asks of the window.
pub enum Ask {
    Drag,
    Minimize,
    Maximize,
    Close,
}

struct Open {
    window: Window,
    hwnd: HWND,
    input: egui_winit::State,
    ctx: egui::Context,
    raster: Raster,
    app: App,
    edge: Option<ResizeDirection>,
    last: Instant,
}

pub struct Start {
    pub side: bool,
    /// Opened by itself: don't take the keyboard from League.
    pub quiet: bool,
    pub screen: Option<String>,
    pub shot: Option<(String, f32)>,
}

struct Runner {
    proxy: winit::event_loop::EventLoopProxy<Duration>,
    start: Start,
    placed: (i32, i32),
    started: Instant,
    wake: Option<Instant>,
    open: Option<Open>,
}

pub fn run(start: Start) {
    let el = EventLoop::<Duration>::with_user_event().build().expect("event loop");
    el.set_control_flow(ControlFlow::Wait);
    let proxy = el.create_proxy();
    let _ = el.run_app(&mut Runner { proxy, start, placed: (0, 0), started: Instant::now(), wake: None, open: None });
}

impl Runner {
    fn wake_at(&mut self, t: Instant) {
        self.wake = Some(self.wake.map_or(t, |w| w.min(t)));
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let Some(o) = &mut self.open else { return };
        let size = o.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return; // minimised
        }
        o.last = Instant::now();
        let raw = o.input.take_egui_input(&o.window);
        let out = o.ctx.run_ui(raw, |ui| o.app.ui(ui));
        o.input.handle_platform_output(&o.window, out.platform_output);
        let prims = o.ctx.tessellate(out.shapes, out.pixels_per_point);
        o.raster.resize(size.width as usize, size.height as usize);
        let c = theme::pal::deep();
        o.raster.paint(&prims, &out.textures_delta, out.pixels_per_point, 0xFF00_0000 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32);
        unsafe {
            let dc = GetDC(Some(o.hwnd));
            present(dc, &o.raster);
            ReleaseDC(Some(o.hwnd), dc);
        }
        for ask in o.app.asks.drain(..) {
            match ask {
                Ask::Drag => drop(o.window.drag_window()),
                Ask::Minimize => o.window.set_minimized(true),
                Ask::Maximize => o.window.set_maximized(!o.window.is_maximized()),
                Ask::Close => el.exit(),
            }
        }
        if let Some((file, after)) = &self.start.shot {
            if self.started.elapsed().as_secs_f32() >= *after {
                save(&o.raster, file);
                el.exit();
            }
        }
    }
}

const SIDE_W: f64 = 420.0;
const SIDE_LEAST: f64 = 360.0;

/// Where the side window goes, how wide and how tall: where it was left, else against League's client, else the screen's edge.
fn beside_league(window: &Window, left: &serde_json::Value) -> (i32, i32, i32, i32) {
    let k = window.scale_factor();
    let w = (SIDE_W * k) as i32;
    unsafe {
        // League keeps hidden windows of the same kind, so take the first one that's on screen.
        let next = |after: Option<HWND>| FindWindowExW(None, after, w!("RCLIENT"), w!("League of Legends")).ok();
        let client = std::iter::successors(next(None), |h| next(Some(*h))).take(20).find(|h| !IsIconic(*h).as_bool() && IsWindowVisible(*h).as_bool());
        let area = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut i).as_bool().then_some(i.rcWork)
        };
        if let (Some(x), Some(y)) = (left[0].as_i64(), left[1].as_i64()) {
            // Only if that spot is still on a screen.
            if let Some(a) = area(MonitorFromPoint(POINT { x: x as i32 + w / 2, y: y as i32 + 20 }, MONITOR_DEFAULTTONULL)) {
                return (x as i32, y as i32, w, (a.bottom - y as i32 - 8).clamp(600, 960));
            }
        }
        let mut r = RECT::default();
        let on = client.filter(|h| GetWindowRect(*h, &mut r).is_ok());
        let a = area(on.map_or(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), |h| MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY)))
            .unwrap_or(RECT { left: 0, top: 0, right: 1920, bottom: 1040 });
        let tall = a.bottom - a.top - 20;
        if on.is_none() {
            return (a.left + 10, a.top + 10, w, tall.min(820));
        }
        let h = ((780.0 * k) as i32).max(r.bottom - r.top).min(tall); // tall enough to show a whole build
        let (before, after) = (r.left - a.left - 8, a.right - r.right - 8);
        let w = before.max(after).clamp((SIDE_LEAST * k) as i32, w);
        let x = if before >= w { r.left - w - 8 } else if after >= w { r.right + 8 } else { a.left };
        (x, r.top.clamp(a.top, (a.bottom - h).max(a.top)), w, h)
    }
}

pub fn save(r: &Raster, file: &str) {
    let px: Vec<u8> = r.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect();
    let _ = image::save_buffer(file, &px, r.w as u32, r.h as u32, image::ColorType::Rgba8);
}

pub fn bitmap_info(w: usize, h: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), // top row first
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default()
        },
        ..Default::default()
    }
}

unsafe fn present(dc: HDC, r: &Raster) {
    SetDIBitsToDevice(dc, 0, 0, r.w as u32, r.h as u32, 0, 0, 0, r.h as u32, r.px.as_ptr().cast(), &bitmap_info(r.w, r.h), DIB_RGB_COLORS);
}

impl ApplicationHandler<Duration> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        let side = self.start.side;
        let (size, least) = if side { ((SIDE_W, 780.0), (SIDE_LEAST, 600.0)) } else { ((1280.0, 820.0), (1220.0, 660.0)) };
        // `RUSTBUSH_SIZE=360x600`: how a screenshot looks at another size.
        let asked = std::env::var("RUSTBUSH_SIZE").ok().and_then(|s| { let (w, h) = s.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) });
        let size = asked.unwrap_or(size);
        let attrs = Window::default_attributes().with_title(crate::tray::window_title(side)).with_inner_size(LogicalSize::new(size.0, size.1))
            .with_min_inner_size(LogicalSize::new(least.0, least.1)).with_decorations(false).with_undecorated_shadow(true)
            .with_window_icon(Icon::from_resource(1, None).ok()).with_visible(false).with_active(!self.start.quiet);
        let window = el.create_window(attrs).expect("window");
        let hwnd = match window.window_handle().expect("handle").as_raw() {
            RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
            _ => unreachable!(),
        };
        let cfg = crate::config::Config::load();
        if side {
            let (x, y, w, h) = beside_league(&window, &cfg.side_at);
            let (w, h) = asked.map_or((w, h), |a: (f64, f64)| (a.0 as i32, a.1 as i32));
            let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w as u32, h as u32));
            window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
            self.placed = (x, y);
        } else if let Some(m) = window.current_monitor() {
            let (m, at, w) = (m.size(), m.position(), window.outer_size());
            window.set_outer_position(winit::dpi::PhysicalPosition::new(
                at.x + (m.width as i32 - w.width as i32) / 2, at.y + ((m.height as i32 - w.height as i32) / 2).max(0)));
        }
        let ctx = egui::Context::default();
        theme::pal::set(&cfg.theme);
        theme::install(&ctx);
        let proxy = self.proxy.clone();
        ctx.set_request_repaint_callback(move |i| {
            let _ = proxy.send_event(i.delay);
        });
        let input = egui_winit::State::new(ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, None);
        let app = App::new(ctx.clone(), self.start.screen.as_deref(), side);
        self.open = Some(Open { window, hwnd, input, ctx, raster: Raster::default(), app, edge: None, last: Instant::now() });
        self.draw(el);
        self.open.as_ref().unwrap().window.set_visible(true);
        self.wake_at(Instant::now() + Duration::from_millis(50));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Moved by hand: open there next time.
        if let (true, None, Some(o)) = (self.start.side, &self.start.shot, &mut self.open) {
            if let Some(p) = o.window.outer_position().ok().filter(|p| (p.x, p.y) != self.placed && p.x > -30000) {
                o.app.cfg.side_at = serde_json::json!([p.x, p.y]);
                let _ = o.app.cfg.save();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, delay: Duration) {
        if let Some(t) = Instant::now().checked_add(delay) {
            self.wake_at(t);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // At most ~80 frames a second, however fast the mouse reports.
        let due = self.wake.map(|w| w.max(self.open.as_ref().map_or(w, |o| o.last + Duration::from_millis(12))));
        if due.is_some_and(|d| d <= Instant::now()) {
            self.wake = None;
            self.draw(el);
            if self.start.shot.is_some() {
                self.wake_at(Instant::now() + Duration::from_millis(200));
            }
        }
        el.set_control_flow(match (self.wake, due) {
            (Some(_), Some(d)) if d > Instant::now() => ControlFlow::WaitUntil(d),
            (Some(w), _) => ControlFlow::WaitUntil(w),
            _ => ControlFlow::Wait,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(o) = &mut self.open else { return };
        match &e {
            WindowEvent::CloseRequested => return el.exit(),
            WindowEvent::RedrawRequested => {
                // Uncovered by another window: the last picture is still right.
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(o.hwnd, &mut ps);
                    present(dc, &o.raster);
                    let _ = EndPaint(o.hwnd, &ps);
                }
                return;
            }
            WindowEvent::CursorMoved { position: p, .. } => {
                let (s, b) = (o.window.inner_size(), 5.0 * o.window.scale_factor());
                let (l, r, t, d) = (p.x < b, p.x > s.width as f64 - b, p.y < b, p.y > s.height as f64 - b);
                use ResizeDirection::*;
                let edge = match (l, r, t, d) {
                    _ if o.window.is_maximized() => None,
                    (true, _, true, _) => Some(NorthWest),
                    (_, true, true, _) => Some(NorthEast),
                    (true, _, _, true) => Some(SouthWest),
                    (_, true, _, true) => Some(SouthEast),
                    (true, ..) => Some(West),
                    (_, true, ..) => Some(East),
                    (_, _, true, _) => Some(North),
                    (_, _, _, true) => Some(South),
                    _ => None,
                };
                if edge != o.edge {
                    o.window.set_cursor(edge.map_or(CursorIcon::Default, CursorIcon::from));
                    o.edge = edge;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(d) = o.edge {
                    let _ = o.window.drag_resize_window(d);
                    return;
                }
            }
            _ => {}
        }
        let resized = matches!(e, WindowEvent::Resized(_));
        if o.input.on_window_event(&o.window, &e).repaint || resized {
            self.wake_at(Instant::now());
        }
        if resized {
            self.draw(el); // keep up while the edge is being dragged
        }
    }
}
