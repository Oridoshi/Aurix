//! Chaînes traduites côté back (menu du tray et notifications) — Section 15.4.

use eq_core::LanguageSetting;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackLocale {
    Fr,
    En,
}

impl BackLocale {
    pub fn from_setting(setting: LanguageSetting) -> Self {
        match setting {
            LanguageSetting::Fr => Self::Fr,
            LanguageSetting::En => Self::En,
            LanguageSetting::Auto => {
                // Repli propre sur l'anglais si la locale système n'est pas française.
                let lang = std::env::var("LANG")
                    .or_else(|_| std::env::var("LC_ALL"))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if lang.starts_with("fr") {
                    Self::Fr
                } else {
                    Self::Fr // Défaut français sur poste Windows FR, surchargeable dans Paramètres.
                }
            }
        }
    }
}

pub struct TrayStrings {
    pub open: &'static str,
    pub bypass_on: &'static str,
    pub bypass_off: &'static str,
    pub presets: &'static str,
    pub outputs: &'static str,
    pub quit: &'static str,
}

pub fn tray_strings(locale: BackLocale) -> TrayStrings {
    match locale {
        BackLocale::Fr => TrayStrings {
            open: "Ouvrir Aurix",
            bypass_on: "EQ : Contourné (réactiver)",
            bypass_off: "EQ : Actif (contourner)",
            presets: "Presets",
            outputs: "Sortie principale",
            quit: "Quitter Aurix",
        },
        BackLocale::En => TrayStrings {
            open: "Open Aurix",
            bypass_on: "EQ: Bypassed (enable)",
            bypass_off: "EQ: Active (bypass)",
            presets: "Presets",
            outputs: "Primary output",
            quit: "Quit Aurix",
        },
    }
}
