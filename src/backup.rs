//! Backups are plain zip files of standard TI files plus a manifest, so any TI tool can use them.

use crate::calc::{Calc, Var};
use crate::device::{self, Ctl};
use crate::files::{self, Item};
use crate::link::{self, Error};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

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
pub fn stamp() -> String {
    let mut t = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

pub fn run(c: &mut Calc, ctl: &Ctl, dir: PathBuf) -> link::Result<()> {
    let err = |e: &dyn std::fmt::Display| Error::Other(format!("Backup failed: {e}"));
    let info = ctl.with(|s| s.info.clone()).unwrap_or_default();
    device::refresh(c, ctl)?;
    let vars: Vec<Var> = ctl.with(|s| s.vars.clone());
    std::fs::create_dir_all(&dir).map_err(|e| err(&e))?;
    let model = files::safe_file_stem(&info.model.replace(' ', "_")).replace('_', " ");
    let path = device::unique(&dir, &format!("{model} {}", stamp()), "zip");
    let file = std::fs::File::create(&path).map_err(|e| err(&e))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut manifest = Manifest { app: format!("RustyTI {}", env!("CARGO_PKG_VERSION")), model: info.model, os: info.os, created: stamp(), items: Vec::new() };
    let total = vars.len();
    let mut skipped = Vec::new();
    for (i, v) in vars.iter().enumerate() {
        let label = format!("Backing up {} ({}/{total})", v.name, i + 1);
        let item = match device::receive_item(c, v, &mut |n, of| ctl.progress(&label, (i as f32 + n as f32 / of.max(1) as f32) / total as f32)) {
            Ok(item) => item,
            Err(e) if e.is_fatal() => {
                drop(zip);
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
            Err(e) => {
                skipped.push(format!("{} ({e})", v.name));
                continue;
            }
        };
        let stem = files::safe_file_stem(&v.name);
        let ext = files::extension(v.kind);
        let mut name = format!("{stem}.{ext}");
        let mut n = 2;
        while manifest.items.iter().any(|m| m.file.eq_ignore_ascii_case(&name)) {
            name = format!("{stem} ({n}).{ext}");
            n += 1;
        }
        zip.start_file(name.as_str(), opts).map_err(|e| err(&e))?;
        zip.write_all(&files::file_bytes(&item)).map_err(|e| err(&e))?;
        manifest.items.push(ManifestItem { file: name, name: v.name.clone(), kind: v.kind, archived: v.archived });
    }
    zip.start_file("manifest.json", opts).map_err(|e| err(&e))?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest).unwrap_or_default()).map_err(|e| err(&e))?;
    zip.finish().map_err(|e| err(&e))?;
    let msg = format!("Backed up {} item{} to {}", manifest.items.len(), if manifest.items.len() == 1 { "" } else { "s" }, path.display());
    ctl.toast(if skipped.is_empty() { msg } else { format!("{msg}. Skipped: {}", skipped.join(", ")) });
    Ok(())
}

/// Reads a backup zip (or any zip of TI files) into items, keeping where each one was stored.
pub fn read(path: &Path) -> Result<Vec<Item>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a zip file ({e})"))?;
    let mut items = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if !f.is_file() || !files::is_ti_file(Path::new(f.name())) {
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
        use std::io::Write;
        let e = crate::files::Entry { name: "HI".into(), kind: 5, version: 0, archived: true, data: vec![1, 0, 0xDE] };
        let path = std::env::temp_dir().join(format!("rustyti-test-{}.zip", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("HI.8xp", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&crate::files::write_vars(std::slice::from_ref(&e))).unwrap();
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"{}").unwrap();
        zip.finish().unwrap();
        let items = super::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(matches!(&items[..], [crate::files::Item::Var(got)] if *got == e));
    }
}
