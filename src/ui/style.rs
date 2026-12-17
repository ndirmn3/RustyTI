//! Look and feel shared with Rustclip: Windows 11 colors, Segoe fonts and the small controls.

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, CornerRadius, FontDefinitions, FontFamily, FontId, Id, Rect, Response,
    Sense, Stroke, StrokeKind, TextFormat, Ui, UiBuilder, WidgetInfo, WidgetType,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static DARK: AtomicBool = AtomicBool::new(false);

pub fn dark() -> bool {
    DARK.load(Relaxed)
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

macro_rules! palette {
    ($($name:ident: $light:literal, $dark:literal;)*) => {
        $(#[allow(non_snake_case)] pub fn $name() -> Color32 { rgb(if dark() { $dark } else { $light }) })*
    };
}

palette! {
    BG: 0xF3F3F3, 0x202020;
    CARD: 0xFCFCFC, 0x2B2B2B;
    BORDER: 0xE5E5E5, 0x3A3A3A;
    SEARCH_BG: 0xE9E9E9, 0x2F2F2F;
    TEXT: 0x1B1B1B, 0xF2F2F2;
    SUBTLE: 0x5F5F5F, 0xABABAB;
    NAV_HOVER: 0xEAEAEA, 0x2D2D2D;
    NAV_SELECTED: 0xE6E6E6, 0x343434;
    ROW_HOVER: 0xF2F2F2, 0x353535;
    ROW_SELECTED: 0xE8E8E8, 0x3D3D3D;
    ACCENT: 0xC42B1C, 0xE0533F;
    BLUE: 0x3A7BD5, 0x6AA6F0;
    PINK: 0xC24FA3, 0xE07FC6;
    GREEN: 0x2E9A4E, 0x52C277;
    AMBER: 0xE0A11B, 0xF0B83A;
    PURPLE: 0x7A4FC2, 0xA987E8;
    CONTROL: 0xFFFFFF, 0x373737;
    CONTROL_HOVER: 0xF9F9F9, 0x3D3D3D;
    CONTROL_DOWN: 0xF5F5F5, 0x323232;
    CONTROL_BORDER: 0xDEDEDE, 0x4A4A4A;
    STRONG_BORDER: 0x868686, 0x9A9A9A;
    PAPER: 0xFFFFFF, 0x1F1F1F;
    BANNER: 0xFDE7E9, 0x442726;
    BANNER_BORDER: 0xF4C6CA, 0x6B3532;
    BANNER_TEXT: 0x5C120B, 0xF5C6C0;
    INFO_BANNER: 0xEAF2FC, 0x1F2D3D;
    INFO_BORDER: 0xC5D9F2, 0x34506E;
    SELECTION: 0xF6D4CF, 0x6A2E26;
    TOK_KEYWORD: 0x0000FF, 0x569CD6;
    TOK_STR: 0xA31515, 0xCE9178;
    TOK_COMMENT: 0x008000, 0x6A9955;
    TOK_NUMBER: 0x098658, 0xB5CEA8;
    TOK_FUNC: 0x795E26, 0xDCDCAA;
    TOK_TYPE: 0x267F99, 0x4EC9B0;
}

/// Segoe Fluent Icons on Windows; on the web, glyphs from egui's bundled open fonts.
macro_rules! icons {
    ($($name:ident = $win:literal, $web:literal;)*) => {
        $(#[cfg(not(target_arch = "wasm32"))] pub const $name: char = $win; #[cfg(target_arch = "wasm32")] pub const $name: char = $web;)*
        #[cfg(test)]
        const WEB_ICONS: &[(&str, char)] = &[$((stringify!($name), $web)),*];
    };
}

icons! {
    I_SEARCH = '\u{E721}', '🔍';
    I_HOME = '\u{E80F}', '🏠';
    I_FILTER = '\u{E71C}', '⏷';
    I_DOC = '\u{E8A5}', '🗋';
    I_CODE = '\u{E943}', '📜';
    I_PHOTO = '\u{EB9F}', '🖼';
    I_APPS = '\u{ED35}', '📦';
    I_LIST = '\u{EA37}', '☰';
    I_VAR = '\u{E8EF}', '🖩';
    I_DRIVE = '\u{EDA2}', '🖴';
    I_SETTINGS = '\u{E713}', '⚙';
    I_DELETE = '\u{E74D}', '🗑';
    I_SELECT_ALL = '\u{E8B3}', '☑';
    I_CLEAR_SEL = '\u{E8E6}', '☐';
    I_PANE = '\u{E8A0}', '🗖';
    I_CHECK = '\u{E73E}', '✔';
    I_CHEVRON = '\u{E76C}', '⏵';
    I_UP = '\u{E74A}', '⏶';
    I_DOWN = '\u{E74B}', '⏷';
    I_WARN = '\u{E7BA}', '⚠';
    I_INFO = '\u{E946}', 'ℹ';
    I_UPDATE = '\u{E895}', '🔃';
    I_FOLDER = '\u{E8B7}', '🗀';
    I_THEME = '\u{E790}', '🌙';
    I_CALC = '\u{E8EF}', '🖩';
    I_SCREEN = '\u{E7F4}', '🖥';
    I_BACKUP = '\u{EDE1}', '🗄';
    I_UPLOAD = '\u{E898}', '⬆';
    I_DOWNLOAD = '\u{E896}', '⬇';
    I_REFRESH = '\u{E72C}', '🔄';
    I_RENAME = '\u{E8AC}', '✏';
    I_ARCHIVE = '\u{E7B8}', '📥';
    I_EDIT = '\u{E70F}', '✏';
    I_SAVE = '\u{E74E}', '💾';
    I_COPY = '\u{E8C8}', '📋';
    I_PAUSE = '\u{E769}', '⏸';
    I_PLAY = '\u{E768}', '▶';
    I_ZOOM = '\u{E71E}', '🔎';
    I_LOCK = '\u{E72E}', '🔒';
    I_USB = '\u{E88E}', '🔌';
    I_OPEN = '\u{E8E5}', '🗁';
    I_BUILD = '\u{E90F}', '🔨';
    I_MIN = '\u{E921}', '🗕';
    I_MAX = '\u{E922}', '🗖';
    I_RESTORE = '\u{E923}', '🗖';
    I_CLOSE = '\u{E8BB}', '🗙';
}

pub const TITLE_H: f32 = 44.0;
pub const SIDEBAR_W: f32 = 228.0;
pub const PREVIEW_W: f32 = 280.0;
pub const ROW_H: f32 = 36.0;

/// The web build can't use Windows' fonts, so it keeps egui's bundled ones (Ubuntu, Noto Emoji and
/// egui's icon font, all under open licenses).
#[cfg(target_arch = "wasm32")]
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    let icons = ["emoji-icon-font", "NotoEmoji-Regular"].into_iter().map(String::from).chain(proportional.iter().cloned()).collect();
    fonts.families.insert(FontFamily::Name("semibold".into()), proportional);
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    fonts
}

pub fn setup_style(ctx: &egui::Context) {
    #[cfg(target_arch = "wasm32")]
    ctx.set_fonts(fonts());
    #[cfg(not(target_arch = "wasm32"))]
    ctx.set_fonts(windows_fonts());
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 4.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.interaction.selectable_labels = false;
        style.text_styles.insert(egui::TextStyle::Body, font(14.0));
        style.text_styles.insert(egui::TextStyle::Button, font(14.0));
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn windows_fonts() -> FontDefinitions {
    use eframe::egui::FontData;
    use std::sync::Arc;
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let mut add = |key: &str, file: &str| {
        let data = std::fs::read(format!("{dir}{file}")).ok()?;
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(data)));
        Some(key.to_string())
    };
    let regular = add("segoe", "segoeui.ttf");
    let semibold = add("segoe-sb", "seguisb.ttf");
    let icons = add("icons", "SegoeIcons.ttf").or_else(|| add("icons", "segmdl2.ttf"));
    let symbols = add("symbols", "seguisym.ttf");
    let mono = add("mono", "consola.ttf");
    let defaults = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: [Option<String>; 3]| first.into_iter().flatten().chain(defaults.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family([regular.clone(), symbols.clone(), None]));
    fonts.families.insert(FontFamily::Monospace, family([mono, symbols.clone(), regular.clone()]));
    fonts.families.insert(FontFamily::Name("semibold".into()), family([semibold, regular, symbols]));
    fonts.families.insert(FontFamily::Name("icons".into()), family([icons, None, None]));
    fonts
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    DARK.store(dark, Relaxed);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = BG();
        v.window_fill = CARD();
        v.override_text_color = Some(TEXT());
        v.selection.bg_fill = SELECTION();
        v.selection.stroke = Stroke::new(1.5_f32, ACCENT());
        v.window_corner_radius = CornerRadius::same(8);
        v.window_stroke = Stroke::new(1.0_f32, BORDER());
        v.menu_corner_radius = CornerRadius::same(8);
        v.widgets.hovered.bg_fill = ROW_HOVER();
        v.widgets.hovered.weak_bg_fill = ROW_HOVER();
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = ROW_SELECTED();
        v.extreme_bg_color = PAPER();
    });
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn icon(ui: &Ui, center: egui::Pos2, glyph: char, size: f32, color: Color32) {
    ui.painter().text(center, Align2::CENTER_CENTER, glyph, icon_font(size), color);
}

pub fn text_fit(ui: &Ui, left_center: egui::Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    if max_w <= 4.0 {
        return 0.0;
    }
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = ui.fonts(|f| f.layout_job(job));
    let w = galley.size().x;
    ui.painter().galley(pos2(left_center.x, left_center.y - galley.size().y / 2.0), galley, TEXT());
    w
}

pub fn text_right(ui: &Ui, right_center: egui::Pos2, text: &str, font: FontId, color: Color32) {
    ui.painter().text(right_center, Align2::RIGHT_CENTER, text, font, color);
}

pub fn label_info(resp: &Response, kind: WidgetType, label: &str) {
    let label = label.to_owned();
    resp.widget_info(move || WidgetInfo::labeled(kind, true, &label));
}

pub fn tool_button(ui: &mut Ui, glyph: char, label: &str, color: Color32) -> Response {
    tool_button_if(ui, glyph, label, color, true)
}

pub fn tool_button_if(ui: &mut Ui, glyph: char, label: &str, color: Color32, enabled: bool) -> Response {
    let galley_w = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT()).size().x);
    let w = if label.is_empty() { 32.0 } else { 40.0 + galley_w };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 4, NAV_HOVER());
    }
    let (color, text) = if enabled { (color, TEXT()) } else { (STRONG_BORDER(), STRONG_BORDER()) };
    if label.is_empty() {
        icon(ui, rect.center(), glyph, 15.0, color);
    } else {
        icon(ui, pos2(rect.left() + 18.0, rect.center().y), glyph, 15.0, color);
        ui.painter().text(pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, label, font(13.5), text);
    }
    label_info(&resp, WidgetType::Button, if label.is_empty() { "Toggle preview pane" } else { label });
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

pub fn button(ui: &mut Ui, label: &str) -> Response {
    button_if(ui, label, true)
}

pub fn button_if(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT()).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 24.0, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    let fill = if !enabled {
        BG()
    } else if resp.is_pointer_button_down_on() {
        CONTROL_DOWN()
    } else if resp.hovered() {
        CONTROL_HOVER()
    } else {
        CONTROL()
    };
    ui.painter().rect(rect, 4, fill, Stroke::new(1.0_f32, CONTROL_BORDER()), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font(13.5), if enabled { TEXT() } else { STRONG_BORDER() });
    label_info(&resp, WidgetType::Button, label);
    resp
}

pub fn accent_button(ui: &mut Ui, label: &str) -> Response {
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), semibold(13.5), TEXT()).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 28.0, 30.0), Sense::click());
    let fill = if resp.hovered() { ACCENT().gamma_multiply(0.9) } else { ACCENT() };
    ui.painter().rect_filled(rect, 4, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semibold(13.5), Color32::WHITE);
    label_info(&resp, WidgetType::Button, label);
    resp
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    if *on {
        p.rect_filled(rect, 10, ACCENT());
    } else {
        p.rect(rect, 10, CONTROL(), Stroke::new(1.0_f32, STRONG_BORDER()), StrokeKind::Inside);
    }
    let r = if resp.hovered() { 7.0 } else { 6.0 };
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    p.circle_filled(pos2(x, rect.center().y), r, if *on { Color32::WHITE } else { SUBTLE() });
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, ""));
    resp
}

pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, id: &str, options: &[(T, &str)], current: T) -> Option<T> {
    let widths: Vec<f32> = options.iter().map(|(_, l)| ui.fonts(|f| f.layout_no_wrap(l.to_string(), semibold(13.0), TEXT()).size().x) + 22.0).collect();
    let (r, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, 32.0), Sense::hover());
    ui.painter().rect_filled(r, 6, BG());
    let mut x = r.left() + 3.0;
    let mut picked = None;
    for (i, ((value, label), w)) in options.iter().zip(widths).enumerate() {
        let sr = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(w, r.height() - 6.0));
        x += w;
        let resp = ui.interact(sr, Id::new((id, i)), Sense::click());
        let on = *value == current;
        if on {
            ui.painter().rect(sr, 4, CONTROL(), Stroke::new(1.0_f32, CONTROL_BORDER()), StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(sr, 4, NAV_HOVER());
        }
        ui.painter().text(sr.center(), Align2::CENTER_CENTER, *label, if on { semibold(13.0) } else { font(13.0) }, TEXT());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *label));
        if resp.clicked() && !on {
            picked = Some(*value);
        }
    }
    picked
}

pub fn checkbox_mark(ui: &Ui, rect: Rect, checked: bool) {
    let p = ui.painter();
    if checked {
        p.rect_filled(rect, 3, ACCENT());
        icon(ui, rect.center(), I_CHECK, 11.0, Color32::WHITE);
    } else {
        p.rect(rect, 3, CONTROL(), Stroke::new(1.0_f32, STRONG_BORDER()), StrokeKind::Inside);
    }
}

pub fn checkbox(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let tw = ui.fonts(|f| f.layout_no_wrap(label.into(), font(13.5), TEXT()).size().x);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(tw + 28.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    checkbox_mark(ui, Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0)), *on);
    ui.painter().text(pos2(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, label, font(13.5), TEXT());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, label));
    resp
}

pub fn fmt_size(b: u64) -> String {
    match b {
        0..1024 => format!("{b} B"),
        1024..1_048_576 => format!("{:.1} KB", b as f64 / 1024.0),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(text).font(semibold(15.0)).color(TEXT()));
    ui.add_space(4.0);
}

pub fn modal_title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(semibold(16.0)).color(TEXT()));
    ui.add_space(6.0);
}

pub fn subtle(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(font(13.0)).color(SUBTLE()));
}

pub fn banner(ui: &Ui, rect: Rect, warn: bool, msg: &str) {
    let (bg, border, fg, glyph) = if warn { (BANNER(), BANNER_BORDER(), BANNER_TEXT(), I_WARN) } else { (INFO_BANNER(), INFO_BORDER(), TEXT(), I_INFO) };
    ui.painter().rect(rect, 6, bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    icon(ui, pos2(rect.left() + 20.0, rect.center().y), glyph, 14.0, if warn { ACCENT() } else { BLUE() });
    text_fit(ui, pos2(rect.left() + 40.0, rect.center().y), msg, font(13.0), fg, rect.width() - 52.0);
}

// Rubber-band overscroll, ported from the reference JS: 22 px max, 0.16 resistance,
// released after 120 ms idle over 760 ms with cubic-bezier(.25,.9,.3,1).
const RUBBER_MAX: f32 = 22.0;

fn rubber_pull(offset: f32, delta: f32) -> f32 {
    let strength = (1.0 - offset.abs() / RUBBER_MAX).powi(2).max(0.05);
    let push = delta.abs().min(56.0) * 0.16 * strength;
    (offset + if delta < 0.0 { push } else { -push }).clamp(-RUBBER_MAX, RUBBER_MAX)
}

fn rubber_ease(t: f32) -> f32 {
    let bezier = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bezier(0.25, 0.3, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier(0.9, 1.0, (lo + hi) / 2.0)
}

#[derive(Default)]
pub struct Rubber {
    offset: f32,
    idle_at: f64,
    release: Option<(f32, f64)>,
    edges: (bool, bool),
}

impl Rubber {
    pub fn update(&mut self, ui: &Ui, rect: Rect) -> f32 {
        let now = ui.input(|i| i.time);
        let delta = if ui.rect_contains_pointer(rect) { -ui.input(|i| i.raw_scroll_delta.y) } else { 0.0 };
        let at_edge = if delta < 0.0 { self.edges.0 } else { self.edges.1 };
        if delta != 0.0 && at_edge && crate::win::animations_on() {
            self.offset = rubber_pull(self.offset, delta);
            self.release = None;
            self.idle_at = now + 0.12;
        } else if self.offset != 0.0 && self.release.is_none() && (delta != 0.0 || now >= self.idle_at) {
            self.release = Some((self.offset, now));
        }
        if let Some((from, start)) = self.release {
            let t = ((now - start) / 0.76) as f32;
            self.offset = if t >= 1.0 { 0.0 } else { from * (1.0 - rubber_ease(t)) };
            if t >= 1.0 {
                self.release = None;
            }
        }
        if self.offset != 0.0 {
            ui.ctx().request_repaint();
        }
        self.offset
    }

    pub fn edges<R>(&mut self, out: &egui::scroll_area::ScrollAreaOutput<R>) {
        let max = (out.content_size.y - out.inner_rect.height()).max(0.0);
        self.edges = (out.state.offset.y <= 0.5, out.state.offset.y >= max - 1.0);
    }

    /// A vertical scroll area inside `rect` that stretches past its ends.
    pub fn scroll<R>(&mut self, ui: &mut Ui, rect: Rect, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui) -> R) -> R {
        let off = self.update(ui, rect);
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect.translate(vec2(0.0, off))));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let out = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut child, add);
        self.edges(&out);
        out.inner
    }
}

pub fn rubber_child(ui: &mut Ui, rect: Rect, offset: f32) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect.translate(vec2(0.0, offset))));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    Basic,
    C,
}

const BASIC_KEYWORDS: &[&str] = &[
    "If ", "Then", "Else", "End", "For(", "While ", "Repeat ", "Return", "Stop", "Lbl ", "Goto ", "Menu(", "prgm", "Pause", "DelVar ", "IS>(", "DS<(",
];
const C_KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "do", "return", "switch", "case", "default", "break", "continue", "goto", "sizeof", "typedef", "struct", "union",
    "enum", "static", "const", "extern", "volatile", "inline", "true", "false", "NULL",
];
const C_TYPES: &[&str] = &[
    "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool", "uint8_t", "int8_t", "uint16_t", "int16_t", "uint24_t",
    "int24_t", "uint32_t", "int32_t", "size_t",
];

/// Syntax colors for the editors. Simple on purpose: strings, comments, numbers and keywords.
pub fn highlight(text: &str, lang: Lang, font_id: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fmt = |c: Color32| TextFormat { font_id: font_id.clone(), color: c, ..Default::default() };
    let push = |job: &mut LayoutJob, s: &str, c: Color32| job.append(s, 0.0, fmt(c));
    let mut rest = text;
    while !rest.is_empty() {
        let ch = rest.chars().next().unwrap_or(' ');
        let (len, color) = match lang {
            _ if ch == '"' => {
                // TI-BASIC strings also end at → or a new line.
                let stops: &[char] = if lang == Lang::Basic { &['"', '\n', '→'] } else { &['"', '\n'] };
                let end = match rest[1..].find(stops) {
                    Some(i) if rest[1 + i..].starts_with('"') => i + 2,
                    Some(i) => i + 1,
                    None => rest.len(),
                };
                (end, TOK_STR())
            }
            Lang::C if rest.starts_with("//") => (rest.find('\n').unwrap_or(rest.len()), TOK_COMMENT()),
            Lang::C if rest.starts_with("/*") => (rest.find("*/").map_or(rest.len(), |i| i + 2), TOK_COMMENT()),
            Lang::C if ch == '#' && (job.text.is_empty() || job.text.ends_with('\n')) => (rest.find('\n').unwrap_or(rest.len()), TOK_TYPE()),
            _ if ch.is_ascii_digit() => (rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).unwrap_or(rest.len()), TOK_NUMBER()),
            Lang::C if ch.is_alphabetic() || ch == '_' => {
                let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
                let word = &rest[..end];
                let color = if C_KEYWORDS.contains(&word) {
                    TOK_KEYWORD()
                } else if C_TYPES.contains(&word) {
                    TOK_TYPE()
                } else if rest[end..].starts_with('(') {
                    TOK_FUNC()
                } else {
                    TEXT()
                };
                (end, color)
            }
            Lang::Basic => match BASIC_KEYWORDS.iter().find(|k| rest.starts_with(**k)) {
                Some(k) => (k.len(), TOK_KEYWORD()),
                None => (ch.len_utf8(), if "→!=≠<>≤≥+-*/^".contains(ch) { TOK_FUNC() } else { TEXT() }),
            },
            _ => (ch.len_utf8(), TEXT()),
        };
        let len = len.max(ch.len_utf8());
        push(&mut job, &rest[..len], color);
        rest = &rest[len..];
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_keeps_every_character() {
        for (src, lang) in [("If A=1:Then\nDisp \"HI→\"\nEnd", Lang::Basic), ("#include <tice.h>\nint main(void) { /* x */ return 0; } // \"s\"", Lang::C)] {
            assert_eq!(highlight(src, lang, font(13.0)).text, src);
        }
    }
}

#[cfg(test)]
mod web_icon_tests {
    /// The browser build has only egui's bundled fonts, so every web icon must be in them or it shows as a box.
    #[test]
    fn web_icons_exist_in_bundled_fonts() {
        let fonts = eframe::egui::epaint::text::Fonts::new(1.0, 2048, eframe::egui::FontDefinitions::default());
        let id = eframe::egui::FontId::proportional(14.0);
        let missing: Vec<String> = super::WEB_ICONS.iter().filter(|(_, c)| !fonts.has_glyph(&id, *c)).map(|(n, c)| format!("{n} {c} U+{:04X}", *c as u32)).collect();
        assert!(missing.is_empty(), "missing: {missing:#?}");
    }
}