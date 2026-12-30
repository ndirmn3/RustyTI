use super::style::*;
use super::{App, Filter, Page};
use crate::backup;
use crate::calc::{SCREEN_H, SCREEN_W, TYPE_APP};
use crate::device::{lock, Status};
use crate::settings::Theme;
use eframe::egui::{pos2, vec2, Align, Align2, Color32, Layout, Rect, Sense, Stroke, Ui, UiBuilder};
use std::path::PathBuf;

const CEDEV_URL: &str = "https://ce-programming.github.io/toolchain/";

fn setting_row(ui: &mut Ui, glyph: char, title: &str, desc: &str, control_w: f32, control: impl FnOnce(&mut Ui)) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(rect.shrink2(vec2(6.0, 1.0)), 4, ROW_HOVER());
    }
    icon(ui, pos2(rect.left() + 28.0, rect.center().y), glyph, 17.0, TEXT());
    let tx = rect.left() + 56.0;
    text_fit(ui, pos2(tx, rect.center().y - 10.0), title, font(14.0), TEXT(), rect.width() - control_w - 70.0);
    text_fit(ui, pos2(tx, rect.center().y + 10.0), desc, font(12.5), SUBTLE(), rect.width() - control_w - 70.0);
    let ctrl = Rect::from_min_max(pos2(rect.right() - control_w, rect.top()), pos2(rect.right() - 20.0, rect.bottom()));
    let mut cui = ui.new_child(UiBuilder::new().max_rect(ctrl).layout(Layout::right_to_left(Align::Center)));
    control(&mut cui);
}

fn info_row(ui: &mut Ui, label: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, label, font(13.5), SUBTLE());
    text_fit(ui, pos2(rect.left() + 200.0, rect.center().y), value, font(13.5), TEXT(), rect.width() - 216.0);
    ui.painter().hline(rect.left() + 16.0..=rect.right() - 16.0, rect.bottom(), Stroke::new(1.0_f32, BORDER()));
}

fn usage(total: u64, free: u64) -> String {
    if total == 0 {
        return "Not reported".into();
    }
    format!("{} used of {} · {} free", fmt_size(total.saturating_sub(free)), fmt_size(total), fmt_size(free))
}

fn png_bytes(rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, SCREEN_W as u32, SCREEN_H as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())?;
    drop(w);
    Ok(out)
}

impl App {
    fn toolbar(&mut self, ui: &mut Ui, crumbs: &[&str], tools: impl FnOnce(&mut Self, &mut Ui)) -> Rect {
        let card = ui.max_rect();
        let bar = Rect::from_min_size(card.min + vec2(12.0, 10.0), vec2(card.width() - 24.0, 34.0));
        let mut t = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)));
        tools(self, &mut t);
        let right = t.min_rect().left() - 12.0;
        self.breadcrumb(ui, Rect::from_min_max(bar.min, pos2(right.max(bar.left() + 120.0), bar.bottom())), crumbs);
        Rect::from_min_max(pos2(card.left(), bar.bottom() + 10.0), card.max)
    }

    pub fn screen_page(&mut self, ui: &mut Ui) {
        let connected = self.status == Some(Status::Connected);
        let have = self.screen.is_some();
        let body = self.toolbar(ui, &["Live screen"], |app, t| {
            let (glyph, label) = if app.paused { (I_PLAY, "Resume") } else { (I_PAUSE, "Pause") };
            if tool_button_if(t, glyph, label, TEXT(), connected).clicked() {
                app.paused = !app.paused;
            }
            if tool_button_if(t, I_SAVE, "Save PNG", TEXT(), have).clicked() {
                app.save_screen();
            }
            #[cfg(not(target_arch = "wasm32"))]
            if tool_button_if(t, I_COPY, "Copy", TEXT(), have).clicked() {
                app.copy_screen();
            }
            t.add_space(8.0);
            let options = [(1u8, "1×"), (2, "2×"), (3, "3×")];
            if let Some(z) = segmented(t, "zoom", &options, app.settings.zoom.clamp(1, 3)) {
                app.settings.zoom = z;
                app.save_settings();
            }
        });
        if self.not_connected(ui, body) {
            return;
        }
        let Some((_, tex, _)) = &self.screen else {
            ui.painter().text(body.center(), Align2::CENTER_CENTER, "Waiting for the first picture…", font(14.0), SUBTLE());
            return;
        };
        let natural = vec2(SCREEN_W as f32, SCREEN_H as f32);
        let avail = body.shrink(24.0);
        let scale = (self.settings.zoom.clamp(1, 3) as f32).min(avail.width() / natural.x).min(avail.height() / natural.y).max(0.25);
        let r = Rect::from_center_size(avail.center(), natural * scale);
        ui.painter().rect_filled(r.expand(6.0), 8, Color32::from_gray(24));
        ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let state = if self.paused { "Paused" } else { "Live" };
        ui.painter().text(pos2(r.center().x, r.bottom() + 20.0), Align2::CENTER_CENTER, state, font(12.5), SUBTLE());
    }

    fn save_screen(&mut self) {
        let Some((_, _, rgba)) = &self.screen else { return };
        let bytes = png_bytes(rgba);
        let name = format!("{} {}.png", self.info.as_ref().map_or("TI-84 Plus CE".into(), |i| i.model.clone()), backup::stamp());
        match bytes {
            Ok(b) => {
                if let Some(msg) = crate::host::save(&name, "PNG image", "png", &b) {
                    self.toast(msg);
                }
            }
            Err(e) => self.toast(format!("Couldn't save the picture: {e}")),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn copy_screen(&mut self) {
        let Some((_, _, rgba)) = &self.screen else { return };
        let data = arboard::ImageData { width: SCREEN_W, height: SCREEN_H, bytes: std::borrow::Cow::Borrowed(rgba) };
        let ok = arboard::Clipboard::new().and_then(|mut c| c.set_image(data)).is_ok();
        self.toast(if ok { "Screen copied to the clipboard" } else { "Couldn't copy the screen" });
    }

    fn backup_dir(&self) -> PathBuf {
        PathBuf::from(&self.settings.backup_dir)
    }

    fn pick_restore(&mut self, ctx: &eframe::egui::Context) {
        let exts: Vec<&str> = ["zip"].into_iter().chain(crate::host::TI_EXTS.iter().copied()).collect();
        let start = if cfg!(target_arch = "wasm32") { None } else { Some(self.backup_dir()) };
        crate::host::pick(&self.inbox, crate::host::Purpose::Restore, "Restore from a backup", "Backups and TI files", &exts, start, ctx);
    }

    /// In a browser there's no backup folder: a backup downloads, and restoring takes the zip back.
    #[cfg(target_arch = "wasm32")]
    pub fn backup_page(&mut self, ui: &mut Ui) {
        let connected = self.status == Some(Status::Connected);
        let idle = self.busy.is_none();
        let body = self.toolbar(ui, &["Backup & restore"], |_, _| {});
        if self.not_connected(ui, body) {
            return;
        }
        let ctx = ui.ctx().clone();
        let col = Rect::from_center_size(pos2(body.center().x, body.top() + 190.0), vec2(body.width().min(760.0) - 48.0, 320.0));
        let gap = 16.0;
        let w = (col.width() - gap) / 2.0;
        let cards = [
            (Rect::from_min_size(col.min, vec2(w, 230.0)), I_BACKUP, "Back up", "Saves every program, app, list and variable into one zip file of standard TI files, downloaded to this computer. Any TI tool can open it.", "Back up and download"),
            (Rect::from_min_size(col.min + vec2(w + gap, 0.0), vec2(w, 230.0)), I_UPLOAD, "Restore", "Sends the files in a backup zip, or loose .8x* files, back to the calculator, each to RAM or Archive where it was. You'll see anything already on the calculator first.", "Choose a backup…"),
        ];
        for (i, (r, glyph, title, desc, action)) in cards.into_iter().enumerate() {
            ui.painter().rect(r, 8, CARD(), Stroke::new(1.0_f32, BORDER()), eframe::egui::StrokeKind::Inside);
            let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink(20.0)));
            c.horizontal(|ui| {
                ui.label(eframe::egui::RichText::new(glyph.to_string()).font(icon_font(20.0)).color(ACCENT()));
                ui.add_space(4.0);
                ui.label(eframe::egui::RichText::new(title).font(semibold(17.0)).color(TEXT()));
            });
            c.add_space(10.0);
            c.add(eframe::egui::Label::new(eframe::egui::RichText::new(desc).font(font(13.5)).color(SUBTLE())).wrap());
            c.add_space(18.0);
            let clicked = if connected && idle { accent_button(&mut c, action).clicked() } else { button_if(&mut c, action, false).clicked() };
            if clicked {
                if i == 0 {
                    self.dev.run("Backing up", async |c, ctl| backup::run(c, ctl).await);
                } else {
                    self.pick_restore(&ctx);
                }
            }
        }
        let note = Rect::from_min_size(pos2(col.left(), col.top() + 250.0), vec2(col.width(), 38.0));
        banner(ui, note, false, "You can also drop a backup zip or TI files anywhere on this page to restore or send them.");
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn backup_page(&mut self, ui: &mut Ui) {
        let connected = self.status == Some(Status::Connected);
        let idle = self.busy.is_none();
        let ctx = ui.ctx().clone();
        let body = self.toolbar(ui, &["Backup & restore"], |app, t| {
            if tool_button_if(t, I_BACKUP, "Back up now", TEXT(), connected && idle).clicked() {
                let dir = app.backup_dir();
                app.dev.run("Backing up", async move |c, ctl| backup::run(c, ctl, dir).await);
                app.backups = None;
            }
            if tool_button_if(t, I_UPLOAD, "Restore from file", TEXT(), connected).clicked() {
                app.pick_restore(&ctx);
            }
            if tool_button(t, I_FOLDER, "Open folder", TEXT()).clicked() {
                let _ = std::fs::create_dir_all(app.backup_dir());
                crate::win::open(&app.backup_dir().to_string_lossy());
            }
        });
        if self.backups.is_none() || (idle && ui.input(|i| i.time) % 5.0 < 0.02) {
            let mut list: Vec<_> = std::fs::read_dir(self.backup_dir())
                .map(|d| {
                    d.flatten()
                        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
                        .filter_map(|e| Some((e.path(), e.metadata().ok()?.len(), e.metadata().ok()?.modified().ok()?)))
                        .collect()
                })
                .unwrap_or_default();
            list.sort_by(|a, b| b.2.cmp(&a.2));
            self.backups = Some(list);
        }
        let banner_r = Rect::from_min_size(body.min + vec2(12.0, 0.0), vec2(body.width() - 24.0, 38.0));
        banner(ui, banner_r, false, &format!("Backups are zip files of standard TI files, saved in {}", self.settings.backup_dir));
        let list_r = Rect::from_min_max(pos2(body.left(), banner_r.bottom() + 8.0), body.max - vec2(0.0, 8.0));
        let backups = self.backups.clone().unwrap_or_default();
        if backups.is_empty() {
            let msg = if connected { "No backups yet. Back up now to save everything on the calculator." } else { "No backups yet. Connect your calculator to make one." };
            ui.painter().text(list_r.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, msg, font(14.0), SUBTLE());
            return;
        }
        let (mut restore, mut rename, mut delete) = (None, None, None);
        let mut rubber = std::mem::take(&mut self.rubber_page);
        rubber.scroll(ui, list_r, "backups", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (path, size, _) in &backups {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H + 8.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect.shrink2(vec2(6.0, 1.0)), 4, ROW_HOVER());
                }
                icon(ui, pos2(rect.left() + 28.0, rect.center().y), I_BACKUP, 16.0, AMBER());
                let name = path.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
                resp.context_menu(|ui| {
                    if ui.button("Restore").clicked() {
                        restore = Some(path.clone());
                        ui.close_menu();
                    }
                    if ui.button("Rename").clicked() {
                        rename = Some((path.clone(), name.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Show in folder").clicked() {
                        crate::win::reveal(&path.to_string_lossy());
                        ui.close_menu();
                    }
                    if ui.button("Delete").clicked() {
                        delete = Some(path.clone());
                        ui.close_menu();
                    }
                });
                text_fit(ui, pos2(rect.left() + 52.0, rect.center().y), &name, font(14.0), TEXT(), rect.width() - 380.0);
                text_right(ui, pos2(rect.right() - 250.0, rect.center().y), &fmt_size(*size), font(13.0), SUBTLE());
                let ctrl = Rect::from_min_max(pos2(rect.right() - 236.0, rect.top()), pos2(rect.right() - 16.0, rect.bottom()));
                let mut c = ui.new_child(UiBuilder::new().max_rect(ctrl).layout(Layout::right_to_left(Align::Center)));
                if tool_button(&mut c, I_FOLDER, "Show", TEXT()).clicked() {
                    crate::win::reveal(&path.to_string_lossy());
                }
                if tool_button_if(&mut c, I_UPLOAD, "Restore", TEXT(), connected).clicked() {
                    restore = Some(path.clone());
                }
            }
        });
        self.rubber_page = rubber;
        if let Some(p) = restore {
            self.open_picked(vec![crate::host::from_path(p)], true);
        }
        self.backup_rename = rename.or(self.backup_rename.take());
        self.backup_delete = delete.or(self.backup_delete.take());
    }

    #[cfg(target_arch = "wasm32")]
    pub fn backup_dialogs(&mut self, _ctx: &eframe::egui::Context) {}

    #[cfg(not(target_arch = "wasm32"))]
    pub fn backup_dialogs(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui::{Id, Key, Modal, TextEdit};
        if let Some((path, name)) = &mut self.backup_rename {
            let trimmed = name.trim().to_string();
            let target = path.with_file_name(format!("{trimmed}.zip"));
            let check = if trimmed.is_empty() {
                Err("Type a name")
            } else if trimmed.chars().any(|c| r#"\/:*?"<>|"#.contains(c)) {
                Err(r#"A name can't contain \ / : * ? " < > |"#)
            } else if target != *path && target.exists() {
                Err("A backup with that name already exists")
            } else {
                Ok(())
            };
            let (mut go, mut close) = (false, false);
            let modal = Modal::new(Id::new("backup-rename")).show(ctx, |ui| {
                ui.set_width(380.0);
                modal_title(ui, "Rename backup");
                ui.add(TextEdit::singleline(name).font(font(14.0)).desired_width(f32::INFINITY)).request_focus();
                if let Err(e) = check {
                    ui.label(eframe::egui::RichText::new(e).font(font(12.5)).color(ACCENT()));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    go = (accent_button(ui, "Rename").clicked() || ui.input(|i| i.key_pressed(Key::Enter))) && check.is_ok();
                    close = button(ui, "Cancel").clicked();
                });
            });
            if go && target != *path {
                let msg = match std::fs::rename(&*path, &target) {
                    Ok(()) => format!("Renamed to {trimmed}"),
                    Err(e) => format!("Couldn't rename the backup: {e}"),
                };
                self.toast(msg);
                self.backups = None;
            }
            if go || close || modal.should_close() {
                self.backup_rename = None;
            }
        }
        if let Some(path) = self.backup_delete.clone() {
            let name = path.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
            let (mut go, mut close) = (false, false);
            let modal = Modal::new(Id::new("backup-delete")).show(ctx, |ui| {
                ui.set_width(380.0);
                modal_title(ui, &format!("Delete {name}?"));
                subtle(ui, "The backup goes to the Recycle Bin, so you can still get it back from there.");
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    go = accent_button(ui, "Delete").clicked();
                    close = button(ui, "Cancel").clicked();
                });
            });
            if go {
                let ok = crate::win::recycle(&path);
                self.toast(if ok { format!("Moved {name} to the Recycle Bin") } else { format!("Couldn't delete {name}") });
                self.backups = None;
            }
            if go || close || modal.should_close() {
                self.backup_delete = None;
            }
        }
    }

    pub fn info_page(&mut self, ui: &mut Ui) {
        let connected = self.status == Some(Status::Connected);
        let idle = self.busy.is_none();
        let body = self.toolbar(ui, &["Calculator info"], |app, t| {
            if tool_button(t, I_COPY, "Copy diagnostics", TEXT()).clicked() {
                let text = app.diagnostics();
                t.ctx().copy_text(text);
                app.toast("Diagnostics copied");
            }
            if tool_button_if(t, I_REFRESH, "Refresh", TEXT(), connected && idle).clicked() {
                app.refresh();
            }
        });
        let info = self.info.clone();
        let vars = self.vars.clone();
        let status = self.status.clone();
        let ports = lock(&self.dev.state).ports.clone();
        let log: Vec<String> = lock(&self.dev.state).log.iter().rev().take(12).cloned().collect();
        let driver_log = std::fs::read_to_string(crate::data_dir().join("driver.log")).unwrap_or_default();
        let mut setup = None;
        let binding = self.binding_busy;
        let mut rubber = std::mem::take(&mut self.rubber_page);
        rubber.scroll(ui, body.shrink2(vec2(12.0, 0.0)), "info", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if let (true, Some(i)) = (connected, &info) {
                heading(ui, &i.model);
                info_row(ui, "Operating system", &i.os);
                info_row(ui, "Boot code", &i.boot);
                info_row(ui, "Hardware version", &i.hardware);
                info_row(ui, "RAM", &usage(i.ram.0, i.ram.1));
                info_row(ui, "Archive (Flash)", &usage(i.archive.0, i.archive.1));
                info_row(ui, "Battery", &i.battery);
                if let Some(p) = i.python {
                    info_row(ui, "Python", if p { "Available" } else { "Not available" });
                }
                if let Some(e) = i.exact_math {
                    info_row(ui, "Exact math", if e { "Yes (TI-83 Premium CE style)" } else { "No" });
                }
                let count = |f: Filter| vars.iter().filter(|v| f.matches(v.kind)).count();
                let files = format!(
                    "{} total · {} programs · {} apps · {} lists · {} images · {} other",
                    vars.len(),
                    count(Filter::Programs),
                    count(Filter::Apps),
                    count(Filter::Lists),
                    count(Filter::Images),
                    count(Filter::Variables)
                );
                info_row(ui, "Files", &files);
                let in_ram: u64 = vars.iter().filter(|v| !v.archived).map(|v| v.size as u64).sum();
                let in_arc: u64 = vars.iter().filter(|v| v.archived).map(|v| v.size as u64).sum();
                info_row(ui, "Space used by files", &format!("{} in RAM · {} in Archive", fmt_size(in_ram), fmt_size(in_arc)));
                let apps: Vec<&str> = vars.iter().filter(|v| v.kind == TYPE_APP).map(|v| v.name.as_str()).collect();
                info_row(ui, "Installed apps", &if apps.is_empty() { "None".to_string() } else { apps.join(", ") });
            }
            heading(ui, "Diagnostics");
            let state = match &status {
                Some(Status::Connected) => "Connected".to_string(),
                Some(Status::Connecting) => "Connecting".into(),
                Some(Status::NeedsDriver(_)) => "Found, but no driver is set up for this USB port".into(),
                Some(Status::Failed(e)) => format!("Found, but couldn't connect: {e}"),
                _ => "No TI-84 Plus CE family calculator found on USB".into(),
            };
            info_row(ui, "Connection", &state);
            if ports.is_empty() && cfg!(not(target_arch = "wasm32")) {
                info_row(ui, "USB ports", "None seen by Windows");
            }
            for p in &ports {
                let driver = if p.service.is_empty() { "No driver".to_string() } else { p.service.clone() };
                let problem = if p.problem != 0 { format!(" · Windows problem code {}", p.problem) } else { String::new() };
                info_row(ui, &p.name, &format!("{driver}{problem} · {}", p.instance_id));
                if !p.is_winusb() {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        if binding {
                            subtle(ui, "Waiting for Windows… approve the permission prompt.");
                        } else if accent_button(ui, "Set up this USB port").clicked() {
                            setup = Some(p.instance_id.clone());
                        }
                    });
                    ui.add_space(6.0);
                }
            }
            if !driver_log.trim().is_empty() {
                info_row(ui, "Last driver setup", driver_log.trim());
            }
            for (i, line) in log.iter().enumerate() {
                info_row(ui, if i == 0 { "Recent events" } else { "" }, line);
            }
            heading(ui, "Troubleshooting");
            #[cfg(not(target_arch = "wasm32"))]
            let tips = [
                "Use a data USB cable: some charging cables don't carry data.",
                "Turn the calculator on and leave it on the home screen while transferring.",
                "If it shows \"Needs one-time USB setup\", set up the port once. Each USB port on the PC needs it once.",
                "Close TI Connect CE or other link software: only one program can talk to the calculator at a time.",
                "Unplug and replug the calculator if it stops responding.",
            ];
            #[cfg(target_arch = "wasm32")]
            let tips = [
                "Use Chrome, Edge or Opera on a computer: other browsers can't use USB.",
                "Use a data USB cable: some charging cables don't carry data.",
                "On Windows the calculator's USB port needs the WinUSB driver. Set it up once with the RustyTI Windows app, or with Zadig.",
                "Close TI Connect CE and other tabs using the calculator: only one program can talk to it at a time.",
                "Unplug and replug the calculator if it stops responding, then click Connect again.",
            ];
            for tip in tips {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    subtle(ui, &format!("• {tip}"));
                });
            }
            ui.add_space(16.0);
        });
        self.rubber_page = rubber;
        if let Some(id) = setup {
            self.set_up_port(id);
        }
    }

    fn diagnostics(&self) -> String {
        let st = lock(&self.dev.state);
        let mut out = format!("RustyTI {}\n", env!("CARGO_PKG_VERSION"));
        if let Some(i) = &self.info {
            out += &format!("Model: {}\nOS: {}\nBoot: {}\nHardware: {}\nRAM: {:?}\nArchive: {:?}\n", i.model, i.os, i.boot, i.hardware, i.ram, i.archive);
        }
        let status = match &st.status {
            Some(Status::Connected) => "connected".to_string(),
            Some(Status::Connecting) => "connecting".into(),
            Some(Status::NeedsDriver(_)) => "needs driver".into(),
            Some(Status::Failed(e)) => format!("failed: {e}"),
            _ => "not found".into(),
        };
        out += &format!("Status: {status}\n");
        for p in &st.ports {
            out += &format!("Port: {} | {} | driver {:?} | problem {}\n", p.name, p.instance_id, p.service, p.problem);
        }
        out += &std::fs::read_to_string(crate::data_dir().join("driver.log")).unwrap_or_default();
        for l in &st.log {
            out += &format!("{l}\n");
        }
        out
    }

    pub fn settings_page(&mut self, ui: &mut Ui) {
        let body = self.toolbar(ui, &["Settings"], |_, _| {});
        let mut rubber = std::mem::take(&mut self.rubber_page);
        let ctx = ui.ctx().clone();
        rubber.scroll(ui, body, "settings", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut set = self.settings.clone();

            setting_row(ui, I_THEME, "Appearance", if cfg!(target_arch = "wasm32") { "System follows your device's light or dark mode" } else { "System follows your Windows light or dark mode" }, 300.0, |ui| {
                if let Some(t) = segmented(ui, "theme", &[(Theme::System, "System"), (Theme::Light, "Light"), (Theme::Dark, "Dark")], set.theme) {
                    set.theme = t;
                }
            });
            setting_row(ui, I_ARCHIVE, "Send files to", "Where sent files go unless you pick otherwise. Archive survives RAM clears.", 260.0, |ui| {
                if let Some(a) = segmented(ui, "dest", &[(true, "Archive"), (false, "RAM")], set.send_to_archive) {
                    set.send_to_archive = a;
                }
            });
            setting_row(ui, I_ZOOM, "Screen zoom", "Size of the live screen picture", 260.0, |ui| {
                if let Some(z) = segmented(ui, "zoom-setting", &[(1u8, "1×"), (2, "2×"), (3, "3×")], set.zoom.clamp(1, 3)) {
                    set.zoom = z;
                }
            });
            #[cfg(not(target_arch = "wasm32"))]
            Self::desktop_settings(ui, &mut set, &ctx);
            let exts: &[&str] = if cfg!(target_arch = "wasm32") { &["8xp"] } else { &["8xp", "c", "h"] };
            let what = if cfg!(target_arch = "wasm32") { "Open a TI-BASIC program (.8xp) or start a new one" } else { "Open a TI-BASIC program (.8xp), C source (.c, .h) or start a new program" };
            setting_row(ui, I_OPEN, "Open a file", what, 250.0, |ui| {
                if button(ui, "New program").clicked() {
                    self.editor = Some(super::editor::Editor::new_basic());
                    self.page = Page::Editor;
                }
                if button(ui, "Open…").clicked() {
                    crate::host::pick(&self.inbox, crate::host::Purpose::Edit, "Open a program", "Programs", exts, None, &ctx);
                }
            });
            let about = format!("Version {} · MIT License · not affiliated with Texas Instruments", env!("CARGO_PKG_VERSION"));
            setting_row(ui, I_INFO, "About RustyTI", &about, 200.0, |ui| {
                #[cfg(not(target_arch = "wasm32"))]
                if button(ui, "Data folder").clicked() {
                    let _ = std::fs::create_dir_all(crate::data_dir());
                    crate::win::open(&crate::data_dir().to_string_lossy());
                }
                #[cfg(target_arch = "wasm32")]
                if button(ui, "Get the Windows app").clicked() {
                    crate::win::open("https://github.com/ndirmn3/RustyTI/releases");
                }
            });
            if set != self.settings {
                self.settings = set;
                self.save_settings();
            }
        });
        self.rubber_page = rubber;
    }

    /// Updates, the backup folder and CEdev only exist in the Windows app.
    #[cfg(not(target_arch = "wasm32"))]
    fn desktop_settings(ui: &mut Ui, set: &mut crate::settings::Settings, ctx: &eframe::egui::Context) {
            let status = crate::update::status();
            let desc = if status.is_empty() { format!("RustyTI v{} · checks GitHub at launch, then daily", crate::update::VERSION) } else { status };
            let busy = crate::update::busy();
            setting_row(ui, I_UPDATE, "Automatically check for updates", &desc, 300.0, |ui| {
                toggle(ui, &mut set.auto_update);
                ui.add_space(12.0);
                match crate::update::available() {
                    Some(tag) => {
                        if button_if(ui, &format!("Update to {tag}"), !busy).clicked() {
                            crate::update::install(ctx);
                        }
                    }
                    None => {
                        if button_if(ui, "Check for updates", !busy).clicked() {
                            set.last_update_check = crate::update::now();
                            crate::update::check(ctx);
                        }
                    }
                }
            });
            setting_row(ui, I_BACKUP, "Backup folder", &set.backup_dir.clone(), 250.0, |ui| {
                if button(ui, "Open").clicked() {
                    let _ = std::fs::create_dir_all(&set.backup_dir);
                    crate::win::open(&set.backup_dir);
                }
                if button(ui, "Change…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_directory(&set.backup_dir).pick_folder() {
                        set.backup_dir = d.to_string_lossy().into_owned();
                    }
                }
            });
            let cedev = set.cedev_dir();
            let desc = match &cedev {
                Some(d) => format!("Found at {}", d.display()),
                None => "Not found. Needed only to build C programs (Build & Send in the C editor).".to_string(),
            };
            setting_row(ui, I_BUILD, "CEdev toolchain", &desc, 250.0, |ui| {
                if cedev.is_none() && button(ui, "Get CEdev").clicked() {
                    crate::win::open(CEDEV_URL);
                }
                if button(ui, "Browse…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_title("Pick the CEdev folder (the one with bin inside)").pick_folder() {
                        set.cedev = d.to_string_lossy().into_owned();
                    }
                }
            });
    }

    pub fn open_in_editor(&mut self, p: crate::host::Picked) {
        let ext = p.name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
        let r = match (ext.as_str(), &p.path) {
            ("c" | "h", Some(path)) => super::editor::Editor::open_c(path),
            ("c" | "h", None) => Err("C programs can only be edited and built in the Windows app".to_string()),
            _ => p.bytes.and_then(|b| super::editor::Editor::open_8xp(&b)),
        };
        match r {
            Ok(e) => {
                self.editor = Some(e);
                self.page = Page::Editor;
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn editor_page(&mut self, ui: &mut Ui) {
        let Some(mut ed) = self.editor.take() else {
            self.page = Page::Files;
            return;
        };
        let cedev = self.settings.cedev_dir();
        let connected = self.status == Some(Status::Connected);
        let card = ui.max_rect();
        let bar = Rect::from_min_size(card.min + vec2(12.0, 10.0), vec2(card.width() - 24.0, 34.0));
        let mut t = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)));
        let action = ed.toolbar(&mut t, connected, cedev.is_some());
        let right = t.min_rect().left() - 12.0;
        let title = ed.title();
        self.breadcrumb(ui, Rect::from_min_max(bar.min, pos2(right.max(bar.left() + 120.0), bar.bottom())), &["Editor", &title]);
        let body = Rect::from_min_max(pos2(card.left() + 12.0, bar.bottom() + 10.0), card.max - vec2(12.0, 12.0));
        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body));
        ed.body(&mut body_ui);
        use super::editor::Action;
        match action.or_else(|| ed.poll_build(cedev.as_deref())) {
            Some(Action::Close) => {
                self.page = Page::Files;
                return;
            }
            Some(Action::Send(item)) => self.send_items(vec![item]),
            Some(Action::Toast(m)) => self.toast(m),
            Some(Action::GetCedev) => crate::win::open(CEDEV_URL),
            None => {}
        }
        self.editor = Some(ed);
    }
}
