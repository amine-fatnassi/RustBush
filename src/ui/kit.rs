//! The design kit, drawn with the real controls: `RustBush --ui --screen kit`.
use super::{common::{columns, emblem, TIERS}, App};
use crate::theme::*;
use egui::*;

impl App {
    pub(super) fn kit(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
            mark(ui, r);
            ui.label(RichText::new("RustBush design kit").font(title(DISPLAY)));
        });
        ui.horizontal(|ui| for (name, c) in [
            ("Deep", pal::deep()), ("Background", pal::bg()), ("Surface", pal::surface()), ("Raised", pal::raised()), ("Line", pal::line()),
            ("Muted", pal::muted()), ("Ink", pal::ink()), ("Accent", pal::accent()), ("Fill", pal::fill()), ("Win", pal::win()), ("Loss", pal::loss()),
        ] {
            ui.vertical(|ui| {
                ui.set_width(84.0);
                ui.spacing_mut().interact_size.y = 18.0;
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 60.0), Sense::hover());
                ui.painter().rect(r, ROUND_CARD, c, Stroke::new(1.0, pal::line()), StrokeKind::Inside);
                ui.label(bold(name));
                ui.label(quiet(format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())));
            });
        });
        ui.add_space(PAD);
        columns(ui, 460.0, |a, b| {
            a.label(RichText::new("Geist SemiBold 25").font(title(DISPLAY)));
            a.label(heading("Page headings at 17"));
            a.label(label("Card titles at 14"));
            a.label(bold("Names and numbers, 1234567890"));
            a.label(text("Reading text at 13"));
            a.label(quiet("Supporting facts at 12"));
            a.horizontal_wrapped(|ui| for i in [ic::HOME, ic::DRAFT, ic::BOOK, ic::CHART, ic::TUNE, ic::MATCHES, ic::NEWS, ic::GEAR, ic::SIDE, ic::ZAP, ic::LOCK, ic::BAN] {
                ui.label(RichText::new(i).font(icons(22.0)));
            });
            a.horizontal(|ui| for (tier, _) in TIERS {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                emblem(ui, tier, r);
            });
            b.horizontal(|ui| {
                primary_icon(ui, ic::ZAP, "Push all", vec2(0.0, TALL));
                button(ui, "Runes");
                button_icon(ui, ic::SIDE, "Champ select", vec2(0.0, TALL));
                icon_button(ui, ic::EXPAND, "Open the main window");
            });
            tabs(b, &mut 0, &[(0, "Picks"), (1, "Bans"), (2, "Matchups")]);
            segment(b, &mut 0, &[(0, "Pressing"), (1, "Holding")]);
            b.horizontal(|ui| {
                tab(ui, "Runes", true, BODY);
                tab(ui, "Spells", false, BODY);
                switch(ui, &mut true, "on");
                switch(ui, &mut false, "off");
            });
            b.horizontal(|ui| {
                chip(ui, "Gold IV, 53 LP", pal::accent());
                chip(ui, "Wave Warrior", pal::win());
                chip(ui, "Solo killed", pal::loss());
            });
            for (v, says) in [(54.2, "Above even"), (50.1, "Even"), (45.7, "Below even")] {
                b.horizontal(|ui| {
                    meter(ui, 160.0, (v - 40.0) / 20.0, rate_color(v));
                    ui.label(bold(format!("{v}%")).color(rate_color(v)));
                    ui.label(quiet(says));
                });
            }
        });
    }
}
