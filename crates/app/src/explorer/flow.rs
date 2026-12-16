//! The List view (#364), as File Explorer's List: each item a small icon and its name, running
//! down a column and on into the next, the columns side by side and the list scrolling sideways
//! (the mouse wheel too). Its geometry lives here, free of GPUI state so it can be unit tested;
//! `view/flow.rs` draws it.
//!
//! - **Columns:** as many rows as the list's height holds; each column as wide as its own longest
//!   name needs, as Explorer sizes its List columns (#1736), between [`min_cell()`] and the list's
//!   width ([`max_cell()`]). Longer names are cut off and show whole in a tooltip. Of a column only
//!   its longest names (by length, [`longest`]) are measured, and only the columns from the first
//!   to those in view are worked out ([`Widths`]): a folder of 100,000 items costs a scan of the
//!   lengths in those columns and a few text measurements each, kept per name while the folder's
//!   list changes.
//! - **Drawing:** only the columns in view (and one on each side) are laid out; blank spacers
//!   stand in for the others, so the list's width and its scrollbar are right.
//! - **Keys:** Up and Down go to the previous and next item (on into the next column), Left and
//!   Right to the item beside in the column before or after, Page Up and Page Down a screen of
//!   columns, as in Explorer.
//! - **Marquee:** the box selects the items whose cells it reaches into ([`Flow::hits`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use arke_core::Entry;
use gpui::{Bounds, Context, Pixels, ScrollStrategy, SharedString, Size, Window};

use super::groups::ListOf;
use super::{Explorer, Step, ViewList, ViewMode};

/// The narrowest cell an item takes (icon, a short name and the row's padding).
pub(super) fn min_cell() -> Pixels {
    crate::theme::scaled_px(140.)
}

/// The widest a column gets: the list's width (`view_w`) less the blank before the first column
/// (`left`) and the gap after it, so a column always fits in view whole. A longer name is cut off,
/// and its tooltip has it whole.
pub(super) fn max_cell(view_w: Pixels, left: Pixels, gap: Pixels) -> Pixels {
    (view_w - left - gap).max(min_cell())
}

/// Blank between two columns, so the highlights of items side by side don't touch.
pub(super) fn column_gap() -> Pixels {
    crate::theme::s_8()
}

/// How many of a column's longest names are measured for its width: names of the same length can
/// differ in width (wide letters), so a few of them, not only the longest.
pub(super) const MEASURED: usize = 4;

/// Items in a column of an area `height` high, rows `row_h` high: as many as fit between the
/// margins, at least one.
pub(crate) fn rows_in(height: Pixels, row_h: Pixels, margins: Margins) -> usize {
    let room = height - margins.top - margins.bottom;
    if row_h > Pixels::ZERO && room > Pixels::ZERO {
        ((room / row_h).floor() as usize).max(1)
    } else {
        1
    }
}

/// A column's cell for its `items`: what the widest of their longest names (`measure`) needs
/// besides `chrome`, between `min` and `cap`; and whether a name is wider and cut off.
pub(crate) fn column_cell(
    items: &[Entry],
    chrome: Pixels,
    (min, cap): (Pixels, Pixels),
    measure: impl FnMut(&Entry) -> Pixels,
) -> (Pixels, bool) {
    let widest = longest(items, MEASURED)
        .into_iter()
        .filter_map(|ix| items.get(ix))
        .map(measure)
        .max()
        .unwrap_or(Pixels::ZERO);
    let wanted = chrome + widest;
    let cap = cap.max(min);
    (wanted.max(min).min(cap), wanted > cap)
}

/// The columns' cells, worked out from the first as far as the list has been shown (#1736): each
/// column as wide as its own longest name. The columns past them count as `rest` wide each, the
/// mean of those worked out, only for how wide the whole list is (its scrollbar): a column is
/// worked out before it is drawn, so nothing on screen moves when it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Widths {
    /// Each column's cell, from the first.
    cells: Vec<Pixels>,
    /// Where each of them ends, the gap after it included, from the first column's start.
    ends: Vec<Pixels>,
    /// Whether a name in each of them is cut off.
    capped: Vec<bool>,
    /// The cell of a column not worked out yet.
    rest: Pixels,
    /// Blank between two columns.
    gap: Pixels,
}

impl Widths {
    /// None worked out yet: every column `cell` wide, `gap` between them.
    pub(crate) fn new(cell: Pixels, gap: Pixels) -> Self {
        Self {
            cells: Vec::new(),
            ends: Vec::new(),
            capped: Vec::new(),
            rest: cell,
            gap,
        }
    }

    /// Columns worked out.
    pub(crate) fn known(&self) -> usize {
        self.cells.len()
    }

    /// Where the columns worked out end.
    fn known_end(&self) -> Pixels {
        self.ends.last().copied().unwrap_or(Pixels::ZERO)
    }

    /// Adds the next column, `cell` wide (`capped`: a name in it is cut off).
    pub(crate) fn push(&mut self, (cell, capped): (Pixels, bool)) {
        let end = self.known_end() + cell + self.gap;
        self.cells.push(cell);
        self.ends.push(end);
        self.capped.push(capped);
        self.rest = end / self.cells.len() as f32 - self.gap;
    }

    fn cell(&self, col: usize) -> Pixels {
        self.cells.get(col).copied().unwrap_or(self.rest)
    }

    /// Where column `col` starts, from the first column's start.
    fn start(&self, col: usize) -> Pixels {
        let Some(before) = col.checked_sub(1) else {
            return Pixels::ZERO;
        };
        match self.ends.get(before) {
            Some(&end) => end,
            None => self.known_end() + (self.rest + self.gap) * (col - self.known()) as f32,
        }
    }

    /// The column `x` (from the first column's start) is in, the gap after its cell included; the
    /// first before it.
    fn column_at(&self, x: Pixels) -> usize {
        let end = self.known_end();
        if x < end {
            return self.ends.partition_point(|&e| e <= x);
        }
        let pitch = self.rest + self.gap;
        let past = if pitch > Pixels::ZERO {
            ((x - end) / pitch).floor().max(0.) as usize
        } else {
            0
        };
        self.known() + past
    }
}

/// The List view's geometry for one list, from the size of the area that scrolls.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Flow {
    /// Items in a column, at least one.
    pub(crate) rows: usize,
    /// A row's height.
    pub(crate) row_h: Pixels,
    /// Blank before the first column.
    pub(crate) left: Pixels,
    /// Blank above the first row.
    pub(crate) top: Pixels,
    /// Blank after the last column, to right-click or drop into the folder past its last item.
    pub(crate) tail: Pixels,
    /// The size of the area that scrolls, as laid out.
    pub(crate) view: Size<Pixels>,
    /// The columns' cells.
    widths: Rc<Widths>,
}

/// The blank around the columns: before the first (`left`), above the rows (`top`), under them
/// (`bottom`, where the sideways scrollbar runs) and after the last column (`tail`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Margins {
    pub(crate) left: Pixels,
    pub(crate) top: Pixels,
    pub(crate) bottom: Pixels,
    pub(crate) tail: Pixels,
}

impl Flow {
    /// The geometry for an area of `view`, rows `row_h` high, the columns as `widths` has them.
    pub(crate) fn new(
        view: Size<Pixels>,
        row_h: Pixels,
        widths: Rc<Widths>,
        margins: Margins,
    ) -> Self {
        Self {
            rows: rows_in(view.height, row_h, margins),
            row_h,
            left: margins.left,
            top: margins.top,
            tail: margins.tail,
            view,
            widths,
        }
    }

    /// Columns `len` items take.
    pub(crate) const fn columns(&self, len: usize) -> usize {
        len.div_ceil(self.rows)
    }

    /// The column item `ix` is in.
    pub(crate) const fn column_of(&self, ix: usize) -> usize {
        ix / self.rows
    }

    /// Column `col`'s cell (its rows, highlight included).
    pub(crate) fn cell(&self, col: usize) -> Pixels {
        self.widths.cell(col)
    }

    /// From column `col`'s start to the next one's: its cell and the gap after it.
    pub(crate) fn pitch(&self, col: usize) -> Pixels {
        self.widths.cell(col) + self.widths.gap
    }

    /// Whether a name in column `col` is cut off.
    pub(crate) fn capped(&self, col: usize) -> bool {
        self.widths.capped.get(col).copied().unwrap_or(false)
    }

    /// Where column `col` starts, from the start of the list.
    pub(crate) fn column_left(&self, col: usize) -> Pixels {
        self.left + self.widths.start(col)
    }

    /// The column `x` (list coordinates, unscrolled) is in, the gap after its cell included; the
    /// first before it.
    fn column_at(&self, x: Pixels) -> usize {
        self.widths.column_at(x - self.left)
    }

    /// The width of everything that scrolls for `len` items: the margins and every column.
    pub(crate) fn content_w(&self, len: usize) -> Pixels {
        self.column_left(self.columns(len)) + self.tail
    }

    /// How far the list scrolls sideways at most.
    pub(crate) fn max_scroll(&self, len: usize) -> Pixels {
        (self.content_w(len) - self.view.width).max(Pixels::ZERO)
    }

    /// The columns to lay out when the list is scrolled `scroll` to the right: those in view, and
    /// one more on each side so a column coming in is there already.
    pub(crate) fn shown(&self, scroll: Pixels, len: usize) -> Range<usize> {
        let columns = self.columns(len);
        if columns == 0 {
            return 0..0;
        }
        let first = self.column_at(scroll);
        let last = self.column_at(scroll + self.view.width);
        first.saturating_sub(1).min(columns)..(last + 2).min(columns)
    }

    /// Whole columns in a screen from column `col` on (`ahead`) or back to it, at least one: how
    /// far Page Down and Page Up go.
    fn page_from(&self, col: usize, ahead: bool) -> usize {
        let room = self.view.width - self.left;
        let mut used = Pixels::ZERO;
        let mut whole = 0;
        loop {
            let at = if ahead {
                Some(col + whole)
            } else {
                col.checked_sub(whole)
            };
            let Some(at) = at else {
                break;
            };
            let pitch = self.pitch(at);
            if pitch <= Pixels::ZERO || used + pitch > room {
                break;
            }
            used += pitch;
            whole += 1;
        }
        whole.max(1)
    }

    /// Where the list scrolls to (from `scroll`) to show item `ix` of `len` as `strategy` says.
    pub(crate) fn scroll_to(
        &self,
        ix: usize,
        strategy: ScrollStrategy,
        scroll: Pixels,
        len: usize,
    ) -> Pixels {
        let col = self.column_of(ix);
        let start = self.column_left(col);
        let pitch = self.pitch(col);
        // The last column brings the blank after it along, as File Explorer's End goes to the
        // very end: there is room to right-click or drop past the last item.
        let end = if col + 1 >= self.columns(len) {
            start + pitch + self.tail
        } else {
            start + pitch
        };
        let width = self.view.width;
        // The column first, with the blank before the first column kept; or last.
        let (first, last) = (start - self.left, end - width);
        let to = match strategy {
            ScrollStrategy::Top => first,
            ScrollStrategy::Bottom => last,
            ScrollStrategy::Center => start + pitch / 2. - width / 2.,
            // Only as far as it takes to bring the column in.
            ScrollStrategy::Nearest => {
                if first < scroll {
                    first
                } else if last > scroll {
                    last
                } else {
                    scroll
                }
            }
        };
        to.clamp(Pixels::ZERO, self.max_scroll(len))
    }

    /// Left: the item beside `ix` in the column before; none from the first column.
    pub(crate) fn left_of(&self, ix: usize) -> usize {
        ix.checked_sub(self.rows).unwrap_or(ix)
    }

    /// Right: the item beside `ix` in the next column; the last item when that column is shorter
    /// and ends above it; none from the last column.
    pub(crate) fn right_of(&self, ix: usize, len: usize) -> usize {
        let Some(last) = len.checked_sub(1) else {
            return 0;
        };
        let to = ix + self.rows;
        if to < len {
            to
        } else if self.column_of(ix) < self.column_of(last) {
            last
        } else {
            ix.min(last)
        }
    }

    /// Page Up: a screen of columns back, in the same row; the first column's from nearer.
    pub(crate) fn page_back(&self, ix: usize) -> usize {
        let jump = self.rows * self.page_from(self.column_of(ix), false);
        ix.checked_sub(jump).unwrap_or(ix % self.rows)
    }

    /// Page Down: a screen of columns on, in the same row; the last column's from nearer, or the
    /// last item when that column ends above the row.
    pub(crate) fn page_ahead(&self, ix: usize, len: usize) -> usize {
        let Some(last) = len.checked_sub(1) else {
            return 0;
        };
        let to = ix + self.rows * self.page_from(self.column_of(ix), true);
        if to < len {
            return to;
        }
        let same_row = self.column_of(last) * self.rows + ix % self.rows;
        if same_row <= last && same_row >= ix {
            same_row
        } else {
            last
        }
    }

    /// The items of `len` whose cells the box `area` (list coordinates, unscrolled) reaches into,
    /// column by column.
    pub(crate) fn hits(&self, area: Bounds<Pixels>, len: usize) -> Vec<usize> {
        let columns = self.columns(len);
        if columns == 0 || self.row_h <= Pixels::ZERO || area.right() < self.left {
            return Vec::new();
        }
        // A column is reached when the box starts before its cell ends and ends after it starts:
        // the gap after a cell is no item's.
        let mut first_col = self.column_at(area.left());
        if area.left() >= self.column_left(first_col) + self.cell(first_col) {
            first_col += 1;
        }
        let last_col = self.column_at(area.right()).min(columns - 1);
        let first_row = ((area.top() - self.top) / self.row_h).floor();
        let last_row = ((area.bottom() - self.top) / self.row_h)
            .floor()
            .min((self.rows - 1) as f32);
        if last_col < first_col || last_row < first_row.max(0.) {
            return Vec::new();
        }
        let rows = first_row.max(0.) as usize..=last_row as usize;
        let mut hits = Vec::new();
        for col in first_col..=last_col {
            for row in rows.clone() {
                let ix = col * self.rows + row;
                if ix < len {
                    hits.push(ix);
                }
            }
        }
        hits
    }

    /// Where `x` (list coordinates, unscrolled) falls inside an item's cell, from the cell's left
    /// edge; `None` before the first column and in the gaps between them.
    pub(crate) fn in_cell(&self, x: Pixels) -> Option<Pixels> {
        if x < self.left {
            return None;
        }
        let col = self.column_at(x);
        let inside = x - self.column_left(col);
        (inside < self.cell(col)).then_some(inside)
    }
}

/// The indices of up to `n` of the longest names in `entries` (by their length in bytes, which
/// counts the wide letters of Chinese, Japanese and Korean more than Latin ones, as they are
/// drawn). One pass, nothing allocated but the `n` kept.
pub(crate) fn longest(entries: &[Entry], n: usize) -> Vec<usize> {
    let mut kept: Vec<(usize, usize)> = Vec::with_capacity(n + 1);
    for (ix, entry) in entries.iter().enumerate() {
        let len = entry.name.len();
        if kept.len() == n && kept.last().is_some_and(|&(shortest, _)| len <= shortest) {
            continue;
        }
        let at = kept.partition_point(|&(other, _)| other >= len);
        kept.insert(at, (len, ix));
        kept.truncate(n);
    }
    kept.into_iter().map(|(_, ix)| ix).collect()
}

/// What the columns' widths are worked out for, besides the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WidthKey {
    /// Names with or without their extensions.
    pub(super) extensions: bool,
    /// The names' text size.
    pub(super) text: Pixels,
    /// Items in a column.
    pub(super) rows: usize,
    /// What a row takes besides its name: its padding, the check box and the icon.
    pub(super) chrome: Pixels,
    /// The widest a column gets ([`max_cell()`]).
    pub(super) cap: Pixels,
    /// Blank between two columns.
    pub(super) gap: Pixels,
}

/// How far the columns' widths are worked out: up to the column `x` is in (from the first
/// column's start) and the one after it, and at least up to `column`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reach {
    pub(super) x: Pixels,
    pub(super) column: Option<usize>,
}

/// The columns' widths worked out for a list.
struct ColumnWidths {
    list: ListOf,
    key: WidthKey,
    widths: Rc<Widths>,
}

/// The names measured, kept for the list after: a list that changed (an item added or renamed, a
/// localized name come in) measures only its new names again. Those the list before had and this
/// one didn't look up go with the next list, so they don't pile up from folder to folder.
#[derive(Default)]
struct NameWidths {
    /// The text size they were measured at.
    text: Option<Pixels>,
    now: HashMap<SharedString, Pixels>,
    before: HashMap<SharedString, Pixels>,
}

impl NameWidths {
    /// A list to work the widths out for, its names at `text`.
    fn next_list(&mut self, text: Pixels) {
        if self.text == Some(text) {
            self.before = std::mem::take(&mut self.now);
        } else {
            self.text = Some(text);
            self.now.clear();
            self.before.clear();
        }
    }

    /// `name`'s width, measured (`measure`) only if it wasn't already.
    fn width(&mut self, name: &SharedString, measure: impl FnOnce() -> Pixels) -> Pixels {
        if let Some(&width) = self.now.get(name) {
            return width;
        }
        let width = self.before.remove(name).unwrap_or_else(measure);
        self.now.insert(name.clone(), width);
        width
    }
}

/// The List view's state across frames, kept in the pane.
#[derive(Default)]
pub(crate) struct FlowState {
    /// The geometry as last laid out: the keys and the marquee read it.
    laid: RefCell<Option<Flow>>,
    /// An item to scroll to on the next layout, and how (the scroll needs the geometry, which a
    /// view just switched to has yet to work out).
    pub(super) reveal: Rc<Cell<Option<(usize, ScrollStrategy)>>>,
    /// The size the area that scrolls had when last drawn; `None` before it was.
    pub(super) seen: Rc<Cell<Option<Size<Pixels>>>>,
    /// The columns' widths of the list shown.
    widths: RefCell<Option<ColumnWidths>>,
    /// The names measured for them.
    names: RefCell<NameWidths>,
}

impl FlowState {
    /// The geometry as last laid out.
    pub(super) fn laid(&self) -> Option<Flow> {
        self.laid.borrow().clone()
    }

    pub(super) fn set_laid(&self, flow: Flow) {
        *self.laid.borrow_mut() = Some(flow);
    }

    /// The columns' widths for `list` with `key`, worked out as far as `reach` says, a column's
    /// names measured with `measure`; started over when the list or the key changed. Columns
    /// worked out stay so while the list is shown: scrolling back costs nothing.
    pub(super) fn widths(
        &self,
        list: &Arc<Vec<Entry>>,
        key: WidthKey,
        reach: Reach,
        mut measure: impl FnMut(&Entry) -> Pixels,
    ) -> Rc<Widths> {
        let mut slot = self.widths.borrow_mut();
        if !slot
            .as_ref()
            .is_some_and(|kept| kept.key == key && kept.list.is(list))
        {
            self.names.borrow_mut().next_list(key.text);
            *slot = Some(ColumnWidths {
                list: ListOf::new(list),
                key,
                widths: Rc::new(Widths::new(min_cell(), key.gap)),
            });
        }
        let Some(kept) = slot.as_mut() else {
            return Rc::new(Widths::new(min_cell(), key.gap));
        };
        let rows = key.rows.max(1);
        let columns = list.len().div_ceil(rows);
        // `known` columns worked out, `x` in column `at`.
        let wanted = |known: usize, at: usize| {
            known < columns
                && (reach.column.is_some_and(|column| known <= column) || known <= at + 1)
        };
        if wanted(kept.widths.known(), kept.widths.column_at(reach.x)) {
            // Copied once if the geometry last laid out still holds them.
            let widths = Rc::make_mut(&mut kept.widths);
            while wanted(widths.known(), widths.column_at(reach.x)) {
                let start = widths.known() * rows;
                let items = list
                    .get(start..(start + rows).min(list.len()))
                    .unwrap_or_default();
                let cell = column_cell(items, key.chrome, (min_cell(), key.cap), &mut measure);
                widths.push(cell);
            }
        }
        Rc::clone(&kept.widths)
    }

    /// How wide `name` is drawn, measured (`measure`) once while the folder's list changes.
    pub(super) fn name_width(
        &self,
        name: &SharedString,
        measure: impl FnOnce() -> Pixels,
    ) -> Pixels {
        self.names.borrow_mut().width(name, measure)
    }
}

impl Explorer {
    /// The List view is showing the folder (not search results).
    pub(crate) fn flow_active(&self) -> bool {
        self.view_mode == ViewMode::List && !self.search.mode
    }

    pub(super) fn view_list(&mut self, _: &ViewList, _: &mut Window, cx: &mut Context<Self>) {
        self.pick_view_mode(ViewMode::List, cx);
    }

    /// Scrolls to item `ix` once the List view is laid out (on the next frame).
    pub(super) fn flow_reveal(&self, ix: usize, strategy: ScrollStrategy) {
        self.list_flow.reveal.set(Some((ix, strategy)));
    }

    /// Where Left, Right, Page Up and Page Down go in the List view; `None` for the other keys,
    /// which move through the list's order as in Details, and before the view was laid out.
    pub(super) fn flow_target(&self, step: Step) -> Option<usize> {
        let flow = self.list_flow.laid()?;
        let len = self.list_len();
        if len == 0 {
            return None;
        }
        if matches!(step, Step::Prev | Step::Next | Step::First | Step::Last) {
            return None;
        }
        // Nothing under the keyboard yet: the first item, as in the other views.
        let Some(ix) = self.current_cursor() else {
            return Some(0);
        };
        Some(match step {
            Step::Left => flow.left_of(ix),
            Step::Right => flow.right_of(ix, len),
            Step::PageUp => flow.page_back(ix),
            _ => flow.page_ahead(ix, len),
        })
    }

    /// The items the marquee's box (`area`, list coordinates) reaches into, of `len`.
    pub(super) fn flow_marquee(&self, area: Bounds<Pixels>, len: usize) -> Vec<usize> {
        self.list_flow
            .laid()
            .map_or_else(Vec::new, |flow| flow.hits(area, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn margins() -> Margins {
        Margins {
            left: px(8.),
            top: px(4.),
            bottom: px(12.),
            tail: px(96.),
        }
    }

    /// 10 rows of 20 px in a 600 px wide area; cells 100 px with 10 px between the columns.
    fn flow() -> Flow {
        Flow::new(
            size(px(600.), px(4. + 200. + 12.)),
            px(20.),
            Rc::new(Widths::new(px(100.), px(10.))),
            margins(),
        )
    }

    /// As [`flow`], the first three columns worked out 100, 300 and 140 px wide.
    fn uneven() -> Flow {
        let mut widths = Widths::new(px(100.), px(10.));
        for cell in [100., 300., 140.] {
            widths.push((px(cell), false));
        }
        Flow::new(
            size(px(600.), px(4. + 200. + 12.)),
            px(20.),
            Rc::new(widths),
            margins(),
        )
    }

    fn named(names: &[&str]) -> Vec<Entry> {
        names
            .iter()
            .map(|n| Entry::new(*n, arke_core::EntryKind::File, 0, None, 0))
            .collect()
    }

    #[test]
    fn items_run_down_a_column_and_on_into_the_next() {
        let f = flow();
        assert_eq!(f.rows, 10);
        assert_eq!(f.pitch(0), px(110.));
        assert_eq!(f.columns(0), 0);
        assert_eq!(f.columns(10), 1);
        assert_eq!(f.columns(11), 2);
        assert_eq!(f.column_of(9), 0);
        assert_eq!(f.column_of(10), 1);
        // 8 before, 3 columns of 110 and the tail.
        assert_eq!(f.content_w(25), px(8. + 330. + 96.));
        assert_eq!(f.max_scroll(25), Pixels::ZERO, "fits");
        assert_eq!(f.max_scroll(100), px(8. + 1100. + 96. - 600.));
    }

    #[test]
    fn a_short_area_still_has_one_row() {
        let f = Flow::new(
            size(px(300.), px(10.)),
            px(20.),
            Rc::new(Widths::new(px(100.), px(10.))),
            Margins {
                left: px(0.),
                top: px(4.),
                bottom: px(12.),
                tail: px(0.),
            },
        );
        assert_eq!(f.rows, 1);
    }

    #[test]
    fn only_the_columns_in_view_and_one_beside_are_laid_out() {
        let f = flow();
        // 100 000 items: 10 000 columns, a handful drawn wherever the list is scrolled.
        let len = 100_000;
        assert_eq!(f.shown(Pixels::ZERO, len), 0..7);
        let far = px(8. + 110. * 5000.);
        let shown = f.shown(far, len);
        assert_eq!(shown, 4999..5007);
        assert!(shown.len() < 10);
        assert_eq!(f.shown(f.max_scroll(len), len).end, f.columns(len));
        assert_eq!(f.shown(Pixels::ZERO, 0), 0..0);
    }

    /// Each column as wide as it was worked out; those past them at the mean of them (#1736).
    #[test]
    fn columns_are_as_wide_as_worked_out() {
        let f = uneven();
        assert_eq!(f.cell(0), px(100.));
        assert_eq!(f.cell(1), px(300.));
        assert_eq!(f.cell(2), px(140.));
        assert_eq!(f.cell(3), px(180.), "the mean of the three");
        assert_eq!(f.column_left(1), px(8. + 110.));
        assert_eq!(f.column_left(2), px(8. + 420.));
        assert_eq!(f.column_left(3), px(8. + 570.));
        assert_eq!(f.column_left(5), px(8. + 570. + 2. * 190.));
        assert_eq!(f.content_w(40), px(8. + 570. + 190. + 96.));
        // In view (8 to 600): the first three and the fourth's start; one more beside.
        assert_eq!(f.shown(Pixels::ZERO, 100), 0..5);
        assert_eq!(f.shown(px(430.), 100), 1..7);
        // Presses: in the wide column's cell, in its gap, in the next.
        assert_eq!(f.in_cell(px(8. + 110. + 250.)), Some(px(250.)));
        assert_eq!(f.in_cell(px(8. + 415.)), None);
        assert_eq!(f.in_cell(px(8. + 425.)), Some(px(5.)));
        // A box from the wide column's gap over the next: only the next.
        let area = Bounds::from_corners(
            point(px(8. + 412.), px(4.)),
            point(px(8. + 450.), px(10.)),
        );
        assert_eq!(f.hits(area, 100), [20]);
        // Scrolling to the wide column brings all of it in.
        assert_eq!(
            f.scroll_to(10, ScrollStrategy::Nearest, Pixels::ZERO, 100),
            Pixels::ZERO
        );
        assert_eq!(
            f.scroll_to(30, ScrollStrategy::Nearest, Pixels::ZERO, 100),
            px(8. + 570. + 190. - 600.)
        );
        // A page on from the first column: 110, 310 and 150 fit in 592, 190 more don't. Back
        // from the fourth: 190 and 150 do, 310 more don't.
        assert_eq!(f.page_from(0, true), 3);
        assert_eq!(f.page_ahead(3, 100), 33);
        assert_eq!(f.page_back(33), 13);
    }

    #[test]
    fn left_and_right_go_to_the_item_beside() {
        let f = flow();
        let len = 25;
        assert_eq!(f.right_of(3, len), 13);
        assert_eq!(f.right_of(13, len), 23);
        // Row 7 of the second column: the third column ends at row 4, so its last item.
        assert_eq!(f.right_of(17, len), 24);
        // From the last column nowhere.
        assert_eq!(f.right_of(22, len), 22);
        assert_eq!(f.left_of(23), 13);
        assert_eq!(f.left_of(3), 3, "the first column stays");
        assert_eq!(f.right_of(0, 0), 0);
    }

    #[test]
    fn page_keys_move_a_screen_of_columns() {
        let f = flow();
        // 600 px less the 8 before: 5 whole columns of 110.
        assert_eq!(f.page_from(0, true), 5);
        let len = 200;
        assert_eq!(f.page_ahead(3, len), 53);
        assert_eq!(f.page_back(53), 3);
        assert_eq!(f.page_back(23), 3, "the first column's, in the same row");
        assert_eq!(f.page_ahead(173, len), 193, "the last column's");
        assert_eq!(
            f.page_ahead(178, 195),
            194,
            "the last column ends above the row"
        );
    }

    #[test]
    fn scrolling_to_an_item_brings_its_column_in() {
        let f = flow();
        let len = 200;
        // Column 10 starts at 8 + 1100 and ends 110 later.
        let nearest = f.scroll_to(100, ScrollStrategy::Nearest, Pixels::ZERO, len);
        assert_eq!(nearest, px(8. + 1100. + 110. - 600.));
        assert_eq!(
            f.scroll_to(100, ScrollStrategy::Nearest, nearest, len),
            nearest,
            "already in view"
        );
        assert_eq!(
            f.scroll_to(0, ScrollStrategy::Nearest, nearest, len),
            Pixels::ZERO
        );
        assert_eq!(
            f.scroll_to(100, ScrollStrategy::Top, Pixels::ZERO, len),
            px(1100.)
        );
        assert_eq!(
            f.scroll_to(100, ScrollStrategy::Center, Pixels::ZERO, len),
            px(8. + 1100. + 55. - 300.)
        );
        // Never past either end.
        assert_eq!(
            f.scroll_to(199, ScrollStrategy::Top, Pixels::ZERO, len),
            f.max_scroll(len)
        );
        assert_eq!(
            f.scroll_to(3, ScrollStrategy::Center, Pixels::ZERO, len),
            Pixels::ZERO
        );
    }

    #[test]
    fn the_marquee_takes_the_cells_its_box_reaches() {
        let f = flow();
        let len = 25;
        let area = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Bounds::from_corners(point(px(x0), px(y0)), point(px(x1), px(y1)))
        };
        // From the middle of the first column's row 1 to the second column's row 2.
        assert_eq!(
            f.hits(area(50., 4. + 30., 8. + 110. + 5., 4. + 50.), len),
            [1, 2, 11, 12]
        );
        // Started in the gap after the first column: the first isn't reached.
        assert_eq!(
            f.hits(area(8. + 104., 4. + 10., 8. + 150., 4. + 15.), len),
            [10]
        );
        // Below the last row of the third column, which has 5 items.
        assert!(
            f.hits(area(240., 4. + 150., 300., 4. + 190.), len)
                .is_empty()
        );
        // Past the rows and past the columns: nothing.
        assert!(f.hits(area(10., 4. + 205., 50., 4. + 210.), len).is_empty());
        assert!(f.hits(area(400., 10., 500., 50.), len).is_empty());
        assert!(f.hits(area(0., 0., 600., 300.), 0).is_empty());
    }

    #[test]
    fn a_press_in_the_gap_between_columns_is_in_no_cell() {
        let f = flow();
        assert_eq!(f.in_cell(px(4.)), None, "before the first column");
        assert_eq!(f.in_cell(px(8. + 30.)), Some(px(30.)));
        assert_eq!(f.in_cell(px(8. + 105.)), None, "in the gap");
        assert_eq!(f.in_cell(px(8. + 110. + 2.)), Some(px(2.)));
    }

    #[test]
    fn the_longest_names_are_found_in_one_pass() {
        let entries = named(&["a", "abcdef", "abc", "abcdefgh", "ab", "abcd"]);
        assert_eq!(longest(&entries, 3), [3, 1, 5]);
        assert_eq!(longest(&entries, 10).len(), 6);
        assert!(longest(&[], 3).is_empty());
        assert!(longest(&entries, 0).is_empty());
    }

    /// A column takes what its widest name needs, no less than the least and no more than the
    /// most, which cuts the name off.
    #[test]
    fn a_column_is_as_wide_as_its_widest_name_within_bounds() {
        // 10 px a letter, 20 more for the icon and padding; between 50 and 200.
        let measure = |e: &Entry| px(e.name.len() as f32 * 10.);
        let bounds = (px(50.), px(200.));
        let cell = |names: &[&str]| column_cell(&named(names), px(20.), bounds, measure);
        assert_eq!(cell(&["ab", "abcdef", "abc"]), (px(80.), false));
        assert_eq!(cell(&["a", "b"]), (px(50.), false), "the least");
        let thirty = "x".repeat(30);
        assert_eq!(cell(&["a", thirty.as_str()]), (px(200.), true), "cut off");
        assert_eq!(cell(&[]), (px(50.), false));
    }

    /// Only the columns up to those in view are worked out, and a list that changed measures only
    /// the names it didn't have (#1736).
    #[test]
    fn widths_are_worked_out_as_far_as_shown_and_names_measured_once() {
        let state = FlowState::default();
        let names: Vec<String> = (0..1000).map(|i| format!("{i:04}.txt")).collect();
        let list = Arc::new(named(&names.iter().map(String::as_str).collect::<Vec<_>>()));
        let key = WidthKey {
            extensions: true,
            text: px(14.),
            rows: 10,
            chrome: px(20.),
            cap: px(400.),
            gap: px(10.),
        };
        let measured = Cell::new(0);
        let measure = |_: &Entry| {
            measured.set(measured.get() + 1);
            px(1.)
        };
        let named_width = |entry: &Entry| {
            let name = SharedString::from(entry.name.to_string());
            state.name_width(&name, || measure(entry))
        };
        let near = Reach {
            x: px(500.),
            column: None,
        };
        let widths = state.widths(&list, key, near, named_width);
        // 100 columns; those up to 500 px in, and one beside: a handful.
        assert!(widths.known() < 10, "{}", widths.known());
        assert!(widths.known() >= 3);
        let first = measured.get();
        assert!(first <= widths.known() * MEASURED);
        // Again for the same list: nothing more.
        let again = state.widths(&list, key, near, named_width);
        assert_eq!(again.known(), widths.known());
        assert_eq!(measured.get(), first);
        // As far as the last item's column: all of them.
        let end = Reach {
            x: Pixels::ZERO,
            column: Some(99),
        };
        assert_eq!(state.widths(&list, key, end, named_width).known(), 100);
        let all = measured.get();
        // The list again with one name added: only that one is measured.
        let mut more = names.clone();
        more.push("1000 new.txt".to_owned());
        let changed = Arc::new(named(&more.iter().map(String::as_str).collect::<Vec<_>>()));
        assert_eq!(state.widths(&changed, key, end, named_width).known(), 101);
        assert_eq!(measured.get(), all + 1);
    }
}
