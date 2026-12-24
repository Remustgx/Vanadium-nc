//! VANADIUM NC — industrial-style milling machine control for GRBL 1.1 and grblHAL.
// Windows release: no console window next to the interface (#73).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod backup;
mod calib;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
mod config;
mod core;
mod drawing;
mod engrave;
#[cfg(not(target_arch = "wasm32"))]
mod exemples;
mod gcode;
mod help;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod help_pdf;
mod keys;
mod link;
#[cfg(not(target_arch = "wasm32"))]
mod mach3;
mod metal;
mod port_access;
mod protocol;
#[cfg(not(target_arch = "wasm32"))]
mod remote;
mod report;
mod routines;
mod shop;
mod sim;
mod theme;
mod touch;
mod ui;
mod update;
mod vps;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    // capture mode: every screen x axes x resolution into PNG files, then quit
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--capture") {
        let dir = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "captures".into());
        let dir_p = std::path::Path::new(&dir);
        // `--capture DIR demo`: a few screens with a program running; `tour`: images of the README, `help`: of the HELP
        match match args.get(i + 2).map(String::as_str) {
            Some("demo") => ui::shots::demo(dir_p),
            Some("tour") => ui::shots::tour(dir_p),
            Some("help") => ui::shots::help(dir_p),
            Some("vps") => ui::shots::vps(dir_p),
            _ => ui::shots::run(dir_p),
        } {
            Ok(r) => println!("{r}\nImages dans {dir}"),
            Err(e) => eprintln!("capture : {e}"),
        }
        return Ok(());
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1024.0, 600.0])
        .with_title("VANADIUM NC")
        .with_app_id("vanadium-nc");
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/vanadium-icone-sombre.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "VANADIUM NC",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(ui::App::new(cc)))
        }),
    )
}

/// Web test version: the app draws into the canvas "vanadium" of index.html.
#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast;
    let options = eframe::WebOptions::default();
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("vanadium"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("canvas #vanadium");
        let res = eframe::WebRunner::new()
            .start(
                canvas,
                options,
                Box::new(|cc| {
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    Ok(Box::new(ui::App::new(cc)))
                }),
            )
            .await;
        if let Some(l) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("loading"))
        {
            l.remove();
        }
        if let Err(e) = res {
            panic!("VANADIUM NC: {e:?}");
        }
    });
}
