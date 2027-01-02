use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::E_ABORT,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Shell::{
            FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
            FileOperation, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
};

const ERROR: &str = "Could not move the item to the Recycle Bin.";

#[implement(IFileOperationProgressSink)]
struct RecycleOnly(Arc<AtomicBool>);

impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        status: HRESULT,
        recycled: Ref<IShellItem>,
    ) -> Result<()> {
        status.ok()?;
        if recycled.is_null() {
            return Err(E_ABORT.into());
        }
        self.0.store(true, Ordering::Release);
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, status: HRESULT) -> Result<()> {
        status.ok()
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Err(E_ABORT.into())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Err(E_ABORT.into())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Err(E_ABORT.into())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Err(E_ABORT.into())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn recycle(path: &Path) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _guard = Apartment;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_EARLYFAILURE
                | FOF_NOERRORUI
                | FOF_NOCONFIRMATION
                | FOF_SILENT,
        )?;
        let done = Arc::new(AtomicBool::new(false));
        let sink: IFileOperationProgressSink = RecycleOnly(done.clone()).into();
        op.DeleteItem(&item, &sink)?;
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() || !done.load(Ordering::Acquire) {
            return Err(E_ABORT.into());
        }
    }
    Ok(())
}

pub(crate) fn move_to_trash(path: &Path) -> std::result::Result<PathBuf, String> {
    let canonical = path.canonicalize().map_err(|_| ERROR)?;
    let path = dunce::simplified(path);
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_)))
        || !path.is_absolute()
        || path.parent().is_none()
        || path.is_symlink()
        || dunce::simplified(&canonical) != path
    {
        return Err(ERROR.into());
    }
    let target = path.to_owned();
    std::thread::Builder::new()
        .spawn(move || recycle(&target))
        .map_err(|_| ERROR)?
        .join()
        .map_err(|_| ERROR)?
        .map_err(|_| ERROR)?;
    Ok(PathBuf::new())
}

#[test]
#[ignore = "Requires the interactive Windows Recycle Bin"]
fn windows_recycle_disposable_items() {
    let temp = tempfile::tempdir().unwrap();
    for directory in [false, true] {
        let path = temp
            .path()
            .join(format!("Sheep QA {}", uuid::Uuid::new_v4()));
        if directory {
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("fixture.txt"), b"fixture").unwrap();
        } else {
            std::fs::write(&path, b"fixture").unwrap();
        }
        if !directory {
            use std::os::windows::fs::OpenOptionsExt;
            let lock = std::fs::File::options()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap();
            assert!(move_to_trash(&path).is_err());
            drop(lock);
            assert_eq!(std::fs::read(&path).unwrap(), b"fixture");
        }
        move_to_trash(&path).unwrap();
        assert!(!path.try_exists().unwrap());
    }
}
