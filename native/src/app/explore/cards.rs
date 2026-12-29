use super::*;
use crate::library_sources::source_key;
use makepad_widgets::shader::draw_text::TextOverflow;

const DARK: u32 = 0x2e2e2e9e;
const GOLD: u32 = 0xffc87cff;
const INK: u32 = 0x634000ff;
const WHITE: u32 = 0xffffffff;
const REASONS_WIDTH: f64 = 160.;
const REASONS_HEIGHT: f64 = 22.;
const BADGE_SIZE: f64 = 24.;
const BADGE_INSET: f64 = 8.;
const BADGE_GAP: f64 = 3.2;
const MAX_SHOWN_SOURCES: usize = 3;

fn score_width(cx: &mut Cx2d, text: &mut DrawText, score: &str, can_vote: bool) -> f64 {
    tags::measure(cx, text, score) + if can_vote { 30. } else { 16. }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Favorite,
    Upvote,
    Cycle,
}

fn chip(pos: Vec2d, width: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, 24.),
    }
}

impl Gallery {
    pub(super) fn explore_card_action_width(&mut self, cx: &mut Cx2d, index: usize) -> f64 {
        let post = &self.explore.posts[index];
        let can_vote = self
            .explore
            .sites
            .iter()
            .any(|site| site.id == post.site_id && site.enabled && site.can_vote);
        24. + if can_vote || post.score.is_some() {
            let score = post
                .score
                .map_or_else(|| "—".into(), |score| score.to_string());
            4. + score_width(cx, &mut self.empty_label, &score, can_vote)
        } else {
            0.
        }
    }

    pub(super) fn draw_card_actions(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        head: usize,
        index: usize,
    ) {
        self.draw_card_sources(cx, bounds, head, index);
        if bounds.size.y < 32. || bounds.size.x < 40. {
            return;
        }
        let post = &self.explore.posts[index];
        let local = post.site_id == "library";
        let unavailable = super::local_history::unavailable(post, self.offline);
        let site = self.explore.sites.iter().find(|s| s.id == post.site_id);
        let can_vote = site.is_some_and(|s| s.enabled && s.can_vote);
        let allowed = self.explore.can_favorite(post);
        let (favorite, voted, score) = (post.favorited, post.voted == Some(1), post.score);
        if self.explore.subscriptions() {
            if let Some(reasons) = self
                .explore
                .reasons
                .get(&(post.site_id.clone(), post.remote_id.clone()))
                .filter(|reasons| !reasons.is_empty())
                .map(|reasons| reasons.join(", "))
            {
                self.draw_card_reasons(cx, bounds, &reasons);
            }
        }
        if local {
            if unavailable {
                let badge = chip(bounds.pos + dvec2(bounds.size.x - 32., 8.), 24.);
                self.pill(cx, badge, DARK);
                chrome::glyph(
                    cx,
                    &mut self.offline_icon,
                    badge.pos + dvec2(4., 4.),
                    16.,
                    WHITE,
                );
            }
            return;
        }
        let heart = chip(bounds.pos + bounds.size - dvec2(32., 32.), 24.);
        self.explore.actions.push((heart, index, Action::Favorite));
        self.pill(
            cx,
            heart,
            if favorite {
                GOLD
            } else if allowed {
                DARK
            } else {
                0x2e2e2e5f
            },
        );
        let icon = if favorite {
            &mut self.explore_filled_heart_icon
        } else {
            &mut self.account_heart_icon
        };
        chrome::glyph(
            cx,
            icon,
            heart.pos + dvec2(4., 4.),
            16.,
            if favorite {
                INK
            } else if allowed {
                WHITE
            } else {
                0xffffff99
            },
        );
        if !can_vote && score.is_none() {
            return;
        }
        let label = score.map_or_else(|| "—".into(), |score| score.to_string());
        let width = score_width(cx, &mut self.empty_label, &label, can_vote);
        let vote = chip(heart.pos - dvec2(4. + width, 0.), width);
        if vote.pos.x < bounds.pos.x + 8. {
            return;
        }
        let voted = can_vote && voted;
        let color = if voted { INK } else { WHITE };
        self.pill(cx, vote, if voted { GOLD } else { DARK });
        if can_vote {
            self.explore.actions.push((vote, index, Action::Upvote));
            let icon = if voted {
                &mut self.explore_vote_up_filled_icon
            } else {
                &mut self.explore_vote_up_icon
            };
            chrome::glyph(cx, icon, vote.pos + dvec2(8., 6.), 12., color);
        }
        let old = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(color);
        self.empty_label.draw_abs(
            cx,
            vote.pos + dvec2(if can_vote { 22. } else { 8. }, 4.),
            &label,
        );
        self.empty_label.color = old;
    }

    fn draw_card_sources(&mut self, cx: &mut Cx2d, bounds: Rect, head: usize, active: usize) {
        let members = self
            .explore
            .stacks
            .as_ref()
            .and_then(|stacks| stacks.members(head))
            .unwrap_or(std::slice::from_ref(&head));
        let stacked = members.len() > 1;
        if !stacked && (bounds.size.y < 32. || bounds.size.x < 40.) {
            return;
        }

        let mut sources = Vec::new();
        let mut active_source = 0;
        for &member in members {
            let post = &self.explore.posts[member];
            let local = post.site_id == "library";
            let url = self
                .explore
                .sites
                .iter()
                .find(|site| site.id == post.site_id)
                .map_or(post.source_url.as_str(), |site| site.base_url.as_str());
            let key = if local {
                "local".into()
            } else {
                source_key(url).unwrap_or_else(|| format!("provider:{}", post.site_id))
            };
            let logo = Self::account_logo_index(url);
            let existing = sources.iter().position(|(existing, _, _)| existing == &key);
            let source = existing.unwrap_or(sources.len());
            if member == active {
                active_source = source;
            }
            if existing.is_none() {
                sources.push((key, local, logo));
            }
        }

        let (shown, hidden) = visible_sources(sources.len(), active_source);
        let full = bounds.size.y >= 2. * BADGE_SIZE + BADGE_INSET + BADGE_GAP
            && bounds.size.x >= 2. * BADGE_SIZE + BADGE_INSET + BADGE_GAP;
        let (shown, hidden) = if full {
            (shown, hidden)
        } else {
            (vec![active_source], 0)
        };
        let inset = BADGE_INSET.min((bounds.size.y - BADGE_SIZE).max(0.));
        let size = BADGE_SIZE.min(bounds.size.y).min(bounds.size.x);
        let origin = bounds.pos + dvec2(inset, inset);
        let count = shown.len() + usize::from(hidden > 0);
        let stride = size + BADGE_GAP;
        if stacked {
            let hit = Rect {
                pos: origin,
                size: dvec2(
                    size + (count.min(2) - 1) as f64 * stride,
                    size + (count.div_ceil(2) - 1) as f64 * stride,
                ),
            };
            self.explore.actions.push((hit, head, Action::Cycle));
        }
        let fill = if stacked { 0x141414d9 } else { DARK };
        for (i, source) in shown.into_iter().enumerate() {
            let pos = origin + dvec2((i % 2) as f64 * stride, (i / 2) as f64 * stride);
            let badge = Rect {
                pos,
                size: dvec2(size, size),
            };
            if stacked && source == active_source {
                self.pill(
                    cx,
                    Rect {
                        pos: pos - dvec2(2., 2.),
                        size: badge.size + dvec2(4., 4.),
                    },
                    GOLD,
                );
            }
            self.pill(cx, badge, fill);
            let icon_size = size * (16. / BADGE_SIZE);
            let icon = Rect {
                pos: pos + dvec2((size - icon_size) * 0.5, (size - icon_size) * 0.5),
                size: dvec2(icon_size, icon_size),
            };
            let (_, local, logo) = &sources[source];
            if *local {
                chrome::glyph(cx, &mut self.image_icon, icon.pos, icon_size, 0xffffffb3);
            } else {
                self.draw_account_logo_with_ink(cx, *logo, icon, 0xffffffb3);
            }
        }
        if hidden > 0 {
            let i = count - 1;
            let pos = origin + dvec2((i % 2) as f64 * stride, (i / 2) as f64 * stride);
            self.pill(cx, chip(pos, size), fill);
            let label = format!("+{hidden}");
            let old = self.empty_label.text_style.font_size;
            self.empty_label.text_style.font_size = 7.5;
            let width = tags::measure(cx, &mut self.empty_label, &label);
            self.empty_label
                .draw_abs(cx, pos + dvec2((size - width) * 0.5, 6.), &label);
            self.empty_label.text_style.font_size = old;
        }
    }

    fn draw_card_reasons(&mut self, cx: &mut Cx2d, tile: Rect, label: &str) {
        let inset = 8.;
        let padding = 8.;
        let max_width = REASONS_WIDTH.min(tile.size.x - 2. * inset) - 2. * padding;
        let old_overflow = self.empty_label.text_overflow;
        self.empty_label.text_overflow = TextOverflow::Ellipsis;
        let laidout = self.empty_label.layout(
            cx,
            0.,
            0.,
            Some(max_width as f32),
            false,
            Align::default(),
            label,
        );
        self.empty_label.text_overflow = old_overflow;
        if laidout.rows.is_empty() {
            return;
        }
        let text_width = (laidout.size_in_lpxs.width as f64).min(max_width);
        let width = text_width + 2. * padding;
        let pos = tile.pos + dvec2(tile.size.x - inset - width, inset);
        self.pill(
            cx,
            Rect {
                pos,
                size: dvec2(width, REASONS_HEIGHT),
            },
            DARK,
        );
        let old_color = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(WHITE);
        self.empty_label.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(pos + dvec2(padding, 3.)),
                width: Size::Fixed(text_width),
                ..Default::default()
            },
            &laidout,
        );
        self.empty_label.color = old_color;
    }
}

fn visible_sources(count: usize, active: usize) -> (Vec<usize>, usize) {
    let shown = count.min(MAX_SHOWN_SOURCES);
    let mut indices: Vec<_> = (0..shown).collect();
    if active >= shown && shown != 0 {
        indices[shown - 1] = active;
    }
    (indices, count - shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_badges_keep_the_active_icon_and_count_hidden_sites() {
        assert_eq!(visible_sources(2, 1), (vec![0, 1], 0));
        assert_eq!(visible_sources(6, 5), (vec![0, 1, 5], 3));
        assert_eq!(visible_sources(6, 2), (vec![0, 1, 2], 3));
        assert_eq!(
            source_key("http://static2.e621.net/posts/42").as_deref(),
            Some("e621")
        );
        assert_eq!(
            source_key("http://example.test:9000/posts/42").as_deref(),
            Some("example.test")
        );
        assert_eq!(
            source_key("https://www.e621.net/posts/7"),
            source_key("https://static2.e621.net/posts/9")
        );
        assert_ne!(
            source_key("https://danbooru.donmai.us/posts/7"),
            source_key("https://e621.net/posts/7")
        );
        assert_eq!(visible_sources(0, 0), (vec![], 0));
    }
}
