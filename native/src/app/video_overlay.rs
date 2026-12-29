use super::{chrome, App, Gallery, MediaLayout};
use makepad_widgets::{makepad_platform::event::TouchState, *};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Back,
    Toggle,
    More,
    Shortcut,
    Menu,
    Center,
    Arrow(isize),
}

pub(super) struct Actions {
    pub menu: bool,
    pub more: Option<Rect>,
    pub shortcut: Option<Rect>,
}

#[derive(Default)]
pub(super) struct Overlay {
    list: Option<DrawList2d>,
    areas: Vec<(Target, Area)>,
    center_tap: Option<(f64, Vec2d)>,
    playback: Option<(bool, usize)>,
}

fn is_double_tap(first: (f64, Vec2d), time: f64, point: Vec2d) -> bool {
    (0. ..=0.3).contains(&(time - first.0)) && (point - first.1).length() < 24.
}

fn center(rect: Rect) -> Rect {
    let width = rect.size.x / 3.;
    Rect {
        pos: rect.pos + dvec2(width, 0.),
        size: dvec2(width, rect.size.y),
    }
}

const TRANSPORT_INSET: f64 = 16.;

pub(super) fn transport_margin(layout: MediaLayout, fullscreen_actions: bool) -> f64 {
    let edge = if layout.back.is_none() && fullscreen_actions {
        super::viewer_actions::fullscreen_more_bounds(layout.toggle)
    } else {
        layout.toggle
    };
    (layout.media.pos.x + layout.media.size.x - edge.pos.x + 8. - TRANSPORT_INSET).max(0.)
}

pub(super) fn transport_labels(media_width: f64, margin: f64) -> (bool, bool) {
    // Preserve a touchable seek track after buttons, clock text and inner padding.
    let width = media_width - margin - 2. * TRANSPORT_INSET;
    (width >= 280., width >= 225.)
}

impl Gallery {
    pub(super) fn video_layout(&self, frame: Rect) -> Option<MediaLayout> {
        if self.explore.open {
            return self.explore_video_layout(frame);
        }
        let detail = self.detail.as_ref()?;
        detail.video.as_ref()?;
        Some(detail.layout(frame, &self.files[detail.index]))
    }

    pub(super) fn draw_media_buttons(&mut self, cx: &mut Cx2d, layout: MediaLayout) {
        self.capsule.color = Vec4f::from_u32(0x2e2e2e9e);
        let icon = if let Some(back) = layout.back {
            self.capsule.draw_abs(cx, back);
            chrome::glyph(
                cx,
                &mut self.back_icon,
                back.pos + dvec2(13.2, 13.2),
                17.6,
                0xffffffff,
            );
            &mut self.expand_icon
        } else {
            &mut self.shrink_icon
        };
        self.capsule.draw_abs(cx, layout.toggle);
        chrome::glyph(
            cx,
            icon,
            layout.toggle.pos + dvec2(13.2, 13.2),
            17.6,
            0xffffffff,
        );
    }

    pub(super) fn begin_video_overlay(&mut self, cx: &mut Cx2d) -> DrawList2d {
        let mut list = self
            .video_overlay
            .list
            .take()
            .unwrap_or_else(|| DrawList2d::new(cx));
        list.begin_popup_overlay(cx);
        list
    }

    pub(super) fn end_video_overlay(
        &mut self,
        cx: &mut Cx2d,
        mut list: DrawList2d,
        frame: Rect,
        layout: MediaLayout,
        actions: Actions,
    ) {
        // Keep each area's identity through redraws while a finger owns its capture.
        // Only the mouse hovers, so a finger there still reaches the player's own gestures.
        let hovered = |side| {
            self.nav_arrows
                .hovered
                .and_then(|(hovered, rect)| (hovered == side).then_some(rect))
                .filter(|_| layout.back.is_some())
        };
        let targets = [
            (Target::Menu, actions.menu.then_some(frame)),
            (Target::Back, layout.back),
            (Target::Toggle, Some(layout.toggle)),
            (Target::More, actions.more),
            (Target::Shortcut, actions.shortcut),
            (Target::Center, Some(center(layout.media))),
            (Target::Arrow(-1), hovered(-1)),
            (Target::Arrow(1), hovered(1)),
        ];
        for (target, rect) in targets {
            if let Some((_, area)) = self
                .video_overlay
                .areas
                .iter_mut()
                .find(|(t, _)| *t == target)
            {
                if let Some(rect) = rect {
                    cx.add_aligned_rect_area(area, rect);
                } else {
                    *area = Area::Empty;
                }
            } else {
                let mut area = Area::Empty;
                if let Some(rect) = rect {
                    cx.add_aligned_rect_area(&mut area, rect);
                }
                self.video_overlay.areas.push((target, area));
            }
        }
        list.end(cx);
        self.video_overlay.list = Some(list);
    }

    fn toggle_video_fullscreen(&mut self) {
        if self.explore.open {
            self.explore_video_toggle();
        } else if let Some(detail) = &mut self.detail {
            detail.toggle_fullscreen();
            self.close_viewer_menu();
        }
    }

    fn video_tap(&mut self, cx: &mut Cx, target: Target, start: Vec2d, end: Vec2d) {
        if target == Target::Toggle {
            self.toggle_video_fullscreen();
        } else if self.explore.open {
            self.explore_video_tap(cx, target, start, end);
        } else if target == Target::Back {
            self.close(cx);
        } else if let Target::Arrow(direction) = target {
            self.step(cx, direction);
        } else {
            self.viewer_action_tap(cx, self.area.rect(cx), start, end);
        }
        self.area.redraw(cx);
    }
}

impl App {
    pub(super) fn video_overlay_event(&mut self, cx: &mut Cx, event: &Event) -> bool {
        let Some(playback) = self.playing else {
            return false;
        };
        let widget = self.ui.widget(cx, ids!(gallery));
        let Some(mut gallery) = widget.borrow_mut::<Gallery>() else {
            return false;
        };
        if gallery.video_overlay.playback != Some(playback) {
            gallery.video_overlay.playback = Some(playback);
            gallery.video_overlay.center_tap = None;
        }
        if gallery.video_layout(gallery.area.rect(cx)).is_none() {
            return false;
        }
        let modal_input = matches!(
            event,
            Event::MouseDown(_)
                | Event::MouseUp(_)
                | Event::MouseMove(_)
                | Event::TouchUpdate(_)
                | Event::FingerCancel(_)
                | Event::KeyDown(_)
                | Event::BackPressed { .. }
                | Event::Scroll(_)
        );
        if modal_input && (gallery.trash.confirm.is_some() || gallery.removing_tag()) {
            gallery.confirm_input(cx, event);
            return true;
        }
        if modal_input && gallery.tag_menu_open() {
            gallery.tag_menu_input(cx, event);
            return true;
        }
        let controls = self.ui.widget(cx, ids!(player.controls));
        let player_controls = controls.as_player_controls();
        use super::settings::shortcuts::{Context, ShortcutAction};
        if let Event::KeyDown(key) = event {
            if !key.is_repeat
                && cx.has_key_focus(gallery.area)
                && !gallery.viewer_menu_open()
                && gallery.shortcut_action(key, Context::Detail) == Some(ShortcutAction::PlayPause)
            {
                let player = self.ui.video_player(cx, ids!(player));
                if player.is_playing() {
                    player.pause(cx);
                } else {
                    player.play(cx);
                }
                player_controls.wake(cx);
                return true;
            }
        }
        let hits_panel = |point| {
            player_controls.is_shown()
                && [ids!(bottom_row.bar), ids!(top_row.volume_pill)]
                    .into_iter()
                    .map(|path| controls.widget(cx, path).area())
                    .any(|area| area.is_valid(cx) && area.rect(cx).contains(point))
        };
        let on_panel = match event {
            Event::MouseDown(e) => hits_panel(e.abs),
            Event::TouchUpdate(e) => e
                .touches
                .iter()
                .any(|e| e.state == TouchState::Start && hits_panel(e.abs)),
            _ => false,
        };
        if matches!(event, Event::FingerCancel(_) | Event::Pause) || on_panel {
            gallery.video_overlay.center_tap = None;
        }
        if matches!(
            event,
            Event::MouseDown(_)
                | Event::TouchUpdate(_)
                | Event::MouseUp(_)
                | Event::FingerCancel(_)
        ) {
            for index in 0..gallery.video_overlay.areas.len() {
                let (target, area) = gallery.video_overlay.areas[index];
                if !area.is_valid(cx) || (target == Target::Center && on_panel) {
                    continue;
                }
                match event.hits(cx, area) {
                    Hit::FingerDown(hit) if hit.is_primary_hit() => {
                        cx.set_key_focus_from_user(gallery.area);
                        if target != Target::Center {
                            gallery.video_overlay.center_tap = None;
                        }
                    }
                    Hit::FingerUp(hit) if hit.is_primary_hit() && hit.is_over && hit.was_tap() => {
                        if target == Target::Center {
                            let double = gallery
                                .video_overlay
                                .center_tap
                                .take()
                                .is_some_and(|first| is_double_tap(first, hit.time, hit.abs));
                            if double {
                                gallery.toggle_video_fullscreen();
                            } else {
                                gallery.video_overlay.center_tap = Some((hit.time, hit.abs));
                            }
                            player_controls.wake(cx);
                            gallery.area.redraw(cx);
                        } else {
                            gallery.video_tap(cx, target, hit.abs_start, hit.abs);
                        }
                        return false;
                    }
                    Hit::FingerUp(_) if target == Target::Center => {
                        gallery.video_overlay.center_tap = None;
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_tap_requires_the_same_point_within_the_gesture_window() {
        let point = dvec2(176., 130.);
        assert!(is_double_tap((1., point), 1.24, point + dvec2(10., 8.)));
        assert!(!is_double_tap((1., point), 1.31, point));
        assert!(!is_double_tap((1., point), 1.24, point + dvec2(24., 0.)));
        assert!(!is_double_tap((1., point), 0.91, point));
    }

    #[test]
    fn video_transport_leaves_room_for_the_visible_fullscreen_buttons() {
        let frame = Rect {
            pos: dvec2(0., 20.),
            size: dvec2(390., 824.),
        };
        let full = MediaLayout::new(frame, dvec2(480., 270.), true);
        let inline = MediaLayout::new(frame, dvec2(480., 270.), false);
        assert!(transport_margin(full, true) > transport_margin(full, false));
        assert_eq!(
            transport_margin(inline, true),
            transport_margin(inline, false)
        );
        let bar_right = frame.pos.x + frame.size.x - 16. - transport_margin(full, true);
        assert!(
            bar_right
                < super::super::viewer_actions::fullscreen_more_bounds(full.toggle)
                    .pos
                    .x
        );
    }

    #[test]
    fn compact_transport_reserves_room_for_the_seek_track() {
        let frame = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(390., 824.),
        };
        let layout = MediaLayout::new(frame, dvec2(480., 270.), true);
        let margin = transport_margin(layout, true);
        assert_eq!(transport_labels(1024., margin), (true, true));
        assert_eq!(transport_labels(390., margin), (false, true));
        assert_eq!(transport_labels(320., margin), (false, false));
    }

    #[test]
    fn center_tracks_the_inline_or_fullscreen_video_instead_of_the_window() {
        let media = Rect {
            pos: dvec2(30., 24.),
            size: dvec2(330., 190.),
        };
        assert_eq!(
            center(media),
            Rect {
                pos: dvec2(140., 24.),
                size: dvec2(110., 190.)
            }
        );
        assert!(!center(media).contains(dvec2(61., 120.)));
        assert!(!center(media).contains(dvec2(315., 120.)));
    }
}
