use egui::{Align, Layout, RichText, Ui};

use super::{FontlyApp, MAX_COMPARE, MUTED};

impl FontlyApp {
    /// Up to four fonts, same text and size, one under the other.
    pub(super) fn compare_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let text = ui.add(
                egui::TextEdit::singleline(&mut self.settings.preview_text)
                    .hint_text("Preview text")
                    .desired_width(ui.available_width() - 150.0),
            );
            let size =
                ui.add(egui::Slider::new(&mut self.settings.preview_size, 8.0..=96.0).integer());
            if text.changed() || size.changed() {
                self.previews.changed_at = std::time::Instant::now();
            }
        });
        ui.add_space(10.0);
        if self.compare.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Add up to {MAX_COMPARE} fonts from Discover or Installed."
                ))
                .color(MUTED),
            );
            return;
        }
        let px = self.settings.preview_size;
        let text = self.settings.preview_text.clone();
        let mut remove = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, sel) in self.compare.clone().iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(self.sel_name(sel)).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                    match self.main_src(sel) {
                        Some(src) => self.preview(ui, &src, &text, px, None),
                        None => {
                            ui.label(RichText::new("No preview for this font").color(MUTED));
                        }
                    }
                    ui.add_space(6.0);
                    ui.separator();
                }
            });
        if let Some(i) = remove {
            self.compare.remove(i);
        }
    }
}
