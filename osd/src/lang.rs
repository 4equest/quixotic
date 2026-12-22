//! Display language. Japanese and English are supported; every other Windows
//! display language uses English.
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

impl Lang {
    pub fn system() -> Self {
        Self::from_langid(unsafe { GetUserDefaultUILanguage() })
    }

    fn from_langid(id: u16) -> Self {
        // The low ten bits hold the primary language. 0x11 is Japanese.
        if id & 0x3ff == 0x11 {
            Self::Ja
        } else {
            Self::En
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "ja" => Some(Self::Ja),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    pub fn pick<T>(self, ja: T, en: T) -> T {
        match self {
            Self::Ja => ja,
            Self::En => en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_japanese_selects_japanese() {
        assert_eq!(Lang::from_langid(0x0411), Lang::Ja);
        for id in [0x0409, 0x0809, 0x0412, 0x0804, 0] {
            assert_eq!(Lang::from_langid(id), Lang::En);
        }
        assert_eq!(Lang::from_tag("ja"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("fr"), None);
    }
}
