//! Phần riêng cho Windows: khởi tạo tiến trình, chụp màn hình bằng GDI,
//! danh sách màn hình vật lý, clipboard.

use crate::model::{MonitorInfo, Rect};
use image::RgbaImage;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
    GetDIBits, HDC, HMONITOR, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Gọi đầu tiên trong `main`.
///
/// - Bật DPI-aware theo từng màn hình, để GDI trả về pixel thật (không bị Windows
///   phóng to mờ) và toạ độ màn hình là toạ độ vật lý.
/// - File thực thi là ứng dụng cửa sổ (không bật cửa sổ console khi bấm phím tắt);
///   khi chạy từ cmd/PowerShell thì gắn vào console cha để `--help`, `screens`... vẫn in ra.
pub fn init() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Khung bao toàn bộ desktop ảo (mọi màn hình), toạ độ vật lý.
fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Chụp toàn bộ desktop ảo thành một ảnh — tương đương ảnh ghép mà portal trả về trên Linux.
pub fn capture_virtual_screen() -> Result<RgbaImage, String> {
    let (x, y, w, h) = virtual_screen();
    if w <= 0 || h <= 0 {
        return Err("không đọc được kích thước màn hình".into());
    }
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("GetDC lỗi".into());
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // âm = hàng trên cùng trước
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        SelectObject(mem, old);
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            buf.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);

        if ok == 0 {
            return Err("BitBlt lỗi".into());
        }
        if lines != h {
            return Err(format!("GetDIBits chỉ đọc được {lines}/{h} dòng"));
        }
        // BGRA → RGBA, alpha của GDI không dùng được nên đặt đặc.
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        RgbaImage::from_raw(w as u32, h as u32, buf).ok_or_else(|| "ảnh lỗi kích thước".into())
    }
}

unsafe extern "system" fn collect_monitor(
    _m: HMONITOR,
    _dc: HDC,
    rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    unsafe {
        let v = &mut *(data as *mut Vec<RECT>);
        v.push(*rect);
    }
    1
}

/// Các màn hình vật lý, toạ độ tính từ góc trên-trái của ảnh chụp desktop ảo.
pub fn physical_monitors() -> Vec<Rect> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            &mut rects as *mut Vec<RECT> as LPARAM,
        );
    }
    let (vx, vy, _, _) = virtual_screen();
    rects
        .iter()
        .map(|r| {
            Rect::new(
                (r.left - vx) as f64,
                (r.top - vy) as f64,
                (r.right - r.left) as f64,
                (r.bottom - r.top) as f64,
            )
        })
        .collect()
}

/// Đặt lại vùng ảnh của từng màn hình theo toạ độ vật lý thật. Cần khi các màn
/// hình có scale khác nhau (laptop 150% + màn rời 100%): khi đó toạ độ logic của
/// GTK không còn tỉ lệ đều với ảnh chụp.
pub fn refine_monitors(monitors: &mut [MonitorInfo], debug: bool) {
    let phys = physical_monitors();
    let logical: Vec<Rect> = monitors.iter().map(|m| m.logical).collect();
    let Some(pairs) = crate::model::pair_by_layout(&logical, &phys) else {
        if debug {
            eprintln!(
                "[monitor] Windows: {} màn hình GDK, {} màn hình vật lý — giữ cách tính chung",
                logical.len(),
                phys.len()
            );
        }
        return;
    };
    for (m, p) in monitors.iter_mut().zip(pairs) {
        let c = phys[p];
        m.canvas = c;
        m.sx = c.w / m.logical.w.max(1.0);
        m.sy = c.h / m.logical.h.max(1.0);
        if debug {
            eprintln!(
                "[monitor {}] vật lý=({},{} {}x{}) r=({:.3},{:.3})",
                m.index, c.x, c.y, c.w, c.h, m.sx, m.sy
            );
        }
    }
}

/// Copy ảnh vào clipboard Windows. Nội dung vẫn còn sau khi quickshot thoát.
pub fn copy_image(img: &RgbaImage) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_image(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    })
    .map_err(|e| e.to_string())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_owned()).map_err(|e| e.to_string())
}
