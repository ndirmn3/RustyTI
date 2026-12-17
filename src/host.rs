//! Opening and saving files: Windows file dialogs on the desktop, the browser's file picker and
//! downloads on the web. Picked files land in an inbox the UI empties every frame.

use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Picked {
    pub name: String,
    pub bytes: Result<Vec<u8>, String>,
    /// Only on the desktop, where the C editor needs the file's folder.
    pub path: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Send,
    Restore,
    Edit,
}

pub type Inbox = Arc<Mutex<Vec<(Purpose, Vec<Picked>)>>>;

pub const TI_EXTS: &[&str] = &["8xp", "8xv", "8xl", "8xm", "8xn", "8xs", "8xy", "8xc", "8xd", "8xg", "8ci", "8ca", "8cg", "8ek"];

#[cfg(not(target_arch = "wasm32"))]
pub fn pick(inbox: &Inbox, purpose: Purpose, title: &str, label: &str, exts: &[&str], start: Option<PathBuf>, _ctx: &egui::Context) {
    let mut d = rfd::FileDialog::new().add_filter(label, exts).set_title(title);
    if let Some(dir) = start {
        d = d.set_directory(dir);
    }
    let paths = if purpose == Purpose::Edit { d.pick_file().map(|p| vec![p]) } else { d.pick_files() };
    if let Some(paths) = paths {
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push((purpose, paths.into_iter().map(from_path).collect()));
    }
}

#[cfg(target_arch = "wasm32")]
pub fn pick(inbox: &Inbox, purpose: Purpose, title: &str, label: &str, exts: &[&str], _start: Option<PathBuf>, ctx: &egui::Context) {
    let d = rfd::AsyncFileDialog::new().add_filter(label, exts).set_title(title);
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    crate::rt::spawn(move || async move {
        let Some(handles) = (if purpose == Purpose::Edit { d.pick_file().await.map(|h| vec![h]) } else { d.pick_files().await }) else { return };
        let mut picked = Vec::new();
        for h in handles {
            picked.push(Picked { name: h.file_name(), bytes: Ok(h.read().await), path: None });
        }
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push((purpose, picked));
        ctx.request_repaint();
    });
}

pub fn from_path(p: PathBuf) -> Picked {
    let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    Picked { name, bytes: std::fs::read(&p).map_err(|e| e.to_string()), path: Some(p) }
}

/// Saves bytes the user asked for. Returns what to tell them, or None if they cancelled.
#[cfg(not(target_arch = "wasm32"))]
pub fn save(name: &str, label: &str, ext: &str, bytes: &[u8]) -> Option<String> {
    let path = rfd::FileDialog::new().set_file_name(name).add_filter(label, &[ext]).save_file()?;
    Some(match std::fs::write(&path, bytes) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Couldn't save {}: {e}", path.display()),
    })
}

#[cfg(target_arch = "wasm32")]
pub fn save(name: &str, _label: &str, _ext: &str, bytes: &[u8]) -> Option<String> {
    crate::web::download(name, bytes);
    Some(format!("Downloaded {name}"))
}
