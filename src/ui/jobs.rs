//! Background work (downloads, installs) shown in the bottom bar with progress and Cancel.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

use egui::{RichText, Ui};

use super::{BAD, GOOD, MUTED};

pub struct Progress {
    done: AtomicU64,
    /// 0 when the size is unknown.
    total: AtomicU64,
    pub cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

impl Progress {
    pub fn set(&self, done: u64, total: Option<u64>) {
        self.done.store(done, Ordering::Relaxed);
        self.total.store(total.unwrap_or(0), Ordering::Relaxed);
        self.ctx.request_repaint();
    }
}

struct Job {
    label: String,
    progress: Arc<Progress>,
    rx: Receiver<Result<String, String>>,
}

#[derive(Default)]
pub struct Jobs {
    active: Vec<Job>,
    /// Last finished job: success flag and message.
    pub message: Option<(bool, String)>,
}

impl Jobs {
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        label: String,
        f: impl FnOnce(&Progress) -> Result<String, String> + Send + 'static,
    ) {
        let progress = Arc::new(Progress {
            done: AtomicU64::new(0),
            total: AtomicU64::new(0),
            cancel: Arc::new(AtomicBool::new(false)),
            ctx: ctx.clone(),
        });
        let (tx, rx) = channel();
        let p = progress.clone();
        std::thread::spawn(move || {
            let r = f(&p);
            let _ = tx.send(r);
            p.ctx.request_repaint();
        });
        self.message = None;
        self.active.push(Job {
            label,
            progress,
            rx,
        });
    }

    pub fn busy(&self) -> bool {
        !self.active.is_empty()
    }

    /// True while a job with exactly this label runs, so its button can stay disabled.
    pub fn running(&self, label: &str) -> bool {
        self.active.iter().any(|j| j.label == label)
    }

    /// True when at least one job finished this frame.
    pub fn poll(&mut self) -> bool {
        let mut finished = false;
        self.active.retain(|j| match j.rx.try_recv() {
            Ok(r) => {
                finished = true;
                match r {
                    Ok(m) if m.is_empty() => {}
                    Ok(m) => self.message = Some((true, m)),
                    Err(e) => self.message = Some((false, e)),
                }
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                finished = true;
                self.message = Some((false, format!("{} stopped unexpectedly", j.label)));
                false
            }
        });
        finished
    }

    pub fn bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(job) = self.active.first() {
                ui.spinner();
                ui.label(&job.label);
                let done = job.progress.done.load(Ordering::Relaxed);
                let total = job.progress.total.load(Ordering::Relaxed);
                if total > 0 {
                    ui.add(
                        egui::ProgressBar::new(done as f32 / total as f32)
                            .desired_width(180.0)
                            .show_percentage(),
                    );
                } else if done > 0 {
                    ui.label(RichText::new(format!("{} KB", done / 1024)).color(MUTED));
                }
                if self.active.len() > 1 {
                    ui.label(
                        RichText::new(format!("+{} more", self.active.len() - 1)).color(MUTED),
                    );
                }
                if ui.button("Cancel").clicked() {
                    for j in &self.active {
                        j.progress.cancel.store(true, Ordering::Relaxed);
                    }
                }
            } else if let Some((ok, msg)) = &self.message {
                ui.label(RichText::new(msg).color(if *ok { GOOD } else { BAD }));
                if ui.small_button("✕").clicked() {
                    self.message = None;
                }
            } else {
                ui.label(RichText::new("Ready").color(MUTED));
            }
        });
    }
}
