use gooncave_core::browser::{self, Browser, FilePage, Page, Pending};
use serde_json::{json, Value};
use std::{path::PathBuf, process::Stdio, sync::Arc};
use tokio::{io::AsyncWriteExt, sync::Mutex};

mod worker;

#[derive(Clone)]
struct LinuxBrowser {
    directory: PathBuf,
    busy: Arc<Mutex<()>>,
}

pub(crate) fn register(directory: PathBuf) {
    browser::register(Box::new(LinuxBrowser {
        directory,
        busy: Arc::default(),
    }));
}

pub(crate) fn worker_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--browser-worker")) {
        return false;
    }
    let result = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| browser::UNREACHABLE.to_owned())
        .and_then(worker::run);
    let response = match result {
        Ok(value) => json!({"ok":value}),
        Err(error) => json!({"error":error}),
    };
    println!("GOONCAVE_BROWSER_REPLY:{response}");
    true
}

impl LinuxBrowser {
    fn ask(&self, request: Value) -> Pending<Value> {
        let directory = self.directory.clone();
        let busy = self.busy.clone();
        Box::pin(async move {
            let _guard = lock_for_request(&busy, &request).await;
            let executable = std::env::current_exe().map_err(|_| browser::STOPPED.to_owned())?;
            let mut child = tokio::process::Command::new(executable)
                .arg("--browser-worker")
                .arg(directory)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| browser::STOPPED.to_owned())?;
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| browser::STOPPED.to_owned())?;
            stdin
                .write_all(request.to_string().as_bytes())
                .await
                .map_err(|_| browser::STOPPED.to_owned())?;
            drop(stdin);
            let output = child
                .wait_with_output()
                .await
                .map_err(|_| browser::STOPPED.to_owned())?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            let reply: Value = stdout
                .lines()
                .rev()
                .find_map(|line| line.strip_prefix("GOONCAVE_BROWSER_REPLY:"))
                .and_then(|line| serde_json::from_str(line).ok())
                .ok_or_else(|| browser::STOPPED.to_owned())?;
            if let Some(error) = reply.get("error").and_then(Value::as_str) {
                return Err(error.to_owned());
            }
            reply
                .get("ok")
                .cloned()
                .ok_or_else(|| browser::UNREACHABLE.to_owned())
        })
    }
}

async fn lock_for_request<'a>(
    busy: &'a Mutex<()>,
    request: &Value,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    // Sign-in uses an ephemeral WebKit context and can wait indefinitely.
    if request["kind"] == "signIn" {
        None
    } else {
        Some(busy.lock().await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn sign_in_does_not_block_persistent_requests() {
        let busy = Mutex::new(());
        let login = json!({"kind": "signIn"});
        let page = json!({"kind": "page"});
        let file = json!({"kind": "file"});
        let login_guard = lock_for_request(&busy, &login).await;
        let page_guard =
            tokio::time::timeout(Duration::from_secs(1), lock_for_request(&busy, &page))
                .await
                .expect("an open sign-in must not block a page");
        assert!(page_guard.is_some());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), lock_for_request(&busy, &file))
                .await
                .is_err()
        );
        drop(page_guard);
        drop(login_guard);
        assert!(lock_for_request(&busy, &file).await.is_some());
    }
}

impl Browser for LinuxBrowser {
    fn fetch(&self, url: String, cookie: Option<String>) -> Pending<Page> {
        let Some(site) = browser::site(&url) else {
            return Box::pin(async { Err(browser::UNREACHABLE.to_owned()) });
        };
        let request =
            json!({"kind":"page", "url":url, "origin":browser::origin(&url), "cookie":cookie});
        let answer = self.ask(request);
        let closed = site.check_closed();
        Box::pin(async move {
            let value = answer
                .await
                .map_err(|e| if e == "closed" { closed } else { e })?;
            Ok(Page {
                status: value["status"]
                    .as_u64()
                    .and_then(|s| u16::try_from(s).ok())
                    .ok_or_else(|| browser::UNREACHABLE.to_owned())?,
                body: value["body"].as_str().unwrap_or_default().to_owned(),
            })
        })
    }

    fn fetch_file(&self, url: String) -> Pending<Option<FilePage>> {
        let Some((site, origin)) = browser::media_origin(&url) else {
            return Box::pin(async { Ok(None) });
        };
        let answer = self.ask(json!({"kind":"file", "url":url, "origin":origin}));
        let closed = site.check_closed();
        Box::pin(async move {
            let value = answer
                .await
                .map_err(|e| if e == "closed" { closed } else { e })?;
            let status = value["status"]
                .as_u64()
                .and_then(|s| u16::try_from(s).ok())
                .ok_or_else(|| browser::UNREACHABLE.to_owned())?;
            let body = value["body"]
                .as_str()
                .and_then(|s| {
                    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s).ok()
                })
                .ok_or_else(|| browser::UNREACHABLE.to_owned())?;
            Ok(Some(FilePage { status, body }))
        })
    }

    fn sign_in(&self, base: String) -> Pending<Option<(String, Option<String>)>> {
        let Some(site) = browser::site(&base) else {
            return Box::pin(async { Err(browser::UNREACHABLE.to_owned()) });
        };
        let answer = self.ask(json!({"kind":"signIn", "origin":base, "login":site.login, "session":site.session, "account":site.account}));
        Box::pin(async move {
            match answer.await {
                Err(error) if error == "closed" => Ok(None),
                Err(error) => Err(error),
                Ok(value) => Ok(value["session"].as_str().map(|session| {
                    (
                        session.to_owned(),
                        value["username"].as_str().map(str::to_owned),
                    )
                })),
            }
        })
    }
}
