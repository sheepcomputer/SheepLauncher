use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Shell::{ITaskbarList3, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TaskbarList},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Progress {
    #[default]
    Idle,
    Busy,
    Fraction(u64, u64),
}

fn combine(mut launches: impl Iterator<Item = Option<(i64, i64)>>) -> Progress {
    match launches.next() {
        None => Progress::Idle,
        Some(Some((done, total))) if total > 0 && done >= 0 && launches.next().is_none() => {
            Progress::Fraction(done.min(total) as u64, total as u64)
        }
        _ => Progress::Busy,
    }
}

#[derive(Default)]
pub(crate) struct Taskbar {
    previous: Progress,
    icon: Option<&'static str>,
    handles: Option<(HICON, HICON)>,
}

impl Taskbar {
    pub(crate) fn update(
        &mut self,
        window: &gpui::Window,
        launches: impl Iterator<Item = Option<(i64, i64)>>,
    ) {
        let next = combine(launches);
        if self.previous == next {
            return;
        }
        let Some(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw())
        else {
            return;
        };
        let host = HWND(handle.hwnd.get() as _);
        unsafe {
            let Ok(taskbar) =
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            else {
                return;
            };
            if taskbar.HrInit().is_err() {
                return;
            }
            let status = match next {
                Progress::Idle => taskbar.SetProgressState(host, TBPF_NOPROGRESS),
                Progress::Busy => taskbar.SetProgressState(host, TBPF_INDETERMINATE),
                Progress::Fraction(done, total) => taskbar
                    .SetProgressState(host, TBPF_NORMAL)
                    .and_then(|_| taskbar.SetProgressValue(host, done, total)),
            };
            if status.is_ok() {
                self.previous = next;
            }
        }
    }
}

#[test]
fn windows_taskbar_tracks_active_launches() {
    assert_eq!(combine(std::iter::empty()), Progress::Idle);
    assert_eq!(combine([None].into_iter()), Progress::Busy);
    assert_eq!(
        combine([Some((7, 10))].into_iter()),
        Progress::Fraction(7, 10)
    );
    assert_eq!(
        combine([Some((7, 10)), Some((8, 9))].into_iter()),
        Progress::Busy
    );
}

impl Taskbar {
    pub(crate) fn sync_icon(&mut self, window: &gpui::Window, light: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON,
        };
        let (name, pixels) = super::dock_icon::window_artwork(light);
        if self.icon == Some(name) {
            return;
        }
        let Some(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw())
        else {
            return;
        };
        let host = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        let Some((big, small)) = window_icons(pixels) else {
            return;
        };
        unsafe {
            SendMessageW(host, WM_SETICON, ICON_BIG as usize, big as isize);
            SendMessageW(host, WM_SETICON, ICON_SMALL as usize, small as isize);
        }
        if let Some((old_big, old_small)) = self.handles.replace((big, small)) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(old_big);
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(old_small);
            }
        }
        self.icon = Some(name);
    }
}

use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HICON};

impl Drop for Taskbar {
    fn drop(&mut self) {
        if let Some((big, small)) = self.handles.take() {
            unsafe {
                DestroyIcon(big);
                DestroyIcon(small);
            }
        }
    }
}

fn window_icons(pixels: &[u8]) -> Option<(HICON, HICON)> {
    use image::ImageEncoder;
    let mut rgba = pixels.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&rgba, 128, 128, image::ExtendedColorType::Rgba8)
        .ok()?;
    let create = |size| unsafe {
        CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x30000, size, size, 0)
    };
    let big = create(48);
    if big.is_null() {
        return None;
    }
    let small = create(16);
    if small.is_null() {
        unsafe {
            DestroyIcon(big);
        }
        return None;
    }
    Some((big, small))
}

#[test]
fn windows_taskbar_icon_artwork() {
    for light in [false, true] {
        let (_, pixels) = super::dock_icon::window_artwork(light);
        let (big, small) = window_icons(pixels).unwrap();
        unsafe {
            DestroyIcon(big);
            DestroyIcon(small);
        }
    }
}
