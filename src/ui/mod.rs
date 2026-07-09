use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crossbeam_channel::{unbounded, Receiver, Sender};

use crate::app_state::{AppState, EngineCommand};
use crate::config::CaptureMode;
use crate::library::{self, ClipEntry};
use crate::tray::TrayHandle;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Capture,
    Library,
}

pub struct MainApp {
    state: Arc<AppState>,
    _tray: TrayHandle,
    tab: Tab,
    clip_seconds_slider: u32,

    // Library state
    clips: Vec<ClipEntry>,
    clips_dirty: bool,
    thumb_textures: HashMap<PathBuf, egui::TextureHandle>,
    thumb_in_flight: HashSet<PathBuf>,
    thumb_tx: Sender<(PathBuf, PathBuf)>, // (video_path, thumb_path) once generated
    thumb_rx: Receiver<(PathBuf, PathBuf)>,
}

impl MainApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, state: Arc<AppState>, tray: TrayHandle) -> Self {
        let clip_seconds_slider = state.config.read().unwrap().default_clip_seconds;
        let (thumb_tx, thumb_rx) = unbounded();
        Self {
            state,
            _tray: tray,
            tab: Tab::Capture,
            clip_seconds_slider,
            clips: Vec::new(),
            clips_dirty: true,
            thumb_textures: HashMap::new(),
            thumb_in_flight: HashSet::new(),
            thumb_tx,
            thumb_rx,
        }
    }

    fn refresh_clips(&mut self) {
        let output_dir = self.state.config.read().unwrap().output_dir.clone();
        self.clips = library::list_clips(&output_dir);
        self.clips_dirty = false;
    }

    /// Drains any thumbnails finished by background worker threads and
    /// uploads them as GPU textures for this frame.
    fn poll_thumbnail_results(&mut self, ctx: &egui::Context) {
        while let Ok((video_path, thumb_path)) = self.thumb_rx.try_recv() {
            self.thumb_in_flight.remove(&video_path);
            if let Some(texture) = load_texture_from_png(ctx, &thumb_path) {
                self.thumb_textures.insert(video_path, texture);
            }
        }
    }

    /// Kicks off background thumbnail generation for any visible clip
    /// that doesn't have one cached yet. Never blocks the UI thread.
    fn ensure_thumbnail(&mut self, clip: &ClipEntry) {
        if self.thumb_textures.contains_key(&clip.video_path) {
            return;
        }
        if self.thumb_in_flight.contains(&clip.video_path) {
            return;
        }

        let thumb_path = library::thumbnail_path_for(&clip.video_path);
        if thumb_path.exists() {
            let _ = self.thumb_tx.send((clip.video_path.clone(), thumb_path));
            self.thumb_in_flight.insert(clip.video_path.clone());
            return;
        }

        self.thumb_in_flight.insert(clip.video_path.clone());
        let video_path = clip.video_path.clone();
        let ffmpeg_path = self.state.config.read().unwrap().ffmpeg_path.clone();
        let tx = self.thumb_tx.clone();

        std::thread::spawn(move || {
            if library::generate_thumbnail(&ffmpeg_path, &video_path, &thumb_path) {
                let _ = tx.send((video_path, thumb_path));
            }
        });
    }
}

fn load_texture_from_png(ctx: &egui::Context, path: &PathBuf) -> Option<egui::TextureHandle> {
    let img = image::open(path).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img.into_raw();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    Some(ctx.load_texture(
        path.to_string_lossy(),
        color_image,
        egui::TextureOptions::default(),
    ))
}

const BG_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(18, 16, 24);
const BG_CONTENT: egui::Color32 = egui::Color32::from_rgb(10, 9, 13);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(24, 22, 30);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(150, 110, 255);
const TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(150, 148, 160);

impl eframe::App for MainApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.state.shutdown_requested.load(Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.state.window_visible.store(false, Ordering::SeqCst);
        }

        let should_be_visible = self.state.window_visible.load(Ordering::SeqCst);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(should_be_visible));
        if !should_be_visible {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }

        self.poll_thumbnail_results(ctx);
        if self.clips_dirty {
            self.refresh_clips();
        }

        let mut style = (*ctx.style()).clone();
        style.visuals.panel_fill = BG_CONTENT;
        style.visuals.window_fill = BG_CONTENT;
        ctx.set_style(style);

        egui::SidePanel::left("sidebar")
            .exact_width(190.0)
            .frame(egui::Frame::none().fill(BG_SIDEBAR).inner_margin(14.0))
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("february").size(20.0).strong());
                });
                ui.add_space(20.0);

                sidebar_nav_button(ui, &mut self.tab, Tab::Capture, "\u{23FA}  Capture");
                ui.add_space(4.0);
                if sidebar_nav_button(ui, &mut self.tab, Tab::Library, "\u{1F5C2}  My Library") {
                    self.clips_dirty = true;
                }

                ui.add_space(20.0);
                ui.separator();
                ui.add_space(10.0);

                let recording = self.state.recording_active.load(Ordering::SeqCst);
                let paused = !self.state.buffer_running.load(Ordering::SeqCst);
                let mode = self.state.config.read().unwrap().capture_mode;

                ui.label(egui::RichText::new("STATUS").small().color(TEXT_DIM));
                ui.add_space(4.0);
                let (dot_color, label) = if paused {
                    (egui::Color32::from_rgb(230, 180, 60), "Paused")
                } else if mode == CaptureMode::Always {
                    (egui::Color32::from_rgb(90, 220, 120), "Recording desktop")
                } else if recording {
                    (egui::Color32::from_rgb(90, 220, 120), "Recording (game detected)")
                } else {
                    (egui::Color32::from_rgb(120, 120, 130), "Idle")
                };
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, dot_color);
                    ui.label(egui::RichText::new(label).color(TEXT_DIM).small());
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_CONTENT).inner_margin(24.0))
            .show(ctx, |ui| match self.tab {
                Tab::Capture => self.draw_capture_tab(ui),
                Tab::Library => self.draw_library_tab(ui, ctx),
            });

        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn sidebar_nav_button(ui: &mut egui::Ui, current: &mut Tab, value: Tab, label: &str) -> bool {
    let selected = *current == value;
    let mut clicked = false;
    let text = egui::RichText::new(label).size(14.5);
    let button = egui::Button::new(text)
        .fill(if selected { ACCENT.linear_multiply(0.25) } else { egui::Color32::TRANSPARENT })
        .min_size(egui::vec2(ui.available_width(), 34.0))
        .frame(true);
    if ui.add(button).clicked() {
        *current = value;
        clicked = true;
    }
    clicked
}

impl MainApp {
    fn draw_capture_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Capture");
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Continuously buffers your screen so you can pull a clip after the fact.")
                .color(TEXT_DIM),
        );
        ui.add_space(20.0);

        egui::Frame::none()
            .fill(BG_CARD)
            .rounding(10.0)
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Clip length").strong());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut self.clip_seconds_slider, 5..=120).suffix("s"));
                });
                ui.add_space(10.0);
                if ui.add(egui::Button::new("Save Clip Now").fill(ACCENT)).clicked() {
                    let _ = self.state.cmd_tx.send(EngineCommand::SaveClip {
                        seconds: self.clip_seconds_slider,
                    });
                }
                if let Some(path) = self.state.last_clip_path.read().unwrap().clone() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!("Last clip: {}", path.display()))
                            .color(TEXT_DIM)
                            .small(),
                    );
                }
            });

        ui.add_space(16.0);

        egui::Frame::none()
            .fill(BG_CARD)
            .rounding(10.0)
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Recording mode").strong());
                ui.add_space(8.0);
                let mut cfg = self.state.config.read().unwrap().clone();
                let mut changed = false;
                ui.horizontal(|ui| {
                    changed |= ui
                        .radio_value(&mut cfg.capture_mode, CaptureMode::Always, "Always (records your screen even with no game open)")
                        .changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .radio_value(&mut cfg.capture_mode, CaptureMode::GameOnly, "Only while a listed game is focused (lower resource use)")
                        .changed();
                });
                if changed {
                    let _ = cfg.save();
                    *self.state.config.write().unwrap() = cfg;
                }
            });

        ui.add_space(16.0);
        ui.label(
            egui::RichText::new("Global hotkeys: Alt+F9 save clip \u{00B7} Alt+F10 pause/resume")
                .color(TEXT_DIM)
                .small(),
        );
        ui.label(
            egui::RichText::new("Closing this window minimizes to tray \u{2014} use the tray menu to exit.")
                .color(TEXT_DIM)
                .small(),
        );
    }

    fn draw_library_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.heading("My Library");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Open Folder").clicked() {
                    let dir = self.state.config.read().unwrap().output_dir.clone();
                    library::open_containing_folder(&dir);
                }
                if ui.button("Refresh").clicked() {
                    self.clips_dirty = true;
                }
            });
        });
        ui.add_space(14.0);

        if self.clips.is_empty() {
            ui.label(egui::RichText::new("No clips yet \u{2014} save one from the Capture tab.").color(TEXT_DIM));
            return;
        }

        let clips = self.clips.clone();
        for clip in &clips {
            self.ensure_thumbnail(clip);
        }

        let card_w = 220.0;
        let available = ui.available_width();
        let columns = ((available / (card_w + 14.0)).floor() as usize).max(1);

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("clip_grid")
                .num_columns(columns)
                .spacing(egui::vec2(14.0, 14.0))
                .show(ui, |ui| {
                    for (i, clip) in clips.iter().enumerate() {
                        egui::Frame::none()
                            .fill(BG_CARD)
                            .rounding(8.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.set_width(card_w);
                                let thumb_h = card_w * 9.0 / 16.0;

                                if let Some(tex) = self.thumb_textures.get(&clip.video_path) {
                                    let img = egui::Image::from_texture((tex.id(), tex.size_vec2()))
                                        .fit_to_exact_size(egui::vec2(card_w - 16.0, thumb_h))
                                        .rounding(6.0);
                                    ui.add(img);
                                } else {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(card_w - 16.0, thumb_h),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, 6.0, egui::Color32::from_rgb(30, 28, 38));
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "\u{2026}",
                                        egui::FontId::proportional(18.0),
                                        TEXT_DIM,
                                    );
                                }

                                ui.add_space(6.0);
                                ui.label(egui::RichText::new(&clip.name).small().strong());

                                ui.add_space(4.0);
                                if ui.small_button("Play").clicked() {
                                    library::open_with_default_player(&clip.video_path);
                                }
                            });

                        if (i + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                });
        });

        let _ = ctx;
    }
}
