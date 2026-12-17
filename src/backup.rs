//! Backups are plain zip files of standard TI files plus a manifest, so any TI tool can use them.

use crate::calc::{Calc, Var};
use crate::device::{self, Ctl};
use crate::files::{self, Item};
use crate::link::{self, Error};
use std::io::{Cursor, Read, Write};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub app: String,
    pub model: String,
    pub os: String,
    pub created: String,
    pub items: Vec<ManifestItem>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ManifestItem {
    pub file: String,
    pub name: String,
    pub kind: u8,
    pub archived: bool,
}

/// Local time as "2026-12-16 14-30", safe for file names.
#[cfg(not(target_arch = "wasm32"))]
pub fn stamp() -> String {
    let mut t = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

#[cfg(target_arch = "wasm32")]
pub fn stamp() -> String {
    let d = js_sys::Date::new_0();
    format!("{:04}-{:02}-{:02} {:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date(), d.get_hours(), d.get_minutes())
}

/// "A.8xp", "a.8xp" -> "A.8xp", "a (2).8xp": names in a zip must differ ignoring case.
fn dedupe(names: &[String]) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for name in names {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let mut unique = name.clone();
        let mut n = 2;
        while used.iter().any(|u| u.eq_ignore_ascii_case(&unique)) {
            unique = format!("{stem} ({n}).{ext}");
            n += 1;
        }
        used.push(unique);
    }
    used
}

/// Zips named files, with a manifest.json if given.
pub fn zip_files(named: &[(String, Vec<u8>)], manifest: Option<&Manifest>) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let names = dedupe(&named.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>());
    for (name, (_, bytes)) in names.iter().zip(named) {
        zip.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    if let Some(m) = manifest {
        zip.start_file("manifest.json", opts).map_err(|e| e.to_string())?;
        zip.write_all(&serde_json::to_vec_pretty(m).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// Receives everything on the calculator into a backup zip. Returns its suggested file name and bytes.
async fn build(c: &mut Calc, ctl: &Ctl) -> link::Result<(String, Vec<u8>)> {
    let info = ctl.with(|s| s.info.clone()).unwrap_or_default();
    device::refresh(c, ctl).await?;
    let vars: Vec<Var> = ctl.with(|s| s.vars.clone());
    let mut manifest = Manifest { app: format!("RustyTI {}", env!("CARGO_PKG_VERSION")), model: info.model.clone(), os: info.os, created: stamp(), items: Vec::new() };
    let total = vars.len();
    let (mut named, mut skipped) = (Vec::new(), Vec::new());
    for (i, v) in vars.iter().enumerate() {
        let label = format!("Backing up {} ({}/{total})", v.name, i + 1);
        let item = match device::receive_item(c, v, &mut |n, of| ctl.progress(&label, (i as f32 + n as f32 / of.max(1) as f32) / total as f32)).await {
            Ok(item) => item,
            Err(e) if e.is_fatal() => return Err(e),
            Err(e) => {
                skipped.push(format!("{} ({e})", v.name));
                continue;
            }
        };
        named.push((format!("{}.{}", files::safe_file_stem(&v.name), files::extension(v.kind)), files::file_bytes(&item)));
        manifest.items.push(ManifestItem { file: String::new(), name: v.name.clone(), kind: v.kind, archived: v.archived });
    }
    let names = dedupe(&named.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>());
    for (m, name) in manifest.items.iter_mut().zip(names) {
        m.file = name;
    }
    let zip = zip_files(&named, Some(&manifest)).map_err(|e| Error::Other(format!("Backup failed: {e}")))?;
    let model = files::safe_file_stem(&info.model.replace(' ', "_")).replace('_', " ");
    let msg = format!("Backed up {} item{}", manifest.items.len(), if manifest.items.len() == 1 { "" } else { "s" });
    ctl.toast(if skipped.is_empty() { msg } else { format!("{msg}. Skipped: {}", skipped.join(", ")) });
    Ok((format!("{model} {}", stamp()), zip))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn run(c: &mut Calc, ctl: &Ctl, dir: std::path::PathBuf) -> link::Result<()> {
    let (stem, zip) = build(c, ctl).await?;
    std::fs::create_dir_all(&dir).map_err(|e| Error::Other(format!("Backup failed: {e}")))?;
    let path = device::unique(&dir, &stem, "zip");
    std::fs::write(&path, zip).map_err(|e| Error::Other(format!("Backup failed: {e}")))?;
    ctl.toast(format!("Saved {}", path.display()));
    Ok(())
}

/// In a browser a backup is a download.
#[cfg(target_arch = "wasm32")]
pub async fn run(c: &mut Calc, ctl: &Ctl) -> link::Result<()> {
    let (stem, zip) = build(c, ctl).await?;
    crate::web::download(&format!("{stem}.zip"), &zip);
    Ok(())
}

/// Reads a backup zip (or any zip of TI files) into items, keeping where each one was stored.
pub fn read(bytes: &[u8]) -> Result<Vec<Item>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a zip file ({e})"))?;
    let mut items = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if !f.is_file() || !files::is_ti_file(std::path::Path::new(f.name())) {
            continue;
        }
        if f.size() > 16 << 20 {
            return Err(format!("{} is too large to be a TI file", f.name()));
        }
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        items.extend(files::read_any(&bytes).map_err(|e| format!("{}: {e}", f.name()))?);
    }
    if items.is_empty() {
        return Err("the zip has no TI files in it".into());
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_a_zip_of_ti_files() {
        let e = crate::files::Entry { name: "HI".into(), kind: 5, version: 0, archived: true, data: vec![1, 0, 0xDE] };
        let file = crate::files::write_vars(std::slice::from_ref(&e));
        // Two files with the same name: the zip keeps both.
        let zip = super::zip_files(&[("HI.8xp".into(), file.clone()), ("hi.8xp".into(), file)], None).unwrap();
        let items = super::read(&zip).unwrap();
        assert_eq!(items.len(), 2);
        assert!(matches!(&items[0], crate::files::Item::Var(got) if *got == e));
    }
}
