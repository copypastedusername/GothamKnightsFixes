//! Installer window (egui). Dark Gotham palette, one amber accent, status colors only for status.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout,
    Margin, RichText, Sense, Stroke, Vec2,
};

use crate::install::{self, Features};
use crate::steam;

const BG: Color32 = Color32::from_rgb(11, 17, 29);
const CARD: Color32 = Color32::from_rgb(19, 27, 43);
const FIELD: Color32 = Color32::from_rgb(12, 18, 31);
const BORDER: Color32 = Color32::from_rgb(36, 48, 72);
const HOVER: Color32 = Color32::from_rgb(25, 35, 55);
const TEXT: Color32 = Color32::from_rgb(236, 240, 247);
const MUTED: Color32 = Color32::from_rgb(143, 155, 179);
const FAINT: Color32 = Color32::from_rgb(98, 110, 134);
const ACCENT: Color32 = Color32::from_rgb(232, 180, 74);
const ACCENT_HOVER: Color32 = Color32::from_rgb(242, 194, 96);
const ON_ACCENT: Color32 = Color32::from_rgb(20, 16, 6);
const OK: Color32 = Color32::from_rgb(76, 195, 138);
const ERR: Color32 = Color32::from_rgb(229, 72, 77);

const WIDTH: f32 = 720.0;
const HEIGHT: f32 = 756.0;
/// Extra window height while the details log is shown.
const DETAILS_HEIGHT: f32 = 150.0;

/// Fix rows: title, factual description.
const FIXES: [(&str, &str); 6] = [
    (
        "Camera: no lag",
        "The camera turns exactly with your mouse and stays close behind the hero.",
    ),
    (
        "Mouse: raw input",
        "The same mouse sensitivity in every situation, no mouse acceleration.",
    ),
    (
        "Running: turn and stop",
        "Sharper turns while running; the hero stops as soon as you release the keys.",
    ),
    (
        "Running: 180-degree turn",
        "Turning back while running happens almost instantly, no long pause.",
    ),
    (
        "Batcycle: speed",
        "Your Batcycle is 15% faster and accelerates harder. Teammates are not affected.",
    ),
    (
        "UE4SS console",
        "A log window opens next to the game, so you can see that the mod is running.",
    ),
];

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Neutral,
    Good,
    Warn,
    Bad,
}

impl Tone {
    fn color(self) -> Color32 {
        match self {
            Tone::Neutral => FAINT,
            Tone::Good => OK,
            Tone::Warn => ACCENT,
            Tone::Bad => ERR,
        }
    }
}

pub struct App {
    path: String,
    loaded_for: Option<PathBuf>,
    picks: [bool; 6],
    installed: bool,
    status: (Tone, String),
    result: Option<(Tone, String)>,
    log: Vec<String>,
    show_details: bool,
}

impl App {
    fn new() -> Self {
        let mut app = Self {
            path: String::new(),
            loaded_for: None,
            picks: [true; 6],
            installed: false,
            status: (Tone::Neutral, String::new()),
            result: None,
            log: Vec::new(),
            show_details: false,
        };
        app.detect();
        app
    }

    fn features(&self) -> Features {
        let p = self.picks;
        Features {
            camera: p[0],
            mouse: p[1],
            movement: p[2],
            turn180: p[3],
            bike: p[4],
            console: p[5],
        }
    }

    fn game_dir(&self) -> Result<PathBuf, String> {
        steam::normalize_game_dir(Path::new(self.path.trim()))
    }

    fn refresh(&mut self) {
        match self.game_dir() {
            Ok(win64) => {
                self.installed = install::load_state(&win64).is_some();
                let line = install::launch_status(&win64);
                let tone = if !self.installed {
                    Tone::Neutral
                } else if line.contains("loaded at the last") {
                    Tone::Good
                } else if line.contains("did not load") {
                    Tone::Bad
                } else {
                    Tone::Warn
                };
                self.status = (tone, line);
                if self.loaded_for.as_deref() != Some(win64.as_path()) {
                    let f = install::installed_features(&win64);
                    self.picks = [f.camera, f.mouse, f.movement, f.turn180, f.bike, f.console];
                    self.loaded_for = Some(win64);
                }
            }
            Err(_) => {
                self.installed = false;
                self.status = (Tone::Neutral, "Select the Gotham Knights folder".into());
            }
        }
    }

    fn detect(&mut self) {
        match steam::find_game_dirs().into_iter().next() {
            Some(d) => {
                self.path = d.display().to_string();
                self.log.push(format!("Found via Steam: {}", d.display()));
            }
            None => self.log.push("Steam: Gotham Knights not found".into()),
        }
        self.refresh();
    }

    fn browse(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Gotham Knights folder")
            .pick_folder()
        {
            match steam::normalize_game_dir(&dir) {
                Ok(win64) => self.path = win64.display().to_string(),
                Err(e) => self.result = Some((Tone::Bad, e)),
            }
            self.refresh();
        }
    }

    fn run(&mut self, uninstall: bool) {
        let features = self.features();
        let mut lines = Vec::new();
        let result = self.game_dir().and_then(|dir| {
            let mut log = |m: &str| lines.push(m.trim().to_string());
            if uninstall {
                install::uninstall(&dir, &mut log)
            } else {
                install::install(&dir, &features, &mut log)
            }
        });
        self.log.extend(lines);
        self.result = Some(match result {
            Ok(()) if uninstall => (Tone::Good, "Removed. The game is back to stock.".into()),
            Ok(()) => (Tone::Good, "Installed. Start the game to apply.".into()),
            Err(e) => {
                self.log.push(format!("Error: {e}"));
                (Tone::Bad, e)
            }
        });
        self.loaded_for = None;
        self.refresh();
    }

    fn open_tune(&mut self) {
        let Ok(dir) = self.game_dir() else { return };
        let tune = dir.join("Mods").join(install::MOD_NAME).join("tune.txt");
        if let Err(e) = std::process::Command::new("notepad.exe").arg(&tune).spawn() {
            self.result = Some((Tone::Bad, e.to_string()));
        }
    }
}

// ---------------------------------------------------------------------------- widgets
fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(FontId::new(15.0, semibold()))
            .color(TEXT),
    );
}

fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

fn button(ui: &mut egui::Ui, text: &str, primary: bool, enabled: bool, width: f32) -> bool {
    let (fill, ink, stroke) = if primary {
        (ACCENT, ON_ACCENT, Stroke::NONE)
    } else {
        (CARD, TEXT, Stroke::new(1.0, BORDER))
    };
    let label = RichText::new(text)
        .font(FontId::new(
            14.0,
            if primary {
                semibold()
            } else {
                FontFamily::Proportional
            },
        ))
        .color(ink);
    let b = egui::Button::new(label)
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(width, 36.0));
    ui.add_enabled(enabled, b).clicked()
}

/// Toggle switch (amber when on) drawn in an allocated rect.
fn paint_switch(ui: &egui::Ui, rect: egui::Rect, on: bool) {
    let how_on = ui.ctx().animate_bool(
        egui::Id::new(rect.min.x as i32 * 10_000 + rect.min.y as i32),
        on,
    );
    let radius = rect.height() / 2.0;
    let track = if on { ACCENT } else { BORDER };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius as u8), track);
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    let knob = if on { ON_ACCENT } else { MUTED };
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, knob);
}

fn fix_row(ui: &mut egui::Ui, title: &str, note: &str, on: &mut bool) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 50.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), HOVER);
    }
    if resp.clicked() {
        *on = !*on;
    }
    let switch = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.center().y - 11.0),
        Vec2::new(40.0, 22.0),
    );
    paint_switch(ui, switch, *on);
    let x = switch.right() + 16.0;
    let painter = ui.painter();
    painter.text(
        egui::pos2(x, rect.top() + 7.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::new(14.5, semibold()),
        if *on { TEXT } else { MUTED },
    );
    painter.text(
        egui::pos2(x, rect.top() + 27.0),
        egui::Align2::LEFT_TOP,
        note,
        FontId::new(13.0, FontFamily::Proportional),
        MUTED,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
}

#[derive(Clone, Copy, PartialEq)]
enum WindowButton {
    Minimize,
    Close,
}

/// Title-bar button with a drawn glyph (no font icons): neutral hover, red hover for close.
fn window_button(ui: &mut egui::Ui, kind: WindowButton) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    let (bg, ink) = match (kind, hovered) {
        (WindowButton::Close, true) => (ERR, Color32::WHITE),
        (_, true) => (HOVER, TEXT),
        _ => (Color32::TRANSPARENT, MUTED),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    let c = rect.center();
    let stroke = Stroke::new(1.4, ink);
    match kind {
        WindowButton::Minimize => {
            painter.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], stroke);
        }
        WindowButton::Close => {
            painter.line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], stroke);
            painter.line_segment([c + Vec2::new(-4.5, 4.5), c + Vec2::new(4.5, -4.5)], stroke);
        }
    }
    resp.clicked()
}

fn status_line(ui: &mut egui::Ui, tone: Tone, text: &str) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, tone.color());
        ui.label(
            RichText::new(text)
                .size(13.0)
                .color(if tone == Tone::Neutral { MUTED } else { TEXT }),
        );
    });
}

// ---------------------------------------------------------------------------- layout
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin {
                        left: 24,
                        right: 24,
                        top: 14,
                        bottom: 20,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                self.header(ui);
                ui.add_space(14.0);
                self.folder_card(ui);
                ui.add_space(6.0);
                self.fixes_card(ui);
                ui.add_space(6.0);
                self.actions(ui);
                self.details(ui);
            });
    }
}

impl App {
    /// Custom title bar: the header is the drag area, our own minimize/close sit top-right.
    fn header(&self, ui: &mut egui::Ui) {
        let drag_rect =
            egui::Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 40.0));
        let drag = ui.interact(
            drag_rect,
            egui::Id::new("title_bar_drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Gotham Knights Fixes")
                            .font(FontId::new(24.0, semibold()))
                            .color(TEXT),
                    );
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .size(12.0)
                                    .color(MUTED),
                            );
                        });
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if window_button(ui, WindowButton::Close) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if window_button(ui, WindowButton::Minimize) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            });
        });
    }

    fn folder_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            section_title(ui, "Game folder");
            ui.add_space(2.0);
            let mut detect = false;
            let mut browse = false;
            let row = Vec2::new(ui.available_width(), 38.0);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                browse = button(ui, "Browse\u{2026}", false, true, 92.0);
                detect = button(ui, "Find", false, true, 72.0);
                let field = egui::TextEdit::singleline(&mut self.path)
                    .font(FontId::new(13.5, FontFamily::Proportional))
                    .text_color(TEXT)
                    .background_color(FIELD)
                    .margin(Margin::symmetric(10, 9))
                    .desired_width(ui.available_width());
                if ui.add(field).changed() {
                    self.refresh();
                }
            });
            if detect {
                self.detect();
            }
            if browse {
                self.browse();
            }
            let (tone, text) = self.status.clone();
            status_line(ui, tone, &text);
        });
    }

    fn fixes_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            section_title(ui, "Fixes");
            ui.label(RichText::new("Selected fixes are installed and always active. To remove one, switch it off and click Update.").size(12.5).color(MUTED));
            ui.add_space(2.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, (title, note)) in FIXES.iter().enumerate() {
                fix_row(ui, title, note, &mut self.picks[i]);
            }
        });
    }

    fn actions(&mut self, ui: &mut egui::Ui) {
        let installed = self.installed;
        let has_folder = self.game_dir().is_ok();
        let (mut go, mut remove, mut tune) = (false, false, false);
        ui.horizontal(|ui| {
            go = button(
                ui,
                if installed { "Update" } else { "Install" },
                true,
                has_folder,
                150.0,
            );
            remove = button(ui, "Uninstall", false, installed, 110.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let link = egui::Button::new(
                    RichText::new("Open tune.txt")
                        .size(13.5)
                        .color(if installed { ACCENT } else { FAINT }),
                )
                .frame(false);
                tune = ui.add_enabled(installed, link).clicked();
            });
        });
        if go {
            self.run(false);
        }
        if remove {
            self.run(true);
        }
        if tune {
            self.open_tune();
        }
        if let Some((tone, text)) = self.result.clone() {
            status_line(ui, tone, &text);
        }
    }

    /// "Show details" grows the window by the log height, so the log is never cut off.
    fn details(&mut self, ui: &mut egui::Ui) {
        let label = if self.show_details {
            "Hide details"
        } else {
            "Show details"
        };
        let toggle = egui::Button::new(RichText::new(label).size(13.0).color(MUTED)).frame(false);
        if ui.add(toggle).clicked() {
            self.show_details = !self.show_details;
            let h = if self.show_details {
                HEIGHT + DETAILS_HEIGHT
            } else {
                HEIGHT
            };
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(WIDTH, h)));
        }
        if !self.show_details {
            return;
        }
        egui::Frame::new()
            .fill(FIELD)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(DETAILS_HEIGHT - 44.0);
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.log.is_empty() {
                            ui.label(
                                RichText::new("No actions yet.")
                                    .font(FontId::monospace(12.0))
                                    .color(FAINT),
                            );
                        }
                        for line in &self.log {
                            ui.label(
                                RichText::new(line)
                                    .font(FontId::monospace(12.0))
                                    .color(MUTED),
                            );
                        }
                    });
            });
    }
}

// ---------------------------------------------------------------------------- setup
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let read = |name: &str| std::fs::read(Path::new("C:\\Windows\\Fonts").join(name)).ok();
    if let Some(regular) = read("segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), FontData::from_owned(regular).into());
        if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
            f.insert(0, "segoe".into());
        }
    }
    let semibold_file = read("seguisb.ttf");
    if let Some(sb) = semibold_file {
        fonts
            .font_data
            .insert("segoe-sb".into(), FontData::from_owned(sb).into());
    }
    let mut family = Vec::new();
    if fonts.font_data.contains_key("segoe-sb") {
        family.push("segoe-sb".to_string());
    }
    family.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(semibold(), family);
    ctx.set_fonts(fonts);
}

fn set_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = FIELD;
    v.override_text_color = None;
    v.selection.bg_fill = ACCENT.linear_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    ctx.set_visuals(v);
}

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!(
                "{} {}",
                install::APP_NAME,
                env!("CARGO_PKG_VERSION")
            ))
            .with_inner_size([WIDTH, HEIGHT])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_decorations(false)
            .with_icon(std::sync::Arc::new(egui::IconData::default())),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        install::APP_NAME,
        options,
        Box::new(|cc| {
            load_fonts(&cc.egui_ctx);
            set_style(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
    .map_err(|e| e.to_string())
}
