//! Arke: the style flags of an ordinary window.
//!
//! Kept apart from `WindowsWindow::new` so a test can read them.

use windows::Win32::UI::WindowsAndMessaging::{
    WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

/// The style of a window that is not a popup: its frame and the buttons it may have.
/// `hide_title_bar`: the app draws the title bar itself.
pub(crate) fn normal_window_style(
    is_dialog: bool,
    _hide_title_bar: bool,
    resizable: bool,
    minimizable: bool,
) -> WINDOW_STYLE {
    let mut style = WS_SYSMENU;
    if resizable {
        style |= WS_THICKFRAME | WS_MAXIMIZEBOX;
    }
    if minimizable {
        style |= WS_MINIMIZEBOX;
    }
    if is_dialog {
        style |= WS_POPUP | WS_CAPTION;
    }
    style
}

#[cfg(test)]
mod tests {
    use super::normal_window_style;
    use windows::Win32::UI::WindowsAndMessaging::{
        WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
        WS_THICKFRAME,
    };

    fn has(style: WINDOW_STYLE, flag: WINDOW_STYLE) -> bool {
        style.0 & flag.0 == flag.0
    }

    #[test]
    fn a_window_that_draws_its_own_title_bar_has_no_system_menu_style() {
        // With the style, tools that extend the frame into the client area make DWM draw the
        // standard caption buttons over the app's own.
        let style = normal_window_style(false, true, true, true);
        assert!(
            !has(style, WS_SYSMENU),
            "a window with its own title bar must not be made with WS_SYSMENU"
        );
    }

    #[test]
    fn a_system_title_bar_and_a_dialog_keep_the_system_menu_style() {
        assert!(has(normal_window_style(false, false, true, true), WS_SYSMENU));
        assert!(has(normal_window_style(true, true, true, true), WS_SYSMENU));
        assert!(has(normal_window_style(true, false, false, false), WS_SYSMENU));
    }

    #[test]
    fn the_rest_of_the_frame_does_not_depend_on_the_system_menu_style() {
        let both = normal_window_style(false, true, true, true);
        assert!(has(both, WS_THICKFRAME) && has(both, WS_MAXIMIZEBOX) && has(both, WS_MINIMIZEBOX));
        assert!(!has(both, WS_CAPTION) && !has(both, WS_POPUP));

        let neither = normal_window_style(false, true, false, false);
        assert!(!has(neither, WS_THICKFRAME) && !has(neither, WS_MAXIMIZEBOX));
        assert!(!has(neither, WS_MINIMIZEBOX));

        let dialog = normal_window_style(true, true, false, false);
        assert!(has(dialog, WS_POPUP) && has(dialog, WS_CAPTION));
    }
}
