#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use CodeForChristmas::app;

fn main() -> eframe::Result {

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([400.0, 300.0])
            .with_min_inner_size([300.0, 220.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_has_shadow(false)
            /*
            .with_icon(
                eframe::icon_data::from_png_bytes(
                    &include_bytes!("../assets/icon-512x512.png")[..],
                )
                    .expect("Failed to load icon"),
            )
             */,
        ..Default::default()
    };
    eframe::run_native(
        "Code For Christmas",
        native_options,
        Box::new(|cc| Ok(Box::new(app::ChristmasApp::new(cc)))),
    )
}
