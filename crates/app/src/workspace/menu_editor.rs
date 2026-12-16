//! Settings › Context menu › Customize menu order (#1431, #823): a page of its own, over the
//! Context menu page, that shows a menu as a right click shows it and arranges it by dragging.
//!
//! - One order for every menu (`menu_layout.rs`); the choice above the menu says which kind of
//!   menu is shown (a file's, a folder's, the empty space's, ...). Rows that kind never has are
//!   not there.
//! - The whole row is what is dragged: under the pointer it takes the menu's own tint and a grip
//!   at its far end, and a dragged row is lifted, with a line where it lands. Let go between two
//!   rows, it goes right after the upper one in the one order (before the lower one at the top).
//! - A row of another program's item that isn't pinned is pinned where it is let go; the icon
//!   row's buttons are rows once dragged out of it and buttons again when dragged back.
//! - The box beside the menu holds the entries turned off: dragged there a row is hidden, a
//!   pinned command unpinned and a line taken away; the entries that can't be turned off aren't
//!   taken. Dragged back, a hidden entry is shown again.
//! - From the keyboard every row is a Tab stop: Shift+Alt with the arrows, Home or End moves it
//!   (#836), Delete puts it into the box (or, in the box, back), Ctrl+Z takes the last change back.
//!   Screen readers are told what happened.
//! - Every change is saved at once, as every setting is; Esc goes back to the Context menu page.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, ClickEvent, Context, DragMoveEvent, FocusHandle, KeyBinding, SharedString,
    Stateful, WeakEntity, Window, actions, div, img, prelude::*, px, svg,
};
use rust_i18n::t;

use super::settings_panel::{SettingsPanel, Ui, choice_with};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::explorer::{Cues, MenuKind, MenuOwner, Shown, ShownButton, ShownRow, menu_sample};
use crate::key_reorder::{KeyMove, MoveEarlier, MoveFirst, MoveLast, MoveLater};
use crate::keynav::KeyStop as _;
use crate::menu_layout::{self, BUTTONS, CORE, Token};
use crate::settings::{Settings, SettingsStore};
use crate::theme::{self, UiFont as _};

/// The key context of a row while it has the keyboard.
pub(crate) const ROW_CONTEXT: &str = "MenuEditorRow";
/// The key context of the page.
const PAGE_CONTEXT: &str = "MenuEditor";

actions!(
    menu_editor,
    [
        /// Delete on a row of the menu: into the box of hidden entries; on a row of the box: back
        /// into the menu.
        HideOrShow,
        /// Ctrl+Z on the page: the last change taken back.
        UndoMenuChange
    ]
);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("delete", HideOrShow, Some(ROW_CONTEXT)),
        KeyBinding::new("ctrl-z", UndoMenuChange, Some(PAGE_CONTEXT)),
    ]);
    crate::key_reorder::bind_keys(cx, ROW_CONTEXT, crate::key_reorder::Layout::Column);
}

/// The page's own state while it is open.
pub(in crate::workspace) struct Editor {
    /// Which kind of menu is shown.
    kind: MenuKind,
    /// Where a row dragged now would land.
    target: Option<Target>,
    /// What is being dragged.
    dragging: Option<MenuOwner>,
    /// The menu settings before each change, for Ctrl+Z.
    undo: Vec<Snapshot>,
    /// Each row's keyboard focus, by what it moves ([`owner_key`]), so the keyboard stays on a
    /// row that moves.
    focus: RefCell<HashMap<String, FocusHandle>>,
    /// The ones a row drawn this time has: several rows may move as one ("Open" and "Open as
    /// folder"), and the keyboard can only be on one of them.
    taken: RefCell<HashSet<String>>,
    /// What screen readers were told of the last change.
    said: Option<String>,
    /// The page's own focus, which the keys of the page are on until a row has them.
    pub(in crate::workspace) page: FocusHandle,
}

impl Editor {
    pub(in crate::workspace) fn new(cx: &mut App) -> Self {
        Self {
            kind: MenuKind::File,
            target: None,
            dragging: None,
            undo: Vec::new(),
            focus: RefCell::default(),
            taken: RefCell::default(),
            said: None,
            page: cx.focus_handle(),
        }
    }
}

/// Where a dragged row would land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// Before row `n` of the menu (the icon row aside); after the last for their number.
    Row(usize),
    /// Before button `n` of the icon row; after the last for their number.
    Icon(usize),
}

/// The menu settings one change touches.
struct Snapshot {
    layout: Vec<String>,
    hidden: Vec<String>,
    pinned: Vec<String>,
}

/// A row being dragged.
#[derive(Clone)]
struct DraggedRow {
    owner: MenuOwner,
    label: SharedString,
    glyph: Option<Icon>,
    /// It is in the box of hidden entries.
    hidden: bool,
}

impl DraggedRow {
    /// Whether the box takes it: an entry that can be turned off, a pinned command, a line.
    fn hideable(&self) -> bool {
        match &self.owner {
            MenuOwner::Entry(key) => !self.hidden && !CORE.contains(key),
            MenuOwner::Pin(_) | MenuOwner::Line(_) => true,
            MenuOwner::Item(_) => false,
        }
    }
}

/// What follows the pointer: the row, lifted off the menu.
struct Lifted {
    row: DraggedRow,
}

impl Render for Lifted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(menu_w())
            .h(row_h())
            .px(theme::s_8())
            .flex()
            .items_center()
            .gap(theme::s_8())
            .rounded(theme::r_8())
            .bg(theme::overlay())
            .shadow(theme::elev_float())
            .ui_font()
            .text_size(theme::fs_14())
            .text_color(theme::text())
            .child(mark(self.row.glyph, None))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.row.label.clone()),
            )
            .child(grip(theme::text_muted()))
    }
}

/// The menu's width here: as wide as menus usually open.
fn menu_w() -> gpui::Pixels {
    crate::theme::scaled_px(280.)
}

/// A row's height, as in the menu.
fn row_h() -> gpui::Pixels {
    theme::h_ctl_sm() + theme::s_4()
}

/// The menu settings as one change makes them: the whole layout, the hidden entries and the
/// pinned commands.
struct Change {
    layout: Vec<Token>,
    hidden: Vec<String>,
    pinned: Vec<String>,
}

impl Change {
    fn of(s: &Settings) -> Self {
        Self {
            layout: menu_layout::resolve(&s.menu_layout, &s.menu_pinned),
            hidden: s.menu_hidden.clone(),
            pinned: s.menu_pinned.clone(),
        }
    }

    /// Where `owner` is in the layout.
    fn index(&self, owner: &MenuOwner) -> Option<usize> {
        match owner {
            MenuOwner::Entry(key) => self.layout.iter().position(|t| t.key() == Some(*key)),
            MenuOwner::Pin(key) => self
                .layout
                .iter()
                .position(|t| matches!(t, Token::Pin(k) if k == key)),
            MenuOwner::Line(at) => (self.layout.get(*at) == Some(&Token::Line)).then_some(*at),
            MenuOwner::Item(_) => None,
        }
    }

    /// `owner` made ready to move, as a row: where it is in the layout. An item of another
    /// program is pinned (and put last, for now), a button becomes a row, a hidden entry shows.
    fn take(&mut self, owner: &MenuOwner) -> Option<usize> {
        match owner {
            MenuOwner::Item(text) => {
                if !self.pinned.contains(text) {
                    self.pinned.push(text.clone());
                }
                self.layout.push(Token::Pin(text.clone()));
                Some(self.layout.len() - 1)
            }
            MenuOwner::Entry(key) => {
                self.hidden.retain(|k| k != *key);
                let at = self.index(owner)?;
                if let Token::Icon(button) = &self.layout[at] {
                    let button = *button;
                    self.layout[at] = Token::Entry(button);
                }
                Some(at)
            }
            MenuOwner::Pin(_) | MenuOwner::Line(_) => self.index(owner),
        }
    }

    fn save(self, s: &mut Settings) {
        s.menu_layout = menu_layout::stored(&self.layout, &self.pinned);
        s.menu_hidden = self.hidden;
        s.menu_pinned = self.pinned;
    }
}

/// What a place of the menu moves, if anything.
fn owner_of(shown: &Shown) -> Option<MenuOwner> {
    match shown {
        Shown::Row(row) => row.owner.clone(),
        Shown::Line(owner) => owner.clone(),
        Shown::Icons(_) => None,
    }
}

/// A row's name for its focus and for tests: what it moves.
fn owner_key(owner: &MenuOwner) -> String {
    match owner {
        MenuOwner::Entry(key) => format!("entry {key}"),
        MenuOwner::Pin(key) => format!("pin {key}"),
        MenuOwner::Line(at) => format!("line {at}"),
        MenuOwner::Item(text) => format!("item {text}"),
    }
}

/// The rows of `shown` (the icon row aside), each as what it moves.
fn rows_of(shown: &[Shown]) -> Vec<&Shown> {
    shown
        .iter()
        .filter(|s| !matches!(s, Shown::Icons(_)))
        .collect()
}

/// Whether row `at` of `rows` goes with the one above it: rows of one entry ("Open" and "Open as
/// folder") move as one.
fn goes_along(rows: &[&Shown], at: usize) -> bool {
    let owner = |ix: usize| rows.get(ix).and_then(|row| owner_of(row));
    at > 0 && owner(at).is_some() && owner(at) == owner(at - 1)
}

/// Where a row let go before row `at` of `rows` lands, and the line is drawn: between two rows of
/// one entry there is no place, so below the last of them.
fn landing(rows: &[&Shown], at: usize) -> usize {
    (at..rows.len())
        .find(|&ix| !goes_along(rows, ix))
        .unwrap_or(rows.len())
}

/// `dragged` let go before row `at` of the menu `shown`: right after the row above it in the one
/// order, or right before the one below when nothing is above it (#1431).
fn drop_row(s: &mut Settings, shown: &[Shown], dragged: &DraggedRow, at: usize) {
    let rows = rows_of(shown);
    let at = landing(&rows, at);
    let above = rows[..at].iter().rev().find_map(|row| owner_of(row));
    let below = rows[at..].iter().find_map(|row| owner_of(row));
    let mut change = Change::of(s);
    let Some(from) = change.take(&dragged.owner) else {
        return;
    };
    let after = above.as_ref().and_then(|o| change.index(o));
    let before = below.as_ref().and_then(|o| change.index(o));
    change.layout = menu_layout::dropped(&change.layout, from, after, before);
    change.save(s);
}

/// `dragged`, one of the buttons, let go before button `at` of the icon row `icons`: a button
/// there, in that place.
fn drop_button(s: &mut Settings, icons: &[ShownButton], dragged: &DraggedRow, at: usize) {
    let MenuOwner::Entry(key) = &dragged.owner else {
        return;
    };
    if !BUTTONS.contains(key) {
        return;
    }
    let mut change = Change::of(s);
    let Some(from) = change.index(&dragged.owner) else {
        return;
    };
    change.layout[from] = Token::Icon(key);
    let place = |button: Option<&ShownButton>| {
        let key = button.and_then(|b| b.key)?;
        change.index(&MenuOwner::Entry(key))
    };
    let after = place(at.checked_sub(1).and_then(|i| icons.get(i)));
    let before = place(icons.get(at));
    change.layout = menu_layout::dropped(&change.layout, from, after, before);
    change.save(s);
}

/// `dragged` put into the box: an entry turned off, a pinned command unpinned, a line taken away.
/// What can't be turned off stays.
fn drop_hidden(s: &mut Settings, dragged: &DraggedRow) {
    if !dragged.hideable() {
        return;
    }
    let mut change = Change::of(s);
    match &dragged.owner {
        MenuOwner::Entry(key) => {
            if !change.hidden.iter().any(|k| k == *key) {
                change.hidden.push((*key).to_owned());
            }
        }
        MenuOwner::Pin(key) => {
            change.pinned.retain(|k| k != key);
            change
                .layout
                .retain(|t| !matches!(t, Token::Pin(k) if k == key));
            s.menu_pin_seen.remove(key);
        }
        MenuOwner::Line(_) => {
            if let Some(at) = change.index(&dragged.owner) {
                change.layout.remove(at);
            }
        }
        MenuOwner::Item(_) => {}
    }
    change.save(s);
}

/// The hidden entry `key` shown again, where it was in the order.
fn show_hidden(s: &mut Settings, key: &str) {
    s.menu_hidden.retain(|k| k != key);
}

/// A line put into the menu `shown`: below its first row that has another right under it in its
/// group, where it shows at once. Dragged from there to where it belongs.
fn add_line(s: &mut Settings, shown: &[Shown]) {
    let mut change = Change::of(s);
    let mut above: Option<MenuOwner> = None;
    for row in rows_of(shown) {
        match row {
            Shown::Line(_) => above = None,
            Shown::Row(row) => {
                if let (Some(up), Some(owner)) = (&above, &row.owner)
                    && up != owner
                    && let Some(at) = change.index(up)
                {
                    change.layout.insert(at + 1, Token::Line);
                    change.save(s);
                    return;
                }
                above.clone_from(&row.owner);
            }
            Shown::Icons(_) => {}
        }
    }
}

/// Shift+Alt with an arrow, Home or End on the row moving `owner`: it moves one place (or to an
/// end) among the menu's rows, as a drag to there does. Its new place and how many there are.
fn move_by_key(
    s: &mut Settings,
    shown: &[Shown],
    owner: &MenuOwner,
    to: KeyMove,
) -> Option<(usize, usize)> {
    let mut owners: Vec<MenuOwner> = Vec::new();
    for o in shown.iter().filter_map(owner_of) {
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    let at = owners.iter().position(|o| o == owner)?;
    let place = crate::key_reorder::target(at, owners.len(), to)?;
    let mut change = Change::of(s);
    let from = change.take(owner)?;
    let (after, before) = if place < at {
        let after = place.checked_sub(1).and_then(|p| change.index(&owners[p]));
        (after, change.index(&owners[place]))
    } else {
        (change.index(&owners[place]), None)
    };
    change.layout = menu_layout::dropped(&change.layout, from, after, before);
    change.save(s);
    Some((place, owners.len()))
}

/// Makes a change to the menu settings with `f`, given them and the kind of menu shown, which
/// Ctrl+Z can take back; `f` says what screen readers are told of it.
fn edit(
    weak: &WeakEntity<SettingsPanel>,
    cx: &mut App,
    f: impl FnOnce(&mut Settings, MenuKind) -> Option<String>,
) {
    let Some(panel) = weak.upgrade() else {
        return;
    };
    let Some(kind) = panel.read(cx).menu_editor.as_ref().map(|e| e.kind) else {
        return;
    };
    let before = {
        let s = &SettingsStore::global(cx).read(cx).settings;
        Snapshot {
            layout: s.menu_layout.clone(),
            hidden: s.menu_hidden.clone(),
            pinned: s.menu_pinned.clone(),
        }
    };
    let mut said = None;
    SettingsStore::global(cx).update(cx, |store, cx| {
        store.update(|s| said = f(s, kind), cx);
    });
    panel.update(cx, |panel, cx| {
        if let Some(editor) = panel.menu_editor.as_mut() {
            editor.undo.push(before);
            editor.target = None;
            editor.dragging = None;
            editor.said = said;
        }
        cx.notify();
    });
}

/// Ctrl+Z: the menu settings as they were before the last change.
fn undo(weak: &WeakEntity<SettingsPanel>, cx: &mut App) {
    let Some(panel) = weak.upgrade() else {
        return;
    };
    let last = panel.update(cx, |panel, _| {
        panel.menu_editor.as_mut().and_then(|e| e.undo.pop())
    });
    let Some(last) = last else {
        return;
    };
    SettingsStore::global(cx).update(cx, |store, cx| {
        store.update(
            move |s| {
                s.menu_layout = last.layout;
                s.menu_hidden = last.hidden;
                s.menu_pinned = last.pinned;
            },
            cx,
        );
    });
}

/// Notes that the row dragged now would land at `target`, and draws the line there.
fn aim(weak: &WeakEntity<SettingsPanel>, target: Target, cx: &mut App) {
    let _ = weak.update(cx, |panel, cx| {
        if let Some(editor) = panel.menu_editor.as_mut()
            && editor.target != Some(target)
        {
            editor.target = Some(target);
            cx.notify();
        }
    });
}

/// The page: the way back and its title, the one line of help, which menu, the menu with the box
/// beside it, and the buttons.
pub(super) fn draw(
    editor: &Editor,
    s: &Settings,
    ui: &Ui,
    cx: &mut Context<SettingsPanel>,
) -> Vec<AnyElement> {
    let weak = cx.entity().downgrade();
    editor.taken.borrow_mut().clear();
    let shown = menu_sample(editor.kind, s);
    let dragging = cx.has_active_drag();
    let target = editor.target.filter(|_| dragging);
    let lifted = editor.dragging.clone().filter(|_| dragging);
    let title = title_row(cx);
    let options: Vec<(MenuKind, std::borrow::Cow<'static, str>)> = MenuKind::ALL
        .iter()
        .map(|kind| (*kind, kind.sentence()))
        .collect();
    let pick = {
        let weak = weak.clone();
        move |kind: MenuKind, cx: &mut App| {
            let _ = weak.update(cx, |panel, cx| {
                if let Some(editor) = panel.menu_editor.as_mut() {
                    editor.kind = kind;
                }
                cx.notify();
            });
        }
    };
    let kind = div().w(crate::theme::scaled_px(280.)).child(choice_with(
        "menu-order-kind",
        &options,
        editor.kind,
        pick,
        None,
        ui,
    ));
    let menu = menu_panel(editor, &shown, (target, lifted.as_ref()), &weak, cx);
    let hidden = hidden_box(editor, s, &weak, cx);
    let buttons = footer(&weak);
    let said = editor.said.clone();
    let page = div()
        .id("menu-editor")
        .debug_selector(|| "menu-editor".to_owned())
        .key_context(PAGE_CONTEXT)
        .track_focus(&editor.page)
        .a11y(gpui::Role::Group, t!("menuorder.title"))
        .a11y_announce(move || said)
        .on_action(move |_: &UndoMenuChange, _, cx| undo(&weak, cx))
        .flex()
        .flex_col()
        .gap(theme::s_16())
        .child(
            div()
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(t!("menuorder.hint").into_owned()),
        )
        .child(kind)
        .child(
            div()
                .pt(theme::s_8())
                .flex()
                .items_start()
                .gap(theme::s_32())
                .child(menu)
                .child(hidden),
        )
        .child(buttons)
        .into_any_element();
    vec![title, page]
}

/// The page's title: the way back to Context menu, and its own name.
fn title_row(cx: &mut Context<SettingsPanel>) -> AnyElement {
    let back = div()
        .id("menu-editor-back")
        .debug_selector(|| "menu-editor-back".to_owned())
        .a11y(gpui::Role::Link, t!("settings.context_menu"))
        .cursor_pointer()
        .text_color(theme::text_muted())
        .hover(|style| style.text_color(theme::text()))
        .child(t!("settings.context_menu").into_owned())
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_menu_editor(window, cx);
        }));
    div()
        .pb(theme::s_4())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .map(theme::type_page_title)
        .child(back)
        .child(
            svg()
                .path(Icon::ChevronRight.path())
                .flex_none()
                .size(theme::icon())
                .text_color(theme::text_subtle()),
        )
        .child(
            div()
                .id("settings-page-title")
                .debug_selector(|| "settings-page-title".to_owned())
                .a11y(gpui::Role::Heading, t!("menuorder.title"))
                .aria_level(1)
                .min_w_0()
                .child(t!("menuorder.title").into_owned()),
        )
        .into_any_element()
}

/// The menu as a right click shows it, every row draggable.
fn menu_panel(
    editor: &Editor,
    shown: &[Shown],
    (target, lifted): (Option<Target>, Option<&MenuOwner>),
    weak: &WeakEntity<SettingsPanel>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let icons: &[ShownButton] = shown
        .iter()
        .find_map(|s| match s {
            Shown::Icons(buttons) => Some(buttons.as_slice()),
            Shown::Row(_) | Shown::Line(_) => None,
        })
        .unwrap_or_default();
    let rows = rows_of(shown);
    let count = rows.len();
    let mut children: Vec<AnyElement> = Vec::with_capacity(count + 4);
    if !icons.is_empty() {
        children.push(icon_row(icons, target, lifted, weak));
    }
    let target = match target {
        Some(Target::Row(at)) => Some(Target::Row(landing(&rows, at))),
        other => other,
    };
    for (ix, row) in rows.iter().enumerate() {
        if target == Some(Target::Row(ix)) {
            children.push(drop_line());
        }
        let away = lifted.is_some() && owner_of(row).as_ref() == lifted;
        children.push(match row {
            Shown::Row(row) => shown_row(editor, ix, row, away, weak, cx),
            Shown::Line(owner) => line_row(editor, ix, owner.as_ref(), away, weak, cx),
            Shown::Icons(_) => continue,
        });
    }
    if target == Some(Target::Row(count)) {
        children.push(drop_line());
    }
    let weak = weak.clone();
    div()
        .id("menu-editor-menu")
        .debug_selector(|| "menu-editor-menu".to_owned())
        .a11y(gpui::Role::List, t!("menuorder.title"))
        .flex_none()
        .w(menu_w())
        .py(theme::s_4())
        .flex()
        .flex_col()
        .rounded(theme::r_12())
        .bg(theme::overlay())
        .shadow(theme::elev_menu())
        .ui_font()
        .text_size(theme::fs_14())
        .text_color(theme::text())
        .children(children)
        .on_drop(move |row: &DraggedRow, _, cx| {
            let target = weak
                .upgrade()
                .and_then(|p| p.read(cx).menu_editor.as_ref().and_then(|e| e.target));
            let row = row.clone();
            edit(&weak, cx, move |s, kind| {
                let shown = menu_sample(kind, s);
                match target {
                    Some(Target::Row(at)) => drop_row(s, &shown, &row, at),
                    Some(Target::Icon(at)) => {
                        let icons: Vec<ShownButton> = shown
                            .into_iter()
                            .find_map(|place| match place {
                                Shown::Icons(buttons) => Some(buttons),
                                Shown::Row(_) | Shown::Line(_) => None,
                            })
                            .unwrap_or_default();
                        drop_button(s, &icons, &row, at);
                    }
                    None => {}
                }
                None
            });
        })
        .into_any_element()
}

/// Where a dragged row lands: a line across the menu, taking no room.
fn drop_line() -> AnyElement {
    div()
        .relative()
        .h(px(0.))
        .child(
            div()
                .absolute()
                .left(theme::s_8())
                .right(theme::s_8())
                .top(px(-1.))
                .h(px(2.))
                .rounded(theme::r_4())
                .bg(theme::signal()),
        )
        .into_any_element()
}

/// The grip a row shows at its far end under the pointer.
fn grip(color: gpui::Rgba) -> AnyElement {
    svg()
        .path(Icon::Grip.path())
        .flex_none()
        .size(theme::icon_sm())
        .text_color(color)
        .into_any_element()
}

/// A row's icon, in the place the menu keeps for icons.
fn mark(glyph: Option<Icon>, image: Option<std::sync::Arc<gpui::RenderImage>>) -> AnyElement {
    div()
        .size(theme::icon())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .children(image.map(|image| img(image).size(theme::icon())))
        .children(glyph.map(|glyph| {
            svg()
                .path(glyph.path())
                .size(theme::icon())
                .text_color(theme::text_muted())
        }))
        .into_any_element()
}

/// The row's keyboard: a Tab stop of its own, moved by Shift+Alt with the arrows, Home or End,
/// into the box (or out of it) with Delete, after which the keyboard is on the page (`page`), as
/// the row went. `focus` is its focus ([`focus_of`]; without one, `el` as it is), `hidden` whether
/// it is in the box.
fn keyed(
    el: Stateful<gpui::Div>,
    owner: &MenuOwner,
    (focus, hidden, page): (Option<&FocusHandle>, bool, &FocusHandle),
    weak: &WeakEntity<SettingsPanel>,
) -> Stateful<gpui::Div> {
    let Some(focus) = focus else {
        return el;
    };
    let mover = |to: KeyMove| {
        let (weak, owner) = (weak.clone(), owner.clone());
        move |cx: &mut App| {
            edit(&weak, cx, |s, kind| {
                let shown = menu_sample(kind, s);
                move_by_key(s, &shown, &owner, to)
                    .map(|(at, count)| crate::key_reorder::position_text(at, count))
            });
        }
    };
    let (earlier, later, first, last) = (
        mover(KeyMove::Earlier),
        mover(KeyMove::Later),
        mover(KeyMove::First),
        mover(KeyMove::Last),
    );
    let toggle = {
        let (weak, owner, page) = (weak.clone(), owner.clone(), page.clone());
        move |_: &HideOrShow, window: &mut Window, cx: &mut App| {
            window.focus(&page, cx);
            let owner = owner.clone();
            edit(&weak, cx, move |s, _| match &owner {
                MenuOwner::Entry(key) if hidden => {
                    show_hidden(s, key);
                    Some(t!("menuorder.shown").into_owned())
                }
                _ => {
                    let row = DraggedRow {
                        owner: owner.clone(),
                        label: SharedString::default(),
                        glyph: None,
                        hidden,
                    };
                    row.hideable().then(|| {
                        drop_hidden(s, &row);
                        t!("menuorder.hidden").into_owned()
                    })
                }
            });
        }
    };
    el.track_focus(focus)
        .key_stop()
        .key_context(ROW_CONTEXT)
        .on_action(toggle)
        .on_action(move |_: &MoveEarlier, _, cx| earlier(cx))
        .on_action(move |_: &MoveLater, _, cx| later(cx))
        .on_action(move |_: &MoveFirst, _, cx| first(cx))
        .on_action(move |_: &MoveLast, _, cx| last(cx))
}

/// The focus of the row moving `owner`: the one it had, or a new Tab stop. `None` when a row drawn
/// before it this time moves the same and has it: one drawn row per focus, as the keyboard (and a
/// screen reader) can only be on one.
fn focus_of(editor: &Editor, owner: &MenuOwner, cx: &mut App) -> Option<FocusHandle> {
    let key = owner_key(owner);
    if !editor.taken.borrow_mut().insert(key.clone()) {
        return None;
    }
    let mut handles = editor.focus.borrow_mut();
    let handle = handles
        .entry(key)
        .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
    Some(handle.clone())
}

/// Row `ix` of the menu: drawn as the menu draws it; dragged by the whole row. The first of the
/// rows that move as one has the keyboard, and the name for tests.
fn shown_row(
    editor: &Editor,
    ix: usize,
    row: &ShownRow,
    away: bool,
    weak: &WeakEntity<SettingsPanel>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let group = SharedString::from(format!("menu-editor-row-{ix}"));
    let owner = row.owner.as_ref();
    let focus = owner.and_then(|owner| focus_of(editor, owner, cx));
    let name = owner
        .filter(|_| focus.is_some())
        .map_or_else(|| format!("row {ix}"), owner_key);
    let tail = div()
        .flex_none()
        .flex()
        .items_center()
        .children(row.shortcut.map(|s| {
            div()
                .pl(theme::s_16())
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(s)
        }))
        .when(row.submenu, |d| {
            d.child(crate::explorer::submenu_chevron(false))
        });
    let el = div()
        .id(("menu-editor-row", ix))
        .debug_selector(move || format!("menu-editor {name}"))
        .a11y(gpui::Role::ListItem, row.label.clone())
        .group(group.clone())
        .relative()
        .h(row_h())
        .mx(theme::s_4())
        .px(theme::s_8())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .rounded(theme::r_8())
        .when(!row.enabled, |d| d.text_color(theme::text_disabled()))
        .when(away, |d| d.opacity(0.35))
        .child(mark(row.glyph, row.image.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(crate::explorer::access_text(
                    row.label.clone(),
                    row.access,
                    Cues::opened(false, false),
                )),
        );
    let Some(owner) = owner else {
        return el.child(tail).into_any_element();
    };
    let drag = DraggedRow {
        owner: owner.clone(),
        label: row.label.clone(),
        glyph: row.glyph,
        hidden: false,
    };
    let tail = tail.group_hover(group.clone(), gpui::Styled::invisible);
    let el = draggable(el.child(tail), group, drag, Some(Target::Row(ix)), weak);
    keyed(el, owner, (focus.as_ref(), false, &editor.page), weak).into_any_element()
}

/// A line of the menu, which moves and goes as a row does.
fn line_row(
    editor: &Editor,
    ix: usize,
    owner: Option<&MenuOwner>,
    away: bool,
    weak: &WeakEntity<SettingsPanel>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let group = SharedString::from(format!("menu-editor-line-{ix}"));
    let line = div().flex_1().h(px(1.)).bg(theme::line());
    let el = div()
        .id(("menu-editor-line", ix))
        .debug_selector(move || format!("menu-editor line-row {ix}"))
        .a11y(gpui::Role::ListItem, t!("menuorder.line"))
        .group(group.clone())
        .relative()
        .mx(theme::s_4())
        .px(theme::s_4())
        .py(theme::s_4())
        .flex()
        .items_center()
        .rounded(theme::r_8())
        .when(away, |d| d.opacity(0.35))
        .child(line);
    let Some(owner) = owner.cloned() else {
        return el.into_any_element();
    };
    let drag = DraggedRow {
        owner: owner.clone(),
        label: t!("menuorder.line").into_owned().into(),
        glyph: None,
        hidden: false,
    };
    let focus = focus_of(editor, &owner, cx);
    let el = draggable(el, group, drag, Some(Target::Row(ix)), weak);
    keyed(el, &owner, (focus.as_ref(), false, &editor.page), weak).into_any_element()
}

/// `el`, the row at `place` of the menu (`None`: in the box), dragged as `drag`: the whole row is
/// the handle. Under the pointer it takes the menu's tint, the hand and a grip at its far end;
/// dragged over, it says whether the row lands above or below it.
fn draggable(
    el: Stateful<gpui::Div>,
    group: SharedString,
    drag: DraggedRow,
    place: Option<Target>,
    weak: &WeakEntity<SettingsPanel>,
) -> Stateful<gpui::Div> {
    let start = weak.clone();
    let over = weak.clone();
    el.cursor(gpui::CursorStyle::OpenHand)
        .hover(|style| style.bg(theme::wash()))
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(theme::s_4())
                .flex()
                .items_center()
                .invisible()
                .group_hover(group, gpui::Styled::visible)
                .child(grip(theme::text_subtle())),
        )
        .on_drag(drag, move |row, _, _, cx| {
            let _ = start.update(cx, |panel, _| {
                if let Some(editor) = panel.menu_editor.as_mut() {
                    editor.dragging = Some(row.owner.clone());
                }
            });
            let row = row.clone();
            cx.new(|_| Lifted { row })
        })
        .on_drag_move(move |e: &DragMoveEvent<DraggedRow>, _, cx| {
            let Some(place) = place else {
                return;
            };
            if !e.bounds.contains(&e.event.position) {
                return;
            }
            let below = e.event.position.y > e.bounds.center().y;
            let target = match place {
                Target::Row(ix) => Target::Row(ix + usize::from(below)),
                Target::Icon(ix) => Target::Icon(ix),
            };
            aim(&over, target, cx);
        })
}

/// The icon row on top, as the menu opening down from the pointer has it, its line under it. Its
/// buttons are dragged as the rows are, into the rows and back.
fn icon_row(
    icons: &[ShownButton],
    target: Option<Target>,
    lifted: Option<&MenuOwner>,
    weak: &WeakEntity<SettingsPanel>,
) -> AnyElement {
    let count = icons.len();
    let cells = icons.iter().enumerate().map(|(ix, button)| {
        let away = button
            .key
            .is_some_and(|k| lifted == Some(&MenuOwner::Entry(k)));
        let lit = target == Some(Target::Icon(ix));
        let cell = div()
            .id(("menu-editor-icon", ix))
            .debug_selector(move || format!("menu-editor icon {ix}"))
            .a11y(gpui::Role::ListItem, button.label.clone())
            .relative()
            .flex_1()
            .py(theme::s_6())
            .flex()
            .flex_col()
            .items_center()
            .gap(theme::s_4())
            .rounded(theme::r_8())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .when(away, |d| d.opacity(0.35))
            .when(lit, |d| d.border_l_2().border_color(theme::signal()))
            .children(button.glyph.map(|glyph| {
                svg()
                    .path(glyph.path())
                    .size(theme::icon())
                    .text_color(theme::text())
            }))
            .child(button.label.clone());
        let Some(key) = button.key else {
            return cell.into_any_element();
        };
        let group = SharedString::from(format!("menu-editor-icon-{ix}"));
        let drag = DraggedRow {
            owner: MenuOwner::Entry(key),
            label: button.label.clone(),
            glyph: button.glyph,
            hidden: false,
        };
        draggable(
            cell.group(group.clone()),
            group,
            drag,
            Some(Target::Icon(ix)),
            weak,
        )
        .into_any_element()
    });
    let end = {
        let weak = weak.clone();
        div()
            .id("menu-editor-icon-end")
            .w(theme::s_8())
            .when(target == Some(Target::Icon(count)), |d| {
                d.border_l_2().border_color(theme::signal())
            })
            .on_drag_move(move |e: &DragMoveEvent<DraggedRow>, _, cx| {
                if e.bounds.contains(&e.event.position) {
                    aim(&weak, Target::Icon(count), cx);
                }
            })
    };
    div()
        .mx(theme::s_4())
        .mb(theme::s_4())
        .pb(theme::s_4())
        .border_b_1()
        .border_color(theme::line())
        .flex()
        .gap(theme::s_2())
        .children(cells)
        .child(end)
        .into_any_element()
}

/// The box beside the menu: the entries turned off, each dragged back to show it again.
fn hidden_box(
    editor: &Editor,
    s: &Settings,
    weak: &WeakEntity<SettingsPanel>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let rows: Vec<AnyElement> = s
        .menu_hidden
        .iter()
        .filter_map(|key| {
            let (icon, label) = super::menuprefs::entry_name(key)?;
            let key = menu_layout::ENTRIES
                .iter()
                .copied()
                .find(|k| *k == key.as_str())?;
            Some((key, icon, label))
        })
        .enumerate()
        .map(|(ix, (key, icon, label))| {
            let owner = MenuOwner::Entry(key);
            let group = SharedString::from(format!("menu-editor-hidden-{ix}"));
            let el = div()
                .id(("menu-editor-hidden", ix))
                .debug_selector(move || format!("menu-editor hidden {key}"))
                .a11y(gpui::Role::ListItem, label.clone())
                .group(group.clone())
                .relative()
                .h(row_h())
                .mx(theme::s_4())
                .px(theme::s_8())
                .flex()
                .items_center()
                .gap(theme::s_8())
                .rounded(theme::r_8())
                .text_color(theme::text_muted())
                .child(mark(Some(icon), None))
                .child(div().flex_1().min_w_0().truncate().child(label.clone()));
            let drag = DraggedRow {
                owner: owner.clone(),
                label: label.into(),
                glyph: Some(icon),
                hidden: true,
            };
            let focus = focus_of(editor, &owner, cx);
            let el = draggable(el, group, drag, None, weak);
            keyed(el, &owner, (focus.as_ref(), true, &editor.page), weak).into_any_element()
        })
        .collect();
    let weak = weak.clone();
    div()
        .id("menu-editor-hidden")
        .debug_selector(|| "menu-editor-hidden".to_owned())
        .a11y(gpui::Role::List, t!("menuorder.hidden"))
        .flex_none()
        .w(crate::theme::scaled_px(240.))
        .min_h(crate::theme::scaled_px(160.))
        .py(theme::s_8())
        .flex()
        .flex_col()
        .rounded(theme::r_12())
        .border_1()
        .border_color(theme::line())
        .ui_font()
        .text_size(theme::fs_14())
        .child(
            div()
                .px(theme::s_16())
                .pb(theme::s_8())
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(t!("menuorder.hidden").into_owned()),
        )
        .children(rows)
        .drag_over::<DraggedRow>(|style, row, _, _| {
            if row.hideable() {
                style.bg(theme::wash()).border_color(theme::signal())
            } else {
                style
            }
        })
        .on_drop(move |row: &DraggedRow, _, cx| {
            let row = row.clone();
            edit(&weak, cx, move |s, _| {
                row.hideable().then(|| {
                    drop_hidden(s, &row);
                    t!("menuorder.hidden").into_owned()
                })
            });
        })
        .into_any_element()
}

/// "Add separator" and "Reset" under the menu.
fn footer(weak: &WeakEntity<SettingsPanel>) -> AnyElement {
    let add = {
        let weak = weak.clone();
        let label = t!("menuorder.add_line").into_owned();
        crate::components::Button::new("menu-editor-add-line", label)
            .into_div()
            .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                edit(&weak, cx, |s, kind| {
                    let shown = menu_sample(kind, s);
                    add_line(s, &shown);
                    None
                });
            })
    };
    let reset = {
        let weak = weak.clone();
        crate::components::Button::new("menu-editor-reset", t!("menupref.reset").into_owned())
            .into_div()
            .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                edit(&weak, cx, |s, _| {
                    s.menu_layout.clear();
                    s.menu_hidden.clear();
                    None
                });
            })
    };
    div()
        .pt(theme::s_8())
        .flex()
        .gap(theme::s_8())
        .child(add)
        .child(reset)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{DraggedRow, MenuOwner, add_line, drop_hidden, drop_row, move_by_key};
    use crate::explorer::{MenuKind, Shown, menu_sample};
    use crate::key_reorder::KeyMove;
    use crate::settings::Settings;

    fn dragged(owner: MenuOwner) -> DraggedRow {
        DraggedRow {
            owner,
            label: gpui::SharedString::default(),
            glyph: None,
            hidden: false,
        }
    }

    /// The owners of the rows of `kind`'s menu, the icon row aside.
    fn owners(kind: MenuKind, s: &Settings) -> Vec<Option<MenuOwner>> {
        menu_sample(kind, s)
            .iter()
            .filter(|shown| !matches!(shown, Shown::Icons(_)))
            .map(super::owner_of)
            .collect()
    }

    fn at(kind: MenuKind, s: &Settings, owner: &MenuOwner) -> usize {
        owners(kind, s)
            .iter()
            .position(|o| o.as_ref() == Some(owner))
            .unwrap()
    }

    /// Let go between two rows, a row goes right after the upper one, in this menu and in the
    /// others' order (#1431).
    #[test]
    fn a_row_dropped_goes_right_after_the_one_above() {
        let mut s = Settings::default();
        let copy_path = MenuOwner::Entry("copy_path");
        let open = MenuOwner::Entry("open");
        let below_open = at(MenuKind::File, &s, &open) + 1;
        let shown = menu_sample(MenuKind::File, &s);
        drop_row(&mut s, &shown, &dragged(copy_path.clone()), below_open);
        // Right after Open's rows ("Open as folder" goes with Open).
        let file = owners(MenuKind::File, &s);
        let moved = at(MenuKind::File, &s, &copy_path);
        assert_eq!(file[moved - 1], Some(open.clone()), "{file:?}");
        // A folder's menu: right under Open too, before "Open in new tab".
        let folder = owners(MenuKind::Folder, &s);
        let open = at(MenuKind::Folder, &s, &open);
        assert_eq!(folder[open + 1], Some(copy_path));
        assert!(!s.menu_layout.is_empty());
    }

    /// Let go between "Open" and "Open as folder", which move as one, a row lands below both, where
    /// the line is drawn.
    #[test]
    fn a_row_lands_below_rows_that_move_as_one() {
        let mut s = Settings::default();
        let shown = menu_sample(MenuKind::File, &s);
        let rows = super::rows_of(&shown);
        assert_eq!(super::landing(&rows, 0), 0, "above Open");
        assert_eq!(super::landing(&rows, 1), 2);
        assert_eq!(super::landing(&rows, 2), 2);
        assert_eq!(super::landing(&rows, rows.len()), rows.len());
        let properties = MenuOwner::Entry("properties");
        drop_row(&mut s, &shown, &dragged(properties.clone()), 1);
        assert_eq!(at(MenuKind::File, &s, &properties), 2);
    }

    /// Dropped into the box, an entry is turned off and a pinned command unpinned; one that
    /// can't be turned off stays.
    #[test]
    fn the_box_takes_what_can_go() {
        let mut s = Settings {
            menu_pinned: vec!["Alpha".into()],
            ..Settings::default()
        };
        drop_hidden(&mut s, &dragged(MenuOwner::Entry("shelf")));
        assert_eq!(s.menu_hidden, ["shelf"]);
        drop_hidden(&mut s, &dragged(MenuOwner::Entry("open")));
        assert_eq!(s.menu_hidden, ["shelf"], "Open can't be turned off");
        drop_hidden(&mut s, &dragged(MenuOwner::Pin("Alpha".into())));
        assert!(s.menu_pinned.is_empty());
    }

    /// Shift+Alt with the arrows moves a row one place among the menu's rows; a line added shows
    /// and moves the same way.
    #[test]
    fn rows_and_lines_move_by_key() {
        let mut s = Settings::default();
        let shelf = MenuOwner::Entry("shelf");
        let was = at(MenuKind::File, &s, &shelf);
        let shown = menu_sample(MenuKind::File, &s);
        let (place, _) = move_by_key(&mut s, &shown, &shelf, KeyMove::First).unwrap();
        assert_eq!(place, 0);
        assert_eq!(at(MenuKind::File, &s, &shelf), 0);
        assert_ne!(was, 0);
        let lines = |s: &Settings| {
            owners(MenuKind::File, s)
                .iter()
                .filter(|o| matches!(o, Some(MenuOwner::Line(_))))
                .count()
        };
        let before = lines(&s);
        let shown = menu_sample(MenuKind::File, &s);
        add_line(&mut s, &shown);
        assert_eq!(lines(&s), before + 1);
    }
}
