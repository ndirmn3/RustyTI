//! TI-BASIC editor, viewer for compiled programs and AppVars, and a C source editor that builds with CEdev.

use super::style::*;
use crate::calc::{Received, Var};
use crate::files::{self, Entry, Item};
use crate::tokens;
use eframe::egui::{self, pos2, text::CCursor, text::CCursorRange, vec2, Align2, FontId, Id, Key, Modifiers, Rect, Sense, TextEdit, Ui, UiBuilder};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub enum Action {
    Close,
    Send(Item),
    Toast(String),
    GetCedev,
}

type BuildSlot = Arc<Mutex<Option<Result<(String, PathBuf), String>>>>;

enum Kind {
    Basic { name: String, text: String, original: String, protected: bool, archived: bool, version: u8, raw: Vec<u8>, catalog: String },
    Hex { name: String, kind: u8, data: Vec<u8>, archived: bool, note: String },
    C { path: PathBuf, text: String, saved: String, build: BuildSlot, building: bool, log: String },
}

pub struct Editor {
    kind: Kind,
    error: Option<String>,
    confirm_close_until: f64,
    rubber: Rubber,
}

fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

impl Editor {
    fn wrap(kind: Kind) -> Editor {
        Editor { kind, error: None, confirm_close_until: 0.0, rubber: Rubber::default() }
    }

    fn from_parts(name: String, kind: u8, data: Vec<u8>, archived: bool, version: u8) -> Editor {
        if matches!(kind, 0x05 | 0x06) && !tokens::is_compiled(&data) {
            let text = tokens::detokenize(tokens::program_tokens(&data));
            return Editor::wrap(Kind::Basic { name, original: text.clone(), text, protected: kind == 0x06, archived, version, raw: data, catalog: String::new() });
        }
        let note = match kind {
            0x05 | 0x06 => "Compiled program (eZ80 assembly or C). It can be viewed and sent, but not edited here.",
            0x15 => "AppVar: data stored by programs and apps.",
            _ => "Raw variable data.",
        };
        Editor::wrap(Kind::Hex { name, kind, data, archived, note: note.into() })
    }

    pub fn from_calc(var: Var, r: Received) -> Editor {
        Editor::from_parts(var.name, var.kind, r.data, r.archived || var.archived, r.version)
    }

    pub fn new_basic() -> Editor {
        Editor::wrap(Kind::Basic {
            name: "NEWPRGM".into(),
            text: String::new(),
            original: String::new(),
            protected: false,
            archived: false,
            version: 0,
            raw: Vec::new(),
            catalog: String::new(),
        })
    }

    pub fn open_8xp(path: &Path) -> Result<Editor, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
        let e = files::read_vars(&bytes)?.into_iter().next().ok_or("empty file")?;
        Ok(Editor::from_parts(e.name, e.kind, e.data, e.archived, e.version))
    }

    pub fn open_c(path: &Path) -> Result<Editor, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
        Ok(Editor::wrap(Kind::C { path: path.to_path_buf(), saved: text.clone(), text, build: Arc::default(), building: false, log: String::new() }))
    }

    pub fn title(&self) -> String {
        match &self.kind {
            Kind::Basic { name, .. } | Kind::Hex { name, .. } => name.clone(),
            Kind::C { path, .. } => path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        }
    }

    fn dirty(&self) -> bool {
        match &self.kind {
            Kind::Basic { text, original, .. } => text != original,
            Kind::C { text, saved, .. } => text != saved,
            Kind::Hex { .. } => false,
        }
    }

    /// The program as a variable, or why it can't be one yet.
    fn basic_entry(&self) -> Result<Entry, String> {
        let Kind::Basic { name, text, protected, archived, version, raw, original, .. } = &self.kind else { return Err("not a program".into()) };
        super::check_name(0x05, name).map_err(|e| format!("Program name: {e}"))?;
        let data = if *protected && text == original { raw.clone() } else { tokens::program_data(&tokens::tokenize(text)?) };
        if data.len() > 65_000 {
            return Err("The program is too big for the calculator".into());
        }
        Ok(Entry { name: name.clone(), kind: if *protected { 0x06 } else { 0x05 }, version: *version, archived: *archived, data })
    }

    pub fn toolbar(&mut self, t: &mut Ui, connected: bool, has_cedev: bool) -> Option<Action> {
        let now = t.input(|i| i.time);
        let confirming = now < self.confirm_close_until;
        let mut action = None;
        if tool_button(t, I_CLOSE, if confirming { "Discard changes?" } else { "Close" }, if confirming { ACCENT() } else { TEXT() }).clicked() {
            if self.dirty() && !confirming {
                self.confirm_close_until = now + 3.0;
                t.ctx().request_repaint_after(std::time::Duration::from_secs(3));
            } else {
                action = Some(Action::Close);
            }
        }
        let ctrl_s = t.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        match &mut self.kind {
            Kind::Basic { .. } => {
                let send = tool_button_if(t, I_UPLOAD, "Send", TEXT(), connected).clicked();
                let save = tool_button(t, I_SAVE, "Save .8xp", TEXT()).clicked() || ctrl_s;
                if send || save {
                    match self.basic_entry() {
                        Err(e) => self.error = Some(e),
                        Ok(entry) => {
                            self.error = None;
                            if send {
                                action = Some(Action::Send(Item::Var(entry)));
                            } else if let Some(path) =
                                rfd::FileDialog::new().set_file_name(format!("{}.8xp", files::safe_file_stem(&entry.name))).add_filter("TI program", &["8xp"]).save_file()
                            {
                                action = Some(Action::Toast(match std::fs::write(&path, files::write_vars(&[entry])) {
                                    Ok(()) => format!("Saved {}", path.display()),
                                    Err(e) => format!("Couldn't save: {e}"),
                                }));
                            }
                            if let (Kind::Basic { original, text, .. }, Some(_)) = (&mut self.kind, &action) {
                                *original = text.clone();
                            }
                        }
                    }
                }
            }
            Kind::Hex { name, kind, data, archived, .. } => {
                let item = || Item::Var(Entry { name: name.clone(), kind: *kind, version: 0, archived: *archived, data: data.clone() });
                if tool_button_if(t, I_UPLOAD, "Send", TEXT(), connected).clicked() {
                    action = Some(Action::Send(item()));
                }
                if tool_button(t, I_SAVE, "Save to PC", TEXT()).clicked() {
                    let ext = files::extension(*kind);
                    if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", files::safe_file_stem(name))).add_filter(files::kind_name(*kind), &[ext]).save_file() {
                        let r = std::fs::write(&path, files::file_bytes(&item()));
                        action = Some(Action::Toast(r.map_or_else(|e| format!("Couldn't save: {e}"), |_| format!("Saved {}", path.display()))));
                    }
                }
            }
            Kind::C { path, text, saved, build, building, log } => {
                if !has_cedev {
                    if tool_button(t, I_BUILD, "Get CEdev to build", TEXT()).clicked() {
                        action = Some(Action::GetCedev);
                    }
                } else if tool_button_if(t, I_BUILD, if *building { "Building…" } else { "Build & Send" }, TEXT(), connected && !*building).clicked() {
                    match std::fs::write(&*path, text.as_bytes()) {
                        Err(e) => self.error = Some(format!("Couldn't save: {e}")),
                        Ok(()) => {
                            *saved = text.clone();
                            *building = true;
                            log.clear();
                            start_build(path.clone(), build.clone(), t.ctx().clone());
                        }
                    }
                }
                if tool_button(t, I_SAVE, "Save", TEXT()).clicked() || ctrl_s {
                    match std::fs::write(&*path, text.as_bytes()) {
                        Ok(()) => {
                            *saved = text.clone();
                            action = Some(Action::Toast(format!("Saved {}", path.display())));
                        }
                        Err(e) => self.error = Some(format!("Couldn't save: {e}")),
                    }
                }
            }
        }
        action
    }

    /// Finishes a Build & Send once the background build is done.
    pub fn poll_build(&mut self, _cedev: Option<&Path>) -> Option<Action> {
        let Kind::C { build, building, log, .. } = &mut self.kind else { return None };
        let done = crate::device::lock(build).take()?;
        *building = false;
        match done {
            Err(out) => {
                *log = out;
                Some(Action::Toast("The build failed: see the output below".into()))
            }
            Ok((out, program)) => {
                *log = out;
                let item = std::fs::read(&program).map_err(|e| e.to_string()).and_then(|b| files::read_vars(&b));
                match item {
                    Ok(mut v) if !v.is_empty() => Some(Action::Send(Item::Var(v.remove(0)))),
                    Ok(_) => Some(Action::Toast("The build made an empty program".into())),
                    Err(e) => Some(Action::Toast(format!("Couldn't read {}: {e}", program.display()))),
                }
            }
        }
    }

    pub fn body(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let mut top = area.top();
        if let Some(e) = &self.error {
            let r = Rect::from_min_size(area.min, vec2(area.width(), 36.0));
            banner(ui, r, true, e);
            top = r.bottom() + 8.0;
        }
        let area = Rect::from_min_max(pos2(area.left(), top), area.max);
        match &mut self.kind {
            Kind::Basic { name, text, protected, catalog, .. } => {
                let catalog_w = if area.width() > 760.0 { 260.0 } else { 0.0 };
                let head = Rect::from_min_size(area.min, vec2(area.width() - catalog_w, 34.0));
                let mut h = ui.new_child(UiBuilder::new().max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)));
                h.label(egui::RichText::new("Name").font(font(13.5)).color(SUBTLE()));
                let resp = h.add_enabled(!*protected, TextEdit::singleline(name).font(semibold(14.0)).desired_width(120.0).char_limit(8));
                if resp.changed() {
                    *name = name.to_uppercase();
                }
                let bytes = tokens::tokenize(text).map(|b| format!("{} bytes", b.len() + 2)).unwrap_or_else(|e| e);
                let note = if *protected { format!("Protected program: read-only · {bytes}") } else { format!("{} lines · {bytes} · type -> for →", text.lines().count()) };
                h.label(egui::RichText::new(note).font(font(12.5)).color(SUBTLE()));

                let edit_r = Rect::from_min_max(pos2(area.left(), head.bottom() + 6.0), pos2(area.right() - catalog_w - if catalog_w > 0.0 { 12.0 } else { 0.0 }, area.bottom()));
                let id = Id::new("basic-editor");
                code_area(ui, edit_r, id, text, Lang::Basic, !*protected, &mut self.rubber);
                if text.contains("->") {
                    *text = text.replace("->", "→");
                }
                if catalog_w > 0.0 && !*protected {
                    let cat_r = Rect::from_min_max(pos2(area.right() - catalog_w, area.top()), area.max);
                    if let Some(tok) = token_catalog(ui, cat_r, catalog) {
                        insert_at_cursor(ui.ctx(), id, text, &tok);
                    }
                }
            }
            Kind::Hex { name, kind, data, note, archived } => {
                let mut y = area.top() + 12.0;
                for (label, value) in [
                    ("Name", name.clone()),
                    ("Type", files::kind_name(*kind).to_string()),
                    ("Size", fmt_size(data.len() as u64)),
                    ("Stored in", if *archived { "Archive".into() } else { "RAM".into() }),
                    ("Header", data.iter().take(8).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
                ] {
                    ui.painter().text(pos2(area.left() + 4.0, y), Align2::LEFT_CENTER, label, font(13.0), SUBTLE());
                    ui.painter().text(pos2(area.left() + 110.0, y), Align2::LEFT_CENTER, value, font(13.0), TEXT());
                    y += 22.0;
                }
                ui.painter().text(pos2(area.left() + 4.0, y), Align2::LEFT_CENTER, note.as_str(), font(12.5), SUBTLE());
                let list = Rect::from_min_max(pos2(area.left(), y + 16.0), area.max);
                ui.painter().rect_filled(list, 6, PAPER());
                let mut inner = ui.new_child(UiBuilder::new().max_rect(list.shrink(8.0)));
                inner.spacing_mut().item_spacing.y = 0.0;
                let rows = data.len().div_ceil(16);
                egui::ScrollArea::vertical().id_salt("hex").auto_shrink([false, false]).show_rows(&mut inner, 18.0, rows, |ui, range| {
                    for r in range {
                        let chunk = &data[r * 16..(r * 16 + 16).min(data.len())];
                        let hex: String = chunk.iter().map(|b| format!("{b:02X} ")).collect();
                        let ascii: String = chunk.iter().map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '.' }).collect();
                        let (rr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                        ui.painter().text(pos2(rr.left(), rr.center().y), Align2::LEFT_CENTER, format!("{:06X}  {hex:<48} {ascii}", r * 16), mono(12.5), TEXT());
                    }
                });
            }
            Kind::C { path, text, log, .. } => {
                ui.painter().text(pos2(area.left() + 4.0, area.top() + 10.0), Align2::LEFT_CENTER, path.display().to_string(), font(12.5), SUBTLE());
                let log_h = if log.is_empty() { 0.0 } else { 150.0 };
                let edit_r = Rect::from_min_max(pos2(area.left(), area.top() + 24.0), pos2(area.right(), area.bottom() - log_h));
                code_area(ui, edit_r, Id::new("c-editor"), text, Lang::C, true, &mut self.rubber);
                if !log.is_empty() {
                    let lr = Rect::from_min_max(pos2(area.left(), area.bottom() - log_h + 8.0), area.max);
                    ui.painter().rect_filled(lr, 6, PAPER());
                    let mut inner = ui.new_child(UiBuilder::new().max_rect(lr.shrink(8.0)));
                    egui::ScrollArea::vertical().id_salt("build-log").stick_to_bottom(true).auto_shrink([false, false]).show(&mut inner, |ui| {
                        ui.label(egui::RichText::new(log.as_str()).font(mono(12.0)).color(TEXT()));
                    });
                }
            }
        }
    }
}

fn code_area(ui: &mut Ui, rect: Rect, id: Id, text: &mut String, lang: Lang, editable: bool, rubber: &mut Rubber) {
    ui.painter().rect(rect, 6, PAPER(), eframe::egui::Stroke::new(1.0_f32, BORDER()), eframe::egui::StrokeKind::Inside);
    let inner = rect.shrink(8.0);
    rubber.scroll(ui, inner, id, |ui| {
        let mut layouter = |ui: &Ui, s: &str, wrap: f32| {
            let mut job = highlight(s, lang, mono(14.0));
            job.wrap.max_width = wrap;
            ui.fonts(|f| f.layout_job(job))
        };
        ui.add(
            TextEdit::multiline(text)
                .id(id)
                .frame(false)
                .code_editor()
                .interactive(editable)
                .desired_width(f32::INFINITY)
                .desired_rows(30)
                .lock_focus(true)
                .layouter(&mut layouter),
        );
    });
}

fn insert_at_cursor(ctx: &egui::Context, id: Id, text: &mut String, insert: &str) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let at = state.cursor.char_range().map_or(text.chars().count(), |r| r.primary.index.min(text.chars().count()));
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    text.insert_str(byte, insert);
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at + insert.chars().count()))));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Searchable list of every token; clicking one inserts it.
fn token_catalog(ui: &mut Ui, rect: Rect, query: &mut String) -> Option<String> {
    ui.painter().rect(rect, 6, BG(), eframe::egui::Stroke::NONE, eframe::egui::StrokeKind::Inside);
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect.shrink(8.0)));
    inner.label(egui::RichText::new("Catalog").font(semibold(14.0)).color(TEXT()));
    inner.add(TextEdit::singleline(query).hint_text("Search tokens").desired_width(f32::INFINITY));
    inner.add_space(4.0);
    let q = query.to_lowercase();
    let list: Vec<&(String, Vec<u8>)> = tokens::table().catalog.iter().filter(|(s, _)| q.is_empty() || s.to_lowercase().contains(&q)).collect();
    let mut picked = None;
    inner.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt("catalog").auto_shrink([false, false]).show_rows(&mut inner, 26.0, list.len(), |ui, range| {
        for (s, _) in &list[range] {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 4, NAV_HOVER());
            }
            text_fit(ui, pos2(r.left() + 8.0, r.center().y), s, mono(13.0), TEXT(), r.width() - 12.0);
            if resp.clicked() {
                picked = Some(s.clone());
            }
        }
    });
    picked
}

fn find_project(file: &Path) -> Option<PathBuf> {
    file.ancestors().skip(1).take(4).find(|d| d.join("makefile").is_file() || d.join("Makefile").is_file()).map(PathBuf::from)
}

fn start_build(file: PathBuf, slot: BuildSlot, ctx: egui::Context) {
    let cedev = crate::settings::Settings::load().cedev_dir();
    std::thread::spawn(move || {
        let result = (|| -> Result<(String, PathBuf), String> {
            let cedev = cedev.ok_or("CEdev wasn't found. Set its folder in Settings.")?;
            let project = find_project(&file).ok_or("No makefile found next to this file. Build & Send works on CEdev projects (a folder with a makefile and src).")?;
            let bin = cedev.join("bin");
            let path = format!("{};{}", bin.display(), std::env::var("PATH").unwrap_or_default());
            let started = std::time::SystemTime::now();
            use std::os::windows::process::CommandExt;
            let out = std::process::Command::new(bin.join("make.exe"))
                .current_dir(&project)
                .env("PATH", path)
                .env("CEDEV", &cedev)
                .creation_flags(0x0800_0000)
                .output()
                .map_err(|e| format!("Couldn't run make: {e}"))?;
            let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            if !out.status.success() {
                return Err(log);
            }
            let program = std::fs::read_dir(project.join("bin"))
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("8xp")))
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .filter(|(t, _)| *t >= started - std::time::Duration::from_secs(2))
                .max()
                .map(|(_, p)| p)
                .ok_or(format!("{log}\nThe build finished but no new .8xp appeared in bin"))?;
            Ok((log, program))
        })();
        *crate::device::lock(&slot) = Some(result);
        ctx.request_repaint();
    });
}
