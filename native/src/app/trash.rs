use super::chrome::bar::Choice;
use super::chrome::rect;
use super::{App, Gallery, Request};
use crate::library::{File, Page, PAGE_SIZE};
use crate::library_sources::{site_list, RemoteFavorites};
use gooncave_core::{
    db::Database, delete_checked, empty_trash, restore_file, trash_page, TRASH_DAYS,
};
use makepad_widgets::*;
use std::collections::{HashMap, HashSet};

pub(super) const ROW: f64 = 64.;
pub(super) const THUMB: f64 = 48.;
const BUTTON: f64 = 32.;
pub(super) const ROW_INSET: f64 = 12.;
pub(super) const THUMB_TOP: f64 = 8.;
const TEXT_LEFT: f64 = ROW_INSET + THUMB + 12.;
const CONTROL_KEY: u64 = live_id!(trash_control).0;

#[derive(Debug)]
pub enum Change {
    Delete {
        files: Vec<(String, String)>,
        enabled: bool,
    },
    Restore(String),
    Empty {
        count: usize,
    },
}

impl Change {
    fn selected(files: &[File], ids: &HashSet<String>, enabled: bool) -> Option<Self> {
        let files: Vec<_> = files
            .iter()
            .filter(|f| ids.contains(&f.id))
            .map(|f| (f.id.clone(), f.sha256.clone()))
            .collect();
        (!files.is_empty()).then_some(Self::Delete { files, enabled })
    }

    /// The bulk sentence. The viewer's single-file sentence is `viewer_delete_warning`.
    pub(super) fn warning(&self) -> String {
        match self {
            Self::Delete { files, .. } => {
                let n = files.len();
                let noun = if n == 1 { "file" } else { "files" };
                format!("Delete {n} {noun} from every device? Posts they came from may also leave your favorites on sites that sync deletions.")
            }
            Self::Empty { count } => {
                let files = if *count == 1 {
                    "this file".to_owned()
                } else {
                    format!("these {count} files")
                };
                format!("Deletes {files} for good on every device.")
            }
            Self::Restore(_) => String::new(),
        }
    }

    pub async fn run(self, db: &Database) -> Result<String, String> {
        match self {
            // Empty messages mean no notice: the web Trash page shows none after restore or empty.
            Self::Restore(sha) => restore_file(db, sha)
                .await
                .map(|_| String::new())
                .map_err(|e| e.to_string()),
            Self::Empty { .. } => empty_trash(db)
                .await
                .map(|_| String::new())
                .map_err(|e| e.to_string()),
            Self::Delete { files, enabled } => {
                let total = files.len();
                let mut done = 0;
                let mut first = None;
                // Keep selection order for the first error, but trash each digest once.
                let mut copies = HashMap::new();
                for (_, hash) in &files {
                    *copies.entry(hash).or_insert(0usize) += 1;
                }
                for (id, hash) in &files {
                    let Some(count) = copies.remove(hash) else {
                        continue;
                    };
                    match delete_checked(db, id, Some((hash.clone(), enabled))).await {
                        Ok(true) => {
                            done += count;
                            continue;
                        }
                        Ok(false) => {
                            first.get_or_insert_with(|| "File not found".to_owned());
                        }
                        Err(e) => {
                            first.get_or_insert_with(|| e.to_string());
                        }
                    }
                }
                if let Some(reason) = first {
                    return Err(format!("Deleted {done} of {total}. {reason}"));
                }
                Ok(format!(
                    "Deleted {done} {}",
                    if done == 1 { "item" } else { "items" }
                ))
            }
        }
    }
}

pub async fn page(db: &Database, offset: usize) -> Result<Page, String> {
    let value = trash_page(db, Some(PAGE_SIZE as u32), offset)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// A control on the trash page, in Tab order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Control {
    Back,
    Retry,
    Restore(usize),
    Empty,
}

/// Tab order: back, retry when the load failed, Restore per row, then Empty trash.
pub(super) fn control_order(retry: bool, rows: usize, empty: bool) -> Vec<Control> {
    let mut order = vec![Control::Back];
    if retry {
        order.push(Control::Retry);
    }
    order.extend((0..rows).map(Control::Restore));
    if empty {
        order.push(Control::Empty);
    }
    order
}

/// The next control after `current`, wrapping; the first (or last when reversed) without one.
pub(super) fn next_control(order: &[Control], current: Option<Control>, reverse: bool) -> Option<Control> {
    let n = order.len();
    if n == 0 {
        return None;
    }
    let position = current.and_then(|c| order.iter().position(|x| *x == c));
    let index = match (position, reverse) {
        (None, false) => 0,
        (None, true) => n - 1,
        (Some(p), false) => (p + 1) % n,
        (Some(p), true) => (p + n - 1) % n,
    };
    Some(order[index])
}

/// What activating a control does.
pub(super) enum Step {
    Page(bool),
    Confirm(Change),
    Restore(String),
    Nothing,
}

pub(super) fn step(control: Control, files: &[File]) -> Step {
    match control {
        Control::Back => Step::Page(false),
        Control::Retry => Step::Page(true),
        Control::Restore(index) => files
            .get(index)
            .map_or(Step::Nothing, |file| Step::Restore(file.sha256.clone())),
        Control::Empty if files.is_empty() => Step::Nothing,
        Control::Empty => Step::Confirm(Change::Empty { count: files.len() }),
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The Restore pill sits at the right edge of its row, vertically centred.
fn restore_button(row: Rect, width: f64) -> Rect {
    Rect {
        pos: row.pos + dvec2(row.size.x - width - ROW_INSET, (row.size.y - BUTTON) / 2.),
        size: dvec2(width, BUTTON),
    }
}

/// Where the trash page's controls were drawn this frame, for taps and the accessibility tree.
#[derive(Default)]
pub(super) struct Hits {
    back: Option<Rect>,
    retry: Option<Rect>,
    empty: Option<Rect>,
}

/// The viewer's single-file delete sentence, worded like the web app's `deleteFileConfirmation`.
pub(super) fn viewer_delete_warning(trash_on: bool, remote: &RemoteFavorites) -> String {
    let start = if trash_on {
        format!("This will move the file to the trash on every device. After {TRASH_DAYS} days it is deleted for good")
    } else {
        "This will delete the file from every device".to_owned()
    };
    match remote {
        RemoteFavorites::Unknown => format!(
            "{start}. Matching posts may also be removed from your remote favorites because site settings could not be verified."
        ),
        RemoteFavorites::Sites(names) if names.is_empty() => format!("{start}."),
        RemoteFavorites::Sites(names) => {
            let sites = site_list(names);
            match (trash_on, names.len() > 1) {
                (true, false) => format!("{start} and the matching post is removed from your favorites on {sites}."),
                (true, true) => format!("{start} and the matching posts are removed from your favorites on {sites}."),
                (false, false) => format!("{start} and remove the matching post from your favorites on {sites}."),
                (false, true) => format!("{start} and remove the matching posts from your favorites on {sites}."),
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Trash {
    pub open: bool,
    pub enabled: Option<bool>,
    pub confirm: Option<Change>,
    pub running: bool,
    pub result: Option<Result<String, String>>,
    pub(super) refresh: bool,
    hits: Hits,
    focus: Option<Control>,
    restore_width: f64,
}

impl Trash {
    pub(super) fn dismiss_requested(&self, event: &Event) -> bool {
        (self.open || self.busy()) && super::dismiss_requested(event)
    }

    pub fn busy(&self) -> bool {
        self.running || self.confirm.is_some()
    }
}

impl Gallery {
    fn switch_trash(&mut self, cx: &mut Cx, open: bool) {
        self.completion.dismiss(cx, true);
        self.selection.ids.clear();
        self.points.clear();
        self.trash.open = open;
        self.trash.refresh = false;
        self.trash.focus = None;
        self.search(cx, self.query.clone());
        cx.set_key_focus(self.area);
    }

    fn change_trash(&mut self, cx: &mut Cx, change: Change) {
        self.trash.running = true;
        self.selection.ids.clear();
        self.request(cx, Request::ChangeTrash(change));
        self.area.redraw(cx);
    }

    /// The back link, title, and the intro or the load error with its retry. Returns the height used.
    pub(super) fn draw_trash_header(&mut self, cx: &mut Cx2d, top: DVec2, width: f64) -> f64 {
        self.trash.hits = Hits::default();
        let colors = self.palette();
        let back = "‹ Settings";
        let back_width = super::tags::measure(cx, &mut self.empty_label, back);
        let old_color = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(colors.accent_link);
        self.empty_label.draw_abs(cx, top + dvec2(0., 9.), back);
        self.empty_label.color = old_color;
        self.trash.hits.back = Some(rect(top, back_width, BUTTON));
        let mut y = BUTTON + 12.;
        let old_color = self.title.color;
        self.title.color = Vec4f::from_u32(colors.foreground);
        self.title.draw_abs(cx, top + dvec2(0., y), "TRASH");
        self.title.color = old_color;
        y += 44. + 4.;
        let (text, color) = match &self.error {
            Some(error) => (format!("The trash could not be loaded: {error}"), colors.foreground),
            None => (format!("Deleted files stay here for {TRASH_DAYS} days on every device. Restore one to put it back in the gallery."), colors.muted_foreground),
        };
        let layout = self.empty_text.layout(cx, 0., 0., Some(width.max(1.) as f32), true, Align { x: 0., y: 0. }, &text);
        let old_color = self.empty_text.color;
        self.empty_text.color = Vec4f::from_u32(color);
        self.empty_text.draw_walk_laidout(cx, Walk { abs_pos: Some(top + dvec2(0., y)), width: Size::Fixed(width.max(1.)), height: Size::fit(), ..Default::default() }, &layout);
        self.empty_text.color = old_color;
        y += f64::from(layout.size_in_lpxs.height) + 12.;
        if self.error.is_some() {
            let label = "Load it again";
            let width = self.pill_width(cx, label);
            self.trash.hits.retry = Some(self.draw_pill(cx, top + dvec2(0., y), width, label, colors.button, true));
            y += BUTTON + 12.;
        }
        y
    }

    /// The Empty trash button under the list, outlined in the destructive color.
    pub(super) fn draw_trash_footer(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect, top: f64) {
        self.trash.hits.empty = None;
        if !self.trash.open || self.files.is_empty() || self.error.is_some() || self.loading {
            return;
        }
        let label = "Empty trash";
        let colors = self.palette();
        let width = self.pill_width(cx, label);
        let pos = dvec2(rect.pos.x, top);
        let visible = top >= rect.pos.y && top + BUTTON <= frame.pos.y + frame.size.y;
        let bounds = Rect { pos, size: dvec2(width, BUTTON) };
        if visible {
            self.pill(cx, bounds, colors.destructive);
            self.pill(cx, Rect { pos: pos + dvec2(1., 1.), size: dvec2(width - 2., BUTTON - 2.) }, colors.background);
            let old_color = self.empty_label.color;
            self.empty_label.color = Vec4f::from_u32(colors.destructive);
            self.empty_label.draw_abs(cx, pos + dvec2(14., 7.), label);
            self.empty_label.color = old_color;
        }
        self.trash.hits.empty = Some(bounds);
    }

    pub(super) fn draw_trash_row(&mut self, cx: &mut Cx2d, row: Rect, index: usize) {
        let file = &self.files[index];
        let name = file_name(&file.path).to_owned();
        let remaining = match file.days_left {
            Some(1) => "1 day left".into(),
            Some(n) if n > 1 => format!("{n} days left"),
            _ => "Deleted for good on the next check".into(),
        };
        let colors = self.palette();
        let width = self.pill_width(cx, "Restore");
        self.trash.restore_width = width;
        let bounds = restore_button(row, width);
        self.draw_pill(cx, bounds.pos, width, "Restore", colors.button, true);

        let max = ((row.size.x - TEXT_LEFT - width - ROW_INSET * 2.) / 8.).max(1.) as usize;
        let mut text: String = name.chars().take(max).collect();
        if text.chars().count() < name.chars().count() {
            text.push('…');
        }
        let pos = row.pos + dvec2(TEXT_LEFT, THUMB_TOP);
        let old_color = self.message.color;
        let old_size = self.message.text_style.font_size;
        self.message.color = Vec4f::from_u32(colors.foreground);
        self.message.draw_abs(cx, pos, &text);
        self.message.text_style.font_size = 12.;
        self.message.color = Vec4f::from_u32(colors.muted_foreground);
        self.message.draw_abs(cx, pos + dvec2(0., 22.), &remaining);
        self.message.text_style.font_size = old_size;
        self.message.color = old_color;
    }

    /// The row's Restore pill, or None when the row is not in the grid.
    fn restore_bounds(&self, index: usize) -> Option<Rect> {
        let tile = self.grid.as_ref()?.tile(index)?;
        let row = Rect {
            pos: self.viewport.pos + dvec2(tile.x, tile.y - self.scroll),
            size: dvec2(tile.width, ROW),
        };
        Some(restore_button(row, self.trash.restore_width))
    }

    /// Every control that is on the page now, in Tab order, with its bounds. Rows outside the
    /// viewport are included so Tab can reach them.
    pub(super) fn trash_controls(&self) -> Vec<(Control, Rect)> {
        let hits = &self.trash.hits;
        control_order(hits.retry.is_some(), self.files.len(), hits.empty.is_some())
            .into_iter()
            .filter_map(|control| {
                let bounds = match control {
                    Control::Back => hits.back,
                    Control::Retry => hits.retry,
                    Control::Empty => hits.empty,
                    Control::Restore(index) => self.restore_bounds(index),
                };
                bounds.map(|bounds| (control, bounds))
            })
            .collect()
    }

    fn activate_trash(&mut self, cx: &mut Cx, control: Control) {
        match step(control, &self.files) {
            Step::Page(open) => self.switch_trash(cx, open),
            Step::Confirm(change) => self.trash.confirm = Some(change),
            Step::Restore(sha) => self.change_trash(cx, Change::Restore(sha)),
            Step::Nothing => {}
        }
        self.area.redraw(cx);
    }

    /// Runs the control under a tap. Returns false when the tap missed them all.
    pub(super) fn tap_trash(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        if !self.trash.open || self.trash.busy() {
            return false;
        }
        let Some((control, _)) = self.trash_controls().into_iter().find(|(_, bounds)| bounds.contains(abs)) else {
            return false;
        };
        self.activate_trash(cx, control);
        true
    }

    /// Tab moves over the page's controls; Enter and Space press the focused one.
    pub(super) fn trash_key(&mut self, cx: &mut Cx, e: &KeyEvent) -> bool {
        match e.key_code {
            KeyCode::Tab if !e.is_repeat => {
                let controls = self.trash_controls();
                let order: Vec<Control> = controls.iter().map(|(control, _)| *control).collect();
                let Some(next) = next_control(&order, self.trash.focus, e.modifiers.shift) else {
                    return false;
                };
                self.trash.focus = Some(next);
                if let Some((_, bounds)) = controls.iter().find(|(control, _)| *control == next) {
                    self.reveal_trash(next, *bounds);
                }
                self.area.redraw(cx);
                true
            }
            KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !e.is_repeat => {
                let Some(control) = self.trash.focus.take() else {
                    return false;
                };
                self.activate_trash(cx, control);
                true
            }
            _ => false,
        }
    }

    /// Scrolls the list so a focused row or the Empty button is in the viewport.
    fn reveal_trash(&mut self, control: Control, bounds: Rect) {
        if !matches!(control, Control::Restore(_) | Control::Empty) {
            return;
        }
        let top = self.viewport.pos.y;
        let bottom = top + self.viewport.size.y;
        if bounds.pos.y < top {
            self.scroll -= top - bounds.pos.y;
        } else if bounds.pos.y + bounds.size.y > bottom {
            self.scroll += bounds.pos.y + bounds.size.y - bottom;
        }
    }

    pub(super) fn draw_trash_focus(&mut self, cx: &mut Cx2d) {
        let Some(focus) = self.trash.focus else {
            return;
        };
        let Some((_, bounds)) = self.trash_controls().into_iter().find(|(control, _)| *control == focus) else {
            self.trash.focus = None;
            return;
        };
        let top = self.viewport.pos.y;
        if matches!(focus, Control::Restore(_)) && (bounds.pos.y < top || bounds.pos.y + bounds.size.y > top + self.viewport.size.y) {
            return;
        }
        let pad = 4.;
        let ring = Rect { pos: bounds.pos - dvec2(pad, pad), size: bounds.size + dvec2(pad * 2., pad * 2.) };
        self.focus_pill.color = Vec4f::from_u32(self.palette().ring);
        self.focus_pill.draw_abs(cx, ring);
    }

    pub(super) fn trash_semantics(&self, out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>) {
        use makepad_platform::{a11y, a11y_tree::{Actions, Node, Role, States}};
        if !self.trash.open || self.trash.busy() {
            return;
        }
        for (control, bounds) in self.trash_controls() {
            out.push((
                control_key(control),
                None,
                Node {
                    role: Role::Button,
                    name: self.control_name(control),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
        }
    }

    fn control_name(&self, control: Control) -> String {
        match control {
            Control::Back => "Back to Settings".into(),
            Control::Retry => "Load it again".into(),
            Control::Empty => "Empty trash".into(),
            Control::Restore(index) => format!("Restore {}", self.files.get(index).map_or("", |file| file_name(&file.path))),
        }
    }

    pub(super) fn trash_action(&mut self, cx: &mut Cx, request: &makepad_platform::a11y_tree::ActionRequest) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action != Actions::PRESS || !self.trash.open || self.trash.busy() {
            return ActionResult::Unhandled;
        }
        let key = cx.a11y.action_part_key(request.node);
        let Some((control, _)) = self.trash_controls().into_iter().find(|(control, _)| Some(control_key(*control)) == key) else {
            return ActionResult::Unhandled;
        };
        self.activate_trash(cx, control);
        ActionResult::Handled
    }
}

fn control_key(control: Control) -> u64 {
    CONTROL_KEY.wrapping_add(match control {
        Control::Back => 0,
        Control::Retry => 1,
        Control::Empty => 2,
        Control::Restore(index) => 3 + index as u64,
    })
}

impl App {
    pub(super) fn trash_events(&self, cx: &mut Cx, event: &Event, g: &mut Gallery) -> bool {
        let was_busy = g.trash.busy();
        let was_open = g.trash.open;
        let back = g.trash.dismiss_requested(event);
        if let Some(result) = g.trash.result.take() {
            g.trash.running = false;
            match result {
                Ok(message) if message.is_empty() => {}
                Ok(message) => g
                    .notices
                    .push_back(super::imports::Notice::Success(message)),
                Err(message) => g.notices.push_back(super::imports::Notice::Error(message)),
            }
            g.switch_trash(cx, was_open);
        } else if g.trash.confirm.is_some() {
            if back {
                g.trash.confirm = None;
            } else if let Event::Actions(actions) = event {
                if super::chrome::prompt::PromptAction::Cancel.clicked(actions) {
                    g.trash.confirm = None;
                } else if super::chrome::prompt::PromptAction::Apply.clicked(actions) {
                    if let Some(change) = g.trash.confirm.take() {
                        if g.detail.is_some() {
                            g.stage_viewer_delete(cx, change);
                        } else if let Change::Delete { files, enabled } = change {
                            g.selection.clear(cx);
                            g.submit_batch(cx, super::bulk::Batch::delete(files, enabled));
                        } else {
                            g.change_trash(cx, change);
                        }
                    }
                }
            }
        } else if !g.trash.running
            && !g.bulk.running
            && g.detail.is_none()
            && g.bulk.adding.is_none()
        {
            if was_open && back {
                g.switch_trash(cx, false);
            } else if was_open && std::mem::take(&mut g.trash.refresh) {
                g.switch_trash(cx, true);
            } else if let Event::Actions(actions) = event {
                if !was_open && std::mem::take(&mut g.chrome.trash) {
                    g.switch_trash(cx, true);
                } else if !was_open && Choice::Delete.clicked(actions) {
                    if let Some(enabled) = g.trash.enabled {
                        g.trash.confirm = Change::selected(&g.files, &g.selection.ids, enabled);
                    }
                }
            }
        }
        let busy = g.trash.busy();
        let open = g.trash.open;
        if was_open && !open && std::mem::take(&mut g.settings.from_trash) {
            g.chrome.settings = true;
        }
        if !was_busy && busy {
            g.selection.cancel(cx);
            g.points.clear();
            g.completion.dismiss(cx, true);
            cx.set_key_focus(g.area);
        }
        if g.trash.confirm.is_none() && !g.removing_tag() && !g.explore.selection.confirming() {
            g.dialog = None;
        }
        if was_busy != busy || was_open != open {
            self.ui.widget(cx, ids!(bottom_bar)).set_visible(cx, !busy);
            g.area.redraw(cx);
        }
        busy || was_busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    #[test]
    fn viewer_delete_names_the_sites_that_lose_their_favorites() {
        let one = RemoteFavorites::Sites(vec!["e621".into()]);
        assert_eq!(
            viewer_delete_warning(true, &one),
            "This will move the file to the trash on every device. After 14 days it is deleted for good and the matching post is removed from your favorites on e621."
        );
        assert_eq!(
            viewer_delete_warning(false, &one),
            "This will delete the file from every device and remove the matching post from your favorites on e621."
        );
        let two = RemoteFavorites::Sites(vec!["e621".into(), "Danbooru".into()]);
        assert!(viewer_delete_warning(false, &two)
            .ends_with("remove the matching posts from your favorites on e621 and Danbooru."));
        let three = RemoteFavorites::Sites(vec!["a".into(), "b".into(), "c".into()]);
        assert!(viewer_delete_warning(true, &three)
            .ends_with("the matching posts are removed from your favorites on a, b, and c."));
    }

    #[test]
    fn viewer_delete_without_sites_or_with_unknown_settings() {
        assert_eq!(
            viewer_delete_warning(false, &RemoteFavorites::Sites(Vec::new())),
            "This will delete the file from every device."
        );
        assert_eq!(
            viewer_delete_warning(true, &RemoteFavorites::Sites(Vec::new())),
            "This will move the file to the trash on every device. After 14 days it is deleted for good."
        );
        assert_eq!(
            viewer_delete_warning(false, &RemoteFavorites::Unknown),
            "This will delete the file from every device. Matching posts may also be removed from your remote favorites because site settings could not be verified."
        );
    }

    #[test]
    fn trash_controls_follow_the_web_order_and_tab_wraps() {
        assert_eq!(
            control_order(false, 2, true),
            [Control::Back, Control::Restore(0), Control::Restore(1), Control::Empty]
        );
        assert_eq!(control_order(true, 0, false), [Control::Back, Control::Retry]);
        let order = control_order(false, 2, true);
        assert_eq!(next_control(&order, None, false), Some(Control::Back));
        assert_eq!(next_control(&order, Some(Control::Empty), false), Some(Control::Back));
        assert_eq!(next_control(&order, Some(Control::Back), true), Some(Control::Empty));
        assert_eq!(next_control(&[], None, false), None);
    }

    #[test]
    fn activating_a_control_acts_on_its_own_row() {
        let file = |sha: &str| -> File {
            serde_json::from_value(serde_json::json!({"id": sha, "sha256": sha, "path": format!("{sha}.jpg")}))
                .unwrap()
        };
        let files = [file("a"), file("b")];
        assert!(matches!(step(Control::Restore(1), &files), Step::Restore(sha) if sha == "b"));
        assert!(matches!(step(Control::Restore(5), &files), Step::Nothing));
        assert!(matches!(step(Control::Empty, &files), Step::Confirm(Change::Empty { count: 2 })));
        assert!(matches!(step(Control::Empty, &[]), Step::Nothing));
        assert!(matches!(step(Control::Back, &files), Step::Page(false)));
        assert!(matches!(step(Control::Retry, &files), Step::Page(true)));
    }

    #[test]
    fn empty_confirmation_counts_the_files_like_the_web_trash() {
        assert_eq!(
            Change::Empty { count: 1 }.warning(),
            "Deletes this file for good on every device."
        );
        assert_eq!(
            Change::Empty { count: 3 }.warning(),
            "Deletes these 3 files for good on every device."
        );
    }

    #[tokio::test]
    async fn emptying_trash_never_deletes_a_new_file_at_the_old_path() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let original = db.library().root.join("picture.png");
        ::image::RgbImage::new(32, 64).save(&original).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let files = library::page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files;
        let ids = files.iter().map(|f| f.id.clone()).collect();
        Change::selected(&files, &ids, true)
            .unwrap()
            .run(&db)
            .await
            .unwrap();
        ::image::RgbImage::new(64, 32).save(&original).unwrap();
        let replacement = std::fs::read(&original).unwrap();
        let result = Change::Empty { count: 0 }.run(&db).await;
        assert!(original.exists(), "The replacement was deleted");
        assert_eq!(std::fs::read(original).unwrap(), replacement);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn identical_files_share_one_trash_entry_and_restore_together() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let original = db.library().root.join("first.png");
        let copy = db.library().root.join("second.png");
        ::image::RgbImage::new(32, 64).save(&original).unwrap();
        std::fs::copy(&original, &copy).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let files = library::page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files;
        assert_eq!(files.len(), 2);
        let ids = files.iter().map(|f| f.id.clone()).collect();
        let change = Change::selected(&files, &ids, true).unwrap();
        assert!(change
            .warning()
            .starts_with("Delete 2 files from every device?"));
        let single =
            Change::selected(&files, &HashSet::from([files[0].id.clone()]), false).unwrap();
        assert!(single
            .warning()
            .starts_with("Delete 1 file from every device?"));
        let first = &files[0];
        assert!(
            delete_checked(&db, &first.id, Some(("different".into(), true)))
                .await
                .is_err()
        );
        assert!(
            delete_checked(&db, &first.id, Some((first.sha256.clone(), false)))
                .await
                .is_err()
        );
        assert_eq!(page(&db, 0).await.unwrap().total, 0);
        assert_eq!(change.run(&db).await.unwrap(), "Deleted 2 items");
        assert!(original.exists() && copy.exists());
        assert_eq!(
            library::page(&db, Default::default(), 0)
                .await
                .unwrap()
                .total,
            0
        );
        let trash = page(&db, 0).await.unwrap();
        assert_eq!(trash.total, 1);
        assert_eq!(trash.files[0].days_left, Some(TRASH_DAYS));
        let restore = || Change::Restore(first.sha256.clone());
        restore().run(&db).await.unwrap();
        assert!(restore().run(&db).await.is_err());
        assert_eq!(
            library::page(&db, Default::default(), 0)
                .await
                .unwrap()
                .total,
            2
        );
        Change::selected(&files, &ids, true)
            .unwrap()
            .run(&db)
            .await
            .unwrap();
        Change::Empty { count: 0 }.run(&db).await.unwrap();
        assert!(!original.exists() && !copy.exists());
        assert!(restore().run(&db).await.is_err());
    }
}
