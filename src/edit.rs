use crate::{ui, Viewer};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke};
use image::{imageops, DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const COLORS: [[u8; 3]; 6] = [[255, 59, 72], [255, 214, 10], [52, 199, 89], [10, 132, 255], [255, 255, 255], [20, 20, 20]];
const TOAST: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, PartialEq)]
pub enum Tool { None, Crop, Pen, Marker }

/// Points are stored relative to the displayed image (0..1), width relative to its width.
#[derive(Clone)]
struct Line { pts: Vec<Pos2>, color: [u8; 3], width: f32, alpha: f32 }

pub struct State {
    pub tool: Tool,
    lines: Vec<Line>,
    crop: Option<Rect>,
    color: [u8; 3],
    size: f32,
    grab: u8,
    status: Option<(String, Instant)>,
    tx: Sender<String>,
    rx: Receiver<String>,
}

fn full() -> Rect { Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) }

impl State {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { tool: Tool::None, lines: vec![], crop: None, color: COLORS[0], size: 6.0, grab: 0, status: None, tx, rx }
    }
    pub fn reset(&mut self) { self.tool = Tool::None; self.lines.clear(); self.crop = None; }
    pub fn active(&self) -> bool { self.tool != Tool::None }
    pub fn dirty(&self) -> bool { !self.lines.is_empty() || self.crop.is_some_and(|c| c != full()) }
    pub fn say(&mut self, m: &str) { self.status = Some((m.into(), Instant::now())); }
    fn undo(&mut self) { if self.lines.pop().is_none() { self.crop = None; } }
    fn toggle(&mut self, t: Tool) {
        self.tool = if self.tool == t { Tool::None } else { t };
        // The crop box starts as the whole image; drag its sides or corners to trim.
        if self.tool == Tool::Crop && self.crop.is_none() { self.crop = Some(full()); }
    }

    /// Edit buttons; returns true when Save was clicked.
    pub fn toolbar(&mut self, ui: &mut egui::Ui) -> bool {
        for (t, icon, tip) in [(Tool::Crop, "crop", "Crop (C)"), (Tool::Pen, "pen", "Pen (P)"), (Tool::Marker, "marker", "Marker (M)")] {
            if ui::button(ui, icon, tip, self.tool == t) { self.toggle(t); }
        }
        if ui::button(ui, "undo", "Undo (Ctrl+Z)", false) { self.undo(); }
        ui::button(ui, "save", "Save a copy (Ctrl+S)", false)
    }
}

impl Viewer {
    /// Draws and handles pen strokes and the crop box over the image.
    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui, resp: &egui::Response, rect: Rect, area: Rect) {
        let e = &mut self.edit;
        let norm = |p: Pos2| pos2(((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0), ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0));
        let screen = |p: Pos2| rect.min + vec2(p.x * rect.width(), p.y * rect.height());
        if e.tool == Tool::Crop {
            if let Some(c) = e.crop {
                let r = Rect::from_min_max(screen(c.min), screen(c.max));
                if let Some(p) = resp.hover_pos() {
                    ui.ctx().set_cursor_icon(cursor(if e.grab != 0 { e.grab } else { grab_at(r, p) }));
                }
                if resp.drag_started() {
                    e.grab = ui.input(|i| i.pointer.press_origin()).map_or(0, |p| grab_at(r, p));
                }
                if resp.dragged() && e.grab != 0 {
                    let d = resp.drag_delta();
                    e.crop = Some(drag_crop(c, e.grab, d.x / rect.width(), d.y / rect.height()));
                }
            }
            if resp.drag_stopped() { e.grab = 0; }
        } else if e.active() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if let Some(pos) = resp.interact_pointer_pos() {
                let p = norm(pos);
                if resp.drag_started() {
                    let (w, alpha) = if e.tool == Tool::Marker { (e.size * 2.5, 0.4) } else { (e.size, 1.0) };
                    e.lines.push(Line { pts: vec![p], color: e.color, width: w / rect.width(), alpha });
                } else if resp.dragged() {
                    if let Some(l) = e.lines.last_mut() {
                        l.pts.push(p);
                    }
                }
            }
        }
        let painter = ui.painter_at(area);
        for l in &e.lines {
            let c = Color32::from_rgba_unmultiplied(l.color[0], l.color[1], l.color[2], (l.alpha * 255.0) as u8);
            let w = l.width * rect.width();
            let pts: Vec<Pos2> = l.pts.iter().map(|&p| screen(p)).collect();
            painter.add(egui::Shape::line(pts, Stroke::new(w, c)));
        }
        if let Some(c) = e.crop.filter(|c| e.tool == Tool::Crop || *c != full()) {
            let r = Rect::from_min_max(screen(c.min), screen(c.max));
            let (a, b) = (rect.min, rect.max);
            let dim = Color32::from_black_alpha(150);
            for q in [
                Rect::from_min_max(a, pos2(b.x, r.min.y)),
                Rect::from_min_max(pos2(a.x, r.max.y), b),
                Rect::from_min_max(pos2(a.x, r.min.y), pos2(r.min.x, r.max.y)),
                Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(b.x, r.max.y)),
            ] {
                painter.rect_filled(q, 0.0, dim);
            }
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(200)));
            // rule-of-thirds grid
            let grid = Stroke::new(1.0, Color32::from_white_alpha(60));
            for k in [1.0 / 3.0, 2.0 / 3.0] {
                let (x, y) = (r.min.x + r.width() * k, r.min.y + r.height() * k);
                painter.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], grid);
                painter.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], grid);
            }
            // Samsung-style handles: thick corners and edge middles
            let thick = Stroke::new(4.0, Color32::WHITE);
            let l = 22.0_f32.min(r.width() / 3.0).min(r.height() / 3.0);
            for (p, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.right_bottom(), -1.0, -1.0), (r.left_bottom(), 1.0, -1.0)] {
                painter.add(egui::Shape::line(vec![p + vec2(dx * l, 0.0), p, p + vec2(0.0, dy * l)], thick));
            }
            let m = (l / 2.0).min(14.0);
            let c = r.center();
            painter.line_segment([pos2(c.x - m, r.min.y), pos2(c.x + m, r.min.y)], thick);
            painter.line_segment([pos2(c.x - m, r.max.y), pos2(c.x + m, r.max.y)], thick);
            painter.line_segment([pos2(r.min.x, c.y - m), pos2(r.min.x, c.y + m)], thick);
            painter.line_segment([pos2(r.max.x, c.y - m), pos2(r.max.x, c.y + m)], thick);
        }
    }
}

/// Which edges a press at `p` grabs: 1 left, 2 right, 4 top, 8 bottom (sum = corner), 16 = move.
fn grab_at(r: Rect, p: Pos2) -> u8 {
    let t = 26.0;
    let (dl, dr, dt, db) = ((p.x - r.min.x).abs(), (p.x - r.max.x).abs(), (p.y - r.min.y).abs(), (p.y - r.max.y).abs());
    let (in_x, in_y) = (p.x > r.min.x - t && p.x < r.max.x + t, p.y > r.min.y - t && p.y < r.max.y + t);
    let mut m = 0;
    if in_y {
        if dl < t && dl <= dr { m |= 1 } else if dr < t { m |= 2 }
    }
    if in_x {
        if dt < t && dt <= db { m |= 4 } else if db < t { m |= 8 }
    }
    if m == 0 && r.contains(p) { m = 16 }
    m
}

fn cursor(g: u8) -> egui::CursorIcon {
    use egui::CursorIcon::*;
    match g { 5 | 10 => ResizeNwSe, 6 | 9 => ResizeNeSw, 1 | 2 => ResizeHorizontal, 4 | 8 => ResizeVertical, 16 => Move, _ => Default }
}

fn drag_crop(c: Rect, g: u8, dx: f32, dy: f32) -> Rect {
    const MIN: f32 = 0.05;
    if g == 16 {
        let (w, h) = (c.width(), c.height());
        return Rect::from_min_size(pos2((c.min.x + dx).clamp(0.0, 1.0 - w), (c.min.y + dy).clamp(0.0, 1.0 - h)), vec2(w, h));
    }
    let (mut x0, mut y0, mut x1, mut y1) = (c.min.x, c.min.y, c.max.x, c.max.y);
    if g & 1 != 0 { x0 = (x0 + dx).clamp(0.0, x1 - MIN); }
    if g & 2 != 0 { x1 = (x1 + dx).clamp(x0 + MIN, 1.0); }
    if g & 4 != 0 { y0 = (y0 + dy).clamp(0.0, y1 - MIN); }
    if g & 8 != 0 { y1 = (y1 + dy).clamp(y0 + MIN, 1.0); }
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

impl Viewer {

    /// Pen options, toast messages and edit shortcuts.
    pub(crate) fn tools_ui(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.edit.rx.try_recv() { self.edit.say(&m); }
        let (undo, save, crop, pen, marker) = ctx.input(|i| {
            let (cmd, k) = (i.modifiers.command, |k| i.key_pressed(k));
            (cmd && k(egui::Key::Z), cmd && k(egui::Key::S), !cmd && k(egui::Key::C), !cmd && k(egui::Key::P), !cmd && k(egui::Key::M))
        });
        if save { self.save(ctx); }
        let e = &mut self.edit;
        if undo { e.undo(); }
        if crop { e.toggle(Tool::Crop); }
        if pen { e.toggle(Tool::Pen); }
        if marker { e.toggle(Tool::Marker); }
        if matches!(e.tool, Tool::Pen | Tool::Marker) {
            egui::Window::new("pen").title_bar(false).resizable(false).anchor(Align2::CENTER_TOP, vec2(0.0, 12.0)).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for c in COLORS {
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        let radius = if e.color == c { 10.5 } else { 8.0 };
                        ui.painter().circle_filled(r.center(), radius, Color32::from_rgb(c[0], c[1], c[2]));
                        if resp.clicked() { e.color = c; }
                    }
                    ui.add(egui::Slider::new(&mut e.size, 2.0..=40.0).show_value(false));
                });
            });
        }
        if e.status.as_ref().is_some_and(|(_, t)| t.elapsed() >= TOAST) { e.status = None; }
        if let Some((m, t)) = &e.status {
            egui::Area::new(egui::Id::new("toast")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -120.0)).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(m.as_str()));
            });
            ctx.request_repaint_after(TOAST.saturating_sub(t.elapsed()));
        }
    }

    /// Saves an edited copy; the original file is never touched.
    pub(crate) fn save(&mut self, ctx: &egui::Context) {
        let Some(src) = self.files.get(self.index).cloned() else { return };
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let picked = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .add_filter("JPEG", &["jpg", "jpeg"])
            .set_file_name(format!("{stem}_edit.png"))
            .save_file();
        let Some(out) = picked else { return };
        let (turns, flip, lines, crop) = (self.turns, self.flip, self.edit.lines.clone(), self.edit.crop);
        let (tx, ctx) = (self.edit.tx.clone(), ctx.clone());
        self.edit.say("Saving...");
        std::thread::spawn(move || {
            let msg = match export(&src, &out, turns, flip, &lines, crop) {
                Ok(()) => "Saved".to_string(),
                Err(e) => format!("Save failed: {e}"),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }
}

fn s<E: ToString>(e: E) -> String { e.to_string() }

fn export(src: &Path, out: &Path, turns: usize, flip: bool, lines: &[Line], crop: Option<Rect>) -> Result<(), String> {
    let mut dec = ImageReader::open(src).map_err(s)?.with_guessed_format().map_err(s)?.into_decoder().map_err(s)?;
    let orientation = dec.orientation().map_err(s)?;
    let mut img = DynamicImage::from_decoder(dec).map_err(s)?;
    img.apply_orientation(orientation);
    if flip { img = img.fliph(); }
    for _ in 0..turns { img = img.rotate90(); }
    let mut px = img.into_rgba8();
    for l in lines { paint(&mut px, l); }
    if let Some(c) = crop {
        let (w, h) = (px.width(), px.height());
        let (x, y) = (((c.min.x * w as f32) as u32).min(w - 1), ((c.min.y * h as f32) as u32).min(h - 1));
        let cw = ((c.width() * w as f32) as u32).clamp(1, w - x);
        let ch = ((c.height() * h as f32) as u32).clamp(1, h - y);
        px = imageops::crop_imm(&px, x, y, cw, ch).to_image();
    }
    let jpg = out.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("jpg") || x.eq_ignore_ascii_case("jpeg"));
    if jpg { DynamicImage::ImageRgba8(px).into_rgb8().save(out).map_err(s) } else { px.save(out).map_err(s) }
}

/// Rasterises one stroke into a small mask, then blends it once (no double alpha on overlaps).
fn paint(img: &mut RgbaImage, l: &Line) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let r = (l.width * w / 2.0).max(0.5);
    let pts: Vec<(f32, f32)> = l.pts.iter().map(|p| (p.x * w, p.y * h)).collect();
    let step = (r * 0.5).max(0.5);
    let mut samples = vec![pts[0]];
    for seg in pts.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / step).ceil().max(1.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            samples.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    let min = |f: fn(&(f32, f32)) -> f32| samples.iter().map(f).fold(f32::MAX, f32::min);
    let max = |f: fn(&(f32, f32)) -> f32| samples.iter().map(f).fold(f32::MIN, f32::max);
    let (bx, by) = (((min(|s| s.0) - r).floor() as i32).max(0), ((min(|s| s.1) - r).floor() as i32).max(0));
    let (ex, ey) = (((max(|s| s.0) + r).ceil() as i32).min(img.width() as i32 - 1), ((max(|s| s.1) + r).ceil() as i32).min(img.height() as i32 - 1));
    if ex < bx || ey < by { return; }
    let mw = (ex - bx + 1) as usize;
    let mut mask = vec![false; mw * (ey - by + 1) as usize];
    for &(cx, cy) in &samples {
        for y in ((cy - r).floor() as i32).max(by)..=((cy + r).ceil() as i32).min(ey) {
            for x in ((cx - r).floor() as i32).max(bx)..=((cx + r).ceil() as i32).min(ex) {
                if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) <= r {
                    mask[(y - by) as usize * mw + (x - bx) as usize] = true;
                }
            }
        }
    }
    for (i, _) in mask.iter().enumerate().filter(|(_, on)| **on) {
        let p = img.get_pixel_mut((bx as usize + i % mw) as u32, (by as usize + i / mw) as u32);
        for c in 0..3 {
            p.0[c] = (p.0[c] as f32 * (1.0 - l.alpha) + l.color[c] as f32 * l.alpha) as u8;
        }
    }
}
