use super::*;

impl Gallery {
    pub(in crate::app) fn draw_settings_file_sources(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let body = content(frame);
        let mut panel = std::mem::take(&mut self.settings.file_sources);
        panel.controls.clear();
        panel.field = None;
        let shifted = Rect {
            pos: frame.pos - dvec2(0., panel.scroll),
            size: frame.size,
        };
        let back = self.draw_accounts_header(cx, shifted, "File sources", "Back to Settings");
        panel.controls.push((back, Action::Back));
        let x = body.pos.x;
        let width = body.size.x;
        let mut at = dvec2(x, body.pos.y - panel.scroll);
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, at, "Automatic search");
        at.y += 32.;
        at.y += self.settings_paragraph(cx, x, at.y, width,
            "Search daily for a week, then wait 7, 14, 28 and 90 days between attempts. Search again to retry stopped files.",
            colors.muted_foreground) + 8.;
        if let Some(data) = &panel.data {
            let available = panel.available();
            let desc = "Send a small preview to Fluffle and, if connected, SauceNAO to find the original post and copy its tags.";
            let row = self.file_source_row(
                cx,
                at,
                width,
                "Find sources automatically",
                desc,
                Some((
                    data.overview.settings.automatic,
                    !panel.busy && (data.overview.settings.automatic || available),
                )),
            );
            if !panel.busy && (data.overview.settings.automatic || available) {
                panel.controls.push((row, Action::Automatic));
            }
            at.y += row.size.y + 2.;
            let preferred = if !available && !panel.targets().is_empty() {
                "Your preferred sites are unavailable. Choose Any site or enable a site in Accounts."
            } else if panel.targets().is_empty() {
                "Any site. Stop at the first matching post with tags from an enabled site."
            } else {
                "Keep other tags. Stop when a preferred site matches or retries run out."
            };
            let row = self.file_source_row(
                cx,
                at,
                width,
                if panel.preferred {
                    "Preferred sites · Hide"
                } else {
                    "Preferred sites · Show"
                },
                preferred,
                None,
            );
            panel.controls.push((row, Action::Preferred));
            at.y += row.size.y + 2.;
            if panel.preferred {
                let any = panel.targets().is_empty();
                let row = self.file_source_row(
                    cx,
                    at,
                    width,
                    "Any site",
                    "Accept a match from any enabled site.",
                    Some((any, !panel.busy)),
                );
                if !panel.busy {
                    panel.controls.push((row, Action::Any));
                }
                at.y += row.size.y + 2.;
                for (i, site) in data.overview.sources.iter().enumerate() {
                    let row = self.file_source_row(
                        cx,
                        at,
                        width,
                        &site.label,
                        "Prefer this site",
                        Some((panel.selected(&site.key), !panel.busy)),
                    );
                    if !panel.busy {
                        panel.controls.push((row, Action::Site(i)));
                    }
                    at.y += row.size.y + 2.;
                }
            }
            if !available {
                let button =
                    self.file_source_button(cx, dvec2(x, at.y + 6.), "Configure accounts", true);
                panel.controls.push((button, Action::Accounts));
                at.y += button.size.y + 14.;
            }
            at.y += 20.;
            self.info_title.color = Vec4f::from_u32(colors.foreground);
            self.info_title.draw_abs(cx, at, "Search activity");
            at.y += 32.;
            let progress = &data.overview.progress;
            let summary = format!(
                "{} found · {} pending · {} stopped",
                progress.matched, progress.pending, progress.failed
            );
            at.y += self.settings_paragraph(cx, x, at.y, width, &summary, colors.foreground) + 4.;
            if progress.total > 0 {
                let mut left = x;
                for (count, color) in [
                    (progress.matched, colors.primary),
                    (progress.pending, colors.button),
                    (progress.failed, colors.destructive),
                ] {
                    let w = width * count as f64 / progress.total as f64;
                    if w > 0. {
                        self.pill(
                            cx,
                            Rect {
                                pos: dvec2(left, at.y),
                                size: dvec2(w, 6.),
                            },
                            color,
                        );
                    }
                    left += w;
                }
                at.y += 14.;
            }
            let status = if progress.queued > 0 {
                format!("{} files left to search now", progress.queued)
            } else if !panel.automatic() || !available {
                "Automatic searches paused".into()
            } else {
                "Nothing left to search now".into()
            };
            at.y +=
                self.settings_paragraph(cx, x, at.y, width, &status, colors.muted_foreground) + 6.;
            if progress.failed > 0 && available && !panel.busy {
                let button = self.file_source_button(
                    cx,
                    at,
                    &format!("Search again ({})", progress.failed),
                    true,
                );
                panel.controls.push((button, Action::Retry));
                at.y += button.size.y + 8.;
            }
        } else if panel.error.is_none() {
            at.y += self.settings_paragraph(
                cx,
                x,
                at.y,
                width,
                "Loading file sources…",
                colors.muted_foreground,
            );
        }
        at.y += 20.;
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, at, "Search services");
        at.y += 32.;
        let saved = panel.data.as_ref().is_some_and(|d| d.has_key);
        let row = self.file_source_row(
            cx,
            at,
            width,
            "SauceNAO",
            if saved {
                "API key saved on this device."
            } else {
                "Add an API key to search SauceNAO."
            },
            None,
        );
        at.y += row.size.y + 8.;
        if panel.editing {
            let field = Rect {
                pos: at,
                size: dvec2(width, 36.),
            };
            self.pill(cx, field, colors.input);
            panel.field = (field.pos.y >= frame.pos.y
                && field.pos.y + field.size.y <= frame.pos.y + frame.size.y)
                .then_some(field);
            at.y += 44.;
            let mut pos = at;
            for (label, action, enabled) in [
                ("Save key", Action::SaveKey, !panel.key.trim().is_empty()),
                ("Cancel", Action::CancelKey, true),
            ] {
                let button = self.file_source_button(cx, pos, label, enabled);
                if enabled {
                    panel.controls.push((button, action));
                }
                pos.x += button.size.x + 8.;
            }
            at.y += 40.;
        } else if !panel.busy && panel.data.is_some() {
            let mut pos = at;
            for (label, action) in if saved {
                vec![
                    ("Change key", Action::Key),
                    ("Remove key", Action::RemoveKey),
                ]
            } else {
                vec![("Add key", Action::Key)]
            } {
                let button = self.file_source_button(cx, pos, label, true);
                panel.controls.push((button, action));
                pos.x += button.size.x + 8.;
            }
            at.y += 40.;
        }
        if let Some(error) = &panel.error {
            at.y +=
                self.settings_paragraph(cx, x, at.y + 8., width, error, colors.destructive) + 8.;
            if !panel.busy {
                let button = self.file_source_button(cx, at, "Reload", true);
                panel.controls.push((button, Action::Reload));
                at.y += button.size.y;
            }
        }
        panel.overflow = (at.y + 24. - frame.pos.y + panel.scroll - frame.size.y).max(0.);
        panel.scroll_by(0.);
        panel.controls.retain(|(r, _)| {
            r.pos.y >= frame.pos.y && r.pos.y + r.size.y <= frame.pos.y + frame.size.y
        });
        for (row, action) in &panel.controls {
            if panel.focus == Some(*action) {
                self.focus_pill.draw_abs(cx, *row);
            }
        }
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .controls
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Action::Navigate(i))));
        }
        self.settings.file_sources = panel;
    }

    fn file_source_row(
        &mut self,
        cx: &mut Cx2d,
        at: Vec2d,
        width: f64,
        title: &str,
        description: &str,
        switch: Option<(bool, bool)>,
    ) -> Rect {
        let colors = self.palette();
        let text_width = (width - if switch.is_some() { 80. } else { 28. }).max(1.);
        let titles = chrome::notice_lines(title, text_width, |line| {
            tags::measure(cx, &mut self.bar_text, line)
        });
        let lines = chrome::notice_lines(description, text_width, |line| {
            tags::measure(cx, &mut self.empty_label, line)
        });
        let row = Rect {
            pos: at,
            size: dvec2(
                width,
                48. + lines.len() as f64 * 17. + (titles.len().saturating_sub(1)) as f64 * 20.,
            ),
        };
        self.draw_segment_with_state(cx, row, Face::Single, false, false);
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        for (i, title) in titles.iter().enumerate() {
            self.bar_text
                .draw_abs(cx, at + dvec2(14., 12. + i as f64 * 20.), title);
        }
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        for (i, line) in lines.iter().enumerate() {
            self.empty_label.draw_abs(
                cx,
                at + dvec2(
                    14.,
                    35. + titles.len().saturating_sub(1) as f64 * 20. + i as f64 * 17.,
                ),
                line,
            );
        }
        if let Some((checked, enabled)) = switch {
            let track = Rect {
                pos: at + dvec2(width - 49., (row.size.y - 20.) / 2.),
                size: dvec2(34., 20.),
            };
            self.pill(
                cx,
                track,
                if checked && enabled {
                    colors.primary
                } else {
                    colors.input
                },
            );
            self.pill(
                cx,
                Rect {
                    pos: track.pos + dvec2(if checked { 16. } else { 2. }, 2.),
                    size: dvec2(16., 16.),
                },
                if checked && enabled {
                    colors.primary_foreground
                } else {
                    colors.muted_foreground
                },
            );
        }
        row
    }

    fn file_source_button(&mut self, cx: &mut Cx2d, at: Vec2d, text: &str, enabled: bool) -> Rect {
        let colors = self.palette();
        let width = tags::measure(cx, &mut self.empty_label, text) + 24.;
        let button = Rect {
            pos: at,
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
