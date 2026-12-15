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
///   khi chạy lệnh dòng lệnh từ cmd/PowerShell thì gắn vào console cha để `--help`,
///   `screens`... vẫn in ra.
/// - Tiến trình nền và giao diện thì KHÔNG gắn console: gắn vào sẽ giữ cửa sổ cmd của
///   install.cmd mở mãi (không đóng bằng phím được) và đóng cửa sổ đó thì tắt luôn
///   tiến trình nền.
pub fn init() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if wants_console(std::env::args().skip(1)) {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Lệnh có cần in ra console không. Không lệnh con = mở giao diện.
fn wants_console(args: impl Iterator<Item = String>) -> bool {
    let mut debug = false;
    let mut sub: Option<String> = None;
    let mut skip_value = false;
    for a in args {
        if skip_value {
            skip_value = false;
            continue;
        }
        match a.as_str() {
            "--debug" => debug = true,
            "-d" | "--delay" => skip_value = true,
            s if s.starts_with('-') => {
                // --help, --version, -h, -V... luôn cần in ra.
                if sub.is_none() {
                    return true;
                }
            }
            s => {
                if sub.is_none() {
                    sub = Some(s.to_string());
                }
            }
        }
    }
    match sub.as_deref() {
        Some("daemon") => false,
        None | Some("gui") | Some("settings") => debug,
        _ => true,
    }
}

/// Đưa cửa sổ của chính tiến trình này lên trước để nhận bàn phím.
///
/// Windows chặn ứng dụng tự giành focus; cửa sổ chụp mở từ tiến trình nền đôi khi
/// hiện lên nhưng phím vẫn đi vào ứng dụng cũ (bấm Esc, Enter, Ctrl+C không ăn).
/// Khi đó gắn tạm luồng nhập của cửa sổ đang giữ focus vào luồng này rồi gọi
/// SetForegroundWindow, cách Windows cho phép.
pub fn take_keyboard_focus(debug: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, SetFocus,
        VK_MENU,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetCursorPos, GetForegroundWindow, GetWindowRect,
        GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
    };
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::System::Threading::AttachThreadInput;

    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(lp as *mut Vec<HWND>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
                list.push(hwnd);
            }
            1
        }
    }

    unsafe {
        let mut mine: Vec<HWND> = Vec::new();
        EnumWindows(Some(collect), &mut mine as *mut Vec<HWND> as LPARAM);
        if mine.is_empty() {
            return;
        }
        let fg = GetForegroundWindow();
        if mine.contains(&fg) {
            return;
        }
        // Ưu tiên cửa sổ trên màn hình đang có con trỏ chuột.
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let target = mine
            .iter()
            .copied()
            .find(|&h| {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(h, &mut r) != 0
                    && pt.x >= r.left
                    && pt.x < r.right
                    && pt.y >= r.top
                    && pt.y < r.bottom
            })
            .unwrap_or(mine[0]);

        let me = GetCurrentThreadId();
        let fg_thread = if fg.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, null_mut())
        };
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(fg_thread, me, 1) != 0;
        BringWindowToTop(target);
        let mut ok = SetForegroundWindow(target) != 0;
        if !ok {
            // Một lần bấm-nhả Alt mở khoá SetForegroundWindow (Windows coi như người dùng
            // vừa thao tác), không gõ ký tự nào vào đâu.
            let key = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_MENU,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [key(0), key(KEYEVENTF_KEYUP)];
            SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
            ok = SetForegroundWindow(target) != 0;
        }
        SetFocus(target);
        if attached {
            AttachThreadInput(fg_thread, me, 0);
        }
        if debug {
            eprintln!("[focus] giành bàn phím: {}", if ok { "được" } else { "không được" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wants_console;
    fn w(a: &[&str]) -> bool {
        wants_console(a.iter().map(|s| s.to_string()))
    }
    #[test]
    fn console_rules() {
        assert!(!w(&[]));
        assert!(!w(&["gui"]));
        assert!(!w(&["settings"]));
        assert!(!w(&["daemon", "--key", "Print"]));
        assert!(w(&["--debug", "gui"]));
        assert!(w(&["-d", "2", "--debug"]));
        assert!(!w(&["-d", "2", "gui"]));
        assert!(w(&["--help"]));
        assert!(w(&["--version"]));
        assert!(w(&["screens"]));
        assert!(w(&["full", "-o", "a.png"]));
        assert!(w(&["hotkey", "--key", "Print"]));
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
