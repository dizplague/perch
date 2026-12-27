/// `(name, address, other search words)` for pages of the Windows Settings app.
#[must_use]
pub fn settings_pages() -> &'static [(&'static str, &'static str, &'static [&'static str])] {
    &[
        (
            "Display",
            "ms-settings:display",
            &["screen", "resolution", "brightness", "scale", "monitor"],
        ),
        ("Night light", "ms-settings:nightlight", &["blue light"]),
        (
            "Sound",
            "ms-settings:sound",
            &["volume", "audio", "speaker", "microphone"],
        ),
        (
            "Notifications",
            "ms-settings:notifications",
            &["alerts", "do not disturb"],
        ),
        (
            "Power and battery",
            "ms-settings:powersleep",
            &["sleep", "energy"],
        ),
        (
            "Storage",
            "ms-settings:storagesense",
            &["disk", "space", "cleanup"],
        ),
        (
            "Multitasking",
            "ms-settings:multitasking",
            &["snap", "desktops"],
        ),
        (
            "About this PC",
            "ms-settings:about",
            &["system", "computer name", "version", "specs"],
        ),
        (
            "Bluetooth and devices",
            "ms-settings:bluetooth",
            &["headphones", "pair"],
        ),
        ("Printers and scanners", "ms-settings:printers", &["print"]),
        ("Mouse", "ms-settings:mousetouchpad", &["pointer", "cursor"]),
        (
            "Touchpad",
            "ms-settings:devices-touchpad",
            &["gestures", "trackpad"],
        ),
        ("Typing", "ms-settings:typing", &["keyboard", "autocorrect"]),
        (
            "Network and internet",
            "ms-settings:network-status",
            &["connection", "ethernet"],
        ),
        ("Wi-Fi", "ms-settings:network-wifi", &["wifi", "wireless"]),
        ("VPN", "ms-settings:network-vpn", &[]),
        ("Proxy", "ms-settings:network-proxy", &[]),
        (
            "Mobile hotspot",
            "ms-settings:network-mobilehotspot",
            &["tethering"],
        ),
        (
            "Background",
            "ms-settings:personalization-background",
            &["wallpaper"],
        ),
        (
            "Colours",
            "ms-settings:colors",
            &["colors", "dark mode", "light mode", "accent"],
        ),
        ("Lock screen", "ms-settings:lockscreen", &[]),
        ("Taskbar", "ms-settings:taskbar", &[]),
        ("Start menu", "ms-settings:personalization-start", &[]),
        (
            "Installed apps",
            "ms-settings:appsfeatures",
            &["uninstall", "programs", "remove"],
        ),
        (
            "Default apps",
            "ms-settings:defaultapps",
            &["file associations", "browser"],
        ),
        (
            "Startup apps",
            "ms-settings:startupapps",
            &["autostart", "login"],
        ),
        ("Your account", "ms-settings:yourinfo", &["profile", "user"]),
        (
            "Sign-in options",
            "ms-settings:signinoptions",
            &["password", "pin", "hello", "fingerprint"],
        ),
        (
            "Date and time",
            "ms-settings:dateandtime",
            &["clock", "timezone", "time zone"],
        ),
        (
            "Language and region",
            "ms-settings:regionlanguage",
            &["keyboard layout"],
        ),
        ("Game Mode", "ms-settings:gaming-gamemode", &["gaming"]),
        (
            "Accessibility",
            "ms-settings:easeofaccess",
            &["ease of access"],
        ),
        (
            "Text size",
            "ms-settings:easeofaccess-display",
            &["font size"],
        ),
        (
            "Microphone privacy",
            "ms-settings:privacy-microphone",
            &["permissions"],
        ),
        (
            "Camera privacy",
            "ms-settings:privacy-webcam",
            &["webcam", "permissions"],
        ),
        ("Clipboard", "ms-settings:clipboard", &[]),
        (
            "Windows Update",
            "ms-settings:windowsupdate",
            &["upgrade", "patches"],
        ),
        (
            "Windows Security",
            "ms-settings:windowsdefender",
            &["antivirus", "firewall", "defender"],
        ),
        (
            "Troubleshoot",
            "ms-settings:troubleshoot",
            &["fix", "problems"],
        ),
        ("Recovery", "ms-settings:recovery", &["reset", "restore"]),
        (
            "For developers",
            "ms-settings:developers",
            &["developer mode"],
        ),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_are_unique_settings_links() {
        let mut seen = std::collections::HashSet::new();
        for (_, address, _) in super::settings_pages() {
            assert!(
                address.starts_with("ms-settings:") && seen.insert(address),
                "{address}"
            );
        }
    }
}
