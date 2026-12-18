use egui::{RichText, Ui};

use super::{FontlyApp, GOOD, MAX_COMPARE, MUTED, Sel, Src, category_label};
use crate::catalog::Source;
use crate::fontfile::{self, TURKISH};
use crate::installed::Scope;

const CHARS_PER_ROW: usize = 16;

impl FontlyApp {
    pub(super) fn detail(&mut self, ui: &mut Ui) {
        let Some(sel) = self.selected.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.sel_name(&sel)).size(22.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✕").on_hover_text("Close").clicked() {
                    self.selected = None;
                }
            });
        });
        self.load_info(&sel);
        egui::ScrollArea::vertical()
            .id_salt("detail")
            .auto_shrink(false)
            .show(ui, |ui| match &sel {
                Sel::Catalog(_) => self.catalog_detail(ui, &sel),
                Sel::Installed(_) => self.installed_detail(ui, &sel),
            });
    }

    /// Characters and Turkish coverage of the selected font, read once per selection.
    fn load_info(&mut self, sel: &Sel) {
        if self.info.as_ref().is_some_and(|(s, _, _)| s == sel) {
            return;
        }
        let files: Vec<(std::path::PathBuf, u32)> = match self.main_src(sel) {
            Some(Src::File { path, index }) => vec![(path, index)],
            Some(Src::Catalog { id, weight, style }) => {
                match self.previews.catalog.get(&format!("{id}-{weight}-{style}")) {
                    Some(Ok((latin, ext))) => std::iter::once(latin.clone())
                        .chain(ext.clone())
                        .map(|p| (p, 0))
                        .collect(),
                    _ => {
                        self.info = None;
                        return;
                    }
                }
            }
            None => Vec::new(),
        };
        let mut chars = Vec::new();
        let mut data = Vec::new();
        for (path, index) in &files {
            // Read once per selection change, not per frame.
            if let Ok(d) = std::fs::read(path) {
                chars.extend(fontfile::chars(&d, *index));
                data.push((d, *index));
            }
        }
        chars.sort_unstable();
        chars.dedup();
        let turkish = !data.is_empty()
            && TURKISH.chars().all(|c| {
                data.iter()
                    .any(|(d, i)| fontfile::covers(d, *i, &c.to_string()))
            });
        self.info = Some((sel.clone(), chars, turkish));
    }

    fn badges(&self, ui: &mut Ui, parts: Vec<String>) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(parts.join(" · ")).color(MUTED));
            if self.info.as_ref().is_some_and(|(_, _, t)| *t) {
                ui.label(RichText::new("Turkish ✓").color(GOOD));
            }
        });
    }

    fn actions(&mut self, ui: &mut Ui, sel: &Sel) {
        ui.horizontal_wrapped(|ui| {
            match sel {
                Sel::Catalog(id) => {
                    if let Some(font) = self.catalog_font(id).cloned() {
                        self.install_button(ui, &font);
                    }
                }
                Sel::Installed(name) => {
                    if let Some(fam) = self.family(name).cloned()
                        && fam.scope != Scope::System
                        && ui.button("Uninstall").clicked()
                    {
                        self.ask_uninstall(fam);
                    }
                }
            }
            self.default_menu(ui, sel);
            let full = self.compare.len() >= MAX_COMPARE;
            let added = self.compare.contains(sel);
            let label = if added {
                "✓ In compare"
            } else {
                "Add to compare"
            };
            let resp = ui.add_enabled(!full && !added, egui::Button::new(label));
            let resp = if full && !added {
                resp.on_disabled_hover_text("Up to 4 fonts")
            } else {
                resp
            };
            if resp.clicked() {
                self.compare.push(sel.clone());
            }
        });
    }

    fn default_menu(&mut self, ui: &mut Ui, sel: &Sel) {
        let not_installable = matches!(sel, Sel::Catalog(id) if self.catalog_font(id).is_some_and(|f| f.source == Source::Other));
        ui.add_enabled_ui(!not_installable, |ui| {
            ui.menu_button("Set as default ▾", |ui| {
                if self.targets.is_empty() {
                    ui.label(RichText::new("No editors or terminals found").color(MUTED));
                }
                for t in self.targets.clone() {
                    if ui.button(&t.label).clicked() {
                        let ctx = ui.ctx().clone();
                        self.set_default(&ctx, t, sel.clone(), false);
                        ui.close();
                    }
                }
                #[cfg(feature = "system-font")]
                {
                    ui.separator();
                    let family = match sel {
                        Sel::Installed(n) => Some(n.clone()),
                        Sel::Catalog(id) => self
                            .catalog_font(id)
                            .cloned()
                            .and_then(|f| self.installed_for(&f).map(|i| i.name.clone())),
                    }
                    .filter(|f| !crate::sysfont::touched(f));
                    let resp =
                        ui.add_enabled(family.is_some(), egui::Button::new("Windows UI font…"));
                    if resp
                        .on_disabled_hover_text(
                            "Install the font first; Segoe UI itself cannot be used",
                        )
                        .clicked()
                    {
                        if let Some(family) = family {
                            self.dialog = Some(super::Dialog::SystemFont { family });
                        }
                        ui.close();
                    }
                }
            });
        });
    }

    fn catalog_detail(&mut self, ui: &mut Ui, sel: &Sel) {
        let Sel::Catalog(id) = sel else { return };
        let Some(font) = self.catalog_font(id).cloned() else {
            ui.label("This font is no longer in the catalog.");
            return;
        };
        let mut parts = vec![
            category_label(font.category).to_string(),
            font.license.clone(),
        ];
        if font.variable {
            parts.push("variable".into());
        }
        self.badges(ui, parts);
        ui.add_space(6.0);
        self.actions(ui, sel);
        ui.add_space(10.0);
        let base = match font.source {
            Source::Nerd { .. } => {
                crate::catalog::nerd_base(&font.family, self.catalog_fonts()).cloned()
            }
            _ => Some(font.clone()),
        };
        let Some(base) = base else {
            ui.label(RichText::new("No preview for this font.").color(MUTED));
            return;
        };
        if base.id != font.id {
            ui.label(RichText::new(format!("Preview uses {}", base.family)).color(MUTED));
        }
        let px = self.settings.preview_size.min(40.0);
        let text = self.settings.preview_text.clone();
        for w in &base.weights {
            for style in &base.styles {
                ui.label(RichText::new(format!("{w} {style}")).color(MUTED).small());
                let src = Src::Catalog {
                    id: base.id.clone(),
                    weight: *w,
                    style: style.clone(),
                };
                self.preview(ui, &src, &text, px, None);
            }
        }
        self.char_map(ui, sel);
    }

    fn installed_detail(&mut self, ui: &mut Ui, sel: &Sel) {
        let Sel::Installed(name) = sel else { return };
        let Some(fam) = self.family(name).cloned() else {
            ui.label("This font is no longer installed.");
            return;
        };
        let scope = match fam.scope {
            Scope::System => "System",
            Scope::User => "User",
            Scope::Fontly => "Installed by Fontly",
        };
        self.badges(
            ui,
            vec![scope.to_string(), format!("{} styles", fam.faces.len())],
        );
        ui.add_space(6.0);
        self.actions(ui, sel);
        ui.add_space(10.0);
        let px = self.settings.preview_size.min(40.0);
        let text = self.settings.preview_text.clone();
        if let Some((path, face)) = Self::main_face(&fam).cloned()
            && let Some((lo, hi)) = face.wght_axis
        {
            ui.horizontal(|ui| {
                ui.label("Weight");
                if ui
                    .add(egui::Slider::new(&mut self.detail_wght, lo..=hi).integer())
                    .changed()
                {
                    self.previews.changed_at = std::time::Instant::now();
                }
            });
            self.detail_wght = self.detail_wght.clamp(lo, hi);
            let src = Src::File {
                path,
                index: face.index,
            };
            self.preview(ui, &src, &text, px, Some(self.detail_wght));
            ui.add_space(8.0);
        }
        let mut faces = fam.faces.clone();
        faces.sort_by_key(|(_, f)| (f.italic, f.weight));
        for (path, face) in faces {
            ui.label(
                RichText::new(format!("{} · {}", face.subfamily, face.weight))
                    .color(MUTED)
                    .small(),
            );
            let src = Src::File {
                path,
                index: face.index,
            };
            self.preview(ui, &src, &text, px, None);
        }
        self.char_map(ui, sel);
    }

    /// The font's characters in rows of 16; only visible rows are drawn.
    fn char_map(&mut self, ui: &mut Ui, sel: &Sel) {
        let Some((_, chars, _)) = self.info.clone() else {
            return;
        };
        let Some(src) = self.main_src(sel) else {
            return;
        };
        ui.add_space(12.0);
        ui.label(RichText::new(format!("Characters ({})", chars.len())).strong());
        let rows: Vec<&[char]> = chars.chunks(CHARS_PER_ROW).collect();
        let px = 22.0;
        egui::ScrollArea::vertical()
            .id_salt("charmap")
            .max_height(260.0)
            .show_rows(ui, (px * 1.35f32).ceil() + 4.0, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let text: String = row.iter().flat_map(|c| [*c, ' ', ' ']).collect();
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [64.0, px],
                            egui::Label::new(
                                RichText::new(format!("U+{:04X}", row[0] as u32))
                                    .color(MUTED)
                                    .small(),
                            ),
                        );
                        self.preview(ui, &src, text.trim_end(), px, None);
                    });
                }
            });
    }
}
