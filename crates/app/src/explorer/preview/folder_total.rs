//! The total size of the folder the preview shows: everything inside it, worked out in the
//! background for that one folder only.
//!
//! With "Calculate folder sizes" on, the walk starts when the folder's contents arrive. With it
//! off nothing is walked until asked (#991): a size the cache already has (a recent walk, an
//! earlier ask) shows at once, otherwise the size row says "Calculate", and a click starts the
//! walk. Either way it stops as soon as the preview moves to another item or goes, and the
//! details say "Calculating…" meanwhile. It is the list's own walk (`explorer/sizes.rs`): a size
//! computed there in the last few minutes is used at once, and what this finds on the way is
//! kept for the list.

use std::sync::Arc;

use super::super::AppEvent;
use super::super::sizes::{Total, TotalWalk, enabled};
use super::{PreviewBody, PreviewPane};

/// The size being worked out for the folder on screen, and the walk doing it.
#[derive(Default)]
pub(super) struct FolderTotal {
    /// The read of the folder this belongs to (`Previewer::generation` when it started).
    generation: u64,
    total: Option<Total>,
    /// Stops the walk when dropped.
    walk: Option<TotalWalk>,
}

impl PreviewPane {
    /// The folder's contents arrived: starts working out its size, or with "Calculate folder
    /// sizes" off, looks for one already known.
    pub(super) fn start_folder_total(&mut self, cx: &mut gpui::Context<Self>) {
        if enabled(cx) {
            self.walk_folder_total(cx);
            return;
        }
        let Some(preview) = self.folder_preview() else {
            return;
        };
        let generation = self.previewer.generation;
        let tx = self.events_tx.clone();
        let walk = TotalWalk::cached(
            preview.path.clone(),
            Arc::clone(&self.services.fs),
            cx,
            move |total| {
                let _ = tx.send(AppEvent::PreviewFolderTotal { generation, total });
            },
        );
        self.previewer.folder_total = FolderTotal {
            generation,
            total: Some(Total::Calculating),
            walk: Some(walk),
        };
    }

    /// "Calculate" in the size row: works out the folder's size.
    pub(super) fn ask_folder_total(&mut self, cx: &mut gpui::Context<Self>) {
        if self.folder_total() == Some(Total::Ask) {
            self.walk_folder_total(cx);
            cx.notify();
        }
    }

    fn walk_folder_total(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(preview) = self.folder_preview() else {
            return;
        };
        let generation = self.previewer.generation;
        let tx = self.events_tx.clone();
        let walk = TotalWalk::start(
            preview.path.clone(),
            Arc::clone(&self.services.fs),
            cx,
            move |bytes| {
                let total = Total::found(bytes);
                let _ = tx.send(AppEvent::PreviewFolderTotal { generation, total });
            },
        );
        // Replacing the old state stops its walk.
        self.previewer.folder_total = FolderTotal {
            generation,
            total: Some(Total::Calculating),
            walk: Some(walk),
        };
    }

    fn folder_preview(&self) -> Option<&super::Preview> {
        self.preview
            .as_ref()
            .filter(|p| matches!(p.body, PreviewBody::Folder { .. }))
    }

    /// The walk, or the look in the cache, finished.
    pub(in crate::explorer) fn handle_folder_total(
        &mut self,
        generation: u64,
        total: Total,
        cx: &mut gpui::Context<Self>,
    ) {
        let state = &mut self.previewer.folder_total;
        if generation != self.previewer.generation || state.generation != generation {
            return;
        }
        state.total = Some(total);
        state.walk = None;
        cx.notify();
    }

    /// The folder on screen's total size, once its contents are in; `None` for anything else.
    pub(super) fn folder_total(&self) -> Option<Total> {
        let state = &self.previewer.folder_total;
        if state.generation == self.previewer.generation && self.folder_preview().is_some() {
            state.total
        } else {
            None
        }
    }
}

impl super::pane::Previewer {
    /// Stops working out a folder's size, and forgets it.
    pub(super) fn stop_folder_total(&mut self) {
        self.folder_total = FolderTotal::default();
    }
}
