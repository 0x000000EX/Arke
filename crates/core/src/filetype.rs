//! Classifies files by extension: which theme icon to use, whether to ask the system
//! for an icon, whether a thumbnail is possible.
//!
//! Third-party shell extensions are never loaded. Icons come from the built-in theme
//! (extension only); only `.exe`, `.lnk` and `.ico`, whose icon is their content, ask the system
//! about the file, and types the theme doesn't know ask it about the type ([`wants_type_icon`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

use parking_lot::Mutex;

use crate::entry::{Entry, EntryKind};
use crate::fs::Fs;

/// Coarse file category for icons, thumbnails and the type column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// Folder, or link to a folder.
    Folder,
    /// Raster or vector image, including camera RAW and PSD.
    Image,
    /// Video container.
    Video,
    /// Audio file.
    Audio,
    /// Compressed archive (not all are extractable; see [`crate::archive`]).
    Archive,
    /// Source code, markup or config file.
    Code,
    /// Plain or lightly formatted text.
    Text,
    /// PDF document.
    Pdf,
    /// Word processor document.
    Document,
    /// Spreadsheet.
    Spreadsheet,
    /// Slide deck.
    Presentation,
    /// Program, installer or library.
    Executable,
    /// `.lnk` or `.url` shortcut.
    Shortcut,
    /// Font file.
    Font,
    /// Disk or virtual drive image.
    DiskImage,
    /// Unknown extension.
    Other,
}

/// Category of an entry: [`FileKind::Folder`] for folder-like entries, else by extension.
pub fn file_kind(entry: &Entry) -> FileKind {
    if matches!(
        entry.kind,
        EntryKind::Dir | EntryKind::Link { is_dir: true }
    ) {
        return FileKind::Folder;
    }
    kind_for_extension(entry.extension())
}

/// Whether a folder holding `entries` is mostly pictures and videos (#916), as File Explorer
/// decides a folder is a Pictures or Videos folder: more than half of its items, and at least
/// five (in a folder of a few items one way or the other says little, and a view that changes
/// for them surprises more than it helps). Decided from a listing already in hand, never by
/// reading the folder again; a big one is judged by an even sample of a few thousand items.
pub fn mostly_media(entries: &[Entry]) -> bool {
    const SAMPLE: usize = 4096;
    const MIN: usize = 5;
    if entries.len() < MIN {
        return false;
    }
    let step = entries.len().div_ceil(SAMPLE).max(1);
    let (mut seen, mut media) = (0usize, 0usize);
    for entry in entries.iter().step_by(step) {
        seen += 1;
        if matches!(file_kind(entry), FileKind::Image | FileKind::Video) {
            media += 1;
        }
    }
    media >= MIN && media * 2 > seen
}

/// Category for a lowercase extension without the dot.
pub fn kind_for_extension(ext: &str) -> FileKind {
    match ext {
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico"
        | "cur" | "svg" | "heic" | "heif" | "avif" | "psd" => FileKind::Image,
        // Camera raw files (#333), shown by the preview they carry.
        ext if crate::raw::is_raw_extension(ext) => FileKind::Image,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "flv" | "m4v" | "mpg" | "mpeg" => {
            FileKind::Video
        }
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" => FileKind::Audio,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" => {
            FileKind::Archive
        }
        "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "go" | "py" | "rb"
        | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "vue" | "svelte" | "html" | "htm"
        | "css" | "scss" | "less" | "json" | "jsonc" | "toml" | "yaml" | "yml" | "xml" | "sql"
        | "sh" | "bash" | "ps1" | "psm1" | "bat" | "cmd" | "lua" | "php" | "swift" | "dart"
        | "zig" | "proto" | "graphql" | "ini" | "cfg" | "conf" | "lock" => FileKind::Code,
        "txt" | "log" | "md" | "markdown" | "rst" | "csv" | "tsv" | "rtf" | "nfo" => FileKind::Text,
        "pdf" => FileKind::Pdf,
        "doc" | "docx" | "odt" | "pages" => FileKind::Document,
        "xls" | "xlsx" | "xlsm" | "ods" | "numbers" => FileKind::Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => FileKind::Presentation,
        "exe" | "msi" | "dll" | "sys" | "com" | "appx" | "msix" => FileKind::Executable,
        "lnk" | "url" => FileKind::Shortcut,
        "ttf" | "otf" | "woff" | "woff2" | "ttc" => FileKind::Font,
        "iso" | "img" | "vhd" | "vhdx" | "dmg" => FileKind::DiskImage,
        _ => FileKind::Other,
    }
}

/// Longest extension [`ext_lowercase`] keeps. The ones [`kind_for_extension`] and
/// [`crate::dirsize::Category::of_extension`] know are at most 8 bytes.
pub(crate) const EXT_MAX: usize = 16;

/// `ext` in ASCII lowercase, written into `buf` instead of a new `String`: searches with a
/// `type:` filter and indexed size counts do this once per item. An extension longer than
/// [`EXT_MAX`] comes back empty, which is of no known kind either.
pub(crate) fn ext_lowercase<'a>(ext: &str, buf: &'a mut [u8; EXT_MAX]) -> &'a str {
    let Some(out) = buf.get_mut(..ext.len()) else {
        return "";
    };
    out.copy_from_slice(ext.as_bytes());
    out.make_ascii_lowercase();
    // Lowercasing ASCII bytes keeps UTF-8 valid, so this never falls back.
    std::str::from_utf8(out).unwrap_or("")
}

/// Only these ask the system for an icon (for apps, shortcuts and icon files the icon is the
/// content).
pub fn wants_system_icon(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && matches!(entry.extension(), "exe" | "lnk" | "ico")
}

/// Internet shortcuts (`.url`), which may name an icon of their own (`IconFile` in the file,
/// [`crate::url_shortcut`]). Their icon is read from the file, so not for a cloud placeholder.
pub fn wants_url_icon(entry: &Entry) -> bool {
    entry.kind == EntryKind::File && !entry.is_cloud_placeholder() && entry.extension() == "url"
}

/// Files of a type the theme has no icon for (CAD drawings, project files, anything not in
/// [`kind_for_extension`]) get the icon Windows has for the type, from the program registered
/// for it, as in File Explorer. Looked up by extension only, so it reads nothing (cloud
/// placeholders and network files included).
pub fn wants_type_icon(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.extension().is_empty()
        && !wants_system_icon(entry)
        && kind_for_extension(entry.extension()) == FileKind::Other
}

/// Whether the list never shows this file's extension, whatever "Show file extensions" says:
/// shortcuts (`.lnk`, `.url`), which Windows marks `NeverShowExt`, so File Explorer shows them
/// by name alone (#889). Their rename box holds the name alone too.
pub fn never_shows_extension(entry: &Entry) -> bool {
    !entry.is_dir_like() && kind_for_extension(entry.extension()) == FileKind::Shortcut
}

/// Whether a type's registered `DefaultIcon` is the file itself (`%1`, possibly quoted): every
/// file has its own icon, so the one Windows gives for the extension alone is the blank document
/// and the icon has to be asked for per file, as for `.ico`.
pub fn default_icon_is_the_file(default_icon: &str) -> bool {
    default_icon.trim().trim_matches('"') == "%1"
}

/// Size limit for thumbnail sources. Larger images take too long and too much memory to
/// decode, so they get the type icon.
pub const MAX_THUMBNAIL_SOURCE: u64 = 64 * 1024 * 1024;

/// Videos get Windows' thumbnail (a frame), asked for in a separate process. Not cloud
/// placeholders: making one reads the file, which would download it.
pub fn can_video_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && kind_for_extension(entry.extension()) == FileKind::Video
}

/// Office documents (Word, Excel, PowerPoint and the like) get Windows' thumbnail, as File
/// Explorer shows it: the picture the document carries, or one the installed office suite's
/// thumbnail provider draws. Without one they keep their icon. Not cloud placeholders: making one
/// reads the file.
pub fn can_office_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && matches!(
            kind_for_extension(entry.extension()),
            FileKind::Document | FileKind::Spreadsheet | FileKind::Presentation
        )
}

/// A file of a type the theme has no icon for may still have a thumbnail: Windows (or a program
/// installed on it) registers a thumbnail provider for many types, such as macro-enabled Office
/// documents and Visio drawings. Fonts too, though the theme has an icon for them: File Explorer
/// shows a font's own letters (#777). Whether one is registered for the extension is looked up
/// in the background (`media::has_thumbnail_handler`); this is the part that needs no lookup. Not
/// cloud placeholders: making a thumbnail reads the file.
pub fn can_handler_thumbnail(entry: &Entry) -> bool {
    let font =
        entry.kind == EntryKind::File && kind_for_extension(entry.extension()) == FileKind::Font;
    (wants_type_icon(entry) || font) && !entry.is_cloud_placeholder() && entry.size > 0
}

/// MPEG transport stream packets are this long; each starts with [`TS_SYNC`].
const TS_PACKET: usize = 188;
/// The sync byte that starts every transport stream packet.
const TS_SYNC: u8 = 0x47;
/// Bytes read to tell a transport stream: the start of the first three packets.
pub const TS_SNIFF: u64 = (2 * TS_PACKET + 1) as u64;

/// A `.ts` file may be TypeScript source or a video (an MPEG transport stream, as TV recorders
/// and screen recorders save): only its first bytes tell ([`is_transport_stream`]). Like
/// [`can_video_thumbnail`], never an online-only file. Big enough to hold three packets' starts.
pub fn maybe_transport_stream(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size >= TS_SNIFF
        && entry.extension() == "ts"
}

/// Whether a file's first [`TS_SNIFF`] bytes are an MPEG transport stream's: the sync byte at the
/// start of the first three packets (TypeScript source would need a `G` at exactly those three
/// places).
pub fn is_transport_stream(head: &[u8]) -> bool {
    head.len() >= TS_SNIFF as usize && (0..3).all(|packet| head[packet * TS_PACKET] == TS_SYNC)
}

/// A `.ts` file as listed: path, modified time, size. A file saved again is looked at again.
type TsKey = (PathBuf, Option<SystemTime>, u64);
/// `.ts` files already looked at ([`sniffed_kind`]): whether each is a transport stream.
static TS_SEEN: LazyLock<Mutex<HashMap<TsKey, bool>>> = LazyLock::new(Mutex::default);
/// Forgotten past this many.
const TS_SEEN_MAX: usize = 4096;

fn ts_key(path: &Path, entry: &Entry) -> TsKey {
    (path.to_path_buf(), entry.modified, entry.size)
}

/// The file's kind, reading the first bytes of a `.ts` file to tell a recording (D703); other
/// files by extension, as [`file_kind`]. Remembered for [`known_kind`]. Background threads only.
pub fn sniffed_kind(fs: &dyn Fs, path: &Path, entry: &Entry) -> FileKind {
    if !maybe_transport_stream(entry) {
        return file_kind(entry);
    }
    let key = ts_key(path, entry);
    let seen = TS_SEEN.lock().get(&key).copied();
    let stream = seen.unwrap_or_else(|| {
        let stream = fs
            .read_head(path, TS_SNIFF)
            .is_ok_and(|head| is_transport_stream(&head));
        let mut seen = TS_SEEN.lock();
        if seen.len() >= TS_SEEN_MAX {
            seen.clear();
        }
        seen.insert(key, stream);
        stream
    });
    if stream {
        FileKind::Video
    } else {
        file_kind(entry)
    }
}

/// The file's kind as far as it is known without reading it: a `.ts` file is a video once
/// [`sniffed_kind`] found it to be one (its thumbnail or preview was loaded), else code. Safe on
/// the UI thread.
pub fn known_kind(path: &Path, entry: &Entry) -> FileKind {
    if maybe_transport_stream(entry) && TS_SEEN.lock().get(&ts_key(path, entry)) == Some(&true) {
        FileKind::Video
    } else {
        file_kind(entry)
    }
}

/// Audio files get the cover art they hold as their thumbnail, from Windows like a video's frame
/// (in the same separate process); one without cover art keeps its icon. Not cloud placeholders:
/// reading the cover would download the file.
pub fn can_audio_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && kind_for_extension(entry.extension()) == FileKind::Audio
}

/// A design file that carries a picture of itself (#365), read by `arke_core::design` without
/// asking Windows' thumbnail handlers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DesignFile {
    /// Photoshop (`.psd`, `.psb`): the thumbnail among its image resources.
    Photoshop,
    /// Illustrator (`.ai`): the thumbnail in its XMP metadata.
    Illustrator,
    /// EPUB book (`.epub`): its cover image, named in the package file (#748).
    Epub,
}

/// Which design file a lowercase extension is, if it is one that carries a thumbnail.
pub fn design_file(ext: &str) -> Option<DesignFile> {
    match ext {
        "psd" | "psb" => Some(DesignFile::Photoshop),
        "ai" => Some(DesignFile::Illustrator),
        "epub" => Some(DesignFile::Epub),
        _ => None,
    }
}

/// Design files get the thumbnail they carry: only the part of the file that holds it is read, so
/// there is no size limit. Not cloud placeholders: reading would download the file.
pub fn can_design_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && design_file(entry.extension()).is_some()
}

/// Largest PDF whose first page is rendered as a thumbnail. Windows' renderer reads the page tree
/// and the first page only, but a huge scan still takes long to open, so it keeps its type icon.
pub const MAX_PDF_THUMBNAIL_SOURCE: u64 = 256 * 1024 * 1024;

/// PDFs get their first page as the thumbnail, rendered by Windows. Not cloud placeholders:
/// rendering reads the file, which would download it.
pub fn can_pdf_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && entry.size <= MAX_PDF_THUMBNAIL_SOURCE
        && entry.extension() == "pdf"
}

/// Largest image or PDF Windows is asked to make a thumbnail of when it is over
/// [`MAX_THUMBNAIL_SOURCE`] (#824) or [`MAX_PDF_THUMBNAIL_SOURCE`] (#751); beyond this the file
/// keeps its icon.
pub const MAX_OVERSIZED_SOURCE: u64 = 1024 * 1024 * 1024;

/// An image or PDF too big for Arke to make a thumbnail of itself gets Windows' thumbnail, as File
/// Explorer shows it, made in the thumbnail host like a video's. Not cloud placeholders: making
/// one reads the file.
pub fn can_oversized_thumbnail(entry: &Entry) -> bool {
    let over = if entry.extension() == "pdf" {
        entry.size > MAX_PDF_THUMBNAIL_SOURCE
    } else {
        entry.size > MAX_THUMBNAIL_SOURCE && is_decodable_image_extension(entry.extension())
    };
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && over
        && entry.size <= MAX_OVERSIZED_SOURCE
}

/// A photo or video on a phone may have a small picture the phone made of it (#1009), which is
/// asked for instead of reading the file.
pub fn can_device_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && entry.size > 0
        && matches!(
            kind_for_extension(entry.extension()),
            FileKind::Image | FileKind::Video
        )
}

fn is_decodable_image_extension(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff"
    )
}

/// Whether `ext` (lowercase, no dot) is a picture format Arke has no decoder for, so only Windows
/// can make its thumbnail and preview: through the provider registered for it (the Store's image
/// extensions, or a program that installs one), as File Explorer does (#1392).
pub fn is_shell_image_extension(ext: &str) -> bool {
    matches!(ext, "heic" | "heif" | "avif")
}

/// A picture Arke can't decode (see [`is_shell_image_extension`]) gets Windows' thumbnail, made in
/// the thumbnail host like a video's; with no provider registered it keeps its icon. Not cloud
/// placeholders: making one reads the file. The limit is the one for oversized pictures.
pub fn can_shell_image_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && entry.size <= MAX_OVERSIZED_SOURCE
        && is_shell_image_extension(entry.extension())
}

/// An archive may have a thumbnail too (the cover of a comic or the first picture in it), from a
/// program's provider (#1339). Whether one is registered for its type is looked up in the
/// background (`media::has_thumbnail_handler`); this is the part that needs no lookup. Not cloud
/// placeholders: making one reads the file. Not empty or beyond [`MAX_OVERSIZED_SOURCE`].
pub fn can_shell_archive_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && entry.size <= MAX_OVERSIZED_SOURCE
        && kind_for_extension(entry.extension()) == FileKind::Archive
}

/// A camera's raw file (#333): its thumbnail and preview are the JPEG it carries
/// ([`crate::raw`]), read without a raw decoder. Only the parts holding it are read, so there is
/// no size limit; never a cloud placeholder, which reading would download.
pub fn can_raw_thumbnail(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && crate::raw::is_raw_extension(entry.extension())
}

/// Pictures whose size and day the photo wall reads from their header (#289): the formats Arke
/// decodes and camera raw files. Only a few small reads at the start, whatever the size; never a
/// cloud placeholder.
pub fn can_read_photo_header(entry: &Entry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && (is_decodable_image_extension(entry.extension())
            || crate::raw::is_raw_extension(entry.extension()))
}

/// An SVG is text; one bigger than this is mostly an embedded picture or a hostile file, so it
/// gets the type icon.
pub const MAX_SVG_SOURCE: u64 = 8 * 1024 * 1024;

/// Whether `ext` (lowercase, no dot) is SVG, which the app draws as vectors instead of decoding.
pub fn is_svg_extension(ext: &str) -> bool {
    ext == "svg"
}

/// Formats we can draw for thumbnails in Rust. `.ico` is decoded too, as the picture it holds
/// (#1377), where thumbnails are shown; `wants_system_icon` still gives it its icon in views
/// without them. `.cur` has the layout of `.ico` apart from its type field, and SVG is drawn by
/// the app.
pub fn can_thumbnail(entry: &Entry) -> bool {
    let ext = entry.extension();
    entry.kind == EntryKind::File
        // Thumbnailing cloud placeholders would download every photo in the folder.
        && !entry.is_cloud_placeholder()
        && entry.size > 0
        && entry.size <= MAX_THUMBNAIL_SOURCE
        && (is_decodable_image_extension(ext)
            || ext == "cur"
            || ext == "ico"
            || (is_svg_extension(ext) && entry.size <= MAX_SVG_SOURCE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `DefaultIcon` of `%1` (quoted or not) means the file holds its own icon.
    #[test]
    fn default_icon_of_the_file_itself() {
        assert!(default_icon_is_the_file("%1"));
        assert!(default_icon_is_the_file("\"%1\""));
        assert!(default_icon_is_the_file(" \"%1\" "));
        assert!(!default_icon_is_the_file(r"C:\cad\acad.exe,3"));
        assert!(!default_icon_is_the_file(r#""C:\cad\%1.exe""#));
        assert!(!default_icon_is_the_file(""));
    }

    #[test]
    fn lowercases_extensions_without_allocating() {
        let mut buf = [0; EXT_MAX];
        assert_eq!(ext_lowercase("JPG", &mut buf), "jpg");
        assert_eq!(ext_lowercase("Markdown", &mut buf), "markdown");
        assert_eq!(ext_lowercase("", &mut buf), "");
        assert_eq!(
            ext_lowercase("\u{c9}T\u{c9}", &mut buf),
            "\u{c9}t\u{c9}",
            "only ASCII changes"
        );
        assert_eq!(
            ext_lowercase(&"X".repeat(EXT_MAX), &mut buf),
            "x".repeat(EXT_MAX)
        );
        assert_eq!(ext_lowercase(&"x".repeat(EXT_MAX + 1), &mut buf), "");
    }

    fn file(name: &str, size: u64) -> Entry {
        Entry::new(name, EntryKind::File, size, None, 0)
    }

    /// Shortcuts are shown by name alone, in any case; other files and folders named like one
    /// aren't (#889).
    #[test]
    fn shortcuts_never_show_their_extension() {
        assert!(never_shows_extension(&file("Steam.lnk", 1)));
        assert!(never_shows_extension(&file("Docs.URL", 1)));
        assert!(!never_shows_extension(&file("notes.txt", 1)));
        assert!(!never_shows_extension(&file("lnk", 1)));
        assert!(!never_shows_extension(&Entry::new(
            "links.lnk",
            EntryKind::Dir,
            0,
            None,
            0x10
        )));
    }

    /// Camera raw files are pictures, thumbnailed from the preview they carry (#333); the photo
    /// wall reads the header of raw files and of the formats Arke decodes (#289).
    #[test]
    fn raw_files_are_pictures_with_their_own_preview() {
        for name in [
            "a.CR3", "b.nef", "c.arw", "d.dng", "e.raf", "f.rw2", "g.orf",
        ] {
            let entry = file(name, 1000);
            assert_eq!(file_kind(&entry), FileKind::Image, "{name}");
            assert!(can_raw_thumbnail(&entry), "{name}");
            assert!(can_read_photo_header(&entry), "{name}");
            assert!(!can_thumbnail(&entry), "{name}: not decoded whole");
        }
        assert!(!can_raw_thumbnail(&file("empty.cr2", 0)));
        assert!(!can_raw_thumbnail(&file("photo.jpg", 1000)));
        assert!(can_read_photo_header(&file("photo.jpg", 1000)));
        assert!(!can_read_photo_header(&file("notes.txt", 1000)));
        assert!(!can_read_photo_header(&Entry::new(
            "a.jpg",
            EntryKind::File,
            1000,
            None,
            0x40_0000
        )));
    }

    /// Office documents ask Windows for a thumbnail; not empty ones, cloud placeholders or PDFs
    /// (which Arke renders itself).
    #[test]
    fn office_documents_ask_windows() {
        assert!(can_office_thumbnail(&file("Report.DOCX", 1000)));
        assert!(can_office_thumbnail(&file("old.doc", 1000)));
        assert!(can_office_thumbnail(&file("sheet.xlsx", 1000)));
        assert!(can_office_thumbnail(&file("deck.pptx", 1000)));
        assert!(!can_office_thumbnail(&file("empty.docx", 0)));
        assert!(!can_office_thumbnail(&file("paper.pdf", 1000)));
        assert!(!can_office_thumbnail(&file("notes.txt", 1000)));
        assert!(!can_office_thumbnail(&Entry::new(
            "a.docx",
            EntryKind::File,
            1000,
            None,
            0x40_0000
        )));
    }

    /// Types the theme has no icon for may have a thumbnail provider, and so may fonts (#777);
    /// other types with their own icon, empty files, cloud placeholders and folders never ask.
    #[test]
    fn unknown_types_may_have_a_thumbnail_handler() {
        assert!(can_handler_thumbnail(&file("macro.docm", 1000)));
        assert!(can_handler_thumbnail(&file("plan.VSDX", 1000)));
        assert!(can_handler_thumbnail(&file("arial.ttf", 1000)));
        assert!(can_handler_thumbnail(&file("Inter.OTF", 1000)));
        assert!(!can_handler_thumbnail(&file("empty.ttf", 0)));
        assert!(!can_handler_thumbnail(&file("empty.docm", 0)));
        assert!(!can_handler_thumbnail(&file("report.docx", 1000)));
        assert!(!can_handler_thumbnail(&file("app.exe", 1000)));
        assert!(!can_handler_thumbnail(&file("README", 1000)));
        assert!(!can_handler_thumbnail(&Entry::new(
            "a.docm",
            EntryKind::File,
            1000,
            None,
            0x40_0000
        )));
    }

    /// `.ts` is TypeScript or a video: only big enough local files are looked at, and only a
    /// sync byte at the start of each of the first three packets makes it a video.
    #[test]
    fn transport_streams_are_told_from_typescript() {
        assert!(maybe_transport_stream(&file("Recording.TS", 10_000)));
        assert!(!maybe_transport_stream(&file("app.ts", 100)));
        assert!(!maybe_transport_stream(&file("clip.mp4", 10_000)));
        assert!(!maybe_transport_stream(&Entry::new(
            "rec.ts",
            EntryKind::File,
            10_000,
            None,
            0x40_0000
        )));

        let mut stream = vec![0xff; 3 * 188];
        for packet in 0..3 {
            stream[packet * 188] = 0x47;
        }
        assert!(is_transport_stream(&stream));
        assert!(is_transport_stream(&stream[..TS_SNIFF as usize]));
        assert!(!is_transport_stream(&stream[..TS_SNIFF as usize - 1]));
        stream[376] = 0;
        assert!(!is_transport_stream(&stream));

        let source = "import { a } from './a';\n".repeat(20);
        assert!(!is_transport_stream(source.as_bytes()));
    }

    /// OneDrive online-only files: no thumbnail and no system icon (both read the content,
    /// which triggers a download).
    #[test]
    fn cloud_placeholders_are_never_read() {
        let online_only = Entry::new("a.jpg", EntryKind::File, 1000, None, 0x40_0000);
        assert!(online_only.is_cloud_placeholder());
        assert!(!can_thumbnail(&online_only));
        let exe = Entry::new("setup.exe", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!wants_system_icon(&exe));
        // Once downloaded (no recall attribute) it is handled normally.
        let local = Entry::new("a.jpg", EntryKind::File, 1000, None, 0);
        assert!(can_thumbnail(&local));
    }

    /// Videos with content get a frame; not other files, empty ones or cloud placeholders (the
    /// frame would download the video).
    #[test]
    fn videos_get_a_frame_unless_online_only() {
        assert!(can_video_thumbnail(&file("Trip.MP4", 1000)));
        assert!(can_video_thumbnail(&file("clip.mkv", 1000)));
        assert!(!can_video_thumbnail(&file("clip.mkv", 0)));
        assert!(!can_video_thumbnail(&file("song.mp3", 1000)));
        assert!(
            !can_thumbnail(&file("clip.mp4", 1000)),
            "not decoded in Rust"
        );
        let online_only = Entry::new("clip.mp4", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!can_video_thumbnail(&online_only));
        let dir = Entry::new("clips.mp4", EntryKind::Dir, 0, None, 0);
        assert!(!can_video_thumbnail(&dir));
    }

    /// Audio files with content are asked for their cover art; design files for the thumbnail
    /// they carry, however large they are. Neither when online-only.
    #[test]
    fn audio_and_design_files_get_their_own_pictures() {
        assert!(can_audio_thumbnail(&file("Song.MP3", 1000)));
        assert!(can_audio_thumbnail(&file("album.flac", 1000)));
        assert!(!can_audio_thumbnail(&file("song.mp3", 0)));
        assert!(!can_audio_thumbnail(&file("clip.mp4", 1000)));
        assert!(can_design_thumbnail(&file("Poster.PSD", 1000)));
        assert!(can_design_thumbnail(&file("big.psb", 8 << 30)));
        assert!(can_design_thumbnail(&file("logo.ai", 1000)));
        assert!(!can_design_thumbnail(&file("logo.ai", 0)));
        assert!(!can_design_thumbnail(&file("logo.eps", 1000)));
        assert_eq!(design_file("psb"), Some(DesignFile::Photoshop));
        assert_eq!(design_file("ai"), Some(DesignFile::Illustrator));
        assert_eq!(design_file("epub"), Some(DesignFile::Epub));
        assert_eq!(design_file("png"), None);
        for name in ["song.mp3", "logo.ai"] {
            let online_only = Entry::new(name, EntryKind::File, 1000, None, 0x40_0000);
            assert!(!can_audio_thumbnail(&online_only));
            assert!(!can_design_thumbnail(&online_only));
        }
        let dir = Entry::new("covers.psd", EntryKind::Dir, 0, None, 0);
        assert!(!can_design_thumbnail(&dir));
    }

    /// PDFs with content get a first-page thumbnail, unless online-only or huge.
    #[test]
    fn pdfs_get_a_page_unless_online_only_or_huge() {
        assert!(can_pdf_thumbnail(&file("Report.PDF", 1000)));
        assert!(!can_pdf_thumbnail(&file("report.pdf", 0)));
        assert!(!can_pdf_thumbnail(&file(
            "report.pdf",
            MAX_PDF_THUMBNAIL_SOURCE + 1
        )));
        assert!(!can_pdf_thumbnail(&file("report.docx", 1000)));
        let online_only = Entry::new("report.pdf", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!can_pdf_thumbnail(&online_only));
        let dir = Entry::new("reports.pdf", EntryKind::Dir, 0, None, 0);
        assert!(!can_pdf_thumbnail(&dir));
    }

    /// #916: more than half pictures and videos, and at least five of them; folders count as
    /// items that aren't.
    #[test]
    fn mostly_media_folders() {
        let named = |names: &[&str]| -> Vec<Entry> {
            names
                .iter()
                .map(|n| {
                    if n.ends_with('/') {
                        Entry::new(n.trim_end_matches('/'), EntryKind::Dir, 0, None, 0)
                    } else {
                        file(n, 1)
                    }
                })
                .collect()
        };
        assert!(mostly_media(&named(&[
            "a.JPG",
            "b.heic",
            "c.mp4",
            "d.png",
            "e.MOV",
            "notes.txt"
        ])));
        assert!(
            !mostly_media(&named(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"])),
            "too few"
        );
        assert!(!mostly_media(&named(&[
            "a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg", "u.txt", "w.txt", "x.txt", "y.txt", "z/"
        ])));
        assert!(!mostly_media(&named(&[
            "a.mp3", "b.mp3", "c.mp3", "d.mp3", "e.mp3", "f.pdf"
        ])));
        assert!(!mostly_media(&[]));
        // A big folder is sampled evenly, not by its first items.
        let mut big: Vec<Entry> = (0..20_000).map(|i| file(&format!("{i}.png"), 1)).collect();
        big.extend((0..5_000).map(|i| file(&format!("{i}.txt"), 1)));
        assert!(mostly_media(&big));
        big.extend((0..30_000).map(|i| file(&format!("{i}.doc"), 1)));
        assert!(!mostly_media(&big));
    }

    #[test]
    fn classifies_by_extension_case_insensitively() {
        assert_eq!(file_kind(&file("Photo.JPG", 1)), FileKind::Image);
        assert_eq!(file_kind(&file("main.rs", 1)), FileKind::Code);
        assert_eq!(file_kind(&file("Report.docx", 1)), FileKind::Document);
        assert_eq!(file_kind(&file("README", 1)), FileKind::Other);
        assert_eq!(file_kind(&file(".gitignore", 1)), FileKind::Other);
        let dir = Entry::new("src.rs", EntryKind::Dir, 0, None, 0);
        assert_eq!(file_kind(&dir), FileKind::Folder);
    }

    #[test]
    fn system_icons_only_for_exe_lnk_ico() {
        assert!(wants_system_icon(&file("app.EXE", 1)));
        assert!(wants_system_icon(&file("Shortcut.lnk", 1)));
        assert!(wants_system_icon(&file("a.ico", 1)));
        assert!(!wants_system_icon(&file("a.dll", 1)));
        assert!(!wants_system_icon(&file("a.png", 1)));
        let dir = Entry::new("x.exe", EntryKind::Dir, 0, None, 0);
        assert!(!wants_system_icon(&dir));
    }

    /// Images and PDFs over Arke's own size limits go to Windows instead, up to a ceiling.
    #[test]
    fn oversized_images_and_pdfs_ask_windows() {
        let asks = |name: &str, size: u64| can_oversized_thumbnail(&file(name, size));
        assert!(asks("big.png", MAX_THUMBNAIL_SOURCE + 1));
        assert!(!asks("small.png", 10));
        assert!(!asks("huge.png", MAX_OVERSIZED_SOURCE + 1));
        assert!(!asks("big.svg", MAX_THUMBNAIL_SOURCE + 1));
        assert!(asks("scan.pdf", MAX_PDF_THUMBNAIL_SOURCE + 1));
        assert!(!asks("scan.pdf", MAX_THUMBNAIL_SOURCE + 1));
        assert!(!can_oversized_thumbnail(&Entry::new(
            "big.png",
            EntryKind::File,
            MAX_THUMBNAIL_SOURCE + 1,
            None,
            0x40_0000
        )));
    }

    #[test]
    fn thumbnails_have_size_limits() {
        assert!(can_thumbnail(&file("a.png", 10)));
        assert!(!can_thumbnail(&file("a.png", 0)));
        assert!(!can_thumbnail(&file("a.png", MAX_THUMBNAIL_SOURCE + 1)));
        assert!(can_thumbnail(&file("a.ico", 10)), "icons show their picture");
        assert!(
            wants_system_icon(&file("a.ico", 10)),
            "and keep the icon without thumbnails"
        );
    }

    /// Archives ask for a provider's thumbnail (#1339), never the empty, huge or online-only ones.
    #[test]
    fn archives_may_ask_windows() {
        assert!(can_shell_archive_thumbnail(&file("comic.zip", 1000)));
        assert!(can_shell_archive_thumbnail(&file("Book.RAR", 1000)));
        assert!(!can_shell_archive_thumbnail(&file("a.zip", 0)));
        assert!(!can_shell_archive_thumbnail(&file(
            "a.zip",
            MAX_OVERSIZED_SOURCE + 1
        )));
        assert!(!can_shell_archive_thumbnail(&file("a.png", 1000)));
        let online_only = Entry::new("a.zip", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!can_shell_archive_thumbnail(&online_only));
        let offline = Entry::new("a.zip", EntryKind::File, 1000, None, 0x1000);
        assert!(!can_shell_archive_thumbnail(&offline));
        let heic_offline = Entry::new("a.heic", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!can_shell_image_thumbnail(&heic_offline));
    }

    /// HEIC, HEIF and AVIF are pictures Arke can't decode: Windows is asked for them (#1392), and
    /// never for the formats Arke draws itself, so those aren't slowed by a second attempt.
    #[test]
    fn undecodable_pictures_ask_windows() {
        for name in ["a.heic", "B.HEIF", "c.avif"] {
            let entry = file(name, 1000);
            assert_eq!(file_kind(&entry), FileKind::Image, "{name}");
            assert!(can_shell_image_thumbnail(&entry), "{name}");
            assert!(!can_thumbnail(&entry), "{name}: Arke has no decoder");
            assert!(!can_oversized_thumbnail(&entry), "{name}: not asked twice");
        }
        for name in ["a.png", "a.jpg", "a.webp", "a.svg", "a.cr2", "a.psd", "a.ico"] {
            assert!(!can_shell_image_thumbnail(&file(name, 1000)), "{name}");
        }
        assert!(!can_shell_image_thumbnail(&file("empty.heic", 0)));
        assert!(!can_shell_image_thumbnail(&file(
            "huge.heic",
            MAX_OVERSIZED_SOURCE + 1
        )));
        let online_only = Entry::new("a.heic", EntryKind::File, 1000, None, 0x40_0000);
        assert!(!can_shell_image_thumbnail(&online_only));
        let dir = Entry::new("a.heic", EntryKind::Dir, 0, None, 0);
        assert!(!can_shell_image_thumbnail(&dir));
    }

    #[test]
    fn svg_and_cur_get_thumbnails() {
        assert!(can_thumbnail(&file("a.svg", 10)));
        assert!(can_thumbnail(&file("A.SVG", MAX_SVG_SOURCE)));
        assert!(!can_thumbnail(&file("a.svg", MAX_SVG_SOURCE + 1)));
        assert!(can_thumbnail(&file("arrow.cur", 4000)));
        assert_eq!(file_kind(&file("arrow.cur", 1)), FileKind::Image);
        assert!(!wants_system_icon(&file("arrow.cur", 1)));
        assert!(!wants_type_icon(&file("arrow.cur", 1)));
        // Not one Windows is asked for when too big: the picture is the file's own.
        assert!(!can_oversized_thumbnail(&file(
            "arrow.cur",
            MAX_THUMBNAIL_SOURCE + 1
        )));
    }
}
