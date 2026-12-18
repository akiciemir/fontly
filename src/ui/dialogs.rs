use egui::{RichText, Ui};

use super::{Dialog, FontlyApp, MUTED, WARN};
use crate::defaults;

pub(super) const SYSTEM_WARNING: &str = "This setting is not supported by Microsoft. Text may overflow in some apps. \
You need to sign out and back in. You can always undo it.";

/// Buttons at the bottom of a dialog: returns (confirmed, cancelled).
fn buttons(ui: &mut Ui, ok: &str) -> (bool, bool) {
    ui.add_space(12.0);
    let mut out = (false, false);
    ui.horizontal(|ui| {
        out.0 = ui.button(ok).clicked();
        out.1 = ui.button("Cancel").clicked();
    });
    out
}

type Action = Box<dyn FnOnce(&mut FontlyApp)>;

impl FontlyApp {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut run: Option<Action> = None;
        let modal = egui::Modal::new(egui::Id::unique("fontly-dialog")).show(ctx, |ui| {
            ui.set_width(400.0);
            let (ok, cancel) = match &dialog {
                Dialog::Replace {
                    font,
                    names,
                    then_default,
                } => {
                    ui.heading("Replace existing font?");
                    ui.label(format!("{} is already installed as:", font.family));
                    for n in names.iter().take(6) {
                        ui.label(RichText::new(format!("• {n}")).color(MUTED));
                    }
                    let r = buttons(ui, "Replace");
                    if r.0 {
                        let (font, target) = (font.clone(), then_default.clone());
                        let ctx = ctx.clone();
                        run = Some(Box::new(move |app| app.install(&ctx, font, true, target)));
                    }
                    r
                }
                Dialog::Uninstall { family, warnings } => {
                    ui.heading(format!("Remove {}?", family.name));
                    for w in warnings {
                        ui.label(RichText::new(w).color(WARN));
                    }
                    let r = buttons(ui, "Remove");
                    if r.0 {
                        let (family, ctx) = (family.clone(), ctx.clone());
                        run = Some(Box::new(move |app| app.uninstall(&ctx, family)));
                    }
                    r
                }
                Dialog::CloseIde { target, sel } => {
                    ui.heading(format!("Close {} first", target.label));
                    ui.label("It overwrites the setting on exit.");
                    let r = buttons(ui, "Set anyway");
                    if r.0 {
                        let (target, sel, ctx) = (target.clone(), sel.clone(), ctx.clone());
                        run = Some(Box::new(move |app| {
                            app.set_default(&ctx, target, sel, true)
                        }));
                    }
                    r
                }
                Dialog::Undo { target, current } => {
                    ui.heading("The value was changed outside Fontly");
                    ui.label(format!(
                        "{} now uses: {}. Overwrite it with the value from before Fontly?",
                        target.label,
                        current.as_deref().unwrap_or("(nothing)")
                    ));
                    let r = buttons(ui, "Overwrite");
                    if r.0 {
                        let target = target.clone();
                        run = Some(Box::new(move |app| app.undo_default(&target, true)));
                    }
                    r
                }
                Dialog::SystemFont { family } => {
                    ui.heading(format!("Use {family} for Windows?"));
                    ui.label(RichText::new(SYSTEM_WARNING).color(WARN));
                    ui.label(
                        RichText::new("Windows will ask for administrator permission.")
                            .color(MUTED),
                    );
                    let r = buttons(ui, "Change Windows font");
                    if r.0 {
                        let (family, ctx) = (family.clone(), ctx.clone());
                        run = Some(Box::new(move |app| {
                            app.system_font(&ctx, Some(family), false)
                        }));
                    }
                    r
                }
                Dialog::SystemUndo { remove_copied } => {
                    let mut remove = *remove_copied;
                    ui.heading("Restore the Windows font?");
                    ui.checkbox(&mut remove, "Also remove the copied font");
                    ui.label(RichText::new("Sign out and back in afterwards.").color(MUTED));
                    let r = buttons(ui, "Restore");
                    if r.0 {
                        let ctx = ctx.clone();
                        run = Some(Box::new(move |app| app.system_font(&ctx, None, remove)));
                    } else if remove != *remove_copied {
                        run = Some(Box::new(move |app| {
                            app.dialog = Some(Dialog::SystemUndo {
                                remove_copied: remove,
                            })
                        }));
                    }
                    r
                }
            };
            if ok || cancel {
                keep = false;
            }
        });
        if modal.should_close() {
            keep = false;
        }
        if keep {
            self.dialog = Some(dialog);
        }
        if let Some(f) = run {
            f(self);
        }
    }

    pub(super) fn undo_default(&mut self, target: &crate::targets::Target, force: bool) {
        match defaults::undo(&self.paths, target, force) {
            Ok(defaults::Undo::Done) => {
                self.notice = Some((true, format!("{} restored", target.label)))
            }
            Ok(defaults::Undo::Changed { current }) => {
                self.dialog = Some(Dialog::Undo {
                    target: target.clone(),
                    current,
                });
            }
            Err(e) => self.notice = Some((false, e)),
        }
        self.defaults = crate::store::load_json(&self.paths.defaults).unwrap_or_default();
    }

    /// `Some(family)` applies, `None` restores; the work runs in an elevated copy of Fontly.
    #[allow(unused_variables)]
    pub(super) fn system_font(
        &mut self,
        ctx: &egui::Context,
        family: Option<String>,
        remove_copied: bool,
    ) {
        #[cfg(feature = "system-font")]
        {
            let paths = self.paths.clone();
            let label = if family.is_some() {
                "Changing the Windows font"
            } else {
                "Restoring the Windows font"
            };
            self.jobs.start(ctx, label.into(), move |_| {
                use crate::sysfont::Cmd;
                // Resolved here, as the signed-in user; the elevated copy may be another account.
                let home = crate::paths::home();
                let cmd = match &family {
                    Some(f) => Cmd::Apply {
                        family: f.clone(),
                        home,
                        files: crate::sysfont::user_files(&crate::reg::WinReg, f),
                    },
                    None => Cmd::Restore {
                        home,
                        remove_copied,
                    },
                };
                let args = crate::sysfont::cli_args(&cmd);
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let err_file = paths.backups.join("system-font-error.txt");
                let _ = std::fs::remove_file(&err_file);
                match crate::sysfont::run_elevated(&refs)? {
                    0 => Ok(match family {
                        Some(f) => format!("Windows will use {f} after you sign out and back in"),
                        None => "Windows font restored. Sign out and back in to see it.".into(),
                    }),
                    _ => Err(std::fs::read_to_string(&err_file)
                        .unwrap_or_else(|_| "The change failed".into())),
                }
            });
        }
    }
}
