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
        let back = self.draw_accounts_header(cx, shifted, "Shortcuts", "Back to Settings");
        panel.controls.push((back, Control::Back));
        let x = body.pos.x;
        let width = body.size.x;
        let mut y = body.pos.y - panel.scroll;
        y += self.settings_paragraph(
            cx,
            x,
            y,
            width,
            "Select a shortcut and press a key to change it. Press Escape to cancel.",
            colors.muted_foreground,
        ) + 12.;
        for (context, title) in [
            (Context::Detail, "File viewer"),
            (Context::Dialog, "Dialogs"),
        ] {
            self.info_title.color = Vec4f::from_u32(colors.foreground);
            self.info_title.draw_abs(cx, dvec2(x, y), title);
            y += 32.;
            for (action, _, _, _) in ACTIONS
                .iter()
                .filter(|(action, _, _, _)| action.context() == context)
            {
                let action = *action;
                let label = action.label();
                let key = if panel.capturing == Some(action) {
                    "Press a key".into()
                } else {
                    display_key(&panel.bindings.0[action as usize])
                };
                let key_width =
                    (tags::measure(cx, &mut self.empty_label, &key) + 24.).min(width * 0.4);
                let lines =
                    chrome::notice_lines(label, (width - key_width - 44.).max(1.), |line| {
                        tags::measure(cx, &mut self.bar_text, line)
                    });
                let row = Rect {
                    pos: dvec2(x, y),
                    size: dvec2(width, (lines.len() as f64 * 20. + 24.).max(48.)),
                };
                self.draw_segment_with_state(cx, row, Face::Single, false, false);
                self.bar_text.color = Vec4f::from_u32(colors.foreground);
                for (i, line) in lines.iter().enumerate() {
                    self.bar_text
                        .draw_abs(cx, row.pos + dvec2(14., 12. + 20. * i as f64), line);
                }
                let button = Rect {
                    pos: row.pos + dvec2(width - key_width - 10., (row.size.y - 32.) / 2.),
                    size: dvec2(key_width, 32.),
                };
                self.pill(
                    cx,
                    button,
                    if panel.capturing == Some(action) {
                        colors.primary
                    } else {
                        colors.button
                    },
                );
                self.settings_button_label(
                    cx,
                    button,
                    &key,
                    if panel.capturing == Some(action) {
                        colors.primary_foreground
                    } else {
                        colors.foreground
                    },
                );
                panel.controls.push((row, Control::Binding(action)));
                y += row.size.y + 2.;
                let conflicts = panel.bindings.conflicts(action);
                if !conflicts.is_empty() {
                    let names = conflicts
                        .iter()
                        .map(|a| a.label())
                        .collect::<Vec<_>>()
                        .join(", ");
                    y += self.settings_paragraph(
                        cx,
                        x,
                        y,
                        width,
                        &format!("Also used for {names}"),
                        colors.destructive,
                    ) + 4.;
                }
            }
            y += 20.;
        }
        let reset = Rect {
            pos: dvec2(x, y),
            size: dvec2(
                tags::measure(cx, &mut self.empty_label, "Reset shortcuts") + 24.,
                32.,
            ),
        };
        self.pill(cx, reset, colors.button);
        self.settings_button_label(
            cx,
            reset,
            "Reset shortcuts",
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
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .controls
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Control::Navigate(i))));
        }
        self.settings.shortcuts = panel;
    }
}
