use egui::{Align, Layout, RichText, Ui};

use super::{FontlyApp, MUTED, Sel, Src};
use crate::installed::Scope;

impl FontlyApp {
    pub(super) fn installed_tab(&mut self, ui: &mut Ui) {
        self.filters(ui, false);
        ui.add_space(8.0);
        let Some(fams) = &self.installed else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading installed fonts…");
            });
            return;
        };
        let rows: Vec<usize> = fams
            .iter()
            .enumerate()
            .filter(|(_, f)| self.matches(&f.name, self.category_of(&f.name)))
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
                    let Some(fam) = self.installed.as_ref().map(|f| f[rows[i]].clone()) else {
                        return;
                    };
                    let sel = Sel::Installed(fam.name.clone());
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.selected,
                            Some(sel.clone()),
                            RichText::new(&fam.name).strong(),
                        );
                        let styles = fam.faces.len();
                        ui.label(
                            RichText::new(format!(
                                "{styles} style{}",
                                if styles == 1 { "" } else { "s" }
                            ))
                            .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (tag, color) = match fam.scope {
                                Scope::System => ("System", MUTED),
                                Scope::User => ("User", super::ACCENT),
                                Scope::Fontly => ("Fontly", super::GOOD),
                            };
                            ui.label(RichText::new(tag).color(color));
                        });
                    });
                    let text = self.settings.preview_text.clone();
                    if let Some((path, face)) = Self::main_face(&fam) {
                        let src = Src::File {
                            path: path.clone(),
                            index: face.index,
                        };
                        self.preview(ui, &src, &text, px, None);
                    }
                    ui.add_space(4.0);
                    ui.separator();
                }
            },
        );
    }
}
