use super::*;

impl Gallery {
    pub(in crate::app) fn draw_settings_shortcuts(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let body = content(frame);
        let mut panel = std::mem::take(&mut self.settings.shortcuts);
        panel.controls.clear();
        let shifted = Rect {
            pos: frame.pos - dvec2(0., panel.scroll),
            size: frame.size,
        };
        cx.push_clip_rect(self.edge_frame(frame));
        let back = self.draw_accounts_header(cx, shifted, "Shortcuts", "Back to Settings");
        panel.controls.push((back, Control::Back));
        let x = body.pos.x;
        let width = body.size.x
            - if frame.size.x >= chrome::WIDE {
                15.
            } else {
                0.
            };
        let mut y = body.pos.y - panel.scroll;
        let instructions = "Click a key, then press the one you want. Ctrl, Alt and ⌘ stay with the browser, so bindings are single keys. Dialogs always keep their buttons, so a binding you regret can never lock you in.";
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        for line in chrome::notice_lines(instructions, width, |text| {
            tags::measure(cx, &mut self.empty_label, text)
        }) {
            self.empty_label.draw_abs(cx, dvec2(x, y), line);
            y += 16.;
        }
        y += 12.;
        for (context, title) in [
            (Context::Detail, "Detail view"),
            (Context::Dialog, "Dialogs"),
        ] {
            self.info_title.color = Vec4f::from_u32(colors.foreground);
            self.info_title.draw_abs(cx, dvec2(x, y), title);
            y += 32.;
            let top = y;
            let mut rows = Vec::new();
            for (action, _, _, _) in ACTIONS
                .iter()
                .filter(|(action, _, _, _)| action.context() == context)
            {
                let action = *action;
                let key = if panel.capturing == Some(action) {
                    "Press a key…".into()
                } else {
                    display_key(&panel.bindings.0[action as usize])
                };
                let (key, measured) =
                    chrome::fit_label(&key, (width * 0.4 - 26.).max(1.), |text| {
                        tags::measure(cx, &mut self.empty_label, text)
                    });
                let key_width = measured + 26.;
                let text_width = (width - key_width - 52.).max(1.);
                let lines = chrome::notice_lines(action.label(), text_width, |line| {
                    tags::measure(cx, &mut self.bar_text, line)
                });
                let conflicts = panel.bindings.conflicts(action);
                let warning = if conflicts.is_empty() {
                    Vec::new()
                } else {
                    let names = conflicts
                        .iter()
                        .map(|a| a.label())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let message = format!("Same key as {names}");
                    chrome::notice_lines(&message, text_width, |text| {
                        tags::measure(cx, &mut self.empty_label, text)
                    })
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
                };
                let title_height = lines.len() as f64 * 20.;
                let text_height = title_height + warning.len() as f64 * 16.;
                let height = 28. + text_height.max(32.);
                let row = Rect {
                    pos: dvec2(x, y),
                    size: dvec2(width, height),
                };
                rows.push((
                    action,
                    key,
                    key_width,
                    lines,
                    warning,
                    row,
                    title_height,
                    text_height,
                ));
                y += height + 2.;
            }
            self.draw_account_segment(
                cx,
                Rect {
                    pos: dvec2(x, top),
                    size: dvec2(width, y - top - 2.),
                },
                Face::Single,
            );
            let count = rows.len();
            for (index, (action, key, key_width, lines, warning, row, title_height, text_height)) in
                rows.into_iter().enumerate()
            {
                let height = row.size.y;
                let text_pos = row.pos + dvec2(20., (height - text_height) * 0.5);
                self.bar_text.color = Vec4f::from_u32(colors.foreground);
                for (i, line) in lines.into_iter().enumerate() {
                    self.bar_text
                        .draw_abs(cx, text_pos + dvec2(0., 20. * i as f64), line);
                }
                self.empty_label.color = Vec4f::from_u32(colors.destructive);
                for (i, line) in warning.into_iter().enumerate() {
                    self.empty_label.draw_abs(
                        cx,
                        text_pos + dvec2(0., title_height + 16. * i as f64),
                        &line,
                    );
                }
                let button = Rect {
                    pos: row.pos + dvec2(width - key_width - 20., (height - 32.) * 0.5),
                    size: dvec2(key_width, 32.),
                };
                let capturing = panel.capturing == Some(action);
                self.pill(
                    cx,
                    button,
                    if capturing {
                        colors.primary
                    } else {
                        colors.button
                    },
                );
                self.settings_button_label(
                    cx,
                    button,
                    &key,
                    if capturing {
                        colors.primary_foreground
                    } else {
                        colors.foreground
                    },
                );
                panel.controls.push((button, Control::Binding(action)));
                if index + 1 < count {
                    self.surface.color = Vec4f::from_u32(colors.page);
                    self.surface.draw_abs(
                        cx,
                        Rect {
                            pos: row.pos + dvec2(0., height),
                            size: dvec2(width, 2.),
                        },
                    );
                }
            }
            y += 14.;
        }
        let reset = Rect {
            pos: dvec2(x, y),
            size: dvec2(
                tags::measure(cx, &mut self.empty_label, "Reset to defaults") + 24.,
                32.,
            ),
        };
        self.pill(cx, reset, colors.button);
        self.settings_button_label(
            cx,
            reset,
            "Reset to defaults",
            if panel.busy {
                colors.muted_foreground
            } else {
                colors.foreground
            },
        );
        if !panel.busy {
            panel.controls.push((reset, Control::Reset));
        }
        y += reset.size.y + 12.;
        if let Some(error) = &panel.error {
            y += self.settings_paragraph(cx, x, y, width, error, colors.destructive);
        }
        panel.overflow = (y + 24. - frame.pos.y + panel.scroll - frame.size.y).max(0.);
        panel.scroll = panel.scroll.clamp(0., panel.overflow);
        panel.viewport = Some(frame);
        for (row, control) in &panel.controls {
            if panel.focus == Some(*control)
                && row.pos.y >= frame.pos.y
                && row.pos.y + row.size.y <= frame.pos.y + frame.size.y
            {
                self.focus_pill.draw_abs(cx, *row);
            }
        }
        cx.pop_clip_rect();
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .controls
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Control::Navigate(i))));
        }
        self.settings.shortcuts = panel;
    }
}
