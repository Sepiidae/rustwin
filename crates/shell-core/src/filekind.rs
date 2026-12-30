//! Classify files by extension for icons, "Type" column text and previews.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    App,
    Image,
    Video,
    Audio,
    Text,
    Code,
    Document,
    Spreadsheet,
    Presentation,
    Pdf,
    Archive,
    Executable,
    Shortcut,
    Other,
}

pub fn kind_of(path: &Path, is_dir: bool) -> Kind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if is_dir {
        return if ext == "app" {
            Kind::App
        } else {
            Kind::Folder
        };
    }
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "heic"
        | "svg" => Kind::Image,
        "mp4" | "mov" | "mkv" | "avi" | "wmv" | "webm" | "m4v" => Kind::Video,
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "wma" => Kind::Audio,
        "txt" | "md" | "log" | "csv" | "ini" | "cfg" | "conf" => Kind::Text,
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "go" | "rb"
        | "sh" | "ps1" | "bat" | "json" | "toml" | "yaml" | "yml" | "xml" | "html" | "css"
        | "sql" | "swift" | "kt" => Kind::Code,
        "doc" | "docx" | "rtf" | "odt" | "pages" => Kind::Document,
        "xls" | "xlsx" | "ods" | "numbers" => Kind::Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => Kind::Presentation,
        "pdf" => Kind::Pdf,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "dmg" | "iso" => Kind::Archive,
        "exe" | "msi" | "com" | "appimage" | "pkg" => Kind::Executable,
        "lnk" | "url" | "webloc" | "desktop" => Kind::Shortcut,
        _ => Kind::Other,
    }
}

/// Text for the Type column: "PNG image", "File folder", "TXT file".
pub fn type_label(path: &Path, is_dir: bool) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_uppercase);
    match (kind_of(path, is_dir), ext) {
        (Kind::Folder, _) => "File folder".into(),
        (Kind::App, _) => "Application".into(),
        (Kind::Shortcut, _) => "Shortcut".into(),
        (Kind::Image, Some(e)) => format!("{e} image"),
        (Kind::Video, Some(e)) => format!("{e} video"),
        (Kind::Audio, Some(e)) => format!("{e} audio"),
        (Kind::Pdf, _) => "PDF document".into(),
        (Kind::Archive, Some(e)) => format!("{e} archive"),
        (Kind::Executable, Some(e)) if e == "EXE" => "Application".into(),
        (_, Some(e)) => format!("{e} file"),
        (_, None) => "File".into(),
    }
}

/// Files we can show as text in the preview pane.
pub fn is_previewable_text(kind: Kind) -> bool {
    matches!(kind, Kind::Text | Kind::Code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_labels() {
        assert_eq!(kind_of(Path::new("a/B.PNG"), false), Kind::Image);
        assert_eq!(kind_of(Path::new("Safari.app"), true), Kind::App);
        assert_eq!(kind_of(Path::new("my.folder"), true), Kind::Folder);
        assert_eq!(type_label(Path::new("x.png"), false), "PNG image");
        assert_eq!(type_label(Path::new("dir"), true), "File folder");
        assert_eq!(type_label(Path::new("Makefile"), false), "File");
        assert_eq!(type_label(Path::new("notes.txt"), false), "TXT file");
    }
}
