#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::rc::Rc;

use eframe::NativeOptions;
use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::icon_data::from_png_bytes;
use media_app::{App, Backend, Runtime, SettingsStore};
use media_core::log;
use media_core::storage::app_paths;
use media_core::storage::settings::AppSettings;

const TITLE: &str = "Media Detector";

fn options() -> Result<NativeOptions, Box<dyn Error>> {
    let icon = from_png_bytes(include_bytes!("../assets/app.png"))?;
    let mut graphics = WgpuSetupCreateNew::without_display_handle();
    // A window of text needs no gaming card.
    graphics.power_preference = wgpu::PowerPreference::LowPower;
    Ok(NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(icon)
            .with_inner_size([640.0, 660.0])
            .with_min_inner_size([560.0, 560.0]),
        wgpu_options: WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(graphics),
            ..WgpuConfiguration::default()
        },
        centered: true,
        ..NativeOptions::default()
    })
}

fn run(runtime: &Rc<Runtime<App>>) -> Result<(), Box<dyn Error>> {
    let settings = SettingsStore::new(
        AppSettings::load(),
        app_paths::data_root().join("settings.json"),
    );
    log::init_file();
    let runtime = runtime.clone();
    let result = eframe::run_native(
        TITLE,
        options()?,
        Box::new(|creation| {
            Ok(Box::new(App::new(
                creation,
                runtime,
                settings,
                Backend::live(),
            )))
        }),
    );
    Ok(result?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let runtime = Rc::new(Runtime::new()?);
    let result = run(&runtime);
    runtime.shutdown();
    // There is no console to print this to.
    if let Err(error) = &result {
        log::error("ui", &format!("the window could not open: {error}"));
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(TITLE)
            .set_description(format!("The window could not open.\n\n{error}"))
            .show();
    }
    result
}
