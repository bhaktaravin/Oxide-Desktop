//! Oxide Desktop: a Windows 11-style desktop shell written in Rust with egui/eframe.
//!
//! Features:
//! - gradient wallpaper with desktop icons (double-click to open)
//! - centred taskbar with Start button, app icons and a live clock
//! - Start menu with search, app launcher and "Shut down"
//! - app windows: drag by title bar, resize from the corner grip,
//!   minimise / maximise / close buttons, double-click title to maximise
//! - window snapping: drag to an edge or corner for halves, quarters or full size
//! - apps: Notepad (open / save), Calculator (mouse or keyboard), File Explorer
//!   (opens text files in Notepad), Task Manager, Settings, About
//! - dark / light theme, accent colours and wallpapers, remembered between runs

use chrono::Local;
use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Id, Margin, Pos2, Rect, RichText, Rounding, ScrollArea,
    Sense, Stroke, TextEdit, UiBuilder, Vec2, Visuals,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::Instant;

mod platform;
use platform::home_dir;

/// Blue used in the app icons, whatever accent colour is chosen.
const ICON_BLUE: Color32 = Color32::from_rgb(0, 120, 212);
/// Accent colours offered in Settings. The names are stored in saved settings.
const ACCENTS: [(&str, Color32); 6] = [
    ("Blue", ICON_BLUE),
    ("Violet", Color32::from_rgb(124, 92, 220)),
    ("Pink", Color32::from_rgb(208, 62, 130)),
    ("Rust", Color32::from_rgb(200, 84, 40)),
    ("Green", Color32::from_rgb(30, 142, 82)),
    ("Teal", Color32::from_rgb(0, 138, 150)),
];
/// Seconds of history shown in the Task Manager graphs.
const HISTORY: usize = 60;
const TASKBAR_H: f32 = 52.0;
const SLOT: f32 = 40.0;
const GAP: f32 = 6.0;
const HEADER_H: f32 = 32.0;
const CAPTION_W: f32 = 46.0;
const MIN_WIN: Vec2 = Vec2 { x: 260.0, y: 200.0 };
/// How close to a screen edge the pointer must be to snap a dragged window.
const SNAP_EDGE: f32 = 8.0;
/// Distance from a corner, along the edge, that snaps to a quarter.
const SNAP_CORNER: f32 = 90.0;
/// How much of a window must stay reachable when it is dragged off screen.
const KEEP_VISIBLE: f32 = 120.0;
/// Largest file Notepad will open.
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AppKind {
    Notepad,
    Calculator,
    Explorer,
    Tasks,
    Settings,
    About,
}

impl AppKind {
    const ALL: [AppKind; 6] = [
        AppKind::Notepad,
        AppKind::Calculator,
        AppKind::Explorer,
        AppKind::Tasks,
        AppKind::Settings,
        AppKind::About,
    ];

    fn name(self) -> &'static str {
        match self {
            AppKind::Notepad => "Notepad",
            AppKind::Calculator => "Calculator",
            AppKind::Explorer => "File Explorer",
            AppKind::Tasks => "Task Manager",
            AppKind::Settings => "Settings",
            AppKind::About => "About",
        }
    }

    fn default_size(self) -> Vec2 {
        match self {
            AppKind::Calculator => Vec2::new(300.0, 400.0),
            AppKind::Explorer => Vec2::new(560.0, 400.0),
            AppKind::Tasks => Vec2::new(520.0, 420.0),
            _ => Vec2::new(520.0, 360.0),
        }
    }
}

/// Draws a flat vector icon for an app, scaled to fit `r`.
fn draw_icon(p: &egui::Painter, r: Rect, kind: AppKind) {
    // Position and size as fractions of the icon's own box.
    let at = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(
            r.min + Vec2::new(x * r.width(), y * r.height()),
            Vec2::new(w * r.width(), h * r.height()),
        )
    };
    let white = Color32::WHITE;
    let round = r.width() * 0.22;
    match kind {
        AppKind::Notepad => {
            p.rect_filled(r, round, ICON_BLUE);
            p.rect_filled(at(0.25, 0.18, 0.5, 0.64), 2.0, white);
            for i in 0..3 {
                p.rect_filled(at(0.33, 0.36 + i as f32 * 0.14, 0.34, 0.05), 0.0, ICON_BLUE);
            }
        }
        AppKind::Calculator => {
            p.rect_filled(r, round, Color32::from_rgb(70, 70, 70));
            for row in 0..3 {
                for col in 0..3 {
                    let x = 0.22 + col as f32 * 0.22;
                    let y = 0.22 + row as f32 * 0.22;
                    p.rect_filled(at(x, y, 0.14, 0.14), 1.5, white);
                }
            }
        }
        AppKind::Explorer => {
            p.rect_filled(r, round, Color32::from_rgb(245, 180, 30));
            p.rect_filled(at(0.18, 0.28, 0.3, 0.12), 2.0, white);
            p.rect_filled(at(0.18, 0.36, 0.64, 0.4), 3.0, white);
        }
        AppKind::Tasks => {
            p.rect_filled(r, round, Color32::from_rgb(16, 124, 16));
            for (i, h) in [0.25_f32, 0.4, 0.3, 0.5].iter().enumerate() {
                p.rect_filled(at(0.2 + i as f32 * 0.17, 0.75 - h, 0.12, *h), 1.0, white);
            }
        }
        AppKind::Settings => {
            let body = Color32::from_rgb(90, 90, 100);
            p.rect_filled(r, round, body);
            let c = r.center();
            let s = r.width();
            p.circle_filled(c, s * 0.3, white);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let tip = c + Vec2::new(a.cos(), a.sin()) * (s * 0.38);
                p.circle_filled(tip, s * 0.07, white);
            }
            p.circle_filled(c, s * 0.12, body);
        }
        AppKind::About => {
            p.rect_filled(r, round, ICON_BLUE);
            let c = r.center();
            let s = r.width();
            p.circle_filled(c, s * 0.32, white);
            p.text(c, Align2::CENTER_CENTER, "i", FontId::proportional(s * 0.5), ICON_BLUE);
        }
    }
}

// ---------------------------------------------------------------------------
// Preferences and wallpaper
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wallpaper {
    Dusk,
    Hills,
    Aurora,
    Accent,
}

impl Wallpaper {
    const ALL: [Wallpaper; 4] = [
        Wallpaper::Dusk,
        Wallpaper::Hills,
        Wallpaper::Aurora,
        Wallpaper::Accent,
    ];

    fn name(self) -> &'static str {
        match self {
            Wallpaper::Dusk => "Dusk",
            Wallpaper::Hills => "Hills",
            Wallpaper::Aurora => "Aurora",
            Wallpaper::Accent => "Accent",
        }
    }
}

/// Everything the user can change in Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Prefs {
    dark: bool,
    /// Index into `ACCENTS`.
    accent: usize,
    wallpaper: Wallpaper,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            dark: true,
            accent: 0,
            wallpaper: Wallpaper::Dusk,
        }
    }
}

impl Prefs {
    fn accent(&self) -> Color32 {
        ACCENTS[self.accent].1
    }

    /// Reads saved settings; anything missing or unknown keeps its default.
    fn load(storage: &dyn eframe::Storage) -> Self {
        let mut prefs = Self::default();
        if let Some(theme) = storage.get_string("theme") {
            prefs.dark = theme != "light";
        }
        if let Some(name) = storage.get_string("accent") {
            if let Some(i) = ACCENTS.iter().position(|(n, _)| *n == name) {
                prefs.accent = i;
            }
        }
        if let Some(name) = storage.get_string("wallpaper") {
            if let Some(w) = Wallpaper::ALL.into_iter().find(|w| w.name() == name) {
                prefs.wallpaper = w;
            }
        }
        prefs
    }

    fn store(&self, storage: &mut dyn eframe::Storage) {
        let theme = if self.dark { "dark" } else { "light" };
        storage.set_string("theme", theme.to_owned());
        storage.set_string("accent", ACCENTS[self.accent].0.to_owned());
        storage.set_string("wallpaper", self.wallpaper.name().to_owned());
    }
}

/// Fills the band between two curves with a vertical colour blend. `curve`
/// maps 0.0..=1.0 across `area` to the (top, bottom) y positions.
fn fill_band(
    p: &egui::Painter,
    area: Rect,
    steps: usize,
    colors: (Color32, Color32),
    curve: impl Fn(f32) -> (f32, f32),
) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = area.left() + area.width() * t;
        let (top, bottom) = curve(t);
        mesh.colored_vertex(Pos2::new(x, top), colors.0);
        mesh.colored_vertex(Pos2::new(x, bottom), colors.1);
        if i > 0 {
            let v = 2 * i as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    p.add(mesh);
}

/// A soft disc of light that fades to nothing at its edge.
fn glow(p: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    const SIDES: u32 = 48;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..SIDES {
        let a = i as f32 / SIDES as f32 * std::f32::consts::TAU;
        let rim = center + Vec2::angled(a) * radius;
        mesh.colored_vertex(rim, Color32::TRANSPARENT);
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    p.add(mesh);
}

/// Paints a wallpaper into `area`, at any size (Settings uses it for previews).
fn draw_wallpaper(p: &egui::Painter, area: Rect, prefs: &Prefs) {
    let p = &p.with_clip_rect(area.intersect(p.clip_rect()));
    let dark = prefs.dark;
    let rgb = Color32::from_rgb;
    let pick = |d: Color32, l: Color32| if dark { d } else { l };
    let at = |x: f32, y: f32| area.min + Vec2::new(x * area.width(), y * area.height());
    let sky = |top, bottom| {
        fill_band(p, area, 1, (top, bottom), |_| (area.top(), area.bottom()));
    };

    match prefs.wallpaper {
        Wallpaper::Dusk => {
            sky(
                pick(rgb(12, 40, 92), rgb(120, 170, 230)),
                pick(rgb(90, 30, 110), rgb(230, 150, 200)),
            );
            let light = pick(rgb(230, 90, 150), rgb(255, 220, 190));
            glow(p, at(0.8, 0.95), area.width() * 0.5, light.gamma_multiply(0.45));
            let cool = pick(rgb(40, 120, 220), rgb(200, 230, 255));
            glow(p, at(0.2, 0.1), area.width() * 0.45, cool.gamma_multiply(0.35));
        }
        Wallpaper::Hills => {
            sky(
                pick(rgb(18, 22, 54), rgb(110, 180, 232)),
                pick(rgb(196, 92, 84), rgb(255, 226, 190)),
            );
            let sun = at(0.7, 0.45);
            let r = area.height() * 0.09;
            let light = pick(rgb(255, 190, 130), rgb(255, 250, 225));
            glow(p, sun, r * 4.0, light.gamma_multiply(0.5));
            p.circle_filled(sun, r, light);
            // Far to near: (height, wave count, phase, dark colour, light colour).
            let ridges = [
                (0.60, 1.3, 0.4, rgb(96, 54, 92), rgb(134, 178, 190)),
                (0.71, 1.9, 2.1, rgb(58, 38, 78), rgb(92, 150, 140)),
                (0.83, 1.1, 4.0, rgb(26, 22, 50), rgb(52, 112, 92)),
            ];
            for (base, waves, phase, d, l) in ridges {
                let top = pick(d, l);
                let foot = mix(top, Color32::BLACK, 0.25);
                fill_band(p, area, 96, (top, foot), |t| {
                    let a = t * waves * std::f32::consts::TAU + phase;
                    let h = base + 0.045 * a.sin() + 0.018 * (a * 2.7).sin();
                    (area.top() + area.height() * h, area.bottom())
                });
            }
        }
        Wallpaper::Aurora => {
            sky(
                pick(rgb(5, 10, 28), rgb(176, 208, 236)),
                pick(rgb(14, 44, 62), rgb(236, 240, 250)),
            );
            if dark {
                // Fixed pseudo-random stars, so they don't move between frames.
                for i in 0..90 {
                    let i = i as f32;
                    let pos = at((i * 0.618_034).fract(), (i * 0.754_878).fract() * 0.7);
                    let size = area.width() / 1280.0 * (0.6 + (i * 0.37).fract());
                    p.circle_filled(pos, size, Color32::from_white_alpha(120));
                }
            }
            let ribbons = [
                (0.50, 0.42, 0.0, rgb(40, 220, 150)),
                (0.62, 0.36, 1.7, rgb(50, 160, 230)),
                (0.74, 0.34, 3.1, rgb(150, 90, 230)),
            ];
            for (base, tall, phase, color) in ribbons {
                let color = color.gamma_multiply(if dark { 0.5 } else { 0.4 });
                fill_band(p, area, 96, (Color32::TRANSPARENT, color), |t| {
                    let a = t * 5.0 + phase;
                    let low = base + 0.07 * a.sin() + 0.02 * (a * 2.3).sin();
                    let high = low - tall * (0.75 + 0.25 * (a * 1.4).cos());
                    let y = |f: f32| area.top() + area.height() * f;
                    (y(high), y(low))
                });
                // Fade out below the bright lower edge too.
                fill_band(p, area, 96, (color, Color32::TRANSPARENT), |t| {
                    let a = t * 5.0 + phase;
                    let low = base + 0.07 * a.sin() + 0.02 * (a * 2.3).sin();
                    let y = |f: f32| area.top() + area.height() * f;
                    (y(low), y(low + 0.08))
                });
            }
        }
        Wallpaper::Accent => {
            let accent = prefs.accent();
            let end = pick(Color32::BLACK, Color32::WHITE);
            sky(mix(accent, end, 0.3), mix(accent, end, 0.75));
            let light = mix(accent, Color32::WHITE, 0.3).gamma_multiply(0.4);
            glow(p, at(0.5, 0.0), area.width() * 0.55, light);
        }
    }
}

fn settings_ui(ui: &mut egui::Ui, prefs: &mut Prefs) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.heading("Settings");
            ui.add_space(6.0);
            ui.checkbox(&mut prefs.dark, "Dark mode");

            ui.add_space(12.0);
            ui.label(RichText::new("Accent colour").strong());
            ui.horizontal_wrapped(|ui| {
                for (i, (name, color)) in ACCENTS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                    let grow = if resp.hovered() { 1.0 } else { 0.0 };
                    ui.painter().circle_filled(r.center(), 11.0 + grow, *color);
                    if prefs.accent == i {
                        let ring = Stroke::new(2.0_f32, ui.visuals().strong_text_color());
                        ui.painter().circle_stroke(r.center(), 15.0, ring);
                    }
                    if resp.on_hover_text(*name).clicked() {
                        prefs.accent = i;
                    }
                }
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Wallpaper").strong());
            ui.horizontal_wrapped(|ui| {
                for wallpaper in Wallpaper::ALL {
                    let (r, resp) =
                        ui.allocate_exact_size(Vec2::new(112.0, 90.0), Sense::click());
                    let thumb = Rect::from_min_size(r.min, Vec2::new(112.0, 68.0)).shrink(3.0);
                    let preview = Prefs {
                        wallpaper,
                        ..*prefs
                    };
                    draw_wallpaper(ui.painter(), thumb, &preview);
                    let stroke = if prefs.wallpaper == wallpaper {
                        Stroke::new(2.5_f32, prefs.accent())
                    } else if resp.hovered() {
                        Stroke::new(1.5_f32, ui.visuals().text_color())
                    } else {
                        Stroke::new(1.0_f32, Color32::from_gray(120))
                    };
                    ui.painter().rect_stroke(thumb.expand(1.0), 3.0, stroke);
                    ui.painter().text(
                        Pos2::new(r.center().x, r.bottom() - 10.0),
                        Align2::CENTER_CENTER,
                        wallpaper.name(),
                        FontId::proportional(12.5),
                        ui.visuals().text_color(),
                    );
                    if resp.clicked() {
                        prefs.wallpaper = wallpaper;
                    }
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Calculator logic (kept separate from the UI so it can be unit-tested)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Calc {
    display: String,
    acc: f64,
    op: Option<char>,
    /// True when the next digit should start a new number.
    fresh: bool,
}

impl Calc {
    fn new() -> Self {
        Self {
            display: "0".to_owned(),
            acc: 0.0,
            op: None,
            fresh: true,
        }
    }

    /// Handles one button label: digits, ".", "+", "-", "*", "/", "=", "C"
    /// or "<" (backspace).
    fn press(&mut self, key: &str) {
        match key {
            "C" => *self = Self::new(),
            "=" => self.equals(),
            "+" => self.operator('+'),
            "-" => self.operator('-'),
            "*" => self.operator('*'),
            "/" => self.operator('/'),
            "." => self.dot(),
            "<" => self.backspace(),
            other => {
                if let Some(c) = other.chars().next() {
                    if c.is_ascii_digit() {
                        self.digit(c);
                    }
                }
            }
        }
    }

    fn digit(&mut self, c: char) {
        if self.display == "Error" {
            *self = Self::new();
        }
        if self.fresh || self.display == "0" {
            self.display = c.to_string();
            self.fresh = false;
        } else if self.display.len() < 15 {
            self.display.push(c);
        }
    }

    fn dot(&mut self) {
        if self.display == "Error" {
            *self = Self::new();
        }
        if self.fresh {
            self.display = "0.".to_owned();
            self.fresh = false;
        } else if !self.display.contains('.') {
            self.display.push('.');
        }
    }

    /// Deletes the last typed digit. Results and errors are left alone.
    fn backspace(&mut self) {
        if self.fresh {
            return;
        }
        self.display.pop();
        if self.display.is_empty() {
            self.display = "0".to_owned();
        }
    }

    fn current(&self) -> f64 {
        self.display.parse().unwrap_or(0.0)
    }

    fn set(&mut self, v: f64) {
        if v.is_finite() {
            self.display = format_num(v);
        } else {
            self.error();
        }
    }

    fn error(&mut self) {
        self.display = "Error".to_owned();
        self.op = None;
        self.fresh = true;
    }

    fn operator(&mut self, op: char) {
        if self.display == "Error" {
            return;
        }
        if let (Some(pending), false) = (self.op, self.fresh) {
            match apply(self.acc, self.current(), pending) {
                Some(v) if v.is_finite() => {
                    self.acc = v;
                    self.set(v);
                }
                _ => {
                    self.error();
                    return;
                }
            }
        } else {
            self.acc = self.current();
        }
        self.op = Some(op);
        self.fresh = true;
    }

    fn equals(&mut self) {
        if self.display == "Error" {
            return;
        }
        if let Some(pending) = self.op.take() {
            match apply(self.acc, self.current(), pending) {
                Some(v) if v.is_finite() => self.set(v),
                _ => {
                    self.error();
                    return;
                }
            }
            self.fresh = true;
        }
    }
}

fn apply(a: f64, b: f64, op: char) -> Option<f64> {
    match op {
        '+' => Some(a + b),
        '-' => Some(a - b),
        '*' => Some(a * b),
        '/' => {
            if b == 0.0 {
                None
            } else {
                Some(a / b)
            }
        }
        _ => None,
    }
}

/// Whole numbers print without decimals; others are trimmed to 10 places.
fn format_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{:.10}", v)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

/// Translates keyboard input into calculator button labels, in typed order.
fn calc_keys(events: &[egui::Event]) -> Vec<String> {
    let mut keys = Vec::new();
    for event in events {
        match event {
            egui::Event::Text(text) => {
                for c in text.chars() {
                    match c {
                        '0'..='9' | '.' | '+' | '-' | '*' | '/' | '=' => keys.push(c.to_string()),
                        'c' | 'C' => keys.push("C".to_owned()),
                        _ => {}
                    }
                }
            }
            egui::Event::Key {
                key, pressed: true, ..
            } => match key {
                egui::Key::Enter => keys.push("=".to_owned()),
                egui::Key::Escape | egui::Key::Delete => keys.push("C".to_owned()),
                egui::Key::Backspace => keys.push("<".to_owned()),
                _ => {}
            },
            _ => {}
        }
    }
    keys
}

fn calculator_ui(ui: &mut egui::Ui, calc: &mut Calc) {
    const PAD: f32 = 6.0;
    const DISPLAY_H: f32 = 44.0;
    let area = ui.available_rect_before_wrap();

    // Shrink the digits when a long number would not fit.
    let len = calc.display.len().max(1) as f32;
    let size = (area.width() / (len * 0.6)).clamp(10.0, 32.0);
    ui.painter().text(
        Pos2::new(area.right() - 4.0, area.top() + DISPLAY_H / 2.0),
        Align2::RIGHT_CENTER,
        &calc.display,
        FontId::proportional(size),
        ui.visuals().strong_text_color(),
    );

    // Buttons share whatever space the window has.
    let rows: [&[&str]; 5] = [
        &["7", "8", "9", "/"],
        &["4", "5", "6", "*"],
        &["1", "2", "3", "-"],
        &["0", ".", "C", "+"],
        &["="],
    ];
    let top = area.top() + DISPLAY_H + PAD;
    let row_h = (area.bottom() - top - PAD * (rows.len() - 1) as f32) / rows.len() as f32;
    for (r, row) in rows.iter().enumerate() {
        let w = (area.width() - PAD * (row.len() - 1) as f32) / row.len() as f32;
        for (c, key) in row.iter().enumerate() {
            let rect = Rect::from_min_size(
                Pos2::new(
                    area.left() + c as f32 * (w + PAD),
                    top + r as f32 * (row_h + PAD),
                ),
                Vec2::new(w, row_h),
            );
            let label = RichText::new(*key).size(18.0);
            if ui.put(rect, egui::Button::new(label)).clicked() {
                calc.press(key);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Notepad
// ---------------------------------------------------------------------------

/// Something that would discard the current document.
#[derive(Clone, Debug, PartialEq)]
enum After {
    Close,
    New,
    Open(PathBuf),
    Quit,
}

/// The path row shown for "Open" and "Save as".
struct PathPrompt {
    saving: bool,
    input: String,
    /// Existing file the user has been warned about overwriting.
    overwrite: Option<PathBuf>,
    /// True until the text field has been given keyboard focus.
    focus: bool,
}

struct Notepad {
    text: String,
    /// The text as last saved or loaded, used to detect unsaved changes.
    saved: String,
    path: Option<PathBuf>,
    prompt: Option<PathPrompt>,
    /// Waiting for the user to decide about unsaved changes.
    confirm: Option<After>,
    /// Cleared to go ahead; carried out by the desktop.
    ready: Option<After>,
    status: String,
}

impl Notepad {
    fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            saved: text.to_owned(),
            path: None,
            prompt: None,
            confirm: None,
            ready: None,
            status: String::new(),
        }
    }

    fn dirty(&self) -> bool {
        self.text != self.saved
    }

    fn title(&self) -> String {
        let name = match self.path.as_ref().and_then(|p| p.file_name()) {
            Some(n) => n.to_string_lossy().into_owned(),
            None => "Untitled".to_owned(),
        };
        let mark = if self.dirty() { "*" } else { "" };
        format!("{mark}{name} - Notepad")
    }

    /// Runs `action` now if nothing would be lost, otherwise asks first.
    fn request(&mut self, action: After) {
        if self.dirty() {
            self.confirm = Some(action);
        } else {
            self.ready = Some(action);
        }
    }

    fn load(&mut self, path: PathBuf) {
        match read_text(&path) {
            Ok(text) => {
                *self = Self::new(&text);
                self.path = Some(path);
            }
            Err(e) => self.status = format!("Could not open {}: {e}", path.display()),
        }
    }

    fn write_to(&mut self, path: PathBuf) {
        match platform::write_file(&path, &self.text) {
            Ok(()) => {
                self.status = format!("Saved {}", path.display());
                self.saved = self.text.clone();
                self.path = Some(path);
                self.prompt = None;
                // Carry on with whatever was waiting for the save.
                self.ready = self.confirm.take();
            }
            Err(e) => self.status = format!("Could not save {}: {e}", path.display()),
        }
    }

    fn save(&mut self) {
        match self.path.clone() {
            Some(path) => self.write_to(path),
            None => self.ask_path(true),
        }
    }

    fn ask_path(&mut self, saving: bool) {
        let input = match (&self.path, saving) {
            (Some(p), _) => p.clone(),
            (None, true) => home_dir().join("untitled.txt"),
            (None, false) => home_dir().join(""),
        };
        self.status.clear();
        self.prompt = Some(PathPrompt {
            saving,
            input: input.display().to_string(),
            overwrite: None,
            focus: true,
        });
    }

    /// Acts on the path typed into the prompt.
    fn submit_path(&mut self) {
        let Some(prompt) = &mut self.prompt else {
            return;
        };
        let path = expand_path(&prompt.input);
        if !prompt.saving {
            // Check first, so a typo does not cost the user their document.
            match read_text(&path) {
                Ok(_) => {
                    self.prompt = None;
                    self.request(After::Open(path));
                }
                Err(e) => self.status = format!("Could not open {}: {e}", path.display()),
            }
            return;
        }
        let is_current = self.path.as_ref() == Some(&path);
        if platform::exists(&path) && !is_current && prompt.overwrite.as_ref() != Some(&path) {
            self.status = if platform::is_dir(&path) {
                format!("{} is a folder", path.display())
            } else {
                let warning = format!("{} already exists", path.display());
                prompt.overwrite = Some(path);
                warning
            };
            return;
        }
        self.write_to(path);
    }
}

/// Reads a text file, refusing anything Notepad could not show or save safely.
fn read_text(path: &Path) -> Result<String, String> {
    let bytes = platform::read_file(path, MAX_TEXT_BYTES)?;
    if bytes.contains(&0) {
        return Err("not a text file".to_owned());
    }
    String::from_utf8(bytes).map_err(|_| "not a UTF-8 text file".to_owned())
}

/// Resolves "~" and relative paths against the home folder.
fn expand_path(input: &str) -> PathBuf {
    let input = input.trim();
    let rest = input.strip_prefix("~/").unwrap_or(input);
    if rest == "~" {
        home_dir()
    } else {
        home_dir().join(rest)
    }
}

fn notepad_ui(ui: &mut egui::Ui, np: &mut Notepad) {
    ui.horizontal(|ui| {
        if ui.button("New").clicked() {
            np.request(After::New);
        }
        if ui.button("Open...").clicked() {
            np.ask_path(false);
        }
        if ui.button("Save").clicked() {
            np.save();
        }
        if ui.button("Save as...").clicked() {
            np.ask_path(true);
        }
    });

    if np.confirm.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("You have unsaved changes.").strong());
            if ui.button("Save changes").clicked() {
                np.save();
            }
            if ui.button("Don't save").clicked() {
                np.prompt = None;
                np.ready = np.confirm.take();
            }
            if ui.button("Cancel").clicked() {
                np.prompt = None;
                np.confirm = None;
            }
        });
    }

    let mut submit = false;
    let mut cancel = false;
    if let Some(prompt) = &mut np.prompt {
        ui.horizontal(|ui| {
            let action = match (prompt.saving, &prompt.overwrite) {
                (false, _) => "Open file",
                (true, None) => "Save file",
                (true, Some(_)) => "Overwrite",
            };
            let field = ui.add(
                TextEdit::singleline(&mut prompt.input)
                    .id(Id::new("notepad_path"))
                    .desired_width((ui.available_width() - 160.0).max(60.0)),
            );
            if prompt.focus {
                field.request_focus();
                prompt.focus = false;
            }
            if field.changed() {
                prompt.overwrite = None;
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            submit = ui.button(action).clicked() || enter;
            cancel = ui.button("Cancel").clicked();
        });
    }
    if submit {
        np.submit_path();
    }
    if cancel {
        np.prompt = None;
        np.status.clear();
    }

    if !np.status.is_empty() {
        ui.label(RichText::new(np.status.as_str()).small());
    }

    let space = ui.available_size();
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut np.text)
                    .id(Id::new("notepad_text"))
                    .desired_width(f32::INFINITY)
                    .min_size(space),
            );
        });
}

// ---------------------------------------------------------------------------
// File Explorer
// ---------------------------------------------------------------------------

struct Explorer {
    path: PathBuf,
    /// (name, is_directory), folders first.
    entries: Vec<(String, bool)>,
    error: Option<String>,
}

impl Explorer {
    fn new() -> Self {
        let mut e = Self {
            path: home_dir(),
            entries: Vec::new(),
            error: None,
        };
        e.refresh();
        e
    }

    fn refresh(&mut self) {
        self.entries.clear();
        match platform::list_dir(&self.path) {
            Ok(mut entries) => {
                entries.sort_by(|a, b| {
                    b.1.cmp(&a.1)
                        .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                });
                self.entries = entries;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn enter(&mut self, name: &str) {
        self.path.push(name);
        self.refresh();
    }

    fn up(&mut self) {
        if self.path.pop() {
            self.refresh();
        }
    }
}

/// Broad file type, used to choose an icon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FileKind {
    Folder,
    Text,
    Code,
    Image,
    Media,
    Archive,
    Other,
}

impl FileKind {
    fn of(name: &str, is_dir: bool) -> Self {
        if is_dir {
            return FileKind::Folder;
        }
        let ext = Path::new(name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "txt" | "md" | "log" | "csv" | "pdf" | "doc" | "docx" | "odt" | "rtf" => FileKind::Text,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "go"
            | "java" | "kt" | "rb" | "php" | "swift" | "dart" | "sh" | "html" | "css" | "json"
            | "toml" | "yaml" | "yml" | "xml" | "sql" | "lua" => FileKind::Code,
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp" | "ico" | "avif" | "heic" => {
                FileKind::Image
            }
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "mp4" | "mkv" | "webm" | "mov" | "avi" => {
                FileKind::Media
            }
            "zip" | "tar" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" | "deb" | "rpm" | "iso" => {
                FileKind::Archive
            }
            _ => FileKind::Other,
        }
    }
}

/// Draws a small file-type icon, scaled to fit `r`.
fn draw_file_icon(p: &egui::Painter, r: Rect, kind: FileKind) {
    let pt = |x: f32, y: f32| r.min + Vec2::new(x * r.width(), y * r.height());
    let part = |x0, y0, x1, y1| Rect::from_min_max(pt(x0, y0), pt(x1, y1));
    let white = Color32::WHITE;
    if kind == FileKind::Folder {
        let back = Color32::from_rgb(214, 150, 20);
        p.rect_filled(part(0.02, 0.12, 0.48, 0.5), 2.0, back);
        p.rect_filled(part(0.02, 0.24, 0.98, 0.88), 2.0, Color32::from_rgb(250, 192, 56));
        return;
    }
    let color = match kind {
        FileKind::Text => Color32::from_rgb(60, 130, 210),
        FileKind::Code => Color32::from_rgb(110, 90, 200),
        FileKind::Image => Color32::from_rgb(30, 150, 110),
        FileKind::Media => Color32::from_rgb(205, 70, 110),
        FileKind::Archive => Color32::from_rgb(170, 115, 50),
        FileKind::Folder | FileKind::Other => Color32::from_gray(130),
    };
    p.rect_filled(part(0.12, 0.02, 0.88, 0.98), 2.5, color);
    let line = Stroke::new(r.width() * 0.09, white);
    match kind {
        FileKind::Text => {
            for (y, end) in [(0.3, 0.72), (0.5, 0.72), (0.7, 0.55)] {
                p.line_segment([pt(0.28, y), pt(end, y)], line);
            }
        }
        FileKind::Code => {
            p.line_segment([pt(0.42, 0.32), pt(0.27, 0.5)], line);
            p.line_segment([pt(0.27, 0.5), pt(0.42, 0.68)], line);
            p.line_segment([pt(0.58, 0.32), pt(0.73, 0.5)], line);
            p.line_segment([pt(0.73, 0.5), pt(0.58, 0.68)], line);
        }
        FileKind::Image => {
            p.circle_filled(pt(0.36, 0.32), r.width() * 0.08, white);
            let peak = vec![pt(0.22, 0.78), pt(0.52, 0.42), pt(0.78, 0.78)];
            p.add(egui::Shape::convex_polygon(peak, white, Stroke::NONE));
        }
        FileKind::Media => {
            let play = vec![pt(0.38, 0.3), pt(0.72, 0.5), pt(0.38, 0.7)];
            p.add(egui::Shape::convex_polygon(play, white, Stroke::NONE));
        }
        FileKind::Archive => {
            for (x, y) in [(0.4, 0.14), (0.52, 0.28), (0.4, 0.42), (0.52, 0.56)] {
                p.rect_filled(part(x, y, x + 0.12, y + 0.12), 0.0, white);
            }
        }
        FileKind::Folder | FileKind::Other => {}
    }
}

/// One line in File Explorer. Returns true when clicked.
fn file_row(ui: &mut egui::Ui, name: &str, is_dir: bool, height: f32) -> bool {
    let size = Vec2::new(ui.available_width(), height);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if resp.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(r, 4.0, fill);
    }
    let icon = Rect::from_center_size(
        Pos2::new(r.left() + 16.0, r.center().y),
        Vec2::splat(18.0),
    );
    draw_file_icon(ui.painter(), icon, FileKind::of(name, is_dir));
    let clip = r.intersect(ui.clip_rect());
    ui.painter().with_clip_rect(clip).text(
        Pos2::new(r.left() + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    resp.clicked()
}

/// Shows the current folder. Returns a file the user asked to open.
fn explorer_ui(ui: &mut egui::Ui, ex: &mut Explorer) -> Option<PathBuf> {
    ui.horizontal(|ui| {
        if ui.button("Up").clicked() {
            ex.up();
        }
        if ui.button("Refresh").clicked() {
            ex.refresh();
        }
        ui.label(ex.path.display().to_string());
    });
    ui.separator();

    if let Some(err) = &ex.error {
        ui.colored_label(Color32::from_rgb(210, 60, 60), err.as_str());
    }

    let mut clicked: Option<(String, bool)> = None;
    // Only the visible rows are drawn, so huge folders stay fast.
    const ROW_H: f32 = 26.0;
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW_H, ex.entries.len(), |ui, rows| {
            for (name, is_dir) in &ex.entries[rows] {
                if file_row(ui, name, *is_dir, ROW_H) {
                    clicked = Some((name.clone(), *is_dir));
                }
            }
        });
    match clicked {
        Some((name, true)) => {
            ex.enter(&name);
            None
        }
        Some((name, false)) => Some(ex.path.join(name)),
        None => None,
    }
}

// ---------------------------------------------------------------------------
// Task Manager
// ---------------------------------------------------------------------------

struct TaskMgr {
    stats: platform::Stats,
    last: Instant,
    /// Recent readings from 0.0 to 1.0, oldest first, one per second.
    cpu: VecDeque<f32>,
    mem: VecDeque<f32>,
}

impl TaskMgr {
    fn new() -> Self {
        Self {
            stats: platform::Stats::new(),
            last: Instant::now(),
            cpu: VecDeque::new(),
            mem: VecDeque::new(),
        }
    }

    /// Starts the graphs afresh, since nothing is sampled while closed.
    fn clear_history(&mut self) {
        self.cpu.clear();
        self.mem.clear();
    }

    fn refresh(&mut self) {
        self.stats.refresh();
        self.last = Instant::now();

        let total = self.stats.total_memory().max(1) as f32;
        push_sample(&mut self.cpu, self.stats.cpu());
        push_sample(&mut self.mem, self.stats.used_memory() as f32 / total);
    }
}

fn push_sample(history: &mut VecDeque<f32>, value: f32) {
    history.push_back(value.clamp(0.0, 1.0));
    while history.len() > HISTORY {
        history.pop_front();
    }
}

/// A titled line graph of the last minute, newest reading on the right.
fn history_graph(ui: &mut egui::Ui, title: &str, value: &str, data: &VecDeque<f32>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong());
        ui.label(value);
    });
    let size = Vec2::new(ui.available_width(), 90.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let accent = ui.visuals().selection.bg_fill;
    let faint = Stroke::new(1.0_f32, ui.visuals().text_color().gamma_multiply(0.12));
    p.rect_filled(r, 4.0, ui.visuals().extreme_bg_color);
    for i in 1..4 {
        let f = i as f32 / 4.0;
        p.hline(r.x_range(), r.top() + r.height() * f, faint);
        p.vline(r.left() + r.width() * f, r.y_range(), faint);
    }

    let step = r.width() / (HISTORY - 1) as f32;
    let start = r.right() - step * data.len().saturating_sub(1) as f32;
    let points: Vec<Pos2> = data
        .iter()
        .enumerate()
        .map(|(i, v)| Pos2::new(start + step * i as f32, r.bottom() - 1.0 - v * (r.height() - 3.0)))
        .collect();
    if points.len() > 1 {
        let filled = Rect::from_min_max(Pos2::new(start, r.top()), r.max);
        let steps = points.len() - 1;
        let colors = (accent.gamma_multiply(0.45), accent.gamma_multiply(0.12));
        fill_band(&p, filled, steps, colors, |t| {
            (points[(t * steps as f32).round() as usize].y, r.bottom())
        });
        p.add(egui::Shape::line(points, Stroke::new(1.8_f32, accent)));
    }
    p.rect_stroke(r.shrink(0.5), 4.0, faint);
}

fn tasks_ui(ui: &mut egui::Ui, tm: &TaskMgr) {
    let stats = &tm.stats;
    let gb = |bytes: u64| bytes as f64 / 1_073_741_824.0;
    let cpu = match tm.cpu.back() {
        Some(v) => format!("{:.0}%", v * 100.0),
        None => "...".to_owned(),
    };
    let mem = format!("{:.1} / {:.1} GB", gb(stats.used_memory()), gb(stats.total_memory()));
    ui.columns(2, |cols| {
        history_graph(&mut cols[0], "CPU", &cpu, &tm.cpu);
        history_graph(&mut cols[1], "Memory", &mem, &tm.mem);
    });

    ui.add_space(6.0);
    if platform::DEMO {
        ui.weak("Simulated: browsers can't read real system stats.");
    }
    let mut procs = stats.processes();
    procs.sort_by_key(|(_, memory)| std::cmp::Reverse(*memory));
    ui.label(format!("Processes: {}", procs.len()));

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let column = (ui.available_width() - 24.0) / 2.0;
        egui::Grid::new("proc_grid")
            .num_columns(2)
            .min_col_width(column)
            .striped(true)
            .spacing([24.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Name").strong());
                ui.label(RichText::new("Memory").strong());
                ui.end_row();
                for (name, memory) in procs.iter().take(15) {
                    ui.label(name);
                    ui.label(format!("{:.1} MB", *memory as f64 / 1_048_576.0));
                    ui.end_row();
                }
            });
    });
}

// ---------------------------------------------------------------------------
// Window chrome: title bar buttons
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

/// Draws one title-bar button and returns true when it was clicked.
fn caption_button(ui: &mut egui::Ui, rect: Rect, id: Id, kind: Caption, maximized: bool) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered();
    let dark = ui.visuals().dark_mode;
    let fg = ui.visuals().text_color();
    let p = ui.painter();

    let glyph = if hovered && kind == Caption::Close {
        p.rect_filled(rect, 0.0, Color32::from_rgb(196, 43, 28));
        Color32::WHITE
    } else {
        if hovered {
            let bg = if dark {
                Color32::from_white_alpha(20)
            } else {
                Color32::from_black_alpha(15)
            };
            p.rect_filled(rect, 0.0, bg);
        }
        fg
    };

    let c = rect.center();
    let stroke = Stroke::new(1.2_f32, glyph);
    match kind {
        Caption::Minimize => {
            p.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], stroke);
        }
        Caption::Maximize => {
            if maximized {
                // Restore icon: two overlapping squares.
                p.rect_stroke(
                    Rect::from_center_size(c + Vec2::new(2.0, -2.0), Vec2::splat(8.0)),
                    0.0,
                    stroke,
                );
                p.rect_stroke(
                    Rect::from_center_size(c + Vec2::new(-2.0, 2.0), Vec2::splat(8.0)),
                    0.0,
                    stroke,
                );
            } else {
                p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, stroke);
            }
        }
        Caption::Close => {
            p.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], stroke);
            p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], stroke);
        }
    }
    resp.clicked()
}

// ---------------------------------------------------------------------------
// Desktop
// ---------------------------------------------------------------------------

/// Where a window is docked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Snap {
    Maximized,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Snap {
    /// The snap zone under the pointer, if it is close enough to an edge.
    /// `work` is the size of the area above the taskbar.
    fn at(p: Pos2, work: Vec2) -> Option<Snap> {
        let left = p.x <= SNAP_EDGE;
        let right = p.x >= work.x - SNAP_EDGE;
        let near_top = p.y <= SNAP_CORNER;
        let near_bottom = p.y >= work.y - SNAP_CORNER;
        match (left, right) {
            (true, _) if near_top => Some(Snap::TopLeft),
            (true, _) if near_bottom => Some(Snap::BottomLeft),
            (true, _) => Some(Snap::Left),
            (_, true) if near_top => Some(Snap::TopRight),
            (_, true) if near_bottom => Some(Snap::BottomRight),
            (_, true) => Some(Snap::Right),
            _ if p.y <= SNAP_EDGE => Some(Snap::Maximized),
            _ => None,
        }
    }

    fn rect(self, work: Vec2) -> Rect {
        let half = work / 2.0;
        let (x, y, w, h) = match self {
            Snap::Maximized => (0.0, 0.0, work.x, work.y),
            Snap::Left => (0.0, 0.0, half.x, work.y),
            Snap::Right => (half.x, 0.0, half.x, work.y),
            Snap::TopLeft => (0.0, 0.0, half.x, half.y),
            Snap::TopRight => (half.x, 0.0, half.x, half.y),
            Snap::BottomLeft => (0.0, half.y, half.x, half.y),
            Snap::BottomRight => (half.x, half.y, half.x, half.y),
        };
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }
}

struct AppWindow {
    kind: AppKind,
    open: bool,
    minimized: bool,
    snap: Option<Snap>,
    pos: Pos2,
    size: Vec2,
    /// Position and size to return to when un-snapping.
    restore: (Pos2, Vec2),
    /// Pointer offset from the window's corner while its title bar is dragged.
    grab: Option<Vec2>,
    /// Where the window would snap if it were dropped now.
    preview: Option<Snap>,
}

impl AppWindow {
    fn maximized(&self) -> bool {
        self.snap == Some(Snap::Maximized)
    }

    /// Keeps snapped windows fitted to the work area and floating ones reachable.
    fn fit(&mut self, work: Vec2) {
        if let Some(snap) = self.snap {
            let r = snap.rect(work);
            self.pos = r.min;
            self.size = r.size();
        } else {
            let min_x = KEEP_VISIBLE - self.size.x;
            self.pos.x = self.pos.x.min(work.x - KEEP_VISIBLE).max(min_x);
            self.pos.y = self.pos.y.min(work.y - HEADER_H).max(0.0);
        }
    }

    /// Starts moving the window; a snapped one pops back to its floating size
    /// with the title bar still under the pointer.
    fn begin_drag(&mut self, pointer: Pos2) {
        let mut grab = pointer - self.pos;
        if self.snap.take().is_some() {
            grab.x *= self.restore.1.x / self.size.x;
            self.size = self.restore.1;
        } else {
            self.restore = (self.pos, self.size);
        }
        self.grab = Some(grab);
    }

    fn drag_to(&mut self, pointer: Pos2, work: Vec2) {
        if let Some(grab) = self.grab {
            self.pos = pointer - grab;
            self.fit(work);
            self.preview = Snap::at(pointer, work);
        }
    }

    fn end_drag(&mut self, work: Vec2) {
        self.grab = None;
        if let Some(snap) = self.preview.take() {
            self.snap = Some(snap);
            self.fit(work);
        }
    }
}

/// Maximises a window to fill `work`, or restores its floating rectangle.
fn toggle_maximize(w: &mut AppWindow, work: Vec2) {
    if w.maximized() {
        w.snap = None;
        w.pos = w.restore.0;
        w.size = w.restore.1;
    } else {
        if w.snap.is_none() {
            w.restore = (w.pos, w.size);
        }
        w.snap = Some(Snap::Maximized);
    }
    w.fit(work);
}

struct Desktop {
    windows: Vec<AppWindow>,
    start_open: bool,
    search: String,
    prefs: Prefs,
    start_button_rect: Option<Rect>,
    start_menu_rect: Option<Rect>,
    /// Focus the search box on the next frame.
    focus_search: bool,
    /// Window to move to the front on the next frame.
    raise: Option<AppKind>,
    /// Set once it is safe to exit without asking about unsaved work.
    quitting: bool,
    calc: Calc,
    notepad: Notepad,
    explorer: Explorer,
    tasks: TaskMgr,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            start_open: false,
            search: String::new(),
            prefs: Prefs::default(),
            start_button_rect: None,
            start_menu_rect: None,
            focus_search: false,
            raise: None,
            quitting: false,
            calc: Calc::new(),
            notepad: Notepad::new("Welcome to Notepad!\n"),
            explorer: Explorer::new(),
            tasks: TaskMgr::new(),
        }
    }
}

/// One app in the Start menu: icon above name. Returns true when clicked.
fn start_tile(ui: &mut egui::Ui, kind: AppKind) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(116.0, 84.0), Sense::click());
    if resp.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(r, 8.0, fill);
    }
    let icon = Rect::from_center_size(
        Pos2::new(r.center().x, r.top() + 32.0),
        Vec2::splat(36.0),
    );
    draw_icon(ui.painter(), icon, kind);
    ui.painter().text(
        Pos2::new(r.center().x, r.bottom() - 16.0),
        Align2::CENTER_CENTER,
        kind.name(),
        FontId::proportional(12.5),
        ui.visuals().text_color(),
    );
    resp.clicked()
}

/// Linear blend between two colours, `t` in 0.0..=1.0.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

impl Desktop {
    /// Opens a new window of this kind at a staggered position.
    fn open_app(&mut self, kind: AppKind) {
        if kind == AppKind::Explorer {
            self.explorer.refresh();
        }
        if kind == AppKind::Tasks {
            self.tasks.clear_history();
        }
        let n = self.windows.len() as f32;
        let pos = Pos2::new(120.0 + 32.0 * n, 70.0 + 32.0 * n);
        let size = kind.default_size();
        self.windows.push(AppWindow {
            kind,
            open: true,
            minimized: false,
            snap: None,
            pos,
            size,
            restore: (pos, size),
            grab: None,
            preview: None,
        });
    }

    fn bring_to_front(&mut self, i: usize) {
        let w = self.windows.remove(i);
        self.raise = Some(w.kind);
        self.windows.push(w);
    }

    /// The front-most window that is not minimised.
    fn top_app(&self) -> Option<AppKind> {
        self.windows
            .iter()
            .rev()
            .find(|w| w.open && !w.minimized)
            .map(|w| w.kind)
    }

    /// Opens a file from Explorer in Notepad, or reports why it can't.
    fn open_file(&mut self, path: PathBuf) {
        match read_text(&path) {
            Ok(_) => {
                self.show_app(AppKind::Notepad);
                self.notepad.request(After::Open(path));
            }
            Err(e) => self.explorer.error = Some(format!("Can't open {}: {e}", path.display())),
        }
    }

    /// Carries out a Notepad action that has been cleared to go ahead.
    fn finish_notepad(&mut self, ctx: &egui::Context) {
        match self.notepad.ready.take() {
            None => {}
            Some(After::New) => self.notepad = Notepad::new(""),
            Some(After::Open(path)) => self.notepad.load(path),
            Some(After::Close) => {
                self.notepad = Notepad::new("");
                self.windows.retain(|w| w.kind != AppKind::Notepad);
            }
            Some(After::Quit) => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Opens the app if it is not running; otherwise restores and focuses it.
    fn show_app(&mut self, kind: AppKind) {
        match self.windows.iter().position(|w| w.kind == kind && w.open) {
            None => self.open_app(kind),
            Some(i) => {
                self.windows[i].minimized = false;
                self.bring_to_front(i);
            }
        }
    }

    /// Taskbar behaviour: open, restore, minimise (if already on top) or focus.
    fn toggle_app(&mut self, kind: AppKind) {
        match self.windows.iter().position(|w| w.kind == kind && w.open) {
            None => self.open_app(kind),
            Some(i) => {
                if self.windows[i].minimized {
                    self.windows[i].minimized = false;
                    self.bring_to_front(i);
                } else if self.top_app() == Some(kind) {
                    self.windows[i].minimized = true;
                } else {
                    self.bring_to_front(i);
                }
            }
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.prefs.store(storage);
    }

    /// Only our own settings are saved, not egui's scroll positions and such.
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

impl Desktop {
    /// Draws one frame. Separate from `update` so tests can run it headlessly.
    fn show(&mut self, ctx: &egui::Context) {
        // Theme (applied every frame so the Settings toggle takes effect immediately).
        let mut visuals = if self.prefs.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.window_rounding = Rounding::same(10.0);
        visuals.selection.bg_fill = self.prefs.accent();
        // Keep selected text readable on every accent colour.
        visuals.selection.stroke.color = Color32::WHITE;
        ctx.set_visuals(visuals);

        // Only sample system stats while the Task Manager is open, once a second.
        // Minimised counts as open, so the graphs have no gaps.
        let tasks_open = self
            .windows
            .iter()
            .any(|w| w.kind == AppKind::Tasks && w.open);
        if tasks_open && self.tasks.last.elapsed() >= Duration::from_secs(1) {
            self.tasks.refresh();
        }

        let dark = self.prefs.dark;
        let accent = self.prefs.accent();
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.screen_rect();
        // Area above the taskbar, used when maximising windows.
        let work = Vec2::new(screen.width(), screen.height() - TASKBAR_H);

        // Closing the program must not silently discard unsaved text.
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.quitting && self.notepad.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.show_app(AppKind::Notepad);
            self.notepad.request(After::Quit);
        }

        // Keyboard input for the front window.
        if !self.start_open {
            match self.top_app() {
                Some(AppKind::Calculator) if !ctx.wants_keyboard_input() => {
                    for key in ctx.input(|i| calc_keys(&i.events)) {
                        self.calc.press(&key);
                    }
                }
                Some(AppKind::Notepad)
                    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) =>
                {
                    self.notepad.save();
                }
                _ => {}
            }
        }

        let mut toggle_start = false;
        let mut taskbar_app: Option<AppKind> = None;
        let mut desktop_app: Option<AppKind> = None;
        let mut start_button_rect: Option<Rect> = None;

        // ---- Taskbar -----------------------------------------------------
        let bar_fill = if dark {
            Color32::from_rgba_unmultiplied(28, 28, 28, 235)
        } else {
            Color32::from_rgba_unmultiplied(243, 243, 243, 235)
        };
        egui::TopBottomPanel::bottom("taskbar")
            .exact_height(TASKBAR_H)
            .frame(Frame::none().fill(bar_fill))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let fg = ui.visuals().text_color();
                let hover = if dark {
                    Color32::from_white_alpha(22)
                } else {
                    Color32::from_black_alpha(15)
                };

                // Centre the row of (Start + apps) horizontally.
                let count = 1 + AppKind::ALL.len();
                let total = count as f32 * SLOT + (count as f32 - 1.0) * GAP;
                let x0 = bar.center().x - total / 2.0;
                let y = bar.center().y - SLOT / 2.0;
                let slot_rect = |i: usize| {
                    Rect::from_min_size(
                        Pos2::new(x0 + i as f32 * (SLOT + GAP), y),
                        Vec2::splat(SLOT),
                    )
                };

                // Start button: four-square logo.
                let start_rect = slot_rect(0);
                let resp = ui.interact(start_rect, Id::new("tb_start"), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(start_rect, 8.0, hover);
                }
                let c = start_rect.center();
                for (dx, dy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let off = 4.5;
                    let sq = Rect::from_center_size(
                        Pos2::new(c.x + dx * off, c.y + dy * off),
                        Vec2::splat(8.0),
                    );
                    ui.painter().rect_filled(sq, 1.0, accent);
                }
                if resp.clicked() {
                    toggle_start = true;
                }
                start_button_rect = Some(start_rect);

                // App icons with a dot underneath when running.
                for (i, kind) in AppKind::ALL.iter().enumerate() {
                    let r = slot_rect(i + 1);
                    let resp = ui.interact(r, Id::new(("tb", kind.name())), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 8.0, hover);
                    }
                    draw_icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(26.0)), *kind);
                    let running = self.windows.iter().any(|w| w.kind == *kind && w.open);
                    if running {
                        ui.painter().circle_filled(
                            Pos2::new(r.center().x, bar.bottom() - 5.0),
                            2.5,
                            accent,
                        );
                    }
                    if resp.clicked() {
                        taskbar_app = Some(*kind);
                    }
                }

                // Clock and date on the right.
                let now = Local::now();
                let painter = ui.painter();
                painter.text(
                    Pos2::new(bar.right() - 16.0, bar.center().y - 9.0),
                    Align2::RIGHT_CENTER,
                    now.format("%H:%M").to_string(),
                    FontId::proportional(14.0),
                    fg,
                );
                painter.text(
                    Pos2::new(bar.right() - 16.0, bar.center().y + 9.0),
                    Align2::RIGHT_CENTER,
                    now.format("%d/%m/%Y").to_string(),
                    FontId::proportional(12.0),
                    fg,
                );
            });

        self.start_button_rect = start_button_rect;
        if toggle_start {
            self.start_open = !self.start_open;
            self.search.clear();
            self.focus_search = self.start_open;
        }
        if let Some(kind) = taskbar_app {
            self.toggle_app(kind);
        }

        // ---- Desktop: wallpaper and icons -----------------------------------
        egui::CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let area = ui.max_rect();
                draw_wallpaper(ui.painter(), area, &self.prefs);

                for (i, kind) in AppKind::ALL.iter().enumerate() {
                    // Two columns of icons so six fit on a normal screen height.
                    let col = (i / 3) as f32;
                    let row = (i % 3) as f32;
                    let r = Rect::from_min_size(
                        area.left_top() + Vec2::new(24.0 + col * 110.0, 24.0 + row * 96.0),
                        Vec2::new(84.0, 84.0),
                    );
                    let resp = ui.interact(r, Id::new(("desk", kind.name())), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 8.0, Color32::from_white_alpha(40));
                    }
                    let icon = Rect::from_center_size(
                        Pos2::new(r.center().x, r.top() + 26.0),
                        Vec2::splat(40.0),
                    );
                    draw_icon(ui.painter(), icon, *kind);
                    // A shadow keeps the label readable on light wallpapers.
                    for (offset, color) in [
                        (1.0, Color32::from_black_alpha(190)),
                        (0.0, Color32::WHITE),
                    ] {
                        ui.painter().text(
                            Pos2::new(r.center().x + offset, r.bottom() - 10.0 + offset),
                            Align2::CENTER_CENTER,
                            kind.name(),
                            FontId::proportional(12.0),
                            color,
                        );
                    }
                    if resp.double_clicked() {
                        desktop_app = Some(*kind);
                    }
                }
            });

        if let Some(kind) = desktop_app {
            self.show_app(kind);
        }

        // ---- App windows -----------------------------------------------------
        if let Some(kind) = self.raise.take() {
            let id = Id::new(("app_window", kind.name()));
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
        }
        let mut open_file: Option<PathBuf> = None;
        let mut focus: Option<usize> = None;
        for (i, w) in self.windows.iter_mut().enumerate() {
            if w.minimized {
                continue;
            }
            w.fit(work);
            let kind = w.kind;
            let title = match kind {
                AppKind::Notepad => self.notepad.title(),
                _ => kind.name().to_owned(),
            };
            let id = Id::new(("app_window", kind.name()));
            let mut minimize = false;
            let mut close = false;
            let mut toggle_max = false;

            let resp = egui::Area::new(id)
                .order(egui::Order::Middle)
                .fixed_pos(w.pos)
                // `fit` decides how far a window may leave the screen.
                .constrain(false)
                .show(ctx, |ui| {
                    // Snap preview: behind this window, in front of the others.
                    if let Some(snap) = w.preview {
                        let r = snap.rect(work).shrink(6.0);
                        let p = ui.painter().with_clip_rect(screen);
                        p.rect(
                            r,
                            10.0,
                            accent.gamma_multiply(0.3),
                            Stroke::new(1.5_f32, accent),
                        );
                    }
                    Frame::window(ui.style())
                        .inner_margin(Margin::same(0.0))
                        .show(ui, |ui| {
                            let origin = ui.max_rect().min;
                            ui.set_min_size(w.size);
                            ui.set_max_size(w.size);

                            // Title bar: drag to move, double-click to maximise.
                            let (header, header_resp) = ui.allocate_exact_size(
                                Vec2::new(w.size.x, HEADER_H),
                                Sense::click_and_drag(),
                            );
                            let fg = ui.visuals().text_color();
                            draw_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(header.left() + 18.0, header.center().y),
                                    Vec2::splat(16.0),
                                ),
                                kind,
                            );
                            let mut title_clip = header.intersect(ui.clip_rect());
                            title_clip.max.x =
                                title_clip.max.x.min(header.right() - 3.0 * CAPTION_W - 6.0);
                            ui.painter().with_clip_rect(title_clip).text(
                                Pos2::new(header.left() + 38.0, header.center().y),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(13.0),
                                fg,
                            );
                            ui.painter().line_segment(
                                [header.left_bottom(), header.right_bottom()],
                                Stroke::new(1.0_f32, Color32::from_black_alpha(40)),
                            );

                            if header_resp.double_clicked() {
                                toggle_max = true;
                            }
                            if header_resp.drag_started() {
                                // Where the button went down, not where the drag was noticed.
                                if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                                    w.begin_drag(p);
                                }
                            }
                            if header_resp.dragged() {
                                if let Some(p) = pointer {
                                    w.drag_to(p, work);
                                }
                            }
                            if header_resp.drag_stopped() {
                                w.end_drag(work);
                            }

                            // Caption buttons on the right of the title bar.
                            let close_rect = Rect::from_min_size(
                                Pos2::new(header.right() - CAPTION_W, header.top()),
                                Vec2::new(CAPTION_W, HEADER_H),
                            );
                            let max_rect = close_rect.translate(Vec2::new(-CAPTION_W, 0.0));
                            let min_rect = max_rect.translate(Vec2::new(-CAPTION_W, 0.0));
                            if caption_button(
                                ui,
                                min_rect,
                                Id::new(("cap_min", kind.name())),
                                Caption::Minimize,
                                w.maximized(),
                            ) {
                                minimize = true;
                            }
                            if caption_button(
                                ui,
                                max_rect,
                                Id::new(("cap_max", kind.name())),
                                Caption::Maximize,
                                w.maximized(),
                            ) {
                                toggle_max = true;
                            }
                            if caption_button(
                                ui,
                                close_rect,
                                Id::new(("cap_close", kind.name())),
                                Caption::Close,
                                w.maximized(),
                            ) {
                                close = true;
                            }

                            // Content area below the title bar. A clipped child of a
                            // fixed size, so contents can never stretch the window.
                            let body = Rect::from_min_max(
                                header.left_bottom(),
                                header.min + w.size,
                            );
                            let content = body.shrink(10.0);
                            let mut child = ui.new_child(UiBuilder::new().max_rect(content));
                            child.set_clip_rect(body.intersect(ui.clip_rect()));
                            {
                                let ui = &mut child;
                                match kind {
                                    AppKind::Notepad => notepad_ui(ui, &mut self.notepad),
                                    AppKind::Calculator => calculator_ui(ui, &mut self.calc),
                                    AppKind::Explorer => {
                                        open_file = explorer_ui(ui, &mut self.explorer);
                                    }
                                    AppKind::Tasks => tasks_ui(ui, &self.tasks),
                                    AppKind::Settings => settings_ui(ui, &mut self.prefs),
                                    AppKind::About => {
                                        ui.heading("Oxide Desktop");
                                        ui.label("A desktop environment simulation written in Rust with egui.");
                                    }
                                }
                            }

                            // Resize grip in the bottom-right corner.
                            if w.snap.is_none() {
                                let grip = Rect::from_min_size(
                                    origin + w.size - Vec2::splat(14.0),
                                    Vec2::splat(14.0),
                                );
                                let g = ui.interact(
                                    grip,
                                    Id::new(("grip", kind.name())),
                                    Sense::drag(),
                                );
                                if g.dragged() {
                                    let d = g.drag_delta();
                                    w.size.x = (w.size.x + d.x).max(MIN_WIN.x);
                                    w.size.y = (w.size.y + d.y).max(MIN_WIN.y);
                                }
                                let br = grip.right_bottom();
                                let lines = Stroke::new(1.0_f32, Color32::from_gray(140));
                                ui.painter().line_segment(
                                    [br + Vec2::new(-10.0, -2.0), br + Vec2::new(-2.0, -10.0)],
                                    lines,
                                );
                                ui.painter().line_segment(
                                    [br + Vec2::new(-6.0, -2.0), br + Vec2::new(-2.0, -6.0)],
                                    lines,
                                );
                            }
                        });
                });

            if minimize {
                w.minimized = true;
            }
            if close {
                if kind == AppKind::Notepad {
                    // May ask about unsaved changes first.
                    self.notepad.request(After::Close);
                } else {
                    w.open = false;
                }
            }
            if toggle_max {
                toggle_maximize(w, work);
            }
            // Any press inside the window makes it the front window.
            if pressed && pointer.is_some_and(|p| resp.response.rect.contains(p)) {
                focus = Some(i);
            }
        }
        if let Some(i) = focus {
            let id = Id::new(("app_window", self.windows[i].kind.name()));
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
            if i + 1 < self.windows.len() {
                self.bring_to_front(i);
            }
        }
        if let Some(path) = open_file {
            self.open_file(path);
        }
        self.finish_notepad(ctx);
        // Remove windows closed with their X button.
        self.windows.retain(|w| w.open);

        // ---- Start menu ------------------------------------------------------
        let mut launch: Option<AppKind> = None;
        let mut shut_down = false;
        if self.start_open {
            let area = egui::Area::new(Id::new("start_menu"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -(TASKBAR_H + 10.0)))
                .show(ctx, |ui| {
                    Frame::window(ui.style())
                        .rounding(12.0)
                        .inner_margin(Margin::same(16.0))
                        .show(ui, |ui| {
                            ui.set_width(380.0);
                            let field = ui.add(
                                TextEdit::singleline(&mut self.search)
                                    .hint_text("Type here to search")
                                    .desired_width(f32::INFINITY),
                            );
                            if std::mem::take(&mut self.focus_search) {
                                field.request_focus();
                            }
                            ui.add_space(10.0);
                            ui.label(RichText::new("Pinned").strong());

                            let query = self.search.trim().to_lowercase();
                            let matches: Vec<AppKind> = AppKind::ALL
                                .into_iter()
                                .filter(|k| k.name().to_lowercase().contains(&query))
                                .collect();
                            // Enter launches the first result.
                            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                launch = matches.first().copied();
                            }
                            if matches.is_empty() {
                                ui.weak("No apps found");
                            }
                            ui.horizontal_wrapped(|ui| {
                                for kind in matches {
                                    if start_tile(ui, kind) {
                                        launch = Some(kind);
                                    }
                                }
                            });

                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("User").small());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        // A web page can't close itself.
                                        if !platform::DEMO && ui.button("Shut down").clicked() {
                                            shut_down = true;
                                        }
                                    },
                                );
                            });
                        });
                });
            self.start_menu_rect = Some(area.response.rect);
        }

        if let Some(kind) = launch {
            self.show_app(kind);
            self.start_open = false;
        }
        if shut_down {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if escape {
            self.start_open = false;
        }
        // Clicking outside the Start menu (and not on its button) closes it.
        if pressed && self.start_open {
            if let Some(p) = pointer {
                let in_menu = self.start_menu_rect.is_some_and(|r| r.contains(p));
                let on_button = self.start_button_rect.is_some_and(|r| r.contains(p));
                if !in_menu && !on_button {
                    self.start_open = false;
                }
            }
        }

        // Keep the clock and live stats ticking.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

fn create_app(cc: &eframe::CreationContext<'_>) -> Box<dyn eframe::App> {
    let mut desktop = Desktop::default();
    if let Some(storage) = cc.storage {
        desktop.prefs = Prefs::load(storage);
    }
    Box::new(desktop)
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Oxide Desktop"),
        ..Default::default()
    };
    eframe::run_native(
        "Oxide Desktop",
        options,
        Box::new(|cc| Ok(create_app(cc))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    wasm_bindgen_futures::spawn_local(async {
        let document = eframe::web_sys::window()
            .and_then(|w| w.document())
            .expect("the page has a document");
        let canvas = document
            .get_element_by_id("oxide_canvas")
            .and_then(|c| c.dyn_into::<eframe::web_sys::HtmlCanvasElement>().ok())
            .expect("index.html has the canvas");
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(create_app(cc))),
            )
            .await;
        // Clear the loading message, or explain what went wrong.
        if let Some(status) = document.get_element_by_id("status") {
            match result {
                Ok(()) => status.remove(),
                Err(_) => status.set_text_content(Some(
                    "Oxide Desktop could not start. It needs a browser with WebGL.",
                )),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn run(keys: &[&str]) -> String {
        let mut c = Calc::new();
        for k in keys {
            c.press(k);
        }
        c.display
    }

    #[test]
    fn mix_returns_endpoints() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
    }

    #[test]
    fn app_names_are_unique() {
        let names: Vec<&str> = AppKind::ALL.iter().map(|k| k.name()).collect();
        for (i, n) in names.iter().enumerate() {
            assert!(!names[i + 1..].contains(n));
        }
    }

    #[test]
    fn bring_to_front_moves_window_to_end() {
        let mut d = Desktop::default();
        d.open_app(AppKind::Notepad);
        d.open_app(AppKind::Settings);
        d.bring_to_front(0);
        assert_eq!(d.windows.last().unwrap().kind, AppKind::Notepad);
    }

    #[test]
    fn toggle_minimises_topmost_then_restores() {
        let mut d = Desktop::default();
        d.open_app(AppKind::About);
        d.toggle_app(AppKind::About);
        assert!(d.windows[0].minimized);
        d.toggle_app(AppKind::About);
        assert!(!d.windows[0].minimized);
        assert_eq!(d.windows.len(), 1);
    }

    #[test]
    fn maximise_then_restore_returns_to_original_rect() {
        let mut d = Desktop::default();
        d.open_app(AppKind::Notepad);
        let work = Vec2::new(1280.0, 748.0);
        let (pos, size) = (d.windows[0].pos, d.windows[0].size);

        toggle_maximize(&mut d.windows[0], work);
        assert!(d.windows[0].maximized());
        assert_eq!(d.windows[0].pos, Pos2::ZERO);
        assert_eq!(d.windows[0].size, work);

        toggle_maximize(&mut d.windows[0], work);
        assert!(!d.windows[0].maximized());
        assert_eq!(d.windows[0].pos, pos);
        assert_eq!(d.windows[0].size, size);
    }

    #[test]
    fn calc_basic_arithmetic() {
        assert_eq!(run(&["2", "+", "3", "="]), "5");
        assert_eq!(run(&["7", "-", "1", "0", "="]), "-3");
        assert_eq!(run(&["6", "*", "7", "="]), "42");
        assert_eq!(run(&["8", "/", "4", "="]), "2");
    }

    #[test]
    fn calc_chains_operators_left_to_right() {
        // 2 * 3 + 4 = 10
        assert_eq!(run(&["2", "*", "3", "+", "4", "="]), "10");
    }

    #[test]
    fn calc_decimals_and_clear() {
        assert_eq!(run(&["1", ".", "5", "+", "1", ".", "2", "5", "="]), "2.75");
        assert_eq!(run(&["9", "9", "C"]), "0");
    }

    #[test]
    fn calc_divide_by_zero_is_error_until_cleared() {
        assert_eq!(run(&["1", "/", "0", "="]), "Error");
        assert_eq!(run(&["1", "/", "0", "=", "C"]), "0");
        assert_eq!(run(&["1", "/", "0", "=", "5"]), "5");
    }

    #[test]
    fn calc_leading_zero_is_replaced() {
        assert_eq!(run(&["0", "0", "7"]), "7");
    }

    #[test]
    fn calc_backspace_edits_input_but_not_results() {
        assert_eq!(run(&["1", "2", "<"]), "1");
        assert_eq!(run(&["1", "<"]), "0");
        assert_eq!(run(&["4", "2", "+", "1", "=", "<"]), "43");
    }

    #[test]
    fn snap_zones_cover_edges_and_corners() {
        let work = Vec2::new(1000.0, 700.0);
        let at = |x, y| Snap::at(Pos2::new(x, y), work);
        assert_eq!(at(500.0, 2.0), Some(Snap::Maximized));
        assert_eq!(at(2.0, 350.0), Some(Snap::Left));
        assert_eq!(at(998.0, 350.0), Some(Snap::Right));
        assert_eq!(at(2.0, 5.0), Some(Snap::TopLeft));
        assert_eq!(at(998.0, 695.0), Some(Snap::BottomRight));
        assert_eq!(at(500.0, 350.0), None);
        assert_eq!(at(500.0, 699.0), None);
    }

    #[test]
    fn notepad_never_overwrites_without_a_second_confirmation() {
        let dir = TempDir::new("overwrite");
        let path = dir.0.join("a.txt");
        fs::write(&path, "original").unwrap();
        let mut np = Notepad::new("");
        np.text = "new".to_owned();
        np.ask_path(true);
        np.prompt.as_mut().unwrap().input = path.display().to_string();
        np.submit_path();
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        np.submit_path();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(!np.dirty());
    }

    #[test]
    fn failed_open_or_save_keeps_the_document() {
        let dir = TempDir::new("failed");
        let mut np = Notepad::new("");
        np.text = "precious".to_owned();
        np.load(dir.0.join("missing.txt"));
        assert_eq!(np.text, "precious");
        np.confirm = Some(After::Close);
        np.write_to(dir.0.join("no/such/folder.txt"));
        assert!(np.dirty());
        assert_eq!(np.ready, None);
    }

    #[test]
    fn binary_files_are_refused() {
        let dir = TempDir::new("binary");
        let path = dir.0.join("x.bin");
        fs::write(&path, [1, 0, 2]).unwrap();
        assert!(read_text(&path).is_err());
        assert!(read_text(&dir.0).is_err());
    }

    #[derive(Default)]
    struct FakeStorage(std::collections::HashMap<String, String>);

    impl eframe::Storage for FakeStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn settings_survive_a_restart_and_ignore_junk() {
        use eframe::Storage as _;
        let mut storage = FakeStorage::default();
        assert_eq!(Prefs::load(&storage), Prefs::default());
        let prefs = Prefs {
            dark: false,
            accent: 3,
            wallpaper: Wallpaper::Aurora,
        };
        prefs.store(&mut storage);
        assert_eq!(Prefs::load(&storage), prefs);

        storage.set_string("accent", "Plaid".to_owned());
        storage.set_string("wallpaper", String::new());
        let loaded = Prefs::load(&storage);
        assert_eq!((loaded.accent, loaded.wallpaper), (0, Wallpaper::Dusk));
    }

    #[test]
    fn file_kinds_come_from_extensions() {
        assert_eq!(FileKind::of("photos.zip", true), FileKind::Folder);
        assert_eq!(FileKind::of("main.rs", false), FileKind::Code);
        assert_eq!(FileKind::of("CAT.JPG", false), FileKind::Image);
        assert_eq!(FileKind::of("backup.tar.gz", false), FileKind::Archive);
        assert_eq!(FileKind::of(".bashrc", false), FileKind::Other);
    }

    #[test]
    fn task_manager_lists_processes_but_not_threads() {
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("oxide-thread".to_owned())
            .spawn(move || wait.recv())
            .unwrap();
        let procs = platform::Stats::new().processes();
        assert!(procs.iter().any(|(name, _)| name.starts_with("oxide")));
        assert!(procs.iter().all(|(name, _)| name != "oxide-thread"));
        drop(stop);
        let _ = thread.join().unwrap();
    }

    #[test]
    fn graph_history_keeps_only_the_last_minute() {
        let mut h = VecDeque::new();
        for i in 0..HISTORY + 5 {
            push_sample(&mut h, i as f32 / 100.0);
        }
        assert_eq!(h.len(), HISTORY);
        assert_eq!(h[0], 0.05);
        push_sample(&mut h, 7.0);
        assert_eq!(h.back(), Some(&1.0));
    }

    // ---- Whole-desktop tests, driven by simulated input ----------------------

    /// A folder that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("oxide-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const WORK: Vec2 = Vec2 {
        x: 1280.0,
        y: 800.0 - TASKBAR_H,
    };

    struct Harness {
        ctx: egui::Context,
        d: Desktop,
        time: f64,
    }

    impl Harness {
        fn new(apps: &[AppKind]) -> Self {
            let mut d = Desktop::default();
            for kind in apps {
                d.open_app(*kind);
            }
            let mut h = Self {
                ctx: egui::Context::default(),
                d,
                time: 0.0,
            };
            h.frame(vec![]);
            h.frame(vec![]);
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            // Slow enough that separate clicks are not taken for double-clicks.
            self.time += 0.2;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let Self { ctx, d, .. } = self;
            ctx.run(input, |ctx| d.show(ctx))
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }

        fn click(&mut self, pos: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.button(pos, true);
            self.button(pos, false);
            self.frame(vec![]);
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.button(from, true);
            self.frame(vec![egui::Event::PointerMoved(from + (to - from) * 0.5)]);
            self.frame(vec![egui::Event::PointerMoved(to)]);
            self.button(to, false);
            self.frame(vec![]);
        }

        fn window(&self, kind: AppKind) -> &AppWindow {
            self.d.windows.iter().find(|w| w.kind == kind).unwrap()
        }

        fn title_bar(&self, kind: AppKind) -> Pos2 {
            self.window(kind).pos + Vec2::new(100.0, 16.0)
        }

        fn close_button(&self, kind: AppKind) -> Pos2 {
            let w = self.window(kind);
            w.pos + Vec2::new(w.size.x - 20.0, 16.0)
        }
    }

    #[test]
    fn dragging_to_the_left_edge_snaps_and_dragging_away_restores() {
        let mut h = Harness::new(&[AppKind::About]);
        let size = h.window(AppKind::About).size;
        h.drag(h.title_bar(AppKind::About), Pos2::new(1.0, 400.0));
        let w = h.window(AppKind::About);
        assert_eq!(w.snap, Some(Snap::Left));
        assert_eq!(w.size, Vec2::new(WORK.x / 2.0, WORK.y));

        h.drag(h.title_bar(AppKind::About), Pos2::new(600.0, 300.0));
        let w = h.window(AppKind::About);
        assert_eq!(w.snap, None);
        assert_eq!(w.size, size);
        assert!(Rect::from_min_size(w.pos, w.size).contains(Pos2::new(600.0, 300.0)));
    }

    #[test]
    fn dragged_window_follows_the_pointer_and_stays_reachable() {
        let mut h = Harness::new(&[AppKind::About]);
        let start = h.window(AppKind::About).pos;
        let bar = h.title_bar(AppKind::About);
        h.drag(bar, bar + Vec2::new(200.0, 150.0));
        assert_eq!(h.window(AppKind::About).pos, start + Vec2::new(200.0, 150.0));

        h.drag(h.title_bar(AppKind::About), Pos2::new(700.0, 799.0));
        assert!(h.window(AppKind::About).pos.y <= WORK.y - HEADER_H);
    }

    #[test]
    fn typing_goes_to_the_calculator_only_when_it_is_in_front() {
        let text = |s: &str| vec![egui::Event::Text(s.to_owned())];
        let mut h = Harness::new(&[AppKind::About, AppKind::Calculator]);
        h.frame(text("12+3="));
        assert_eq!(h.d.calc.display, "15");
        h.d.show_app(AppKind::About);
        h.frame(text("9"));
        assert_eq!(h.d.calc.display, "15");
    }

    #[test]
    fn closing_notepad_asks_only_when_there_are_unsaved_changes() {
        let mut h = Harness::new(&[AppKind::Notepad]);
        h.d.notepad.text.push_str("unsaved");
        h.click(h.close_button(AppKind::Notepad));
        assert_eq!(h.d.notepad.confirm, Some(After::Close));
        assert_eq!(h.d.windows.len(), 1);

        h.d.notepad.confirm = None;
        h.d.notepad.saved = h.d.notepad.text.clone();
        h.click(h.close_button(AppKind::Notepad));
        assert!(h.d.windows.is_empty());
    }

    #[test]
    fn quitting_with_unsaved_changes_is_cancelled() {
        let mut h = Harness::new(&[AppKind::Notepad]);
        h.d.notepad.text.push_str("unsaved");
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let Harness { ctx, d, .. } = &mut h;
        let out = ctx.run(input, |ctx| d.show(ctx));
        let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert_eq!(h.d.notepad.confirm, Some(After::Quit));
    }

    #[test]
    fn clicking_explorer_rows_enters_folders_and_opens_files() {
        let dir = TempDir::new("rows");
        fs::create_dir(dir.0.join("sub")).unwrap();
        fs::write(dir.0.join("sub/note.txt"), "from a click").unwrap();
        let mut h = Harness::new(&[AppKind::Explorer]);
        h.d.explorer.path = dir.0.clone();
        h.d.explorer.refresh();
        h.frame(vec![]);
        // Title bar, toolbar and separator sit above the first row.
        let first_row = h.window(AppKind::Explorer).pos + Vec2::new(120.0, 84.0);
        h.click(first_row);
        assert_eq!(h.d.explorer.path, dir.0.join("sub"));
        h.click(first_row);
        assert_eq!(h.d.notepad.text, "from a click");
    }

    #[test]
    fn explorer_opens_text_files_in_notepad() {
        let dir = TempDir::new("explorer");
        let path = dir.0.join("hello.txt");
        fs::write(&path, "hi there").unwrap();
        let mut h = Harness::new(&[AppKind::Explorer]);
        h.d.open_file(path.clone());
        h.frame(vec![]);
        assert_eq!(h.d.notepad.text, "hi there");
        assert_eq!(h.d.notepad.path, Some(path));
        assert_eq!(h.d.top_app(), Some(AppKind::Notepad));
    }

    #[test]
    fn start_menu_search_launches_first_match_on_enter() {
        let mut h = Harness::new(&[]);
        let start = h.d.start_button_rect.unwrap().center();
        h.click(start);
        assert!(h.d.start_open);
        h.frame(vec![egui::Event::Text("calc".to_owned())]);
        assert_eq!(h.d.search, "calc");
        h.frame(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        h.frame(vec![]);
        assert_eq!(h.d.top_app(), Some(AppKind::Calculator));
        assert!(!h.d.start_open);
    }
}
