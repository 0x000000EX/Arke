//! A folder as the background under the file list: its still pictures (not GIFs) take turns, by
//! name or shuffled anew each round, every [`Settings::background_interval`] seconds. Any other
//! background is a plain picture, GPUI's own `img` of its path (a GIF moves), as before.
//!
//! One for the app: every pane draws the same picture. Nothing here runs while the background is a
//! plain picture or none. The UI thread never waits: the folder is listed and its pictures decoded
//! on threads of their own.
//!
//! [`Settings::background_interval`]: crate::settings::Settings::background_interval

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arke_core::filetype::{FileKind, kind_for_extension};
use gpui::{App, AsyncApp, Global, RenderImage, Task};

use crate::settings::{BackdropOrder, SettingsStore};

/// The longer side a folder's pictures are decoded to: enough for a 4K screen's paper.
const SLIDE_PX: u32 = 2560;
/// The shortest turn a picture gets, whatever the settings file says.
const MIN_INTERVAL: u32 = 5;
/// A folder whose pictures fail this many times in a row is given up on.
const MAX_FAILURES: usize = 50;

/// What the background shows, from the settings.
#[derive(Clone, PartialEq)]
struct Source {
    path: PathBuf,
    order: BackdropOrder,
    interval: u32,
}

/// What the panes draw under their rows.
#[derive(Clone, Default)]
pub(crate) enum Shown {
    /// The picture at the path, decoded by GPUI.
    #[default]
    Plain,
    /// Nothing (yet): a folder still being read, or one without pictures.
    Nothing,
    /// A folder's picture in its turn.
    Slide(Arc<RenderImage>),
}

struct Backdrop {
    source: Source,
    shown: Shown,
    /// The slideshow; it stops as it drops.
    _task: Task<()>,
}

impl Global for Backdrop {}

/// What the panes draw: [`Shown::Plain`] unless a folder is the background.
pub(crate) fn shown(cx: &App) -> Shown {
    cx.try_global::<Backdrop>()
        .map_or_else(Shown::default, |b| b.shown.clone())
}

/// Starts or stops the slideshow as the background setting changes. Called on every render of a
/// window; compares the setting with what runs when nothing changed.
pub(crate) fn sync(cx: &mut App) {
    let s = &SettingsStore::global(cx).read(cx).settings;
    let wanted = s.background_image.clone().map(|path| Source {
        path,
        order: s.background_order,
        interval: s.background_interval.max(MIN_INTERVAL),
    });
    if cx.try_global::<Backdrop>().map(|b| &b.source) == wanted.as_ref() {
        return;
    }
    if cx.has_global::<Backdrop>() {
        let old = cx.remove_global::<Backdrop>();
        if let Shown::Slide(image) = old.shown {
            crate::media::drop_image_later(image, cx);
        }
    }
    if let Some(source) = wanted {
        let slides = source.clone();
        let task = cx.spawn(async move |cx| slideshow(slides, cx).await);
        cx.set_global(Backdrop {
            source,
            shown: Shown::Plain,
            _task: task,
        });
    }
    cx.refresh_windows();
}

// ───────────────────────── Folder ─────────────────────────

/// A folder's pictures in turn, for as long as it is the background. Not a folder: the plain
/// picture shows, and this ends.
async fn slideshow(source: Source, cx: &mut AsyncApp) {
    let dir = source.path.clone();
    if !off_thread("backdrop-dir", move || dir.is_dir())
        .await
        .unwrap_or(false)
    {
        return;
    }
    if show(&source, Shown::Nothing, cx).is_err() {
        return;
    }
    let mut queue = Vec::new();
    let mut failures = 0;
    loop {
        if queue.is_empty() {
            let (dir, order) = (source.path.clone(), source.order);
            queue = off_thread("backdrop-list", move || slides(&dir, order))
                .await
                .unwrap_or_default();
            // Taken from the end.
            queue.reverse();
            if queue.is_empty() {
                return;
            }
        }
        let Some(file) = queue.pop() else {
            return;
        };
        let Some(image) = off_thread("backdrop-slide", move || decode(&file))
            .await
            .flatten()
        else {
            failures += 1;
            if failures >= MAX_FAILURES {
                return;
            }
            continue;
        };
        failures = 0;
        if show(&source, Shown::Slide(image), cx).is_err() {
            return;
        }
        cx.background_executor()
            .timer(Duration::from_secs(u64::from(source.interval)))
            .await;
    }
}

/// Shows `shown` if `source` is still the background; `Err` once it isn't (or the app is gone).
fn show(source: &Source, shown: Shown, cx: &mut AsyncApp) -> Result<(), ()> {
    cx.update(|cx| {
        let current = cx
            .try_global::<Backdrop>()
            .is_some_and(|b| &b.source == source);
        if !current {
            if let Shown::Slide(image) = shown {
                crate::media::drop_image_later(image, cx);
            }
            return Err(());
        }
        let old = std::mem::replace(&mut cx.global_mut::<Backdrop>().shown, shown);
        if let Shown::Slide(image) = old {
            crate::media::drop_image_later(image, cx);
        }
        cx.refresh_windows();
        Ok(())
    })
}

/// Runs `f` on a thread of its own (it may block on a slow drive); `None` if it panicked.
async fn off_thread<T: Send + 'static>(
    name: &'static str,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = flume::bounded(1);
    crate::explorer::spawn_thread(name, move || {
        let _ = tx.send(f());
    });
    rx.recv_async().await.ok()
}

/// The still pictures in `dir` (not in its subfolders, not GIFs), in `order`.
// shortcut: a local or mapped folder only (std's listing), not an SFTP or WebDAV location.
fn slides(dir: &Path, order: BackdropOrder) -> Vec<PathBuf> {
    let Ok(listing) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files = listing
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|ext| {
                let ext = ext.to_string_lossy();
                kind_for_extension(&ext) == FileKind::Image && !ext.eq_ignore_ascii_case("gif")
            })
        })
        .collect();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    in_order(files, order, seed)
}

/// `files` by name as the file list sorts them, or shuffled from `seed`.
fn in_order(mut files: Vec<PathBuf>, order: BackdropOrder, seed: u64) -> Vec<PathBuf> {
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
    files.sort_by(|a, b| {
        arke_core::sort::natural_cmp(&name(a).unwrap_or_default(), &name(b).unwrap_or_default())
    });
    if order == BackdropOrder::Random {
        // Fisher–Yates over xorshift64: the order only has to look random.
        let mut state = seed | 1;
        for i in (1..files.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            files.swap(i, (state % (i as u64 + 1)) as usize);
        }
    }
    files
}

/// One picture of the folder, decoded to [`SLIDE_PX`].
fn decode(path: &Path) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() as u64 > arke_core::filetype::MAX_THUMBNAIL_SOURCE {
        return None;
    }
    let thumb = arke_core::thumbs::decode_thumbnail(&bytes, SLIDE_PX).ok()?;
    crate::media::to_render_image(thumb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|n| PathBuf::from(format!("C:/bg/{n}")))
            .collect()
    }

    /// By name, numbers count as numbers, as the file list sorts them.
    #[test]
    fn name_order_is_the_file_lists() {
        let sorted = in_order(
            paths(&["b.png", "a10.jpg", "a2.jpg"]),
            BackdropOrder::Name,
            7,
        );
        assert_eq!(sorted, paths(&["a2.jpg", "a10.jpg", "b.png"]));
    }

    /// Shuffled: every picture once, and not always the same order.
    #[test]
    fn random_order_shows_each_picture_once() {
        let names: Vec<String> = (0..20).map(|i| format!("{i:02}.png")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let by_name = in_order(paths(&names), BackdropOrder::Name, 0);
        let a = in_order(paths(&names), BackdropOrder::Random, 1);
        let b = in_order(paths(&names), BackdropOrder::Random, 2);
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, by_name);
        assert_ne!(a, by_name);
        assert_ne!(a, b);
    }
}
