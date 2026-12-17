//! Hardware self-test: `rustyti --selftest [--cleanup]` with a calculator connected.

use crate::{calc, device, files, link, tokens};

async fn find(c: &mut calc::Calc, name: &str) -> link::Result<Option<calc::Var>> {
    Ok(c.list().await?.into_iter().find(|v| v.name == name))
}

/// Exercises every calculator command against a connected calculator, using only a scratch program
/// named RTITEST that it creates and deletes again.
pub async fn run() -> Result<(), String> {
    let t = std::time::Instant::now();
    let step = |what: &str| println!("[{:>6} ms] {what}", t.elapsed().as_millis());
    let info = crate::rt::usb(nusb::list_devices()).await.map_err(|e| e.to_string())?.find(|d| d.vendor_id() == link::TI_VID && d.product_id() == link::CE_PID).ok_or("no calculator on USB")?;
    step(&format!("found, driver {:?}", info.driver()));
    let mut c = calc::Calc::connect(&info).await.map_err(|e| e.to_string())?;
    step("connected");
    let p = c.params(&[calc::PID_PRODUCT_NAME, calc::PID_OS_VERSION, calc::PID_FREE_RAM, calc::PID_FREE_FLASH, calc::PID_BATTERY_ENOUGH]).await.map_err(|e| e.to_string())?;
    let mut keys: Vec<_> = p.iter().collect();
    keys.sort();
    for (k, v) in keys {
        step(&format!("param {k:04X} = {v:02X?} {:?}", String::from_utf8_lossy(v)));
    }
    let vars = c.list().await.map_err(|e| e.to_string())?;
    step(&format!("{} variables", vars.len()));
    for v in &vars {
        println!("    {:<10} {:<18} {:>6} B {}", v.name, files::kind_name(v.kind), v.size, if v.archived { "Archive" } else { "RAM" });
    }
    let px = c.screenshot().await.map_err(|e| e.to_string())?;
    step(&format!("screenshot {} bytes", px.len()));
    if let Some(v) = vars.iter().find(|v| matches!(v.kind, 0x05 | 0x06)) {
        let r = c.receive(v, &mut |_, _| {}).await.map_err(|e| format!("receive {}: {e}", v.name))?;
        step(&format!("received {} ({} bytes, header says {})", v.name, r.data.len(), v.size));
    }
    let leftovers: Vec<_> = vars.iter().filter(|v| matches!((v.kind, v.name.as_str()), (0x05, "RTITEST" | "RTITEST2") | (0x15, "RTIAV" | "RTIAV2") | (0x01, "RTIL" | "RTIL2"))).cloned().collect();
    if !leftovers.is_empty() {
        if !std::env::args().any(|a| a == "--cleanup") {
            return Err("RTITEST already exists; run with --cleanup to remove what an earlier self-test left".into());
        }
        for v in &leftovers {
            c.delete(v).await.map_err(|e| format!("cleanup: {e}"))?;
            step(&format!("removed leftover {}", v.name));
        }
    }
    let tokens = tokens::tokenize("ClrHome\nDisp \"RUSTYTI TEST\"").map_err(|e| e.to_string())?;
    let data = tokens::program_data(&tokens);
    c.send("RTITEST", 0x05, &data, false, 0, &mut |_| {}).await.map_err(|e| format!("send: {e}"))?;
    let v = find(&mut c, "RTITEST").await.map_err(|e| e.to_string())?.ok_or("sent program not in list")?;
    step(&format!("sent RTITEST to RAM: listed with size {} archived {}", v.size, v.archived));
    c.send("RTITEST", 0x05, &data, false, 0, &mut |_| {}).await.map(|_| step("sent again over the existing one: accepted")).unwrap_or_else(|e| step(&format!("sent again over the existing one: refused ({e})")));
    c.rename(&v, "RTITEST2").await.map_err(|e| format!("rename: {e}"))?;
    let v = find(&mut c, "RTITEST2").await.map_err(|e| e.to_string())?.ok_or("renamed program not in list")?;
    let old_gone = find(&mut c, "RTITEST").await.map_err(|e| e.to_string())?.is_none();
    step(&format!("renamed to RTITEST2, old name gone: {old_gone}"));
    device::move_var(&mut c, &v, true).await.map_err(|e| format!("archive: {e}"))?;
    let v = find(&mut c, "RTITEST2").await.map_err(|e| e.to_string())?.ok_or("program vanished after archiving")?;
    step(&format!("moved to Archive: archived = {}", v.archived));
    let back = c.receive(&v, &mut |_, _| {}).await.map_err(|e| format!("receive back: {e}"))?;
    step(&format!("read back {} bytes, same data: {}, archived {}", back.data.len(), back.data == data, back.archived));
    device::move_var(&mut c, &v, false).await.map_err(|e| format!("unarchive: {e}"))?;
    let v = find(&mut c, "RTITEST2").await.map_err(|e| e.to_string())?.ok_or("program vanished after unarchiving")?;
    step(&format!("moved to RAM: archived = {}", v.archived));
    if let Some(app) = c.list().await.map_err(|e| e.to_string())?.into_iter().filter(|v| v.kind == calc::TYPE_APP).min_by_key(|v| v.size) {
        let r = c.receive(&app, &mut |_, _| {}).await.map_err(|e| format!("receive app {}: {e}", app.name))?;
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
        c.send(name, kind, &body, false, 0, &mut |_| {}).await.map_err(|e| format!("send {name}: {e}"))?;
        let v = find(&mut c, name).await.map_err(|e| e.to_string())?.ok_or(format!("{name} not in list"))?;
        c.rename(&v, renamed).await.map_err(|e| format!("rename {name}: {e}"))?;
        let gone = find(&mut c, name).await.map_err(|e| e.to_string())?.is_none();
        let v = find(&mut c, renamed).await.map_err(|e| e.to_string())?.ok_or(format!("{renamed} not in list"))?;
        let same = c.receive(&v, &mut |_, _| {}).await.map_err(|e| e.to_string())?.data == body;
        c.delete(&v).await.map_err(|e| format!("delete {renamed}: {e}"))?;
        step(&format!("renamed {name} (type {kind:02X}) to {renamed}: old gone {gone}, same data {same}, cleaned up"));
        if !gone || !same {
            return Err(format!("rename of {name} didn't work"));
        }
    }
    c.delete(&v).await.map_err(|e| format!("delete: {e}"))?;
    let gone = find(&mut c, "RTITEST2").await.map_err(|e| e.to_string())?.is_none();
    step(&format!("deleted: {gone}"));
    c.send("RTITEST", 0x05, &data, true, 0, &mut |_| {}).await.map_err(|e| format!("send to archive: {e}"))?;
    let v = find(&mut c, "RTITEST").await.map_err(|e| e.to_string())?.ok_or("archived send not in list")?;
    step(&format!("sent straight to Archive: archived = {}", v.archived));
    c.delete(&v).await.map_err(|e| format!("delete archived: {e}"))?;
    step("deleted archived copy");
    if back.data != data || !gone {
        return Err("data mismatch or delete failed".into());
    }
    Ok(())
}
