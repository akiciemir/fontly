#![windows_subsystem = "windows"]

fn main() {
    #[cfg(feature = "system-font")]
    {
        let args: Vec<String> = std::env::args().collect();
        if args.get(1).map(String::as_str) == Some("--system-font") {
            // The elevated helper: does one registry job and exits.
            std::process::exit(fontly::sysfont::run_cli(&args[2..]));
        }
    }
    if !fontly::instance::claim() {
        return;
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Fontly")
        .with_app_id("fontly")
        .with_inner_size([1080.0, 700.0])
        .with_min_inner_size([820.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Fontly",
        options,
        Box::new(|cc| {
            fontly::instance::set_context(&cc.egui_ctx);
            Ok(Box::new(fontly::ui::FontlyApp::new(
                &cc.egui_ctx,
                fontly::paths::Paths::from_env(),
            )))
        }),
    );
}
