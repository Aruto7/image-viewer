//! Windows shell helpers via PowerShell (no extra crates): copy to clipboard, print, set wallpaper.
use std::path::{Path, PathBuf};

#[allow(dead_code)]
fn b64(d: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in d.chunks(3) {
        let n = ((c[0] as u32) << 16) | ((*c.get(1).unwrap_or(&0) as u32) << 8) | (*c.get(2).unwrap_or(&0) as u32);
        s.push(T[((n >> 18) & 63) as usize] as char);
        s.push(T[((n >> 12) & 63) as usize] as char);
        s.push(if c.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        s.push(if c.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    s
}

/// Runs a PowerShell script hidden (encoded, so no quoting problems).
#[cfg(windows)]
fn powershell(script: &str) {
    use std::os::windows::process::CommandExt;
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-NonInteractive", "-WindowStyle", "Hidden", "-EncodedCommand", &b64(&utf16)])
        .creation_flags(0x0800_0000)
        .spawn();
}

#[cfg(not(windows))]
fn powershell(_: &str) {}

fn q(p: &Path) -> String {
    p.display().to_string().replace('\'', "''")
}

/// Decodes any supported format (HEIC, RAW, SVG...) and writes a temp PNG next to the other temp files.
fn as_png(path: &Path, name: &str) -> Option<PathBuf> {
    let (img, _) = crate::formats::decode(path, 6000).ok()?;
    let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let buf = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, rgba)?;
    let tmp = std::env::temp_dir().join(name);
    buf.save(&tmp).ok()?;
    Some(tmp)
}

pub fn copy_image(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let Some(file) = as_png(&path, "image-viewer-clipboard.png") else { return };
        powershell(&format!(
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $i=[System.Drawing.Image]::FromFile('{}'); [System.Windows.Forms.Clipboard]::SetImage($i); $i.Dispose()",
            q(&file)
        ));
    });
}

pub fn print(path: &Path) {
    powershell(&format!("Start-Process -FilePath '{}' -Verb Print", q(path)));
}

pub fn wallpaper(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let file = if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") {
            path.clone()
        } else {
            let Some(f) = as_png(&path, "image-viewer-wallpaper.png") else { return };
            f
        };
        let script = r#"Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public class WP { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int SystemParametersInfo(int a, int b, string c, int d); }'; [WP]::SystemParametersInfo(20,0,'PATH',3) | Out-Null"#;
        powershell(&script.replace("PATH", &q(&file)));
    });
}
