//! How an item looks beside its name: the marks every view draws of it.

/// Tests: the marks the views drew of each item, noted where each is drawn, so a view that leaves
/// one out is told from one that draws it (the window has no text or opacity to read back).
#[cfg(test)]
pub(crate) mod drawn {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    /// The marks drawn, by the item's file name.
    pub(crate) type Drawn = BTreeMap<String, BTreeSet<String>>;

    thread_local! {
        static DRAWN: RefCell<Drawn> = RefCell::default();
    }

    /// `mark` was drawn of the item named `name` (a nested row's path stands for its file).
    pub(in crate::explorer) fn mark(name: &str, mark: impl Into<String>) {
        let item = arke_core::tree::leaf(name).to_owned();
        DRAWN.with_borrow_mut(|drawn| drawn.entry(item).or_default().insert(mark.into()));
    }

    /// How the item's row or tile was drawn: in a hidden item's color, faded as cut, with a
    /// tooltip for a name cut off.
    pub(in crate::explorer) fn looks(entry: &arke_core::Entry, cut: bool, tip: bool) {
        let looks = [
            (entry.is_hidden(), "dimmed"),
            (cut, "cut"),
            (tip, "tooltip"),
        ];
        for (_, look) in looks.into_iter().filter(|(on, _)| *on) {
            mark(&entry.name, look);
        }
    }

    /// What was drawn since it was last taken.
    pub(crate) fn take() -> Drawn {
        DRAWN.take()
    }
}
