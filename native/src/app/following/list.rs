use super::*;
use accounts::list::{content, Face};

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        pos: dvec2(x, y),
        size: dvec2(w.max(1.), h),
    }
}

fn width(cx: &mut Cx2d, text: &mut DrawText, label: &str) -> f64 {
    text.layout(cx, 0., 0., None, false, Align::default(), label)
        .size_in_lpxs
        .width as f64
}

impl Gallery {
    fn following_label(&mut self, cx: &mut Cx2d, r: Rect, text: &str, color: u32) {
        let old = self.info_value.color;
        self.info_value.color = Vec4f::from_u32(color);
        let (label, w) = chrome::fit_label(text, r.size.x, |s| width(cx, &mut self.info_value, s));
        self.info_value.draw_abs(
            cx,
            r.pos + dvec2((r.size.x - w) / 2., (r.size.y - 18.) / 2.),
            &label,
        );
        self.info_value.color = old;
    }
    fn following_paragraph(&mut self, cx: &mut Cx2d, bounds: Rect, text: &str) -> f64 {
        let layout = self.info_value.layout(
            cx,
            0.,
            0.,
            Some(bounds.size.x as f32),
            true,
            Align::default(),
            text,
        );
        self.info_value.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(bounds.pos),
                width: Size::Fixed(bounds.size.x),
                height: Size::fit(),
                ..Default::default()
            },
            &layout,
        );
        layout.rows.len() as f64 * 20. + 12.
    }

    pub(super) fn following_group_header(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        viewport: Rect,
        title: &str,
        count: usize,
        group: usize,
        actions: &mut Vec<(Rect, Action)>,
    ) {
        let colors = self.palette();
        let heading = format!("{title} · {count}");
        self.info_value
            .draw_abs(cx, bounds.pos + dvec2(20., 25.), &heading);
        if count == 0 || (group == 0 && self.following.text.is_some()) {
            return;
        }
        let pencil = rect(
            bounds.pos.x + bounds.size.x - 48.,
            bounds.pos.y + 20.,
            28.,
            28.,
        );
        chrome::glyph(
            cx,
            &mut self.pencil_icon,
            pencil.pos + dvec2(6., 6.),
            16.,
            if self.following.editing[group] {
                colors.primary
            } else {
                colors.muted_foreground
            },
        );
        if let Some(hit) = super::covers::clipped(pencil, viewport) {
            actions.push((hit, Action::Edit(group)));
        }
    }

    pub(super) fn draw_following_expand(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        viewport: Rect,
        group: usize,
        actions: &mut Vec<(Rect, Action)>,
    ) {
        let colors = self.palette();
        let text = if self.following.expanded[group] {
            "Show less"
        } else {
            "Show more"
        };
        let old_color = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(colors.primary);
        let text_width = width(cx, &mut self.empty_label, text);
        self.empty_label
            .draw_abs(cx, bounds.pos + dvec2(0., (bounds.size.y - 16.) / 2.), text);
        self.empty_label.color = old_color;
        let hit = Rect {
            pos: bounds.pos - dvec2(12., 0.),
            size: dvec2(text_width + 24., bounds.size.y),
        };
        if let Some(hit) = super::covers::clipped(hit, viewport) {
            actions.push((hit, Action::Expand(group)));
        }
    }

    pub(in crate::app) fn draw_following(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let edge = self.edge_frame(frame);
        self.surface.color = Vec4f::from_u32(colors.page);
        self.surface.draw_abs(cx, edge);
        if frame.size.x >= chrome::WIDE {
            self.draw_navigation(cx, frame, Some(4));
        }
        let blacklist = self.following.blacklist;
        let back = self.draw_accounts_header(
            cx,
            frame,
            if blacklist {
                "Blacklist"
            } else {
                "Subscriptions"
            },
            "Back to Settings",
        );
        let gutter = self.following.scrollbar.gutter(frame);
        let mut body = content(frame);
        body.size.x -= gutter;
        let mut drawing_body = body;
        drawing_body.size.y = (edge.pos.y + edge.size.y - body.pos.y).max(0.);
        let mut actions = vec![(back, Action::Back)];
        let mut fields = [None; 3];
        let x = body.pos.x;
        let w = body.size.x;
        let top = body.pos.y - self.following.scroll;
        let mut y = top;
        cx.begin_turtle(
            Walk {
                abs_pos: Some(body.pos),
                width: Size::Fixed(w),
                height: Size::Fixed(drawing_body.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        let search = normalized(&self.following.draft);
        let duplicate = !search.is_empty() && self.following.duplicate(&search);
        let enabled = self.following.can_add(&search);
        let bw = if blacklist {
            if duplicate {
                68.
            } else {
                51.
            }
        } else if duplicate {
            92.
        } else {
            80.
        };
        let input = rect(x, y, w - bw - 36., 32.);
        self.pill(cx, input, colors.muted);
        if y >= body.pos.y && y + 32. <= body.pos.y + body.size.y {
            fields[0] = Some(input);
        }
        let add = rect(x + w - bw - 28., y, bw, 32.);
        self.pill(
            cx,
            add,
            if enabled {
                colors.primary
            } else {
                colors.primary & 0xffffff80
            },
        );
        self.following_label(
            cx,
            add,
            if blacklist {
                if duplicate {
                    "Hidden"
                } else {
                    "Hide"
                }
            } else if duplicate {
                "Subscribed"
            } else {
                "Subscribe"
            },
            if enabled {
                colors.primary_foreground
            } else {
                colors.primary_foreground & 0xffffff80
            },
        );
        if enabled {
            actions.push((add, Action::Add));
        }
        let help = rect(x + w - 16., y + 8., 16., 16.);
        self.pill(cx, help, colors.primary);
        self.following_label(cx, help, "?", colors.primary_foreground);
        actions.push((rect(x + w - 24., y, 24., 32.), Action::Help));
        y += 44.;
        if self.following.help && blacklist {
            y+=self.following_paragraph(cx,rect(x,y,w,0.),"Hides files and booru results with these tags, except a tag you search for. Paste a list split by spaces or commas.");
        } else if self.following.help {
            y+=self.following_paragraph(cx,rect(x,y,w,0.),"Searches, artists and pools are stored in GoonCave and run on every configured booru. Spaces and operators such as score:>10 are kept. A single name that is an artist is followed as one: it is also synced both ways with each FurAffinity account’s watchlist, so following or unfollowing on either side is copied to the other. Other tags are never followed on FurAffinity.");
        }
        let query = self.following.filter.text.trim().to_owned();
        let hidden = self.following.filter.hidden.len();
        let count = self.following.sites.len();
        for (show, label, action) in [
            (
                !query.is_empty(),
                format!("“{query}” ×"),
                Action::ClearFilter,
            ),
            (
                hidden > 0,
                format!("{} of {count} sites ×", count.saturating_sub(hidden)),
                Action::AllSites,
            ),
        ] {
            if show {
                let chip = rect(
                    x,
                    y,
                    (width(cx, &mut self.info_value, &label) + 24.).min(w),
                    36.,
                );
                self.pill(cx, chip, colors.muted);
                self.following_label(cx, chip, &label, colors.foreground);
                actions.push((chip, action));
                y += 44.;
            }
        }
        if self.following.data.is_some() || self.following.blocked.is_some() {
            let data = self.following.data.take();
            let blocked = self.following.blocked.take();
            let filter = &self.following.filter;
            let mut groups: [Vec<(&str, Option<Action>, Job)>; 2] = Default::default();
            let mut pools = Vec::new();
            if let Some(data) = &data {
                let shows = |name: &str| filter.shows(name, &self.following.sites, &data.site_hits);
                for tag in data.tags.iter().filter(|name| shows(name)) {
                    groups[usize::from(data.artist_searches.contains(tag))].push((
                        tag,
                        Some(Action::Search(tag.clone())),
                        Job::Remove(tag.clone()),
                    ));
                }
                for artist in data.artists.iter().filter(|name| shows(name)) {
                    groups[1].push((artist, None, Job::Artist(artist.clone(), false)));
                }
                pools.extend(data.pools.iter().filter(|pool| {
                    filter.matches(&pool.name) && !filter.hidden.contains(&pool.site_id)
                }));
            } else if let Some(list) = &blocked {
                groups[0].extend(
                    list.tags
                        .iter()
                        .map(|name| (name.as_str(), None, Job::Remove(name.clone()))),
                );
            }
            if groups.iter().all(Vec::is_empty) && pools.is_empty() {
                let message = if blacklist {
                    "Nothing hidden yet. Type a tag above, or paste a list."
                } else if data.as_ref().is_some_and(|d| {
                    d.tags.is_empty() && d.pools.is_empty() && d.artists.is_empty()
                }) {
                    "Nothing followed yet. Type a search or an artist name above, hit Subscribe next to a search in Explore, or open a comic or a pool and hit Subscribe at the top."
                } else {
                    "Nothing followed matches these filters."
                };
                y += self.following_paragraph(cx, rect(x, y, w, 0.), message);
            }
            for (i, items) in groups.into_iter().enumerate() {
                if (i != 0 || blacklist) && items.is_empty() {
                    continue;
                }
                let editing = i == 0 && self.following.text.is_some();
                let removing = self.following.editing[i];
                let remove_width = if removing {
                    if frame.size.x >= chrome::WIDE {
                        32.
                    } else {
                        40.
                    }
                } else {
                    0.
                };
                let mut pills = Vec::new();
                let mut left = x + 20.;
                let mut row = 0;
                let mut folded = false;
                if !editing {
                    for (n, (name, _, _)) in items.iter().enumerate() {
                        let logos: Vec<_> = self
                            .following
                            .sites
                            .iter()
                            .filter(|site| {
                                data.as_ref()
                                    .and_then(|d| d.site_hits.get(*name))
                                    .is_some_and(|ids| ids.contains(&site.id))
                            })
                            .map(|site| Self::account_logo_index(&site.base_url))
                            .collect();
                        let available = (w - 40.).max(1.);
                        let label_width = width(cx, &mut self.info_value, name);
                        let max_logos = ((available - remove_width - 44.) / 20.).max(0.) as usize;
                        let logo_count = logos.len().min(max_logos);
                        let trailing = if removing { 4. + remove_width } else { 14. };
                        let size =
                            (label_width + logo_count as f64 * 20. + 14. + trailing).min(available);
                        if left > x + 20. && left + size > x + w - 20. {
                            left = x + 20.;
                            row += 1;
                        }
                        if row >= 8 && !self.following.expanded[i] {
                            folded = true;
                            break;
                        }
                        pills.push((
                            rect(left, y + 58. + row as f64 * 42., size, 36.),
                            n,
                            logos,
                            logo_count,
                        ));
                        left += size + 6.;
                    }
                }
                let more = folded || row >= 8;
                let height =
                    78. + if editing {
                        196.
                    } else if pills.is_empty() {
                        0.
                    } else {
                        row.min(if folded { 7 } else { row }) as f64 * 42. + 36.
                    } + if more { 40. } else { 0. };
                let group = rect(x, y, w, height);
                self.draw_account_segment(cx, group, Face::Single);
                self.following_group_header(
                    cx,
                    group,
                    drawing_body,
                    if blacklist {
                        "HIDDEN TAGS"
                    } else {
                        ["SEARCHES", "ARTISTS"][i]
                    },
                    items.len(),
                    i,
                    &mut actions,
                );
                if i == 0 {
                    let end = if editing || items.is_empty() {
                        20.
                    } else {
                        48.
                    };
                    let toggle = rect(x + w - 96. - end, y + 20., 96., 28.);
                    self.following_label(
                        cx,
                        toggle,
                        if editing {
                            "Show as pills"
                        } else {
                            "Show as text"
                        },
                        colors.primary,
                    );
                    if let Some(hit) = super::covers::clipped(toggle, drawing_body) {
                        actions.push((hit, Action::Text));
                    }
                }
                if editing {
                    let area = rect(x + 20., y + 58., w - 40., 144.);
                    self.suggestion_surface.color = Vec4f::from_u32(colors.muted);
                    self.suggestion_surface.draw_abs(cx, area);
                    if area.pos.y >= body.pos.y {
                        fields[2] = Some(area);
                    }
                    let save = rect(x + 20., y + 214., 132., 32.);
                    self.pill(cx, save, colors.primary);
                    self.following_label(
                        cx,
                        save,
                        if blacklist {
                            "Save list"
                        } else {
                            "Save searches"
                        },
                        colors.primary_foreground,
                    );
                    actions.push((save, Action::Save));
                }
                for (pill, n, logos, count) in pills {
                    let Some(hit) = super::covers::clipped(pill, drawing_body) else {
                        continue;
                    };
                    let (name, open, remove) = &items[n];
                    self.pill(cx, pill, colors.muted);
                    let mut left = pill.pos.x + 14.;
                    for logo in logos.into_iter().take(count) {
                        self.draw_account_logo_with_ink(
                            cx,
                            logo,
                            rect(left, pill.pos.y + 10., 16., 16.),
                            colors.muted_foreground,
                        );
                        left += 20.;
                    }
                    let right = if removing { 4. + remove_width } else { 14. };
                    let space = pill.pos.x + pill.size.x - left - right;
                    let old_color = self.info_value.color;
                    self.info_value.color = Vec4f::from_u32(colors.foreground);
                    let (label, _) =
                        chrome::fit_label(name, space, |s| width(cx, &mut self.info_value, s));
                    self.info_value
                        .draw_abs(cx, dvec2(left, pill.pos.y + 9.), &label);
                    self.info_value.color = old_color;
                    if let Some(open) = open {
                        actions.push((hit, open.clone()));
                    }
                    if removing {
                        let clear = rect(
                            pill.pos.x + pill.size.x - remove_width,
                            pill.pos.y,
                            remove_width,
                            36.,
                        );
                        chrome::glyph(
                            cx,
                            &mut self.close_icon,
                            clear.pos + dvec2((remove_width - 16.) / 2., 10.),
                            16.,
                            colors.muted_foreground,
                        );
                        if let Some(hit) = super::covers::clipped(clear, drawing_body)
                            .filter(|_| !self.following.busy)
                        {
                            actions.push((hit, Action::Write(remove.clone())));
                        }
                    }
                }
                if more {
                    let toggle = rect(x + 20., y + height - 54., 112., 36.);
                    self.draw_following_expand(cx, toggle, drawing_body, i, &mut actions);
                }
                y += height + 12.;
            }
            y +=
                self.draw_followed_pools(cx, rect(x, y, w, 0.), drawing_body, &pools, &mut actions);
            if let Some(list) = &blocked {
                use blacklist::Target;
                let h = if frame.size.x >= chrome::WIDE {
                    36.
                } else {
                    44.
                };
                self.draw_account_segment(cx, rect(x, y, w, h + 68.), Face::Single);
                self.info_value
                    .draw_abs(cx, dvec2(x + 20., y + 20.), "ACTIVATE BLACKLIST ON");
                let segment = (w - 44.) / 3.;
                for (i, (target, name)) in [
                    (Target::Explore, "Explore"),
                    (Target::Subscriptions, "Subscriptions"),
                    (Target::Library, "Library"),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = rect(x + 20. + i as f64 * (segment + 2.), y + 48., segment, h);
                    let active = target.active(list);
                    let fill = match i {
                        0 => &mut self.first_segment,
                        1 => &mut self.segment,
                        _ => &mut self.last_segment,
                    };
                    fill.color =
                        Vec4f::from_u32(if active { colors.primary } else { colors.muted });
                    fill.draw_abs(cx, r);
                    self.following_label(
                        cx,
                        r,
                        name,
                        if active {
                            colors.primary_foreground
                        } else {
                            colors.foreground
                        },
                    );
                    if let Some(hit) = super::covers::clipped(r, drawing_body) {
                        actions.push((hit, Action::Write(Job::Target(target))));
                    }
                }
                y += h + 80.;
            }
            self.following.blocked = blocked;
            self.following.data = data;
        }
        cx.end_turtle();
        if edge != frame {
            let back = actions.remove(0);
            actions = std::iter::once(back)
                .chain(actions.into_iter().filter_map(|(bounds, action)| {
                    super::covers::clipped(bounds, body).map(|bounds| (bounds, action))
                }))
                .collect();
        }
        self.following.overflow = (y - top + 92. - body.size.y).max(0.);
        if self.following.scroll > self.following.overflow {
            self.following.scroll = self.following.overflow;
            self.area.redraw(cx);
        }
        if !self.following.busy && self.following.scrollbar.measure(self.following.overflow) {
            self.area.redraw(cx);
        }
        if gutter > 0. {
            if let Some(track) = self
                .following
                .scrollbar
                .track(self.following.overflow, self.following.scroll)
            {
                track.draw(
                    self,
                    cx,
                    self.following.scrollbar.drag_offset.is_some(),
                    None,
                );
            }
        }
        if self.following.filter.open {
            self.draw_following_filter(cx, frame);
            fields = [None, self.following.filter.editor(), None];
        } else {
            let lens = chrome::lens(frame);
            if !blacklist {
                self.pill(cx, lens, colors.primary);
                chrome::glyph(
                    cx,
                    &mut self.search_icon,
                    lens.pos + dvec2(18., 18.),
                    26.,
                    colors.primary_foreground,
                );
                actions.push((lens, Action::Filter));
            }
            if let Some((_, job)) = &self.following.undo {
                let text = match job {
                    Job::Restore(name, _) if blacklist => format!("“{name}” is shown again"),
                    Job::Restore(name, _) => format!("Unsubscribed from “{name}”"),
                    Job::Artist(name, _) => format!("Unfollowed {name}"),
                    Job::Pool(_, _, name, _) => format!("Unsubscribed from {name}"),
                    _ => unreachable!(),
                };
                let bounds = rect(x, lens.pos.y + 10., (w - 76.).min(430.), 44.);
                self.pill(cx, bounds, colors.muted);
                self.following_label(
                    cx,
                    rect(x + 12., bounds.pos.y, bounds.size.x - 80., 44.),
                    &text,
                    colors.foreground,
                );
                let undo = rect(x + bounds.size.x - 64., bounds.pos.y, 60., 44.);
                self.following_label(cx, undo, "Undo", colors.primary);
                actions.push((undo, Action::Undo));
            }
        }
        self.following.actions = actions;
        self.following.fields = fields;
        if let Some(input) = fields[0] {
            self.draw_completions(cx, frame, input, true);
        }
    }
}
