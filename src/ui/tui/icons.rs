#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IconMode {
    NerdFont,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct IconSet {
    pub(super) pdf: &'static str,
    pub(super) image: &'static str,
    pub(super) document: &'static str,
    pub(super) file: &'static str,
    pub(super) info: &'static str,
    pub(super) warning: &'static str,
}

impl IconMode {
    pub(super) fn from_env_value(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "plain" | "ascii" | "text" | "off" => Self::Plain,
            "nerd" | "nerd-font" | "font" | "icons" => Self::NerdFont,
            _ => Self::Plain,
        }
    }
}

impl IconSet {
    pub(super) fn for_mode(mode: IconMode) -> Self {
        match mode {
            IconMode::NerdFont => Self {
                pdf: "\u{f1c1}",
                image: "\u{f1c5}",
                document: "\u{f15c}",
                file: "\u{f15b}",
                info: "\u{f05a}",
                warning: "\u{f071}",
            },
            IconMode::Plain => Self {
                pdf: "[PDF]",
                image: "[IMG]",
                document: "[DOC]",
                file: "[FILE]",
                info: "[i]",
                warning: "[!]",
            },
        }
    }

    pub(super) fn file_for_path(&self, path: &str) -> &'static str {
        match extension(path).as_deref() {
            Some("pdf") => self.pdf,
            Some("png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff" | "webp") => self.image,
            Some("doc" | "docx" | "txt" | "rtf" | "odt") => self.document,
            _ => self.file,
        }
    }
}

pub(super) fn command_glyph(command: &str, mode: IconMode) -> &'static str {
    if mode == IconMode::Plain {
        return match command {
            "split" => "[><]",
            "compress" => "[>>]",
            "merge" => "[++]",
            "encrypt" => "[**]",
            "images-to-pdf" => "[IP]",
            "convert-image" => "[CI]",
            "watermark" => "[WM]",
            "reorder" => "[##]",
            "update" => "[Up]",
            "uninstall" => "[Rm]",
            _ => "[->]",
        };
    }
    match command {
        "split" => "\u{f0c4}",
        "compress" => "\u{f066}",
        "merge" => "\u{f0c5}",
        "encrypt" => "\u{f023}",
        "images-to-pdf" => "\u{f1c5}",
        "convert-image" => "\u{f0ec}",
        "watermark" => "\u{f249}",
        "reorder" => "\u{f0dc}",
        "update" => "\u{f021}",
        "uninstall" => "\u{f1f8}",
        _ => "\u{f105}",
    }
}

fn extension(path: &str) -> Option<String> {
    path.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| !ext.is_empty() && !ext.contains(['/', '\\']))
}

#[cfg(test)]
mod tests {
    use super::{IconMode, IconSet};

    #[test]
    fn plain_mode_is_selected_from_env_text() {
        assert_eq!(IconMode::from_env_value("plain"), IconMode::Plain);
        assert_eq!(IconMode::from_env_value("off"), IconMode::Plain);
    }

    #[test]
    fn nerd_font_is_default_for_unknown_values() {
        assert_eq!(IconMode::from_env_value("auto"), IconMode::Plain);
        assert_eq!(IconMode::from_env_value("nerd-font"), IconMode::NerdFont);
    }

    #[test]
    fn pdf_paths_use_pdf_icon() {
        let icons = IconSet::for_mode(IconMode::Plain);

        assert_eq!(icons.file_for_path("D:/ray/1.PDF"), "[PDF]");
    }

    #[test]
    fn image_paths_use_image_icon() {
        let icons = IconSet::for_mode(IconMode::Plain);

        assert_eq!(icons.file_for_path("/tmp/photo.jpeg"), "[IMG]");
    }
}
