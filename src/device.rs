//! The background task that owns the USB link. The UI queues jobs; the task runs them one at a
//! time, watches for the calculator being plugged in or out, and streams the live screen.
//! On Windows it's a thread; in a browser it runs on the page's event loop.

use crate::calc::{self, Calc, Var, TYPE_APP};
use crate::driver::{self, Port};
use crate::files::{self, Item};
use crate::link::{self, Error};
use crate::rt::{self, Instant};
use eframe::egui;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone, PartialEq)]
pub enum Status {
    Searching,
    NeedsDriver(Port),
    Connecting,
    Connected,
    Failed(String),
}

#[derive(Clone, Default)]
pub struct Info {
    pub model: String,
    pub os: String,
    pub boot: String,
    pub hardware: String,
    pub ram: (u64, u64),
    pub archive: (u64, u64),
    pub battery: String,
    pub python: Option<bool>,
    pub exact_math: Option<bool>,
}

#[derive(Default)]
pub struct State {
    pub status: Option<Status>,
    pub ports: Vec<Port>,
    pub info: Option<Info>,
    pub vars: Vec<Var>,
    pub list_version: u64,
    pub busy: Option<(String, f32)>,
    pub toasts: Vec<String>,
    pub screen: Option<Vec<u8>>,
    pub screen_frame: u64,
    pub opened: Vec<(Var, calc::Received)>,
    pub log: Vec<String>,
}

pub struct Ctl {
    state: Arc<Mutex<State>>,
    egui: egui::Context,
}

impl Ctl {
    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut lock(&self.state));
        self.egui.request_repaint();
        r
    }
    pub fn progress(&self, label: &str, frac: f32) {
        self.with(|s| s.busy = Some((label.to_string(), frac.clamp(0.0, 1.0))));
    }
    pub fn toast(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.with(|s| s.toasts.push(msg));
    }
    fn log(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.with(|s| {
            s.log.push(msg);
            if s.log.len() > 200 {
                s.log.remove(0);
            }
        });
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type JobFuture<'a> = Pin<Box<dyn Future<Output = link::Result<()>> + 'a>>;
type Job = Box<dyn for<'a> FnOnce(&'a mut Calc, &'a Ctl) -> JobFuture<'a> + Send>;

pub struct Device {
    pub state: Arc<Mutex<State>>,
    tx: Sender<(String, Job)>,
    pub live: Arc<AtomicBool>,
}

impl Device {
    pub fn start(egui: egui::Context) -> Device {
        let state = Arc::new(Mutex::new(State::default()));
        let live = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel::<(String, Job)>();
        let ctl = Ctl { state: state.clone(), egui };
        let live2 = live.clone();
        rt::spawn(move || worker(ctl, rx, live2));
        Device { state, tx, live }
    }

    pub fn run<F>(&self, label: &str, job: F)
    where
        F: for<'a> AsyncFnOnce(&'a mut Calc, &'a Ctl) -> link::Result<()> + Send + 'static,
    {
        let job: Job = Box::new(move |c, ctl| Box::pin(job(c, ctl)));
        let _ = self.tx.send((label.to_string(), job));
    }

    pub fn connected(&self) -> bool {
        lock(&self.state).status == Some(Status::Connected)
    }
}

async fn worker(ctl: Ctl, rx: Receiver<(String, Job)>, live: Arc<AtomicBool>) {
    let mut calc: Option<Calc> = None;
    let (mut next_probe, mut next_check, mut next_frame) = (Instant::now(), Instant::now(), Instant::now());
    loop {
        let job = match rx.try_recv() {
            Ok(j) => Some(j),
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => None,
        };
        if calc.is_none() {
            if job.is_some() {
                ctl.toast("Connect your calculator first");
            }
            if Instant::now() >= next_probe {
                calc = probe(&ctl).await;
                next_probe = Instant::now() + Duration::from_millis(1500);
            }
            rt::sleep(Duration::from_millis(50)).await;
            continue;
        }
        let c = calc.as_mut().unwrap();
        let live = live.load(Relaxed);
        let result = if let Some((label, job)) = job {
            ctl.progress(&label, 0.0);
            let r = job(c, &ctl).await;
            ctl.with(|s| s.busy = None);
            if let Err(e) = &r {
                ctl.toast(e.to_string());
                ctl.log(format!("{label}: {e}"));
            }
            r
        } else if live && Instant::now() >= next_frame {
            next_frame = Instant::now() + Duration::from_millis(30);
            c.screenshot().await.map(|px| {
                ctl.with(|s| {
                    s.screen = Some(px);
                    s.screen_frame += 1;
                })
            })
        } else if !live && Instant::now() >= next_check {
            next_check = Instant::now() + Duration::from_secs(2);
            if find_usb().await.is_some() { Ok(()) } else { Err(Error::Usb("unplugged".into())) }
        } else {
            rt::sleep(Duration::from_millis(10)).await;
            Ok(())
        };
        if let Err(e) = result {
            if e.is_fatal() {
                ctl.log(format!("Link closed: {e}"));
                calc = None;
                ctl.with(|s| {
                    s.status = Some(Status::Searching);
                    s.info = None;
                    s.vars.clear();
                    s.screen = None;
                    s.list_version += 1;
                });
            }
        }
    }
}

async fn find_usb() -> Option<nusb::DeviceInfo> {
    rt::usb(nusb::list_devices()).await.ok()?.find(|d| d.vendor_id() == link::TI_VID && d.product_id() == link::CE_PID)
}

/// Asks the browser for permission to use the calculator. Must follow a click.
/// A picked device is found by the next probe; cancelling the browser's list comes back as Ok(None).
#[cfg(target_arch = "wasm32")]
pub fn pair(state: Arc<Mutex<State>>) {
    rt::spawn(move || async move {
        let sel = nusb::DeviceSelector::all().with_vid_pid(link::TI_VID, link::CE_PID);
        if let Err(e) = rt::usb(nusb::request_device(&[sel])).await {
            lock(&state).toasts.push(format!("Couldn't open the browser's USB list: {e}"));
        }
    });
}

/// Windows reports the driver; a browser only ever sees devices it can already talk to.
#[cfg(not(target_arch = "wasm32"))]
fn usable(info: &nusb::DeviceInfo) -> bool {
    info.driver().is_some_and(|d| d.eq_ignore_ascii_case("WinUSB"))
}

#[cfg(target_arch = "wasm32")]
fn usable(_: &nusb::DeviceInfo) -> bool {
    true
}

async fn probe(ctl: &Ctl) -> Option<Calc> {
    let ports = driver::ti_ports();
    let usb = find_usb().await;
    // Windows reports the driver; a browser only ever sees devices it can already talk to.
    let usable = usb.as_ref().is_some_and(usable);
    let status = match (ports.iter().find(|p| !p.is_winusb()), usable) {
        (_, true) => Status::Connecting,
        (Some(p), _) => Status::NeedsDriver(p.clone()),
        _ => Status::Searching,
    };
    ctl.with(|s| {
        s.ports = ports;
        if !matches!((&s.status, &status), (Some(Status::Failed(_)), Status::Connecting)) {
            s.status = Some(status.clone());
        }
    });
    if status != Status::Connecting {
        return None;
    }
    let mut calc = match Calc::connect(usb.as_ref()?).await {
        Ok(c) => c,
        Err(e) => {
            ctl.log(format!("Connect: {e}"));
            ctl.with(|s| s.status = Some(Status::Failed(e.to_string())));
            return None;
        }
    };
    let ready = match read_info(&mut calc, ctl).await {
        Ok(()) => refresh(&mut calc, ctl).await,
        Err(e) => Err(e),
    };
    match ready {
        Ok(()) => {
            ctl.log("Connected");
            ctl.with(|s| s.status = Some(Status::Connected));
            Some(calc)
        }
        Err(e) => {
            ctl.log(format!("Connect: {e}"));
            ctl.with(|s| s.status = Some(Status::Failed(e.to_string())));
            None
        }
    }
}

fn version(d: Option<&Vec<u8>>, build: Option<&Vec<u8>>) -> String {
    match d {
        Some(v) if v.len() >= 4 => {
            let b = build.filter(|b| b.len() >= 2).map_or(String::new(), |b| format!(".{:04}", u16::from_be_bytes([b[0], b[1]])));
            format!("{}.{}.{}{b}", v[1], v[2], v[3])
        }
        _ => "Unknown".into(),
    }
}

pub async fn read_info(c: &mut Calc, ctl: &Ctl) -> link::Result<()> {
    use calc::*;
    let p = c
        .params(&[
            PID_PRODUCT_NAME, PID_HW_VERSION, PID_OS_VERSION, PID_OS_BUILD, PID_BOOT_VERSION, PID_BOOT_BUILD, PID_USER_RAM, PID_FREE_RAM,
            PID_USER_FLASH, PID_FREE_FLASH, PID_BATTERY_ENOUGH, PID_BATTERY_LEVEL, PID_EXTERNAL_POWER, PID_EXACT_MATH, PID_PYTHON,
        ])
        .await?;
    let num = |id| p.get(&id).map_or(0, |d: &Vec<u8>| d.iter().fold(0u64, |a, &x| (a << 8) | x as u64));
    let flag = |id| p.get(&id).and_then(|d: &Vec<u8>| d.first()).map(|&b| b != 0);
    let model = p.get(&PID_PRODUCT_NAME).map(|d| String::from_utf8_lossy(d).trim_matches(char::from(0)).trim().to_string()).filter(|s| !s.is_empty());
    let battery = match (flag(PID_EXTERNAL_POWER), flag(PID_BATTERY_ENOUGH)) {
        (Some(true), _) => "On USB power".to_string(),
        (_, Some(true)) => "Good".to_string(),
        (_, Some(false)) => "Low: charge soon".to_string(),
        _ => "Not reported".to_string(),
    };
    let info = Info {
        model: model.unwrap_or_else(|| "TI-84 Plus CE family".into()),
        os: version(p.get(&PID_OS_VERSION), p.get(&PID_OS_BUILD)),
        boot: version(p.get(&PID_BOOT_VERSION), p.get(&PID_BOOT_BUILD)),
        hardware: p.get(&PID_HW_VERSION).map_or("Unknown".into(), |d| format!("{}", d.iter().fold(0u32, |a, &x| (a << 8) | x as u32))),
        ram: (num(PID_USER_RAM), num(PID_FREE_RAM)),
        archive: (num(PID_USER_FLASH), num(PID_FREE_FLASH)),
        battery,
        python: flag(PID_PYTHON),
        exact_math: flag(PID_EXACT_MATH),
    };
    ctl.with(|s| s.info = Some(info));
    Ok(())
}

pub async fn refresh(c: &mut Calc, ctl: &Ctl) -> link::Result<()> {
    let mut vars = c.list().await?;
    vars.sort_by_key(|v| v.name.to_lowercase());
    ctl.with(|s| {
        s.vars = vars;
        s.list_version += 1;
    });
    Ok(())
}

pub use crate::calc::same_slot;

pub struct Outgoing {
    pub item: Item,
    pub archive: bool,
    pub replace: Option<Var>,
}

pub async fn send_items(c: &mut Calc, ctl: &Ctl, items: Vec<Outgoing>) -> link::Result<()> {
    let total = items.len();
    let mut sent = 0;
    for (i, o) in items.into_iter().enumerate() {
        let (name, kind, data, version) = match &o.item {
            Item::Var(e) => (e.name.clone(), e.kind, &e.data, e.version),
            Item::App(a) => (a.name.clone(), TYPE_APP, &a.data, 0),
        };
        let archive = o.archive || kind == TYPE_APP;
        let label = format!("Sending {name} ({}/{total})", i + 1);
        let len = data.len().max(1);
        let mut progress = |n: usize| ctl.progress(&label, n as f32 / len as f32);
        let mut r = c.send(&name, kind, data, archive, version, &mut progress).await;
        if let (Err(Error::Calc(_)), Some(old)) = (&r, &o.replace) {
            // The calculator refused to replace it in place: remove the old copy and try again.
            c.delete(old).await?;
            r = c.send(&name, kind, data, archive, version, &mut progress).await;
        }
        match r {
            Ok(()) => sent += 1,
            Err(e) if e.is_fatal() => return Err(e),
            Err(e) => ctl.toast(format!("{name}: {e}")),
        }
    }
    refresh(c, ctl).await?;
    ctl.toast(format!("Sent {sent} of {total} item{}", if total == 1 { "" } else { "s" }));
    Ok(())
}

pub async fn receive_items(c: &mut Calc, ctl: &Ctl, vars: &[Var]) -> link::Result<Vec<Item>> {
    let total = vars.len();
    let mut out = Vec::new();
    for (i, v) in vars.iter().enumerate() {
        let label = format!("Receiving {} ({}/{total})", v.name, i + 1);
        out.push(receive_item(c, v, &mut |n, of| ctl.progress(&label, n as f32 / of.max(1) as f32)).await?);
    }
    Ok(out)
}

/// Receives variables and writes one file each into `dir` (or to `single` for one variable).
#[cfg(not(target_arch = "wasm32"))]
pub async fn save_items(c: &mut Calc, ctl: &Ctl, vars: Vec<Var>, dir: std::path::PathBuf, single: Option<std::path::PathBuf>) -> link::Result<()> {
    let items = receive_items(c, ctl, &vars).await?;
    let mut last = None;
    for (v, item) in vars.iter().zip(&items) {
        let path = single.clone().unwrap_or_else(|| unique(&dir, &files::safe_file_stem(&v.name), files::extension(v.kind)));
        std::fs::write(&path, files::file_bytes(item)).map_err(|e| Error::Other(format!("Couldn't write {}: {e}", path.display())))?;
        last = Some(path);
    }
    if let Some(p) = last {
        ctl.toast(if items.len() == 1 { format!("Saved {}", p.display()) } else { format!("Saved {} files to {}", items.len(), dir.display()) });
    }
    Ok(())
}

/// Receives variables and hands them to the browser as a download: one file, or a zip of several.
#[cfg(target_arch = "wasm32")]
pub async fn save_items(c: &mut Calc, ctl: &Ctl, vars: Vec<Var>) -> link::Result<()> {
    let items = receive_items(c, ctl, &vars).await?;
    if let ([v], [item]) = (vars.as_slice(), items.as_slice()) {
        crate::web::download(&format!("{}.{}", files::safe_file_stem(&v.name), files::extension(v.kind)), &files::file_bytes(item));
    } else {
        let named: Vec<(String, Vec<u8>)> = vars.iter().zip(&items).map(|(v, it)| (format!("{}.{}", files::safe_file_stem(&v.name), files::extension(v.kind)), files::file_bytes(it))).collect();
        let zip = crate::backup::zip_files(&named, None).map_err(Error::Other)?;
        crate::web::download("TI files.zip", &zip);
    }
    Ok(())
}

pub async fn receive_item(c: &mut Calc, v: &Var, progress: &mut dyn FnMut(usize, usize)) -> link::Result<Item> {
    let r = c.receive(v, progress).await?;
    Ok(if v.kind == TYPE_APP {
        Item::App(files::FlashApp { name: v.name.clone(), data: r.data })
    } else {
        Item::Var(files::Entry { name: v.name.clone(), kind: v.kind, version: r.version, archived: r.archived || v.archived, data: r.data })
    })
}

/// Moves a variable between RAM and Archive. The CE ignores the move command, but sending a variable
/// again with the other location replaces it in place. A copy is kept until that worked: in the
/// Recovery folder on Windows, or offered as a download in a browser if the move fails.
pub async fn move_var(c: &mut Calc, v: &Var, archived: bool) -> link::Result<()> {
    let r = c.receive(v, &mut |_, _| {}).await?;
    let entry = files::Entry { name: v.name.clone(), kind: v.kind, version: r.version, archived: v.archived, data: r.data };
    let file = files::write_vars(std::slice::from_ref(&entry));
    let file_name = format!("{}.{}", files::safe_file_stem(&v.name), files::extension(v.kind));
    #[cfg(not(target_arch = "wasm32"))]
    let copy = {
        let dir = crate::data_dir().join("Recovery");
        let copy = unique(&dir, &files::safe_file_stem(&v.name), files::extension(v.kind));
        std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&copy, &file))
            .map_err(|e| Error::Other(format!("Couldn't save a safety copy of {}: {e}", v.name)))?;
        copy
    };
    if let Err(e) = c.send(&v.name, v.kind, &entry.data, archived, entry.version, &mut |_| {}).await {
        #[cfg(not(target_arch = "wasm32"))]
        return Err(Error::Other(format!("{e}. A copy of {} is in {}", v.name, copy.display())));
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::download(&file_name, &file);
            return Err(Error::Other(format!("{e}. A copy of {} was downloaded as {file_name}", v.name)));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::fs::remove_file(copy);
    let _ = (file, file_name);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn unique(dir: &std::path::Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    p
}
