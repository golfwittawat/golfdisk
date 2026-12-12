//! Category = group of extensions. The same table drives the "preset" filter (T-C3)
//! and the file-type statistics (T-C4).

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Image,
    Video,
    Audio,
    Document,
    Archive,
    Program,
    Code,
    /// Everything not listed above (also files without an extension).
    Other,
}

impl Category {
    /// The seven real presets, in menu order (no `Other`).
    pub const PRESETS: [Category; 7] = [
        Category::Image,
        Category::Video,
        Category::Audio,
        Category::Document,
        Category::Archive,
        Category::Program,
        Category::Code,
    ];

    pub const ALL: [Category; 8] = [
        Category::Image,
        Category::Video,
        Category::Audio,
        Category::Document,
        Category::Archive,
        Category::Program,
        Category::Code,
        Category::Other,
    ];

    pub fn i18n_key(self) -> &'static str {
        match self {
            Category::Image => "cat.image",
            Category::Video => "cat.video",
            Category::Audio => "cat.audio",
            Category::Document => "cat.document",
            Category::Archive => "cat.archive",
            Category::Program => "cat.program",
            Category::Code => "cat.code",
            Category::Other => "cat.other",
        }
    }

    /// Extensions (lower case, no dot) of this category. Empty for `Other`.
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            Category::Image => &[
                "jpg", "jpeg", "jfif", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif",
                "avif", "ico", "svg", "raw", "cr2", "cr3", "nef", "arw", "dng", "orf", "psd", "ai",
                "eps",
            ],
            Category::Video => &[
                "mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "3gp",
                "m2ts", "mts", "vob", "rmvb", "ogv",
            ],
            Category::Audio => &[
                "mp3", "wav", "flac", "aac", "ogg", "oga", "wma", "m4a", "opus", "aiff", "aif",
                "mid", "midi", "amr", "ape",
            ],
            Category::Document => &[
                "doc", "docx", "docm", "xls", "xlsx", "xlsm", "ppt", "pptx", "pptm", "pdf", "txt",
                "rtf", "odt", "ods", "odp", "csv", "md", "epub", "mobi", "xps", "pages", "numbers",
                "key", "log",
            ],
            Category::Archive => &[
                "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz", "lzma", "cab",
                "iso", "img", "wim", "vhd", "vhdx",
            ],
            Category::Program => &[
                "exe", "dll", "msi", "msu", "sys", "bat", "cmd", "com", "scr", "ocx", "drv", "cpl",
                "apk", "appx", "msix",
            ],
            Category::Code => &[
                "py", "pyw", "js", "mjs", "ts", "tsx", "jsx", "rs", "go", "java", "kt", "c", "cc",
                "cpp", "h", "hpp", "cs", "php", "rb", "swift", "html", "htm", "css", "scss",
                "json", "xml", "yml", "yaml", "toml", "sql", "sh", "ps1", "lua", "vue", "dart",
                "ipynb",
            ],
            Category::Other => &[],
        }
    }

    /// Category of an extension (any case, with or without leading dot).
    pub fn of_ext(ext: &str) -> Category {
        let e = ext.strip_prefix('.').unwrap_or(ext);
        // Lower-case on the stack: every real extension here is short ASCII.
        let mut buf = [0u8; 12];
        if e.len() > buf.len() || !e.is_ascii() {
            return Category::Other;
        }
        for (i, b) in e.bytes().enumerate() {
            buf[i] = b.to_ascii_lowercase();
        }
        let key = std::str::from_utf8(&buf[..e.len()]).unwrap_or("");
        table().get(key).copied().unwrap_or(Category::Other)
    }
}

fn table() -> &'static HashMap<&'static str, Category> {
    static T: OnceLock<HashMap<&'static str, Category>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for c in Category::PRESETS {
            for e in c.exts() {
                let prev = m.insert(*e, c);
                debug_assert!(prev.is_none(), "extension {e} listed twice");
            }
        }
        m
    })
}

/// Extension of a file name without allocating: text after the last dot ("" if none or dotfile).
pub fn ext_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => &name[i + 1..],
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_extension_in_two_categories() {
        let mut seen = HashSet::new();
        for c in Category::PRESETS {
            for e in c.exts() {
                assert!(seen.insert(*e), "{e} appears twice");
                assert_eq!(*e, e.to_ascii_lowercase());
                assert_eq!(Category::of_ext(e), c);
            }
        }
    }

    #[test]
    fn lookup_forms() {
        assert_eq!(Category::of_ext("JPG"), Category::Image);
        assert_eq!(Category::of_ext(".Mp4"), Category::Video);
        assert_eq!(Category::of_ext("xyz123"), Category::Other);
        assert_eq!(Category::of_ext(""), Category::Other);
        assert_eq!(Category::of_ext("ไทย"), Category::Other);
        assert_eq!(Category::of_ext("waytoolongextension"), Category::Other);
    }

    #[test]
    fn ext_of_cases() {
        assert_eq!(ext_of("a.txt"), "txt");
        assert_eq!(ext_of("a.tar.gz"), "gz");
        assert_eq!(ext_of(".gitignore"), "");
        assert_eq!(ext_of("noext"), "");
        assert_eq!(ext_of("trailing."), "");
        assert_eq!(ext_of("รายงาน.PDF"), "PDF");
    }
}
