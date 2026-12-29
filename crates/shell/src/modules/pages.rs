//! Pages of the Windows settings, to be found in the search.
use crate::lang::t;
use smoothly_core::search;

/// Spanish and English name, other words for it, and the address after `ms-settings:`.
const ALL: [(&str, &str, &str, &str); 32] = [
    ("Pantalla", "Display", "resolución escala monitor frecuencia hz resolution scaling refresh rate", "display"),
    ("Sonido", "Sound", "altavoces micrófono auriculares speakers microphone headphones", "sound"),
    ("Mezclador de volumen", "Volume mixer", "", "apps-volume"),
    ("Bluetooth y dispositivos", "Bluetooth and devices", "", "bluetooth"),
    ("Wi-Fi", "Wi-Fi", "red inalámbrica wireless", "network-wifi"),
    ("Red e Internet", "Network and internet", "ethernet proxy ip dns", "network"),
    ("VPN", "VPN", "", "network-vpn"),
    ("Fondo de pantalla", "Wallpaper", "escritorio desktop background", "personalization-background"),
    ("Colores", "Colours", "modo oscuro claro dark light mode accent", "personalization-colors"),
    ("Pantalla de bloqueo", "Lock screen", "", "lockscreen"),
    ("Fuentes", "Fonts", "tipografía letra typeface", "fonts"),
    ("Aplicaciones instaladas", "Installed apps", "desinstalar programa uninstall remove", "appsfeatures"),
    ("Aplicaciones predeterminadas", "Default apps", "navegador browser", "defaultapps"),
    ("Aplicaciones de inicio", "Startup apps", "arranque autostart", "startupapps"),
    ("Características opcionales", "Optional features", "", "optionalfeatures"),
    ("Windows Update", "Windows Update", "actualizar actualizaciones updates", "windowsupdate"),
    ("Recuperación", "Recovery", "restablecer reset", "recovery"),
    ("Inicio/apagado y suspensión", "Power and sleep", "energía batería battery", "powersleep"),
    ("Almacenamiento", "Storage", "disco espacio liberar disk space", "storagesense"),
    ("Ratón", "Mouse", "puntero mouse pointer", "mousetouchpad"),
    ("Panel táctil", "Touchpad", "", "devices-touchpad"),
    ("Teclado", "Keyboard", "teclas especiales sticky keys", "easeofaccess-keyboard"),
    ("Idioma y región", "Language and region", "distribución de teclado layout", "regionlanguage"),
    ("Fecha y hora", "Date and time", "zona horaria time zone", "dateandtime"),
    ("Impresoras y escáneres", "Printers and scanners", "", "printers"),
    ("Tu cuenta", "Accounts", "usuario user", "yourinfo"),
    ("Opciones de inicio de sesión", "Sign-in options", "contraseña huella pin password fingerprint", "signinoptions"),
    ("Privacidad y seguridad", "Privacy and security", "cámara ubicación permisos camera location permissions", "privacy"),
    ("Notificaciones de Windows", "Windows notifications", "avisos", "notifications"),
    ("Accesibilidad", "Accessibility", "lupa contraste magnifier contrast", "easeofaccess"),
    ("Luz nocturna", "Night light", "", "nightlight"),
    ("Acerca de este PC", "About this PC", "versión nombre del equipo system information version", "about"),
];

/// The pages that fit, with how well: name and address.
pub fn find(q: &str) -> impl Iterator<Item = (i32, &'static str, String)> + '_ {
    ALL.iter().filter_map(move |(es, en, words, page)| {
        // An address of its own keeps meaning the same in both languages, and so should its names.
        let by_name = search::score_exact(q, t(es, en)).or_else(|| search::score_exact(q, t(en, es)));
        // Of the other words only the beginnings count, and not of so few letters: they stand for the page, they are not its name.
        let begins = || {
            let (q, words) = (search::plain(q), search::plain(words));
            q.chars().count() > 3 && q.split_whitespace().all(|q| words.split_whitespace().any(|w| w.starts_with(q)))
        };
        let s = by_name.or_else(|| begins().then_some(40))?;
        Some((s, t(*es, *en), format!("ms-settings:{page}")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_are_found_by_name_and_by_what_is_on_them() {
        let best = |q: &str| find(q).max_by_key(|p| p.0).map(|p| p.1);
        assert_eq!(
            [best("sonido"), best("sound"), best("desinstalar"), best("hz"), best("escal"), best("cala")],
            [Some("Sonido"), Some("Sonido"), Some("Aplicaciones instaladas"), None, Some("Pantalla"), None]
        );
    }
}
