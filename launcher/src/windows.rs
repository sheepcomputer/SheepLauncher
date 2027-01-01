#[path = "windows/games.rs"]
mod games;
pub(crate) use games::{GameWindows, PaneOcclusion};
#[path = "macos/dock_icon.rs"]
pub(crate) mod dock_icon;

use async_channel::Receiver;
use gpui::{App, Bounds, Pixels, Window, WindowBounds, WindowOptions, px, size};
use std::{
    io,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Graphics::Dwm::DwmGetColorizationColor,
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SPI_GETCLIENTAREAANIMATION,
        SystemParametersInfoW,
    },
};
use windows_sys::w;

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
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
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

pub fn language_name(code: &str) -> String {
    code.to_owned()
}

pub fn frontmost_pid() -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    }
    pid
}

fn pick_paths(cx: &App, directories: bool, multiple: bool) -> Receiver<Vec<PathBuf>> {
    let (send, receive) = async_channel::bounded(1);
    let result = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: !directories,
        directories,
        multiple,
        prompt: None,
    });
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(paths))) = result.await {
            let _ = send.try_send(paths);
        }
    })
    .detach();
    receive
}

pub(crate) fn pick_files_in(
    cx: &App,
    _: &Window,
    directory: &Path,
    multiple: bool,
) -> io::Result<Receiver<Vec<PathBuf>>> {
    std::fs::create_dir_all(directory)?;
    Ok(pick_paths(cx, false, multiple))
}

pub(crate) fn pick_directory_in(
    cx: &App,
    _: &Window,
    _: &Path,
) -> io::Result<Receiver<Vec<PathBuf>>> {
    Ok(pick_paths(cx, true, false))
}

pub(crate) fn pick_download_file(cx: &App, _: &Window) -> io::Result<Receiver<Vec<PathBuf>>> {
    Ok(pick_paths(cx, false, false))
}

pub fn copy_screenshots(paths: &[PathBuf], image: bool, cx: &mut App) -> bool {
    if !image || paths.len() != 1 {
        return false;
    }
    let Ok(bytes) = std::fs::read(&paths[0]) else {
        return false;
    };
    cx.write_to_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(
        gpui::ImageFormat::Png,
        bytes,
    )));
    true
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

pub enum PaperPreview {}
impl PaperPreview {
    pub fn new(_: &str, _: async_channel::Sender<String>) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Animated backgrounds require WebKit.",
        ))
    }
    pub fn draw(&self, _: &serde_json::Value) {
        match *self {}
    }
    pub fn position(&self, _: &Window, _: Bounds<Pixels>, _: bool, _: Pixels) {
        match *self {}
    }
    pub fn hide(&self) {
        match *self {}
    }
}
