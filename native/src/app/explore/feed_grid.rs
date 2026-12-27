use super::*;
use crate::masonry::Tile;
use chrono::{DateTime, Datelike, Local, NaiveDate};

const DAY_GAP: f64 = 24.;
const MONTH_TITLE_HEIGHT: f64 = 28.;
const MONTH_TITLE_GAP: f64 = 12.;
const DAY_TITLE_HEIGHT: f64 = 20.;
const DAY_TITLE_GAP: f64 = 8.;

pub(super) struct FeedGrid {
    days: Vec<DayGrid>,
    count: usize,
}

struct DayGrid {
    first: usize,
    date: Option<NaiveDate>,
    month: bool,
    heading_y: f64,
    grid_y: f64,
    grid: Grid,
}

impl DayGrid {
    fn end(&self) -> f64 {
        self.grid_y + self.grid.height()
    }

    fn position(&self, mut tile: Tile) -> Tile {
        tile.index += self.first;
        tile.y += self.grid_y;
        tile
    }
}

impl FeedGrid {
    pub(super) fn new<'a>(
        width: f64,
        gap: f64,
        column_limit: usize,
        subscriptions: bool,
        posts: impl IntoIterator<Item = (Option<&'a str>, Option<(u32, u32)>)>,
    ) -> Option<Self> {
        let grid = Grid::new(width, gap, column_limit)?;
        let mut next = Some(grid);
        let mut days = Vec::<DayGrid>::new();
        let mut count = 0;
        for (index, (timestamp, dimensions)) in posts.into_iter().enumerate() {
            let date = timestamp
                .filter(|_| subscriptions)
                .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
                .map(|date| date.with_timezone(&Local).date_naive());
            if days
                .last()
                .is_none_or(|day| date.is_some() && day.date != date)
            {
                let previous = days.last();
                let heading_y = previous.map_or(0., |day| day.end() + DAY_GAP);
                let month = date.is_some_and(|date| {
                    previous.and_then(|day| day.date).is_none_or(|last| {
                        (last.year(), last.month()) != (date.year(), date.month())
                    })
                });
                let mut grid_y = heading_y;
                if month {
                    grid_y += MONTH_TITLE_HEIGHT + MONTH_TITLE_GAP;
                }
                if date.is_some() {
                    grid_y += DAY_TITLE_HEIGHT + DAY_TITLE_GAP;
                }
                days.push(DayGrid {
                    first: index,
                    date,
                    month,
                    heading_y,
                    grid_y,
                    grid: next
                        .take()
                        .or_else(|| Grid::new(width, gap, column_limit))?,
                });
            }
            days.last_mut()?.grid.append(dimensions);
            count = index + 1;
        }
        Some(Self { days, count })
    }

    pub(super) fn height(&self) -> f64 {
        self.days.last().map_or(0., DayGrid::end)
    }

    pub(super) fn tile(&self, index: usize) -> Option<Tile> {
        if index >= self.count {
            return None;
        }
        let day = &self.days[self.days.partition_point(|day| day.first <= index) - 1];
        day.grid
            .tile(index - day.first)
            .map(|&tile| day.position(tile))
    }

    fn visible_days(&self, top: f64, bottom: f64) -> impl Iterator<Item = &DayGrid> {
        let start = self.days.partition_point(|day| day.end() <= top);
        self.days[start..]
            .iter()
            .take_while(move |day| top < bottom && day.heading_y < bottom)
    }

    pub(super) fn visible(&self, top: f64, bottom: f64) -> impl Iterator<Item = Tile> + '_ {
        self.visible_days(top, bottom).flat_map(move |day| {
            day.grid
                .visible(top - day.grid_y, bottom - day.grid_y)
                .map(|&tile| day.position(tile))
        })
    }

    pub(super) fn draw_headings(
        &self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        viewport: Rect,
        scroll: f64,
    ) {
        let today = Local::now().date_naive();
        let bottom = scroll + viewport.size.y;
        for day in self.visible_days(scroll, bottom) {
            let Some(date) = day.date else { continue };
            let mut y = day.heading_y;
            if day.month {
                if y + MONTH_TITLE_HEIGHT > scroll {
                    let old_size = g.info_title.text_style.font_size;
                    g.info_title.text_style.font_size = 15.;
                    g.info_title.draw_abs(
                        cx,
                        viewport.pos + dvec2(0., y - scroll),
                        &date.format("%B %Y").to_string(),
                    );
                    g.info_title.text_style.font_size = old_size;
                }
                y += MONTH_TITLE_HEIGHT + MONTH_TITLE_GAP;
            }
            if y < bottom && y + DAY_TITLE_HEIGHT > scroll {
                let old_size = g.empty_label.text_style.font_size;
                let old_color = g.empty_label.color;
                g.empty_label.text_style.font_size = 10.5;
                g.empty_label.color = g.empty_text.color;
                g.empty_label.draw_abs(
                    cx,
                    viewport.pos + dvec2(0., y - scroll),
                    &day_label(date, today),
                );
                g.empty_label.text_style.font_size = old_size;
                g.empty_label.color = old_color;
            }
        }
    }
}

fn day_label(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => date.format("%a, %b %-d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(width: f64, grouped: bool, dates: &[Option<&str>]) -> FeedGrid {
        FeedGrid::new(
            width,
            8.,
            0,
            grouped,
            dates.iter().map(|&date| (date, None)),
        )
        .unwrap()
    }

    #[test]
    fn only_subscriptions_start_new_day_grids_and_label_month_boundaries() {
        let dates = [
            None,
            Some("invalid"),
            Some("2026-03-16T13:00:00Z"),
            None,
            Some("2026-03-16T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
            Some("2026-02-16T13:00:00Z"),
        ];
        for width in [390., 1024.] {
            assert_eq!(grid(width, false, &dates).days.len(), 1);
            let feed = grid(width, true, &dates);
            assert_eq!(
                feed.days
                    .iter()
                    .map(|day| (day.first, day.month))
                    .collect::<Vec<_>>(),
                [(0, false), (2, true), (5, false), (6, true)]
            );
            assert_eq!(feed.tile(2).unwrap().x, 0.);
            assert_eq!(feed.tile(5).unwrap().x, 0.);
            assert_eq!(feed.tile(6).unwrap().x, 0.);
            assert_eq!(
                feed.tile(5).unwrap().y,
                feed.days[1].end() + DAY_GAP + DAY_TITLE_HEIGHT + DAY_TITLE_GAP
            );
            assert!(feed.tile(dates.len()).is_none());
        }
    }

    #[test]
    fn wide_feed_column_limit_applies_to_every_day() {
        let dates = [
            Some("2026-03-16T13:00:00Z"),
            Some("2026-03-16T13:00:00Z"),
            Some("2026-03-16T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
        ];
        let capped = FeedGrid::new(1024., 8., 2, true, dates.map(|date| (date, None))).unwrap();
        let automatic = grid(1024., true, &dates);
        for third in [2, 5] {
            assert_eq!(capped.tile(third).unwrap().x, 0.);
            assert!(automatic.tile(third).unwrap().x > 0.);
        }
    }

    #[test]
    fn tiles_keep_post_indices_and_positions_when_older_pages_append() {
        let dates = [
            Some("2026-03-16T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
            Some("2026-03-12T13:00:00Z"),
            Some("2026-02-16T13:00:00Z"),
        ];
        let before = grid(390., true, &dates[..2]);
        let after = grid(390., true, &dates);
        for index in 0..2 {
            assert_eq!(before.tile(index), after.tile(index));
        }
        let last = after.tile(3).unwrap();
        assert_eq!(
            after.visible(last.y, last.y + 1.).collect::<Vec<_>>(),
            [last]
        );
        assert_eq!(after.visible(last.y - DAY_TITLE_GAP, last.y).count(), 0);
        assert_eq!(after.height(), last.y + last.height);
    }

    #[test]
    fn relative_day_labels_cross_month_boundaries() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        assert_eq!(day_label(today, today), "Today");
        assert_eq!(day_label(today.pred_opt().unwrap(), today), "Yesterday");
        assert_eq!(
            day_label(NaiveDate::from_ymd_opt(2026, 2, 27).unwrap(), today),
            "Fri, Feb 27"
        );
    }
}
