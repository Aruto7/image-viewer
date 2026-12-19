//! Format support: image crate (raster), resvg (SVG), psd, Windows codecs (HEIC, AVIF, RAW...), animation.
use crate::Loaded;
use eframe::egui::ColorImage;
use image::{AnimationDecoder, DynamicImage, RgbaImage};
use std::{fs::File, io::BufReader, path::Path, time::Duration};

pub const EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "tif", "tiff", "ico", "tga", "dds", "pnm", "pbm", "pgm", "ppm",
    "qoi", "hdr", "exr", "ff", "svg", "svgz", "psd", "avif", "heic", "heif", "jxl", "jxr", "wdp", "dng", "cr2", "cr3",
    "nef", "arw", "orf", "rw2", "raf", "srw", "pef",
];

fn ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

pub fn decode(path: &Path, max: u32) -> Loaded {
    match ext(path).as_str() {
        "svg" | "svgz" => svg(path),
        "psd" => psd(path, max),
        "avif" | "heic" | "heif" | "jxl" | "jxr" | "wdp" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "raf" | "srw" | "pef" => wic(path, max),
        _ => crate::decode_raster(path, max).or_else(|e| wic(path, max).map_err(|w| format!("{e} / {w}"))),
    }
}

fn finish(mut img: DynamicImage, max: u32) -> Loaded {
    let size = [img.width(), img.height()];
    if img.width() > max || img.height() > max {
        img = img.thumbnail(max, max);
    }
    let rgba = img.into_rgba8();
    let dim = [rgba.width() as usize, rgba.height() as usize];
    Ok((ColorImage::from_rgba_unmultiplied(dim, rgba.as_raw()), size))
}

fn svg(path: &Path) -> Loaded {
    use resvg::{tiny_skia, usvg};
    use std::sync::{Arc, OnceLock};
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut opt = usvg::Options::default();
    opt.fontdb = FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone();
    let tree = usvg::Tree::from_data(&data, &opt).map_err(|e| e.to_string())?;
    let (w, h) = (tree.size().width(), tree.size().height());
    // Vectors are rendered sharp at screen size.
    let scale = 2048.0 / w.max(h);
    let (pw, ph) = ((w * scale).ceil().max(1.0) as u32, (h * scale).ceil().max(1.0) as u32);
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or("SVG size is invalid")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let img = ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pixmap.data());
    Ok((img, [w.ceil() as u32, h.ceil() as u32]))
}

fn psd(path: &Path, max: u32) -> Loaded {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let p = psd::Psd::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let img = RgbaImage::from_raw(p.width(), p.height(), p.rgba()).ok_or("Invalid PSD")?;
    finish(DynamicImage::ImageRgba8(img), max)
}

/// Windows Imaging Component: uses any codec installed on the PC (HEIC, AVIF, RAW, JPEG XL...).
#[cfg(windows)]
fn wic(path: &Path, max: u32) -> Loaded {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    let run = || -> windows::core::Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let decoder = factory.CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                Some(std::ptr::null()),
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = decoder.GetFrame(0)?;
            let conv = factory.CreateFormatConverter()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
            let (mut w, mut h) = (0u32, 0u32);
            conv.GetSize(&mut w, &mut h)?;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut buf)?;
            Ok((w, h, buf))
        }
    };
    let (w, h, buf) = run().map_err(|e| format!("No Windows codec for this format ({e})"))?;
    finish(DynamicImage::ImageRgba8(RgbaImage::from_raw(w, h, buf).ok_or("Invalid size")?), max)
}

#[cfg(not(windows))]
fn wic(_: &Path, _: u32) -> Loaded {
    Err("Unsupported format".into())
}

/// All frames of an animated GIF / WebP / APNG (None if the file is not animated).
pub fn frames(path: &Path) -> Option<Vec<(ColorImage, Duration)>> {
    const SIDE: u32 = 1024;
    const BUDGET: usize = 96 * 1024 * 1024; // frames are kept in RAM: stay small
    let reader = || File::open(path).ok().map(BufReader::new);
    let iter = match ext(path).as_str() {
        "gif" => image::codecs::gif::GifDecoder::new(reader()?).ok()?.into_frames(),
        "webp" => {
            let d = image::codecs::webp::WebPDecoder::new(reader()?).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames()
        }
        "png" => {
            let d = image::codecs::png::PngDecoder::new(reader()?).ok()?;
            if !d.is_apng().ok()? {
                return None;
            }
            d.apng().ok()?.into_frames()
        }
        _ => return None,
    };
    let (mut out, mut bytes) = (Vec::new(), 0usize);
    for frame in iter {
        let Ok(frame) = frame else { break };
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n / d.max(1);
        let delay = Duration::from_millis(if ms <= 10 { 100 } else { ms as u64 });
        let mut buf = frame.into_buffer();
        let (w, h) = buf.dimensions();
        if w.max(h) > SIDE {
            let (nw, nh) = ((w * SIDE / w.max(h)).max(1), (h * SIDE / w.max(h)).max(1));
            buf = image::imageops::thumbnail(&buf, nw, nh);
        }
        bytes += buf.as_raw().len();
        if bytes > BUDGET {
            break;
        }
        let dim = [buf.width() as usize, buf.height() as usize];
        out.push((ColorImage::from_rgba_unmultiplied(dim, buf.as_raw()), delay));
    }
    (out.len() > 1).then_some(out)
}
