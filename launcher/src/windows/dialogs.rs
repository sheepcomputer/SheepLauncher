use async_channel::Receiver;
use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FILEOPENDIALOGOPTIONS, FOLDERID_Downloads, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST,
            FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
            FileOpenDialog, IFileOpenDialog, IShellItem, KF_FLAG_DEFAULT,
            SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, Result},
};

pub(crate) fn pick_files_in(
    _: &App,
    window: &Window,
    directory: &Path,
    multiple: bool,
) -> io::Result<Receiver<Vec<PathBuf>>> {
    std::fs::create_dir_all(directory)?;
    pick_paths(window, Some(directory), file_options(multiple))
}

fn file_options(multiple: bool) -> FILEOPENDIALOGOPTIONS {
    let mut options = FOS_FILEMUSTEXIST;
    if multiple {
        options |= FOS_ALLOWMULTISELECT;
    }
    options
}

pub(crate) fn pick_directory_in(
    _: &App,
    window: &Window,
    directory: &Path,
) -> io::Result<Receiver<Vec<PathBuf>>> {
    pick_paths(window, Some(directory), FOS_PICKFOLDERS)
}

pub(crate) fn pick_download_file(_: &App, window: &Window) -> io::Result<Receiver<Vec<PathBuf>>> {
    pick_paths(window, None, file_options(false))
}

fn pick_paths(
    window: &Window,
    directory: Option<&Path>,
    options: FILEOPENDIALOGOPTIONS,
) -> io::Result<Receiver<Vec<PathBuf>>> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|_| io::Error::other("Missing Windows picker owner."))?;
    let RawWindowHandle::Win32(owner) = handle.as_raw() else {
        return Err(io::Error::other("Missing Windows picker owner."));
    };
    let owner = owner.hwnd.get();
    let directory = directory.map(std::path::absolute).transpose()?;
    let (send, receive) = async_channel::bounded(1);
    std::thread::Builder::new().spawn(move || {
        if let Err(error) = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok() {
            report_picker_error(owner, error.code().0 as u32);
            return;
        }
        let result = show_dialog(HWND(owner as *mut _), directory.as_deref(), options);
        unsafe { CoUninitialize() };
        match result {
            Ok(paths) => {
                let _ = send.try_send(paths);
            }
            Err(err) => report_picker_error(owner, err.code().0 as u32),
        }
    })?;
    Ok(receive)
}

fn picker_error(code: u32) -> Option<String> {
    match code {
        0x800704c7 => None,
        0x80070005 => {
            Some("Windows denied access. Choose a folder you can access and try again.".into())
        }
        _ => Some(format!(
            "Windows couldn’t complete the file selection. Try again. (0x{code:08X})"
        )),
    }
}

fn report_picker_error(owner: isize, code: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowThreadProcessId, MB_ICONERROR, MB_OK, MessageBoxW,
    };
    let Some(message) = picker_error(code) else {
        return;
    };
    let text = message.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(owner as _, &mut pid);
        if pid == std::process::id() {
            MessageBoxW(
                owner as _,
                text.as_ptr(),
                windows_sys::w!("Sheep Launcher"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn show_dialog(
    owner: HWND,
    directory: Option<&Path>,
    options: FILEOPENDIALOGOPTIONS,
) -> Result<Vec<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST)?;
        let folder: Result<IShellItem> =
            match directory.and_then(|p| p.ancestors().find(|a| a.is_dir())) {
                Some(path) => {
                    SHCreateItemFromParsingName(&HSTRING::from(dunce::simplified(path)), None)
                }
                None => SHGetKnownFolderItem(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None),
            };
        if let Ok(folder) = folder {
            let _ = dialog.SetFolder(&folder);
        }
        #[cfg(test)]
        if let Some(names) = interactive::SELECTION.get() {
            use windows::Win32::UI::Shell::FOS_DONTADDTORECENT;
            dialog.SetOptions(dialog.GetOptions()? | FOS_DONTADDTORECENT)?;
            if !names.is_empty() {
                dialog.SetFileName(&HSTRING::from(names))?;
            }
        }
        dialog.Show(Some(owner))?;
        let results = dialog.GetResults()?;
        let count = results.GetCount()?;
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let name = results
                .GetItemAt(index)?
                .GetDisplayName(SIGDN_FILESYSPATH)?;
            paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.0.cast()));
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_picker_failure_is_distinct_from_cancel() {
        assert_eq!(picker_error(0x800704c7), None);
        assert!(picker_error(0x80070005).unwrap().contains("access"));
        assert!(picker_error(0x80004005).unwrap().contains("0x80004005"));
    }

    #[test]
    fn windows_picker_file_modes() {
        assert_eq!(file_options(false), FOS_FILEMUSTEXIST);
        assert_eq!(file_options(true), FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT);
    }
}

#[cfg(all(test, windows))]
mod interactive {
    use super::*;
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::GetActiveWindow, WindowsAndMessaging::*,
    };

    thread_local! {
        pub(super) static SELECTION: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    }

    unsafe extern "system" fn respond(
        _: windows_sys::Win32::Foundation::HWND,
        _: u32,
        _: usize,
        _: u32,
    ) {
        unsafe {
            let dialog = GetActiveWindow();
            if !dialog.is_null() {
                let accept = SELECTION.replace(None).is_some_and(|s| !s.is_empty());
                let command = if accept { IDOK } else { IDCANCEL };
                PostMessageW(dialog, WM_COMMAND, command as usize, 0);
            }
        }
    }

    #[test]
    #[ignore = "Requires an interactive Windows desktop"]
    fn windows_picker_native_multiselect_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = ["Sheep one.jar", "Sheep 二.jar"].map(|name| dir.path().join(name));
        for path in &files {
            std::fs::write(path, b"fixture").unwrap();
        }
        let (send, receive) = std::sync::mpsc::channel();
        let folder = dir.path().to_owned();
        std::thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let timer = SetTimer(std::ptr::null_mut(), 0, 1500, Some(respond));
            assert_ne!(timer, 0);
            SELECTION.set(Some(r#""Sheep one.jar" "Sheep 二.jar""#));
            let selected = show_dialog(HWND::default(), Some(&folder), file_options(true));
            SELECTION.set(Some(""));
            let cancelled = show_dialog(HWND::default(), Some(&folder), file_options(true));
            KillTimer(std::ptr::null_mut(), timer);
            CoUninitialize();
            let _ = send.send((selected, cancelled));
        });
        let (selected, cancelled) = receive
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("picker failed to respond");
        let mut selected = selected.unwrap();
        selected.sort();
        files.sort();
        assert_eq!(selected, files);
        assert_eq!(cancelled.unwrap_err().code().0 as u32, 0x800704c7);
    }
}
