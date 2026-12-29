use super::{
    render::{inset, rect, wrap},
    *,
};
use crate::app::{chrome, tags};

const DESCRIPTION: &str = "One action of your choice, beside the main button in the corner. The others stay inside the main button.";
const SIZE: f64 = 48.;
const HEIGHT: f64 = SIZE + 8. + 18.;

pub(super) fn title(page: Page) -> &'static str {
    match page {
        Page::Gallery => "Library",
        Page::Explore => "Explore",
        Page::File => "Open post in Library",
        Page::Post => "Open post in Explore",
    }
}

pub(super) fn label(page: Page, choice: Quick) -> &'static str {
    match choice {
        Quick::Add => "Add files",
        Quick::Sync => "Sync",
        Quick::Unread => "Unread only",
        Quick::Subscribe => "Subscribe",
        Quick::Vote if page == Page::File => "Star",
        Quick::Vote => "Vote",
        Quick::Delete => "Delete",
        Quick::Keep => "Keep",
        Quick::Share => "Share",
        Quick::Favorite => "Favorite",
        Quick::None => "None",
    }
}

impl Gallery {
    pub(super) fn draw_quick_choices(
        &mut self,
        cx: &mut Cx2d,
        x: f64,
        top: f64,
        width: f64,
        colors: Palette,
    ) -> f64 {
        let description = wrap(cx, &mut self.info_value, DESCRIPTION, width);
        let mut y = top + 60. + description.len() as f64 * 19.5;
        let groups = PAGES.map(|page| {
            if page != Page::Gallery {
                y += 41.;
            }
            let heading = y;
            y += 34.5;
            let mut left = x;
            let choices = page
                .choices()
                .iter()
                .map(|&choice| {
                    let icon_width = if page == Page::Post && choice == Quick::Vote {
                        89.
                    } else {
                        SIZE
                    };
                    let w =
                        tags::measure(cx, &mut self.counter, label(page, choice)).max(icon_width);
                    if left > x && left + w > x + width {
                        left = x;
                        y += HEIGHT + 12.;
                    }
                    let bounds = rect(left, y, w, HEIGHT);
                    left += w + 14.;
                    (choice, bounds, icon_width)
                })
                .collect::<Vec<_>>();
            y += HEIGHT;
            let selected = self.welcome.appearance.action(page);
            let (note, link) = match selected {
                Quick::Keep if self.viewer_actions.keep_all => (
                    "This device keeps every file, so there is nothing to keep and no button shows here.",
                    Some((Action::OpenSync, "Open Sync to turn off Keep every file.")),
                ),
                Quick::Subscribe => ("The button shows while you search for something.", None),
                Quick::Unread if !self.settings.tracking => (
                    "Unread only needs History to know what you have seen, so no button shows here.",
                    Some((Action::OpenExtra, "Open Extra to turn on History.")),
                ),
                Quick::Vote if page == Page::File && !self.stars_enabled => (
                    "Gallery stars are off, so no button shows here.",
                    Some((Action::OpenExtra, "Open Extra to turn it on.")),
                ),
                _ => ("", None),
            };
            let lines = if note.is_empty() {
                vec![]
            } else {
                wrap(cx, &mut self.info_value, note, width)
            };
            let note_y = y + 12.;
            if !lines.is_empty() {
                y = note_y + 19.5 * lines.len() as f64;
            }
            let link = link.map(|(action, text)| {
                let lines = wrap(cx, &mut self.info_value, text, width);
                let top = y + 4.;
                y = top + 19.5 * lines.len() as f64;
                (action, top, lines)
            });
            (page, heading, choices, selected, note_y, lines, link)
        });
        self.welcome_panel(
            cx,
            rect(x - 20., top, width + 40., y + 20. - top),
            colors.section,
        );
        self.info_title
            .draw_abs(cx, dvec2(x, top + 20.), "QUICK BUTTON");
        for (i, line) in description.iter().enumerate() {
            self.info_value
                .draw_abs(cx, dvec2(x, top + 48. + i as f64 * 19.5), line);
        }
        let previous = self.counter.color;
        for (page, heading, choices, selected, note_y, lines, link) in groups {
            if page != Page::Gallery {
                self.surface.color = Vec4f::from_u32(colors.outline);
                self.surface.draw_abs(cx, rect(x, heading - 21., width, 1.));
            }
            self.bar_text.color = Vec4f::from_u32(colors.foreground);
            self.bar_text.draw_abs(cx, dvec2(x, heading), title(page));
            for (choice, bounds, w) in choices {
                let icon = rect(bounds.pos.x, bounds.pos.y, w, SIZE);
                let active = selected == choice;
                if active {
                    self.welcome_round(cx, inset(icon, -5.), 19., colors.primary);
                    self.welcome_round(cx, inset(icon, -3.), 17., colors.section);
                }
                let radius = if active { 14. } else { 24. };
                if choice == Quick::None {
                    self.quick_none.color = Vec4f::from_u32(colors.outline);
                    self.quick_none.draw_vars.set_dyn_instance(
                        cx,
                        id!(radius),
                        &[(radius - 1.) / 2.],
                    );
                    self.quick_none.draw_abs(cx, icon);
                } else {
                    self.welcome_round(cx, icon, radius, colors.muted);
                    let pos = icon.pos + dvec2(12., 12.);
                    let glyph = match choice {
                        Quick::Add => &mut self.add_icon,
                        Quick::Sync => &mut self.refresh_icon,
                        Quick::Unread => &mut self.hidden_icon,
                        Quick::Subscribe => &mut self.rss_icon,
                        Quick::Vote if page == Page::File => &mut self.star_icon,
                        Quick::Vote => {
                            chrome::glyph(
                                cx,
                                &mut self.explore_vote_down_icon,
                                pos + dvec2(41., 0.),
                                24.,
                                colors.foreground,
                            );
                            self.surface.color = Vec4f::from_u32(colors.outline);
                            self.surface.draw_abs(cx, rect(pos.x + 32., pos.y, 1., 24.));
                            &mut self.explore_vote_up_icon
                        }
                        Quick::Delete => &mut self.delete_icon,
                        Quick::Keep => &mut self.keep_icon,
                        Quick::Share => &mut self.explore_share_icon,
                        Quick::Favorite => &mut self.account_heart_icon,
                        Quick::None => unreachable!(),
                    };
                    chrome::glyph(cx, glyph, pos, 24., colors.foreground);
                }
                self.counter.color = Vec4f::from_u32(if active {
                    colors.foreground
                } else {
                    colors.muted_foreground
                });
                self.counter
                    .draw_abs(cx, bounds.pos + dvec2(0., SIZE + 8.), label(page, choice));
                self.welcome_target(cx, bounds, Action::Quick(page, choice), colors.ring);
            }
            for (i, line) in lines.iter().enumerate() {
                self.info_value
                    .draw_abs(cx, dvec2(x, note_y + i as f64 * 19.5), line);
            }
            if let Some((action, top, lines)) = link {
                self.info_value.color = Vec4f::from_u32(colors.primary);
                let mut right: f64 = 0.;
                for (i, line) in lines.iter().enumerate() {
                    let line_width = tags::measure(cx, &mut self.info_value, line);
                    right = right.max(line_width);
                    let line_y = top + i as f64 * 19.5;
                    self.info_value.draw_abs(cx, dvec2(x, line_y), line);
                    self.surface.color = Vec4f::from_u32(colors.primary);
                    self.surface
                        .draw_abs(cx, rect(x, line_y + 17., line_width, 1.));
                }
                self.welcome_target(
                    cx,
                    rect(x, top, right, 19.5 * lines.len() as f64),
                    action,
                    colors.ring,
                );
                self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
            }
        }
        self.counter.color = previous;
        y + 20.
    }
}
