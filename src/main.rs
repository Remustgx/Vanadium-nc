//! VANADIUM NC — industrial-style milling machine control for GRBL 1.1 and grblHAL.

#[macro_use]
mod i18n;
mod calib;
mod config;
mod core;
mod gcode;
mod keys;
mod link;
mod protocol;
mod report;
mod update;
mod routines;
mod sim;
mod theme;
mod touch;
mod ui;
mod vps;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1260.0, 740.0])
        .with_title("VANADIUM NC")
        .with_app_id("vanadium-nc");
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/vanadium-icone-sombre.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "VANADIUM NC",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(ui::App::new(cc)))
        }),
    )
}
