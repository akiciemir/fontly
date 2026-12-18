use egui::{Align, Layout, RichText, Ui};

use super::{FontlyApp, MUTED, Sel, category_label};
use crate::catalog::{CatalogFont, Source};

impl FontlyApp {
    pub(super) fn discover(&mut self, ui: &mut Ui) {
        self.filters(ui, true);
        ui.add_space(8.0);
        match &self.catalog {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading the font catalog…");
                });
                return;
            }
            Some(Err(_)) => {
                ui.label(RichText::new("Offline").size(18.0));
                ui.label(
                    RichText::new(
                        "The catalog could not be downloaded and there is no saved copy yet.",
                    )
                    .color(MUTED),
                );
                if ui.button("Try again").clicked() {
                    self.catalog = None;
                    self.load_catalog(ui.ctx());
                }
                return;
            }
            Some(Ok(_)) => {}
        }
        let rows: Vec<usize> = self
            .catalog_fonts()
            .iter()
            .enumerate()
            .filter(|(_, f)| self.matches(&f.family, Some(f.category)))
            .map(|(i, _)| i)
            .collect();
        if rows.is_empty() {
            ui.label(RichText::new("No fonts match.").color(MUTED));
            return;
        }
        let px = self.settings.preview_size;
        let row_h = 26.0 + (px * 1.35).ceil() + 12.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            row_h,
            rows.len(),
            |ui, range| {
                for i in range {
                    let font = self.catalog_fonts()[rows[i]].clone();
                    self.catalog_row(ui, &font, px);
                }
            },
        );
    }

    fn catalog_row(&mut self, ui: &mut Ui, font: &CatalogFont, px: f32) {
        let sel = Sel::Catalog(font.id.clone());
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.selected,
                Some(sel.clone()),
                RichText::new(&font.family).strong(),
            );
            let mut meta = vec![category_label(font.category).to_lowercase()];
            if !font.weights.is_empty() {
                let n = font.weights.len();
                meta.push(format!("{n} weight{}", if n == 1 { "" } else { "s" }));
            }
            if font.variable {
                meta.push("variable".into());
            }
            meta.push(font.license.clone());
            ui.label(RichText::new(meta.join(" · ")).color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.install_button(ui, font)
            });
        });
        let text = self.settings.preview_text.clone();
        match self.main_src(&sel) {
            Some(src) => self.preview(ui, &src, &text, px, None),
            None => {
                ui.add_sized(
                    [ui.available_width(), (px * 1.35).ceil()],
                    egui::Label::new(RichText::new("No preview for this font").color(MUTED)),
                );
            }
        }
        ui.add_space(4.0);
        ui.separator();
    }

    pub(super) fn install_button(&mut self, ui: &mut Ui, font: &CatalogFont) {
        if self.installed_for(font).is_some() {
            ui.label(RichText::new("✓ Installed").color(super::GOOD));
        } else if font.source == Source::Other {
            ui.hyperlink_to("Source ↗", crate::catalog::page_url(font));
        } else if ui
            .add_enabled(
                !self.jobs.running(&super::install_label(&font.family)),
                egui::Button::new("Install"),
            )
            .clicked()
        {
            let ctx = ui.ctx().clone();
            self.install(&ctx, font.clone(), false, None);
        }
    }
}
