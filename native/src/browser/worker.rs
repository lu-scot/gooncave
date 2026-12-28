use gooncave_core::browser;
use gtk::{glib, prelude::*};
use javascriptcore::ValueExt;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    io::Read,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
use webkit2gtk::{
    CookieManagerExt, LoadEvent, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManager,
};

const WAIT: Duration = Duration::from_millis(100);

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value[field]
        .as_str()
        .ok_or_else(|| browser::UNREACHABLE.to_owned())
}

fn secure_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some()
    })
}

pub(super) fn run(directory: PathBuf) -> Result<Value, String> {
    let mut input = String::new();
    std::io::stdin()
        .take(128 * 1024)
        .read_to_string(&mut input)
        .map_err(|_| browser::UNREACHABLE)?;
    let request: Value = serde_json::from_str(&input).map_err(|_| browser::UNREACHABLE)?;
    let origin = text(&request, "origin")?;
    let kind = text(&request, "kind")?;
    let valid = match kind {
        "page" => {
            browser::site(text(&request, "url")?).is_some()
                && browser::origin(text(&request, "url")?) == Some(origin)
        }
        "file" => browser::media_origin(text(&request, "url")?).is_some_and(|(_, o)| o == origin),
        "signIn" => browser::site(origin)
            .is_some_and(|s| s.login == request["login"].as_str().unwrap_or_default()),
        _ => false,
    };
    if !valid || !secure_url(origin) || (kind != "signIn" && !secure_url(text(&request, "url")?)) {
        return Err(browser::UNREACHABLE.into());
    }
    run_request(directory, &request)
}

fn run_request(directory: PathBuf, request: &Value) -> Result<Value, String> {
    let origin = text(request, "origin")?;
    let kind = text(request, "kind")?;
    gtk::init().map_err(|_| browser::STOPPED.to_owned())?;
    let context = if kind == "signIn" {
        WebContext::new_ephemeral()
    } else {
        std::fs::create_dir_all(&directory).map_err(|_| browser::STOPPED.to_owned())?;
        let directory = directory.to_str().ok_or(browser::STOPPED)?;
        let data = WebsiteDataManager::builder()
            .base_data_directory(format!("{directory}/data"))
            .base_cache_directory(format!("{directory}/cache"))
            .build();
        let context = WebContext::with_website_data_manager(&data);
        if let Some(manager) = context.cookie_manager() {
            manager.set_persistent_storage(
                &format!("{directory}/cookies.sqlite"),
                webkit2gtk::CookiePersistentStorage::Sqlite,
            );
        }
        context
    };
    let view = WebView::with_context(&context);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(900, 760);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let label = gtk::Label::new(None);
    label.set_line_wrap(true);
    label.set_margin_top(12);
    label.set_margin_bottom(12);
    label.set_margin_start(16);
    label.set_margin_end(16);
    column.pack_start(&label, false, false, 0);
    column.pack_start(&view, true, true, 0);
    window.add(&column);
    column.show_all();
    let closed = Rc::new(Cell::new(false));
    let flag = closed.clone();
    window.connect_delete_event(move |_, _| {
        flag.set(true);
        glib::Propagation::Stop
    });
    let loaded = Rc::new(Cell::new(false));
    let failed = Rc::new(Cell::new(false));
    let flag = loaded.clone();
    let failure = failed.clone();
    view.connect_load_changed(move |_, event| {
        if event == LoadEvent::Started {
            flag.set(false);
            failure.set(false);
        }
        if event == LoadEvent::Finished {
            flag.set(true);
        }
    });
    let failure = failed.clone();
    view.connect_load_failed(move |_, _, _, _| {
        failure.set(true);
        false
    });
    glib::MainContext::default().block_on(async {
        if kind == "signIn" {
            let site = browser::site(origin).ok_or(browser::UNREACHABLE)?;
            window.set_title(&site.sign_in_title());
            label.set_text(&site.sign_in_message());
            window.show_all();
            view.load_uri(&format!("{}{}", origin.trim_end_matches('/'), site.login));
            loop {
                if closed.get() {
                    return Err("closed".into());
                }
                if loaded.get() && !failed.get() {
                    let manager = context.cookie_manager().ok_or(browser::UNREACHABLE)?;
                    if let Ok(cookies) = manager.cookies_future(origin).await {
                        let cookies: std::collections::HashMap<_, _> = cookies
                            .into_iter()
                            .filter_map(|mut c| {
                                Some((c.name()?.to_string(), c.value()?.to_string()))
                            })
                            .collect();
                        let parts: Option<Vec<String>> = site
                            .session
                            .iter()
                            .map(|name| cookies.get(*name).map(|v| format!("{name}={v}")))
                            .collect();
                        if let Some(parts) = parts {
                            let session = parts.join("; ");
                            let username = if let Some(account) = site.account {
                                cookies.get(account).cloned()
                            } else {
                                view.evaluate_javascript_future(
                                    &format!("(function(){{ {} }})()", browser::USERNAME),
                                    None,
                                    None,
                                )
                                .await
                                .ok()
                                .map(|v| v.to_str().to_string())
                                .filter(|s| !s.is_empty())
                            };
                            return Ok(json!({"session":session,"username":username}));
                        }
                    }
                }
                glib::timeout_future(Duration::from_secs(1)).await;
            }
        }
        let manager = context.cookie_manager().ok_or(browser::UNREACHABLE)?;
        if let Some(cookie) = request["cookie"].as_str() {
            for (name, value) in browser::cookie_pairs(cookie) {
                let mut cookie =
                    soup::Cookie::new(name, value, &browser::cookie_domain(origin), "/", -1);
                cookie.set_secure(true);
                cookie.set_http_only(true);
                manager
                    .add_cookie_future(&mut cookie)
                    .await
                    .map_err(|_| browser::UNREACHABLE)?;
            }
        }
        let mut force = false;
        loop {
            loaded.set(false);
            failed.set(false);
            view.load_uri(&format!(
                "{}{}",
                origin.trim_end_matches('/'),
                if force { "/" } else { "/robots.txt" }
            ));
            let deadline = Instant::now() + browser::REQUEST_LIMIT;
            while !loaded.get() && !failed.get() && !closed.get() && Instant::now() < deadline {
                glib::timeout_future(WAIT).await;
            }
            if closed.get() {
                return Err("closed".into());
            }
            if !loaded.get() || failed.get() {
                return Err(browser::UNREACHABLE.into());
            }
            loop {
                let challenged = view
                    .evaluate_javascript_future(
                        &format!("(function(){{ {} }})()", browser::CHALLENGED),
                        None,
                        None,
                    )
                    .await
                    .map_err(|_| browser::UNREACHABLE)?
                    .to_boolean();
                if !challenged {
                    break;
                }
                let site = browser::site(origin)
                    .or_else(|| browser::media_origin(text(&request, "url").ok()?).map(|(s, _)| s))
                    .ok_or(browser::UNREACHABLE)?;
                window.set_title(&site.check_title());
                label.set_text(&site.check_message());
                window.show_all();
                while !loaded.get() && !closed.get() {
                    glib::timeout_future(WAIT).await;
                }
                if closed.get() {
                    return Err("closed".into());
                }
                glib::timeout_future(Duration::from_secs(1)).await;
            }
            window.hide();
            let page_origin = view
                .uri()
                .and_then(|uri| url::Url::parse(&uri).ok())
                .map(|url| url.origin());
            let expected_origin = url::Url::parse(origin).ok().map(|url| url.origin());
            if page_origin.is_none() || page_origin != expected_origin {
                return Err(browser::UNREACHABLE.into());
            }
            let url =
                serde_json::to_string(text(&request, "url")?).map_err(|_| browser::UNREACHABLE)?;
            let script = if kind == "file" {
                browser::FETCH_FILE
            } else {
                browser::FETCH
            };
            let script = format!(
                "const url = {url}; return JSON.stringify(await (async () => {{ {script} }})());"
            );
            let result = Rc::new(RefCell::new(None));
            let answer = result.clone();
            view.call_async_javascript_function(
                &script,
                None,
                None,
                None,
                None::<&webkit2gtk::gio::Cancellable>,
                move |value| {
                    *answer.borrow_mut() = Some(
                        value
                            .map(|v| v.to_str().to_string())
                            .map_err(|_| browser::UNREACHABLE.to_owned()),
                    );
                },
            );
            let deadline = Instant::now() + browser::REQUEST_LIMIT;
            while result.borrow().is_none() && !closed.get() && Instant::now() < deadline {
                glib::timeout_future(WAIT).await;
            }
            if closed.get() {
                return Err("closed".into());
            }
            let response = result.borrow_mut().take().ok_or(browser::UNREACHABLE)??;
            let page: Value = serde_json::from_str(&response).map_err(|_| browser::UNREACHABLE)?;
            if page["challenged"] == true && !force {
                force = true;
                continue;
            }
            return Ok(page);
        }
    })
}

#[cfg(test)]
mod tests;
