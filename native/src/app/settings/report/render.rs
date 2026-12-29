use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::chrome;
use crate::app::tags;

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width.max(0.), height.max(0.)),
    }
}

impl Gallery {
    pub(in crate::app) fn draw_settings_report(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let body = content(frame);
        let x = body.pos.x;
        let width = body.size.x;
        let mut panel = std::mem::take(&mut self.settings.report);
        panel.targets.clear();
        panel.field = None;
        let screen = format!("{}×{}", frame.size.x.round(), frame.size.y.round());
        if screen != panel.screen {
            panel.screen = screen;
            panel.issue = None;
        }
        let start = body.pos.y - panel.progress_scroll;
        let mut y = start;
        cx.push_clip_rect(self.edge_frame(frame));
        let back = self.draw_accounts_header(
            cx,
            rect(
                frame.pos - dvec2(0., panel.progress_scroll),
                frame.size.x,
                frame.size.y,
            ),
            "Report issue",
            "Back to Settings",
        );
        panel.targets.push((back, Action::Back));
        if let Some(report) = &panel.report {
            y += self.settings_paragraph(cx, x, y, width,
                "Nothing leaves this device until you send it. Addresses, file names and quoted text are already taken out of the log. The issue opens on GitHub with everything below, and you can change any of it there before sending.",
                colors.muted_foreground) + 22.;
            self.info_title.color = Vec4f::from_u32(colors.foreground);
            self.info_title.draw_abs(cx, dvec2(x, y), "What happened");
            y += 28.;
            let field = rect(dvec2(x, y), width, 100.);
            self.draw_segment_with_state(cx, field, Face::Single, false, false);
            panel.field = Some(field);
            panel.targets.push((field, Action::Description));
            y += field.size.y + 10.;
            let open = self.report_button(cx, dvec2(x, y), "Open GitHub issue", true, true);
            panel.targets.push((open, Action::Open));
            y += open.size.y + 10.;
            y += self.settings_paragraph(cx, x, y, width,
                "The issue opens in your browser, ready to read and send. Sending needs a GitHub account.",
                colors.muted_foreground) + 20.;
            let issue = panel
                .issue
                .get_or_insert_with(|| report.issue(&panel.draft, &panel.screen));
            if issue.removed != 0 || !issue.fits {
                let message = if issue.fits {
                    format!("The issue leaves out the {} oldest log lines. Use Copy report to keep the whole report.", issue.removed)
                } else {
                    "This report is too long for GitHub's form, so it opens empty. Use Copy report to keep the whole report.".into()
                };
                y += self.settings_paragraph(cx, x, y, width, &message, colors.muted_foreground)
                    + 16.;
            }
            let version = format!("{} ({})", report.version, report.commit);
            let system = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
            let rows = [
                ("App version", version.as_str()),
                ("Platform", report.platform.as_str()),
                ("System", system.as_str()),
                ("Screen", panel.screen.as_str()),
                ("Database schema", report.schema.as_str()),
            ];
            self.info_title.draw_abs(cx, dvec2(x, y), "Device");
            y += 28.;
            let label_width = rows
                .iter()
                .map(|(key, _)| tags::measure(cx, &mut self.info_value, key))
                .fold(0., f64::max);
            let value_x = x + 14. + label_width + 16.;
            let value_width = (x + width - 14. - value_x).max(1.);
            let rows = rows.map(|(key, value)| {
                let lines = chrome::notice_lines(value, value_width, |text| {
                    tags::measure(cx, &mut self.info_value, text)
                });
                (key, lines)
            });
            let row_height =
                rows.iter().map(|(_, lines)| lines.len()).sum::<usize>() as f64 * 19. + 24.;
            let row = rect(dvec2(x, y), width, row_height);
            self.draw_segment_with_state(cx, row, Face::Single, false, false);
            let mut top = y + 12.;
            for (key, lines) in rows {
                self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
                self.info_value.draw_abs(cx, dvec2(x + 14., top), key);
                self.info_value.color = Vec4f::from_u32(colors.foreground);
                for line in lines {
                    self.info_value.draw_abs(cx, dvec2(value_x, top), line);
                    top += 19.;
                }
            }
            y += row.size.y + 24.;
            self.info_title.draw_abs(cx, dvec2(x, y), "Background work");
            y += 28.;
            let jobs = report
                .jobs
                .iter()
                .flat_map(|job| {
                    chrome::notice_lines(job, (width - 28.).max(1.), |text| {
                        tags::measure(cx, &mut self.info_value, text)
                    })
                })
                .collect::<Vec<_>>();
            let row = rect(dvec2(x, y), width, jobs.len() as f64 * 19. + 24.);
            self.draw_segment_with_state(cx, row, Face::Single, false, false);
            for (i, line) in jobs.into_iter().enumerate() {
                self.info_value
                    .draw_abs(cx, dvec2(x + 14., y + 12. + i as f64 * 19.), line);
            }
            y += row.size.y + 24.;
            self.info_title.draw_abs(cx, dvec2(x, y), "Logs");
            y += 28.;
            let toggle = rect(dvec2(x, y), width, 47.);
            self.draw_segment_with_state(cx, toggle, Face::Single, false, false);
            chrome::glyph(
                cx,
                &mut self.report_logs_icon,
                dvec2(x + 14., y + 13.),
                20.,
                colors.muted_foreground,
            );
            self.bar_text.color = Vec4f::from_u32(colors.foreground);
            self.bar_text
                .draw_abs(cx, dvec2(x + 46., y + 14.), "Turn on logs");
            let switch = rect(dvec2(x + width - 48., y + 14.), 34., 20.);
            self.pill(
                cx,
                switch,
                if report.logging {
                    colors.primary
                } else {
                    colors.button
                },
            );
            self.pill(
                cx,
                rect(
                    switch.pos + dvec2(if report.logging { 16. } else { 2. }, 2.),
                    16.,
                    16.,
                ),
                if report.logging {
                    colors.primary_foreground
                } else {
                    colors.muted_foreground
                },
            );
            if !panel.busy {
                panel.targets.push((toggle, Action::Toggle));
            }
            y += toggle.size.y + 12.;
            if report.logging {
                let copy = self.report_button(cx, dvec2(x, y), "Copy report", false, true);
                panel.targets.push((copy, Action::Copy));
                y += copy.size.y + 10.;
                let message = if report.log().is_empty() {
                    "Nothing has gone wrong lately. Suspicious."
                } else {
                    report.log()
                };
                let lines = message
                    .lines()
                    .flat_map(|line| {
                        chrome::notice_lines(line, (width - 24.).max(1.), |value| {
                            tags::measure(cx, &mut self.empty_label, value)
                        })
                    })
                    .collect::<Vec<_>>();
                let logs = rect(dvec2(x, y), width, lines.len() as f64 * 18. + 24.);
                self.draw_segment_with_state(cx, logs, Face::Single, false, false);
                let edge = self.edge_frame(frame);
                for (i, line) in lines.into_iter().enumerate() {
                    let top = y + 12. + i as f64 * 18.;
                    if top + 18. > edge.pos.y && top < edge.pos.y + edge.size.y {
                        self.empty_label.draw_abs(cx, dvec2(x + 12., top), line);
                    }
                }
                y += logs.size.y;
            }
        } else if panel.error.is_none() {
            y += self.settings_paragraph(
                cx,
                x,
                y,
                width,
                "Reading the log…",
                colors.muted_foreground,
            );
        }
        if let Some(error) = &panel.error {
            y += self.settings_paragraph(cx, x, y, width, error, colors.destructive) + 10.;
            let retry =
                self.report_button(cx, dvec2(x, y), "Read the log again", false, !panel.busy);
            if !panel.busy {
                panel.targets.push((retry, Action::Reload));
            }
            y += retry.size.y + 8.;
            if panel.report.is_none() {
                let open =
                    self.report_button(cx, dvec2(x, y), "Open an empty GitHub issue", false, true);
                panel.targets.push((open, Action::Open));
                y += open.size.y;
            }
        }
        cx.pop_clip_rect();
        panel.overflow = (y + 28. - start - body.size.y).max(0.);
        panel.scroll_by(0.);
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .targets
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Action::Navigate(i))));
        }
        if let Some((r, _)) = panel.targets.iter().find(|(_, a)| Some(*a) == panel.focus) {
            self.focus_pill.draw_abs(cx, *r);
        }
        self.draw_notice(cx, frame);
        self.settings.report = panel;
    }

    fn report_button(
        &mut self,
        cx: &mut Cx2d,
        pos: Vec2d,
        label: &str,
        primary: bool,
        enabled: bool,
    ) -> Rect {
        let colors = self.palette();
        let r = rect(
            pos,
            tags::measure(cx, &mut self.empty_label, label) + 24.,
            34.,
        );
        self.pill(
            cx,
            r,
            if primary {
                colors.primary
            } else {
                colors.button
            },
        );
        let ink = if !enabled {
            colors.muted_foreground
        } else if primary {
            colors.primary_foreground
        } else {
            colors.foreground
        };
        self.settings_button_label(cx, r, label, ink);
        r
    }
}
