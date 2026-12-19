use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

const ACCENT: Color32 = Color32::from_rgb(90, 160, 255);

/// Vector icons on a 24x24 grid: no icon fonts or image files.
fn paths(name: &str) -> &'static [&'static [(u8, u8)]] {
    match name {
        "open" => &[&[(3, 19), (3, 5), (9, 5), (11, 8), (21, 8), (21, 19), (3, 19)]],
        "prev" => &[&[(15, 5), (8, 12), (15, 19)]],
        "next" => &[&[(9, 5), (16, 12), (9, 19)]],
        "fit" => &[&[(4, 9), (4, 4), (9, 4)], &[(15, 4), (20, 4), (20, 9)], &[(20, 15), (20, 20), (15, 20)], &[(9, 20), (4, 20), (4, 15)]],
        "actual" => &[&[(5, 8), (8, 6), (8, 18)], &[(16, 8), (19, 6), (19, 18)], &[(12, 9), (12, 10)], &[(12, 15), (12, 16)]],
        "rotate" => &[&[(19, 12), (17, 17), (12, 19), (7, 17), (5, 12), (7, 7), (12, 5), (18, 8)], &[(18, 3), (18, 8), (13, 8)]],
        "flip" => &[&[(12, 3), (12, 21)], &[(9, 7), (3, 17), (9, 17), (9, 7)], &[(15, 7), (21, 17), (15, 17), (15, 7)]],
        "play" => &[&[(7, 5), (19, 12), (7, 19), (7, 5)]],
        "pause" => &[&[(8, 5), (8, 19)], &[(16, 5), (16, 19)]],
        "strip" => &[&[(3, 5), (21, 5), (21, 19), (3, 19), (3, 5)], &[(3, 14), (21, 14)], &[(9, 14), (9, 19)], &[(15, 14), (15, 19)]],
        "info" => &[&[(12, 11), (12, 19)], &[(12, 5), (12, 7)]],
        "folder" => &[&[(4, 20), (20, 20)], &[(12, 4), (12, 15)], &[(7, 10), (12, 15), (17, 10)]],
        "full" => &[&[(14, 4), (20, 4), (20, 10)], &[(20, 4), (13, 11)], &[(10, 20), (4, 20), (4, 14)], &[(4, 20), (11, 13)]],
        "crop" => &[&[(7, 3), (7, 17), (21, 17)], &[(3, 7), (17, 7), (17, 21)]],
        "pen" => &[&[(4, 20), (5, 15), (16, 4), (20, 8), (9, 19), (4, 20)], &[(13, 7), (17, 11)]],
        "marker" => &[&[(14, 4), (20, 10), (11, 19), (5, 19), (5, 13), (14, 4)], &[(4, 21), (20, 21)]],
        "undo" => &[&[(9, 5), (4, 10), (9, 15)], &[(4, 10), (14, 10), (19, 13), (19, 19)]],
        "close" => &[&[(6, 6), (18, 18)], &[(18, 6), (6, 18)]],

        "save" => &[&[(4, 4), (17, 4), (20, 7), (20, 20), (4, 20), (4, 4)], &[(8, 4), (8, 9), (15, 9), (15, 4)], &[(8, 20), (8, 14), (16, 14), (16, 20)]],
        "minus" => &[&[(6, 12), (18, 12)]],
        "plus" => &[&[(6, 12), (18, 12)], &[(12, 6), (12, 18)]],
        _ => &[&[(4, 7), (20, 7)], &[(9, 7), (9, 4), (15, 4), (15, 7)], &[(6, 7), (7, 20), (17, 20), (18, 7)]],
    }
}

pub fn button(ui: &mut egui::Ui, name: &str, tip: &str, active: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    if resp.hovered() || active {
        ui.painter().rect_filled(rect, 9.0, Color32::from_white_alpha(if active { 30 } else { 18 }));
    }
    let color = if active { ACCENT } else { Color32::from_gray(215) };
    let origin = rect.center() - vec2(10.8, 10.8);
    for line in paths(name) {
        let points = line.iter().map(|&(x, y)| origin + vec2(x as f32, y as f32) * 0.9).collect();
        ui.painter().add(egui::Shape::line(points, Stroke::new(1.7, color)));
    }
    resp.on_hover_text(tip).clicked()
}

/// Thumbnails: only the visible ones are kept in memory.
pub struct Thumbs {
    tex: HashMap<PathBuf, Option<egui::TextureHandle>>,
    tx: Sender<PathBuf>,
    rx: Receiver<(PathBuf, crate::Loaded)>,
}

impl Thumbs {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, req) = channel::<PathBuf>();
        let (res, rx) = channel();
        std::thread::spawn(move || {
            for path in req {
                let img = crate::formats::decode(&path, 160);
                if res.send((path, img)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { tex: HashMap::new(), tx, rx }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, files: &[PathBuf], index: usize) -> Option<usize> {
        for (path, result) in self.rx.try_iter() {
            if let (Some(slot), Ok((img, _))) = (self.tex.get_mut(&path), result) {
                *slot = Some(ui.ctx().load_texture("thumb", img, Default::default()));
            }
        }
        let count = ((ui.available_width() / 80.0) as usize).clamp(1, 9).min(files.len());
        let start = index.saturating_sub(count / 2).min(files.len() - count);
        let visible = &files[start..start + count];
        self.tex.retain(|p, _| visible.contains(p));
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - count as f32 * 80.0).max(0.0) / 2.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, path) in visible.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(72.0, 56.0), Sense::click());
                ui.painter().rect_filled(rect, 6.0, Color32::from_gray(36));
                let slot = self.tex.entry(path.clone()).or_insert_with(|| {
                    let _ = self.tx.send(path.clone());
                    None
                });
                if let Some(t) = slot {
                    let size = t.size_vec2();
                    let size = size * (68.0 / size.x).min(52.0 / size.y);
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(t.id(), Rect::from_center_size(rect.center(), size), uv, Color32::WHITE);
                }
                if start + i == index {
                    ui.painter().rect_stroke(rect, 6.0, Stroke::new(2.0, ACCENT));
                }
                if resp.clicked() {
                    clicked = Some(start + i);
                }
            }
        });
        clicked
    }
}

/// Windows-photos look: dark flat panels, rounded corners, Segoe UI (also has Arabic glyphs).
pub fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(32, 32, 32);
    v.window_fill = Color32::from_rgb(43, 43, 43);
    v.window_rounding = egui::Rounding::same(8.0);
    v.window_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(25));
    v.widgets.hovered.rounding = egui::Rounding::same(6.0);
    v.widgets.inactive.rounding = egui::Rounding::same(6.0);
    v.widgets.active.rounding = egui::Rounding::same(6.0);
    v.selection.bg_fill = ACCENT;
    ctx.set_visuals(v);
}

/// Gives unused memory pages back to Windows (the working set shrinks, pages return on demand).
pub fn trim_memory() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::{ProcessStatus::EmptyWorkingSet, Threading::GetCurrentProcess};
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(windows)]
fn local_date(t: std::time::SystemTime) -> Option<String> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() / 100 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(format!("{:04}-{:02}-{:02}  {:02}:{:02}", local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute))
}

#[cfg(not(windows))]
fn local_date(_: std::time::SystemTime) -> Option<String> {
    None
}

/// Right-hand "Info" pane like the Windows Photos app. Returns true when closed.
pub fn info_panel(ctx: &egui::Context, path: &std::path::Path, dims: [u32; 2], pos: (usize, usize)) -> bool {
    let mut close = false;
    let meta = path.metadata().ok();
    let frame = egui::Frame::none().fill(Color32::from_rgb(43, 43, 43)).inner_margin(16.0);
    egui::SidePanel::right("info").exact_width(300.0).resizable(false).frame(frame).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Info").size(20.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = button(ui, "close", "Close", false);
            });
        });
        ui.add_space(14.0);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        info_row(ui, "File name", &name);
        if let Some(d) = meta.as_ref().and_then(|m| m.modified().ok()).and_then(local_date) {
            info_row(ui, "Date modified", &d);
        }
        info_row(ui, "Dimensions", &format!("{} x {}  ({:.1} MP)", dims[0], dims[1], dims[0] as f64 * dims[1] as f64 / 1e6));
        if let Some(m) = &meta {
            let b = m.len() as f64;
            let size = if b >= 1_048_576.0 { format!("{:.2} MB", b / 1_048_576.0) } else { format!("{:.0} KB", b / 1024.0) };
            info_row(ui, "Size", &size);
        }
        info_row(ui, "Type", &path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default());
        info_row(ui, "Folder", &path.parent().map(|p| p.display().to_string()).unwrap_or_default());
        info_row(ui, "Position", &format!("{} of {}", pos.0, pos.1));
    });
    close
}




/// Floating rounded toolbar (like the Windows Photos app).
pub fn pill() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(30, 30, 30, 228))
        .rounding(12.0)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(16)))
}

/// Big round previous/next arrow shown at the image edges.
pub fn nav_arrow(ui: &mut egui::Ui, left: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::click());
    let alpha = if resp.hovered() { 215 } else { 150 };
    let c = rect.center();
    ui.painter().circle_filled(c, 23.0, Color32::from_rgba_unmultiplied(28, 28, 28, alpha));
    ui.painter().circle_stroke(c, 23.0, Stroke::new(1.0, Color32::from_white_alpha(20)));
    let d = if left { -1.0 } else { 1.0 };
    let pts = vec![c + vec2(-4.0 * d, -9.0), c + vec2(4.0 * d, 0.0), c + vec2(-4.0 * d, 9.0)];
    ui.painter().add(egui::Shape::line(pts, Stroke::new(2.2, Color32::WHITE)));
    resp.clicked()
}

/// One label + value pair in the info panel.
pub fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.label(egui::RichText::new(key).size(12.0).color(Color32::from_gray(140)));
    ui.label(egui::RichText::new(value).size(14.0));
    ui.add_space(10.0);
}

/// Actions chosen from the "..." menu or the right-click menu.
#[derive(Default)]
pub struct Acts {
    pub copy: bool,
    pub print: bool,
    pub wallpaper: bool,
    pub folder: bool,
    pub rotate: bool,
    pub flip: bool,
    pub slide: bool,
    pub strip: bool,
    pub info: bool,
    pub full: bool,
    pub delete: bool,
}

fn item(ui: &mut egui::Ui, label: &str, flag: &mut bool) {
    if ui.button(label).clicked() {
        *flag = true;
        ui.close_menu();
    }
}

pub fn menu_items(ui: &mut egui::Ui, a: &mut Acts) {
    item(ui, "Copy image          Ctrl+C", &mut a.copy);
    item(ui, "Print                   Ctrl+P", &mut a.print);
    item(ui, "Set as desktop background", &mut a.wallpaper);
    item(ui, "Open file location", &mut a.folder);
    ui.separator();
    item(ui, "Rotate                  R", &mut a.rotate);
    item(ui, "Flip                      H", &mut a.flip);
    item(ui, "Slideshow            F5", &mut a.slide);
    item(ui, "Thumbnails          T", &mut a.strip);
    item(ui, "Info                      I", &mut a.info);
    item(ui, "Fullscreen            F", &mut a.full);
    ui.separator();
    item(ui, "Delete                  Del", &mut a.delete);
}
