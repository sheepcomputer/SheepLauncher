use super::JAVA_BIN;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Component, PathBuf, Prefix},
    ptr,
};
use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
        RegOpenKeyExW,
    },
};

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn executable(value: &[u16]) -> Option<PathBuf> {
    let value = value.strip_suffix(&[0])?;
    if value.contains(&0) {
        return None;
    }
    let home = PathBuf::from(OsString::from_wide(value));
    let Component::Prefix(prefix) = home.components().next()? else {
        return None;
    };
    (matches!(prefix.kind(), Prefix::Disk(_)) && home.is_absolute()).then(|| home.join(JAVA_BIN))
}

pub(super) fn discover(
    paths: &mut Vec<PathBuf>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let vendors = [
        (r"JavaSoft\Java Runtime Environment", "", "JavaHome"),
        (r"JavaSoft\Java Development Kit", "", "JavaHome"),
        (r"JavaSoft\JRE", "", "JavaHome"),
        (r"JavaSoft\JDK", "", "JavaHome"),
        (r"AdoptOpenJDK\JRE", r"\hotspot\MSI", "Path"),
        (r"AdoptOpenJDK\JDK", r"\hotspot\MSI", "Path"),
        (r"Eclipse Foundation\JDK", r"\hotspot\MSI", "Path"),
        (r"Eclipse Adoptium\JRE", r"\hotspot\MSI", "Path"),
        (r"Eclipse Adoptium\JDK", r"\hotspot\MSI", "Path"),
        (r"Microsoft\JDK", r"\hotspot\MSI", "Path"),
        (r"Semeru\JRE", r"\openj9\MSI", "Path"),
        (r"Semeru\JDK", r"\openj9\MSI", "Path"),
        (r"Azul Systems\Zulu", "", "InstallationPath"),
        (r"BellSoft\Liberica", "", "InstallationPath"),
    ];
    let mut value = vec![0_u16; 32768];
    for (vendor, suffix, name) in vendors {
        let root = wide(&format!(r"SOFTWARE\{vendor}"));
        let name = wide(name);
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
                if cancelled() {
                    return Err("Aborted".into());
                }
                let mut handle = ptr::null_mut();
                if unsafe { RegOpenKeyExW(hive, root.as_ptr(), 0, KEY_READ | view, &mut handle) }
                    != ERROR_SUCCESS
                {
                    continue;
                }
                let key = Key(handle);
                for index in 0.. {
                    if cancelled() {
                        return Err("Aborted".into());
                    }
                    let mut version = [0_u16; 256];
                    let mut length = version.len() as u32;
                    let status = unsafe {
                        RegEnumKeyExW(
                            key.0,
                            index,
                            version.as_mut_ptr(),
                            &mut length,
                            ptr::null(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    };
                    if status != ERROR_SUCCESS {
                        break;
                    }
                    let mut subkey = version[..length as usize].to_vec();
                    subkey.extend(wide(suffix));
                    let mut bytes = (value.len() * 2) as u32;
                    let status = unsafe {
                        RegGetValueW(
                            key.0,
                            subkey.as_ptr(),
                            name.as_ptr(),
                            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                            ptr::null_mut(),
                            value.as_mut_ptr().cast(),
                            &mut bytes,
                        )
                    };
                    if status == ERROR_SUCCESS
                        && bytes.is_multiple_of(2)
                        && let Some(path) = executable(&value[..bytes as usize / 2])
                    {
                        paths.push(path);
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn windows_registry_java_home_requires_an_absolute_complete_path() {
    for home in [r"D:\Java Builds\日本語\jdk-21", "c:/Java/jdk-17"] {
        assert_eq!(
            executable(&wide(home)),
            Some(PathBuf::from(home).join("bin/java.exe"))
        );
    }
    for invalid in [
        "",
        "relative",
        r"C:relative",
        r"\Java",
        r"\\server\share\Java",
        "//server/share/Java",
        r"\\?\UNC\server\share\Java",
        r"\\?\C:\Java",
        r"\\.\C:\Java",
        r"\\.\pipe\Java",
        "C:\\JDK\0other",
    ] {
        assert_eq!(executable(&wide(invalid)), None);
    }
    assert_eq!(executable(&[65]), None);
}

#[test]
fn windows_registry_cancellation_before_lookup() {
    let mut paths = Vec::new();
    assert_eq!(discover(&mut paths, &|| true).unwrap_err(), "Aborted");
    assert!(paths.is_empty());
}

#[test]
#[ignore = "Requires JAVA_HOME to point to a registered JDK"]
fn windows_registry_finds_installed_jdk() {
    let expected = PathBuf::from(std::env::var_os("JAVA_HOME").unwrap()).join(JAVA_BIN);
    assert!(expected.is_file());
    let mut paths = Vec::new();
    discover(&mut paths, &|| false).unwrap();
    assert!(
        paths.iter().any(|p| p == &expected),
        "Registered Java was not discovered"
    );
}
