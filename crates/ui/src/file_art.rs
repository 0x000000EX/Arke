//! File type icons: turns a [`Look`] into an SVG, in full color.
//!
//! Each picture has two forms in `assets/files`: a small one on a 16 grid with everything on whole
//! pixels, for lists (`<name>-s.svg`), and a large one on a 48 grid with some depth
//! (`<name>-l.svg`). They are the same in both themes, like the folders.
//!
//! The files are templates; what differs between formats sharing a picture is filled in here:
//! - `{c}` is the format's color, `{c+24}` it 24% toward white, `{c-32}` 32% toward black, `{dark}`
//!   a very dark shade of it;
//! - `{band:COLOR:TEXT}` is the small form's label across the page's foot, `{tab:COLOR:TEXT:Y}` the
//!   large form's, a tab sticking out on the left. `COLOR` is `c` or `#rrggbb`, `TEXT` `L` for
//!   the look's letters or the letters themselves.
//!
//! Large labels keep clear of the bottom right corner, where the badge of the program that opens
//! the file sits (#280). The letters are drawn here too (strokes, and 3x5 pixel letters for the
//! small form), so no font is involved and they look the same everywhere.

use std::fmt::Write as _;

use arke_core::file_look::{Art, Look};

macro_rules! art {
    ($($variant:ident => $name:literal),* $(,)?) => {
        /// The template of `art`, small or large.
        const fn template(art: Art, small: bool) -> &'static str {
            match (art, small) {
                $(
                    (Art::$variant, true) => include_str!(concat!("../assets/files/", $name, "-s.svg")),
                    (Art::$variant, false) => include_str!(concat!("../assets/files/", $name, "-l.svg")),
                )*
            }
        }

        #[cfg(test)]
        const ARTS: &[Art] = &[$(Art::$variant),*];
    };
}

art![
    Doc => "doc",
    Sheet => "sheet",
    Slides => "slides",
    Pdf => "pdf",
    Text => "text",
    Log => "log",
    Markdown => "markdown",
    Csv => "csv",
    Ebook => "ebook",
    Photo => "photo",
    Raw => "raw",
    Vector => "vector",
    Layers => "layers",
    Video => "video",
    Subtitle => "subtitle",
    Audio => "audio",
    Playlist => "playlist",
    Archive => "archive",
    Disk => "disk",
    Code => "code",
    Data => "data",
    Config => "config",
    Script => "script",
    App => "app",
    Installer => "installer",
    Library => "library",
    Android => "android",
    Font => "font",
    Link => "link",
    Database => "database",
    Mail => "mail",
    Calendar => "calendar",
    Contact => "contact",
    Torrent => "torrent",
    Key => "key",
    Partial => "partial",
    Registry => "registry",
    Model => "model",
    Cad => "cad",
    Unknown => "unknown",
    Blank => "blank",
];

/// `look`'s icon as an SVG, small (lists) or large.
#[must_use]
pub fn svg(look: &Look, small: bool) -> String {
    let mut rest = template(look.art, small);
    let mut out = String::with_capacity(rest.len() + 1024);
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(end) = rest.find('}') else { break };
        fill(&mut out, &rest[..end], look);
        rest = &rest[end + 1..];
    }
    if small {
        out.push_str(rest);
        return out;
    }
    // The large form's label lies over the whole picture.
    out.push_str(rest.trim_end().trim_end_matches("</svg>"));
    label(&mut out, look);
    out.push_str("</svg>");
    out
}

/// Writes what the token `token` stands for.
fn fill(out: &mut String, token: &str, look: &Look) {
    let mut parts = token.split(':');
    let name = parts.next().unwrap_or_default();
    if matches!(name, "band" | "tab") {
        let color = match parts.next() {
            Some("c") | None => css(look.color),
            Some(fixed) => fixed.to_owned(),
        };
        let own = if name == "band" {
            look.short
        } else {
            look.label
        };
        let text = match parts.next() {
            Some("L") | None => own.as_str(),
            Some(fixed) => fixed,
        };
        let ink = look.ink.unwrap_or(0xff_ffff);
        if name == "band" {
            band(out, text, &color, ink);
        } else {
            let y = parts.next().and_then(|y| y.parse().ok()).unwrap_or(17.);
            tab(out, text, &color, ink, y);
        }
        return;
    }
    let color = match name {
        "dark" => shade(look.color, -72),
        "ink" => look.ink.unwrap_or(0xff_ffff),
        _ => shade(
            look.color,
            name.strip_prefix('c')
                .and_then(|by| by.parse().ok())
                .unwrap_or(0),
        ),
    };
    out.push_str(&css(color));
}

fn css(color: u32) -> String {
    format!("#{color:06x}")
}

/// `color` `by` percent toward white, or toward black when negative.
fn shade(color: u32, by: i32) -> u32 {
    let to = if by < 0 { 0 } else { 255 };
    (0..3).fold(0, |out, channel| {
        let shift = channel * 8;
        let from = ((color >> shift) & 0xff).cast_signed();
        let mixed = from + (to - from) * by.abs().min(100) / 100;
        out | (mixed.cast_unsigned() & 0xff) << shift
    })
}

/// A letter's width and strokes on a grid 7 high.
const fn letter(c: char) -> Option<(f32, &'static str)> {
    Some(match c {
        '0' | 'O' => (4.2, "M0 2.1a2.1 2.1 0 0 1 4.2 0V4.9a2.1 2.1 0 0 1-4.2 0z"),
        '1' => (1.7, "M0 1.3 1.7 0V7"),
        '2' => (4., "M.1 1.9C.2-.6 3.9-.6 3.9 1.9C3.9 3.7 0 4.7 0 7H4"),
        '3' => (4., "M.1 0H3.7L1.8 2.7C4.6 2.5 4.7 7 2 7C.9 7 .2 6.4 0 5.5"),
        '4' => (4.2, "M3.1 7V0L0 4.9H4.2"),
        '5' => (4., "M3.7 0H.6L.3 3.1C4.7 1.9 4.9 7 2 7C.9 7 .2 6.5 0 5.6"),
        '6' => (4.1, "M3.3 0C1.2 1 0 2.8 0 4.9a2.05 2.05 0 1 0 .3-1.1"),
        '7' => (3.9, "M0 0H3.9L1.5 7"),
        '8' => (4., "M2 3.3a1.7 1.65 0 1 1 .01 0M2 3.3a2 1.85 0 1 0 .01 0"),
        '9' => (4.1, "M.8 7C2.9 6 4.1 4.2 4.1 2.1a2.05 2.05 0 1 0-.3 1.1"),
        'A' => (4.2, "M0 7 2.1 0 4.2 7M.8 4.8H3.4"),
        'B' => (
            4.,
            "M0 0V7H2.2a1.85 1.85 0 0 0 0-3.7H0M0 3.3H2a1.65 1.65 0 0 0 0-3.3H0",
        ),
        'C' => (4., "M4 1.5A2.05 2.05 0 0 0 0 2.1V4.9A2.05 2.05 0 0 0 4 5.5"),
        'D' => (
            4.1,
            "M0 0V7H1.6A2.5 2.5 0 0 0 4.1 4.5V2.5A2.5 2.5 0 0 0 1.6 0z",
        ),
        'E' => (3.6, "M3.6 0H0V7H3.6M0 3.5H3.1"),
        'F' => (3.5, "M3.5 0H0V7M0 3.6H3"),
        'G' => (
            4.1,
            "M4 1.5A2.05 2.05 0 0 0 0 2.1V4.9A2.05 2.05 0 0 0 4.1 4.9V3.8H2.5",
        ),
        'H' => (4., "M0 0V7M4 0V7M0 3.5H4"),
        'I' => (0.1, "M0 0V7"),
        'J' => (3., "M3 0V5.3A1.5 1.6 0 0 1 0 5.3"),
        'K' => (4., "M0 0V7M3.8 0 0 4.2M1.4 2.7 4 7"),
        'L' => (3.4, "M0 0V7H3.4"),
        'M' => (5., "M0 7V0L2.5 4.2 5 0V7"),
        'N' => (4., "M0 7V0L4 7V0"),
        'P' => (4., "M0 7V0H2a2 2 0 0 1 0 4.1H0"),
        'Q' => (
            4.4,
            "M0 2.1a2.1 2.1 0 0 1 4.2 0V4.9a2.1 2.1 0 0 1-4.2 0zM2.7 5.2 4.4 7.3",
        ),
        'R' => (4.1, "M0 7V0H2a1.95 1.95 0 0 1 0 3.9H0M2.1 3.9 4.1 7"),
        'S' => (
            4.,
            "M3.8 1.4C3.5-.4.2-.5.2 1.8C.2 3.8 4 3.1 4 5.2C4 7.5.2 7.5 0 5.5",
        ),
        'T' => (4., "M0 0H4M2 0V7"),
        'U' => (4.1, "M0 0V4.9a2.05 2.05 0 0 0 4.1 0V0"),
        'V' => (4.2, "M0 0 2.1 7 4.2 0"),
        'W' => (5.8, "M0 0 1.4 7 2.9 1.6 4.4 7 5.8 0"),
        'X' => (4., "M0 0 4 7M4 0 0 7"),
        'Y' => (4., "M0 0 2 3.4 4 0M2 3.4V7"),
        'Z' => (3.9, "M0 0H3.8L0 7H3.9"),
        '+' => (3.4, "M0 3.7H3.4M1.7 2V5.4"),
        '#' => (4.2, "M1.6.4.9 6.6M3.4.4 2.7 6.6M.2 2.4H4.2M0 4.7H4"),
        '{' => (
            1.9,
            "M1.9 0C.6 0 1 1.3 1 2.2S.6 3.5 0 3.5C.6 3.5 1 3.9 1 4.8S.6 7 1.9 7",
        ),
        '}' => (
            1.9,
            "M0 0C1.3 0 .9 1.3.9 2.2S1.3 3.5 1.9 3.5C1.3 3.5.9 3.9.9 4.8S1.3 7 0 7",
        ),
        '<' => (2.8, "M2.8 1.2 0 3.5 2.8 5.8"),
        '>' => (2.8, "M0 1.2 2.8 3.5 0 5.8"),
        '/' => (2.6, "M2.6 0 0 7"),
        _ => return None,
    })
}

/// A letter as 3x5 pixels: an octal digit per row, its bits left to right.
const fn pixels(c: char) -> Option<u32> {
    Some(match c {
        '0' | 'O' => 0o25552,
        '1' => 0o26227,
        '2' => 0o61247,
        '3' => 0o61216,
        '4' => 0o55711,
        '5' => 0o74616,
        '6' => 0o34652,
        '7' => 0o71122,
        '8' => 0o25252,
        '9' => 0o25316,
        'A' => 0o25755,
        'B' => 0o65656,
        'C' => 0o34443,
        'D' => 0o65556,
        'E' => 0o74647,
        'F' => 0o74644,
        'G' => 0o34553,
        'H' => 0o55755,
        'I' => 0o72227,
        'J' => 0o11152,
        'K' => 0o55655,
        'L' => 0o44447,
        'M' => 0o57755,
        'N' => 0o65555,
        'P' => 0o65644,
        'Q' => 0o25563,
        'R' => 0o65655,
        'S' => 0o34216,
        'T' => 0o72222,
        'U' => 0o55557,
        'V' => 0o55552,
        'W' => 0o55775,
        'X' => 0o55255,
        'Y' => 0o55222,
        'Z' => 0o71247,
        '+' => 0o02720,
        '#' => 0o57575,
        '{' => 0o32623,
        '}' => 0o62326,
        '<' => 0o12421,
        '>' => 0o42124,
        '/' => 0o11244,
        _ => return None,
    })
}

/// Space between letters, on the letters' own grid.
const SPACING: f32 = 1.9;

/// How wide `text` is when its letters are `height` high.
fn width(text: &str, height: f32) -> f32 {
    let letters = text.chars().filter_map(letter);
    let (count, sum) = letters.fold((0u8, 0.), |(n, w), (letter, _)| (n + 1, w + letter));
    (sum + SPACING * f32::from(count.saturating_sub(1))) * height / 7.
}

/// Draws `text` with its top left corner at `x`, `y`, `height` high.
fn write_text(out: &mut String, text: &str, (x, y): (f32, f32), height: f32, ink: &str) {
    let scale = height / 7.;
    let _ = write!(
        out,
        r#"<g fill="none" stroke="{ink}" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">"#
    );
    let mut at = x;
    for (width, strokes) in text.chars().filter_map(letter) {
        let _ = write!(
            out,
            r#"<path transform="translate({at:.2} {y:.2}) scale({scale:.3})" d="{strokes}"/>"#
        );
        at += (width + SPACING) * scale;
    }
    out.push_str("</g>");
}

/// The small form's label: a band across the foot of the page, its letters on whole pixels.
fn band(out: &mut String, text: &str, color: &str, ink: u32) {
    let _ = write!(
        out,
        r#"<rect x="1" y="8" width="14" height="7" rx="1" fill="{color}"/>"#
    );
    let letters: Vec<u32> = text.chars().take(3).filter_map(pixels).collect();
    let Some(wide) = (letters.len() * 4).checked_sub(1) else {
        return;
    };
    let _ = write!(out, r#"<path fill="{}" d=""#, css(ink));
    let mut x = 8 - wide / 2;
    for bits in letters {
        for row in 0..5 {
            for column in 0..3 {
                if (bits >> ((4 - row) * 3 + (2 - column))) & 1 == 1 {
                    let _ = write!(out, "M{} {}h1v1h-1z", x + column, 9 + row);
                }
            }
        }
        x += 4;
    }
    out.push_str(r#""/>"#);
}

/// The large page's label: a tab sticking out on the left.
fn tab(out: &mut String, text: &str, color: &str, ink: u32, y: f32) {
    if text.is_empty() {
        return;
    }
    let letters = width(text, 8.5);
    let wide = (letters + 9.).max(22.);
    let _ = write!(
        out,
        r##"<rect x="3.5" y="{}" width="{wide:.2}" height="13" rx="2.6" fill="#000" opacity=".18"/><rect x="3.5" y="{y}" width="{wide:.2}" height="13" rx="2.6" fill="{color}"/><rect x="4.5" y="{}" width="{:.2}" height="1" rx=".5" fill="#fff" opacity=".28"/>"##,
        y + 0.9,
        y + 0.6,
        wide - 2.
    );
    let x = 3.5 + (wide - letters) / 2.;
    write_text(out, text, (x, y + 2.25), 8.5, &css(ink));
}

/// A small plate with the letters, at the bottom left of pictures, films, songs and the like.
fn plate(out: &mut String, text: &str, (x, y): (f32, f32), ink: &str, back: &str, opacity: f32) {
    let wide = width(text, 6.5) + 5.6;
    let _ = write!(
        out,
        r#"<rect x="{x}" y="{y}" width="{wide:.2}" height="10" rx="2" fill="{back}" opacity="{opacity}"/>"#
    );
    write_text(out, text, (x + 2.8, y + 1.75), 6.5, ink);
}

/// The letters on the large form of pictures that don't carry a tab.
fn label(out: &mut String, look: &Look) {
    let text = look.label.as_str();
    if text.is_empty() {
        return;
    }
    let white = "#ffffff";
    match look.art {
        Art::Ebook => plate(out, text, (16., 23.), white, "#2a1b47", 0.85),
        Art::Photo => plate(out, text, (7.5, 30.), white, "#1d2230", 0.78),
        Art::Raw => plate(out, text, (5.5, 30.5), white, "#12161f", 0.85),
        Art::Vector => plate(out, text, (14., 29.), white, "#3d1f66", 0.88),
        Art::Layers => plate(out, text, (3.5, 31.), white, "#0f2442", 0.9),
        Art::Video => plate(out, text, (11., 29.), white, &css(look.color), 1.),
        Art::Subtitle => plate(out, text, (8., 12.), "#20263a", "#ffe9a8", 1.),
        Art::Audio => plate(
            out,
            text,
            (9.5, 31.),
            white,
            &css(shade(look.color, -70)),
            0.7,
        ),
        Art::Disk => plate(out, text, (5., 31.), white, "#3f4a57", 0.92),
        Art::Installer => plate(out, text, (8., 32.), "#4a3208", "#fbf2e2", 0.95),
        Art::Android => plate(out, text, (5., 27.), white, "#1b663a", 1.),
        Art::Model => plate(out, text, (4., 31.), white, "#4a2403", 0.88),
        Art::Cad => plate(out, text, (5.5, 30.), white, "#12304d", 0.9),
        // On the box beside its zipper, as large as fits.
        Art::Archive => {
            let height = (8.6 * 18.5 / width(text, 8.6)).min(8.6);
            let x = 30.6 - width(text, height) / 2.;
            let ink = css(look.ink.unwrap_or(0xff_ffff));
            write_text(out, text, (x, 24. - height / 2.), height, &ink);
        }
        Art::Config => write_text(out, text, (13., 36.5), 5.8, "#5d6b80"),
        Art::Library => write_text(out, text, (12.5, 37.), 5.4, "#54688a"),
        Art::Key => write_text(out, text, (13., 36.), 6., white),
        Art::Partial => write_text(out, text, (13., 36.5), 5.8, "#6b7686"),
        // Told by the picture alone, or labeled by a tab in their template.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arke_core::file_look::{Art, Label};

    fn look(art: Art, label: &str) -> Look {
        Look {
            art,
            label: Label::new(label),
            short: Label::new(&label[..label.len().min(3)]),
            color: 0x2468d8,
            ink: None,
            system_first: false,
        }
    }

    /// Every picture fills in completely, in both forms, on its own grid.
    #[test]
    fn every_template_is_filled_in() {
        for &art in ARTS {
            for (small, grid) in [(true, "0 0 16 16"), (false, "0 0 48 48")] {
                for text in ["", "AB", "JAVA"] {
                    let svg = svg(&look(art, text), small);
                    assert!(svg.contains(grid), "{art:?}");
                    assert!(svg.trim_end().ends_with("</svg>"), "{art:?}");
                    assert!(!svg.contains(['{', '}']), "{art:?}: {svg}");
                }
            }
        }
    }

    /// Both letter sets have everything a label may hold.
    #[test]
    fn every_label_character_has_its_letters() {
        for c in (b'A'..=b'Z').chain(b'0'..=b'9').chain(*b"+#{}<>/") {
            let text = char::from(c).to_string();
            assert_eq!(Label::new(&text).as_str(), text);
            assert!(letter(char::from(c)).is_some(), "{text}");
            assert!(pixels(char::from(c)).is_some(), "{text}");
        }
    }

    #[test]
    fn shades_mix_toward_white_and_black() {
        assert_eq!(shade(0x80_4020, 0), 0x80_4020);
        assert_eq!(shade(0x80_4020, 100), 0xff_ffff);
        assert_eq!(shade(0x80_4020, -100), 0);
        assert_eq!(shade(0x64_0000, -50), 0x32_0000);
    }

    /// The small form's letters stay inside its band.
    #[test]
    fn three_letters_fit_the_band() {
        let mut out = String::new();
        band(&mut out, "WWW", "#000000", 0xff_ffff);
        let xs = out.split('M').skip(1).filter_map(|cell| {
            let x: u32 = cell.split(' ').next()?.parse().ok()?;
            Some(x)
        });
        let xs: Vec<u32> = xs.collect();
        assert!(xs.iter().all(|x| (2..14).contains(x)), "{xs:?}");
    }
}
