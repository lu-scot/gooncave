use makepad_widgets::{makepad_platform::file_dialogs::FileDialog, Cx};

pub(crate) fn select(cx: &mut Cx, dialog: FileDialog) {
    #[cfg(target_os = "linux")]
    if linux::in_flatpak() {
        linux::start(dialog, false);
        return;
    }
    cx.open_select_file_dialog(dialog);
}

pub(crate) fn save(cx: &mut Cx, dialog: FileDialog) {
    #[cfg(target_os = "linux")]
    if linux::in_flatpak() {
        linux::start(dialog, true);
        return;
    }
    cx.open_save_file_dialog(dialog);
}

#[cfg(target_os = "linux")]
pub(crate) fn portal_document(path: &std::path::Path) -> bool {
    use std::path::{Component, PathBuf};

    linux::in_flatpak()
        && std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .and_then(|root| path.strip_prefix(root.join("doc")).ok())
            .is_some_and(|relative| {
                let mut parts = relative.components();
                matches!(parts.next(), Some(Component::Normal(_)))
                    && matches!(parts.next(), Some(Component::Normal(_)))
                    && parts.next().is_none()
            })
}

#[derive(Debug)]
pub(crate) struct PickerError(pub String);

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use glib::prelude::ObjectExt;
    use glib::{
        variant::{ObjectPath, ToVariant},
        MainContext, MainLoop, Variant, VariantDict,
    };
    use gtk::{gio, glib};
    use makepad_widgets::makepad_platform::file_dialogs::FileDialogAction;
    use std::{
        cell::RefCell,
        collections::HashMap,
        path::PathBuf,
        rc::Rc,
        sync::atomic::{AtomicBool, Ordering},
    };

    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const OBJECT: &str = "/org/freedesktop/portal/desktop";
    static PICKING: AtomicBool = AtomicBool::new(false);

    pub(super) fn in_flatpak() -> bool {
        std::path::Path::new("/.flatpak-info").is_file()
    }

    pub(super) fn start(dialog: FileDialog, save: bool) {
        let id = dialog.id;
        let cancelled = move || {
            if save {
                FileDialogAction::SaveFileCancelled { id }
            } else {
                FileDialogAction::FileCancelled { id }
            }
        };
        if PICKING.swap(true, Ordering::AcqRel) {
            Cx::post_action(cancelled());
            Cx::post_action(PickerError(
                "Close the open file picker before opening another.".into(),
            ));
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("file-chooser".into())
            .spawn(move || {
                let paths = pick(dialog, save);
                PICKING.store(false, Ordering::Release);
                let action = match paths {
                    Ok(paths) if save => paths.into_iter().next().map_or_else(cancelled, |path| {
                        FileDialogAction::SaveFileSelected { id, path }
                    }),
                    Ok(paths) if !paths.is_empty() => FileDialogAction::FileSelected { id, paths },
                    Ok(_) => cancelled(),
                    Err(error) => {
                        gooncave_core::eprintln!("[developer] File picker failed: {error}");
                        Cx::post_action(PickerError(
                            "Could not open the file picker. Try opening the app again.".into(),
                        ));
                        cancelled()
                    }
                };
                Cx::post_action(action);
            });
        if let Err(error) = spawned {
            PICKING.store(false, Ordering::Release);
            gooncave_core::eprintln!("[developer] Could not start file picker: {error}");
            Cx::post_action(cancelled());
            Cx::post_action(PickerError("Could not start the file picker.".into()));
        }
    }

    fn pick(dialog: FileDialog, save: bool) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
        let context = MainContext::new();
        context.with_thread_default(|| {
            let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
            let sender = bus.unique_name().ok_or("Session bus has no unique name")?;
            let sender = sender.trim_start_matches(':').replace('.', "_");
            let token = format!("gooncave_{}", glib::uuid_string_random().replace('-', "_"));
            let expected = format!("{OBJECT}/request/{sender}/{token}");
            let options = VariantDict::new(None);
            options.insert_value("handle_token", &token.to_variant());
            if save {
                if let Some(name) = dialog.filename {
                    options.insert_value("current_name", &name.to_variant());
                }
            } else {
                options.insert_value("multiple", &dialog.multiple.to_variant());
            }
            if !dialog.filters.is_empty() {
                let filters: Vec<_> = dialog
                    .filters
                    .into_iter()
                    .map(|filter| {
                        let patterns: Vec<_> = filter
                            .extensions
                            .into_iter()
                            .map(|extension| (0_u32, format!("*.{extension}")))
                            .collect();
                        (filter.description, patterns)
                    })
                    .collect();
                options.insert_value("filters", &filters.to_variant());
            }

            let result = Rc::new(RefCell::new(None));
            let handle = Rc::new(RefCell::new(expected));
            let wait = MainLoop::new(Some(&context), false);
            let subscription = bus.signal_subscribe(
                Some(PORTAL),
                Some("org.freedesktop.portal.Request"),
                Some("Response"),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                {
                    let result = result.clone();
                    let handle = handle.clone();
                    let wait = wait.clone();
                    move |_, _, path, _, _, args| {
                        if path == handle.borrow().as_str() {
                            *result.borrow_mut() = Some(decode_reply(args));
                            wait.quit();
                        }
                    }
                },
            );
            let closed = bus.connect_closed({
                let wait = wait.clone();
                move |_, _, _| wait.quit()
            });
            let parameters = Variant::tuple_from_iter([
                "".to_variant(),
                dialog.title.unwrap_or_default().to_variant(),
                options.end(),
            ]);
            let answer = bus.call_sync(
                Some(PORTAL),
                OBJECT,
                "org.freedesktop.portal.FileChooser",
                if save { "SaveFile" } else { "OpenFile" },
                Some(&parameters),
                None,
                gio::DBusCallFlags::NONE,
                10_000,
                gio::Cancellable::NONE,
            );
            let paths = match answer {
                Ok(reply) => match reply.get::<(ObjectPath,)>() {
                    Some((path,)) => {
                        *handle.borrow_mut() = path.to_string();
                        if !bus.is_closed() {
                            wait.run();
                        }
                        result
                            .borrow_mut()
                            .take()
                            .unwrap_or_else(|| Err("File chooser connection closed".into()))
                    }
                    None => Err("Invalid file chooser handle".into()),
                },
                Err(error) => Err(error.into()),
            };
            bus.signal_unsubscribe(subscription);
            bus.disconnect(closed);
            paths
        })?
    }

    fn decode_reply(args: &Variant) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
        let (response, fields) = args
            .get::<(u32, HashMap<String, Variant>)>()
            .ok_or("Invalid file chooser response")?;
        match response {
            0 => fields
                .get("uris")
                .and_then(Variant::get::<Vec<String>>)
                .ok_or_else(|| "No paths in file chooser response".into())
                .and_then(|uris| {
                    uris.into_iter()
                        .map(|uri| {
                            url::Url::parse(&uri)?
                                .to_file_path()
                                .map_err(|_| "File chooser returned a non-local file".into())
                        })
                        .collect()
                }),
            1 => Ok(Vec::new()),
            _ => Err("Desktop portal could not complete the file selection".into()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn chooser_returns_local_paths_and_reports_cancel_or_failure() {
            let fields = |uri: &str| HashMap::from([("uris".to_string(), vec![uri].to_variant())]);
            let selected =
                decode_reply(&(0_u32, fields("file:///tmp/one%20picture.webp")).to_variant())
                    .unwrap();
            assert_eq!(selected, [PathBuf::from("/tmp/one picture.webp")]);
            let empty = HashMap::<String, Variant>::new();
            assert!(decode_reply(&(1_u32, &empty).to_variant())
                .unwrap()
                .is_empty());
            assert!(decode_reply(&(2_u32, &empty).to_variant()).is_err());
            assert!(
                decode_reply(&(0_u32, fields("https://example.test/one.webp")).to_variant())
                    .is_err()
            );
        }
    }
}
