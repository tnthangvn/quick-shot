//! Global shortcuts are configured by the user through macOS Shortcuts.

pub fn current_binding() -> Option<String> {
    None
}

pub fn default_command(_desktop_id: &str) -> String {
    std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "quickshot".into())
}

pub fn install(_binding: &str, _command: &str) -> Result<String, String> {
    Err("macOS: tạo phím tắt trong Shortcuts với hành động Run Shell Script chạy binary quickshot kèm tham số gui, rồi gán tổ hợp phím. QuickShot chưa tự đăng ký phím tắt toàn cục trên macOS.".into())
}

pub fn remove() -> Result<String, String> {
    Ok("macOS: gỡ phím tắt QuickShot trong ứng dụng Shortcuts.".into())
}
