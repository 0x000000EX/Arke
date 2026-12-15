//! The Details view's Length column (#1497): how long a video or audio file plays ("3:07",
//! "1:02:45"), as File Explorer's Length column shows it. Off by default.
//!
//! The length comes from the same reader the preview's details use (the system's property system on
//! Windows, in the thumbnail host process; `ffprobe` on Linux) and its cache, so a file looked at
//! in the preview or read here once is not read again until it changes. Nothing is decoded. An
//! online-only cloud file is never asked (reading it would download it), nor is anything on a
//! server or a phone, as for the Dimensions column. Reading in the background, for the rows on
//! screen and for a sort by the column, is shared with it (`explorer/reads.rs`). Files without a
//! length, and files that can't be read, show an empty cell and come last in a sort, whichever way
//! it runs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use arke_core::{Entry, Fs, SortColumn};
use gpui::{Context, SharedString};

use super::reads::{Found, ReadColumn, Reads};
use super::{AppEvent, Explorer};
use crate::prefs::Col;
use crate::shell::Shell;

/// The Length column as a [`ReadColumn`]. Its value is the length in milliseconds, 0 when none.
pub(super) struct Length;

impl ReadColumn for Length {
    type Value = u64;
    const COL: Col = Col::Length;
    const SORT: SortColumn = SortColumn::Length;
    const THREAD: &'static str = "media-lengths";

    fn wanted(entry: &Entry) -> bool {
        arke_core::filetype::can_read_media_length(entry)
    }

    fn read(_: &dyn Fs, shell: &dyn Shell, dir: &Path, entry: &Entry) -> u64 {
        let path = dir.join(&*entry.name);
        super::preview::media_details_of(shell, &path, entry)
            .and_then(|details| details.duration_ms)
            .unwrap_or(0)
    }

    fn event(token: u64, found: Vec<Found<u64>>) -> AppEvent {
        AppEvent::Length { token, found }
    }

    fn state(explorer: &Explorer) -> &Reads<u64> {
        &explorer.lengths
    }

    fn state_mut(explorer: &mut Explorer) -> &mut Reads<u64> {
        &mut explorer.lengths
    }
}

impl Reads<u64> {
    /// The lengths known, in milliseconds by name, for a sort by Length. A file with none is left
    /// out: the sort puts it last.
    pub(super) fn millis(&self) -> HashMap<Arc<str>, u64> {
        self.values()
            .filter(|(_, ms)| *ms > 0)
            .map(|(name, ms)| (Arc::clone(name), ms))
            .collect()
    }
}

impl Explorer {
    /// The column's text for `entry`: its length once read; empty for anything else.
    pub(super) fn length_text(&self, entry: &Entry) -> SharedString {
        self.lengths
            .of(entry)
            .filter(|&ms| ms > 0)
            .map_or_else(
                || SharedString::from(""),
                |ms| arke_core::media_info::format_duration(ms).into(),
            )
    }

    /// Before each render: read the lengths the column or a sort by it needs (`reads.rs`).
    pub(super) fn sync_lengths(&mut self, cx: &mut Context<Self>) {
        self.sync_reads::<Length>(cx);
    }

    /// Lengths a reader found.
    pub(super) fn lengths_arrived(
        &mut self,
        token: u64,
        found: Vec<Found<u64>>,
        cx: &mut Context<Self>,
    ) {
        self.reads_arrived::<Length>(token, found, cx);
    }

    /// Tests: files asked for their length since the folder was opened.
    #[cfg(test)]
    pub(crate) fn length_reads_for_test(&self) -> usize {
        self.lengths.asked()
    }
}
