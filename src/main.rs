#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod calc;
mod device;
mod driver;
mod files;
mod link;
mod settings;
mod tokens;
mod ui;
mod update;
mod win;

use std::path::PathBuf;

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

/// Exercises every calculator command against a connected calculator, using only a scratch program
/// named RTITEST that it creates and deletes again.
fn selftest() -> Result<(), String> {
    use nusb::MaybeFuture;
    let t = std::time::Instant::now();
    let step = |what: &str| println!("[{:>6} ms] {what}", t.elapsed().as_millis());
    let info = nusb::list_devices().wait().map_err(|e| e.to_string())?.find(|d| d.vendor_id() == link::TI_VID && d.product_id() == link::CE_PID).ok_or("no calculator on USB")?;
    step(&format!("found, driver {:?}", info.driver()));
    let mut c = calc::Calc::connect(&info).map_err(|e| e.to_string())?;
    step("connected");
    let p = c.params(&[calc::PID_PRODUCT_NAME, calc::PID_OS_VERSION, calc::PID_FREE_RAM, calc::PID_FREE_FLASH, calc::PID_BATTERY_ENOUGH]).map_err(|e| e.to_string())?;
    let mut keys: Vec<_> = p.iter().collect();
    keys.sort();
    for (k, v) in keys {
        step(&format!("param {k:04X} = {v:02X?} {:?}", String::from_utf8_lossy(v)));
    }
    let vars = c.list().map_err(|e| e.to_string())?;
    step(&format!("{} variables", vars.len()));
    for v in &vars {
        println!("    {:<10} {:<18} {:>6} B {}", v.name, files::kind_name(v.kind), v.size, if v.archived { "Archive" } else { "RAM" });
    }
    let px = c.screenshot().map_err(|e| e.to_string())?;
    step(&format!("screenshot {} bytes", px.len()));
    if let Some(v) = vars.iter().find(|v| matches!(v.kind, 0x05 | 0x06)) {
        let r = c.receive(v, &mut |_, _| {}).map_err(|e| format!("receive {}: {e}", v.name))?;
        step(&format!("received {} ({} bytes, header says {})", v.name, r.data.len(), v.size));
    }
    let leftovers: Vec<_> = vars.iter().filter(|v| matches!((v.kind, v.name.as_str()), (0x05, "RTITEST" | "RTITEST2") | (0x15, "RTIAV" | "RTIAV2") | (0x01, "RTIL" | "RTIL2"))).cloned().collect();
    if !leftovers.is_empty() {
        if !std::env::args().any(|a| a == "--cleanup") {
            return Err("RTITEST already exists; run with --cleanup to remove what an earlier self-test left".into());
        }
        for v in &leftovers {
            c.delete(v).map_err(|e| format!("cleanup: {e}"))?;
            step(&format!("removed leftover {}", v.name));
        }
    }
    let tokens = tokens::tokenize("ClrHome\nDisp \"RUSTYTI TEST\"").map_err(|e| e.to_string())?;
    let data = tokens::program_data(&tokens);
    let find = |c: &mut calc::Calc, name: &str| c.list().map(|l| l.into_iter().find(|v| v.name == name));
    c.send("RTITEST", 0x05, &data, false, 0, &mut |_| {}).map_err(|e| format!("send: {e}"))?;
    let v = find(&mut c, "RTITEST").map_err(|e| e.to_string())?.ok_or("sent program not in list")?;
    step(&format!("sent RTITEST to RAM: listed with size {} archived {}", v.size, v.archived));
    c.send("RTITEST", 0x05, &data, false, 0, &mut |_| {}).map(|_| step("sent again over the existing one: accepted")).unwrap_or_else(|e| step(&format!("sent again over the existing one: refused ({e})")));
    c.rename(&v, "RTITEST2").map_err(|e| format!("rename: {e}"))?;
    let v = find(&mut c, "RTITEST2").map_err(|e| e.to_string())?.ok_or("renamed program not in list")?;
    let old_gone = find(&mut c, "RTITEST").map_err(|e| e.to_string())?.is_none();
    step(&format!("renamed to RTITEST2, old name gone: {old_gone}"));
    device::move_var(&mut c, &v, true).map_err(|e| format!("archive: {e}"))?;
    let v = find(&mut c, "RTITEST2").map_err(|e| e.to_string())?.ok_or("program vanished after archiving")?;
    step(&format!("moved to Archive: archived = {}", v.archived));
    let back = c.receive(&v, &mut |_, _| {}).map_err(|e| format!("receive back: {e}"))?;
    step(&format!("read back {} bytes, same data: {}, archived {}", back.data.len(), back.data == data, back.archived));
    device::move_var(&mut c, &v, false).map_err(|e| format!("unarchive: {e}"))?;
    let v = find(&mut c, "RTITEST2").map_err(|e| e.to_string())?.ok_or("program vanished after unarchiving")?;
    step(&format!("moved to RAM: archived = {}", v.archived));
    if let Some(app) = c.list().map_err(|e| e.to_string())?.into_iter().filter(|v| v.kind == calc::TYPE_APP).min_by_key(|v| v.size) {
        let r = c.receive(&app, &mut |_, _| {}).map_err(|e| format!("receive app {}: {e}", app.name))?;
        let file = files::write_app(&files::FlashApp { name: app.name.clone(), data: r.data.clone() });
        let ok = files::read_app(&file).is_ok();
        step(&format!("received app {} ({} bytes, listed {}), starts {:02X?}, .8ek round trip ok: {ok}", app.name, r.data.len(), app.size, &r.data[..8.min(r.data.len())]));
    }
    if !old_gone {
        return Err("rename left the old copy".into());
    }
    // A one-element list holding 0, and a small AppVar.
    let list = [&[1u8, 0][..], &[0x00, 0x80, 0, 0, 0, 0, 0, 0, 0]].concat();
    for (name, renamed, kind, body) in [("RTIAV", "RTIAV2", 0x15u8, vec![2, 0, 0xAB, 0xCD]), ("RTIL", "RTIL2", 0x01, list)] {
        c.send(name, kind, &body, false, 0, &mut |_| {}).map_err(|e| format!("send {name}: {e}"))?;
        let v = find(&mut c, name).map_err(|e| e.to_string())?.ok_or(format!("{name} not in list"))?;
        c.rename(&v, renamed).map_err(|e| format!("rename {name}: {e}"))?;
        let gone = find(&mut c, name).map_err(|e| e.to_string())?.is_none();
        let v = find(&mut c, renamed).map_err(|e| e.to_string())?.ok_or(format!("{renamed} not in list"))?;
        let same = c.receive(&v, &mut |_, _| {}).map_err(|e| e.to_string())?.data == body;
        c.delete(&v).map_err(|e| format!("delete {renamed}: {e}"))?;
        step(&format!("renamed {name} (type {kind:02X}) to {renamed}: old gone {gone}, same data {same}, cleaned up"));
        if !gone || !same {
            return Err(format!("rename of {name} didn't work"));
        }
    }
    c.delete(&v).map_err(|e| format!("delete: {e}"))?;
    let gone = find(&mut c, "RTITEST2").map_err(|e| e.to_string())?.is_none();
    step(&format!("deleted: {gone}"));
    c.send("RTITEST", 0x05, &data, true, 0, &mut |_| {}).map_err(|e| format!("send to archive: {e}"))?;
    let v = find(&mut c, "RTITEST").map_err(|e| e.to_string())?.ok_or("archived send not in list")?;
    step(&format!("sent straight to Archive: archived = {}", v.archived));
    c.delete(&v).map_err(|e| format!("delete archived: {e}"))?;
    step("deleted archived copy");
    if back.data != data || !gone {
        return Err("data mismatch or delete failed".into());
    }
    Ok(())
}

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
        std::process::exit(match selftest() {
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
