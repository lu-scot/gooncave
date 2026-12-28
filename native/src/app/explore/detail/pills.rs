use super::*;

const TAG_HEIGHT: f64 = 64. * 16.;

struct Pill<'a> {
    bounds: Rect,
    text: &'a str,
    group: usize,
    index: usize,
    marks: tags::Badges,
}

impl Detail {
    pub(super) fn draw_tags(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        top: f64,
        width: f64,
    ) -> f64 {
        let colors = g.palette();
        let mut y = top;
        let mut headings = Vec::new();
        let mut pills = Vec::new();
        let limit = if self.tags_expanded {
            f64::INFINITY
        } else {
            top + TAG_HEIGHT + FOLD_SLACK
        };
        if self.groups.is_empty() {
            g.info_value
                .draw_abs(cx, dvec2(left, y), "This post carries no tags.");
            y += 28.;
        }
        'groups: for (group, (category, entries)) in self.groups.iter().enumerate() {
            headings.push((y, category));
            y += 24.;
            let mut x = left;
            for (index, name) in entries.iter().enumerate() {
                let marks = tags::Badges::for_tag(name, &g.subscriptions, &g.blacklist);
                for piece in
                    chrome::notice_lines(name, (width - 16. - marks.width()).max(1.), |text| {
                        tags::measure(cx, &mut g.empty_label, text)
                    })
                {
                    let size = tags::measure(cx, &mut g.empty_label, piece) + 16. + marks.width();
                    if x > left && x + size > left + width {
                        x = left;
                        y += 28.;
                    }
                    if y > limit {
                        break 'groups;
                    }
                    pills.push(Pill {
                        bounds: within(dvec2(x, y), size, 20.),
                        text: piece,
                        group,
                        index,
                        marks,
                    });
                    x += size + 8.;
                }
            }
            y += 28.;
        }
        let source_y = y;
        let (cut, toggle) = fold_bounds(left, top, y + 20., TAG_HEIGHT, self.tags_expanded);
        self.tag_toggle = toggle;
        for (row, category) in headings {
            if row + 20. > cut {
                break;
            }
            g.info_label.color = Vec4f::from_u32(tags::palette(category, colors).2);
            g.info_label
                .draw_abs(cx, dvec2(left, row), &category.to_uppercase());
        }
        for Pill {
            bounds,
            text,
            group,
            index,
            marks,
        } in pills
        {
            if bounds.pos.y + bounds.size.y > cut {
                break;
            }
            let (badge, ink, _) = tags::palette(&self.groups[group].0, colors);
            g.capsule.color = Vec4f::from_u32(badge);
            if toggle.is_some() && !self.tags_expanded {
                g.capsule.color.w *= fold_opacity(cut - bounds.pos.y);
            }
            g.capsule.draw_abs(cx, bounds);
            marks.draw(cx, &mut g.user_round_icon, &mut g.ban_icon, bounds, ink);
            self.tag_targets.push((bounds, group, index));
            g.empty_label.color = Vec4f::from_u32(ink);
            g.empty_label.draw_abs(cx, bounds.pos + dvec2(8., 3.), text);
        }
        g.empty_label.color = Vec4f::from_u32(colors.foreground);
        g.info_label.color = Vec4f::from_u32(colors.foreground);
        g.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        if source_y + 20. <= cut {
            g.info_label
                .draw_abs(cx, dvec2(left, source_y + 3.), "Sources:");
            let label_width = tags::measure(cx, &mut g.info_label, "Sources:");
            g.info_value.draw_abs(
                cx,
                dvec2(left + label_width + 4., source_y + 3.),
                &g.explore.posts[self.index].site_name,
            );
        }
        draw_fold_toggle(g, cx, toggle, cut, self.tags_expanded)
    }
}
