//! A Windows 11-style desktop shell written in Rust with egui/eframe.
//!
//! Features:
//! - gradient wallpaper with desktop icons (double-click to open)
//! - centred taskbar with Start button, app icons and a live clock
//! - Start menu with search, app launcher and "Shut down"
//! - app windows: drag by title bar, resize from the corner grip,
//!   minimise / maximise / close buttons, double-click title to maximise
//! - apps: Notepad, Calculator, File Explorer, Task Manager, Settings, About
//! - dark / light theme (Settings app)

use chrono::Local;
use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Id, Margin, Pos2, Rect, RichText, Rounding, ScrollArea,
    Sense, Stroke, TextEdit, Vec2, Visuals,
};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sysinfo::System;

const ACCENT: Color32 = Color32::from_rgb(0, 120, 212);
const TASKBAR_H: f32 = 52.0;
const SLOT: f32 = 40.0;
const GAP: f32 = 6.0;
const BANDS: usize = 64;
const HEADER_H: f32 = 32.0;
const CAPTION_W: f32 = 46.0;
const MIN_WIN: Vec2 = Vec2 { x: 260.0, y: 200.0 };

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
            p.rect_filled(r, round, ACCENT);
            p.rect_filled(at(0.25, 0.18, 0.5, 0.64), 2.0, white);
            for i in 0..3 {
                p.rect_filled(at(0.33, 0.36 + i as f32 * 0.14, 0.34, 0.05), 0.0, ACCENT);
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
            p.rect_filled(r, round, ACCENT);
            let c = r.center();
            let s = r.width();
            p.circle_filled(c, s * 0.32, white);
            p.text(c, Align2::CENTER_CENTER, "i", FontId::proportional(s * 0.5), ACCENT);
        }
    }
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

    /// Handles one button label: digits, ".", "+", "-", "*", "/", "=" or "C".
    fn press(&mut self, key: &str) {
        match key {
            "C" => *self = Self::new(),
            "=" => self.equals(),
            "+" => self.operator('+'),
            "-" => self.operator('-'),
            "*" => self.operator('*'),
            "/" => self.operator('/'),
            "." => self.dot(),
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

fn calculator_ui(ui: &mut egui::Ui, calc: &mut Calc) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(calc.display.as_str()).size(28.0).strong());
    });
    ui.add_space(8.0);

    let rows = [
        ["7", "8", "9", "/"],
        ["4", "5", "6", "*"],
        ["1", "2", "3", "-"],
        ["0", ".", "C", "+"],
    ];
    egui::Grid::new("calc_grid")
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for row in rows {
                for key in row {
                    if ui.add_sized([56.0, 44.0], egui::Button::new(key)).clicked() {
                        calc.press(key);
                    }
                }
                ui.end_row();
            }
        });
    if ui
        .add_sized([242.0, 44.0], egui::Button::new("="))
        .clicked()
    {
        calc.press("=");
    }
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
        match fs::read_dir(&self.path) {
            Ok(rd) => {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    self.entries.push((name, is_dir));
                }
                self.entries.sort_by(|a, b| {
                    b.1.cmp(&a.1)
                        .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                });
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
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

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn explorer_ui(ui: &mut egui::Ui, ex: &mut Explorer) {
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

    let mut enter: Option<String> = None;
    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        for (name, is_dir) in &ex.entries {
            let label = if *is_dir {
                format!("[DIR]  {name}")
            } else {
                format!("        {name}")
            };
            if ui.selectable_label(false, label).clicked() && *is_dir {
                enter = Some(name.clone());
            }
        }
    });
    if let Some(name) = enter {
        ex.enter(&name);
    }
}

// ---------------------------------------------------------------------------
// Task Manager
// ---------------------------------------------------------------------------

struct TaskMgr {
    sys: System,
    last: Instant,
}

impl TaskMgr {
    fn new() -> Self {
        let mut t = Self {
            sys: System::new_all(),
            last: Instant::now(),
        };
        t.refresh();
        t
    }

    fn refresh(&mut self) {
        self.sys.refresh_cpu();
        self.sys.refresh_memory();
        self.sys.refresh_processes();
        self.last = Instant::now();
    }
}

fn tasks_ui(ui: &mut egui::Ui, tm: &TaskMgr) {
    let sys = &tm.sys;

    let cpu = sys.global_cpu_info().cpu_usage();
    ui.label(format!("CPU: {cpu:.0}%"));
    ui.add(egui::ProgressBar::new(cpu / 100.0).desired_width(f32::INFINITY));

    let total = sys.total_memory() as f64;
    let used = sys.used_memory() as f64;
    let frac = if total > 0.0 { (used / total) as f32 } else { 0.0 };
    ui.label(format!(
        "Memory: {:.1} / {:.1} GB",
        used / 1_073_741_824.0,
        total / 1_073_741_824.0
    ));
    ui.add(egui::ProgressBar::new(frac).desired_width(f32::INFINITY));

    ui.add_space(6.0);
    let mut procs: Vec<_> = sys.processes().values().collect();
    procs.sort_by_key(|p| std::cmp::Reverse(p.memory()));
    ui.label(format!("Processes: {}", procs.len()));

    ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("proc_grid")
            .striped(true)
            .spacing([24.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Name").strong());
                ui.label(RichText::new("Memory").strong());
                ui.end_row();
                for p in procs.iter().take(15) {
                    ui.label(p.name());
                    ui.label(format!("{:.1} MB", p.memory() as f64 / 1_048_576.0));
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

struct AppWindow {
    kind: AppKind,
    open: bool,
    minimized: bool,
    maximized: bool,
    pos: Pos2,
    size: Vec2,
    /// Position and size to return to when un-maximising.
    restore: (Pos2, Vec2),
    text: String,
}

/// Maximises a window to fill `work`, or restores its previous rectangle.
fn toggle_maximize(w: &mut AppWindow, work: Vec2) {
    if w.maximized {
        w.maximized = false;
        w.pos = w.restore.0;
        w.size = w.restore.1;
    } else {
        w.restore = (w.pos, w.size);
        w.pos = Pos2::ZERO;
        w.size = work;
        w.maximized = true;
    }
}

struct Desktop {
    windows: Vec<AppWindow>,
    start_open: bool,
    search: String,
    dark_mode: bool,
    start_button_rect: Option<Rect>,
    start_menu_rect: Option<Rect>,
    calc: Calc,
    explorer: Explorer,
    tasks: TaskMgr,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            start_open: false,
            search: String::new(),
            dark_mode: true,
            start_button_rect: None,
            start_menu_rect: None,
            calc: Calc::new(),
            explorer: Explorer::new(),
            tasks: TaskMgr::new(),
        }
    }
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
        let n = self.windows.len() as f32;
        let text = match kind {
            AppKind::Notepad => "Welcome to Notepad!\n".to_owned(),
            _ => String::new(),
        };
        let pos = Pos2::new(120.0 + 32.0 * n, 70.0 + 32.0 * n);
        let size = kind.default_size();
        self.windows.push(AppWindow {
            kind,
            open: true,
            minimized: false,
            maximized: false,
            pos,
            size,
            restore: (pos, size),
            text,
        });
    }

    fn bring_to_front(&mut self, i: usize) {
        let w = self.windows.remove(i);
        self.windows.push(w);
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
                } else if i + 1 == self.windows.len() {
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
        // Theme (applied every frame so the Settings toggle takes effect immediately).
        let mut visuals = if self.dark_mode {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.window_rounding = Rounding::same(10.0);
        visuals.selection.bg_fill = ACCENT;
        ctx.set_visuals(visuals);

        // Only sample system stats while the Task Manager is open, once a second.
        let tasks_open = self
            .windows
            .iter()
            .any(|w| w.kind == AppKind::Tasks && w.open && !w.minimized);
        if tasks_open && self.tasks.last.elapsed() >= Duration::from_secs(1) {
            self.tasks.refresh();
        }

        let dark = self.dark_mode;
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.screen_rect();
        // Area above the taskbar, used when maximising windows.
        let work = Vec2::new(screen.width(), screen.height() - TASKBAR_H);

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
                    ui.painter().rect_filled(sq, 1.0, ACCENT);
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
                            ACCENT,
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
        }
        if let Some(kind) = taskbar_app {
            self.toggle_app(kind);
        }

        // ---- Desktop: wallpaper and icons -----------------------------------
        egui::CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let top = if dark {
                    Color32::from_rgb(12, 40, 92)
                } else {
                    Color32::from_rgb(120, 170, 230)
                };
                let bottom = if dark {
                    Color32::from_rgb(90, 30, 110)
                } else {
                    Color32::from_rgb(230, 150, 200)
                };
                for i in 0..BANDS {
                    let t0 = i as f32 / BANDS as f32;
                    let t1 = (i + 1) as f32 / BANDS as f32;
                    let r = Rect::from_min_max(
                        Pos2::new(area.left(), area.top() + area.height() * t0),
                        Pos2::new(area.right(), area.top() + area.height() * t1 + 1.0),
                    );
                    ui.painter().rect_filled(r, 0.0, mix(top, bottom, t0));
                }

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
                    ui.painter().text(
                        Pos2::new(r.center().x, r.bottom() - 10.0),
                        Align2::CENTER_CENTER,
                        kind.name(),
                        FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                    if resp.double_clicked() {
                        desktop_app = Some(*kind);
                    }
                }
            });

        if let Some(kind) = desktop_app {
            self.show_app(kind);
        }

        // ---- App windows -----------------------------------------------------
        let mut focus: Option<usize> = None;
        for (i, w) in self.windows.iter_mut().enumerate() {
            if w.minimized {
                continue;
            }
            let kind = w.kind;
            let id = Id::new(("app_window", kind.name()));
            let mut minimize = false;
            let mut close = false;
            let mut toggle_max = false;

            let resp = egui::Area::new(id)
                .order(egui::Order::Middle)
                .fixed_pos(w.pos)
                .show(ctx, |ui| {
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
                            ui.painter().text(
                                Pos2::new(header.left() + 38.0, header.center().y),
                                Align2::LEFT_CENTER,
                                kind.name(),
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
                            if !w.maximized && header_resp.dragged() {
                                w.pos += header_resp.drag_delta();
                                w.pos.x = w.pos.x.max(0.0);
                                w.pos.y = w.pos.y.max(0.0);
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
                                w.maximized,
                            ) {
                                minimize = true;
                            }
                            if caption_button(
                                ui,
                                max_rect,
                                Id::new(("cap_max", kind.name())),
                                Caption::Maximize,
                                w.maximized,
                            ) {
                                toggle_max = true;
                            }
                            if caption_button(
                                ui,
                                close_rect,
                                Id::new(("cap_close", kind.name())),
                                Caption::Close,
                                w.maximized,
                            ) {
                                close = true;
                            }

                            // Content area below the title bar.
                            // The cursor sits just below the title bar at this point.
                            ui.allocate_ui(Vec2::new(w.size.x, w.size.y - HEADER_H), |ui| {
                                Frame::none()
                                    .inner_margin(Margin::same(10.0))
                                    .show(ui, |ui| match kind {
                                        AppKind::Notepad => {
                                            ui.add(
                                                TextEdit::multiline(&mut w.text)
                                                    .desired_width(f32::INFINITY)
                                                    .desired_rows(16),
                                            );
                                        }
                                        AppKind::Calculator => calculator_ui(ui, &mut self.calc),
                                        AppKind::Explorer => {
                                            explorer_ui(ui, &mut self.explorer)
                                        }
                                        AppKind::Tasks => tasks_ui(ui, &self.tasks),
                                        AppKind::Settings => {
                                            ui.heading("Settings");
                                            ui.checkbox(&mut self.dark_mode, "Dark mode");
                                            ui.label("Accent colour: #0078D4");
                                        }
                                        AppKind::About => {
                                            ui.heading("Win11-RS");
                                            ui.label(
                                                "A Windows 11-style desktop shell written in Rust with egui.",
                                            );
                                        }
                                    });
                            });

                            // Resize grip in the bottom-right corner.
                            if !w.maximized {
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
                w.open = false;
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
                            ui.add(
                                TextEdit::singleline(&mut self.search)
                                    .hint_text("Type here to search")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(10.0);
                            ui.label(RichText::new("Pinned").strong());

                            let query = self.search.to_lowercase();
                            ui.horizontal_wrapped(|ui| {
                                for kind in AppKind::ALL
                                    .iter()
                                    .filter(|k| k.name().to_lowercase().contains(query.as_str()))
                                {
                                    if ui
                                        .add_sized([110.0, 56.0], egui::Button::new(kind.name()))
                                        .clicked()
                                    {
                                        launch = Some(*kind);
                                    }
                                }
                            });

                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("User").small());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Shut down").clicked() {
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

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Win11-RS"),
        ..Default::default()
    };
    eframe::run_native(
        "Win11-RS",
        options,
        Box::new(|_cc| Ok(Box::new(Desktop::default()))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(d.windows[0].maximized);
        assert_eq!(d.windows[0].pos, Pos2::ZERO);
        assert_eq!(d.windows[0].size, work);

        toggle_maximize(&mut d.windows[0], work);
        assert!(!d.windows[0].maximized);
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
}
