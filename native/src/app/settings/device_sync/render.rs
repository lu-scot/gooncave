use super::*;

impl Gallery {
    pub(in crate::app::settings) fn draw_device_sync(
        &mut self,
        cx: &mut Cx2d,
        mut at: Vec2d,
        width: f64,
    ) -> (f64, Vec<(Rect, Action)>) {
        use crate::app::accounts::list::Face;
        let colors = self.palette();
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, at, "Sync between devices");
        at.y += 32.;
        let mut state = std::mem::take(&mut self.settings.device_sync);
        state.fields = [None; 3];
        let mut controls = Vec::new();
        if let Some(snapshot) = &state.data {
            let target = &snapshot.target;
            if snapshot.google.waiting {
                let row = Rect {
                    pos: at,
                    size: dvec2(width, 124.),
                };
                self.draw_segment_with_state(cx, row, Face::Single, false, false);
                self.settings_paragraph(
                    cx,
                    at.x + 14.,
                    at.y + 13.,
                    width - 28.,
                    "Waiting for your Google sign-in",
                    colors.foreground,
                );
                self.settings_paragraph(
                    cx,
                    at.x + 14.,
                    at.y + 37.,
                    width - 28.,
                    &google_waiting_text(state.google_url.is_some(), target.connected()),
                    colors.muted_foreground,
                );
                let mut pos = at + dvec2(14., 82.);
                if state.google_url.is_some() {
                    let button = self.sync_button(cx, pos, "Open the page again", true);
                    controls.push((button, Action::ReopenGoogle));
                    pos.x += button.size.x + 8.;
                }
                let cancel = self.sync_button(cx, pos, "Cancel", !state.busy);
                if !state.busy {
                    controls.push((cancel, Action::CancelGoogle));
                }
                at.y += row.size.y + 8.;
            } else if let Some(draft) = &state.draft {
                let side_by_side = width >= 580.;
                let row = Rect {
                    pos: at,
                    size: dvec2(width, if side_by_side { 214. } else { 275. }),
                };
                self.draw_segment_with_state(cx, row, Face::Single, false, false);
                let x = at.x + 14.;
                let field_width = (width - 28.).max(1.);
                let half = (field_width - 12.) * 0.5;
                self.bar_text.color = Vec4f::from_u32(colors.foreground);
                self.bar_text
                    .draw_abs(cx, dvec2(x, at.y + 13.), "WebDAV folder");
                for (i, label) in [
                    "Folder address",
                    "User name",
                    if target.has_password {
                        "Password · saved"
                    } else {
                        "Password"
                    },
                ]
                .into_iter()
                .enumerate()
                {
                    let split = side_by_side && i > 0;
                    let field_x = if split && i == 2 { x + half + 12. } else { x };
                    let field_y = at.y + 41. + if split { 61. } else { i as f64 * 61. };
                    let field_width = if split { half } else { field_width };
                    self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
                    self.info_value.draw_abs(cx, dvec2(field_x, field_y), label);
                    let field = Rect {
                        pos: dvec2(field_x, field_y + 20.),
                        size: dvec2(field_width, 33.),
                    };
                    self.pill(cx, field, colors.outline);
                    self.pill(
                        cx,
                        Rect {
                            pos: field.pos + dvec2(1., 1.),
                            size: field.size - dvec2(2., 2.),
                        },
                        colors.page,
                    );
                    if state.confirm.is_none() {
                        state.fields[i] = Some(field);
                    }
                }
                let mut pos = dvec2(x, at.y + row.size.y - 44.);
                let label = if state.busy {
                    "Checking the folder…"
                } else if target.url.is_some() {
                    "Save and sync"
                } else {
                    "Connect folder"
                };
                for (label, action, enabled) in [
                    (
                        label,
                        Action::Submit,
                        !state.busy && !draft.url.trim().is_empty(),
                    ),
                    ("Cancel", Action::Cancel, !state.busy),
                ] {
                    let button = self.sync_button(cx, pos, label, enabled);
                    pos.x += button.size.x + 8.;
                    if enabled {
                        controls.push((button, action));
                    }
                }
                at.y += row.size.y + 8.;
            } else if !target.connected() || state.choosing {
                let first = "Choose where your devices meet. You can change it later.";
                let second = "Your devices share tags, stars, favorites, read marks, sources and settings. Passwords and keys stay on each device.";
                let text_width = width - 28.;
                let mut lines = |cx: &mut Cx2d, text: &str| {
                    crate::app::chrome::notice_lines(text, text_width, |line| {
                        crate::app::tags::measure(cx, &mut self.empty_label, line)
                    })
                    .len() as f64
                        * 18.
                };
                let card = (11. + lines(cx, first) + 4. + lines(cx, second) + 12.).max(101.);
                let row = Rect {
                    pos: at,
                    size: dvec2(width, card),
                };
                self.draw_segment_with_state(cx, row, Face::Single, false, false);
                let first_height = self.settings_paragraph(
                    cx,
                    at.x + 14.,
                    at.y + 11.,
                    text_width,
                    first,
                    colors.foreground,
                );
                self.settings_paragraph(
                    cx,
                    at.x + 14.,
                    at.y + 11. + first_height + 4.,
                    text_width,
                    second,
                    colors.muted_foreground,
                );
                at.y += row.size.y + 3.;
                for (index, (title, hint)) in [
                    (
                        "Google Drive",
                        if target.google_available {
                            "Sign in with your Google account"
                        } else {
                            "This build of GoonCave cannot sign in to Google. The released app can."
                        },
                    ),
                    ("WebDAV folder", "Nextcloud or your own server"),
                ]
                .into_iter()
                .enumerate()
                {
                    let released = index == 0 && !target.google_available;
                    let text_width = width - 58.;
                    let hint_lines = if released {
                        crate::app::chrome::notice_lines(hint, text_width, |line| {
                            crate::app::tags::measure(cx, &mut self.empty_label, line)
                        })
                        .len() as f64
                    } else {
                        1.
                    };
                    let height = if released {
                        77. + hint_lines * 18.
                    } else {
                        60.
                    };
                    let row = Rect {
                        pos: at,
                        size: dvec2(width, height),
                    };
                    self.draw_segment_with_state(cx, row, Face::stacked(index, 2), false, false);
                    let icon = if index == 0 {
                        &mut self.sync_upload_icon
                    } else {
                        &mut self.folder_icon
                    };
                    crate::app::chrome::glyph(
                        cx,
                        icon,
                        at + dvec2(14., 20.),
                        20.,
                        colors.muted_foreground,
                    );
                    self.bar_text.color = Vec4f::from_u32(colors.foreground);
                    self.bar_text.draw_abs(cx, at + dvec2(44., 11.), title);
                    if released {
                        let end = self.settings_paragraph(
                            cx,
                            at.x + 44.,
                            at.y + 33.,
                            text_width,
                            hint,
                            colors.muted_foreground,
                        );
                        let button = self.sync_button(
                            cx,
                            at + dvec2(44., 33. + end + 4.),
                            "Get the released app",
                            true,
                        );
                        controls.push((button, Action::ReleasedApp));
                    } else {
                        self.settings_paragraph(
                            cx,
                            at.x + 44.,
                            at.y + 33.,
                            text_width,
                            hint,
                            colors.muted_foreground,
                        );
                    }
                    if index == 1 {
                        controls.push((row, Action::Webdav));
                    } else if target.google_available {
                        controls.push((row, Action::Google));
                    }
                    at.y += height + 2.;
                }
                if target.connected() {
                    let button =
                        self.sync_button(cx, at + dvec2(0., 4.), "Keep the current folder", true);
                    controls.push((button, Action::Keep));
                    at.y += 40.;
                }
            } else {
                let x = at.x + 14.;
                let available = (width - 28.).max(1.);
                let title = if target.google_account.is_some() {
                    "Google Drive"
                } else {
                    "WebDAV folder"
                };
                let mut address = target
                    .google_account
                    .clone()
                    .or(target.url.clone())
                    .unwrap_or_default();
                if let Some(user) = target.username.as_deref().filter(|name| !name.is_empty()) {
                    address.push_str(" · ");
                    address.push_str(user);
                }
                let status = &snapshot.status;
                let label = status_line(status, chrono::Local::now());
                let shared = "Your devices share tags, stars, favorites, read marks, sources and settings. Passwords and keys stay on each device. The folder also keeps the last 14 daily backups.";
                let mut wrap = |text| {
                    crate::app::chrome::notice_lines(text, available, |line| {
                        crate::app::tags::measure(cx, &mut self.empty_label, line)
                    })
                };
                let address_lines = wrap(&address);
                let status_lines = wrap(&label);
                let shared_lines = wrap(shared);
                let mut buttons = Vec::new();
                let mut pos = dvec2(
                    x,
                    at.y + 44. + (address_lines.len() + status_lines.len()) as f64 * 18.,
                );
                for (text, action, enabled) in [
                    (
                        if status.state == "error" {
                            "Try again now"
                        } else {
                            "Sync now"
                        },
                        Action::Sync,
                        !state.busy && status.state != "syncing",
                    ),
                    ("Change", Action::Choose, !state.busy),
                    ("Disconnect", Action::Disconnect, !state.busy),
                ] {
                    let button_width =
                        crate::app::tags::measure(cx, &mut self.empty_label, text) + 22.;
                    if pos.x > x && pos.x + button_width > x + available {
                        pos.x = x;
                        pos.y += 39.;
                    }
                    buttons.push((pos, text, action, enabled));
                    pos.x += button_width + 8.;
                }
                let footer = pos.y + 44.;
                let row = Rect {
                    pos: at,
                    size: dvec2(width, footer + shared_lines.len() as f64 * 18. + 10. - at.y),
                };
                self.draw_segment_with_state(cx, row, Face::Single, false, false);
                self.bar_text.color = Vec4f::from_u32(colors.foreground);
                self.bar_text.draw_abs(cx, dvec2(x, at.y + 12.), title);
                let mut y = at.y + 34.;
                let old = self.empty_label.color;
                for (lines, color) in [
                    (address_lines, colors.foreground),
                    (
                        status_lines,
                        if status.error.is_some() {
                            colors.destructive
                        } else {
                            colors.muted_foreground
                        },
                    ),
                ] {
                    self.empty_label.color = Vec4f::from_u32(color);
                    for line in lines {
                        self.empty_label.draw_abs(cx, dvec2(x, y), line);
                        y += 18.;
                    }
                }
                for (pos, text, action, enabled) in buttons {
                    let button = self.sync_button(cx, pos, text, enabled);
                    if enabled {
                        controls.push((button, action));
                    }
                }
                self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
                for (i, line) in shared_lines.iter().enumerate() {
                    self.empty_label
                        .draw_abs(cx, dvec2(x, footer + i as f64 * 18.), line);
                }
                self.empty_label.color = old;
                at.y += row.size.y + 8.;
            }
        } else if state.error.is_none() {
            at.y += self.settings_paragraph(
                cx,
                at.x,
                at.y,
                width,
                "Looking for your sync folder…",
                colors.muted_foreground,
            );
        }
        if let Some(error) = &state.error {
            if state.data.is_none() {
                let text = format!("Sync settings could not be loaded: {error}");
                at.y += self.settings_paragraph(cx, at.x, at.y, width, &text, colors.destructive);
                let button = self.sync_button(
                    cx,
                    at + dvec2(0., 4.),
                    "Load sync settings again",
                    !state.busy,
                );
                controls.push((button, Action::Reload));
                at.y += 40.;
            } else {
                at.y += self.settings_paragraph(cx, at.x, at.y, width, error, colors.destructive);
            }
        }
        self.settings.device_sync = state;
        (at.y + 20., controls)
    }

    fn sync_button(&mut self, cx: &mut Cx2d, pos: Vec2d, text: &str, enabled: bool) -> Rect {
        let colors = self.palette();
        let width = crate::app::tags::measure(cx, &mut self.empty_label, text) + 22.;
        let button = Rect {
            pos,
            size: dvec2(width, 32.),
        };
        self.pill(cx, button, colors.button);
        self.settings_button_label(
            cx,
            button,
            text,
            if enabled {
                colors.foreground
            } else {
                colors.muted_foreground
            },
        );
        button
    }
}

fn status_line(status: &Status, now: chrono::DateTime<chrono::Local>) -> String {
    if status.state == "syncing" {
        return "Syncing with the folder…".into();
    }
    if status.state == "error" {
        return "The last sync did not finish. GoonCave tries again every minute.".into();
    }
    let Some(when) = status
        .last_sync_at
        .as_deref()
        .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
    else {
        return "Waiting for the first sync.".into();
    };
    let when = when.with_timezone(&chrono::Local);
    if when.date_naive() == now.date_naive() {
        format!("Synced today, {}", when.format("%-I:%M %p"))
    } else {
        format!("Synced {}", when.format("%b %-d, %Y, %-I:%M %p"))
    }
}

fn google_waiting_text(in_browser: bool, connected: bool) -> String {
    let mut text = if in_browser {
        "Finish the sign-in in your browser, then come back here."
    } else {
        "Finish the sign-in on Google's page."
    }
    .to_owned();
    if connected {
        text.push_str(" Your current folder stays connected until then.");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: &str, last_sync_at: Option<&str>) -> Status {
        Status {
            state: state.into(),
            last_sync_at: last_sync_at.map(Into::into),
            error: None,
        }
    }

    #[test]
    fn status_line_matches_the_react_wording() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-29T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Local);
        assert_eq!(
            status_line(&status("syncing", None), now),
            "Syncing with the folder…"
        );
        assert_eq!(
            status_line(&status("error", None), now),
            "The last sync did not finish. GoonCave tries again every minute."
        );
        assert_eq!(
            status_line(&status("idle", None), now),
            "Waiting for the first sync."
        );
        let today = status_line(&status("idle", Some("2026-12-29T12:00:00Z")), now);
        assert!(today.starts_with("Synced today, "), "{today}");
        let earlier = status_line(&status("idle", Some("2026-12-28T12:00:00Z")), now);
        assert!(earlier.starts_with("Synced Dec 28, 2026, "), "{earlier}");
    }

    #[test]
    fn folder_change_and_google_waiting_text_match_the_react_wording() {
        assert_eq!(
            folder_change_message(1, true),
            "1 file is only in the folder you use now. If you connect another folder, it leaves the Gallery. To keep it, turn on Keep every file on this device first and wait for the download."
        );
        assert_eq!(
            folder_change_message(3, false),
            "3 files are only in the folder you used last. If you connect another folder, they leave the Gallery. To keep them, turn on Keep every file on this device first and wait for the download."
        );
        assert_eq!(
            google_waiting_text(true, true),
            "Finish the sign-in in your browser, then come back here. Your current folder stays connected until then."
        );
        assert_eq!(
            google_waiting_text(false, false),
            "Finish the sign-in on Google's page."
        );
    }
}
