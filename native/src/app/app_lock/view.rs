use super::*;

fn bounds(origin: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos: origin,
        size: dvec2(width, height),
    }
}

fn centered(cx: &mut Cx2d, text: &mut DrawText, center: Vec2d, value: &str, color: u32) {
    text.color = Vec4f::from_u32(color);
    let measured = text.layout(cx, 0., 0., None, false, Align::default(), value);
    let offset = dvec2(
        f64::from(measured.size_in_lpxs.width),
        f64::from(measured.size_in_lpxs.height),
    );
    text.draw_abs(cx, center - offset * 0.5, value);
}

impl Gallery {
    pub(in crate::app) fn draw_android_lock(
        &mut self,
        cx: &mut Cx2d,
        frame: Rect,
        view: &LockView,
    ) {
        let color = self.palette();
        let edge = self.edge_frame(frame);
        self.surface.color = Vec4f::from_u32(color.background);
        self.surface.draw_abs(cx, edge);
        self.android_lock_targets.clear();
        self.android_lock_pin_bounds = None;

        let width = frame.size.x;
        let height = frame.size.y;
        let center = frame.pos.x + width * 0.5;
        let scale = (width / 320.)
            .min(if view.keypad { height / 600. } else { 1. })
            .clamp(0.35, 1.);
        let offset = if view.keypad { 32. } else { 0. };
        let mid = |top: f64| frame.pos.y + height * 0.5 + (top - offset) * scale;
        let top = if view.keypad { -258. } else { -85. };
        chrome::glyph(
            cx,
            &mut self.lock_icon,
            dvec2(center - 20. * scale, mid(top)),
            40. * scale,
            color.primary,
        );
        centered(
            cx,
            &mut self.lock_heading,
            dvec2(center, mid(top + 66.)),
            view.title,
            color.foreground,
        );

        let ink = if view.error {
            color.destructive
        } else {
            color.muted_foreground
        };
        let lines = chrome::notice_lines(&view.message, width - 48., |text| {
            self.info_value
                .layout(cx, 0., 0., None, false, Align::default(), text)
                .size_in_lpxs
                .width as f64
        });
        for (index, line) in lines.iter().enumerate() {
            centered(
                cx,
                &mut self.info_value,
                dvec2(center, mid(top + 104.) + index as f64 * 17.),
                line,
                ink,
            );
        }

        if view.cancel {
            let at = bounds(frame.pos + dvec2(16., 12.), 72., 44.);
            centered(
                cx,
                &mut self.info_value,
                at.pos + at.size * 0.5,
                "Cancel",
                color.primary,
            );
            if !view.busy {
                self.android_lock_targets.push((at, Input::Cancel));
            }
        }
        let primary = |y: f64| {
            bounds(
                dvec2(center - 136. * scale, mid(y)),
                272. * scale,
                44. * scale,
            )
        };
        if view.keypad {
            let count = view.dots.max(MIN_CODE);
            let per_line = 8;
            let number_of_lines = count.div_ceil(per_line);
            let dot_size = 14. * scale;
            let column_stride = 26. * scale;
            let row_stride = 19. * scale;
            let row_width = |dots: usize| (dots - 1) as f64 * column_stride + dot_size;
            let top = mid(-120. - (number_of_lines - 1) as f64 * 10.);
            let width = row_width(count.min(per_line));
            self.android_lock_pin_bounds = Some(bounds(
                dvec2(center - width * 0.5, top),
                width,
                (number_of_lines - 1) as f64 * row_stride + dot_size,
            ));
            for index in 0..count {
                let row = index / per_line;
                let on_line = (count - row * per_line).min(per_line);
                let x =
                    center - row_width(on_line) * 0.5 + (index % per_line) as f64 * column_stride;
                let y = top + row as f64 * row_stride;
                let dot = bounds(dvec2(x, y), dot_size, dot_size);
                self.pill(cx, dot, color.primary);
                if index >= view.dots {
                    let inset = dvec2(1.5 * scale, 1.5 * scale);
                    self.pill(
                        cx,
                        Rect {
                            pos: dot.pos + inset,
                            size: dot.size - inset * 2.,
                        },
                        color.background,
                    );
                }
            }
            for cell in 0..12 {
                let row = cell / 3;
                let column = cell % 3;
                let x = center + (column as f64 - 1.) * 96. * scale - 36. * scale;
                let at = bounds(
                    dvec2(x, mid(-82. + row as f64 * 88.)),
                    72. * scale,
                    72. * scale,
                );
                let key = if cell < 9 {
                    Input::Digit(char::from(b'1' + cell as u8))
                } else {
                    match cell {
                        9 if view.biometric => Input::Biometric,
                        9 => continue,
                        10 => Input::Digit('0'),
                        _ => Input::Delete,
                    }
                };
                let enabled = !view.busy
                    && (key == Input::Biometric || !view.waiting_for_pin)
                    && (key != Input::Delete || view.dots > 0);
                if let Input::Digit(digit) = key {
                    self.pill(cx, at, color.button);
                    centered(
                        cx,
                        &mut self.lock_digit,
                        at.pos + at.size * 0.5,
                        digit.encode_utf8(&mut [0; 4]),
                        color.foreground,
                    );
                } else {
                    let icon = if key == Input::Biometric {
                        &mut self.lock_biometric_icon
                    } else {
                        &mut self.lock_delete_icon
                    };
                    let size = 28. * scale;
                    chrome::glyph(
                        cx,
                        icon,
                        at.pos + (at.size - dvec2(size, size)) * 0.5,
                        size,
                        if enabled {
                            color.foreground
                        } else {
                            color.muted_foreground
                        },
                    );
                }
                if enabled {
                    self.android_lock_targets.push((at, key));
                }
            }
            self.draw_android_lock_button(
                cx,
                primary(282.),
                view.submit,
                Input::Submit,
                view.can_submit,
            );
        } else if view.biometric {
            self.draw_android_lock_button(
                cx,
                primary(51.),
                "Unlock with Biometrics",
                Input::Biometric,
                !view.busy,
            );
        } else if view.retry {
            self.draw_android_lock_button(cx, primary(51.), "Try again", Input::Retry, !view.busy);
        }
        if let Some((at, _)) = self
            .android_lock_targets
            .iter()
            .find(|(_, key)| Some(*key) == self.android_lock_focus)
        {
            self.focus_pill.draw_abs(cx, *at);
        }
    }

    fn draw_android_lock_button(
        &mut self,
        cx: &mut Cx2d,
        at: Rect,
        label: &str,
        key: Input,
        enabled: bool,
    ) {
        let color = self.palette();
        self.pill(cx, at, if enabled { color.primary } else { color.button });
        centered(
            cx,
            &mut self.info_label,
            at.pos + at.size * 0.5,
            label,
            if enabled {
                color.primary_foreground
            } else {
                color.muted_foreground
            },
        );
        if enabled {
            self.android_lock_targets.push((at, key));
        }
    }

    pub(in crate::app) fn android_lock_input(&mut self, cx: &mut Cx, event: &Event) {
        let lookup = |point: Vec2d| {
            self.android_lock_targets
                .iter()
                .find(|(at, _)| at.contains(point))
                .map(|(_, key)| *key)
        };
        let key = match event {
            Event::BackPressed { handled }
                if self
                    .android_lock_targets
                    .iter()
                    .any(|(_, key)| *key == Input::Cancel) =>
            {
                handled.set(true);
                Some(Input::Cancel)
            }
            Event::KeyDown(event)
                if !event.modifiers.control && !event.modifiers.alt && !event.modifiers.logo =>
            {
                let keys = self.android_lock_targets.iter().map(|(_, key)| *key);
                match event.key_code {
                    KeyCode::Tab if !event.is_repeat => {
                        let count = keys.len();
                        if count > 0 {
                            let index = keys
                                .clone()
                                .position(|key| Some(key) == self.android_lock_focus);
                            let next = if event.modifiers.shift {
                                (index.unwrap_or(0) + count - 1) % count
                            } else {
                                (index.unwrap_or(count - 1) + 1) % count
                            };
                            self.android_lock_focus = keys.into_iter().nth(next);
                            self.area.redraw(cx);
                        }
                        None
                    }
                    KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                        if !event.is_repeat =>
                    {
                        self.android_lock_focus.or(Some(Input::Submit))
                    }
                    KeyCode::Escape => Some(Input::Cancel),
                    KeyCode::Backspace => Some(Input::Delete),
                    code => {
                        use KeyCode::*;
                        let digits = [
                            (Key0, Numpad0),
                            (Key1, Numpad1),
                            (Key2, Numpad2),
                            (Key3, Numpad3),
                            (Key4, Numpad4),
                            (Key5, Numpad5),
                            (Key6, Numpad6),
                            (Key7, Numpad7),
                            (Key8, Numpad8),
                            (Key9, Numpad9),
                        ];
                        digits
                            .iter()
                            .position(|&(top, pad)| code == top || code == pad)
                            .map(|digit| Input::Digit(char::from(b'0' + digit as u8)))
                    }
                }
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerUp(event)
                    if event.is_over
                        && event.device.is_primary_hit()
                        && (event.abs - event.abs_start).length() < AXIS_THRESHOLD =>
                {
                    let key = lookup(event.abs).filter(|key| lookup(event.abs_start) == Some(*key));
                    self.android_lock_focus = None;
                    key
                }
                _ => None,
            },
        };
        if let Some(key) = key.filter(|key| {
            self.android_lock_targets
                .iter()
                .any(|(_, value)| key == value)
        }) {
            cx.action(key);
        }
    }
}
