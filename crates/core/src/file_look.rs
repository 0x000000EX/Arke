//! Which icon a file gets, by extension: the picture ([`Art`]), the few letters on it and its color
//! (#205, #500, #908, #1310). The pictures themselves are drawn by the UI (`arke_ui::file_art`).
//!
//! The kinds in [`FileKind`] say what Arke can do with a file; many formats that share a kind are
//! told apart here (a zip from a rar, TypeScript from Python, Markdown from plain text), and some
//! that have no kind get a picture too (e-books, subtitles, databases). Arke's icon never depends
//! on what is installed; the program that opens a file is the badge's to say (#280).

use crate::filetype::FileKind;

/// A picture of the set, named after its SVG files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "each variant is named after what it shows")]
pub enum Art {
    Doc,
    Sheet,
    Slides,
    Pdf,
    Text,
    Log,
    Markdown,
    Csv,
    Ebook,
    Photo,
    Raw,
    Vector,
    Layers,
    Video,
    Subtitle,
    Audio,
    Playlist,
    Archive,
    Disk,
    Code,
    Data,
    Config,
    Script,
    App,
    Installer,
    Library,
    Android,
    Font,
    Link,
    Database,
    Mail,
    Calendar,
    Contact,
    Torrent,
    Key,
    Partial,
    Registry,
    Model,
    Cad,
    /// A type nobody here knows: a page with the extension on it.
    Unknown,
    /// A file without an extension: a plain page.
    Blank,
}

/// Up to four letters written on an icon.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Label([u8; 4]);

impl Label {
    /// `text`'s first four characters in capitals; nothing when it holds one the icons have no
    /// letter for (the set has A-Z, 0-9 and a few signs of programming languages).
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut out = [0u8; 4];
        for (slot, c) in out.iter_mut().zip(text.bytes()) {
            if !(c.is_ascii_alphanumeric() || b"+#{}<>/".contains(&c)) {
                return Self::default();
            }
            *slot = c.to_ascii_uppercase();
        }
        Self(out)
    }

    /// The letters; empty for an icon with none.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let len = self.0.iter().position(|&c| c == 0).unwrap_or(self.0.len());
        std::str::from_utf8(&self.0[..len]).unwrap_or_default()
    }
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

/// How a file's icon looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    /// The picture.
    pub art: Art,
    /// The letters on the large form.
    pub label: Label,
    /// The letters on the small form (lists), which has room for three.
    pub short: Label,
    /// The type's color, `0xRRGGBB`.
    pub color: u32,
    /// The letters' color, where it isn't the picture's usual one.
    pub ink: Option<u32>,
    /// Professional formats (CAD, 3D) whose programs have icons people tell their files by:
    /// Windows' icon for the type goes first, this one shows where Windows has none.
    pub system_first: bool,
}

impl Look {
    fn new(art: Art, label: &str, color: u32) -> Self {
        let label = Label::new(label);
        let short = if label.as_str().len() <= 3 {
            label
        } else {
            Label::new(&label.as_str()[..3])
        };
        Self {
            art,
            label,
            short,
            color,
            ink: None,
            system_first: false,
        }
    }

    fn short(mut self, short: &str) -> Self {
        self.short = Label::new(short);
        self
    }

    const fn ink(mut self, ink: u32) -> Self {
        self.ink = Some(ink);
        self
    }

    /// The look of a file of `kind` with the lowercase extension `ext` (empty: none, or not
    /// known). `kind` is what the file was found to be, which the extension alone may not say (a
    /// `.ts` recording, a file without an extension).
    #[must_use]
    pub fn of(kind: FileKind, ext: &str) -> Self {
        if kind == FileKind::Video && ext == "ts" {
            return Self::new(Art::Video, "TS", FILM);
        }
        if let Some(look) = Self::of_extension(ext) {
            return look;
        }
        let of = |art, color| Self::new(art, ext, color);
        match kind {
            FileKind::Image => of(Art::Photo, IMAGE),
            FileKind::Video => of(Art::Video, FILM),
            FileKind::Audio => of(Art::Audio, SOUND),
            FileKind::Archive => of(Art::Archive, TAR).ink(WHITE),
            FileKind::Code if ext.is_empty() => Self::new(Art::Code, "<>", 0x55_68a8),
            FileKind::Code => of(Art::Code, 0x55_68a8),
            FileKind::Text => of(Art::Text, PLAIN),
            FileKind::Pdf => of(Art::Pdf, PDF),
            FileKind::Document => of(Art::Doc, DOC),
            FileKind::Spreadsheet => of(Art::Sheet, SHEET),
            FileKind::Presentation => of(Art::Slides, SLIDES),
            FileKind::Executable => of(Art::App, APP),
            FileKind::Shortcut => of(Art::Link, LINK),
            FileKind::Font => of(Art::Font, FONT),
            FileKind::DiskImage => of(Art::Disk, DISK),
            FileKind::Folder | FileKind::Other if Label::new(ext) == Label::default() => {
                Self::new(Art::Blank, "", PLAIN)
            }
            FileKind::Folder | FileKind::Other => of(Art::Unknown, PLAIN),
        }
    }

    /// The look of the lowercase extension `ext`, where the set has one for it.
    #[must_use]
    pub fn of_extension(ext: &str) -> Option<Self> {
        let of = |art, color| Self::new(art, ext, color);
        let code = |label, color| Self::new(Art::Code, label, color);
        Some(match ext {
            // Documents
            "doc" | "docx" | "docm" | "dot" | "dotx" | "odt" | "pages" => of(Art::Doc, DOC),
            "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt" | "xltx" | "ods" | "numbers" => {
                of(Art::Sheet, SHEET)
            }
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "potx" | "odp" | "key" => {
                of(Art::Slides, SLIDES)
            }
            "pdf" => of(Art::Pdf, PDF),
            "txt" | "rtf" | "rst" | "nfo" => of(Art::Text, PLAIN),
            "log" => of(Art::Log, 0x7d_5a1e),
            "md" | "markdown" => of(Art::Markdown, 0x17_707c),
            "csv" | "tsv" => of(Art::Csv, 0x2a_8552),
            "epub" | "mobi" | "azw3" | "fb2" => of(Art::Ebook, 0x6f_4db8),
            // Pictures
            "svg" | "ai" | "eps" => of(Art::Vector, 0x7a_3fb8),
            "psd" | "xcf" => of(Art::Layers, 0x2a_69b0),
            ext if crate::raw::is_raw_extension(ext) => of(Art::Raw, 0x46_5066),
            // Films and sound: the format's color is the plate's
            "mkv" => of(Art::Video, 0x2f_74c0),
            "mov" | "m4v" => of(Art::Video, 0x6a_46b8),
            "avi" | "wmv" => of(Art::Video, 0xa0_6a12),
            "webm" => of(Art::Video, 0x2a_8552),
            "m2ts" | "rmvb" | "3gp" | "vob" => of(Art::Video, FILM),
            "srt" | "ass" | "ssa" | "vtt" | "lrc" => of(Art::Subtitle, 0x3d_4663),
            "flac" | "wav" | "aiff" | "ape" => of(Art::Audio, 0x7a_3fb8),
            "mid" | "midi" | "amr" => of(Art::Audio, SOUND),
            "m3u" | "m3u8" | "pls" | "cue" => of(Art::Playlist, 0x97_307a),
            // Archives: the formats people tell apart have a color each
            "zip" => of(Art::Archive, 0xf0_b429).ink(0x4a_3208),
            "rar" => of(Art::Archive, 0x8d_5fc4).ink(WHITE),
            "7z" => of(Art::Archive, 0x5f_6b7a).ink(WHITE),
            "001" | "z01" | "jar" => of(Art::Archive, 0xc7_7f3a).ink(WHITE),
            "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "lz4" => {
                of(Art::Archive, TAR).ink(WHITE)
            }
            "vmdk" | "vdi" | "wim" | "esd" | "qcow2" => of(Art::Disk, DISK),
            // Source code says its language
            "py" | "pyw" => code("PY", 0x31_699e).ink(0xff_e066),
            "ipynb" => code("NB", 0xc8_5a14),
            "js" | "mjs" | "cjs" => code("JS", 0xb8_8a00),
            "ts" => code("TS", 0x2f_74c0),
            "tsx" => code("TSX", 0x20_89ad),
            "jsx" => code("JSX", 0x20_89ad),
            "rs" => code("RS", 0xb7_512b),
            "go" => code("GO", 0x1b_94b5),
            "c" => code("C", 0x55_68a8),
            "h" | "hpp" => code("H", 0x7a_6fb0),
            "cpp" | "cc" | "cxx" => code("C++", 0x2a_5f9e),
            "cs" => code("C#", 0x7a_3fa0),
            "java" => code("JAVA", 0xc1_443c),
            "kt" => code("KT", 0x8f_52d6),
            "php" => code("PHP", 0x66_70ac),
            "rb" => code("RB", 0xb5_303a),
            "swift" => code("SWFT", 0xe0_592a).short("SW"),
            "dart" => code("DART", 0x1a_8a9e).short("DRT"),
            "lua" => code("LUA", 0x2f_3f9e),
            "r" => code("R", 0x2a_65b0),
            "vue" => code("VUE", 0x2f_8f6a),
            "svelte" => code("SVLT", 0xd9_4a1e).short("SV"),
            "html" | "htm" => code("HTML", 0xe0_592a).short("<>"),
            "css" => code("CSS", 0x6a_46b8),
            "scss" | "less" => code(ext, 0xbf_4f86),
            "sql" => code("SQL", 0x2c_6e8f),
            // Data and settings
            "json" | "jsonc" => Self::new(Art::Data, "JSON", 0x6b_7686).short("{}"),
            "xml" => of(Art::Data, 0x8a_3f7a),
            "yaml" | "yml" => Self::new(Art::Data, "YAML", 0xb5_475d).short("YML"),
            "toml" => of(Art::Data, 0x8a_5a3c).short("TML"),
            "ini" | "cfg" | "conf" | "lock" | "env" | "inf" => of(Art::Config, 0x5d_6b80),
            "reg" => of(Art::Registry, 0x2a_86a8),
            // Scripts
            "bat" | "cmd" => of(Art::Script, 0x5d_6b80),
            "ps1" | "psm1" => of(Art::Script, 0x1f_5fa8).short("PS"),
            "sh" | "bash" | "zsh" => of(Art::Script, 0x2f_8f4e),
            // Programs
            "msi" | "msix" | "appx" => of(Art::Installer, 0xb4_824d),
            "dll" | "sys" | "ocx" => of(Art::Library, APP),
            "apk" => of(Art::Android, 0x23_814a),
            // The rest
            "db" | "sqlite" | "mdb" | "accdb" => of(Art::Database, 0x23_5a76),
            "eml" | "msg" => of(Art::Mail, 0xc2_410c),
            "ics" => of(Art::Calendar, 0xd3_222f),
            "vcf" => of(Art::Contact, 0x2a_7f9e),
            "torrent" => of(Art::Torrent, 0x23_7a41),
            "pem" | "cer" | "crt" | "pfx" | "p12" => of(Art::Key, 0xb0_7a00),
            "tmp" | "part" => of(Art::Partial, 0x6b_7686),
            "crdownload" => Self::new(Art::Partial, "PART", 0x6b_7686),
            "stl" | "obj" | "fbx" | "3mf" | "glb" | "blend" => Self {
                system_first: true,
                ..of(Art::Model, 0xe0_7a1f)
            },
            "dwg" | "dxf" | "step" | "stp" => Self {
                system_first: true,
                ..of(Art::Cad, 0x23_588a)
            },
            _ => return None,
        })
    }
}

const WHITE: u32 = 0xff_ffff;
const DOC: u32 = 0x24_68d8;
const SHEET: u32 = 0x13_804a;
const SLIDES: u32 = 0xe0_592a;
const PDF: u32 = 0xd3_222f;
const PLAIN: u32 = 0x8a_93a1;
const IMAGE: u32 = 0x2f_8f4e;
const FILM: u32 = 0xc0_392b;
const SOUND: u32 = 0xd8_3a86;
const TAR: u32 = 0x4f_9a8a;
const DISK: u32 = 0x7b_8794;
const APP: u32 = 0x54_688a;
const FONT: u32 = 0x5b_4bb7;
const LINK: u32 = 0x1b_8f8f;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filetype::kind_for_extension;

    fn look(ext: &str) -> Look {
        Look::of(kind_for_extension(ext), ext)
    }

    /// Formats of one kind that people tell apart don't look the same (#205, #908, #1310).
    #[test]
    fn formats_of_one_kind_look_different() {
        for pair in [
            ("zip", "rar"),
            ("rar", "7z"),
            ("py", "ts"),
            ("js", "html"),
            ("md", "txt"),
            ("csv", "txt"),
            ("bat", "ps1"),
            ("mp4", "mkv"),
            ("mp3", "flac"),
            ("jpg", "svg"),
            ("exe", "msi"),
        ] {
            assert_ne!(look(pair.0), look(pair.1), "{pair:?}");
        }
        // Spellings of one format do.
        assert_eq!(look("js"), look("mjs"));
        assert_eq!(look("yaml"), look("yml"));
    }

    /// What a file turned out to be goes before its extension.
    #[test]
    fn the_kind_found_by_content_counts() {
        let recording = Look::of(FileKind::Video, "ts");
        assert_eq!(recording.art, Art::Video);
        assert_eq!(look("ts").art, Art::Code);
        // A script without an extension.
        assert_eq!(Look::of(FileKind::Code, "").short.as_str(), "<>");
        assert_eq!(Look::of(FileKind::Other, "").art, Art::Blank);
    }

    /// An unknown type shows its extension, as far as the icons have letters for it.
    #[test]
    fn unknown_types_show_their_extension() {
        let dat = look("dat");
        assert_eq!((dat.art, dat.label.as_str()), (Art::Unknown, "DAT"));
        let long = look("sketchbook");
        assert_eq!((long.label.as_str(), long.short.as_str()), ("SKET", "SKE"));
        assert_eq!(look("檔案").art, Art::Blank);
        assert_eq!(look("a b").art, Art::Blank);
    }

    /// Every look's small form has room for its letters.
    #[test]
    fn short_labels_fit_the_small_form() {
        for ext in [
            "java", "html", "swift", "json", "yaml", "toml", "sqlite", "blend", "docx", "svelte",
        ] {
            assert!(look(ext).short.as_str().len() <= 3, "{ext}");
        }
    }
}
