const THUMB_SIZE: f64 = 220.;
const MIN_COLUMNS: usize = 2;
const TALLEST_RATIO: f64 = 0.5;

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Tile {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub struct Grid {
    columns: Vec<Vec<Tile>>,
    width: f64,
    gap: f64,
    len: usize,
}

impl Grid {
    /// Returns None while hidden so the caller can keep the previous layout.
    pub fn new(width: f64, gap: f64, limit: usize) -> Option<Self> {
        if !width.is_finite() || !gap.is_finite() || gap < 0. || width <= 0. {
            return None;
        }
        let mut count = MIN_COLUMNS.max((width / THUMB_SIZE) as usize);
        if limit > 0 {
            count = count.min(limit);
        }
        let width = (width - gap * (count - 1) as f64) / count as f64;
        if width <= 0. {
            return None;
        }
        Some(Self {
            columns: vec![Vec::new(); count],
            width,
            gap,
            len: 0,
        })
    }

    pub fn append(&mut self, dimensions: Option<(u32, u32)>) {
        self.append_at(self.len, dimensions);
    }

    pub(crate) fn append_at(&mut self, index: usize, dimensions: Option<(u32, u32)>) {
        let ratio = match dimensions {
            Some((w, h)) if w > 0 && h > 0 => (w as f64 / h as f64).max(TALLEST_RATIO),
            _ => 1.,
        };
        self.append_index_height(index, self.width / ratio);
    }

    pub fn append_height(&mut self, height: f64) {
        self.append_index_height(self.len, height);
    }

    fn append_index_height(&mut self, index: usize, height: f64) {
        let (column, y) = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| (i, c.last().map_or(0., |t| t.y + t.height + self.gap)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("grid always has columns");
        self.columns[column].push(Tile {
            index,
            x: column as f64 * (self.width + self.gap),
            y,
            width: self.width,
            height,
        });
        self.len = index + 1;
    }

    pub fn height(&self) -> f64 {
        self.columns
            .iter()
            .filter_map(|c| c.last())
            .map(|t| t.y + t.height)
            .fold(0., f64::max)
    }

    pub(crate) fn tile(&self, index: usize) -> Option<&Tile> {
        self.columns.iter().find_map(|column| {
            let at = column
                .binary_search_by_key(&index, |tile| tile.index)
                .ok()?;
            column.get(at)
        })
    }

    pub fn visible(&self, top: f64, bottom: f64) -> impl Iterator<Item = &Tile> {
        self.nearby(top, bottom, 0)
    }

    pub(crate) fn nearby(
        &self,
        top: f64,
        bottom: f64,
        overscan: usize,
    ) -> impl Iterator<Item = &Tile> {
        self.columns.iter().flat_map(move |c| {
            if top >= bottom {
                return c[0..0].iter();
            }
            let start = c.partition_point(|t| t.y + t.height <= top);
            let end = c.partition_point(|t| t.y < bottom);
            c[start.saturating_sub(overscan)..end.saturating_add(overscan).min(c.len())].iter()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearby_keeps_the_requested_number_of_neighbors_in_each_lane() {
        let mut grid = Grid::new(402., 2., 2).unwrap();
        for _ in 0..10 {
            grid.append(None);
        }
        let indices = |overscan| {
            let mut ids = grid
                .nearby(405., 505., overscan)
                .map(|tile| tile.index)
                .collect::<Vec<_>>();
            ids.sort_unstable();
            ids
        };
        assert_eq!(indices(0), [4, 5]);
        assert_eq!(indices(1), [2, 3, 4, 5, 6, 7]);
        assert!(grid.nearby(500., 500., 2).next().is_none());
    }

    #[test]
    fn omitted_copy_indices_have_no_geometry() {
        let mut grid = Grid::new(402., 2., 2).unwrap();
        grid.append_at(0, None);
        grid.append_at(2, None);
        assert!(grid.tile(1).is_none());
        assert_eq!(grid.tile(2).unwrap().y, 0.);
        assert_eq!(grid.tile(2).unwrap().x, 202.);
    }
    #[test]
    fn narrow_grid_crops_strips_and_keeps_earlier_tiles() {
        let mut grid = Grid::new(402., 2., 0).unwrap();
        grid.append(Some((1, 12)));
        grid.append(None);
        let before: Vec<_> = grid.visible(0., 200.).copied().collect();
        assert_eq!(before[0].height, 400.);
        assert_eq!(before[1].x, 202.);
        grid.append(Some((0, 10)));
        assert_eq!(grid.visible(0., 200.).copied().collect::<Vec<_>>(), before);
        assert_eq!(grid.visible(400., 402.).next().unwrap().index, 2);
        assert_eq!(grid.height(), 402.);
        assert_eq!(grid.tile(2).unwrap().y, 202.);
        assert_eq!(grid.tile(0), Some(&before[0]));
        assert!(grid.tile(3).is_none());
    }
    #[test]
    fn caps_desktop_columns_and_skips_offscreen_rows() {
        assert!(Grid::new(0., 0., 0).is_none());
        let mut grid = Grid::new(1200., 0., 3).unwrap();
        assert_eq!(grid.height(), 0.);
        for _ in 0..3000 {
            grid.append(None);
        }
        assert_eq!(
            grid.visible(399600., 400000.)
                .map(|t| t.index)
                .collect::<Vec<_>>(),
            [2997, 2998, 2999]
        );
        assert_eq!(grid.visible(0., 0.).count(), 0);
    }
}
