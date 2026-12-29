use super::*;

const BATCH: usize = 25;
const DELAY: f64 = 2.;
const SAMPLE: usize = 48;

#[derive(Default)]
pub(super) struct Passed {
    visible: HashMap<usize, (usize, f64)>,
    pub(super) marked: HashSet<usize>,
    pub(super) pending: Vec<Post>,
    timer: Option<Timer>,
    previous: Option<(f64, f64)>,
}

impl Passed {
    fn observe(
        &mut self,
        grid: &FeedGrid,
        top: f64,
        bottom: f64,
        active: impl Fn(usize) -> usize,
    ) -> Vec<usize> {
        let Some(first) = grid.tile(0) else {
            self.visible.clear();
            return Vec::new();
        };
        let previous = self.previous.replace((first.width, top));
        if previous.is_none_or(|(width, _)| width != first.width) {
            self.visible.clear();
        }
        let mut passed = Vec::new();
        if previous.is_some_and(|(_, last)| top > last) && !self.visible.is_empty() {
            let (total, count) = (0..SAMPLE)
                .map_while(|i| grid.tile(i))
                .fold((0., 0usize), |(sum, n), tile| (sum + tile.height, n + 1));
            let cutoff = top - (2. * total / count as f64).round();
            self.visible.retain(|&index, &mut (post, seen)| {
                let Some(tile) = grid.tile(index) else {
                    return false;
                };
                if tile.y + tile.height < cutoff && top > seen {
                    passed.push(post);
                    false
                } else {
                    tile.y < bottom
                }
            });
        }
        for tile in grid.visible(top, bottom) {
            let post = active(tile.index);
            if self.marked.contains(&post) {
                self.visible.remove(&tile.index);
            } else {
                let last = self.visible.entry(tile.index).or_insert((post, top));
                if last.0 != post {
                    *last = (post, top);
                }
            }
        }
        passed.sort_unstable();
        self.marked.extend(&passed);
        passed
    }
}

impl Gallery {
    pub(super) fn observe_reads(
        &mut self,
        cx: &mut Cx,
        grid: &FeedGrid,
        heads: Option<&[usize]>,
        top: f64,
        bottom: f64,
    ) {
        let s = &mut self.explore;
        if s.history() || s.tracking_off || s.editing {
            return;
        }
        let stacks = s.stacks.as_ref();
        for index in s.passed.observe(grid, top, bottom, |tile| {
            let index = heads.map_or(tile, |heads| heads[tile]);
            stacks.map_or(index, |stacks| stacks.active(index))
        }) {
            s.passed.pending.push(s.posts[index].clone());
        }
        if s.passed.pending.len() >= BATCH {
            self.flush_reads(cx);
        } else if !s.passed.pending.is_empty() && s.passed.timer.is_none() {
            s.passed.timer = Some(cx.start_timeout(DELAY));
        }
    }

    pub(in crate::app) fn read_event(&mut self, cx: &mut Cx, event: &Event) {
        if self
            .explore
            .passed
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some())
            || matches!(
                event,
                Event::Pause | Event::QuitRequested(_) | Event::Shutdown
            )
        {
            self.flush_reads(cx);
        }
    }

    pub(in crate::app) fn flush_reads(&mut self, cx: &mut Cx) {
        if let Some(timer) = self.explore.passed.timer.take() {
            cx.stop_timer(timer);
        }
        let mut pending = std::mem::take(&mut self.explore.passed.pending)
            .into_iter()
            .peekable();
        while pending.peek().is_some() {
            self.request(
                cx,
                Request::ExploreRead(pending.by_ref().take(BATCH).collect()),
            );
        }
    }

    pub(super) fn record_open_post(&mut self, cx: &mut Cx, index: usize) {
        let s = &mut self.explore;
        s.passed.visible.clear();
        let post = &s.posts[index];
        if s.tracking_off || post.site_id == "library" {
            return;
        }
        let key = favorite::Key::from(post);
        s.passed.pending.retain(|p| !key.matches(p));
        s.passed.pending.push(post.clone());
        self.flush_reads(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grid(width: f64) -> FeedGrid {
        FeedGrid::new(width, 0., 0, false, [(None, Some((2, 1))); 50]).unwrap()
    }

    #[test]
    fn only_seen_cards_beyond_two_rows_are_read_once() {
        let grid = grid(400.);
        let mut tracker = Passed::default();
        assert!(tracker
            .observe(&grid, 400., 600., std::convert::identity)
            .is_empty());
        assert!(tracker
            .observe(&grid, 700., 900., std::convert::identity)
            .is_empty());
        assert_eq!(
            tracker.observe(&grid, 701., 901., std::convert::identity),
            vec![8, 9]
        );
        assert!(tracker
            .observe(&grid, 400., 600., std::convert::identity)
            .is_empty());
        assert_eq!(
            tracker.observe(&grid, 1100., 1300., std::convert::identity),
            vec![10, 11, 14, 15]
        );
    }

    #[test]
    fn scrolling_past_a_stack_marks_the_copy_that_was_displayed() {
        let grid = grid(400.);
        let mut tracker = Passed::default();
        tracker.observe(&grid, 400., 600., std::convert::identity);
        let active = |index| if index == 8 { 61 } else { index };
        tracker.observe(&grid, 400., 600., active);
        tracker.observe(&grid, 700., 900., active);
        assert_eq!(tracker.observe(&grid, 701., 901., active), [9, 61]);
    }

    #[test]
    fn subscription_headings_count_toward_the_position_but_not_row_height() {
        let grid = FeedGrid::new(
            400.,
            0.,
            0,
            true,
            [(Some("2026-03-16T13:00:00Z"), Some((2, 1))); 2]
                .into_iter()
                .chain([(Some("2026-03-12T13:00:00Z"), Some((2, 1))); 20]),
        )
        .unwrap();
        let mut tracker = Passed::default();
        assert!(tracker
            .observe(&grid, 0., 200., std::convert::identity)
            .is_empty());
        assert!(tracker
            .observe(&grid, 325., 525., std::convert::identity)
            .is_empty());
        assert_eq!(
            tracker.observe(&grid, 369., 569., std::convert::identity),
            [0, 1]
        );
    }

    #[test]
    fn resize_or_reflow_does_not_count_as_scrolling_past() {
        let mut tracker = Passed::default();
        tracker.observe(&grid(400.), 0., 200., std::convert::identity);
        assert!(tracker
            .observe(&grid(1024.), 600., 900., std::convert::identity)
            .is_empty());
        assert!(tracker
            .observe(&grid(1024.), 600., 900., std::convert::identity)
            .is_empty());
    }
}
