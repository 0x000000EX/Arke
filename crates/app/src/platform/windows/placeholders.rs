//! Drops of a program's placeholder folders (#699, #1373, #1615).

#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::path::PathBuf;

/// Copies of placeholders: what was copied, and into which folder.
#[cfg(test)]
type Copies = Vec<(Vec<PathBuf>, PathBuf)>;

#[cfg(test)]
thread_local! {
    /// Tests: the copies of placeholders asked for on this thread, while they are recorded instead
    /// of made.
    static RECORDED: RefCell<Option<Copies>> = const { RefCell::new(None) };
}

/// Tests: the copies of placeholders asked for on this thread are recorded instead of made, from
/// now on.
#[cfg(test)]
pub(crate) fn record_placeholder_copies() {
    RECORDED.with(|recorded| *recorded.borrow_mut() = Some(Vec::new()));
}

/// Tests: the copies of placeholders recorded on this thread since the last call.
#[cfg(test)]
pub(crate) fn take_placeholder_copies() -> Copies {
    RECORDED.with(|recorded| {
        recorded
            .borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}
