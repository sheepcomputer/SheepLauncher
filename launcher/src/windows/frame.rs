use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, DeleteObject, GetWindowRgnBox, SetWindowRgn,
    },
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub(super) fn virtual_display() -> bool {
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
    };
    let mut display = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    for i in 0.. {
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut display, 0) } == 0 {
            break;
        }
        if display.StateFlags & DISPLAY_DEVICE_ACTIVE != 0 {
            let name = String::from_utf16_lossy(&display.DeviceString).to_ascii_lowercase();
            if [
                "virtio",
                "virtualbox",
                "vmware",
                "microsoft basic display",
                "hyper-v",
            ]
            .iter()
            .any(|kind| name.contains(kind))
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn install(hwnd: HWND) {
    unsafe {
        if SetWindowSubclass(hwnd, Some(frame_proc), 2, 0) != 0 {
            refresh(hwnd);
        }
    }
}

fn refresh(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            return;
        }
        let mut rect = RECT::default();
        if IsZoomed(hwnd) != 0 || (GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_SYSMENU) == 0 {
            if GetWindowRgnBox(hwnd, &mut rect) != 0 {
                SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            }
            return;
        }
        let mut origin = POINT::default();
        let mut client = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
            || GetClientRect(hwnd, &mut client) == 0
            || client.right <= 0
            || client.bottom <= 0
        {
            return;
        }
        let x = origin.x - rect.left;
        let y = origin.y - rect.top;
        let diameter = (20 * GetDpiForWindow(hwnd) as i32 + 48) / 96;
        let region = CreateRoundRectRgn(
            x - 1,
            y,
            x + client.right + 2,
            y + client.bottom + 2,
            diameter,
            diameter,
        );
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    message: u32,
    wp: usize,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(frame_proc), id);
        }
        let result = DefSubclassProc(hwnd, message, wp, lp);
        match message {
            WM_SIZE | WM_DPICHANGED => refresh(hwnd),
            WM_NCHITTEST
                if (result == HTCLIENT as isize || result == HTTOP as isize)
                    && IsZoomed(hwnd) == 0
                    && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 =>
            {
                let mut point = POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                let mut bounds = RECT::default();
                if windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) != 0
                    && GetClientRect(hwnd, &mut bounds) != 0
                {
                    let edge = (5 * GetDpiForWindow(hwnd) as i32 + 48) / 96;
                    if result == HTTOP as isize {
                        return if point.x < edge * 2 {
                            HTTOPLEFT as isize
                        } else if point.x >= bounds.right - edge * 2 {
                            HTTOPRIGHT as isize
                        } else {
                            result
                        };
                    }
                    let left = point.x < edge;
                    let right = point.x >= bounds.right - edge;
                    let bottom = point.y >= bounds.bottom - edge;
                    return match (left, right, bottom) {
                        (true, _, true) => HTBOTTOMLEFT,
                        (_, true, true) => HTBOTTOMRIGHT,
                        (_, _, true) => HTBOTTOM,
                        (true, _, _) => HTLEFT,
                        (_, true, _) => HTRIGHT,
                        _ => HTCLIENT,
                    } as isize;
                }
            }
            _ => {}
        }
        result
    }
}
