//! What a Mac needs beyond the shared code: a menu bar, and typing that leaves SQL alone.

use tauri::menu::{AboutMetadata, Menu, PredefinedMenuItem as Item, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Runtime};

/// Tauri's default Mac menu, minus its two *Close Window* items. Those own Command+W, which
/// here closes a query tab; pressed with the focus outside the page, or once too often, it
/// would close the only window and quit the app.
///
/// The Edit menu has to exist: without it Command+C, V, X, A and Z do nothing in text fields.
///
/// Compiled everywhere, used on macOS only, so a build on any system type-checks it.
pub fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..Default::default()
    };
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                info.name.clone(),
                true,
                &[
                    &Item::about(app, None, Some(about))?,
                    &Item::separator(app)?,
                    &Item::services(app, None)?,
                    &Item::separator(app)?,
                    &Item::hide(app, None)?,
                    &Item::hide_others(app, None)?,
                    &Item::separator(app)?,
                    &Item::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &Item::undo(app, None)?,
                    &Item::redo(app, None)?,
                    &Item::separator(app)?,
                    &Item::cut(app, None)?,
                    &Item::copy(app, None)?,
                    &Item::paste(app, None)?,
                    &Item::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(app, "View", true, &[&Item::fullscreen(app, None)?])?,
            &Submenu::with_id_and_items(
                app,
                WINDOW_SUBMENU_ID,
                "Window",
                true,
                &[&Item::minimize(app, None)?, &Item::maximize(app, None)?],
            )?,
        ],
    )
}

/// Turns off the system's "smart" punctuation for this app. WebKit follows the system
/// setting, which is on by default and can turn `--` into a dash and straight quotes into
/// curly ones: a comment or a string literal that PostgreSQL then rejects.
/// Must run before the first web view exists, because WebKit reads these once.
#[cfg(target_os = "macos")]
pub fn keep_typed_text() {
    use objc2_foundation::{NSString, NSUserDefaults};
    let defaults = NSUserDefaults::standardUserDefaults();
    for key in [
        "WebAutomaticDashSubstitutionEnabled",
        "WebAutomaticQuoteSubstitutionEnabled",
        "WebAutomaticTextReplacementEnabled",
        "WebAutomaticSpellingCorrectionEnabled",
    ] {
        defaults.setBool_forKey(false, &NSString::from_str(key));
    }
}
