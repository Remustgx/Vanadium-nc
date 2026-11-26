//! GRBL — commande de fraiseuse inspirée de une commande industrielle, pour GRBL 1.1.

#[macro_use]
mod i18n;
mod config;
mod gcode;
mod keys;
mod link;
mod protocol;
mod routines;
mod sim;
mod theme;
mod touch;
mod ui;
mod vps;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1260.0, 740.0])
            .with_title("GRBL — Commande style industriel"),
        ..Default::default()
    };
    eframe::run_native("grbl-sender", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}
