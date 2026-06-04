use std::env;

use crate::ui::tui::icons::IconMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TuiConfig {
    icon_mode: IconMode,
    mouse_enabled: bool,
    alternate_screen: bool,
    compact_layout: bool,
}

impl TuiConfig {
    pub(super) fn from_env() -> Self {
        Self {
            icon_mode: env::var("MULTUS_TUI_ICONS")
                .map(|value| IconMode::from_env_value(&value))
                .unwrap_or(IconMode::Plain),
            mouse_enabled: env::var("MULTUS_TUI_MOUSE")
                .map(|value| enabled_from_env_value(&value))
                .unwrap_or(true),
            alternate_screen: env::var("MULTUS_NO_ALT_SCREEN")
                .map(|value| !enabled_from_env_value(&value))
                .unwrap_or(true),
            compact_layout: env::var("MULTUS_TUI_COMPACT")
                .map(|value| enabled_from_env_value(&value))
                .unwrap_or(false),
        }
    }

    pub(super) fn icon_mode(&self) -> IconMode {
        self.icon_mode
    }

    pub(super) fn mouse_enabled(&self) -> bool {
        self.mouse_enabled
    }

    pub(super) fn alternate_screen(&self) -> bool {
        self.alternate_screen
    }

    pub(super) fn compact_layout(&self) -> bool {
        self.compact_layout
    }
}

fn enabled_from_env_value(value: &str) -> bool {
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "false" | "no" | "off"
    )
}

#[cfg(test)]
mod tests {
    use super::enabled_from_env_value;

    #[test]
    fn disabled_values_are_false() {
        assert!(!enabled_from_env_value("0"));
        assert!(!enabled_from_env_value("false"));
        assert!(!enabled_from_env_value("off"));
    }

    #[test]
    fn enabled_values_are_true() {
        assert!(enabled_from_env_value("1"));
        assert!(enabled_from_env_value("yes"));
        assert!(enabled_from_env_value("anything"));
    }
}
