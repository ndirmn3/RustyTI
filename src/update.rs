//! Checks this project's GitHub releases (pre-releases included) and runs a newer installer
//! after the user says so.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

pub const REPO: &str = "ndirmn3/RustyTI";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ASSET: &str = "RustyTI-Setup-x64.exe";
const NO_WINDOW: u32 = 0x0800_0000;
pub const DAY: u64 = 24 * 60 * 60;

static STATUS: Mutex<String> = Mutex::new(String::new());
static BUSY: AtomicBool = AtomicBool::new(false);
static AVAILABLE: Mutex<Option<(String, String)>> = Mutex::new(None);
static INSTALLER_READY: AtomicBool = AtomicBool::new(false);

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn status() -> String {
    crate::device::lock(&STATUS).clone()
}

fn set_status(ctx: &eframe::egui::Context, s: &str) {
    *crate::device::lock(&STATUS) = s.to_string();
    ctx.request_repaint();
}

pub fn busy() -> bool {
    BUSY.load(SeqCst)
}

pub fn available() -> Option<String> {
    crate::device::lock(&AVAILABLE).as_ref().map(|(tag, _)| tag.clone())
}

/// Set once the new installer has been started; the app should close so it can replace files.
pub fn take_quit() -> bool {
    INSTALLER_READY.swap(false, SeqCst)
}

fn in_background(ctx: &eframe::egui::Context, f: impl FnOnce(&eframe::egui::Context) + Send + 'static) {
    if BUSY.swap(true, SeqCst) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        f(&ctx);
        BUSY.store(false, SeqCst);
        ctx.request_repaint();
    });
}

pub fn check(ctx: &eframe::egui::Context) {
    in_background(ctx, |ctx| {
        latest(ctx);
    });
}

pub fn install(ctx: &eframe::egui::Context) {
    in_background(ctx, |ctx| {
        let found = crate::device::lock(&AVAILABLE).clone().or_else(|| latest(ctx));
        let Some((tag, url)) = found else { return };
        set_status(ctx, &format!("Downloading {tag}…"));
        let dir = std::env::temp_dir().join("RustyTI-update");
        let exe = dir.join(ASSET);
        let ok = std::fs::create_dir_all(&dir).is_ok()
            && curl(&["-o", &exe.to_string_lossy(), &url]).is_some()
            && std::fs::read(&exe).is_ok_and(|b| b.len() > 1_000_000 && b.starts_with(b"MZ"));
        if !ok {
            return set_status(ctx, "Download failed. Check your internet connection.");
        }
        match Command::new(&exe).spawn() {
            Ok(_) => {
                set_status(ctx, &format!("Installing {tag}…"));
                INSTALLER_READY.store(true, SeqCst);
            }
            Err(e) => set_status(ctx, &format!("Couldn't start the installer: {e}")),
        }
    });
}

fn latest(ctx: &eframe::egui::Context) -> Option<(String, String)> {
    set_status(ctx, "Checking for updates…");
    let Some(json) = curl(&[&format!("https://api.github.com/repos/{REPO}/releases?per_page=20")]) else {
        set_status(ctx, "Couldn't reach GitHub. Check your internet connection.");
        return None;
    };
    let v: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
    let prefix = format!("https://github.com/{REPO}/releases/download/");
    let best = v.as_array().into_iter().flatten().filter(|r| r["draft"].as_bool() != Some(true)).filter_map(|r| {
        let tag = r["tag_name"].as_str()?;
        let asset = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(ASSET)))?;
        // Only ever download from this project's own releases.
        let url = asset["browser_download_url"].as_str().filter(|u| u.starts_with(&prefix))?;
        is_newer(tag, VERSION).then(|| (tag.to_string(), url.to_string()))
    });
    let best = best.max_by(|a, b| if is_newer(&a.0, &b.0) { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less });
    *crate::device::lock(&AVAILABLE) = best.clone();
    match &best {
        Some((tag, _)) => set_status(ctx, &format!("{tag} is available (you have v{VERSION})")),
        None => set_status(ctx, &format!("You're up to date (v{VERSION})")),
    }
    best
}

fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let out = Command::new(curl)
        .args(["-fsSL", "--max-time", "300", "-A", &format!("RustyTI/{VERSION}")])
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn is_newer(tag: &str, current: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches(['v', 'V']).split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    matches!((parse(tag), parse(current)), (Some(t), Some(c)) if t > c)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("v0.2.0-beta", "0.1.0"));
        assert!(!is_newer("", "0.1.0"));
    }
}
