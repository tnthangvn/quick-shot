//! macOS: native display geometry, screen capture and persistent clipboard.

use image::{RgbaImage, imageops};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Bounds {
    origin: Point,
    size: Size,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> Bounds;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGMainDisplayID() -> u32;
}

unsafe extern "C" {
    fn gdk_macos_surface_get_native_window(
        surface: *mut gtk4::gdk::ffi::GdkSurface,
    ) -> *mut objc2_app_kit::NSWindow;
}

/// Cover the current Space with a borderless window. Native fullscreen would
/// create another Space and move away from the desktop being captured.
pub fn configure_overlay(window: &gtk4::Window, monitor: &gtk4::gdk::Monitor, debug: bool) {
    use gtk4::glib::object::ObjectType;
    use gtk4::prelude::*;
    use objc2_app_kit::{NSScreenSaverWindowLevel, NSWindowCollectionBehavior, NSWindowStyleMask};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    assert!(objc2::MainThreadMarker::new().is_some());
    gtk4::prelude::WidgetExt::realize(window);
    let Some(surface) = window.surface() else {
        return;
    };
    // GDK owns this NSWindow and keeps it alive for the duration of the call.
    let ptr = unsafe { gdk_macos_surface_get_native_window(surface.as_ptr()) };
    let Some(native) = (unsafe { ptr.as_ref() }) else {
        return;
    };
    let geometry = monitor.geometry();
    let main_height = unsafe { CGDisplayBounds(CGMainDisplayID()) }.size.height;
    let frame = NSRect::new(
        NSPoint::new(
            geometry.x() as f64,
            main_height - (geometry.y() + geometry.height()) as f64,
        ),
        NSSize::new(geometry.width() as f64, geometry.height() as f64),
    );
    native.setStyleMask(NSWindowStyleMask::Borderless);
    native.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    native.setLevel(NSScreenSaverWindowLevel);
    native.setHasShadow(false);
    native.setHidesOnDeactivate(false);
    native.setFrame_display(frame, true);
    if debug {
        eprintln!(
            "[overlay] macOS current Space: frame={:?}, native_fullscreen={}, active_space={}",
            native.frame(),
            native.styleMask().contains(NSWindowStyleMask::FullScreen),
            native.isOnActiveSpace()
        );
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "quickshot-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            // Private directory: captures may contain sensitive information.
            use std::os::unix::fs::DirBuilderExt;
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("tạo thư mục tạm: {e}")),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn capture_all(debug: bool) -> Result<RgbaImage, String> {
    let mut count = 0;
    if unsafe { CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut count) } != 0 || count == 0 {
        return Err("macOS không tìm thấy màn hình đang hoạt động".into());
    }
    let mut ids = vec![0; count as usize];
    if unsafe { CGGetActiveDisplayList(count, ids.as_mut_ptr(), &mut count) } != 0 {
        return Err("macOS không đọc được danh sách màn hình".into());
    }
    ids.truncate(count as usize);
    if ids.is_empty() {
        return Err("macOS không tìm thấy màn hình đang hoạt động".into());
    }
    let displays: Vec<_> = ids
        .iter()
        .map(|&id| unsafe { CGDisplayBounds(id) })
        .collect();
    let temp = TempDir::new()?;
    let paths: Vec<_> = (0..ids.len())
        .map(|i| temp.0.join(format!("screen-{i}.png")))
        .collect();
    // screencapture writes one file per display, main display first, just like
    // CGGetActiveDisplayList. One invocation freezes all displays together.
    let result = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-t", "png"])
        .args(&paths)
        .output()
        .map_err(|e| format!("không chạy được screencapture: {e}"))?;
    if !result.status.success() {
        // Child processes can report false from the preflight API even when
        // their parent app has permission. Trust the actual capture first.
        if !unsafe { CGPreflightScreenCaptureAccess() } {
            unsafe { CGRequestScreenCaptureAccess() };
            return Err("Cần quyền chụp màn hình: System Settings → Privacy & Security → Screen & System Audio Recording. Bật quyền cho QuickShot (hoặc Terminal nếu chạy từ dòng lệnh), rồi thoát và mở lại ứng dụng. Nếu vừa build lại bản chưa ký Developer ID, gỡ mục QuickShot cũ và thêm lại bản .app mới.".into());
        }
        return Err(format!(
            "screencapture: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    let images: Vec<_> = paths
        .iter()
        .map(|path| {
            image::open(path)
                .map(|img| img.into_rgba8())
                .map_err(|e| format!("đọc {}: {e}", path.display()))
        })
        .collect::<Result<_, _>>()?;
    let canvas = compose_displays(&displays, &images);
    if debug {
        eprintln!(
            "[capture] macOS: {} màn hình, {}x{}",
            ids.len(),
            canvas.width(),
            canvas.height()
        );
    }
    Ok(canvas)
}

fn compose_displays(displays: &[Bounds], images: &[RgbaImage]) -> RgbaImage {
    let min_x = displays
        .iter()
        .map(|r| r.origin.x)
        .fold(f64::INFINITY, f64::min);
    let min_y = displays
        .iter()
        .map(|r| r.origin.y)
        .fold(f64::INFINITY, f64::min);
    let max_x = displays
        .iter()
        .map(|r| r.origin.x + r.size.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = displays
        .iter()
        .map(|r| r.origin.y + r.size.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let scale = displays
        .iter()
        .zip(images)
        .map(|(r, img)| img.width() as f64 / r.size.width)
        .fold(1.0, f64::max);
    let mut canvas = RgbaImage::new(
        ((max_x - min_x) * scale).round() as u32,
        ((max_y - min_y) * scale).round() as u32,
    );
    for (r, img) in displays.iter().zip(images) {
        let width = (r.size.width * scale).round() as u32;
        let height = (r.size.height * scale).round() as u32;
        let x = ((r.origin.x - min_x) * scale).round() as i64;
        let y = ((r.origin.y - min_y) * scale).round() as i64;
        if img.width() == width && img.height() == height {
            imageops::overlay(&mut canvas, img, x, y);
        } else {
            imageops::overlay(
                &mut canvas,
                &imageops::resize(img, width, height, imageops::FilterType::Lanczos3),
                x,
                y,
            );
        }
    }
    canvas
}

pub fn copy_png(png: &[u8]) -> Result<(), String> {
    let temp = TempDir::new()?;
    let path = temp.0.join("clipboard.png");
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    let result = Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv\nset the clipboard to (read (POSIX file (item 1 of argv)) as «class PNGf»)\nend run"])
        .arg(&path)
        .output()
        .map_err(|e| e.to_string())?;
    if result.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&result.stderr).trim().to_string())
    }
}

pub fn copy_text(text: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    let success = child.wait().is_ok_and(|s| s.success());
    written && success
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn bounds(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            origin: Point { x, y },
            size: Size { width, height },
        }
    }

    #[test]
    fn retina_pixels_are_preserved() {
        let image = RgbaImage::from_pixel(8, 6, Rgba([12, 34, 56, 255]));
        assert_eq!(
            compose_displays(&[bounds(0.0, 0.0, 4.0, 3.0)], &[image.clone()]),
            image
        );
    }

    #[test]
    fn mixed_scale_displays_with_negative_origins() {
        let red = Rgba([255, 0, 0, 255]);
        let green = Rgba([0, 255, 0, 255]);
        let images = [
            RgbaImage::from_pixel(4, 4, red),
            RgbaImage::from_pixel(2, 2, green),
        ];
        let canvas = compose_displays(
            &[bounds(0.0, 0.0, 2.0, 2.0), bounds(-2.0, -1.0, 2.0, 2.0)],
            &images,
        );
        assert_eq!(canvas.dimensions(), (8, 6));
        assert_eq!(*canvas.get_pixel(0, 0), green);
        assert_eq!(*canvas.get_pixel(3, 3), green);
        assert_eq!(*canvas.get_pixel(4, 2), red);
        assert_eq!(*canvas.get_pixel(7, 5), red);
        assert_eq!(*canvas.get_pixel(4, 0), Rgba([0, 0, 0, 0]));
    }
}
