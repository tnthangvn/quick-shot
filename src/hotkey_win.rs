//! Phím tắt toàn cục trên Windows.
//!
//! Windows không có chỗ "gán lệnh cho phím" như GNOME, nên quickshot chạy một tiến
//! trình nền nhỏ (`quickshot daemon`) giữ phím bằng `RegisterHotKey`; bấm phím thì nó
//! mở `quickshot gui`. Tiến trình nền tự chạy khi đăng nhập nhờ khoá
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, FindWindowW, GetMessageW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WNDCLASSW,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "QuickShot";
const KEYBOARD_KEY: &str = r"Control Panel\Keyboard";
/// Windows 11 mặc định dùng phím Print để mở Snipping Tool.
const SNIPPING_VALUE: &str = "PrintScreenKeyForSnippingEnabled";
/// Tên lớp cửa sổ ẩn của tiến trình nền, để tìm và tắt nó khi đổi phím.
const DAEMON_CLASS: &str = "QuickShotHotkeyDaemon";

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn reg_set_string(sub: &str, name: &str, value: &str) -> Result<(), String> {
    let data = wide(value);
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("ghi registry {sub}\\{name} lỗi (mã {rc})"))
    }
}

fn reg_set_dword(sub: &str, name: &str, value: u32) -> Result<(), String> {
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            wide(name).as_ptr(),
            REG_DWORD,
            (&value as *const u32).cast(),
            4,
        )
    };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("ghi registry {sub}\\{name} lỗi (mã {rc})"))
    }
}

fn reg_delete(sub: &str, name: &str) {
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(sub).as_ptr(), wide(name).as_ptr());
    }
}

fn reg_get_string(sub: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Đọc phím từ chuỗi kiểu GTK: `Print`, `<Shift>Print`, `<Ctrl><Alt>a`, `<Super>s`, `F12`.
pub fn parse_key(spec: &str) -> Result<(u32, u32), String> {
    let mut rest = spec.trim();
    let mut mods = 0u32;
    while let Some(r) = rest.strip_prefix('<') {
        let Some(end) = r.find('>') else {
            return Err(format!("phím không hợp lệ: {spec}"));
        };
        let m = &r[..end];
        mods |= match m.to_ascii_lowercase().as_str() {
            "control" | "ctrl" | "primary" => MOD_CONTROL,
            "shift" => MOD_SHIFT,
            "alt" | "mod1" => MOD_ALT,
            "super" | "meta" | "win" | "mod4" => MOD_WIN,
            other => return Err(format!("phím bổ trợ lạ: <{other}>")),
        };
        rest = &r[end + 1..];
    }
    let k = rest.trim();
    let lower = k.to_ascii_lowercase();
    let vk: u32 = match lower.as_str() {
        "print" | "printscreen" | "sys_req" => 0x2C,
        "space" => 0x20,
        "return" | "enter" => 0x0D,
        "escape" | "esc" => 0x1B,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "page_up" | "prior" => 0x21,
        "page_down" | "next" => 0x22,
        "pause" => 0x13,
        "scroll_lock" => 0x91,
        _ => {
            if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                if (1..=24).contains(&n) {
                    0x70 + n - 1
                } else {
                    return Err(format!("phím không hỗ trợ: {k}"));
                }
            } else if k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) {
                k.to_ascii_uppercase().chars().next().unwrap() as u32
            } else {
                return Err(format!("phím không hỗ trợ: {k}"));
            }
        }
    };
    Ok((mods, vk))
}

/// Phím đang gán (đọc từ lệnh tự chạy khi đăng nhập).
pub fn current_binding() -> Option<String> {
    let cmd = reg_get_string(RUN_KEY, RUN_VALUE)?;
    let rest = cmd.split("--key").nth(1)?.trim();
    let key = rest.trim_matches('"').trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// Trên Windows lệnh chạy luôn là chính file quickshot.exe này.
pub fn default_command(_desktop_id: &str) -> String {
    exe_path()
}

fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "quickshot.exe".into())
}

/// Tắt tiến trình nền đang chạy (nếu có).
fn stop_daemon() -> bool {
    unsafe {
        let hwnd = FindWindowW(wide(DAEMON_CLASS).as_ptr(), null());
        if hwnd.is_null() {
            return false;
        }
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    true
}

pub fn install(key: &str, _command: &str) -> Result<String, String> {
    parse_key(key)?;
    let exe = exe_path();
    reg_set_string(
        RUN_KEY,
        RUN_VALUE,
        &format!("\"{exe}\" daemon --key \"{key}\""),
    )?;
    let mut note = String::new();
    if parse_key(key)?.1 == 0x2C {
        // Nhả phím Print khỏi Snipping Tool (Windows 11).
        if reg_set_dword(KEYBOARD_KEY, SNIPPING_VALUE, 0).is_ok() {
            note = "\nĐã tắt \"Dùng phím Print để mở Snipping Tool\" (có thể cần đăng xuất \
                    rồi vào lại mới có hiệu lực)."
                .into();
        }
    }
    stop_daemon();
    std::process::Command::new(&exe)
        .args(["daemon", "--key", key])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("không chạy được tiến trình nền: {e}"))?;
    Ok(format!(
        "Đã gán {key} → quickshot (tự chạy khi đăng nhập Windows).{note}\n\
         Gỡ: quickshot hotkey --remove"
    ))
}

pub fn remove() -> Result<String, String> {
    let was_running = stop_daemon();
    let had = reg_get_string(RUN_KEY, RUN_VALUE).is_some();
    reg_delete(RUN_KEY, RUN_VALUE);
    // Trả phím Print về mặc định của Windows.
    reg_delete(KEYBOARD_KEY, SNIPPING_VALUE);
    if had || was_running {
        Ok("Đã gỡ phím tắt quickshot.".into())
    } else {
        Ok("Chưa có phím tắt nào của quickshot.".into())
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Tiến trình nền: giữ phím tắt, bấm phím thì mở giao diện chụp.
pub fn run_daemon(key: &str) -> i32 {
    let (mods, vk) = match parse_key(key) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("quickshot: {e}");
            return 2;
        }
    };
    // Chỉ một tiến trình nền: tắt bản cũ (vd sau khi đổi phím).
    stop_daemon();
    unsafe {
        let class = wide(DAEMON_CLASS);
        let hinst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            eprintln!("quickshot: không tạo được cửa sổ nền");
            return 1;
        }
        if RegisterHotKey(hwnd, 1, mods | MOD_NOREPEAT, vk) == 0 {
            eprintln!("quickshot: phím {key} đang bị chương trình khác giữ");
            DestroyWindow(hwnd);
            return 1;
        }
        let exe = exe_path();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                // Ta vừa nhận phím nên được quyền cho cửa sổ chụp lên trước.
                AllowSetForegroundWindow(ASFW_ANY);
                let _ = std::process::Command::new(&exe)
                    .arg("gui")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterHotKey(hwnd, 1);
    }
    0
}
