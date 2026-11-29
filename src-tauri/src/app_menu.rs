//! macOS menu bar in the UI language. Tauri's default menu is English
//! only; this one uses the system items (they keep their native actions
//! and shortcuts) with labels from the message catalogs, and is rebuilt
//! when the language changes.

const APP: &str = "NodeTalk";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Fullscreen,
    Minimize,
    Zoom,
    CloseWindow,
    Separator,
}

/// Submenu title key (`None`: the application menu, titled by the app)
/// and its items, in the order of the standard macOS menu bar.
pub const LAYOUT: &[(Option<&str>, &[Item])] = {
    use Item::*;
    &[
        (
            None,
            &[
                About, Separator, Services, Separator, Hide, HideOthers, ShowAll, Separator, Quit,
            ],
        ),
        (
            Some("mac_menu.edit"),
            &[Undo, Redo, Separator, Cut, Copy, Paste, SelectAll],
        ),
        (Some("mac_menu.view"), &[Fullscreen]),
        (
            Some("mac_menu.window"),
            &[Minimize, Zoom, Separator, CloseWindow],
        ),
    ]
};

/// The Window menu also lists open windows (`NSApp.windowsMenu`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const WINDOWS_MENU: &str = "mac_menu.window";

fn key(item: Item) -> Option<&'static str> {
    use Item::*;
    Some(match item {
        About => "mac_menu.about",
        Services => "mac_menu.services",
        Hide => "mac_menu.hide",
        HideOthers => "mac_menu.hide_others",
        ShowAll => "mac_menu.show_all",
        Quit => "mac_menu.quit",
        Undo => "mac_menu.undo",
        Redo => "mac_menu.redo",
        Cut => "mac_menu.cut",
        Copy => "mac_menu.copy",
        Paste => "mac_menu.paste",
        SelectAll => "mac_menu.select_all",
        Fullscreen => "mac_menu.fullscreen",
        Minimize => "mac_menu.minimize",
        Zoom => "mac_menu.zoom",
        CloseWindow => "mac_menu.close_window",
        Separator => return None,
    })
}

/// Label of a menu item (`None` for a separator).
pub fn label(locale: &str, item: Item) -> Option<String> {
    key(item).map(|k| crate::i18n::tr(locale, k, &[("app", APP.to_owned())]))
}

/// Title of a submenu.
pub fn title(locale: &str, key: Option<&str>) -> String {
    key.map_or_else(|| APP.to_owned(), |k| crate::i18n::tr(locale, k, &[]))
}

#[cfg(all(target_os = "macos", not(test)))]
pub fn apply(app: &tauri::AppHandle<tauri::Wry>, locale: &str) -> tauri::Result<()> {
    use tauri::menu::{AboutMetadata, Menu, PredefinedMenuItem as P, Submenu};
    let menu = Menu::new(app)?;
    for (key, items) in LAYOUT {
        let sub = Submenu::new(app, title(locale, *key), true)?;
        for &item in *items {
            let text = label(locale, item);
            let t = text.as_deref();
            let entry = match item {
                Item::Separator => P::separator(app)?,
                Item::About => P::about(
                    app,
                    t,
                    Some(AboutMetadata {
                        name: Some(APP.to_owned()),
                        version: Some(app.package_info().version.to_string()),
                        ..Default::default()
                    }),
                )?,
                Item::Services => P::services(app, t)?,
                Item::Hide => P::hide(app, t)?,
                Item::HideOthers => P::hide_others(app, t)?,
                Item::ShowAll => P::show_all(app, t)?,
                Item::Quit => P::quit(app, t)?,
                Item::Undo => P::undo(app, t)?,
                Item::Redo => P::redo(app, t)?,
                Item::Cut => P::cut(app, t)?,
                Item::Copy => P::copy(app, t)?,
                Item::Paste => P::paste(app, t)?,
                Item::SelectAll => P::select_all(app, t)?,
                Item::Fullscreen => P::fullscreen(app, t)?,
                Item::Minimize => P::minimize(app, t)?,
                Item::Zoom => P::maximize(app, t)?,
                Item::CloseWindow => P::close_window(app, t)?,
            };
            sub.append(&entry)?;
        }
        if *key == Some(WINDOWS_MENU) {
            sub.set_as_windows_menu_for_nsapp()?;
        }
        menu.append(&sub)?;
    }
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> impl Iterator<Item = Item> {
        LAYOUT.iter().flat_map(|(_, items)| items.iter().copied())
    }

    #[test]
    fn every_item_and_title_is_translated() {
        for item in items().filter(|i| *i != Item::Separator) {
            let en = label("en", item).unwrap();
            let ru = label("ru", item).unwrap();
            assert!(
                !en.starts_with("mac_menu."),
                "{item:?} has no English label"
            );
            assert_ne!(en, ru, "{item:?} has no Russian label");
        }
        for (key, _) in LAYOUT.iter().filter(|(k, _)| k.is_some()) {
            assert_ne!(title("en", *key), title("ru", *key));
        }
        assert_eq!(label("en", Item::Separator), None);
    }

    #[test]
    fn labels_name_the_app_and_follow_macos_wording() {
        assert_eq!(label("en", Item::Quit).unwrap(), "Quit NodeTalk");
        assert_eq!(label("ru", Item::Quit).unwrap(), "Завершить NodeTalk");
        assert_eq!(label("ru", Item::Hide).unwrap(), "Скрыть NodeTalk");
        assert_eq!(title("ru", None), "NodeTalk");
        assert_eq!(title("ru", Some(WINDOWS_MENU)), "Окно");
    }
}
