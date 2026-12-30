mod editor;
mod pages;
pub mod style;

use crate::backup;
use crate::calc::{Var, TYPE_APP};
use crate::device::{self, lock, Device, Info, Outgoing, Status};
use crate::files::{self, Item};
use crate::host::{self, Inbox, Picked, Purpose};
use crate::settings::{Settings, Theme};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, ColorImage, CornerRadius, Id, Key, Layout, Modifiers, Rect, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, TextureOptions, Ui, UiBuilder, ViewportCommand, WidgetType,
};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use style::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    All,
    Programs,
    Apps,
    Images,
    Lists,
    Variables,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Filter::All => "All items",
            Filter::Programs => "Programs",
            Filter::Apps => "Apps",
            Filter::Images => "Images",
            Filter::Lists => "Lists",
            Filter::Variables => "Variables",
        }
    }
    fn matches(self, kind: u8) -> bool {
        match self {
            Filter::All => true,
            Filter::Programs => matches!(kind, 0x05 | 0x06),
            Filter::Apps => kind == TYPE_APP,
            Filter::Images => matches!(kind, 0x07 | 0x1A),
            Filter::Lists => matches!(kind, 0x01 | 0x0D),
            Filter::Variables => ![Filter::Programs, Filter::Apps, Filter::Images, Filter::Lists].iter().any(|f| f.matches(kind)),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Files,
    Screen,
    Backup,
    Info,
    Settings,
    Editor,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Col {
    Name,
    Type,
    Location,
    Size,
}

#[derive(Clone, Copy, PartialEq)]
enum Loc {
    Archive,
    Ram,
    AsSaved,
}

struct SendPlan {
    items: Vec<Item>,
    problems: Vec<String>,
    loc: Loc,
    restore: bool,
    /// None until the user presses Send; then one entry per item: replace existing / skip.
    decisions: Option<Vec<Option<bool>>>,
    apply_all: bool,
}

type Key2 = (String, u8);

fn key(v: &Var) -> Key2 {
    (v.name.clone(), v.kind)
}

pub fn kind_icon(kind: u8) -> (char, Color32) {
    match kind {
        0x05 | 0x06 => (I_CODE, BLUE()),
        TYPE_APP => (I_APPS, PURPLE()),
        0x07 | 0x1A => (I_PHOTO, PINK()),
        0x01 | 0x0D => (I_LIST, GREEN()),
        0x15 => (I_DOC, AMBER()),
        _ => (I_VAR, AMBER()),
    }
}

pub fn can_rename(v: &Var) -> bool {
    let builtin_list = v.name.chars().count() == 2 && v.name.starts_with('L') && v.name.chars().nth(1).is_some_and(|c| ('₀'..='₉').contains(&c));
    matches!(v.kind, 0x05 | 0x06 | 0x15) || (matches!(v.kind, 0x01 | 0x0D) && !builtin_list)
}

pub fn can_open(kind: u8) -> bool {
    matches!(kind, 0x05 | 0x06 | 0x15)
}

/// Name rules of TI-OS: programs and AppVars up to 8 characters, named lists up to 5, starting with a letter.
pub fn check_name(kind: u8, name: &str) -> Result<(), String> {
    let max = if matches!(kind, 0x01 | 0x0D) { 5 } else { 8 };
    let chars: Vec<char> = name.chars().collect();
    let lower_ok = kind == 0x15;
    let letter = |c: char| c.is_ascii_uppercase() || c == 'θ' || (lower_ok && c.is_ascii_lowercase());
    match chars.first() {
        None => Err("Type a name".into()),
        _ if chars.len() > max => Err(format!("Use at most {max} characters")),
        Some(&c) if !letter(c) => Err(format!("Start with {}", if lower_ok { "a letter" } else { "a capital letter or θ" })),
        _ if !chars.iter().all(|&c| letter(c) || c.is_ascii_digit()) => Err(format!("Use only {}, digits and θ", if lower_ok { "letters" } else { "capital letters" })),
        _ => Ok(()),
    }
}

pub struct App {
    dev: Device,
    settings: Settings,
    page: Page,
    filter: Filter,
    search: String,
    focus_search: bool,
    vars: Vec<Var>,
    list_version: u64,
    status: Option<Status>,
    info: Option<Info>,
    busy: Option<(String, f32)>,
    selected: HashSet<Key2>,
    anchor: Option<Key2>,
    preview: Option<Key2>,
    shown: Vec<usize>,
    shown_key: (u64, String, Option<Filter>, (Col, bool)),
    sort: (Col, bool),
    rubber_list: Rubber,
    rubber_page: Rubber,
    toasts: VecDeque<(String, f64)>,
    dark: Option<bool>,
    logo: TextureHandle,
    send: Option<SendPlan>,
    rename: Option<(Var, String)>,
    confirm_delete: Option<Vec<Var>>,
    backup_rename: Option<(PathBuf, String)>,
    backup_delete: Option<PathBuf>,
    screen: Option<(u64, TextureHandle, Vec<u8>)>,
    paused: bool,
    editor: Option<editor::Editor>,
    binding: Arc<Mutex<Option<Result<(), String>>>>,
    binding_busy: bool,
    backups: Option<Vec<(PathBuf, u64, std::time::SystemTime)>>,
    inbox: Inbox,
    /// The release the user chose "Later" for; its toast stays hidden until the next launch.
    #[cfg(not(target_arch = "wasm32"))]
    update_dismissed: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, logo: (u32, u32, Vec<u8>)) -> App {
        let ctx = &cc.egui_ctx;
        setup_style(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
                crate::win::round_corners(h.hwnd.get());
            }
        }
        let logo = ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([logo.0 as usize, logo.1 as usize], &logo.2), TextureOptions::LINEAR);
        #[allow(unused_mut)]
        let mut settings = Settings::load();
        #[cfg(not(target_arch = "wasm32"))]
        // Every launch, so a pending update is offered again after a restart.
        if settings.auto_update && !cfg!(debug_assertions) {
            crate::update::check(ctx);
            settings.last_update_check = crate::update::now();
            settings.save();
        }
        App {
            dev: Device::start(ctx.clone()),
            settings,
            page: Page::Files,
            filter: Filter::All,
            search: String::new(),
            focus_search: false,
            vars: Vec::new(),
            list_version: u64::MAX,
            status: None,
            info: None,
            busy: None,
            selected: HashSet::new(),
            anchor: None,
            preview: None,
            shown: Vec::new(),
            shown_key: (u64::MAX, String::new(), None, (Col::Name, false)),
            sort: (Col::Name, false),
            rubber_list: Rubber::default(),
            rubber_page: Rubber::default(),
            toasts: VecDeque::new(),
            dark: None,
            logo,
            send: None,
            rename: None,
            confirm_delete: None,
            backup_rename: None,
            backup_delete: None,
            screen: None,
            paused: false,
            editor: None,
            binding: Arc::new(Mutex::new(None)),
            binding_busy: false,
            backups: None,
            inbox: Inbox::default(),
            #[cfg(not(target_arch = "wasm32"))]
            update_dismissed: None,
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toasts.push_back((msg.into(), -1.0));
    }

    fn save_settings(&mut self) {
        self.settings.save();
    }

    fn sync(&mut self, ctx: &egui::Context) {
        let opened = {
            let mut st = lock(&self.dev.state);
            for t in st.toasts.drain(..) {
                self.toasts.push_back((t, -1.0));
            }
            if st.list_version != self.list_version {
                self.list_version = st.list_version;
                self.vars = st.vars.clone();
                let alive: HashSet<Key2> = self.vars.iter().map(key).collect();
                self.selected.retain(|k| alive.contains(k));
            }
            if let (Some(px), true) = (&st.screen, self.screen.as_ref().is_none_or(|s| s.0 != st.screen_frame)) {
                let rgba = crate::calc::rgb565_to_rgba(px);
                let img = ColorImage::from_rgba_unmultiplied([crate::calc::SCREEN_W, crate::calc::SCREEN_H], &rgba);
                let tex = ctx.load_texture("screen", img, TextureOptions::NEAREST);
                self.screen = Some((st.screen_frame, tex, rgba));
            }
            self.status = st.status.clone();
            self.info = st.info.clone();
            self.busy = st.busy.clone();
            std::mem::take(&mut st.opened)
        };
        for (var, data) in opened {
            self.editor = Some(editor::Editor::from_calc(var, data));
            self.page = Page::Editor;
        }
        let bound = lock(&self.binding).take();
        if let Some(r) = bound {
            self.binding_busy = false;
            self.toast(match r {
                Ok(()) => "USB port set up. Connecting to the calculator…".to_string(),
                Err(e) => e,
            });
        }
        let live = self.page == Page::Screen && !self.paused && self.status == Some(Status::Connected);
        self.dev.live.store(live, std::sync::atomic::Ordering::Relaxed);
    }

    fn refilter(&mut self) {
        let key = (self.list_version, self.search.clone(), Some(self.filter), self.sort);
        if key == self.shown_key {
            return;
        }
        let q = self.search.to_lowercase();
        self.shown = (0..self.vars.len())
            .filter(|&i| self.filter.matches(self.vars[i].kind))
            .filter(|&i| q.is_empty() || self.vars[i].name.to_lowercase().contains(&q) || files::kind_name(self.vars[i].kind).to_lowercase().contains(&q))
            .collect();
        let v = &self.vars;
        match self.sort.0 {
            Col::Name => self.shown.sort_by_cached_key(|&i| v[i].name.to_lowercase()),
            Col::Type => self.shown.sort_by_key(|&i| (files::kind_name(v[i].kind), v[i].name.to_lowercase())),
            Col::Location => self.shown.sort_by_key(|&i| (v[i].archived, v[i].name.to_lowercase())),
            Col::Size => self.shown.sort_by_key(|&i| v[i].size),
        }
        if self.sort.1 {
            self.shown.reverse();
        }
        self.shown_key = key;
    }

    fn selected_vars(&self) -> Vec<Var> {
        self.vars.iter().filter(|v| self.selected.contains(&key(v))).cloned().collect()
    }

    /// Opens files given on the command line or dropped from Explorer.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_files(&mut self, paths: Vec<PathBuf>) {
        self.open_picked(paths.into_iter().map(host::from_path).collect(), false);
    }

    /// Opens picked or dropped files and asks how to send them. A zip, or `restore`, means a restore.
    pub fn open_picked(&mut self, picked: Vec<Picked>, restore: bool) {
        let (mut items, mut problems, mut restore) = (Vec::new(), Vec::new(), restore);
        for p in picked {
            let ext = p.name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
            if ext == "c" || ext == "h" {
                self.open_in_editor(p);
                continue;
            }
            let read = p.bytes.and_then(|b| {
                if ext == "zip" {
                    restore = true;
                    backup::read(&b)
                } else {
                    files::read_any(&b)
                }
            });
            match read {
                Ok(found) => items.extend(found),
                Err(e) => problems.push(format!("{}: {e}", p.name)),
            }
        }
        if items.is_empty() {
            if !problems.is_empty() {
                self.toast(format!("Nothing to send. {}", problems.join("; ")));
            }
            return;
        }
        let loc = if restore { Loc::AsSaved } else if self.settings.send_to_archive { Loc::Archive } else { Loc::Ram };
        self.send = Some(SendPlan { items, problems, loc, restore, decisions: None, apply_all: false });
    }

    /// Takes in what file pickers delivered since the last frame.
    fn take_picked(&mut self) {
        let batches = std::mem::take(&mut *lock(&self.inbox));
        for (purpose, picked) in batches {
            match purpose {
                Purpose::Send => self.open_picked(picked, false),
                Purpose::Restore => self.open_picked(picked, true),
                Purpose::Edit => picked.into_iter().for_each(|p| self.open_in_editor(p)),
            }
        }
    }

    pub fn send_items(&mut self, items: Vec<Item>) {
        let loc = if self.settings.send_to_archive { Loc::Archive } else { Loc::Ram };
        self.send = Some(SendPlan { items, problems: Vec::new(), loc, restore: false, decisions: None, apply_all: false });
    }

    fn pick_and_send(&mut self, ctx: &egui::Context) {
        let exts: Vec<&str> = host::TI_EXTS.iter().copied().chain(["zip"]).collect();
        host::pick(&self.inbox, Purpose::Send, "Send files to the calculator", "TI files and backups", &exts, None, ctx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_to_pc(&mut self, vars: Vec<Var>) {
        if vars.is_empty() {
            return;
        }
        let (dir, single) = if let [v] = vars.as_slice() {
            let ext = files::extension(v.kind);
            let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("{}.{ext}", files::safe_file_stem(&v.name)))
                .add_filter(files::kind_name(v.kind), &[ext])
                .set_title("Save to PC")
                .save_file()
            else {
                return;
            };
            (path.parent().map(PathBuf::from).unwrap_or_default(), Some(path))
        } else {
            let Some(dir) = rfd::FileDialog::new().set_title(format!("Save {} items to a folder", vars.len())).pick_folder() else { return };
            (dir, None)
        };
        let label = if vars.len() == 1 { format!("Receiving {}", vars[0].name) } else { format!("Receiving {} items", vars.len()) };
        self.dev.run(&label, async move |c, ctl| device::save_items(c, ctl, vars, dir, single).await);
    }

    /// In a browser, saved files arrive as downloads (several at once as one zip).
    #[cfg(target_arch = "wasm32")]
    fn save_to_pc(&mut self, vars: Vec<Var>) {
        if vars.is_empty() {
            return;
        }
        let label = if vars.len() == 1 { format!("Receiving {}", vars[0].name) } else { format!("Receiving {} items", vars.len()) };
        self.dev.run(&label, async move |c, ctl| device::save_items(c, ctl, vars).await);
    }

    fn open_var(&mut self, v: &Var) {
        let v = v.clone();
        self.dev.run(&format!("Opening {}", v.name), async move |c, ctl| {
            let label = format!("Opening {}", v.name);
            let r = c.receive(&v, &mut |n, of| ctl.progress(&label, n as f32 / of.max(1) as f32)).await?;
            ctl.with(|s| s.opened.push((v, r)));
            Ok(())
        });
    }

    fn set_archived(&mut self, vars: Vec<Var>, archived: bool) {
        let vars: Vec<Var> = vars.into_iter().filter(|v| v.kind != TYPE_APP && v.archived != archived).collect();
        if vars.is_empty() {
            return;
        }
        let label = if archived { "Moving to Archive" } else { "Moving to RAM" };
        self.dev.run(label, async move |c, ctl| {
            let mut failed = Vec::new();
            for v in &vars {
                match device::move_var(c, v, archived).await {
                    Err(e) if e.is_fatal() => return Err(e),
                    Err(e) => failed.push(format!("{}: {e}", v.name)),
                    Ok(()) => {}
                }
            }
            device::refresh(c, ctl).await?;
            let n = vars.len() - failed.len();
            ctl.toast(format!("Moved {n} item{} to {}", if n == 1 { "" } else { "s" }, if archived { "Archive" } else { "RAM" }));
            if !failed.is_empty() {
                ctl.toast(failed.join("; "));
            }
            Ok(())
        });
    }

    fn refresh(&mut self) {
        self.dev.run("Refreshing", async |c, ctl| {
            device::read_info(c, ctl).await?;
            device::refresh(c, ctl).await
        });
    }
    fn set_up_port(&mut self, id: String) {
        if self.binding_busy {
            return;
        }
        self.binding_busy = true;
        let slot = self.binding.clone();
        std::thread::spawn(move || {
            let r = crate::driver::bind_elevated(&id);
            *lock(&slot) = Some(r);
        });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG()).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = match self.settings.theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            apply_theme(ctx, dark);
        }
        #[cfg(not(target_arch = "wasm32"))]
        // Also covers Settings' button and edits made during the download: the quit stays pending.
        if self.update_blocker().is_none() && crate::update::take_quit() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.take_picked();
        self.sync(ctx);
        self.refilter();
        let modal_open = self.send.is_some() || self.rename.is_some() || self.confirm_delete.is_some() || self.backup_rename.is_some() || self.backup_delete.is_some();
        if !modal_open && self.page != Page::Editor {
            self.keyboard(ctx);
        }
        // Explorer gives paths; a browser gives the bytes.
        let dropped: Vec<Picked> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| match (&f.path, &f.bytes) {
                    (Some(p), _) => Some(host::from_path(p.clone())),
                    (None, Some(b)) => Some(Picked { name: f.name.clone(), bytes: Ok(b.to_vec()), path: None }),
                    _ => None,
                })
                .collect()
        });
        if !dropped.is_empty() && !modal_open {
            self.open_picked(dropped, false);
        }

        self.title_bar(ctx);
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG()).inner_margin(egui::Margin { left: 6, right: 6, top: 4, bottom: 8 }))
            .show(ctx, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG())).show(ctx, |ui| {
            let card = ui.max_rect();
            ui.painter().rect(card, CornerRadius { nw: 8, ne: 0, sw: 0, se: 0 }, CARD(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(card.shrink(1.0)));
            match self.page {
                Page::Files => self.files_page(&mut ui),
                Page::Screen => self.screen_page(&mut ui),
                Page::Backup => self.backup_page(&mut ui),
                Page::Info => self.info_page(&mut ui),
                Page::Settings => self.settings_page(&mut ui),
                Page::Editor => self.editor_page(&mut ui),
            }
        });
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ctx.screen_rect().shrink(12.0);
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("drop")));
            p.rect(r, 10, BG().gamma_multiply(0.92), Stroke::new(2.0_f32, ACCENT()), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, "Drop to send to the calculator", semibold(20.0), TEXT());
        }
        self.send_dialog(ctx);
        self.rename_dialog(ctx);
        self.delete_dialog(ctx);
        self.backup_dialogs(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.daily_update_check(ctx);
            if !modal_open {
                self.update_toast(ctx);
            }
        }
        self.draw_toast(ctx);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl App {
    /// For an app left open: the check at launch only covers the first day.
    fn daily_update_check(&mut self, ctx: &egui::Context) {
        if !self.settings.auto_update || cfg!(debug_assertions) {
            return;
        }
        if crate::update::now().saturating_sub(self.settings.last_update_check) > crate::update::DAY {
            crate::update::check(ctx);
            self.settings.last_update_check = crate::update::now();
            self.save_settings();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(60 * 60));
    }

    /// Installing closes the app: why that would lose something right now.
    fn update_blocker(&self) -> Option<&'static str> {
        if self.busy.is_some() {
            Some("Wait for the calculator transfer to finish.")
        } else if self.editor.as_ref().is_some_and(|e| e.dirty()) {
            Some("Save or close your program first.")
        } else {
            None
        }
    }

    /// Offers a newer release on every page, bottom right.
    fn update_toast(&mut self, ctx: &egui::Context) {
        let Some(tag) = crate::update::available() else { return };
        if self.update_dismissed.as_ref() == Some(&tag) {
            return;
        }
        let downloading = crate::update::busy();
        let blocked = self.update_blocker();
        egui::Area::new(Id::new("update_toast")).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0)).show(ctx, |ui| {
            egui::Frame::new().fill(CARD()).stroke(Stroke::new(1.0_f32, BORDER())).corner_radius(8).inner_margin(12).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(egui::RichText::new(format!("RustyTI {tag} is available")).font(semibold(14.0)).color(TEXT()));
                // Download progress or why it failed.
                let status = crate::update::status();
                let note = blocked.map(str::to_owned).unwrap_or_else(|| {
                    if status.starts_with(&format!("{tag} is available")) { format!("You have v{}.", crate::update::VERSION) } else { status }
                });
                ui.label(egui::RichText::new(note).font(font(12.5)).color(TEXT()));
                if !downloading {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if blocked.is_none() {
                            if accent_button(ui, &format!("Update to {tag}")).clicked() {
                                crate::update::install(ctx);
                            }
                        }
                        if button(ui, "Later").clicked() {
                            self.update_dismissed = Some(tag.clone());
                        }
                    });
                }
            });
        });
    }
}

impl App {
    fn keyboard(&mut self, ctx: &egui::Context) {
        let search_focused = ctx.memory(|m| m.has_focus(Id::new("search")));
        let (ctrl_f, esc, del, ctrl_a, f5, ctrl_o) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::F),
                i.consume_key(Modifiers::NONE, Key::Escape),
                !search_focused && i.consume_key(Modifiers::NONE, Key::Delete),
                !search_focused && i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::F5),
                i.consume_key(Modifiers::COMMAND, Key::O),
            )
        });
        if ctrl_f {
            self.focus_search = true;
        }
        if esc {
            if !self.search.is_empty() {
                self.search.clear();
            } else {
                self.selected.clear();
            }
        }
        if f5 && self.dev.connected() {
            self.refresh();
        }
        if ctrl_o && self.dev.connected() {
            self.pick_and_send(ctx);
        }
        if self.page != Page::Files {
            return;
        }
        if ctrl_a {
            self.selected.extend(self.shown.iter().map(|&i| key(&self.vars[i])));
        }
        if del && !self.selected.is_empty() {
            self.confirm_delete = Some(self.selected_vars());
        }
    }

    fn title_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("title").exact_height(TITLE_H).show_separator_line(false).frame(egui::Frame::new().fill(BG())).show(ctx, |ui| {
            let bar = ui.max_rect();
            #[cfg(not(target_arch = "wasm32"))]
            window_controls(ui, ctx, bar);
            let logo = Rect::from_center_size(pos2(bar.left() + 24.0, bar.center().y), vec2(18.0, 18.0));
            ui.painter().image(self.logo.id(), logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            ui.painter().text(pos2(bar.left() + 42.0, bar.center().y), Align2::LEFT_CENTER, "RustyTI", font(12.5), SUBTLE());

            let w = (bar.width() - 2.0 * 160.0).clamp(160.0, 640.0);
            let sr = Rect::from_center_size(bar.center(), vec2(w, 32.0));
            ui.painter().rect_filled(sr, 6, SEARCH_BG());
            icon(ui, pos2(sr.left() + 18.0, sr.center().y), I_SEARCH, 13.0, SUBTLE());
            let edit_rect = Rect::from_min_max(pos2(sr.left() + 36.0, sr.top()), pos2(sr.right() - 10.0, sr.bottom()));
            let resp = ui.put(
                edit_rect,
                TextEdit::singleline(&mut self.search)
                    .id(Id::new("search"))
                    .frame(false)
                    .font(font(14.0))
                    .text_color(TEXT())
                    .vertical_align(Align::Center)
                    .margin(vec2(0.0, 0.0))
                    .hint_text(egui::RichText::new("Search calculator files (Ctrl+F)").color(SUBTLE())),
            );
            if resp.changed() {
                self.page = Page::Files;
            }
            if std::mem::take(&mut self.focus_search) {
                resp.request_focus();
            }
        });
    }


    fn nav_row(&self,ui: &mut Ui, rect: Rect, glyph: char, color: Color32, label: &str, trailing: &str, selected: bool) -> egui::Response {
        let resp = ui.interact(rect, Id::new(("nav", label)), Sense::click());
        let bg = if selected {
            NAV_SELECTED()
        } else if resp.hovered() {
            NAV_HOVER()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4, bg);
        icon(ui, pos2(rect.left() + 20.0, rect.center().y), glyph, 15.0, color);
        ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, label, font(14.0), TEXT());
        if !trailing.is_empty() {
            text_right(ui, pos2(rect.right() - 10.0, rect.center().y), trailing, font(12.5), SUBTLE());
        }
        label_info(&resp, WidgetType::Button, label);
        resp
    }

    fn status_line(&self) -> (String, String, Color32) {
        match (&self.status, &self.info) {
            (Some(Status::Connected), Some(info)) => (info.model.clone(), format!("Connected · OS {}", info.os), GREEN()),
            (Some(Status::NeedsDriver(_)), _) => ("TI-84 Plus CE".into(), "Needs one-time USB setup".into(), AMBER()),
            (Some(Status::Connecting), _) => ("Calculator found".into(), "Connecting…".into(), AMBER()),
            (Some(Status::Failed(_)), _) => ("Calculator found".into(), "Couldn't connect".into(), ACCENT()),
            _ => ("No calculator".into(), "Plug it in with a USB cable".into(), SUBTLE()),
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let (left, w) = (full.left(), full.width());
        let mut y = full.top() + 2.0;
        let mut row = |h: f32| {
            let r = Rect::from_min_size(pos2(left, y), vec2(w, h));
            y += h;
            r
        };
        let sep = |ui: &Ui, r: Rect| ui.painter().hline(r.left() + 8.0..=r.right() - 8.0, r.center().y, Stroke::new(1.0_f32, BORDER()));

        let dev = row(52.0);
        let resp = ui.interact(dev, Id::new("device-card"), Sense::click());
        let sel = self.page == Page::Info;
        if sel || resp.hovered() {
            ui.painter().rect_filled(dev, 6, if sel { NAV_SELECTED() } else { NAV_HOVER() });
        }
        let (title, sub, dot) = self.status_line();
        icon(ui, pos2(dev.left() + 20.0, dev.center().y), I_CALC, 18.0, TEXT());
        ui.painter().circle_filled(pos2(dev.left() + 28.0, dev.center().y + 8.0), 4.0, dot);
        text_fit(ui, pos2(dev.left() + 42.0, dev.center().y - 9.0), &title, semibold(14.0), TEXT(), w - 50.0);
        text_fit(ui, pos2(dev.left() + 42.0, dev.center().y + 10.0), &sub, font(12.5), SUBTLE(), w - 50.0);
        label_info(&resp, WidgetType::Button, &format!("{title}, {sub}. Show calculator info"));
        if resp.clicked() {
            self.page = Page::Info;
        }
        sep(ui, row(14.0));

        let kinds: Vec<u8> = self.vars.iter().map(|v| v.kind).collect();
        let count = |f: Filter| kinds.iter().filter(|&&k| f.matches(k)).count();
        let all = row(36.0);
        if self.nav_row(ui, all, I_HOME, TEXT(), "All items", &self.vars.len().to_string(), self.page == Page::Files && self.filter == Filter::All).clicked() {
            self.set_filter(Filter::All);
        }
        let head = row(34.0);
        icon(ui, pos2(head.left() + 20.0, head.center().y), I_FILTER, 14.0, SUBTLE());
        ui.painter().text(pos2(head.left() + 42.0, head.center().y), Align2::LEFT_CENTER, "Filters", semibold(14.0), TEXT());
        let tiles = row(64.0);
        let tile_w = tiles.width() / 3.0;
        for (i, (f, glyph, color)) in [(Filter::Programs, I_CODE, BLUE()), (Filter::Apps, I_APPS, PURPLE()), (Filter::Images, I_PHOTO, PINK())].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(tiles.left() + i as f32 * tile_w, tiles.top()), vec2(tile_w, tiles.height())).shrink(2.0);
            let resp = ui.interact(r, Id::new(("tile", i)), Sense::click());
            let selected = self.page == Page::Files && self.filter == f;
            if selected || resp.hovered() {
                ui.painter().rect_filled(r, 6, if selected { NAV_SELECTED() } else { NAV_HOVER() });
            }
            icon(ui, pos2(r.center().x, r.top() + 22.0), glyph, 20.0, color);
            ui.painter().text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, f.name(), font(13.0), TEXT());
            label_info(&resp, WidgetType::Button, &format!("{}: {}", f.name(), count(f)));
            if resp.clicked() {
                self.set_filter(f);
            }
        }
        for (f, glyph, color) in [(Filter::Lists, I_LIST, GREEN()), (Filter::Variables, I_VAR, AMBER())] {
            let r = row(36.0);
            if self.nav_row(ui, r, glyph, color, f.name(), &count(f).to_string(), self.page == Page::Files && self.filter == f).clicked() {
                self.set_filter(f);
            }
        }

        sep(ui, row(18.0));
        let head = row(34.0);
        icon(ui, pos2(head.left() + 20.0, head.center().y), I_DRIVE, 14.0, SUBTLE());
        ui.painter().text(pos2(head.left() + 42.0, head.center().y), Align2::LEFT_CENTER, "Storage", semibold(14.0), TEXT());
        let info = self.info.clone();
        for (label, mem) in [("RAM", info.as_ref().map(|i| i.ram)), ("Archive", info.as_ref().map(|i| i.archive))] {
            let r = row(40.0);
            let trailing = mem.map_or("—".into(), |(_, free)| format!("{} free", fmt_size(free)));
            if self.nav_row(ui, r, I_DRIVE, AMBER(), label, &trailing, false).clicked() {
                self.page = Page::Info;
            }
            if let Some((total, free)) = mem.filter(|m| m.0 > 0) {
                let bar = Rect::from_min_size(pos2(r.left() + 42.0, r.bottom() - 6.0), vec2(r.width() - 52.0, 2.5));
                ui.painter().rect_filled(bar, 1, CONTROL_BORDER());
                let mut fill = bar;
                fill.set_width(bar.width() * (1.0 - free as f32 / total as f32).clamp(0.0, 1.0));
                ui.painter().rect_filled(fill, 1, ACCENT());
            }
        }
        sep(ui, row(18.0));
        for (page, glyph, label) in [(Page::Screen, I_SCREEN, "Live screen"), (Page::Backup, I_BACKUP, "Backup & restore")] {
            let r = row(36.0);
            if self.nav_row(ui, r, glyph, TEXT(), label, "", self.page == page).clicked() {
                self.page = page;
                self.backups = None;
            }
        }
        if self.editor.is_some() {
            let r = row(36.0);
            let name = self.editor.as_ref().map_or(String::new(), |e| e.title());
            if self.nav_row(ui, r, I_EDIT, BLUE(), &name, "", self.page == Page::Editor).clicked() {
                self.page = Page::Editor;
            }
        }

        let settings = Rect::from_min_size(pos2(left, full.bottom() - 36.0), vec2(w, 36.0));
        ui.painter().hline(settings.left() + 8.0..=settings.right() - 8.0, settings.top() - 6.0, Stroke::new(1.0_f32, BORDER()));
        if self.nav_row(ui, settings, I_SETTINGS, TEXT(), "Settings", "", self.page == Page::Settings).clicked() {
            self.page = Page::Settings;
        }
    }

    fn set_filter(&mut self, f: Filter) {
        self.filter = f;
        self.page = Page::Files;
    }

    pub fn breadcrumb(&self, ui: &Ui, rect: Rect, parts: &[&str]) {
        let field = rect;
        ui.painter().rect_filled(field, 6, BG());
        let mut x = field.left() + 14.0;
        let root = self.info.as_ref().map_or("RustyTI".to_string(), |i| i.model.clone());
        for part in std::iter::once(root.as_str()).chain(parts.iter().copied()) {
            icon(ui, pos2(x, field.center().y), I_CHEVRON, 9.0, SUBTLE());
            x += 14.0;
            x += text_fit(ui, pos2(x, field.center().y), part, font(14.0), TEXT(), field.right() - x - 10.0) + 14.0;
        }
    }

    /// Shown instead of a page's content while there's no working connection.
    pub fn not_connected(&mut self, ui: &mut Ui, area: Rect) -> bool {
        if self.status == Some(Status::Connected) {
            return false;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(area.center() - vec2(0.0, 30.0), vec2(area.width().min(520.0), 300.0))));
        child.vertical_centered(|ui| {
            icon(ui, ui.cursor().min + vec2(ui.available_width() / 2.0, 24.0), I_USB, 40.0, SUBTLE());
            ui.add_space(60.0);
            #[cfg(target_arch = "wasm32")]
            let web = crate::web::has_webusb();
            let (title, body) = match &self.status {
                #[cfg(target_arch = "wasm32")]
                _ if !web => (
                    "This browser can't use USB",
                    "Open this page in Chrome, Edge or Opera on a computer. Firefox, Safari and phone browsers don't support WebUSB.",
                ),
                #[cfg(target_arch = "wasm32")]
                Some(Status::Failed(_)) => (
                    "Couldn't connect",
                    "Turn the calculator on and go to the home screen. Close TI Connect CE and any other tab using it, then unplug it and plug it back in. \
                     On Windows the calculator's USB port needs the WinUSB driver: set it up once with the RustyTI Windows app.",
                ),
                #[cfg(target_arch = "wasm32")]
                Some(Status::Searching) | None => (
                    "Connect your calculator",
                    "Plug your TI-84 Plus CE into this computer with a USB cable, then click Connect and pick it from the list. After that it connects automatically.",
                ),
                Some(Status::NeedsDriver(_)) => (
                    "Set up this USB port",
                    "Windows found your calculator but has no driver for it. RustyTI can use Microsoft's built-in WinUSB driver: no download needed. \
                     Windows will ask for permission once for each USB port you use.",
                ),
                Some(Status::Connecting) => ("Connecting…", "Talking to the calculator."),
                #[cfg(not(target_arch = "wasm32"))]
                Some(Status::Failed(_)) => (
                    "Couldn't connect",
                    "Turn the calculator on, go to the home screen, and unplug it and plug it back in. If it keeps failing, see Diagnostics on the calculator info page.",
                ),
                _ => ("Connect your calculator", "Plug your TI-84 Plus CE (or another CE model) into this PC with a USB cable. It shows up here automatically."),
            };
            ui.label(egui::RichText::new(title).font(semibold(18.0)).color(TEXT()));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(body).font(font(13.5)).color(SUBTLE()));
            if let Some(Status::Failed(e)) = &self.status {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(e).font(font(12.5)).color(ACCENT()));
            }
            ui.add_space(14.0);
            #[cfg(target_arch = "wasm32")]
            if web && !matches!(self.status, Some(Status::Connecting)) && accent_button(ui, "Connect calculator").clicked() {
                crate::device::pair(self.dev.state.clone());
            }
            if let Some(Status::NeedsDriver(port)) = self.status.clone() {
                if self.binding_busy {
                    ui.label(egui::RichText::new("Waiting for Windows… approve the permission prompt.").font(font(13.5)).color(TEXT()));
                } else if accent_button(ui, "Set up this USB port").clicked() {
                    self.set_up_port(port.instance_id.clone());
                }
            }
        });
        true
    }

    fn files_page(&mut self, ui: &mut Ui) {
        let card = ui.max_rect();
        let show_preview = self.settings.show_preview && card.width() > 780.0;
        let list_area = if show_preview { Rect::from_min_max(card.min, pos2(card.right() - PREVIEW_W, card.bottom())) } else { card };
        let connected = self.status == Some(Status::Connected);

        let bar = Rect::from_min_size(card.min + vec2(12.0, 10.0), vec2(card.width() - 24.0, 34.0));
        let mut tools = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)));
        let pane = tool_button(&mut tools, I_PANE, "", if self.settings.show_preview { ACCENT() } else { TEXT() });
        if self.settings.show_preview {
            tools.painter().rect_stroke(pane.rect, 4, Stroke::new(1.0_f32, CONTROL_BORDER()), StrokeKind::Inside);
        }
        if pane.clicked() {
            self.settings.show_preview = !self.settings.show_preview;
            self.save_settings();
        }
        tools.add_space(4.0);
        let idle = self.busy.is_none();
        if self.selected.is_empty() {
            if tool_button_if(&mut tools, I_REFRESH, "Refresh", TEXT(), connected && idle).clicked() {
                self.refresh();
            }
            if tool_button_if(&mut tools, I_UPLOAD, "Send files", TEXT(), connected).clicked() {
                self.pick_and_send(&tools.ctx().clone());
            }
            if !self.shown.is_empty() && tool_button(&mut tools, I_SELECT_ALL, "Select all", TEXT()).clicked() {
                self.selected.extend(self.shown.iter().map(|&i| key(&self.vars[i])));
            }
        } else {
            let sel = self.selected_vars();
            if tool_button(&mut tools, I_CLEAR_SEL, "Clear", TEXT()).clicked() {
                self.selected.clear();
            }
            if tool_button(&mut tools, I_DELETE, &format!("Delete ({})", sel.len()), ACCENT()).clicked() {
                self.confirm_delete = Some(sel.clone());
            }
            if sel.iter().any(|v| v.archived && v.kind != TYPE_APP) && tool_button(&mut tools, I_ARCHIVE, "To RAM", TEXT()).clicked() {
                self.set_archived(sel.clone(), false);
            }
            if sel.iter().any(|v| !v.archived && v.kind != TYPE_APP) && tool_button(&mut tools, I_ARCHIVE, "To Archive", TEXT()).clicked() {
                self.set_archived(sel.clone(), true);
            }
            if tool_button(&mut tools, I_DOWNLOAD, "Save to PC", TEXT()).clicked() {
                self.save_to_pc(sel);
            }
        }
        let crumb_right = tools.min_rect().left() - 12.0;
        self.breadcrumb(ui, Rect::from_min_max(bar.min, pos2(crumb_right.max(bar.left() + 120.0), bar.bottom())), &[self.filter.name()]);

        let footer_h = 30.0;
        let body = Rect::from_min_max(pos2(card.left(), bar.bottom() + 8.0), pos2(card.right(), card.bottom() - footer_h));
        if self.not_connected(ui, body) {
            self.footer(ui, card, footer_h);
            return;
        }

        let lx = list_area.left();
        let lw = list_area.width();
        let size_r = list_area.right() - 24.0;
        let loc_x = size_r - 170.0;
        let type_x = loc_x - if lw > 560.0 { 140.0 } else { 0.0 };
        let name_x = lx + 72.0;
        let y = bar.bottom() + 8.0;
        let header = Rect::from_min_max(pos2(lx, y), pos2(list_area.right(), y + 30.0));
        let hy = header.center().y;
        let mut cols = vec![(Col::Name, "Name", name_x, false)];
        if type_x < loc_x {
            cols.push((Col::Type, "Type", type_x, false));
        }
        cols.push((Col::Location, "Location", loc_x, false));
        cols.push((Col::Size, "Size", size_r, true));
        for (col, label, x, right_aligned) in cols {
            let on = self.sort.0 == col;
            let (f, color) = if on { (semibold(13.0), TEXT()) } else { (font(13.0), SUBTLE()) };
            let w = ui.fonts(|fo| fo.layout_no_wrap(label.into(), f.clone(), color).size().x);
            let l = if right_aligned { x - w - 16.0 } else { x };
            let hit = Rect::from_min_max(pos2(l - 6.0, header.top() + 2.0), pos2(l + w + 22.0, header.bottom() - 2.0));
            let resp = ui.interact(hit, Id::new(("sort", label)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().rect_filled(hit, 4, NAV_HOVER());
            }
            ui.painter().text(pos2(l, hy), Align2::LEFT_CENTER, label, f, color);
            if on {
                icon(ui, pos2(l + w + 9.0, hy), if self.sort.1 { I_DOWN } else { I_UP }, 10.0, TEXT());
            }
            label_info(&resp, WidgetType::Button, &format!("Sort by {label}"));
            if resp.clicked() {
                self.sort = if on { (col, !self.sort.1) } else { (col, col == Col::Size) };
            }
        }

        let list_rect = Rect::from_min_max(pos2(lx, header.bottom() + 2.0), pos2(list_area.right(), card.bottom() - footer_h));
        if self.shown.is_empty() {
            let msg = if !self.search.is_empty() {
                "No matches"
            } else if self.vars.is_empty() {
                "The calculator is empty. Drop files here to send them."
            } else {
                "Nothing here. Drop files here to send them."
            };
            ui.painter().text(list_rect.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, msg, font(14.0), SUBTLE());
        } else {
            let off = self.rubber_list.update(ui, list_rect);
            let mut list_ui = rubber_child(ui, list_rect, off);
            list_ui.spacing_mut().item_spacing.y = 0.0;
            let mods = ui.input(|i| i.modifiers);
            let area = egui::ScrollArea::vertical().id_salt(("list", self.filter as u8)).auto_shrink([false, false]);
            let out = area.show_rows(&mut list_ui, ROW_H, self.shown.len(), |ui, range| {
                for pos in range {
                    self.row(ui, pos, mods, (name_x, type_x, loc_x, size_r));
                }
            });
            self.rubber_list.edges(&out);
        }
        self.footer(ui, card, footer_h);

        if show_preview {
            let pane = Rect::from_min_max(pos2(list_area.right(), header.top()), pos2(card.right(), card.bottom() - footer_h));
            ui.painter().vline(pane.left(), pane.top()..=pane.bottom() - 8.0, Stroke::new(1.0_f32, BORDER()));
            let mut pane_ui = ui.new_child(UiBuilder::new().max_rect(pane.shrink2(vec2(16.0, 6.0))));
            self.preview_pane(&mut pane_ui);
        }
    }

    fn footer(&self, ui: &Ui, card: Rect, h: f32) {
        let y = card.bottom() - h / 2.0;
        if let Some((label, frac)) = &self.busy {
            let w = 180.0;
            let bar = Rect::from_min_size(pos2(card.right() - w - 16.0, y - 2.0), vec2(w, 4.0));
            ui.painter().rect_filled(bar, 2, CONTROL_BORDER());
            let mut fill = bar;
            fill.set_width(bar.width() * frac.max(0.02));
            ui.painter().rect_filled(fill, 2, ACCENT());
            text_fit(ui, pos2(card.left() + 16.0, y), label, font(12.5), TEXT(), card.width() - w - 50.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let total: u64 = self.shown.iter().map(|&i| self.vars[i].size as u64).sum();
        let mut status = format!("{} item{} · {}", self.shown.len(), plural(self.shown.len()), fmt_size(total));
        if !self.selected.is_empty() {
            let sel: u64 = self.vars.iter().filter(|v| self.selected.contains(&key(v))).map(|v| v.size as u64).sum();
            status += &format!("  ·  {} selected · {}", self.selected.len(), fmt_size(sel));
        }
        ui.painter().text(pos2(card.left() + 16.0, y), Align2::LEFT_CENTER, status, font(12.5), SUBTLE());
    }

    fn row(&mut self, ui: &mut Ui, pos: usize, mods: Modifiers, cols: (f32, f32, f32, f32)) {
        let (name_x, type_x, loc_x, size_r) = cols;
        let v = self.vars[self.shown[pos]].clone();
        let k = key(&v);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let selected = self.selected.contains(&k);
        if resp.hovered() {
            self.preview = Some(k.clone());
        }
        let bg = if selected {
            ROW_SELECTED()
        } else if resp.hovered() {
            ROW_HOVER()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect.shrink2(vec2(6.0, 1.0)), 4, bg);
        let cb = ui.interact(Rect::from_min_max(rect.min, pos2(rect.left() + 38.0, rect.bottom())), Id::new(("cb", &k)), Sense::click());
        if resp.hovered() || cb.hovered() || !self.selected.is_empty() {
            checkbox_mark(ui, Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(16.0, 16.0)), selected);
        }
        let (glyph, color) = kind_icon(v.kind);
        icon(ui, pos2(rect.left() + 52.0, rect.center().y), glyph, 17.0, color);
        let mut nx = name_x;
        if v.kind == 0x06 {
            icon(ui, pos2(nx + 7.0, rect.center().y), I_LOCK, 12.0, AMBER());
            nx += 20.0;
        }
        let name_end = if type_x < loc_x { type_x } else { loc_x };
        text_fit(ui, pos2(nx, rect.center().y), &v.name, font(14.0), TEXT(), name_end - nx - 16.0);
        if type_x < loc_x {
            ui.painter().text(pos2(type_x, rect.center().y), Align2::LEFT_CENTER, files::kind_name(v.kind), font(13.0), SUBTLE());
        }
        ui.painter().text(pos2(loc_x, rect.center().y), Align2::LEFT_CENTER, if v.archived { "Archive" } else { "RAM" }, font(13.0), SUBTLE());
        text_right(ui, pos2(size_r, rect.center().y), &fmt_size(v.size as u64), font(13.0), SUBTLE());
        label_info(&resp, WidgetType::Button, &format!("{}: {}, {}", files::kind_name(v.kind), v.name, if v.archived { "Archive" } else { "RAM" }));

        if resp.double_clicked() && !mods.shift && !mods.command {
            if can_open(v.kind) { self.open_var(&v) } else { self.save_to_pc(vec![v.clone()]) }
        } else if resp.clicked() || cb.clicked() {
            let keys: Vec<Key2> = self.shown.iter().map(|&i| key(&self.vars[i])).collect();
            click_select(&mut self.selected, &mut self.anchor, &keys, pos, mods, cb.clicked());
        }
        resp.context_menu(|ui| {
            let targets = if selected && self.selected.len() > 1 { self.selected_vars() } else { vec![v.clone()] };
            if targets.len() == 1 && can_open(v.kind) && ui.button("Open").clicked() {
                self.open_var(&v);
                ui.close_menu();
            }
            if ui.button("Save to PC…").clicked() {
                self.save_to_pc(targets.clone());
                ui.close_menu();
            }
            if targets.len() == 1 && can_rename(&v) && ui.button("Rename…").clicked() {
                self.rename = Some((v.clone(), v.name.clone()));
                ui.close_menu();
            }
            if targets.iter().any(|t| !t.archived && t.kind != TYPE_APP) && ui.button("Move to Archive").clicked() {
                self.set_archived(targets.clone(), true);
                ui.close_menu();
            }
            if targets.iter().any(|t| t.archived && t.kind != TYPE_APP) && ui.button("Move to RAM").clicked() {
                self.set_archived(targets.clone(), false);
                ui.close_menu();
            }
            if ui.button(if targets.len() > 1 { format!("Delete {} items", targets.len()) } else { "Delete".into() }).clicked() {
                self.confirm_delete = Some(targets);
                ui.close_menu();
            }
        });
    }

    fn preview_pane(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let Some(v) = self.preview.as_ref().and_then(|k| self.vars.iter().find(|v| key(v) == *k)).cloned() else {
            ui.painter().text(area.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, "Hover over an item to preview it", font(13.5), SUBTLE());
            return;
        };
        let (glyph, color) = kind_icon(v.kind);
        let mut y = area.top() + 18.0;
        icon(ui, pos2(area.left() + 10.0, y), glyph, 16.0, color);
        ui.painter().text(pos2(area.left() + 28.0, y), Align2::LEFT_CENTER, files::kind_name(v.kind), semibold(15.0), TEXT());
        y += 34.0;
        text_fit(ui, pos2(area.left(), y), &v.name, semibold(22.0), TEXT(), area.width());
        y += 30.0;
        for (label, value) in [
            ("Size", fmt_size(v.size as u64)),
            ("Stored in", if v.archived { "Archive (Flash)".into() } else { "RAM".into() }),
            ("File type", format!(".{}", files::extension(v.kind))),
        ] {
            ui.painter().text(pos2(area.left(), y), Align2::LEFT_CENTER, label, font(13.0), SUBTLE());
            text_right(ui, pos2(area.right(), y), &value, font(13.0), TEXT());
            y += 24.0;
        }
        if v.kind == 0x06 {
            text_fit(ui, pos2(area.left(), y), "Protected program: opens read-only", font(12.5), AMBER(), area.width());
            y += 24.0;
        }
        y += 10.0;
        let mut col = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(pos2(area.left() - 4.0, y), area.max)).layout(Layout::top_down(Align::Min)));
        if can_open(v.kind) && tool_button(&mut col, I_EDIT, if v.kind == 0x15 { "View" } else { "Open in editor" }, BLUE()).clicked() {
            self.open_var(&v);
        }
        if tool_button(&mut col, I_DOWNLOAD, "Save to PC", TEXT()).clicked() {
            self.save_to_pc(vec![v.clone()]);
        }
        if can_rename(&v) && tool_button(&mut col, I_RENAME, "Rename", TEXT()).clicked() {
            self.rename = Some((v.clone(), v.name.clone()));
        }
        if v.kind != TYPE_APP && tool_button(&mut col, I_ARCHIVE, if v.archived { "Move to RAM" } else { "Move to Archive" }, TEXT()).clicked() {
            self.set_archived(vec![v.clone()], !v.archived);
        }
        if tool_button(&mut col, I_DELETE, "Delete", ACCENT()).clicked() {
            self.confirm_delete = Some(vec![v.clone()]);
        }
    }

    fn send_dialog(&mut self, ctx: &egui::Context) {
        let Some(plan) = &mut self.send else { return };
        let mut close = false;
        let mut go = false;
        let exists = |vars: &[Var], it: &Item| vars.iter().find(|v| v.name == it.name() && device::same_slot(v.kind, it.kind())).cloned();
        let conflict = plan.decisions.as_ref().and_then(|d| (0..plan.items.len()).find(|&i| d[i].is_none() && exists(&self.vars, &plan.items[i]).is_some()));
        let modal = egui::Modal::new(Id::new("send")).show(ctx, |ui| {
            ui.set_width(440.0);
            if let (Some(i), true) = (conflict, plan.restore) {
                // Restores list every clash at once, skipping them unless asked to replace.
                let clashes: Vec<usize> = (i..plan.items.len()).filter(|&j| exists(&self.vars, &plan.items[j]).is_some()).collect();
                let n = clashes.len();
                modal_title(ui, &format!("{n} item{} already on the calculator", if n == 1 { " is" } else { "s are" }));
                subtle(ui, "Skip keeps the calculator's copies. Replace overwrites them with the ones from the backup.");
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    for &j in &clashes {
                        let it = &plan.items[j];
                        ui.horizontal(|ui| {
                            let (glyph, color) = kind_icon(it.kind());
                            ui.label(egui::RichText::new(glyph.to_string()).font(icon_font(14.0)).color(color));
                            ui.label(egui::RichText::new(it.name()).font(font(13.5)).color(TEXT()));
                            ui.label(egui::RichText::new(files::kind_name(it.kind())).font(font(12.5)).color(SUBTLE()));
                        });
                    }
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let skip = accent_button(ui, &format!("Skip {}", if n == 1 { "it" } else { "them" })).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
                    let replace = button(ui, &format!("Replace {}", if n == 1 { "it" } else { "them" })).clicked();
                    close = button(ui, "Cancel restore").clicked();
                    if let (true, Some(d)) = (skip || replace, plan.decisions.as_mut()) {
                        for &j in &clashes {
                            d[j] = Some(replace);
                        }
                    }
                });
                return;
            }
            if let Some(i) = conflict {
                let it = &plan.items[i];
                let remaining = (i..plan.items.len()).filter(|&j| exists(&self.vars, &plan.items[j]).is_some()).count();
                modal_title(ui, &format!("{} already exists", it.name()));
                subtle(ui, &format!("The calculator already has a {} named {}. Replace it with the one you're sending?", files::kind_name(it.kind()).to_lowercase(), it.name()));
                ui.add_space(8.0);
                if remaining > 1 {
                    checkbox(ui, &mut plan.apply_all, &format!("Do this for all {remaining} conflicts"));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let mut pick = None;
                    if accent_button(ui, "Replace").clicked() {
                        pick = Some(true);
                    }
                    if button(ui, "Skip").clicked() {
                        pick = Some(false);
                    }
                    close = button(ui, "Cancel").clicked();
                    if let (Some(p), Some(d)) = (pick, plan.decisions.as_mut()) {
                        for j in i..d.len() {
                            if j == i || (plan.apply_all && d[j].is_none() && exists(&self.vars, &plan.items[j]).is_some()) {
                                d[j] = Some(p);
                            }
                        }
                    }
                });
                return;
            }
            let n = plan.items.len();
            modal_title(ui, &if plan.restore { format!("Restore {n} item{}", if n == 1 { "" } else { "s" }) } else { format!("Send {n} item{} to the calculator", if n == 1 { "" } else { "s" }) });
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for it in &plan.items {
                    ui.horizontal(|ui| {
                        let (glyph, color) = kind_icon(it.kind());
                        ui.label(egui::RichText::new(glyph.to_string()).font(icon_font(14.0)).color(color));
                        ui.label(egui::RichText::new(it.name()).font(font(13.5)).color(TEXT()));
                        ui.label(egui::RichText::new(files::kind_name(it.kind())).font(font(12.5)).color(SUBTLE()));
                    });
                }
            });
            for p in &plan.problems {
                ui.label(egui::RichText::new(format!("Can't send {p}")).font(font(12.5)).color(ACCENT()));
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Store in").font(semibold(13.5)).color(TEXT()));
            let mut options = vec![(Loc::Archive, "Archive"), (Loc::Ram, "RAM")];
            if plan.restore {
                options.insert(0, (Loc::AsSaved, "Where it was"));
            }
            if let Some(l) = segmented(ui, "loc", &options, plan.loc) {
                plan.loc = l;
            }
            subtle(ui, "Archive survives RAM clears and crashes. Apps always go to Archive.");
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                go = accent_button(ui, if plan.restore { "Restore" } else { "Send" }).clicked();
                close = button(ui, "Cancel").clicked();
            });
        });
        if go {
            plan.decisions = Some(vec![None; plan.items.len()]);
        }
        if close || (conflict.is_none() && modal.should_close()) {
            self.send = None;
            return;
        }
        let done = plan.decisions.as_ref().is_some_and(|_| conflict.is_none()) && !go;
        if done || (go && !plan.items.iter().any(|it| exists(&self.vars, it).is_some())) {
            let Some(plan) = self.send.take() else { return };
            let decisions = plan.decisions.unwrap_or_else(|| vec![None; plan.items.len()]);
            let out: Vec<Outgoing> = plan
                .items
                .into_iter()
                .zip(decisions)
                .filter(|(_, d)| *d != Some(false))
                .map(|(item, _)| {
                    let archive = match plan.loc {
                        Loc::Archive => true,
                        Loc::Ram => false,
                        Loc::AsSaved => matches!(&item, Item::Var(e) if e.archived),
                    };
                    let replace = exists(&self.vars, &item);
                    Outgoing { item, archive, replace }
                })
                .collect();
            if out.is_empty() {
                return self.toast("Nothing to send: every item was skipped");
            }
            let label = format!("Sending {} item{}", out.len(), if out.len() == 1 { "" } else { "s" });
            self.dev.run(&label, async move |c, ctl| device::send_items(c, ctl, out).await);
        }
    }

    fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some((v, name)) = &mut self.rename else { return };
        let mut close = false;
        let mut go = false;
        let check = check_name(v.kind, name).and_then(|_| {
            let taken = self.vars.iter().any(|o| o.name == *name && device::same_slot(o.kind, v.kind) && o.name != v.name);
            if taken { Err("That name is already used".into()) } else { Ok(()) }
        });
        let modal = egui::Modal::new(Id::new("rename")).show(ctx, |ui| {
            ui.set_width(360.0);
            modal_title(ui, &format!("Rename {}", v.name));
            let resp = ui.add(TextEdit::singleline(name).font(font(14.0)).desired_width(f32::INFINITY));
            resp.request_focus();
            match &check {
                Err(e) => {
                    ui.label(egui::RichText::new(e).font(font(12.5)).color(ACCENT()));
                }
                Ok(()) => subtle(ui, "Letters are converted to capitals for programs."),
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                go = (accent_button(ui, "Rename").clicked() || ui.input(|i| i.key_pressed(Key::Enter))) && check.is_ok() && *name != v.name;
                close = button(ui, "Cancel").clicked();
            });
        });
        if v.kind != 0x15 {
            *name = name.to_uppercase();
        }
        if go {
            let (v, name) = (v.clone(), name.clone());
            self.dev.run(&format!("Renaming {}", v.name), async move |c, ctl| {
                c.rename(&v, &name).await?;
                device::refresh(c, ctl).await?;
                ctl.toast(format!("Renamed {} to {name}", v.name));
                Ok(())
            });
        }
        if go || close || modal.should_close() {
            self.rename = None;
        }
    }

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(vars) = &self.confirm_delete else { return };
        let (mut go, mut close) = (false, false);
        let modal = egui::Modal::new(Id::new("delete")).show(ctx, |ui| {
            ui.set_width(380.0);
            let what = if let [v] = vars.as_slice() { v.name.clone() } else { format!("{} items", vars.len()) };
            modal_title(ui, &format!("Delete {what}?"));
            subtle(ui, "They're removed from the calculator for good. Save them to your PC first if you might need them.");
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                go = accent_button(ui, "Delete").clicked();
                close = button(ui, "Cancel").clicked();
            });
        });
        if go {
            let vars = vars.clone();
            self.dev.run("Deleting", async move |c, ctl| {
                let mut failed = Vec::new();
                for v in &vars {
                    match c.delete(v).await {
                        Err(e) if e.is_fatal() => return Err(e),
                        Err(e) => failed.push(format!("{}: {e}", v.name)),
                        Ok(()) => {}
                    }
                }
                device::refresh(c, ctl).await?;
                let n = vars.len() - failed.len();
                ctl.toast(format!("Deleted {n} item{}", if n == 1 { "" } else { "s" }));
                if !failed.is_empty() {
                    ctl.toast(failed.join("; "));
                }
                Ok(())
            });
            self.selected.clear();
        }
        if go || close || modal.should_close() {
            self.confirm_delete = None;
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        while self.toasts.front().is_some_and(|t| t.1 >= 0.0 && now - t.1 > 4.5) {
            self.toasts.pop_front();
        }
        let Some((msg, start)) = self.toasts.front_mut() else { return };
        if *start < 0.0 {
            *start = now;
        }
        let screen = ctx.screen_rect();
        let galley = ctx.fonts(|f| f.layout(msg.clone(), font(13.5), TEXT(), (screen.width() - 120.0).min(640.0)));
        let size = galley.size() + vec2(32.0, 20.0);
        let mut rect = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 40.0 - size.y / 2.0), size);
        // Sit above the update toast instead of covering its buttons.
        let update = egui::LayerId::new(egui::Order::Middle, Id::new("update_toast"));
        if let Some(u) = ctx.memory(|m| m.areas().visible_last_frame(&update).then(|| m.area_rect(update.id)).flatten()) {
            if u.intersects(rect) {
                rect = rect.translate(vec2(0.0, u.top() - 8.0 - rect.bottom()));
            }
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("toast")));
        p.rect(rect, 8, CARD(), Stroke::new(1.0_f32, BORDER()), StrokeKind::Inside);
        p.galley(rect.min + vec2(16.0, 10.0), galley, TEXT());
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// Dragging, double-click to maximize, and the minimize/maximize/close buttons of the borderless window.
#[cfg(not(target_arch = "wasm32"))]
fn window_controls(ui: &mut Ui, ctx: &egui::Context, bar: Rect) {
    let drag = ui.interact(bar, Id::new("drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    let mut x = bar.right();
    for (glyph, label) in [(I_CLOSE, "Close"), (if maximized { I_RESTORE } else { I_MAX }, "Maximize"), (I_MIN, "Minimize")] {
        let r = Rect::from_min_max(pos2(x - 46.0, bar.top()), pos2(x, bar.top() + 34.0));
        x -= 46.0;
        let resp = ui.interact(r, Id::new(label), Sense::click());
        let close = glyph == I_CLOSE;
        if resp.hovered() {
            ui.painter().rect_filled(r, 0, if close { ACCENT() } else { NAV_HOVER() });
        }
        icon(ui, r.center(), glyph, 10.0, if close && resp.hovered() { Color32::WHITE } else { TEXT() });
        label_info(&resp, WidgetType::Button, label);
        if resp.clicked() {
            ctx.send_viewport_cmd(match label {
                "Close" => ViewportCommand::Close,
                "Maximize" => ViewportCommand::Maximized(!maximized),
                _ => ViewportCommand::Minimized(true),
            });
        }
    }
}
/// Explorer-style selection for a click on row `pos` of `shown`. Ctrl toggles one item, Shift selects the
/// range from the last clicked item, Ctrl+Shift adds that range. A plain click on a row's checkbox toggles it;
/// a plain click on the row itself selects only that row.
fn click_select<K: Clone + Eq + std::hash::Hash>(selected: &mut HashSet<K>, anchor: &mut Option<K>, shown: &[K], pos: usize, mods: Modifiers, checkbox: bool) {
    let k = shown[pos].clone();
    if mods.shift {
        let from = anchor.as_ref().and_then(|a| shown.iter().position(|s| s == a)).unwrap_or(pos);
        if !mods.command {
            selected.clear();
        }
        anchor.get_or_insert(k);
        selected.extend(shown[from.min(pos)..=from.max(pos)].iter().cloned());
    } else if mods.command || checkbox {
        if !selected.remove(&k) {
            selected.insert(k.clone());
        }
        *anchor = Some(k);
    } else {
        *selected = HashSet::from([k.clone()]);
        *anchor = Some(k);
    }
}

#[cfg(test)]
mod selection_tests {
    use super::click_select;
    use eframe::egui::Modifiers;
    use std::collections::HashSet;

    const PLAIN: Modifiers = Modifiers::NONE;
    const CTRL: Modifiers = Modifiers::COMMAND;
    const SHIFT: Modifiers = Modifiers::SHIFT;

    fn run(clicks: &[(usize, Modifiers, bool)]) -> Vec<usize> {
        let shown: Vec<usize> = (0..10).collect();
        let (mut sel, mut anchor) = (HashSet::new(), None);
        for &(pos, mods, cb) in clicks {
            click_select(&mut sel, &mut anchor, &shown, pos, mods, cb);
        }
        let mut v: Vec<usize> = sel.into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn rows_and_checkboxes_follow_ctrl_and_shift() {
        for cb in [false, true] {
            // Ctrl picks separate items and toggles them off again.
            assert_eq!(run(&[(1, CTRL, cb), (4, CTRL, cb), (7, CTRL, cb)]), [1, 4, 7]);
            assert_eq!(run(&[(1, CTRL, cb), (4, CTRL, cb), (1, CTRL, cb)]), [4]);
            // Shift picks the range from the last clicked item, in either direction.
            assert_eq!(run(&[(2, PLAIN, cb), (5, SHIFT, cb)]), [2, 3, 4, 5]);
            assert_eq!(run(&[(6, PLAIN, cb), (3, SHIFT, cb)]), [3, 4, 5, 6]);
            // Shift again moves the range end and keeps the same start.
            assert_eq!(run(&[(2, PLAIN, cb), (5, SHIFT, cb), (0, SHIFT, cb)]), [0, 1, 2]);
            // Ctrl+Shift adds a range to separate picks.
            assert_eq!(run(&[(0, CTRL, cb), (5, CTRL, cb), (8, CTRL | SHIFT, cb)]), [0, 5, 6, 7, 8]);
            // Shift with nothing clicked yet selects just that item.
            assert_eq!(run(&[(3, SHIFT, cb)]), [3]);
        }
        // A plain checkbox click adds; a plain row click replaces.
        assert_eq!(run(&[(1, PLAIN, true), (4, PLAIN, true)]), [1, 4]);
        assert_eq!(run(&[(1, PLAIN, true), (4, PLAIN, false)]), [4]);
    }
}