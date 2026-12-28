use super::*;
use crate::app::chrome;
use crate::viewer::AXIS_THRESHOLD;

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

impl Gallery {
    pub(in crate::app) fn draw_update_dialog(&mut self, cx: &mut Cx2d, frame: Rect) {
        if !self.settings.update.notes {
            return;
        }
        let Some(update) = self.settings.update.checked.clone().filter(|u| u.newer) else {
            return;
        };
        let Some(version) = update.latest.as_deref() else {
            return;
        };
        let label_size = self.empty_label.text_style.font_size;
        let heading_size = self.chip_text.text_style.font_size;
        self.empty_label.text_style.font_size = 10.5;
        self.chip_text.text_style.font_size = 10.5;
        let colors = self.palette();
        let width = 512f64.min((frame.size.x - 32.).max(1.));
        let compact = frame.size.x < 640.;
        let inner = (width - 48.).max(1.);
        let notes = Panel::release_notes(&update);
        let mut lines = Vec::new();
        let mut full = 0.;
        let mut previous_list = false;
        for raw in notes.lines().filter(|line| !line.trim().is_empty()) {
            let raw = raw.trim();
            let heading = raw.starts_with("**") && raw.ends_with("**");
            let line = raw.replace("**", "").replace('`', "");
            let list = line.starts_with("- ") || line.starts_with("* ");
            let line = line
                .trim_start_matches("- ")
                .trim_start_matches("* ")
                .to_owned();
            if !lines.is_empty() {
                full += if list && previous_list { 6. } else { 8. };
            }
            let wrapped =
                chrome::notice_lines(&line, inner - if list { 18. } else { 0. }, |text| {
                    self.empty_label
                        .layout(cx, 0., 0., None, false, Align::default(), text)
                        .size_in_lpxs
                        .width as f64
                });
            for (index, text) in wrapped.into_iter().enumerate() {
                lines.push((
                    full,
                    if list && index == 0 { "• " } else { "" },
                    text.to_owned(),
                    list,
                    heading,
                ));
                full += 21.;
            }
            previous_list = list;
        }
        let install = app_update::install_state().ok().filter(|_| update.installs);
        let status = install.filter(|state| !matches!(state, Install::Idle));
        let footer = if status.is_some() {
            if compact {
                108.
            } else {
                72.
            }
        } else if compact {
            92.
        } else {
            40.
        };
        let body_height = full
            .min(frame.size.y * 0.5)
            .min(416.)
            .min((frame.size.y - 150. - footer).max(20.));
        let error_height = if self.settings.update.error.is_some() {
            26.
        } else {
            0.
        };
        let height = 24. + 24. + 8. + 18. + 16. + body_height + 16. + error_height + footer + 24.;
        let pos = frame.pos
            + dvec2(
                (frame.size.x - width) / 2.,
                (frame.size.y - height).max(0.) / 2.,
            );
        let panel = rect(pos, width, height);
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, frame);
        chrome::prompt::draw_panel(cx, &mut self.suggestion_surface, panel, colors);
        self.prompt_title.color = Vec4f::from_u32(colors.foreground);
        let title = format!("GoonCave {} is out", version.trim_start_matches('v'));
        let title_width = self
            .prompt_title
            .layout(cx, 0., 0., None, false, Align::default(), &title)
            .size_in_lpxs
            .width as f64;
        let title_x = if compact {
            ((width - title_width) / 2.).max(24.)
        } else {
            24.
        };
        self.prompt_title
            .draw_abs(cx, pos + dvec2(title_x, 22.), &title);
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        let current = format!("You have {}", update.current);
        let current_width = self
            .empty_label
            .layout(cx, 0., 0., None, false, Align::default(), &current)
            .size_in_lpxs
            .width as f64;
        self.empty_label.draw_abs(
            cx,
            pos + dvec2(
                if compact {
                    (width - current_width) / 2.
                } else {
                    24.
                },
                54.,
            ),
            &current,
        );
        let close = rect(pos + dvec2(width - 42., 8.), 36., 36.);
        chrome::glyph(
            cx,
            &mut self.close_icon,
            close.pos + dvec2(10., 10.),
            16.,
            colors.muted_foreground,
        );
        let body = rect(pos + dvec2(24., 88.), inner, body_height);
        let limit = (full - body_height).max(0.);
        let state = &mut self.settings.update;
        state.dialog_limit = limit;
        state.dialog_scroll = state.dialog_scroll.clamp(0., limit);
        state.dialog_body = Some(body);
        let offset = state.dialog_scroll;
        cx.push_clip_rect(body);
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        self.chip_text.color = Vec4f::from_u32(colors.foreground);
        for (top, prefix, text, list, heading) in &lines {
            let y = body.pos.y + top - offset;
            let indent = if *list { 16. } else { 0. };
            if !prefix.is_empty() {
                self.empty_label.draw_abs(cx, dvec2(body.pos.x, y), prefix);
            }
            if *heading {
                self.chip_text
                    .draw_abs(cx, dvec2(body.pos.x + indent, y), text);
            } else {
                self.empty_label
                    .draw_abs(cx, dvec2(body.pos.x + indent, y), text);
            }
        }
        cx.pop_clip_rect();
        let mut footer_y = body.pos.y + body_height + 16.;
        if error_height > 0. {
            self.empty_label.color = Vec4f::from_u32(colors.destructive);
            self.empty_label.draw_abs(
                cx,
                dvec2(body.pos.x, footer_y),
                "The update could not continue. Try again.",
            );
            footer_y += error_height;
        }
        let mut targets = vec![(body, Action::Notes), (close, Action::Back)];
        if let Some(status) = status {
            let message = match status {
                Install::Installing { percent } => format!("Updating: {percent}%"),
                Install::Ready => "Restart to use the installed version.".into(),
                Install::NotReadyYet => "The update is not out yet. Try again in a while.".into(),
                _ => "The update did not install.".into(),
            };
            self.empty_label.color = Vec4f::from_u32(colors.foreground);
            self.empty_label
                .draw_abs(cx, dvec2(body.pos.x, footer_y), &message);
            if let Install::Installing { percent } = status {
                let track = rect(dvec2(body.pos.x, footer_y + 26.), inner, 8.);
                self.pill(cx, track, colors.button);
                if percent > 0 {
                    self.pill(
                        cx,
                        rect(track.pos, inner * f64::from(percent.min(100)) / 100., 8.),
                        colors.primary,
                    );
                }
            } else {
                let button = rect(
                    dvec2(body.pos.x, footer_y + 26.),
                    if compact { inner } else { 100. },
                    36.,
                );
                let (label, action) = if status == Install::Ready {
                    ("Restart", Action::Restart)
                } else {
                    ("Try again", Action::Update)
                };
                self.pill(cx, button, colors.primary);
                self.settings_button_label(cx, button, label, colors.primary_foreground);
                targets.push((button, action));
                if status != Install::Ready {
                    let link = if compact {
                        rect(button.pos + dvec2(0., 40.), inner, 32.)
                    } else {
                        rect(button.pos + dvec2(108., 0.), 120., 36.)
                    };
                    self.pill(cx, link, colors.button);
                    self.settings_button_label(cx, link, "Open releases", colors.foreground);
                    targets.push((link, Action::Releases));
                }
            }
        } else {
            let primary = match Panel::release_action(&update) {
                Action::Update => ("Update", Action::Update),
                _ => ("Open releases", Action::Releases),
            };
            let primary_rect = if compact {
                rect(dvec2(body.pos.x, footer_y), inner, 36.)
            } else {
                rect(dvec2(pos.x + width - 144., footer_y), 120., 36.)
            };
            let cancel = if compact {
                rect(dvec2(body.pos.x, footer_y + 44.), inner, 36.)
            } else {
                rect(primary_rect.pos - dvec2(100., 0.), 92., 36.)
            };
            self.pill(cx, cancel, colors.button);
            self.settings_button_label(cx, cancel, "Not now", colors.foreground);
            self.pill(cx, primary_rect, colors.primary);
            self.settings_button_label(cx, primary_rect, primary.0, colors.primary_foreground);
            targets.push((cancel, Action::Cancel));
            targets.push((primary_rect, primary.1));
        }
        let state = &mut self.settings.update;
        state.dialog_targets = targets;
        if state.dialog_focus_visible {
            if let Some((r, _)) = state
                .dialog_targets
                .iter()
                .find(|(_, a)| Some(*a) == state.dialog_focus)
            {
                self.focus_box.draw_abs(cx, *r);
            }
        }
        self.empty_label.text_style.font_size = label_size;
        self.chip_text.text_style.font_size = heading_size;
    }

    pub(in crate::app) fn update_dialog_input(&mut self, cx: &mut Cx, event: &Event) -> bool {
        if !self.settings.update.notes {
            return false;
        }
        if matches!(event, Event::Pause) {
            self.settings.update.dialog_press = None;
            self.settings.update.dialog_drag = None;
            return false;
        }
        if !matches!(
            event,
            Event::MouseDown(_)
                | Event::MouseUp(_)
                | Event::MouseMove(_)
                | Event::TouchUpdate(_)
                | Event::Scroll(_)
                | Event::KeyDown(_)
                | Event::KeyUp(_)
                | Event::BackPressed { .. }
                | Event::FingerCancel(_)
                | Event::Timer(_)
        ) {
            return false;
        }
        let panel = &mut self.settings.update;
        if panel
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            if !matches!(app_update::install_state(), Ok(Install::Installing { .. }))
                && !panel.installing
            {
                cx.stop_timer(panel.timer.take().unwrap());
            }
            self.area.redraw(cx);
            return true;
        }
        if matches!(event, Event::Timer(_)) {
            return false;
        }
        let action = match event {
            Event::KeyDown(e) if matches!(e.key_code, KeyCode::Escape) => Some(Action::Back),
            Event::BackPressed { .. } => Some(Action::Back),
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                let targets = &panel.dialog_targets;
                if !targets.is_empty() {
                    let i = targets
                        .iter()
                        .position(|(_, a)| Some(*a) == panel.dialog_focus);
                    let n = targets.len();
                    let next = if e.modifiers.shift {
                        (i.unwrap_or(0) + n - 1) % n
                    } else {
                        (i.unwrap_or(n - 1) + 1) % n
                    };
                    panel.dialog_focus = Some(targets[next].1);
                    panel.dialog_focus_visible = true;
                }
                None
            }
            Event::KeyDown(e)
                if !e.is_repeat
                    && matches!(
                        e.key_code,
                        KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                    ) =>
            {
                panel.dialog_focus
            }
            Event::Scroll(e) => {
                if panel.dialog_body.is_some_and(|r| r.contains(e.abs)) {
                    panel.dialog_scroll =
                        (panel.dialog_scroll + e.scroll.y).clamp(0., panel.dialog_limit);
                    e.handled_y.set(true);
                }
                None
            }
            Event::KeyDown(e)
                if matches!(
                    e.key_code,
                    KeyCode::Home
                        | KeyCode::End
                        | KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                        | KeyCode::PageUp
                        | KeyCode::PageDown
                ) =>
            {
                let step = panel.dialog_body.map_or(100., |r| r.size.y);
                panel.dialog_scroll = match e.key_code {
                    KeyCode::Home => 0.,
                    KeyCode::End => panel.dialog_limit,
                    KeyCode::ArrowUp => panel.dialog_scroll - 24.,
                    KeyCode::ArrowDown => panel.dialog_scroll + 24.,
                    KeyCode::PageUp => panel.dialog_scroll - step,
                    _ => panel.dialog_scroll + step,
                }
                .clamp(0., panel.dialog_limit);
                None
            }
            Event::FingerCancel(_) => {
                panel.dialog_press = None;
                panel.dialog_drag = None;
                None
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    panel.dialog_press = panel
                        .dialog_targets
                        .iter()
                        .find(|(r, _)| r.contains(e.abs))
                        .map(|(_, a)| *a);
                    panel.dialog_focus = panel.dialog_press;
                    panel.dialog_focus_visible = false;
                    panel.dialog_drag = panel
                        .dialog_body
                        .filter(|r| r.contains(e.abs))
                        .map(|_| e.abs.y);
                    None
                }
                Hit::FingerMove(e) => {
                    if let Some(last) = panel.dialog_drag.replace(e.abs.y) {
                        panel.dialog_scroll =
                            (panel.dialog_scroll + last - e.abs.y).clamp(0., panel.dialog_limit);
                    } else {
                        panel.dialog_drag = None;
                    }
                    None
                }
                Hit::FingerUp(e) => {
                    panel.dialog_drag = None;
                    let pressed = panel.dialog_press.take();
                    if !e.is_over || (e.abs - e.abs_start).length() >= AXIS_THRESHOLD {
                        None
                    } else {
                        panel
                            .dialog_targets
                            .iter()
                            .find(|(r, a)| r.contains(e.abs) && Some(*a) == pressed)
                            .map(|(_, a)| *a)
                    }
                }
                _ => return !matches!(event, Event::Timer(_)),
            },
        };
        if let Some(action) = action {
            self.update_action(cx, action);
        }
        self.area.redraw(cx);
        true
    }
}
