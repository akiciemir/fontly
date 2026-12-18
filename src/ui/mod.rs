//! The Fontly window: tabs on the left, list in the middle, detail panel on the right, jobs below.

mod compare;
mod defaults_tab;
mod detail;
mod dialogs;
mod discover;
mod installed_tab;
mod jobs;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::{Color32, Frame, Margin, RichText, TextureHandle, Ui};

use crate::catalog::{self, CatalogFont, Category, Source};
use crate::defaults::{self, Defaults};
use crate::install::{self, InstallError};
use crate::installed::{self, Family, Scope};
use crate::paths::Paths;
use crate::preview::{self, Key, Lru, Worker};
use crate::reg::WinReg;
use crate::store::{self, FontlyInstalls, Settings};
use crate::targets::{self, Kind, Target};
use crate::{fontfile, net};

pub(crate) const ACCENT: Color32 = Color32::from_rgb(0x5a, 0xb0, 0xff);
pub(crate) const MUTED: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xa2);
pub(crate) const GOOD: Color32 = Color32::from_rgb(0x6c, 0xcb, 0x7a);
pub(crate) const BAD: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);
pub(crate) const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x4c);
const BG: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
const SIDE: Color32 = Color32::from_rgb(0x25, 0x26, 0x2a);
const TEXT: [u8; 4] = [0xe8, 0xe8, 0xec, 0xff];
const DEBOUNCE: Duration = Duration::from_millis(150);
const PREVIEW_RETRY: Duration = Duration::from_secs(30);
pub(crate) const MAX_COMPARE: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Discover,
    Installed,
    Compare,
    Defaults,
}

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Tab::Discover => "discover",
            Tab::Installed => "installed",
            Tab::Compare => "compare",
            Tab::Defaults => "defaults",
        }
    }

    fn from_name(s: &str) -> Self {
        match s {
            "installed" => Tab::Installed,
            "compare" => Tab::Compare,
            "defaults" => Tab::Defaults,
            _ => Tab::Discover,
        }
    }
}

/// A font the user picked: from the online catalog (by id) or installed (by family name).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sel {
    Catalog(String),
    Installed(String),
}

/// Where a preview line's glyphs come from.
#[derive(Clone, Debug)]
pub enum Src {
    File {
        path: PathBuf,
        index: u32,
    },
    Catalog {
        id: String,
        weight: u16,
        style: String,
    },
}

pub enum Dialog {
    Replace {
        font: CatalogFont,
        names: Vec<String>,
        then_default: Option<Target>,
    },
    Uninstall {
        family: Family,
        warnings: Vec<String>,
    },
    CloseIde {
        target: Target,
        sel: Sel,
    },
    Undo {
        target: Target,
        current: Option<String>,
    },
    SystemFont {
        family: String,
    },
    SystemUndo {
        remove_copied: bool,
    },
}

enum Msg {
    Catalog(Result<Vec<CatalogFont>, String>),
    Installed(Vec<Family>),
    PreviewFiles(String, Result<(PathBuf, Option<PathBuf>), String>),
    Dialog(Dialog),
}

type PreviewFiles = Result<(PathBuf, Option<PathBuf>), String>;

struct Previews {
    worker: Worker,
    textures: Lru<Key, TextureHandle>,
    pending: HashSet<Key>,
    failed: HashSet<Key>,
    /// Catalog preview files by `id-weight-style`; missing while being fetched.
    catalog: HashMap<String, PreviewFiles>,
    /// When a catalog preview fetch failed; it is tried again after `PREVIEW_RETRY`.
    catalog_failed_at: HashMap<String, Instant>,
    fetching: HashSet<String>,
    changed_at: Instant,
}

pub struct FontlyApp {
    paths: Paths,
    settings: Settings,
    saved_settings: Settings,
    tab: Tab,
    catalog: Option<Result<Vec<CatalogFont>, String>>,
    installed: Option<Vec<Family>>,
    fontly: FontlyInstalls,
    defaults: Defaults,
    targets: Vec<Target>,
    search: String,
    category: Option<Category>,
    selected: Option<Sel>,
    compare: Vec<Sel>,
    detail_wght: f32,
    /// Characters and Turkish coverage of the selected font.
    info: Option<(Sel, Vec<char>, bool)>,
    jobs: jobs::Jobs,
    previews: Previews,
    dialog: Option<Dialog>,
    notice: Option<(bool, String)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl FontlyApp {
    pub fn new(ctx: &egui::Context, paths: Paths) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| s.animation_time = 0.18);
        let settings: Settings = store::load_json(&paths.settings).unwrap_or_default();
        let (tx, rx) = channel();
        let mut app = Self {
            tab: Tab::from_name(&settings.last_tab),
            saved_settings: settings.clone(),
            settings,
            catalog: None,
            installed: None,
            fontly: store::load_json(&paths.installed_by_fontly).unwrap_or_default(),
            defaults: store::load_json(&paths.defaults).unwrap_or_default(),
            targets: targets::discover(&targets::Env::from_env()),
            search: String::new(),
            category: None,
            selected: None,
            compare: Vec::new(),
            detail_wght: 400.0,
            info: None,
            jobs: jobs::Jobs::default(),
            previews: Previews {
                worker: Worker::spawn(ctx.clone()),
                textures: Lru::new(preview::TEXTURE_CAP),
                pending: HashSet::new(),
                failed: HashSet::new(),
                catalog_failed_at: HashMap::new(),
                catalog: HashMap::new(),
                fetching: HashSet::new(),
                changed_at: Instant::now() - DEBOUNCE,
            },
            dialog: None,
            notice: None,
            tx,
            rx,
            paths,
        };
        app.load_catalog(ctx);
        app.rescan(ctx);
        app
    }

    fn load_catalog(&self, ctx: &egui::Context) {
        let (tx, paths, ctx) = (self.tx.clone(), self.paths.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Catalog(catalog::load(&paths, &net::get_text)));
            ctx.request_repaint();
        });
    }

    fn rescan(&mut self, ctx: &egui::Context) {
        self.fontly = store::load_json(&self.paths.installed_by_fontly).unwrap_or_default();
        self.defaults = store::load_json(&self.paths.defaults).unwrap_or_default();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let cache = self.paths.cache.join("installed.json");
        let fontly = self.fontly.fonts.clone();
        std::thread::spawn(move || {
            let fams = installed::scan(&WinReg, &installed::windir(), &cache, &fontly);
            let _ = tx.send(Msg::Installed(fams));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Catalog(c) => self.catalog = Some(c),
                Msg::Installed(f) => self.installed = Some(f),
                Msg::PreviewFiles(k, r) => {
                    self.previews.fetching.remove(&k);
                    if r.is_err() {
                        self.previews
                            .catalog_failed_at
                            .insert(k.clone(), Instant::now());
                    }
                    self.previews.catalog.insert(k, r);
                }
                Msg::Dialog(d) => self.dialog = Some(d),
            }
        }
        for (key, line) in self.previews.worker.poll() {
            self.previews.pending.remove(&key);
            match line {
                Ok(l) => {
                    let img =
                        egui::ColorImage::from_rgba_unmultiplied([l.width, l.height], &l.rgba);
                    let tex = ctx.load_texture("preview", img, egui::TextureOptions::LINEAR);
                    self.previews.textures.put(key, tex);
                }
                Err(_) => {
                    self.previews.failed.insert(key);
                }
            }
        }
        if self.jobs.poll() {
            self.rescan(ctx);
        }
    }

    fn save_settings(&mut self) {
        self.settings.last_tab = self.tab.name().to_string();
        let idle = self.previews.changed_at.elapsed() > Duration::from_secs(1);
        if self.settings != self.saved_settings && idle {
            let _ = store::save_json(&self.paths.settings, &self.settings);
            self.saved_settings = self.settings.clone();
        }
    }

    // ---------- lookups ----------

    fn catalog_fonts(&self) -> &[CatalogFont] {
        match &self.catalog {
            Some(Ok(c)) => c,
            _ => &[],
        }
    }

    fn catalog_font(&self, id: &str) -> Option<&CatalogFont> {
        self.catalog_fonts().iter().find(|f| f.id == id)
    }

    fn family(&self, name: &str) -> Option<&Family> {
        self.installed.as_ref()?.iter().find(|f| f.name == name)
    }

    /// The installed family behind a catalog entry, if any.
    fn installed_for(&self, font: &CatalogFont) -> Option<&Family> {
        let fams = self.installed.as_ref()?;
        match font.source {
            Source::Nerd { .. } => {
                let want = format!("{}nerdfont", catalog::google_folder(&font.family));
                fams.iter()
                    .find(|f| catalog::google_folder(&f.name).starts_with(&want))
            }
            _ => fams
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(&font.family)),
        }
    }

    fn category_of(&self, family: &str) -> Option<Category> {
        self.catalog_fonts()
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case(family))
            .map(|f| f.category)
    }

    /// The face shown for an installed family: regular weight, upright, if there is one.
    fn main_face(fam: &Family) -> Option<&(PathBuf, fontfile::Face)> {
        fam.faces
            .iter()
            .min_by_key(|(_, f)| (f.italic, (i32::from(f.weight) - 400).abs()))
    }

    fn main_src(&self, sel: &Sel) -> Option<Src> {
        match sel {
            Sel::Installed(name) => {
                let (path, face) = Self::main_face(self.family(name)?)?;
                Some(Src::File {
                    path: path.clone(),
                    index: face.index,
                })
            }
            Sel::Catalog(id) => {
                let font = self.catalog_font(id)?;
                let font = match font.source {
                    Source::Nerd { .. } => catalog::nerd_base(&font.family, self.catalog_fonts())?,
                    _ => font,
                };
                let weight = if font.weights.contains(&400) {
                    400
                } else {
                    *font.weights.first()?
                };
                let style = if font.styles.iter().any(|s| s == "normal") {
                    "normal"
                } else {
                    font.styles.first()?
                };
                Some(Src::Catalog {
                    id: font.id.clone(),
                    weight,
                    style: style.to_string(),
                })
            }
        }
    }

    fn sel_name(&self, sel: &Sel) -> String {
        match sel {
            Sel::Installed(n) => n.clone(),
            Sel::Catalog(id) => self
                .catalog_font(id)
                .map_or_else(|| id.clone(), |f| f.family.clone()),
        }
    }

    // ---------- previews ----------

    /// Resolves a source to a file on disk, starting a download for catalog previews when needed.
    /// Catalog previews give two files (latin, latin-ext) used together as a fallback chain.
    fn resolve(
        &mut self,
        ctx: &egui::Context,
        src: &Src,
    ) -> Option<Result<Vec<(PathBuf, u32)>, String>> {
        match src {
            Src::File { path, index } => Some(Ok(vec![(path.clone(), *index)])),
            Src::Catalog { id, weight, style } => {
                let key = format!("{id}-{weight}-{style}");
                match self.previews.catalog.get(&key) {
                    Some(Ok((latin, ext))) => Some(Ok(std::iter::once(latin.clone())
                        .chain(ext.clone())
                        .map(|p| (p, 0))
                        .collect())),
                    Some(Err(_))
                        if self
                            .previews
                            .catalog_failed_at
                            .get(&key)
                            .is_some_and(|t| t.elapsed() > PREVIEW_RETRY) =>
                    {
                        // A network hiccup must not hide the preview for the whole session.
                        self.previews.catalog.remove(&key);
                        self.previews.catalog_failed_at.remove(&key);
                        ctx.request_repaint();
                        None
                    }
                    Some(Err(e)) => Some(Err(e.clone())),
                    None => {
                        if !self.previews.fetching.contains(&key)
                            && self.previews.fetching.len() < 6
                        {
                            self.previews.fetching.insert(key.clone());
                            let (tx, paths, ctx) =
                                (self.tx.clone(), self.paths.clone(), ctx.clone());
                            let (id, weight, style) = (id.clone(), *weight, style.clone());
                            std::thread::spawn(move || {
                                let r = fetch_preview(&paths, &id, weight, &style);
                                let _ = tx.send(Msg::PreviewFiles(key, r));
                                ctx.request_repaint();
                            });
                        }
                        None
                    }
                }
            }
        }
    }

    /// Draws one preview line, or keeps its space while it is being drawn.
    fn preview(&mut self, ui: &mut Ui, src: &Src, text: &str, px: f32, wght: Option<f32>) {
        let height = (px * 1.35).ceil();
        let files = match self.resolve(ui.ctx(), src) {
            Some(Ok(f)) => f,
            Some(Err(_)) => {
                ui.add_sized(
                    [ui.available_width(), height],
                    egui::Label::new(RichText::new("No preview").color(MUTED)),
                );
                return;
            }
            None => {
                ui.allocate_space(egui::vec2(ui.available_width(), height));
                return;
            }
        };
        let font_id = files
            .iter()
            .map(|(p, _)| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join("|");
        let key = Key::new(&font_id, files[0].1, text, px, wght);
        if let Some(tex) = self.previews.textures.get(&key) {
            let size = tex.resolution_vec2();
            ui.image((tex.id(), size));
            return;
        }
        if self.previews.failed.contains(&key) {
            ui.add_sized(
                [ui.available_width(), height],
                egui::Label::new(RichText::new("No preview").color(MUTED)),
            );
            return;
        }
        ui.allocate_space(egui::vec2(ui.available_width(), height));
        let waited = self.previews.changed_at.elapsed();
        if waited < DEBOUNCE {
            ui.ctx().request_repaint_after(DEBOUNCE - waited);
            return;
        }
        if self.previews.pending.contains(&key) {
            return;
        }
        self.previews.pending.insert(key.clone());
        self.previews.worker.request(key, files, wght, TEXT);
    }

    // ---------- actions ----------

    fn install(
        &mut self,
        ctx: &egui::Context,
        font: CatalogFont,
        overwrite: bool,
        then_default: Option<Target>,
    ) {
        let label = install_label(&font.family);
        if self.jobs.running(&label) {
            return;
        }
        let (paths, tx) = (self.paths.clone(), self.tx.clone());
        self.jobs.start(ctx, label, move |p| {
            let progress = |d, t| p.set(d, t);
            match install::install_catalog_font(
                &font,
                &paths,
                &mut WinReg,
                overwrite,
                &progress,
                &p.cancel,
            ) {
                Ok(rec) => match then_default {
                    Some(t) => {
                        let family =
                            installed_family(&rec.files).unwrap_or_else(|| rec.family.clone());
                        defaults::apply(&paths, &t, &family)?;
                        Ok(format!(
                            "{} installed and set as default in {}",
                            rec.family, t.label
                        ))
                    }
                    None => Ok(format!("{} installed", rec.family)),
                },
                Err(InstallError::Conflict(names)) => {
                    let _ = tx.send(Msg::Dialog(Dialog::Replace {
                        font,
                        names,
                        then_default,
                    }));
                    Ok(String::new())
                }
                Err(InstallError::Other(e)) => Err(e),
            }
        });
    }

    fn ask_uninstall(&mut self, family: Family) {
        let mut warnings = Vec::new();
        if family.scope != Scope::Fontly {
            warnings.push("Fontly did not install this font. Remove it anyway?".to_string());
        }
        let uses = defaults::uses_family(&self.defaults, &family.name);
        if !uses.is_empty() {
            let labels: Vec<String> = uses
                .iter()
                .map(|id| {
                    self.targets
                        .iter()
                        .find(|t| &t.id == id)
                        .map_or(id.clone(), |t| t.label.clone())
                })
                .collect();
            warnings.push(format!(
                "This font is the default in: {}.",
                labels.join(", ")
            ));
        }
        self.dialog = Some(Dialog::Uninstall { family, warnings });
    }

    fn uninstall(&mut self, ctx: &egui::Context, family: Family) {
        let dir = install::user_fonts_dir();
        let files = install::user_files(family.faces.iter().map(|(p, _)| p.as_path()), &dir);
        let name = family.name.clone();
        if files.is_empty() {
            self.notice = Some((
                false,
                format!("{name} has no files in the per-user fonts folder"),
            ));
            return;
        }
        let paths = self.paths.clone();
        self.jobs.start(ctx, format!("Removing {name}"), move |_| {
            install::deactivate(&files);
            let delayed = install::unregister(&files, &dir, &mut WinReg)?;
            store::update_json(&paths.installed_by_fontly, |all: &mut FontlyInstalls| {
                all.fonts
                    .retain(|r| !r.files.iter().any(|f| files.contains(f)));
            })?;
            Ok(if delayed.is_empty() {
                format!("{name} removed")
            } else {
                format!("{name} removed. Some files are in use and will be removed after restart.")
            })
        });
    }

    /// Makes `sel` the default in `target`, installing it first when it is not on this PC.
    fn set_default(&mut self, ctx: &egui::Context, target: Target, sel: Sel, checked_ide: bool) {
        if let (Kind::JetBrains { product }, false) = (&target.kind, checked_ide)
            && targets::jetbrains::ide_running(product)
        {
            self.dialog = Some(Dialog::CloseIde { target, sel });
            return;
        }
        let family = match &sel {
            Sel::Installed(name) => Some(name.clone()),
            Sel::Catalog(id) => {
                let Some(font) = self.catalog_font(id).cloned() else {
                    return;
                };
                match self.installed_for(&font) {
                    Some(f) => Some(f.name.clone()),
                    None => {
                        self.install(ctx, font, false, Some(target));
                        return;
                    }
                }
            }
        };
        if let Some(family) = family {
            self.notice = Some(match defaults::apply(&self.paths, &target, &family) {
                Ok(()) => (
                    true,
                    format!("{family} is now the default in {}", target.label),
                ),
                Err(e) => (false, e),
            });
            self.defaults = store::load_json(&self.paths.defaults).unwrap_or_default();
        }
    }

    // ---------- layout ----------

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("Fontly").size(20.0).strong());
        ui.add_space(12.0);
        for (tab, label) in [
            (Tab::Discover, "Discover"),
            (Tab::Installed, "Installed"),
            (Tab::Compare, "Compare"),
            (Tab::Defaults, "Defaults"),
        ] {
            let text = if tab == Tab::Compare && !self.compare.is_empty() {
                format!("{label} ({})", self.compare.len())
            } else {
                label.to_string()
            };
            ui.selectable_value(&mut self.tab, tab, text);
        }
    }

    /// Search, category, preview text and size; shared by Discover and Installed.
    fn filters(&mut self, ui: &mut Ui, nerd: bool) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width(180.0),
            );
            let label = match self.category {
                None => "All",
                Some(c) => category_label(c),
            };
            egui::ComboBox::from_id_salt("category")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.category, None, "All");
                    let mut cats = vec![
                        Category::Sans,
                        Category::Serif,
                        Category::Mono,
                        Category::Display,
                        Category::Handwriting,
                    ];
                    if nerd {
                        cats.push(Category::Nerd);
                    }
                    for c in cats {
                        ui.selectable_value(&mut self.category, Some(c), category_label(c));
                    }
                });
            let text = ui.add(
                egui::TextEdit::singleline(&mut self.settings.preview_text)
                    .hint_text("Preview text")
                    .desired_width(ui.available_width() - 150.0),
            );
            let size =
                ui.add(egui::Slider::new(&mut self.settings.preview_size, 8.0..=96.0).integer());
            if text.changed() || size.changed() {
                self.previews.changed_at = Instant::now();
            }
        });
    }

    fn matches(&self, family: &str, category: Option<Category>) -> bool {
        let q = self.search.trim().to_lowercase();
        (q.is_empty() || family.to_lowercase().contains(&q))
            && (self.category.is_none() || self.category == category)
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        egui::Panel::bottom("jobs")
            .frame(
                Frame::new()
                    .fill(SIDE)
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| {
                if let Some((ok, msg)) = self.notice.clone().filter(|_| !self.jobs.busy()) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(msg).color(if ok { GOOD } else { BAD }));
                        if ui.small_button("✕").clicked() {
                            self.notice = None;
                        }
                    });
                } else {
                    self.jobs.bar(ui);
                }
            });
        egui::Panel::left("tabs")
            .exact_size(170.0)
            .resizable(false)
            .frame(Frame::new().fill(SIDE).inner_margin(Margin::same(12)))
            .show(ui, |ui| self.sidebar(ui));
        if matches!(self.tab, Tab::Discover | Tab::Installed) && self.selected.is_some() {
            egui::Panel::right("detail")
                .exact_size(440.0)
                .resizable(false)
                .frame(Frame::new().fill(SIDE).inner_margin(Margin::same(14)))
                .show(ui, |ui| self.detail(ui));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(14)))
            .show(ui, |ui| match self.tab {
                Tab::Discover => self.discover(ui),
                Tab::Installed => self.installed_tab(ui),
                Tab::Compare => self.compare_tab(ui),
                Tab::Defaults => self.defaults_tab(ui),
            });
        self.dialogs(&ctx);
        self.save_settings();
    }
}

impl eframe::App for FontlyApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

pub(crate) fn category_label(c: Category) -> &'static str {
    match c {
        Category::Sans => "Sans",
        Category::Serif => "Serif",
        Category::Mono => "Mono",
        Category::Display => "Display",
        Category::Handwriting => "Handwriting",
        Category::Nerd => "Nerd Fonts",
        Category::Other => "Other",
    }
}

/// The job label of an install; also how the Install button knows its own job is running.
fn install_label(family: &str) -> String {
    format!("Installing {family}")
}

/// The family name Windows will know the installed files by.
fn installed_family(files: &[PathBuf]) -> Option<String> {
    let data = std::fs::read(files.first()?).ok()?;
    fontfile::read_faces(&data)
        .ok()?
        .into_iter()
        .next()
        .map(|f| f.family)
}

/// Downloads the latin and latin-ext preview files of one weight and style into `cache/previews`.
fn fetch_preview(
    paths: &Paths,
    id: &str,
    weight: u16,
    style: &str,
) -> Result<(PathBuf, Option<PathBuf>), String> {
    let dir = &paths.previews;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // shortcut: the detail file is cached forever; delete cache/previews to pick up new font versions.
    let detail_path = dir.join(format!("{id}.json"));
    let detail = match std::fs::read_to_string(&detail_path) {
        Ok(t) => t,
        Err(_) => {
            let t = net::get_text(&catalog::detail_url(id))?;
            let _ = std::fs::write(&detail_path, &t);
            t
        }
    };
    let urls = catalog::preview_urls(&detail, weight, style);
    let mut latin = None;
    let mut ext = None;
    for url in urls {
        let sub = if url.contains("/latin-ext-") {
            "latin-ext"
        } else {
            "latin"
        };
        let dest = dir.join(format!("{id}-{weight}-{style}-{sub}.ttf"));
        if !dest.exists() {
            net::download(
                &url,
                &dest,
                fontfile::is_font,
                &|_, _| {},
                &AtomicBool::new(false),
            )?;
        }
        if sub == "latin" {
            latin = Some(dest)
        } else {
            ext = Some(dest)
        }
    }
    match (latin, ext) {
        (Some(l), e) => Ok((l, e)),
        (None, Some(e)) => Ok((e, None)),
        (None, None) => Err("no preview".into()),
    }
}
