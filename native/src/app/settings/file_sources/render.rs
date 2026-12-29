use super::*;

/// Joins labels the way the React page does: "A or B", "A, B, or C".
fn or_list(labels: &[&str]) -> String {
    match labels {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, second] => format!("{first} or {second}"),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
    }
}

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
        let no_sites = panel
            .data
            .as_ref()
            .is_some_and(|d| d.overview.sources.is_empty());
        let unavailable = panel.data.is_some() && !panel.available() && !panel.targets().is_empty();
        if unavailable || no_sites {
            let text = if unavailable {
                "No preferred site is enabled. Choose Any site or"
            } else {
                "Enable a site to find sources."
            };
            at.y += self.settings_paragraph(cx, x, at.y, width, text, colors.muted_foreground)
                + 4.;
            let link = self.settings_link(cx, at, "Configure accounts");
            panel.controls.push((link, Action::Accounts));
            at.y += link.size.y + 16.;
        }
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, at, "Automatic search");
        at.y += 32.;
        at.y += self.settings_paragraph(cx, x, at.y, width,
            "Search daily for a week, then wait 7, 14, 28 and 90 days between attempts. After that, use Search again to retry manually.",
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
                "Your preferred sites are unavailable.".to_owned()
            } else if panel.targets().is_empty() {
                "Any site. Stop at the first matching post with tags from an enabled site."
                    .to_owned()
            } else {
                let labels: Vec<&str> = data
                    .overview
                    .sources
                    .iter()
                    .filter(|site| panel.selected(&site.key))
                    .map(|site| site.label.as_str())
                    .collect();
                format!(
                    "Keep other tags. Stop at the retry limit or when a match has tags from {}.",
                    or_list(&labels)
                )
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
                &preferred,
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
        let ready = !panel.busy && panel.data.is_some();
        let card = Rect {
            pos: at,
            size: dvec2(width, 48.),
        };
        self.draw_segment_with_state(cx, card, Face::Single, false, false);
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        self.bar_text
            .draw_abs(cx, at + dvec2(14., 14.), "SauceNAO");
        let (status, status_color, status_ink) = if saved {
            ("Key saved", colors.success, colors.primary_foreground)
        } else {
            ("No key", colors.destructive, colors.foreground)
        };
        let pill = self.file_source_pill(
            cx,
            x + width - 14.,
            at.y + 8.,
            status,
            status_color,
            status_ink,
        );
        let (label, action) = if saved {
            ("Remove key", Action::RemoveKey)
        } else {
            ("Add key", Action::Key)
        };
        let label_width = tags::measure(cx, &mut self.empty_label, label) + 24.;
        let button = self.file_source_button(
            cx,
            dvec2(pill.pos.x - 8. - label_width, at.y + 8.),
            label,
            ready,
        );
        if ready {
            panel.controls.push((button, action));
        }
        at.y += card.size.y + 8.;
        if panel.editing {
            self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
            self.empty_label.draw_abs(cx, at, "API key");
            at.y += 22.;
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
                ("Save", Action::SaveKey, !panel.key.trim().is_empty()),
                ("Cancel", Action::CancelKey, true),
            ] {
                let button = self.file_source_button(cx, pos, label, enabled);
                if enabled {
                    panel.controls.push((button, action));
                }
                pos.x += button.size.x + 8.;
            }
            at.y += 40.;
        }
        let fluffle = Rect {
            pos: at,
            size: dvec2(width, 48.),
        };
        self.draw_segment_with_state(cx, fluffle, Face::Single, false, false);
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        self.bar_text
            .draw_abs(cx, at + dvec2(14., 14.), "Fluffle");
        let title_width = tags::measure(cx, &mut self.bar_text, "Fluffle");
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        self.empty_label.draw_abs(
            cx,
            at + dvec2(24. + title_width, 16.),
            "No login required.",
        );
        self.file_source_pill(
            cx,
            x + width - 14.,
            at.y + 8.,
            "Ready",
            colors.success,
            colors.primary_foreground,
        );
        at.y += fluffle.size.y;
        if let Some(error) = &panel.error {
            at.y +=
                self.settings_paragraph(cx, at.x, at.y + 8., width, error, colors.destructive) + 8.;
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

    pub(in crate::app::settings) fn file_source_button(&mut self, cx: &mut Cx2d, at: Vec2d, text: &str, enabled: bool) -> Rect {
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

    /// A status pill whose right edge is at `right`.
    fn file_source_pill(
        &mut self,
        cx: &mut Cx2d,
        right: f64,
        top: f64,
        text: &str,
        color: u32,
        ink: u32,
    ) -> Rect {
        let width = tags::measure(cx, &mut self.empty_label, text) + 24.;
        let pill = Rect {
            pos: dvec2(right - width, top),
            size: dvec2(width, 32.),
        };
        self.pill(cx, pill, color);
        self.settings_button_label(cx, pill, text, ink);
        pill
    }

    /// Link text in the primary colour with an underline, as the React pages draw it.
    fn settings_link(&mut self, cx: &mut Cx2d, at: Vec2d, text: &str) -> Rect {
        let colors = self.palette();
        let bounds = Rect {
            pos: at,
            size: dvec2(tags::measure(cx, &mut self.empty_label, text), 22.),
        };
        self.empty_label.color = Vec4f::from_u32(colors.primary);
        self.empty_label.draw_abs(cx, bounds.pos, text);
        self.pill(
            cx,
            Rect {
                pos: bounds.pos + dvec2(0., 19.),
                size: dvec2(bounds.size.x, 1.),
            },
            colors.primary,
        );
        bounds
    }
}
