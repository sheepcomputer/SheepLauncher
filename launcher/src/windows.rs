#[path = "windows/hotkeys.rs"]
mod hotkeys;
#[path = "windows/shaders.rs"]
mod shaders;
#[path = "windows/taskbar.rs"]
mod taskbar;
pub(crate) use taskbar::Taskbar;
#[path = "windows/background.rs"]
mod background;
pub use background::PaperPreview;
#[path = "windows/clipboard.rs"]
mod clipboard;
#[path = "windows/dialogs.rs"]
mod dialogs;
#[path = "macos/dock_icon.rs"]
pub(crate) mod dock_icon;
#[path = "windows/frame.rs"]
mod frame;
#[path = "windows/games.rs"]
mod games;
#[path = "windows/language.rs"]
mod language;

pub use clipboard::copy_screenshots;
pub(crate) use dialogs::{pick_directory_in, pick_download_file, pick_files_in};
pub(crate) use games::{GameWindows, PaneOcclusion};
pub use language::language_name;

use gpui::{App, Bounds, Pixels, Window, WindowBounds, WindowOptions, px, size};
use std::{io, path::Path, ptr};
use windows_sys::Win32::{
    Graphics::Dwm::DwmGetColorizationColor,
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SPI_GETCLIENTAREAANIMATION,
        SystemParametersInfoW,
    },
};
use windows_sys::w;

fn native_window(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    Some(handle.hwnd.get() as _)
}

pub(crate) fn round_window(window: &Window) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };
    if let Some(hwnd) = native_window(window) {
        let preference = DWMWCP_ROUND;
        let border = DWMWA_COLOR_NONE;
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                (&raw const border).cast(),
                size_of_val(&border) as u32,
            );
            let result = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const preference).cast(),
                size_of_val(&preference) as u32,
            );
            if result < 0
                || window
                    .gpu_specs()
                    .is_none_or(|gpu| gpu.is_software_emulated)
                || frame::virtual_display()
            {
                frame::install(hwnd);
            }
        }
    }
}

pub(crate) fn start_window_drag(window: &Window) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::ReleaseCapture,
        WindowsAndMessaging::{GetMessagePos, HTCAPTION, PostMessageW, SC_MOVE, WM_SYSCOMMAND},
    };
    if let Some(hwnd) = native_window(window) {
        unsafe {
            ReleaseCapture();
            PostMessageW(
                hwnd,
                WM_SYSCOMMAND,
                (SC_MOVE | HTCAPTION) as usize,
                GetMessagePos() as isize,
            );
        }
    }
}

pub(crate) fn close_window(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    if let Some(hwnd) = native_window(window) {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

pub(crate) fn toggle_zoom(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SC_MAXIMIZE, SC_RESTORE, WM_SYSCOMMAND,
    };
    if let Some(hwnd) = native_window(window) {
        let command = if window.is_maximized() {
            SC_RESTORE
        } else {
            SC_MAXIMIZE
        };
        unsafe {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
        }
    }
}

pub(crate) fn overview_window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(960.), px(640.)),
            cx,
        ))),
        window_min_size: Some(size(px(600.), px(320.))),
        ..Default::default()
    }
}

pub(crate) fn settings_window_options(
    opening_height: Pixels,
    minimum_height: Pixels,
    cx: &App,
) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(900.), opening_height),
            cx,
        ))),
        window_min_size: Some(size(px(700.), minimum_height)),
        is_minimizable: false,
        ..Default::default()
    }
}

pub(crate) enum SettingsWindow {
    Launcher,
    Instance,
    CreateInstance,
    Accounts,
    ThemeEditor,
    AddPlayer,
    JavaDetection,
}

pub(crate) fn configure_settings_window(window: &Window, _: SettingsWindow) {
    window.activate_window();
}

pub fn open_folder(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<_> = dunce::simplified(path)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            ptr::null_mut(),
            w!("open"),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            1,
        )
    };
    if result as usize <= 32 {
        return Err(io::Error::other(
            "Couldn’t open the folder in File Explorer.",
        ));
    }
    Ok(())
}

pub fn reduce_motion() -> bool {
    let mut enabled = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        ) != 0
            && enabled == 0
    }
}

pub fn system_light() -> bool {
    let mut light = 1u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        );
    }
    light != 0
}

pub fn system_accent() -> Option<u32> {
    let mut color = 0;
    let mut opaque = 0;
    (unsafe { DwmGetColorizationColor(&mut color, &mut opaque) } >= 0).then_some(color & 0xffffff)
}

pub fn frontmost_pid() -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    }
    pid
}

pub fn pane_resize_cursor(cursor: Option<gpui::CursorStyle>) {
    use gpui::CursorStyle;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let id = match cursor {
        Some(CursorStyle::ResizeColumn) => IDC_SIZEWE,
        Some(CursorStyle::ResizeRow) => IDC_SIZENS,
        Some(CursorStyle::ResizeUpLeftDownRight) => IDC_SIZENWSE,
        Some(CursorStyle::ResizeUpRightDownLeft) => IDC_SIZENESW,
        _ => IDC_ARROW,
    };
    unsafe {
        SetCursor(LoadCursorW(ptr::null_mut(), id));
    }
}
