//! What the Details columns that show a value read from each file share (Dimensions, Length): the
//! files on screen are read on a background thread, what was read is kept, and a sort by the
//! column waits for every file of the folder to be read before it reorders the list, once.
//!
//! Only the rows on screen (and a few below them) are asked for, as thumbnails are, and only while
//! the column is shown; Details without it never reads a file. Files that can't be read, or have
//! no such value, show an empty cell. While the list is sorted by the column the whole folder is
//! read (the rows on screen first), and the list is reordered when the last file is known, so rows
//! don't jump under the pointer as values come in. Until then the folder is in name order.
//!
//! A column plugs in through [`ReadColumn`]: which files it asks for, how one is read, and the
//! event its answers come back in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use arke_core::{Entry, Fs, Gen, SortColumn};
use gpui::Context;

use super::{AppEvent, Explorer, ViewMode, spawn_thread};
use crate::prefs::Col;
use crate::shell::Shell;

/// Rows below the ones on screen that are read too, so a slow scroll finds them filled in.
const READ_AHEAD_ROWS: usize = 12;
/// Rows read before the list has been measured (no height yet).
const FIRST_SCREEN_ROWS: usize = 60;
/// Files read between two answers to the window.
const BATCH: usize = 32;

/// One file read: the item's name, the file as listed, and what was read (the column's "nothing"
/// when the file couldn't be read).
pub(super) type Found<V> = (Arc<str>, Option<SystemTime>, u64, V);

/// What a column that reads its values from the files needs to say about itself.
pub(super) trait ReadColumn: 'static {
    /// What is read from one file; `Default` is "nothing" (an empty cell, last in a sort).
    type Value: Copy + Default + Send + 'static;
    /// The Details column.
    const COL: Col;
    /// The sort the column's header picks.
    const SORT: SortColumn;
    /// The reader thread's name.
    const THREAD: &'static str;

    /// Whether `entry` is a file this column has something to read from, so it is worth asking.
    fn wanted(entry: &Entry) -> bool;

    /// Reads `entry` of `dir`. Background thread.
    fn read(fs: &dyn Fs, shell: &dyn Shell, dir: &Path, entry: &Entry) -> Self::Value;

    /// The event that brings `found` back to the window.
    fn event(token: u64, found: Vec<Found<Self::Value>>) -> AppEvent;

    /// Where the pane keeps what the column has read.
    fn state(explorer: &Explorer) -> &Reads<Self::Value>;

    /// [`Self::state`], to change.
    fn state_mut(explorer: &mut Explorer) -> &mut Reads<Self::Value>;
}

/// A value as read, with the file as it was listed then.
#[derive(Clone, Copy, Debug)]
struct Known<V> {
    value: V,
    modified: Option<SystemTime>,
    bytes: u64,
}

impl<V> Known<V> {
    /// Still the file `entry` lists.
    fn fits(&self, entry: &Entry) -> bool {
        self.modified == entry.modified && self.bytes == entry.size
    }
}

/// What one column knows of the current folder's files.
#[derive(Default)]
pub(super) struct Reads<V> {
    dir: Option<PathBuf>,
    /// Tells this folder's reads from an earlier folder's.
    token: u64,
    /// Set to stop the reads running now.
    cancel: Arc<AtomicBool>,
    known: HashMap<Arc<str>, Known<V>>,
    /// Asked for, not answered yet.
    pending: HashSet<Arc<str>>,
    /// Goes up whenever something was learned.
    revision: u64,
    /// The listing (generation, version) the whole folder was last looked through for a sort: every
    /// file in it is known or asked for, so it needn't be looked through again.
    scanned: Option<(Gen, u64)>,
    /// The listing whose every readable file is known, which a sort by the column waits for.
    settled: Option<(Gen, u64)>,
    /// Files asked for since the start (tests check that a hidden column asks for none).
    asked_for: usize,
}

impl<V: Copy> Reads<V> {
    /// Another folder: forget everything and stop reading.
    fn reset(&mut self, dir: PathBuf) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self.dir = Some(dir);
        self.token += 1;
        self.known.clear();
        self.pending.clear();
        self.scanned = None;
        self.settled = None;
        self.revision += 1;
    }

    /// Nothing wants the values now (column hidden, sort changed): stop reading what was asked
    /// for. What is known stays.
    fn stop(&mut self) {
        if !self.pending.is_empty() {
            self.cancel.store(true, Ordering::Relaxed);
            self.pending.clear();
        }
        self.scanned = None;
        self.settled = None;
    }

    /// The flag the next reads watch: fresh once the last one was used to stop them.
    fn live_cancel(&mut self) -> Arc<AtomicBool> {
        if self.cancel.load(Ordering::Relaxed) {
            self.cancel = Arc::default();
        }
        Arc::clone(&self.cancel)
    }

    /// What was read of `entry`, if it is still the file that was read.
    pub(super) fn of(&self, entry: &Entry) -> Option<V> {
        self.known
            .get(&entry.name)
            .filter(|k| k.fits(entry))
            .map(|k| k.value)
    }

    /// Whether `entry` is neither known nor asked for already.
    fn unknown(&self, entry: &Entry) -> bool {
        self.of(entry).is_none() && !self.pending.contains(&entry.name)
    }

    /// Every value known, by name, for a sort by the column.
    pub(super) fn values(&self) -> impl Iterator<Item = (&Arc<str>, V)> {
        self.known.iter().map(|(name, k)| (name, k.value))
    }

    /// The values' version a sort by the column can use for the listing (`generation`, `version`):
    /// `None` while some file is still to be read.
    pub(super) fn sort_revision(&self, generation: Gen, version: u64) -> Option<u64> {
        (self.settled == Some((generation, version))).then_some(self.revision)
    }

    /// The list was put in order by the values: the same files, in a new version of the listing,
    /// are still all known.
    pub(super) fn ordered(&mut self, generation: Gen, version: u64) {
        if self.settled.is_some() {
            self.settled = Some((generation, version));
            self.scanned = Some((generation, version));
        }
    }

    /// Tests: files asked for since the folder was opened.
    #[cfg(test)]
    pub(super) const fn asked(&self) -> usize {
        self.asked_for
    }
}

/// Asks for `entry` in `batch` if the column wants it and it is not known or asked for.
fn ask<C: ReadColumn>(state: &mut Reads<C::Value>, batch: &mut Vec<Entry>, entry: &Entry) {
    if C::wanted(entry) && state.unknown(entry) {
        state.pending.insert(Arc::clone(&entry.name));
        batch.push(entry.clone());
    }
}

impl Explorer {
    /// Before each render: while the column is shown (Details) or the list is sorted by it, read
    /// the files on screen, or the whole folder for the sort, on a background thread.
    pub(super) fn sync_reads<C: ReadColumn>(&mut self, cx: &mut Context<Self>) {
        let sorting = self.sort.uses(C::SORT);
        let shown = self.col_shown(C::COL) && self.view_mode == ViewMode::Details;
        if self.search.mode || !(sorting || shown) {
            C::state_mut(self).stop();
            return;
        }
        let Some(model) = &self.model else { return };
        let (dir, listing) = (model.path.clone(), (model.generation, model.version));
        let all = Arc::clone(&model.entries);
        if C::state(self).dir.as_deref() != Some(dir.as_path()) {
            C::state_mut(self).reset(dir.clone());
        }
        // Network and remote folders are left alone, as their thumbnails are: it would read every
        // file from the server.
        if !self.media_ok(&dir, cx) {
            C::state_mut(self).stop();
            return;
        }
        let mut batch: Vec<Entry> = Vec::new();
        // The rows on screen first (and a little below them).
        if shown && let Some(view) = self.view() {
            let rows = self.rows_on_screen(&self.scroll);
            let rows = if rows.is_empty() {
                0..FIRST_SCREEN_ROWS
            } else {
                rows.start..rows.end + READ_AHEAD_ROWS
            };
            let items: Vec<usize> = rows.filter_map(|row| self.item_at_row(row)).collect();
            let state = C::state_mut(self);
            for entry in items.into_iter().filter_map(|ix| view.get(ix)) {
                ask::<C>(state, &mut batch, entry);
            }
        }
        let mut now_settled = None;
        if sorting {
            let state = C::state_mut(self);
            if state.scanned != Some(listing) {
                for entry in all.iter() {
                    ask::<C>(state, &mut batch, entry);
                }
                // Looked through: every file is known or asked for now.
                state.scanned = Some(listing);
            }
            if state.pending.is_empty() {
                now_settled = Some(listing);
            }
        }
        let state = C::state_mut(self);
        let was_settled = state.settled;
        state.settled = now_settled;
        let started = (!batch.is_empty()).then(|| {
            state.asked_for += batch.len();
            (state.live_cancel(), state.token)
        });
        if let Some((cancel, token)) = started {
            let fs = Arc::clone(&self.services.fs);
            let shell = Arc::clone(&self.services.shell);
            let tx = self.events_tx.clone();
            spawn_thread(C::THREAD, move || {
                read_all::<C>(
                    &batch,
                    &dir,
                    fs.as_ref(),
                    shell.as_ref(),
                    &cancel,
                    |found| tx.send(C::event(token, found)).is_ok(),
                );
            });
        }
        if was_settled != now_settled && sorting {
            // Every value is known (or the listing changed): order the list by them.
            self.ensure_sorted(cx);
        }
    }

    /// Values a reader found.
    pub(super) fn reads_arrived<C: ReadColumn>(
        &mut self,
        token: u64,
        found: Vec<Found<C::Value>>,
        cx: &mut Context<Self>,
    ) {
        let state = C::state_mut(self);
        if state.token != token {
            return;
        }
        for (name, modified, bytes, value) in found {
            state.pending.remove(&name);
            state.known.insert(
                name,
                Known {
                    value,
                    modified,
                    bytes,
                },
            );
        }
        state.revision += 1;
        // The next frame fills the cells in, and settles a sort that was waiting for the last one.
        cx.notify();
    }
}

/// Reads `items` of `dir` in order, until done or `cancel`; `send` gets each batch and says
/// whether anyone still listens. Background thread.
fn read_all<C: ReadColumn>(
    items: &[Entry],
    dir: &Path,
    fs: &dyn Fs,
    shell: &dyn Shell,
    cancel: &AtomicBool,
    mut send: impl FnMut(Vec<Found<C::Value>>) -> bool,
) {
    for chunk in items.chunks(BATCH) {
        let mut found: Vec<Found<C::Value>> = Vec::with_capacity(chunk.len());
        for entry in chunk {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            found.push((
                Arc::clone(&entry.name),
                entry.modified,
                entry.size,
                C::read(fs, shell, dir, entry),
            ));
        }
        if !send(found) {
            return;
        }
    }
}
