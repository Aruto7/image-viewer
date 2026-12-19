// Draws the app icon in code (a letter "e" cut by a slanted red line) and embeds it in the exe.
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::{resize, FilterType};
use image::{ExtendedColorType, RgbaImage};
use std::path::PathBuf;

/// Colour at (u, v) in [-1, 1], v pointing down. None = transparent.
fn shade(u: f32, v: f32) -> Option<[f32; 3]> {
    let (qx, qy) = (u.abs() - 0.54, v.abs() - 0.54);
    let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 0.38;
    if sdf > 0.0 {
        return None;
    }
    let k = (v + 1.0) / 2.0;
    let bg = [34.0 - 18.0 * k, 40.0 - 22.0 * k, 54.0 - 28.0 * k];
    // letter e: ring + bar, opening at the lower right
    let (y, t) = (v - 0.03, 0.17);
    let d = u.hypot(y);
    let ring = (d - 0.44).abs() < t / 2.0 && !(y > t / 2.0 && u > 0.0 && y.atan2(u) < 0.8);
    let bar = y.abs() < t / 2.0 && d < 0.44;
    let is_e = ring || bar;
    // slanted line from bottom-left to top-right
    let (a, b) = ((-0.66f32, 0.66f32), (0.66f32, -0.66f32));
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (u - a.0, v - a.1));
    let h = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0.0, 1.0);
    let dist = (ap.0 - ab.0 * h).hypot(ap.1 - ab.1 * h);
    if dist < 0.06 {
        return Some([255.0, 59.0, 72.0]);
    }
    if is_e && dist >= 0.105 {
        return Some([240.0, 244.0, 250.0]);
    }
    Some(bg)
}

fn render(size: u32) -> RgbaImage {
    let mut img = RgbaImage::new(size, size);
    for py in 0..size {
        for px in 0..size {
            let (mut sum, mut cover) = ([0.0f32; 3], 0.0f32);
            for sy in 0..3 {
                for sx in 0..3 {
                    let u = ((px as f32 + (sx as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0;
                    let v = ((py as f32 + (sy as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0;
                    if let Some(c) = shade(u, v) {
                        cover += 1.0;
                        for i in 0..3 {
                            sum[i] += c[i];
                        }
                    }
                }
            }
            if cover > 0.0 {
                let c = |i: usize| (sum[i] / cover) as u8;
                img.put_pixel(px, py, image::Rgba([c(0), c(1), c(2), (cover / 9.0 * 255.0) as u8]));
            }
        }
    }
    img
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let big = render(256);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    resize(&big, 64, 64, FilterType::Lanczos3).save(out.join("icon.png")).unwrap();

    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets");
    std::fs::create_dir_all(&dir).unwrap();
    // ICO container with PNG frames, written by hand.
    let sizes = [256u32, 128, 64, 48, 32, 16];
    let pngs: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let img = if s == 256 { big.clone() } else { resize(&big, s, s, FilterType::Lanczos3) };
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
            buf.into_inner()
        })
        .collect();
    let mut ico: Vec<u8> = vec![0, 0, 1, 0];
    ico.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&s, png) in sizes.iter().zip(&pngs) {
        let dim = if s >= 256 { 0 } else { s as u8 };
        ico.extend([dim, dim, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &pngs {
        ico.extend(png);
    }
    std::fs::write(dir.join("icon.ico"), ico).unwrap();

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon(dir.join("icon.ico").to_str().unwrap());
        res.set("ProductName", "Image Viewer");
        res.set("FileDescription", "Image Viewer");
        res.compile().unwrap();
    }
}
