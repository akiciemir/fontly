use egui::{RichText, Ui};

use super::{FontlyApp, MUTED};
use crate::{store, targets};

impl FontlyApp {
    /// Each target's current font, when Fontly last changed it, and Undo.
    pub(super) fn defaults_tab(&mut self, ui: &mut Ui) {
        ui.heading("Defaults");
        ui.label(RichText::new("Undo puts back only the font setting; the rest of each settings file stays as it is.").color(MUTED));
        ui.add_space(10.0);
        if self.targets.is_empty() {
            ui.label(
                RichText::new("No VS Code, Windows Terminal or JetBrains IDE was found.")
                    .color(MUTED),
            );
        }
        let mut undo = None;
        egui::Grid::new("defaults")
            .num_columns(4)
            .spacing([18.0, 10.0])
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("App").strong());
                ui.label(RichText::new("Current font").strong());
                ui.label(RichText::new("Changed by Fontly").strong());
                ui.label("");
                ui.end_row();
                for t in &self.targets {
                    ui.label(&t.label);
                    match targets::read(t) {
                        Ok(Some(v)) => ui.label(v),
                        Ok(None) => ui.label(RichText::new("App default").color(MUTED)),
                        Err(e) => ui.label(RichText::new(e).color(super::BAD)),
                    };
                    let rec = self.defaults.targets.get(&t.id);
                    match rec {
                        Some(r) => ui.label(store::format_date(r.date)),
                        None => ui.label(RichText::new("—").color(MUTED)),
                    };
                    if ui
                        .add_enabled(rec.is_some(), egui::Button::new("Undo"))
                        .clicked()
                    {
                        undo = Some(t.clone());
                    }
                    ui.end_row();
                }
                #[cfg(feature = "system-font")]
                {
                    ui.label("Windows UI font");
                    let changed = crate::sysfont::backup_path(&self.paths).exists();
                    if changed {
                        ui.label(RichText::new("Changed by Fontly").color(super::WARN));
                    } else {
                        ui.label(RichText::new("Windows default").color(MUTED));
                    }
                    ui.label("");
                    if ui
                        .add_enabled(changed, egui::Button::new("Restore…"))
                        .clicked()
                    {
                        self.dialog = Some(super::Dialog::SystemUndo {
                            remove_copied: false,
                        });
                    }
                    ui.end_row();
                }
            });
        if let Some(t) = undo {
            self.undo_default(&t, false);
        }
    }
}
