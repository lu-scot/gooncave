use super::*;
use crate::app::chrome;
use crate::app::explore::detail::{MarkdownFlow, MarkdownTarget};
use crate::viewer::AXIS_THRESHOLD;

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

fn focus_order(targets: &[(Rect, Action)]) -> Vec<Action> {
    let mut order = Vec::new();
    for &(_, action) in targets {
        if !order.contains(&action) {
            order.push(action);
        }
    }
    order
}

fn next_focus(
    targets: &[(Rect, Action)],
    current: Option<Action>,
    reverse: bool,
) -> Option<Action> {
    let order = focus_order(targets);
    if order.is_empty() {
        return None;
    }
    let index = order.iter().position(|action| Some(*action) == current);
    let next = if reverse {
        (index.unwrap_or(0) + order.len() - 1) % order.len()
    } else {
        (index.unwrap_or(order.len() - 1) + 1) % order.len()
    };
    Some(order[next])
}

fn activate_focused(key: KeyCode, repeat: bool, focus: Option<Action>) -> Option<Action> {
    if !repeat
        && matches!(
            key,
            KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
        )
    {
        focus
    } else {
        None
    }
}

fn back_action(event: &Event) -> Option<Action> {
    event.back_pressed().then_some(Action::Back)
}

fn release_line(raw: &str) -> (String, bool) {
    let line = raw.trim().replace('`', "");
    let list = line.starts_with("- ") || line.starts_with("* ");
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .unwrap_or(&line);
    (line.to_owned(), list)
}

fn reveal_offset(scroll: f64, body: Rect, target: Rect, limit: f64) -> f64 {
    let top = target.pos.y - body.pos.y;
    let bottom = top + target.size.y - body.size.y;
    let delta = if top < 0. { top } else { bottom.max(0.) };
    (scroll + delta).clamp(0., limit)
}

fn focus_rects(targets: &[(Rect, Action)], focus: Action) -> Vec<Rect> {
    let mut lines: Vec<Rect> = Vec::new();
    for &(bounds, _) in targets.iter().filter(|(_, action)| *action == focus) {
        if let Some(line) = lines.last_mut().filter(|line| line.pos.y == bounds.pos.y) {
            let right = (line.pos.x + line.size.x).max(bounds.pos.x + bounds.size.x);
            line.pos.x = line.pos.x.min(bounds.pos.x);
            line.size.x = right - line.pos.x;
        } else {
            lines.push(bounds);
        }
    }
    lines
}

fn link_index(links: &mut Vec<((usize, usize), String)>, id: (usize, usize), url: String) -> usize {
    if let Some(index) = links.iter().position(|(key, _)| *key == id) {
        index
    } else {
        links.push((id, url));
        links.len() - 1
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
        let revealed = self.settings.update.dialog_revealed.clone();
        let mut blocks = Vec::new();
        let mut full = 0.;
        let mut previous_list = false;
        for (index, raw) in notes
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
        {
            let (line, list) = release_line(raw);
            if !blocks.is_empty() {
                full += if list && previous_list { 6. } else { 8. };
            }
            let indent = if list { 18. } else { 0. };
            let flow = MarkdownFlow::new(
                self,
                cx,
                dvec2(indent, full),
                (inner - indent).max(1.),
                &line,
                index,
                &revealed,
            );
            let height = flow.height();
            blocks.push((full, list, flow));
            full += height;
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
        let mut links = Vec::new();
        let mut note_targets = Vec::new();
        let translation = body.pos - dvec2(0., offset);
        for (top, list, flow) in blocks {
            if list {
                self.empty_label
                    .draw_abs(cx, translation + dvec2(0., top), "•");
            }
            for (bounds, target) in flow.draw(self, cx, translation) {
                let action = match target {
                    MarkdownTarget::Open { url, id } => {
                        Action::Link(link_index(&mut links, id, url))
                    }
                    MarkdownTarget::Reveal(id) => Action::Reveal(id),
                };
                note_targets.push((bounds, action));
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
        self.settings.update.dialog_links = links.into_iter().map(|(_, url)| url).collect();
        let mut targets = vec![(body, Action::Notes)];
        targets.extend(note_targets);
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
        targets.push((close, Action::Back));
        let state = &mut self.settings.update;
        state.dialog_targets = targets;
        if state.dialog_focus_visible {
            if let Some(focus) = state.dialog_focus {
                cx.push_clip_rect(
                    if matches!(
                        state.dialog_focus,
                        Some(Action::Link(_) | Action::Reveal(_))
                    ) {
                        body
                    } else {
                        panel
                    },
                );
                for bounds in focus_rects(&state.dialog_targets, focus) {
                    self.focus_box.draw_abs(cx, bounds);
                }
                cx.pop_clip_rect();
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
            Event::BackPressed { .. } => back_action(event),
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                if let Some(action) =
                    next_focus(&panel.dialog_targets, panel.dialog_focus, e.modifiers.shift)
                {
                    panel.dialog_focus = Some(action);
                    panel.dialog_focus_visible = true;
                    if matches!(action, Action::Link(_) | Action::Reveal(_)) {
                        if let (Some(body), Some((target, _))) = (
                            panel.dialog_body,
                            panel.dialog_targets.iter().find(|(_, a)| *a == action),
                        ) {
                            panel.dialog_scroll = reveal_offset(
                                panel.dialog_scroll,
                                body,
                                *target,
                                panel.dialog_limit,
                            );
                        }
                    }
                }
                None
            }
            Event::KeyDown(e)
                if matches!(
                    e.key_code,
                    KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                ) =>
            {
                activate_focused(e.key_code, e.is_repeat, panel.dialog_focus)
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
                        .rev()
                        .find(|(r, a)| {
                            r.contains(e.abs)
                                && (!matches!(a, Action::Link(_) | Action::Reveal(_))
                                    || panel.dialog_body.is_some_and(|body| body.contains(e.abs)))
                        })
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
                            .rev()
                            .find(|(r, a)| {
                                r.contains(e.abs)
                                    && Some(*a) == pressed
                                    && (!matches!(a, Action::Link(_) | Action::Reveal(_))
                                        || panel
                                            .dialog_body
                                            .is_some_and(|body| body.contains(e.abs)))
                            })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_closes_the_update_dialog_once() {
        let event = Event::BackPressed {
            handled: Default::default(),
        };
        assert_eq!(back_action(&event), Some(Action::Back));
        assert_eq!(back_action(&event), None);
        assert!(!event.back_pressed());
    }

    #[test]
    fn equal_urls_are_separate_links_but_wrapped_fragments_share_focus() {
        let mut links = Vec::new();
        let url = "https://example.invalid".to_owned();
        assert_eq!(link_index(&mut links, (0, 0), url.clone()), 0);
        assert_eq!(link_index(&mut links, (0, 0), url.clone()), 0);
        assert_eq!(link_index(&mut links, (0, 42), url), 1);
        assert_eq!(links.len(), 2);
    }

    #[test]
    fn release_lines_keep_inline_markdown_and_remove_only_list_markers_and_code_ticks() {
        assert_eq!(
            release_line("  - **bold** *italic* [link](https://example.invalid) and `code`"),
            (
                "**bold** *italic* [link](https://example.invalid) and code".into(),
                true
            )
        );
        assert_eq!(release_line("*italic*"), ("*italic*".into(), false));
        assert_eq!(release_line("**New**"), ("**New**".into(), false));
    }

    #[test]
    fn keyboard_order_visits_each_wrapped_link_once() {
        let r = rect(dvec2(0., 0.), 10., 20.);
        let targets = [
            (r, Action::Notes),
            (r, Action::Link(0)),
            (r, Action::Link(0)),
            (r, Action::Link(1)),
            (r, Action::Cancel),
            (r, Action::Back),
        ];
        assert_eq!(
            focus_order(&targets),
            [
                Action::Notes,
                Action::Link(0),
                Action::Link(1),
                Action::Cancel,
                Action::Back
            ]
        );
        assert_eq!(
            next_focus(&targets, Some(Action::Notes), false),
            Some(Action::Link(0))
        );
        assert_eq!(
            next_focus(&targets, Some(Action::Notes), true),
            Some(Action::Back)
        );
        assert_eq!(
            next_focus(&targets, Some(Action::Back), false),
            Some(Action::Notes)
        );
        assert_eq!(
            next_focus(&targets, Some(Action::Link(1)), true),
            Some(Action::Link(0))
        );
        assert_eq!(next_focus(&[], None, false), None);
        assert_eq!(
            activate_focused(KeyCode::ReturnKey, false, Some(Action::Link(1))),
            Some(Action::Link(1))
        );
        assert_eq!(
            activate_focused(KeyCode::ReturnKey, true, Some(Action::Link(1))),
            None
        );
        assert_eq!(
            activate_focused(KeyCode::Tab, false, Some(Action::Link(1))),
            None
        );
    }

    #[test]
    fn focused_links_scroll_into_view_without_exceeding_the_notes() {
        let body = rect(dvec2(20., 100.), 300., 200.);
        assert_eq!(
            reveal_offset(50., body, rect(dvec2(20., 110.), 40., 20.), 500.),
            50.
        );
        assert_eq!(
            reveal_offset(50., body, rect(dvec2(20., 80.), 40., 20.), 500.),
            30.
        );
        assert_eq!(
            reveal_offset(50., body, rect(dvec2(20., 310.), 40., 20.), 500.),
            80.
        );
        assert_eq!(
            reveal_offset(50., body, rect(dvec2(20., 900.), 40., 20.), 500.),
            500.
        );
    }

    #[test]
    fn link_focus_covers_each_wrapped_line_without_covering_other_links() {
        let targets = [
            (rect(dvec2(20., 100.), 8., 20.), Action::Link(0)),
            (rect(dvec2(32., 100.), 30., 20.), Action::Link(0)),
            (rect(dvec2(20., 120.), 14., 20.), Action::Link(0)),
            (rect(dvec2(40., 120.), 20., 20.), Action::Link(1)),
        ];
        let bounds = focus_rects(&targets, Action::Link(0));
        assert_eq!(bounds.len(), 2);
        assert_eq!(bounds[0].size.x, 42.);
        assert_eq!(bounds[1].size.x, 14.);
    }
}
