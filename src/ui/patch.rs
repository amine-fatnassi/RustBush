//! Patch notes.
use super::{common::*, App, Screen};
use crate::{net::{plain, STATIC}, theme::*};
use egui::*;

#[derive(Default)]
pub struct State {
    patch: String,
    kind: usize,
}

impl App {
    pub(super) fn patch_notes(&mut self, ui: &mut Ui) {
        let list = self.look.net.table("patchNotes");
        let patches: Vec<String> = list.ok().and_then(|l| l["patches"].as_array()).into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
        if self.patch.patch.is_empty() {
            self.patch.patch = patches.first().cloned().unwrap_or_default();
        }
        if self.patch.patch.is_empty() {
            return self.look.show(ui, &list, |_, _| {});
        }
        let got = self.look.net.url(format!("{STATIC}/api/v1/patchNotes/{}", self.patch.patch));
        let notes = got.ok().and_then(|g| g["patch"]["notes"].as_array()).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Patch {}", self.patch.patch.trim_end_matches(".1"))).font(title(DISPLAY)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ComboBox::from_id_salt("patch").selected_text(bold("Older patches")).show_ui(ui, |ui| {
                    for p in &patches {
                        ui.selectable_value(&mut self.patch.patch, p.clone(), p);
                    }
                });
            });
        });
        let names: Vec<(usize, String)> = notes.iter().enumerate()
            .map(|(i, n)| (i, format!("{} ({})", n["title"].as_str().unwrap_or(""), n["changes"].as_array().map_or(0, Vec::len)))).collect();
        let names: Vec<(usize, &str)> = names.iter().map(|(i, n)| (*i, n.as_str())).collect();
        self.patch.kind = self.patch.kind.min(names.len().saturating_sub(1));
        tabs(ui, &mut self.patch.kind, &names);
        ui.add_space(12.0);
        self.look.show(ui, &got, |ui, _| {
            ScrollArea::vertical().auto_shrink([false, false]).id_salt((&self.patch.patch, self.patch.kind)).show(ui, |ui| {
                ui.set_max_width(780.0);
                for c in notes.get(self.patch.kind).and_then(|n| n["changes"].as_array()).into_iter().flatten() {
                    ui.horizontal_top(|ui| {
                        let img = if c["type"] == "champion" { self.look.champ_url(u(&c["id"])) } else { String::new() };
                        let r = self.look.pic(ui, if img.is_empty() { c["img"].as_str().unwrap_or("") } else { &img }, 48.0, 8.0);
                        if c["type"] == "champion" && r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.champ = u(&c["id"]);
                            self.screen = Screen::Champions;
                        }
                        ui.add_space(GAP);
                        ui.vertical(|ui| {
                            ui.label(heading(c["name"].as_str().unwrap_or("")));
                            if let Some(s) = c["summary"].as_str() {
                                ui.label(text(plain(s)));
                            }
                            for part in c["changes"].as_array().into_iter().flatten() {
                                ui.label(bold(plain(part["name"].as_str().unwrap_or(""))));
                                for d in part["descriptions"].as_array().into_iter().flatten() {
                                    ui.label(text(plain(d["description"].as_str().unwrap_or("")).replace(" >> ", " → ")).color(pal::muted()));
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
                    ui.add_space(PAD);
                }
            });
        });
    }
}
