use crate::windows_tools::{Request, WindowsTools};
use serde_json::{json, Value};
use std::{error::Error, io, path::PathBuf, sync::mpsc};
use tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::WindowBuilder,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Threading::CreateMutexW,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

const TITLE: &str = "Notch · Tiện ích";
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum Outline {
    Rounded,
    TopAttached,
    LeftEar,
    RightEar,
}
#[derive(serde::Deserialize)]
struct Shape(i32, i32, i32, i32, i32, Outline);

// Only the drawn notch and its popups should receive mouse input.
// Coordinates come from the WebView in physical client pixels.
fn shape_window(hwnd: HWND, boxes: &[Shape]) {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if region == 0 {
            return;
        }
        for &Shape(x, y, right, bottom, diameter, ref outline) in boxes.iter().take(10) {
            if x >= right || y >= bottom {
                continue;
            }
            let part = match outline {
                Outline::LeftEar | Outline::RightEar => {
                    // The SVG ear is the portion of a square outside a quarter ellipse.
                    let cx = if matches!(outline, Outline::LeftEar) {
                        x
                    } else {
                        right
                    };
                    let width = right - x;
                    let rect = CreateRectRgn(x, y, right, bottom);
                    let arc = CreateEllipticRgn(cx - width, y, cx + width, bottom + (bottom - y));
                    CombineRgn(rect, rect, arc, RGN_DIFF);
                    DeleteObject(arc);
                    rect
                }
                Outline::TopAttached => {
                    let rounded =
                        CreateRoundRectRgn(x, y, right + 1, bottom + 1, diameter, diameter);
                    let top = CreateRectRgn(x, y, right, y + (bottom - y) / 2);
                    CombineRgn(rounded, rounded, top, RGN_OR);
                    DeleteObject(top);
                    rounded
                }
                Outline::Rounded => {
                    CreateRoundRectRgn(x, y, right + 1, bottom + 1, diameter, diameter)
                }
            };
            if part != 0 {
                CombineRgn(region, region, part, RGN_OR);
                DeleteObject(part);
            }
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

pub fn run() -> Result<(), Box<dyn Error>> {
    unsafe {
        let handle = CreateMutexW(
            std::ptr::null(),
            0,
            crate::wide("Local\\Notch.Windows.Workspace.1").as_ptr(),
        );
        if handle == 0 {
            return Err(io::Error::last_os_error().into());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return Ok(());
        }
        // Hold the mutex for the lifetime of the event loop.
    }
    let event_loop = EventLoopBuilder::<Value>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_decorations(false)
        .with_resizable(false)
        .with_skip_taskbar(true)
        .with_always_on_top(true)
        .with_visible(false)
        .with_focused(false)
        .with_transparent(true)
        .with_undecorated_shadow(false)
        .build(&event_loop)?;
    let hwnd = window.hwnd();
    let position_window = || unsafe {
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY),
            &mut monitor,
        );
        let r = monitor.rcWork;
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let w = (820 * dpi / 96).min(r.right - r.left);
        let h = (830 * dpi / 96).min(r.bottom - r.top);
        window.set_outer_position(PhysicalPosition::new(
            r.left + (r.right - r.left - w) / 2,
            r.top,
        ));
        window.set_inner_size(PhysicalSize::new(w as u32, h as u32));
    };
    position_window();
    shape_window(hwnd, &[]);
    let profile = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Thiếu LOCALAPPDATA")?)
        .join("NotchPreview")
        .join("WebView");
    let mut context = WebContext::new(Some(profile));
    let proxy = event_loop.create_proxy();
    let busy_proxy = event_loop.create_proxy();
    let (send, receive) = mpsc::sync_channel::<Request>(4);
    std::thread::spawn(move || {
        let tools = WindowsTools::new();
        for request in receive {
            let kind = request.kind();
            let result = tools
                .as_ref()
                .map_err(ToString::to_string)
                .and_then(|api| api.handle(request));
            let detail = match result {
                Ok(data) => json!({"kind":kind, "data":data}),
                Err(error) => json!({"kind":kind, "error":error}),
            };
            if proxy.send_event(detail).is_err() {
                break;
            }
        }
    });
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_focused(false)
        .with_transparent(true)
        .with_https_scheme(true)
        .with_custom_protocol("notch".into(), |_, request| {
            let (status, mime, body): (u16, &str, &[u8]) = match request.uri().path() {
                "/" => (200,"text/html; charset=utf-8", include_bytes!("../ui/Notch.html")),
                "/lyrics.js" => (200,"text/javascript; charset=utf-8", include_bytes!("../ui/lyrics.js")),
                "/vendor/js-yaml.min.js" => (200,"text/javascript; charset=utf-8", include_bytes!("../ui/vendor/js-yaml.min.js")),
                "/vendor/js-yaml-LICENSE.txt" => (200,"text/plain", include_bytes!("../ui/vendor/js-yaml-LICENSE.txt")),
                "/fonts/Inter.ttf" => (200,"font/ttf", include_bytes!("../ui/fonts/Inter.ttf")),
                "/fonts/JetBrainsMono.ttf" => (200,"font/ttf", include_bytes!("../ui/fonts/JetBrainsMono.ttf")),
                "/fonts/Inter-OFL.txt" => (200,"text/plain", include_bytes!("../ui/fonts/Inter-OFL.txt")),
                "/fonts/JetBrainsMono-OFL.txt" => (200,"text/plain", include_bytes!("../ui/fonts/JetBrainsMono-OFL.txt")),
                _ => (404,"text/plain",b""),
            };
            wry::http::Response::builder()
                .status(status)
                .header("Content-Type",mime)
                .header("Content-Security-Policy", "default-src 'none'; script-src 'self' 'unsafe-inline'; connect-src https://lrclib.net; style-src 'unsafe-inline'; font-src 'self'; img-src data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-src 'none'")
                .body(std::borrow::Cow::Borrowed(body)).unwrap()
        })
        .with_url(if std::env::args().nth(1).as_deref() == Some("--workspace") { "notch://localhost/#workspace" } else { "notch://localhost/" })
        .with_navigation_handler(|url| matches!(url.split('#').next().unwrap_or(""), "https://notch.localhost/" | "notch://localhost/"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            if let Some(rects) = request.body().strip_prefix("shape:") {
                if rects.len() < 500 {
                    if let Ok(boxes) = serde_json::from_str::<Vec<Shape>>(rects) {
                        shape_window(hwnd, &boxes);
                    }
                }
                return;
            }
            if request.body().len() <= 6_000_000 {
                if let Ok(message) = serde_json::from_str::<Request>(request.body()) {
                    let kind = message.kind();
                    if send.try_send(message).is_err() {
                        let _ = busy_proxy.send_event(json!({"kind": kind, "error":"Tiện ích đang bận. Hãy thử lại."}));
                    }
                }
            }
        })
        .build(&window)?;
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    // WebView2 can coalesce re-entry at the exact pixel where the pointer last left.
    // Forward only boundary crossings. The supplied page owns all animation and delays.
    let interval = std::time::Duration::from_millis(80);
    let mut next_check = std::time::Instant::now();
    let mut over = false;
    event_loop.run(move |event, _, control| {
        let now = std::time::Instant::now();
        if now >= next_check {
            next_check = now + interval;
            unsafe {
                let mut point = POINT { x: 0, y: 0 };
                if GetCursorPos(&mut point) != 0 {
                    let hit = WindowFromPoint(point);
                    let inside = hit == hwnd || IsChild(hwnd, hit) != 0;
                    if inside != over {
                        over = inside;
                        let event = if inside { "notch-enter" } else { "notch-leave" };
                        let _ = webview.evaluate_script(&format!(
                            "window.dispatchEvent(new Event('{event}'))"
                        ));
                    }
                }
            }
        }
        *control = ControlFlow::WaitUntil(next_check);
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested | WindowEvent::Destroyed,
                ..
            } => *control = ControlFlow::Exit,
            Event::UserEvent(detail) => {
                let _ = webview.evaluate_script(&format!(
                    "window.dispatchEvent(new CustomEvent('notch-native',{{detail:{detail}}}))"
                ));
            }
            _ => {}
        }
    })
}
