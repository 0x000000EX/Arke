//! GPUI tests: drops on a shortcut, which is the folder it leads to (#1786).

use super::*;

use gpui::{Modifiers, MouseButton, Pixels, Point, point, px};

/// A pane on `C:\d`, which holds the shortcut `go.lnk` (the first row), leading to `target` (a
/// folder if `is_dir`), and the file `x.txt`. There are also the folder `C:\target` and the file
/// `C:\tools\tool.exe`.
fn with_shortcut<'a>(
    cx: &'a mut TestAppContext,
    target: &str,
    is_dir: bool,
) -> (Arc<FakeShell>, Entity<Explorer>, &'a mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\d", vec![file("go.lnk", 1), file("x.txt", 1)]);
    fs.insert_dir(r"C:\target", vec![]);
    fs.insert_dir(r"C:\tools", vec![file("tool.exe", 1)]);
    let shell = Arc::new(FakeShell::default());
    shell
        .shortcuts
        .lock()
        .push((PathBuf::from(r"C:\d\go.lnk"), PathBuf::from(target), is_dir));
    let (view, cx) = setup(cx, fs, Arc::clone(&shell), r"C:\d");
    wait_until(cx, &view, "load", loaded(r"C:\d"));
    cx.run_until_parked();
    (shell, view, cx)
}

/// The middle of what is drawn as `selector`.
fn middle(cx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} should be drawn"))
        .center()
}

/// Presses on `from`, picks up what is there and rests over `to` with `keys` held. Returns where
/// the pointer is.
fn drag_over(
    cx: &mut VisualTestContext,
    from: Point<Pixels>,
    to: Point<Pixels>,
    keys: Modifiers,
) -> Point<Pixels> {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        from + point(px(30.), px(4.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(to, MouseButton::Left, keys);
    let over = to + point(px(1.), px(0.));
    cx.simulate_mouse_move(over, MouseButton::Left, keys);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| cx.has_active_drag()), "the drag started");
    over
}

/// Drags `x.txt` over the shortcut.
fn drag_x_over_shortcut(cx: &mut VisualTestContext, keys: Modifiers) -> Point<Pixels> {
    // On its name: the row's blank space would draw a marquee (#917).
    let (x, link) = (middle(cx, "name:x.txt"), middle(cx, "row-0"));
    drag_over(cx, x, link, keys)
}

/// A file let go on a shortcut to a folder moves into that folder, as in File Explorer; it isn't
/// opened "with" the shortcut, which only opened the folder.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn a_file_dropped_on_a_shortcut_to_a_folder_moves_into_it(cx: &mut TestAppContext) {
    let (shell, _view, cx) = with_shortcut(cx, r"C:\target", true);
    let over = drag_x_over_shortcut(cx, Modifiers::none());
    cx.simulate_mouse_up(over, MouseButton::Left, Modifiers::none());
    wait_shell_in(cx, "what the drop does", || {
        !shell.ops().is_empty() || !shell.programs_run.lock().is_empty()
    });
    assert_eq!(
        shell.ops(),
        [FileOp::Move {
            sources: vec![PathBuf::from(r"C:\d\x.txt")],
            dest: PathBuf::from(r"C:\target"),
        }],
        "into the folder the shortcut leads to"
    );
    assert!(shell.programs_run.lock().is_empty(), "nothing is opened");
}
