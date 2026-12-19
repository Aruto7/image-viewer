# Image Viewer

A fast, lightweight image viewer for Windows, written in Rust. It starts instantly, keeps only one image in memory, and does not redraw while idle.

## Features

- **Wide format support:** PNG, JPEG, GIF, WebP, BMP, TIFF, ICO, TGA, DDS, PNM, QOI, HDR, EXR, SVG, PSD.
- **Animated** GIF, WebP and APNG.
- **HEIC, AVIF, JPEG XL and camera RAW** through the codecs installed in Windows (Microsoft Store extensions).
- **Editing:** Samsung-style crop (drag the corners, sides or the whole box), pen and marker with colors and sizes, undo, save as a new copy (the original is never touched).
- **Viewing:** zoom at the cursor, pan, rotate, flip, fullscreen, slideshow, thumbnail strip, info pane, delete to the Recycle Bin, show in folder.
- **Low footprint:** large photos are downscaled for display, thumbnails are decoded in the background, unused memory is returned to Windows after each image.

## Install

Download `ImageViewer-win64.zip` from the [Releases](../../releases) page, extract it and run `install.bat`.
It installs per-user (no administrator rights), adds a Start menu entry and registers the supported file types. Windows only lets you choose default apps yourself, so pick **Image Viewer** in the Settings page that opens. Run `uninstall.bat` to remove everything.

## Keyboard shortcuts

| Key | Action |
|---|---|
| Left / Right | Previous / next image |
| `+` / `-`, mouse wheel | Zoom |
| `0` / `1` | Fit to window / actual size |
| `R` / `H` | Rotate / flip |
| `C` / `P` / `M` | Crop / pen / marker |
| `Ctrl+Z` / `Ctrl+S` | Undo / save a copy |
| `Space` | Slideshow |
| `T` / `I` | Thumbnails / info |
| `F` or `F11`, double click | Fullscreen |
| `Delete` | Move to Recycle Bin |
| `O` | Open |

You can also drag and drop an image onto the window.

## Build from source

You need [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools.

```
cargo build --release
```

On Windows, `build.bat` also creates the distributable zip in `dist/`. The app icon is generated in code by `build.rs`.

Pushing a tag such as `v0.1.0` builds and publishes a release through GitHub Actions.

## Known limitations

- The interface is English only. The UI toolkit does not shape Arabic text.
- HEIC, AVIF and RAW need the matching Microsoft Store extensions.
- EXIF camera details are not shown yet.

## License

[MIT](LICENSE)
