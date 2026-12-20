#![windows_subsystem = "windows"]
fn main() {
    unsafe {
        use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
        let initialized = OleInitialize(std::ptr::null()) >= 0;
        if let Err(e) = maccy::ui::start() {
            let title = maccy::localization::t("Maccy could not start");
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                wide(&e.to_string()).as_ptr(),
                wide(title).as_ptr(),
                16,
            );
        }
        if initialized {
            OleUninitialize();
        }
    }
}
