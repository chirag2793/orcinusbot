use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub modifiers: Vec<String>,
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyPlatform {
    LinuxX11,
    LinuxWayland { desktop_portal_available: bool },
    MacOs,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyResult {
    Registered(HotkeyBinding),
    ManualFallback {
        instructions: String,
        ui_shortcut: String,
    },
}

#[must_use]
pub fn register_global_hotkey(platform: HotkeyPlatform, binding: &HotkeyBinding) -> HotkeyResult {
    match platform {
        HotkeyPlatform::LinuxWayland {
            desktop_portal_available: false,
        } => HotkeyResult::ManualFallback {
            instructions: format!(
                "Global hotkeys on Wayland without xdg-desktop-portal require binding '{}' in your compositor settings or clicking the composer mic button.",
                format_combo(binding)
            ),
            ui_shortcut: "Press mic icon in Orcinus composer".into(),
        },
        HotkeyPlatform::LinuxWayland {
            desktop_portal_available: true,
        }
        | HotkeyPlatform::LinuxX11
        | HotkeyPlatform::MacOs
        | HotkeyPlatform::Windows => HotkeyResult::Registered(binding.clone()),
    }
}

fn format_combo(binding: &HotkeyBinding) -> String {
    if binding.modifiers.is_empty() {
        return binding.key.clone();
    }
    format!("{}+{}", binding.modifiers.join("+"), binding.key)
}
