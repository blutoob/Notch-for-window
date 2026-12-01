#![windows_subsystem = "windows"]

mod windows_tools;
mod workspace;

use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn main() {
    if let Err(error) = workspace::run() {
        unsafe {
            MessageBoxW(
                0,
                wide(&error.to_string()).as_ptr(),
                wide("Notch").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
}
