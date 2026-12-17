#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Code for Windows-only features (C builds, updates, window buttons) sits unused in the web build.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

mod backup;
mod calc;
mod device;
mod files;
mod host;
mod link;
mod rt;
mod settings;
mod tokens;
mod ui;

#[cfg(not(target_arch = "wasm32"))]
mod driver;
#[cfg(not(target_arch = "wasm32"))]
mod selftest;
#[cfg(not(target_arch = "wasm32"))]
mod update;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(not(target_arch = "wasm32"))]
mod win;
#[cfg(target_arch = "wasm32")]
use web::{driver, win};

use std::path::PathBuf;

/// The web build runs in the page's <canvas id="rustyti">.
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let Some(canvas) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("rustyti")).and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else { return };
        let logo = logo();
        let started = eframe::WebRunner::new().start(canvas, eframe::WebOptions::default(), Box::new(move |cc| Ok(Box::new(ui::App::new(cc, logo))))).await;
        if let (Err(e), Some(doc)) = (started, web_sys::window().and_then(|w| w.document())) {
            if let Some(el) = doc.get_element_by_id("loading") {
                el.set_text_content(Some(&format!("RustyTI couldn't start: {e:?}")));
            }
        }
        if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("loading")) {
            el.remove();
        }
    });
}

pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("RustyTI")
}

fn logo() -> (u32, u32, Vec<u8>) {
    let mut dec = png::Decoder::new(&include_bytes!("../assets/rustyti.png")[..]);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = dec.read_info().expect("bundled logo");
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("bundled logo");
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--bind-driver") {
        std::process::exit(driver::bind_cli(args.get(i + 1).map_or("", |s| s.as_str())));
    }
    // Used by the installer: exit code 1 when a plugged-in calculator has no WinUSB driver yet.
    if args.iter().any(|a| a == "--needs-driver") {
        std::process::exit(driver::ti_ports().iter().any(|p| !p.is_winusb()) as i32);
    }
    // Used by the installer: set up WinUSB for every calculator that's plugged in and lacks a driver.
    if args.iter().any(|a| a == "--bind-all") {
        let code = driver::ti_ports().iter().filter(|p| !p.is_winusb()).map(|p| driver::bind_cli(&p.instance_id)).max().unwrap_or(0);
        std::process::exit(code);
    }
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(match rt::block_on(selftest::run()) {
            Ok(()) => {
                println!("SELFTEST PASSED");
                0
            }
            Err(e) => {
                println!("SELFTEST FAILED: {e}");
                1
            }
        });
    }
    let _ = std::fs::create_dir_all(data_dir());
    let log = data_dir().join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write(&log, format!("RustyTI {} crashed\n{info}\n", env!("CARGO_PKG_VERSION")));
    }));
    let files: Vec<PathBuf> = args.iter().skip(1).filter(|a| !a.starts_with("--")).map(PathBuf::from).filter(|p| p.is_file()).collect();
    let (w, h, rgba) = logo();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RustyTI")
            .with_inner_size([1120.0, 700.0])
            .with_min_inner_size([760.0, 480.0])
            .with_decorations(false)
            .with_drag_and_drop(true)
            .with_icon(eframe::egui::IconData { width: w, height: h, rgba: rgba.clone() }),
        ..Default::default()
    };
    eframe::run_native(
        "RustyTI",
        options,
        Box::new(move |cc| {
            let mut app = ui::App::new(cc, (w, h, rgba));
            if !files.is_empty() {
                app.open_files(files);
            }
            Ok(Box::new(app))
        }),
    )
}
