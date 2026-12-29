use super::*;
use detail::pools::PoolAction;
use gooncave_core as core;
use makepad_widgets::image_cache::ImageBuffer;
use std::sync::Arc;
use tokio::sync::Semaphore;

fn pool_content(mut frame: Rect) -> Rect {
    if frame.size.x >= chrome::WIDE {
        let width = chrome::menu_width(frame.size.x);
        frame.pos.x += width;
        frame.size.x -= width;
    }
    frame
}

pub(in crate::app) enum Scope {
    Detail,
    Grid,
    Write,
}
pub(in crate::app) enum Read {
    Navigators(Box<Post>),
    Post(String, String, Option<usize>),
    Page(String, String, usize),
    Thumb(usize, String),
    Subscription(String, String, Option<(bool, String)>),
}
pub(in crate::app) enum Response {
    Navigators(Result<Vec<core::ExplorePoolNavigator>, String>),
    Post(Option<usize>, Result<Box<Post>, String>),
    Page(usize, Result<core::ExplorePoolPage, String>),
    Thumb(usize, Result<ImageBuffer, String>),
    Subscription(Option<PoolWrite>, Result<bool, String>),
}

pub(in crate::app) struct PoolWrite {
    site: String,
    id: String,
    name: String,
}

impl Response {
    pub(super) fn wrote_subscription(&self) -> bool {
        matches!(self, Self::Subscription(Some(_), _))
    }
}

pub(in crate::app) async fn read_post(
    db: &core::db::Database,
    site: &str,
    id: &str,
    offline: bool,
) -> Result<Box<Post>, String> {
    let result = if offline {
        core::explore_saved_post(db, site, id)
            .await
            .and_then(|post| {
                post.ok_or_else(|| {
                    core::Error::Invalid("This post is not available offline.".into())
                })
            })
    } else {
        core::explore_post(db, site, id).await
    };
    result.map(Box::new).map_err(|error| error.to_string())
}

impl Read {
    pub(in crate::app) fn scope(&self) -> Scope {
        match self {
            Self::Subscription(_, _, Some(_)) => Scope::Write,
            Self::Post(..) | Self::Navigators(_) => Scope::Detail,
            _ => Scope::Grid,
        }
    }

    pub(in crate::app) async fn run(
        self,
        db: &core::db::Database,
        slots: Arc<Semaphore>,
        offline: bool,
    ) -> Response {
        match self {
            Self::Navigators(post) => {
                let result = if offline {
                    core::explore_post_pools_saved(db, &post).await
                } else {
                    core::explore_post_pools(db, &post).await
                };
                Response::Navigators(result.map_err(|e| e.to_string()))
            }
            Self::Post(site, id, position) => {
                Response::Post(position, read_post(db, &site, &id, offline).await)
            }
            Self::Page(site, id, page) => {
                let result = if offline {
                    core::explore_pool_saved_page(db, &site, &id, page).await
                } else {
                    core::explore_pool_page(db, &site, &id, page).await
                };
                Response::Page(page, result.map_err(|e| e.to_string()))
            }
            Self::Thumb(index, url) => Response::Thumb(
                index,
                worker::load_explore_picture(false, db, &url, slots).await,
            ),
            Self::Subscription(site, id, change) => match change {
                Some((desired, name)) => {
                    let result = core::set_pool_followed(db, &site, &id, desired)
                        .await
                        .map(|_| desired)
                        .map_err(|e| e.to_string());
                    Response::Subscription(Some(PoolWrite { site, id, name }), result)
                }
                None => {
                    let result = core::pool_followed(db, &site, &id)
                        .await
                        .map_err(|e| e.to_string());
                    Response::Subscription(None, result)
                }
            },
        }
    }
}

pub(super) struct Grid {
    token: usize,
    view: pool::State,
    name: String,
    position: Option<usize>,
    loaded: HashMap<usize, Post>,
    subscribed: Option<bool>,
    changing: bool,
}
impl Grid {
    pub(super) fn detail_position(&self) -> Option<usize> {
        self.position
    }

    pub(super) fn new(token: usize, site: String, id: String, name: String) -> Self {
        Self {
            token,
            view: pool::State::new(site, id),
            name,
            position: None,
            loaded: HashMap::new(),
            subscribed: None,
            changing: false,
        }
    }

    pub(super) fn neighbor(&self, step: isize) -> Option<usize> {
        self.position?
            .checked_add_signed(step)
            .filter(|i| *i < self.view.post_ids.len())
    }
    fn known(&self, position: usize) -> Option<&Post> {
        let id = self.view.post_ids.get(position)?;
        self.loaded.get(&position).or_else(|| {
            self.view
                .posts
                .iter()
                .find(|e| &e.post.remote_id == id)
                .map(|e| &e.post)
        })
    }

    fn inline_position(&self, site: &str, pool: &str, post: &str) -> Option<usize> {
        (self.view.site_id == site && self.view.pool_id == pool)
            .then(|| self.view.post_ids.iter().position(|id| id == post))
            .flatten()
    }

    pub(super) fn update_favorite(
        &mut self,
        key: &favorite::Key,
        favorite: bool,
        declined: Option<bool>,
        file_id: Option<Option<&str>>,
    ) {
        for post in self
            .loaded
            .values_mut()
            .chain(self.view.posts.iter_mut().map(|entry| &mut entry.post))
        {
            if key.matches(post) {
                post.favorited = favorite;
                if let Some(declined) = declined {
                    post.favorite_declined = declined;
                }
                if let Some(file_id) = file_id {
                    post.library_file_id = file_id.map(str::to_owned);
                }
            }
        }
    }

    fn preload(&self) -> Option<(usize, Read)> {
        let position = self.neighbor(1)?;
        if self.known(position).is_some() {
            return None;
        }
        Some((
            position,
            Read::Post(
                self.view.site_id.clone(),
                self.view.post_ids[position].clone(),
                Some(position),
            ),
        ))
    }

    fn page(&self, page: usize) -> Read {
        Read::Page(self.view.site_id.clone(), self.view.pool_id.clone(), page)
    }
    fn subscription(&self, change: Option<bool>) -> Read {
        Read::Subscription(
            self.view.site_id.clone(),
            self.view.pool_id.clone(),
            change.map(|value| (value, self.name.clone())),
        )
    }
}

impl Gallery {
    pub(super) fn reconnect_pool(&mut self, cx: &Cx) {
        let Some(grid) = &mut self.explore.collection else {
            return;
        };
        grid.view.reconnect_thumbnails();
        let token = grid.token;
        let read = grid.view.retry_empty_page().map(|page| grid.page(page));
        if let Some(read) = read {
            self.pool_request(cx, token, read);
        }
    }

    pub(in crate::app) fn close_explore_detail(&mut self, cx: &Cx) {
        self.explore.remove_extra_post();
        self.explore.detail = None;
        self.request(cx, Request::CloseExploreDetail);
    }

    fn pool_request(&mut self, cx: &Cx, token: usize, read: Read) {
        self.request(cx, Request::Pool(self.explore.generation, token, read));
    }

    pub(in crate::app) fn open_followed_pool(
        &mut self,
        cx: &mut Cx,
        site: String,
        id: String,
        name: String,
        sites: Vec<Site>,
    ) {
        let generation = self.explore.generation.wrapping_add(1);
        self.explore = State {
            open: true,
            generation,
            sites,
            ..Default::default()
        };
        self.request(cx, Request::BeginPool(generation));
        self.show_pool(cx, generation, site, id, name);
    }
    pub(super) fn show_pool(
        &mut self,
        cx: &mut Cx,
        token: usize,
        site: String,
        id: String,
        name: String,
    ) {
        self.explore.enter_pool();
        let mut grid = Grid::new(token, site, id, name);
        self.close_explore_detail(cx);
        self.request(cx, Request::ClosePool);
        if let Some(page) = grid.view.begin_page() {
            self.pool_request(cx, grid.token, grid.page(page));
        }
        self.pool_request(cx, grid.token, grid.subscription(None));
        self.explore.collection = Some(grid);
    }
    pub(super) fn pool_action(&mut self, cx: &mut Cx, action: PoolAction) {
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        let index = match action {
            PoolAction::Open(i) | PoolAction::Previous(i) | PoolAction::Next(i) => i,
        };
        let Some(item) = d.pools.items.get(index) else {
            return;
        };
        let id = match action {
            PoolAction::Previous(_) => item.prev_id.clone(),
            PoolAction::Next(_) => item.next_id.clone(),
            PoolAction::Open(_) => {
                let (token, site, id, name) = (
                    d.post_token,
                    item.site_id.clone(),
                    item.pool_id.clone(),
                    item.name.clone(),
                );
                self.show_pool(cx, token, site, id, name);
                return;
            }
        };
        if let Some(id) = id {
            let site = item.site_id.clone();
            let position = self
                .explore
                .collection
                .as_ref()
                .and_then(|grid| grid.inline_position(&site, &item.pool_id, &id));
            if let Some((position, post)) = position.and_then(|index| {
                self.explore
                    .collection
                    .as_ref()?
                    .known(index)
                    .cloned()
                    .map(|post| (index, post))
            }) {
                self.explore.collection.as_mut().unwrap().position = Some(position);
                self.open_nearby(cx, post, None);
                return;
            }
            d.pools.busy = true;
            if position.is_some() && d.preloading == position {
                d.await_preload = true;
                return;
            }
            let token = d.post_token;
            self.pool_request(cx, token, Read::Post(site, id, position));
        }
    }

    pub(super) fn preload_pool_neighbor(&mut self, cx: &Cx) {
        let Some((position, read)) = self.explore.collection.as_ref().and_then(Grid::preload)
        else {
            return;
        };
        let Some(detail) = self.explore.detail.as_mut() else {
            return;
        };
        detail.preloading = Some(position);
        let token = detail.post_token;
        self.pool_request(cx, token, read);
    }

    pub(super) fn step_pool(&mut self, cx: &mut Cx, step: isize) {
        let Some(grid) = &self.explore.collection else {
            return;
        };
        let Some(position) = grid.neighbor(step) else {
            return;
        };
        let id = &grid.view.post_ids[position];
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        if d.pools.busy {
            return;
        }
        if let Some(entry) = grid.known(position) {
            let post = entry.clone();
            self.explore.collection.as_mut().unwrap().position = Some(position);
            self.open_nearby(cx, post, None);
        } else {
            d.pools.busy = true;
            let token = d.post_token;
            if d.preloading == Some(position) {
                d.await_preload = true;
                return;
            }
            let read = Read::Post(grid.view.site_id.clone(), id.clone(), Some(position));
            self.pool_request(cx, token, read);
        }
    }

    pub(super) fn pool_input(&mut self, cx: &mut Cx, event: &Event) {
        if self.chrome.wave_frame.is_event(event).is_some() {
            self.area.redraw(cx);
        }
        let Some(grid) = &mut self.explore.collection else {
            return;
        };
        if let Some(action) = grid.view.input(cx, event, self.area) {
            self.apply_pool_grid_action(cx, action);
        }
        self.area.redraw(cx);
    }

    fn apply_pool_grid_action(&mut self, cx: &mut Cx, action: pool::Action) {
        let Some(grid) = &mut self.explore.collection else {
            return;
        };
        let token = grid.token;
        match action {
            pool::Action::Sidebar(index) => {
                let frame = self.area.rect(cx);
                self.chrome_tap(cx, frame, chrome::menu_row(frame, index).center());
            }
            pool::Action::Back => {
                if self.explore.library_pool {
                    self.close_explore(cx);
                    return;
                }
                if self.explore.library_origin {
                    self.open_explore(cx, None);
                    return;
                }
                self.explore.collection = None;
                self.request(cx, Request::ClosePool);
                if self.following.return_from_pool {
                    self.open_following(cx);
                }
            }
            pool::Action::Open(index) => {
                let Some(entry) = grid.view.posts.get(index) else {
                    return;
                };
                grid.position = grid
                    .view
                    .post_ids
                    .iter()
                    .position(|id| id == &entry.post.remote_id);
                let post = entry.post.clone();
                self.explore.enter_pool_page();
                self.open_nearby(cx, post, None);
            }
            pool::Action::LoadMore(page) => {
                let read = grid.page(page);
                self.pool_request(cx, token, read);
            }
            pool::Action::ShowDownloaded => self.close_explore(cx),
            pool::Action::ToggleSubscription => {
                let Some(value) = grid.subscribed.filter(|_| !grid.changing) else {
                    return;
                };
                grid.changing = true;
                let read = grid.subscription(Some(!value));
                self.pool_request(cx, token, read);
            }
        }
        self.area.redraw(cx);
    }

    fn explore_pool_controls(
        &self,
        cx: &Cx,
    ) -> Vec<(u64, makepad_platform::a11y_tree::Node, pool::Action)> {
        if self.explore.detail.is_some() || self.chrome.drawer || self.chrome.filters {
            return Vec::new();
        }
        let Some(grid) = &self.explore.collection else {
            return Vec::new();
        };
        grid.view.semantic_controls(
            pool_content(self.area.rect(cx)),
            self.explore.pool_back_label(),
            grid.subscribed,
        )
    }

    pub(in crate::app) fn explore_pool_semantics(
        &self,
        cx: &Cx,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        out.extend(
            self.explore_pool_controls(cx)
                .into_iter()
                .map(|(id, node, _)| (id, None, node)),
        );
    }

    pub(in crate::app) fn explore_pool_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action != Actions::PRESS {
            return ActionResult::Unhandled;
        }
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let Some((_, _, action)) = self
            .explore_pool_controls(cx)
            .into_iter()
            .find(|(id, _, _)| *id == key)
        else {
            return ActionResult::Unhandled;
        };
        self.apply_pool_grid_action(cx, action);
        ActionResult::Handled
    }

    pub(super) fn draw_pool(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(mut grid) = self.explore.collection.take() else {
            return;
        };
        let content = pool_content(frame);
        let jobs = grid.view.draw(
            self,
            cx,
            content,
            self.explore.pool_back_label(),
            grid.subscribed,
            grid.changing,
        );
        for (index, url) in jobs {
            self.pool_request(cx, grid.token, Read::Thumb(index, url));
        }
        self.explore.collection = Some(grid);
        self.draw_navigation(cx, frame, None);
        self.draw_notice(cx, frame);
    }

    pub(super) fn pool_reply(
        &mut self,
        cx: &mut Cx,
        generation: usize,
        token: usize,
        result: Response,
    ) {
        let current = self.explore.generation == generation;
        let grid = self
            .explore
            .collection
            .as_mut()
            .filter(|g| current && g.token == token);
        let detail = self
            .explore
            .detail
            .as_mut()
            .filter(|d| current && d.post_token == token);
        match result {
            Response::Navigators(result) => {
                if let Some(d) = detail {
                    match result {
                        Ok(items) => d.pools.items = items,
                        Err(_) => eprintln!("[developer] Could not read post pools"),
                    }
                }
            }
            Response::Post(position, result) => {
                if let Some(d) = detail {
                    if position.is_some() && d.preloading == position {
                        d.preloading = None;
                        if !d.await_preload {
                            match result {
                                Ok(post) => {
                                    if let (Some(grid), Some(index)) =
                                        (&mut self.explore.collection, position)
                                    {
                                        grid.loaded.insert(index, *post);
                                    }
                                }
                                Err(_) => {
                                    eprintln!("[developer] Could not preload the next pool page")
                                }
                            }
                            return;
                        }
                        d.await_preload = false;
                    }
                    d.pools.busy = false;
                    match result {
                        Ok(post) => {
                            if let Some(position) = position {
                                let Some(pool) = &mut self.explore.collection else {
                                    return;
                                };
                                pool.loaded.insert(position, (*post).clone());
                                pool.position = Some(position);
                            }
                            self.open_nearby(cx, *post, None);
                        }
                        Err(error) => self.notices.push_back(imports::Notice::Error(format!(
                            "Could not open the next page: {error}"
                        ))),
                    }
                }
            }
            Response::Page(page, result) => {
                if let Some(g) = grid {
                    g.view.receive_page(page, result);
                }
            }
            Response::Thumb(index, result) => {
                if let Some(g) = grid {
                    g.view.receive_thumb(cx, index, result);
                }
            }
            Response::Subscription(write, result) => {
                let active = grid.is_some();
                if let Some(g) = grid {
                    g.changing = false;
                    if let Ok(value) = &result {
                        g.subscribed = Some(*value);
                    }
                }
                match (write, result) {
                    (Some(pool), Ok(value)) => {
                        let message = if value {
                            format!(
                                "Subscribed to {}. New pages land in Subscriptions.",
                                pool.name
                            )
                        } else {
                            format!("Unsubscribed from {}", pool.name)
                        };
                        if pool_notice(&mut self.notices, &pool.site, &pool.id, message) {
                            if let Some(timer) = self.notice_timer.take() {
                                cx.stop_timer(timer);
                            }
                        }
                    }
                    (Some(pool), Err(error)) => {
                        self.notices.push_back(imports::Notice::Error(format!(
                            "Could not update the subscription to {}: {error}",
                            pool.name
                        )))
                    }
                    (None, Err(error)) if active => {
                        self.notices.push_back(imports::Notice::Error(error));
                    }
                    _ => {}
                }
                self.area.redraw(cx);
            }
        }
    }
}

fn pool_notice(
    queue: &mut std::collections::VecDeque<imports::Notice>,
    site: &str,
    id: &str,
    message: String,
) -> bool {
    for (index, notice) in queue.iter_mut().enumerate() {
        if let imports::Notice::Pool {
            site: old_site,
            id: old_id,
            message: old,
        } = notice
        {
            if old_site == site && old_id == id {
                *old = message;
                return index == 0;
            }
        }
    }
    queue.push_back(imports::Notice::Pool {
        site: site.into(),
        id: id.into(),
        message,
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unfollow_replaces_only_the_same_pool_confirmation_and_restarts_its_visible_timer() {
        let mut queue = Default::default();
        assert!(!pool_notice(&mut queue, "a", "21", "followed".into()));
        assert!(!pool_notice(&mut queue, "b", "21", "other site".into()));
        assert!(!pool_notice(&mut queue, "b", "21", "queued".into()));
        assert!(pool_notice(&mut queue, "a", "21", "unfollowed".into()));
        assert_eq!(queue.len(), 2);
        assert!(matches!(&queue[0], imports::Notice::Pool{message,..} if message=="unfollowed"));
        assert!(matches!(&queue[1], imports::Notice::Pool{message,..} if message=="queued"));
    }

    #[test]
    fn completed_subscription_writes_are_identified_independently_of_the_pool_token() {
        let write = PoolWrite {
            site: "local-fixture".into(),
            id: "25".into(),
            name: "Synthetic pool".into(),
        };
        assert!(
            Response::Subscription(Some(write), Err("unavailable".into())).wrote_subscription()
        );
        assert!(!Response::Subscription(None, Err("unavailable".into())).wrote_subscription());
    }

    #[test]
    fn preloading_a_missing_page_does_not_change_the_grid_or_advance_the_reader() {
        let mut view = pool::State::new("site".into(), "21".into());
        view.post_ids = vec!["71".into(), "7".into(), "70".into()];
        let mut grid = Grid {
            token: 1,
            view,
            name: "Example".into(),
            position: Some(1),
            loaded: Default::default(),
            subscribed: None,
            changing: false,
        };
        assert!(
            matches!(grid.preload(),Some((2,Read::Post(site,id,Some(2)))) if site=="site" && id=="70")
        );
        let post = serde_json::from_value(json!({
            "remoteId":"70", "siteId":"site","siteName":"Art","engine":"e621",
            "sourceUrl":"https://example.invalid/posts/70","read":false,
            "favorited":false,"favoriteDeclined":false,"tags":[]
        }))
        .unwrap();
        grid.loaded.insert(2, post);
        assert!(grid.preload().is_none());
        assert!(grid.view.posts.is_empty());
        grid.view.posts.push(core::ExplorePoolPost {
            position: 2,
            post: grid.loaded[&2].clone(),
        });
        assert_eq!(grid.neighbor(-1), Some(0));
        assert_eq!(grid.neighbor(1), Some(2));
        assert_eq!(grid.known(2).unwrap().remote_id, "70");
        assert_eq!(grid.inline_position("site", "21", "70"), Some(2));
        assert_eq!(grid.inline_position("other", "21", "70"), None);
        assert_eq!(grid.inline_position("site", "22", "70"), None);
        let key = favorite::Key::from(grid.known(2).unwrap());
        grid.update_favorite(&key, true, Some(false), Some(Some("local-file")));
        assert!(grid.known(2).unwrap().favorited);
        assert!(grid.view.posts[0].post.favorited);
        assert_eq!(
            grid.known(2).unwrap().library_file_id.as_deref(),
            Some("local-file")
        );
        grid.update_favorite(&key, false, Some(true), Some(None));
        assert!(grid.known(2).unwrap().favorite_declined);
        assert_eq!(grid.known(2).unwrap().library_file_id, None);
        assert!(grid.view.posts[0].post.favorite_declined);
        grid.position = Some(2);
        assert_eq!(grid.neighbor(1), None);
        grid.position = Some(0);
        assert_eq!(grid.neighbor(-1), None);
    }
}
