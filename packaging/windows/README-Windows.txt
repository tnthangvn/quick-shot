QuickShot cho Windows 10/11 (64-bit)
====================================

Không cần cài Rust hay GTK: mọi thứ đã nằm sẵn trong thư mục này.

Cài:     bấm đúp install.cmd
         -> copy vào %LOCALAPPDATA%\Programs\QuickShot, tạo lối tắt Start Menu,
            gán phím Print (tự chạy khi đăng nhập).
Dùng:    bấm Print, kéo chuột chọn vùng (qua được nhiều màn hình), Enter để copy,
         Ctrl+S để lưu vào thư mục Pictures\Screenshots. Esc để thoát.
Chạy thử không cài: bin\quickshot.exe
Đổi phím: mở "QuickShot - Cài đặt" trong Start Menu, hoặc
         bin\quickshot.exe hotkey --key "<Ctrl><Shift>s"
Gỡ:      bấm đúp uninstall.cmd (trong %LOCALAPPDATA%\Programs\QuickShot)
Cấu hình: %APPDATA%\quickshot\config.toml

Lưu ý:
- Windows 11 dùng phím Print để mở Snipping Tool. Lúc gán phím Print, QuickShot tắt
  tuỳ chọn đó; nếu Print vẫn mở Snipping Tool thì đăng xuất rồi vào lại, hoặc vào
  Settings > Accessibility > Keyboard và tắt "Use the Print screen key to open screen capture".
- SmartScreen có thể cảnh báo vì file chưa ký số: chọn "More info" > "Run anyway".
