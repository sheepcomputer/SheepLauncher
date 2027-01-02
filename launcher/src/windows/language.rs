use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_SNATIVEDISPLAYNAME, LOCALE_SNATIVELANGNAME,
};

pub fn language_name(code: &str) -> String {
    let locale = code.replace('_', "-");
    let name = match locale.as_str() {
        "es-UY" => "Español de Latinoamérica",
        "es-AR" => "Español de Argentina",
        "en-NZ" => "New Zealand English",
        "tok" => "toki pona",
        "uz" => "Özbekça",
        "zh-Hant-HK" => "繁體中文 (香港)",
        "nan" => "閩南語",
        _ => {
            let kind = if locale.contains('-') {
                LOCALE_SNATIVEDISPLAYNAME
            } else {
                LOCALE_SNATIVELANGNAME
            };
            let locale = locale.encode_utf16().chain([0]).collect::<Vec<_>>();
            let mut buffer = [0u16; 256];
            let length = unsafe {
                GetLocaleInfoEx(
                    locale.as_ptr(),
                    kind,
                    buffer.as_mut_ptr(),
                    buffer.len() as i32,
                )
            };
            if length <= 1 {
                return code.to_owned();
            }
            return String::from_utf16_lossy(&buffer[..length as usize - 1]);
        }
    };
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_language_names() {
        assert_eq!(language_name("en"), "English");
        assert_eq!(language_name("fr_FR"), language_name("fr-FR"));
        assert_ne!(language_name("fr_FR"), "fr_FR");
        assert_eq!(language_name("zh_Hant_HK"), "繁體中文 (香港)");
        assert_eq!(language_name("tok"), "toki pona");
        assert_eq!(language_name("invalid_code"), "invalid_code");
    }
}
