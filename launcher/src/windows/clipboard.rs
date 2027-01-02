use gpui::App;
use std::{os::windows::ffi::OsStrExt, path::PathBuf, ptr};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::{CF_DIB, CF_HDROP},
    },
    UI::{Input::KeyboardAndMouse::GetActiveWindow, Shell::DROPFILES},
};

pub fn copy_screenshots(paths: &[PathBuf], image: bool, _: &mut App) -> bool {
    if image {
        let [path] = paths else { return false };
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let Some(dib) = bitmap(&bytes) else {
            return false;
        };
        return publish(CF_DIB.into(), &dib);
    }

    let Some(files) = file_list(paths) else {
        return false;
    };
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: 1,
        ..Default::default()
    };
    let mut bytes = vec![0u8; size_of::<DROPFILES>() + size_of_val(files.as_slice())];
    unsafe {
        bytes
            .as_mut_ptr()
            .cast::<DROPFILES>()
            .write_unaligned(header);
        ptr::copy_nonoverlapping(
            files.as_ptr().cast::<u8>(),
            bytes.as_mut_ptr().add(size_of::<DROPFILES>()),
            size_of_val(files.as_slice()),
        );
    }
    publish(CF_HDROP.into(), &bytes)
}

fn bitmap(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let mut dib = vec![0u8; 40];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&image.width().to_le_bytes());
    dib[8..12].copy_from_slice(&image.height().to_le_bytes());
    dib[12] = 1;
    dib[14] = 32;
    dib.reserve(image.as_raw().len());
    for row in image.rows().rev() {
        for pixel in row {
            let [r, g, b, a] = pixel.0;
            dib.extend_from_slice(&[b, g, r, a]);
        }
    }
    Some(dib)
}

fn with_clipboard(
    owner: windows_sys::Win32::Foundation::HWND,
    write: impl FnOnce() -> bool,
) -> bool {
    if owner.is_null() || unsafe { OpenClipboard(owner) } == 0 {
        return false;
    }
    let copied = write();
    unsafe {
        CloseClipboard();
    }
    copied
}

fn publish(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            return false;
        }
        let data = GlobalLock(memory);
        if data.is_null() {
            GlobalFree(memory);
            return false;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
        GlobalUnlock(memory);
        let copied = with_clipboard(GetActiveWindow(), || {
            EmptyClipboard() != 0 && !SetClipboardData(format, memory).is_null()
        });
        if !copied {
            GlobalFree(memory);
        }
        copied
    }
}

fn file_list(paths: &[PathBuf]) -> Option<Vec<u16>> {
    if paths.is_empty() {
        return None;
    }
    let mut files = Vec::new();
    for path in paths {
        let path = std::path::absolute(path).ok()?;
        let path = dunce::simplified(&path);
        for unit in path.as_os_str().encode_wide() {
            if unit == 0 {
                return None;
            }
            files.push(unit);
        }
        files.push(0);
    }
    files.push(0);
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_screenshot_missing_owner_preserves_clipboard() {
        assert!(!with_clipboard(ptr::null_mut(), || panic!(
            "unexpected write"
        )));
    }

    #[test]
    fn windows_screenshot_busy_clipboard() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let make_window = || {
                CreateWindowExW(
                    0,
                    windows_sys::w!("STATIC"),
                    ptr::null(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            let owner = make_window();
            let contender = make_window();
            assert!(!owner.is_null() && !contender.is_null());
            let locked = OpenClipboard(owner) != 0;
            let handle = contender as usize;
            let busy = std::thread::spawn(move || !with_clipboard(handle as _, || true)).join();
            if locked {
                CloseClipboard();
            }
            DestroyWindow(contender);
            DestroyWindow(owner);
            assert!(locked);
            assert!(busy.unwrap());
        }
    }

    #[test]
    fn windows_screenshot_bitmap() {
        assert!(bitmap(b"bad").is_none());
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_raw(1, 2, vec![1, 2, 3, 255, 4, 5, 6, 255])
            .unwrap()
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(
            &bitmap(png.get_ref()).unwrap()[40..],
            &[6, 5, 4, 255, 3, 2, 1, 255]
        );
    }
    #[test]
    fn windows_screenshot_file_list() {
        let paths = [
            PathBuf::from(r"C:\shots\one.png"),
            PathBuf::from(r"C:\shots\雪 🌄.png"),
        ];
        let expected = "C:\\shots\\one.png\0C:\\shots\\雪 🌄.png\0\0";
        assert_eq!(
            file_list(&paths).unwrap(),
            expected.encode_utf16().collect::<Vec<_>>()
        );
        assert!(file_list(&[]).is_none());
        assert!(file_list(&[PathBuf::from("bad\0name")]).is_none());
    }
}
