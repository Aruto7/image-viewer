#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, pos2, vec2, Color32, Key, Rect, Sense, ViewportCommand};
mod edit;
mod formats;
mod ui;

use image::{DynamicImage, ImageDecoder, ImageReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use formats::EXTS;
const SLIDE: Duration = Duration::from_secs(3);

/// Decoded image + original size (after EXIF orientation).
type Loaded = Result<(egui::ColorImage, [u32; 2]), String>;

/// Animated image: all frames in memory (capped), played by `update`.
struct Anim {
    frames: Vec<(egui::ColorImage, Duration)>,
    i: usize,
    next: Instant,
}

fn decode_raster(path: &Path, max: u32) -> Loaded {
    let run = || -> image::ImageResult<_> {
        let mut dec = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = dec.orientation()?;
        let mut img = DynamicImage::from_decoder(dec)?;
        img.apply_orientation(orientation);
        let size = [img.width(), img.height()];
        // Huge photos are downscaled to save RAM/VRAM.
        if img.width() > max || img.height() > max {
            img = img.thumbnail(max, max);
        }
        let rgba = img.into_rgba8();
        let dim = [rgba.width() as usize, rgba.height() as usize];
        Ok((egui::ColorImage::from_rgba_unmultiplied(dim, rgba.as_raw()), size))
    };
    run().map_err(|e| e.to_string())
}

struct Viewer {
    files: Vec<PathBuf>,
    index: usize,
    tx: Sender<PathBuf>,
    rx: Receiver<(PathBuf, Loaded)>,
    tex: Option<(egui::TextureHandle, [u32; 2])>,
    error: String,
    zoom: f32,
    fit: bool,
    pan: egui::Vec2,
    turns: usize,
    flip: bool,
    slideshow: Option<Instant>,
    fullscreen: bool,
    thumbs: ui::Thumbs,
    strip: bool,
    info: bool,
    edit: edit::State,
    anim: Option<Anim>,
    anim_tx: Sender<PathBuf>,
    anim_rx: Receiver<(PathBuf, Vec<(egui::ColorImage, Duration)>)>,
    trim_at: Option<Instant>,
}

impl Viewer {
    fn new(cc: &eframe::CreationContext) -> Self {
        ui::apply_style(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let max = 2560; // about screen size: bigger photos are downscaled to save RAM/VRAM
        let (tx, req_rx) = channel::<PathBuf>();
        let (res_tx, rx) = channel();
        // One worker thread: skips stale requests during fast browsing.
        std::thread::spawn(move || {
            while let Ok(mut path) = req_rx.recv() {
                while let Ok(newer) = req_rx.try_recv() {
                    path = newer;
                }
                let result = formats::decode(&path, max);
                if res_tx.send((path, result)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        // Second worker: animated GIF / WebP / APNG frames, loaded in the background.
        let ctx = cc.egui_ctx.clone();
        let (anim_tx, anim_req) = channel::<PathBuf>();
        let (anim_res, anim_rx) = channel();
        std::thread::spawn(move || {
            while let Ok(mut path) = anim_req.recv() {
                while let Ok(newer) = anim_req.try_recv() {
                    path = newer;
                }
                if let Some(frames) = formats::frames(&path) {
                    if anim_res.send((path, frames)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        });
        let mut app = Self {
            files: vec![], index: 0, tx, rx, tex: None, error: String::new(),
            zoom: 1.0, fit: true, pan: egui::Vec2::ZERO, turns: 0, flip: false,
            slideshow: None, fullscreen: false,
            thumbs: ui::Thumbs::new(cc.egui_ctx.clone()), strip: false, info: false,
            edit: edit::State::new(), anim: None, anim_tx, anim_rx, trim_at: None,
        };
        // Supports "Open with" from the file manager.
        if let Some(arg) = std::env::args_os().nth(1) {
            app.open(&cc.egui_ctx, PathBuf::from(arg));
        }
        app
    }

    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let dir = if path.is_dir() {
            path.clone()
        } else {
            match path.parent() {
                Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
                _ => PathBuf::from("."),
            }
        };
        self.files = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| EXTS.contains(&x.to_ascii_lowercase().as_str()))
            })
            .collect();
        self.files.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        self.index = self
            .files
            .iter()
            .position(|p| p.file_name() == path.file_name())
            .unwrap_or(0);
        self.load(ctx);
    }

    fn load(&mut self, ctx: &egui::Context) {
        self.tex = None; // free VRAM before decoding the next one
        self.error.clear();
        self.fit = true;
        self.pan = egui::Vec2::ZERO;
        self.turns = 0;
        self.flip = false;
        self.edit.reset();
        self.anim = None;
        if let Some(p) = self.files.get(self.index) {
            let _ = self.anim_tx.send(p.clone());
        }

        let title = match self.files.get(self.index) {
            Some(p) => {
                let _ = self.tx.send(p.clone());
                p.file_name().unwrap_or_default().to_string_lossy().into_owned()
            }
            None => "Image Viewer".into(),
        };
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
    }

    fn step(&mut self, ctx: &egui::Context, delta: isize) {
        if !self.files.is_empty() {
            let n = self.files.len() as isize;
            self.index = (self.index as isize + delta).rem_euclid(n) as usize;
            self.load(ctx);
        }
    }

    fn delete(&mut self, ctx: &egui::Context) {
        let Some(path) = self.files.get(self.index) else { return };
        match trash::delete(path) {
            Ok(()) => {
                self.files.remove(self.index);
                self.index = self.index.min(self.files.len().saturating_sub(1));
                self.load(ctx);
            }
            Err(e) => self.error = e.to_string(),
        }
    }

    fn zoom_by(&mut self, factor: f32, anchor: egui::Vec2) {
        let new = (self.zoom * factor).clamp(0.02, 32.0);
        self.pan = anchor - (anchor - self.pan) * (new / self.zoom);
        self.zoom = new;
        self.fit = false;
    }
}

impl eframe::App for Viewer {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok((path, frames)) = self.anim_rx.try_recv() {
            if self.files.get(self.index) == Some(&path) {
                let next = Instant::now() + frames[0].1;
                self.anim = Some(Anim { frames, i: 0, next });
            }
        }
        if let Some(a) = &mut self.anim {
            if Instant::now() >= a.next {
                a.i = (a.i + 1) % a.frames.len();
                if let Some((t, _)) = &mut self.tex {
                    t.set(a.frames[a.i].0.clone(), egui::TextureOptions::LINEAR);
                }
                a.next = Instant::now() + a.frames[a.i].1;
            }
            ctx.request_repaint_after(a.next.saturating_duration_since(Instant::now()));
        }

        while let Ok((path, result)) = self.rx.try_recv() {
            if self.files.get(self.index) != Some(&path) {
                continue;
            }
            match result {
                Ok((img, size)) => {
                    let tex = ctx.load_texture("img", img, egui::TextureOptions::LINEAR);
                    self.tex = Some((tex, size));
                    self.trim_at = Some(Instant::now() + Duration::from_millis(900));
                    if self.slideshow.is_some() {
                        self.slideshow = Some(Instant::now());
                    }
                }
                Err(e) => self.error = e,
            }
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.open(ctx, p);
        }

        let key = |k| ctx.input(|i| i.key_pressed(k));
        let mut open = key(Key::O);
        let mut delta: isize = 0;
        let mut rotate = key(Key::R);
        let mut flip = key(Key::H);
        let mut full = key(Key::F11) || key(Key::F);
        let mut save = false;
        let mut slide = key(Key::Space);
        let mut delete = key(Key::Delete);
        let mut fit = key(Key::Num0);
        let mut actual = key(Key::Num1);
        if key(Key::ArrowRight) { delta = 1; }
        if key(Key::ArrowLeft) { delta = -1; }
        if key(Key::Escape) && self.fullscreen { full = true; }

        if key(Key::T) { self.strip = !self.strip; ctx.request_repaint(); }
        if key(Key::I) { self.info = !self.info; ctx.request_repaint(); }

        if !self.fullscreen {
            let bar = egui::Frame::none().fill(Color32::from_rgb(32, 32, 32)).inner_margin(8.0);
            let name = self.files.get(self.index).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let name = if name.chars().count() > 28 { name.chars().take(27).collect::<String>() + "…" } else { name };
            let counter = if self.files.len() > 1 { format!("{} / {}", self.index + 1, self.files.len()) } else { String::new() };
            egui::TopBottomPanel::top("bar").frame(bar).exact_height(52.0).show_separator_line(false).show(ctx, |ui| {
                let r = ui.max_rect();
                let font = egui::FontId::proportional(14.0);
                let title = ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, &name, font.clone(), Color32::from_gray(235));
                ui.painter().text(pos2(title.right() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, counter, font, Color32::from_gray(140));
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(((ui.available_width() - 16.0 * 40.0 - 2.0 * 18.0) / 2.0).max(0.0));
                    open |= ui::button(ui, "open", "Open (O)", false);
                    fit |= ui::button(ui, "fit", "Fit (0)", self.fit);
                    actual |= ui::button(ui, "actual", "Actual size (1)", false);
                    rotate |= ui::button(ui, "rotate", "Rotate (R)", false);
                    flip |= ui::button(ui, "flip", "Flip (H)", self.flip);
                    ui.add_space(10.0);
                    save |= self.edit.toolbar(ui);
                    ui.add_space(10.0);
                    let playing = self.slideshow.is_some();
                    slide |= ui::button(ui, if playing { "pause" } else { "play" }, "Slideshow (Space)", playing);
                    if ui::button(ui, "strip", "Thumbnails (T)", self.strip) { self.strip = !self.strip; }
                    if ui::button(ui, "info", "Info (I)", self.info) { self.info = !self.info; }
                    if ui::button(ui, "folder", "Show in folder", false) {
                        #[cfg(windows)]
                        if let Some(p) = self.files.get(self.index) {
                            use std::os::windows::process::CommandExt;
                            let _ = std::process::Command::new("explorer")
                                .raw_arg(format!("/select,\"{}\"", p.display()))
                                .spawn();
                        }
                    }
                    full |= ui::button(ui, "full", "Fullscreen (F)", false);
                    delete |= ui::button(ui, "trash", "Delete", false);
                });
            });
            if self.strip && !self.files.is_empty() {
                let mut picked = None;
                egui::TopBottomPanel::bottom("strip").frame(bar).show_separator_line(false).show(ctx, |ui| {
                    picked = self.thumbs.show(ui, &self.files, self.index);
                });
                if let Some(i) = picked {
                    self.index = i;
                    self.load(ctx);
                }
            }
        }
        if let (true, Some((_, dims))) = (self.info, &self.tex) {
            if let Some(p) = self.files.get(self.index) {
                if ui::info_panel(ctx, p, *dims, (self.index + 1, self.files.len())) {
                    self.info = false;
                }
            }
        }

        let frame = egui::Frame::none().fill(Color32::from_rgb(28, 28, 28));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let (area, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            full |= resp.double_clicked();
            let Some((tex, [w, h])) = &self.tex else {
                let msg = if !self.error.is_empty() {
                    self.error.as_str()
                } else if self.files.is_empty() {
                    "Drop an image here or press O"
                } else {
                    "Loading..."
                };
                ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, msg,
                    egui::FontId::proportional(18.0), Color32::GRAY);
                return;
            };
            let id = tex.id();
            let mut size = vec2(*w as f32, *h as f32) / ctx.pixels_per_point();
            if self.turns % 2 == 1 {
                size = vec2(size.y, size.x);
            }
            if self.fit {
                self.zoom = (area.width() / size.x).min(area.height() / size.y).min(1.0);
                self.pan = egui::Vec2::ZERO;
            }
            if resp.hovered() {
                let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                let factor = pinch * (scroll * 0.004).exp();
                if factor != 1.0 {
                    let anchor = resp.hover_pos().map_or(egui::Vec2::ZERO, |p| p - area.center());
                    self.zoom_by(factor, anchor);
                }
            }
            if resp.dragged() && !self.edit.active() {
                self.pan += resp.drag_delta();
                self.fit = false;
            }
            let rect = Rect::from_center_size(area.center() + self.pan, size * self.zoom);
            // Rotation and flip only change UV corners: no pixel copies.
            let mut uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
            if self.flip {
                uv.swap(0, 1);
                uv.swap(2, 3);
            }
            uv.rotate_right(self.turns);
            let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
            let mut mesh = egui::Mesh::with_texture(id);
            for (pos, uv) in corners.into_iter().zip(uv) {
                mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter_at(area).add(egui::Shape::mesh(mesh));
            self.canvas(ui, &resp, rect, area);
            // Round previous/next arrows on both sides, shown while the pointer is over the image
            if self.files.len() > 1 && ui.rect_contains_pointer(area) {
                for (dir, x) in [(-1isize, area.left() + 36.0), (1, area.right() - 36.0)] {
                    let c = pos2(x, area.center().y);
                    let rsp = ui.interact(Rect::from_center_size(c, vec2(46.0, 46.0)), egui::Id::new(("nav", dir)), Sense::click());
                    ui.painter().circle_filled(c, 23.0, Color32::from_black_alpha(if rsp.hovered() { 190 } else { 120 }));
                    let s = dir as f32;
                    let chevron = vec![c + vec2(-3.0 * s, -8.0), c + vec2(3.0 * s, 0.0), c + vec2(-3.0 * s, 8.0)];
                    ui.painter().add(egui::Shape::line(chevron, egui::Stroke::new(2.0_f32, Color32::WHITE)));
                    if rsp.clicked() { delta = dir; }
                }
            }
            // Zoom level, bottom right
            let pill = Rect::from_min_size(pos2(area.right() - 78.0, area.bottom() - 42.0), vec2(66.0, 28.0));
            ui.painter().rect_filled(pill, 14.0, Color32::from_black_alpha(130));
            ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, format!("{:.0}%", self.zoom * 100.0), egui::FontId::proportional(13.0), Color32::WHITE);

        });

        if key(Key::Plus) || key(Key::Equals) { self.zoom_by(1.25, egui::Vec2::ZERO); ctx.request_repaint(); }
        if key(Key::Minus) { self.zoom_by(0.8, egui::Vec2::ZERO); ctx.request_repaint(); }
        if fit { self.fit = true; }
        if actual { self.fit = false; self.zoom = 1.0; self.pan = egui::Vec2::ZERO; }
        if (rotate || flip) && self.edit.dirty() {
            self.edit.say("Save or undo edits first");
            rotate = false;
            flip = false;
        }
        if rotate { self.turns = (self.turns + 1) % 4; }
        if flip { self.flip = !self.flip; }
        if fit || actual || rotate || flip { ctx.request_repaint(); }
        if full {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        }
        if slide {
            self.slideshow = match self.slideshow { Some(_) => None, None => Some(Instant::now()) };
        }
        if open {
            let picked = rfd::FileDialog::new().add_filter("Images", &EXTS).pick_file();
            if let Some(p) = picked {
                self.open(ctx, p);
            }
        }
        if delete { self.delete(ctx); }
        if save { self.save(ctx); }
        self.tools_ui(ctx);
        if let Some(t) = self.trim_at {
            if Instant::now() >= t {
                self.trim_at = None;
                ui::trim_memory(); // hand unused pages back to Windows once the image is up
            } else {
                ctx.request_repaint_after(t - Instant::now());
            }
        }
        if delta != 0 { self.step(ctx, delta); }
        if let Some(since) = self.slideshow {
            if since.elapsed() >= SLIDE {
                self.slideshow = Some(Instant::now());
                self.step(ctx, 1);
            }
            ctx.request_repaint_after(SLIDE);
        }
    }
}

fn main() -> eframe::Result {
    let icon = image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/icon.png")))
        .map(|i| {
            let i = i.into_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        })
        .unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 640.0])
            .with_icon(icon)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Image Viewer", options, Box::new(|cc| Ok(Box::new(Viewer::new(cc)))))
}
