//! The Details view's Dimensions column (#151): a picture's width and height ("4000 × 3000"),
//! as File Explorer's column shows them. Off by default.
//!
//! The sizes come from the picture headers, read with the photo wall's reader and cache
//! ([`arke_core::photo_meta::load`]): a few small reads whatever the file's size, nothing is
//! decoded, and a picture read once (or seen by the wall) is not read again until it changes.
//! Reading in the background, for the rows on screen and for a sort by the column, is shared with
//! the Length column (`explorer/reads.rs`). Non-pictures show an empty cell, as do pictures that
//! can't be read.
//!
//! Pictures count by pixels (width times height) in a sort; everything else counts as 0.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use arke_core::{Entry, Fs, SortColumn};
use gpui::{Context, SharedString};

use super::reads::{Found, ReadColumn, Reads};
use super::{AppEvent, Explorer};
use crate::prefs::Col;
use crate::shell::Shell;

/// The Dimensions column as a [`ReadColumn`].
pub(super) struct Dimensions;

impl ReadColumn for Dimensions {
    type Value = (u32, u32);
    const COL: Col = Col::Dimensions;
    const SORT: SortColumn = SortColumn::Dimensions;
    const THREAD: &'static str = "dimension-headers";

    fn wanted(entry: &Entry) -> bool {
        arke_core::filetype::can_read_photo_header(entry)
    }

    fn read(fs: &dyn Fs, _: &dyn Shell, dir: &Path, entry: &Entry) -> (u32, u32) {
        let cache = crate::media::thumb_cache();
        let path = dir.join(&*entry.name);
        let meta = arke_core::photo_meta::load(cache, fs, &path, entry.modified, entry.size);
        (meta.width, meta.height)
    }

    fn event(token: u64, found: Vec<Found<(u32, u32)>>) -> AppEvent {
        AppEvent::Dimensions { token, found }
    }

    fn state(explorer: &Explorer) -> &Reads<(u32, u32)> {
        &explorer.dimensions
    }

    fn state_mut(explorer: &mut Explorer) -> &mut Reads<(u32, u32)> {
        &mut explorer.dimensions
    }
}

impl Reads<(u32, u32)> {
    /// Pixel counts of the pictures known, by name, for a sort by Dimensions.
    pub(super) fn pixel_counts(&self) -> HashMap<Arc<str>, u64> {
        self.values()
            .map(|(name, (width, height))| {
                (Arc::clone(name), u64::from(width) * u64::from(height))
            })
            .collect()
    }
}

/// "4000 × 3000".
fn dimensions_text((width, height): (u32, u32)) -> SharedString {
    format!("{width} \u{d7} {height}").into()
}

impl Explorer {
    /// The column's text for `entry`: its width and height once read; empty for anything else.
    pub(super) fn dimensions_text(&self, entry: &Entry) -> SharedString {
        self.dimensions
            .of(entry)
            .filter(|&(w, h)| w > 0 && h > 0)
            .map_or_else(|| SharedString::from(""), dimensions_text)
    }

    /// Before each render: read the sizes the column or a sort by it needs (`reads.rs`).
    pub(super) fn sync_dimensions(&mut self, cx: &mut Context<Self>) {
        self.sync_reads::<Dimensions>(cx);
    }

    /// Sizes a reader found.
    pub(super) fn dimensions_arrived(
        &mut self,
        token: u64,
        found: Vec<Found<(u32, u32)>>,
        cx: &mut Context<Self>,
    ) {
        self.reads_arrived::<Dimensions>(token, found, cx);
    }

    /// Tests: headers asked for since the folder was opened.
    #[cfg(test)]
    pub(crate) fn dimension_reads_for_test(&self) -> usize {
        self.dimensions.asked()
    }
}
