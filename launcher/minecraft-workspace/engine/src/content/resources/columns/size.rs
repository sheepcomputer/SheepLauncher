#[cfg(target_os = "macos")]
use objc2_foundation::{
    NSFormattingUnitStyle, NSLocale, NSMeasurementFormatter, NSNumber, NSNumberFormatter,
    NSNumberFormatterStyle, NSUnitInformationStorage,
};

const UNITS: [&str; 7] = ["bytes", "kB", "MB", "GB", "TB", "PB", "EB"];

pub(super) struct Formatter {
    #[cfg(target_os = "macos")]
    number: objc2::rc::Retained<NSNumberFormatter>,
    units: [String; UNITS.len()],
}

impl Formatter {
    pub(super) fn new(_engine: &crate::Engine, _instance: &std::path::Path) -> Self {
        #[cfg(target_os = "macos")]
        {
            #[cfg(feature = "qa-fixtures")]
            if _engine.qa_instance_flag(_instance, "size-fr") == Some(b'1') {
                let locale = NSLocale::localeWithLocaleIdentifier(
                    &objc2_foundation::NSString::from_str("fr_FR"),
                );
                return Self::localized(&locale);
            }
            Self::localized(&NSLocale::currentLocale())
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self {
                units: UNITS.map(str::to_owned),
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn localized(locale: &NSLocale) -> Self {
        let number = NSNumberFormatter::new();
        number.setNumberStyle(NSNumberFormatterStyle::DecimalStyle);
        number.setLocale(Some(locale));
        number.setUsesGroupingSeparator(false);
        let units = NSMeasurementFormatter::new();
        units.setLocale(Some(locale));
        units.setUnitStyle(NSFormattingUnitStyle::Medium);
        let mut labels = [
            NSUnitInformationStorage::bytes(),
            NSUnitInformationStorage::kilobytes(),
            NSUnitInformationStorage::megabytes(),
            NSUnitInformationStorage::gigabytes(),
            NSUnitInformationStorage::terabytes(),
            NSUnitInformationStorage::petabytes(),
            NSUnitInformationStorage::exabytes(),
        ]
        .map(|unit| units.stringFromUnit(&unit).to_string());
        // Keep the launcher's SI spellings for English, including lowercase kB.
        if locale.languageCode().to_string() == "en" {
            labels = UNITS.map(str::to_owned);
        }
        Self {
            number,
            units: labels,
        }
    }

    pub(super) fn format(&self, bytes: u64) -> String {
        let mut scale = 1;
        let mut unit = 0;
        while bytes / scale >= 1000 && unit + 1 < self.units.len() {
            scale *= 1000;
            unit += 1;
        }
        let value = bytes as f64 / scale as f64;
        #[cfg(target_os = "macos")]
        {
            let decimals = usize::from(unit > 0);
            self.number.setMinimumFractionDigits(decimals);
            self.number.setMaximumFractionDigits(decimals);
            if let Some(number) = self
                .number
                .stringFromNumber(&NSNumber::numberWithDouble(value))
            {
                return format!("{} {}", *number, self.units[unit]);
            }
        }
        if unit == 0 {
            format!("{bytes} {}", self.units[unit])
        } else {
            format!("{value:.1} {}", self.units[unit])
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use objc2_foundation::NSString;

    #[test]
    fn size_uses_si_thresholds_and_localized_numbers_and_units() {
        let formatter = |name: &str| {
            Formatter::localized(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str(
                name,
            )))
        };
        let english = formatter("en_US");
        assert_eq!(english.format(999), "999 bytes");
        assert_eq!(english.format(1000), "1.0 kB");
        assert_eq!(english.format(1_500_000), "1.5 MB");
        let french = formatter("fr_FR");
        assert_eq!(french.format(1500), "1,5 ko");
        assert_eq!(french.format(1_500_000), "1,5 Mo");
    }
}
