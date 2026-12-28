use super::*;

#[test]
fn browser_worker_rejects_non_https_and_credentialed_urls() {
    assert!(secure_url("https://www.furaffinity.net/view/1/"));
    for url in [
        "http://www.furaffinity.net/",
        "https://user@www.furaffinity.net/",
        "https://www.furaffinity.net:1234/",
        "file:///tmp/test",
        "not a URL",
    ] {
        assert!(!secure_url(url), "{url}");
    }
}

#[test]
#[ignore = "requires a Linux display and WebKitGTK; run under xvfb-run"]
fn webkit_fetches_a_local_page_in_its_origin() {
    use std::{
        io::Write,
        net::TcpListener,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let server = thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut request = [0; 4096];
                    let size = stream.read(&mut request).unwrap_or(0);
                    let request = String::from_utf8_lossy(&request[..size]);
                    let body = if request.starts_with("GET /data ") {
                        "local response"
                    } else {
                        "<html><title>Local test</title></html>"
                    };
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                }
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
    });
    let directory = tempfile::tempdir().unwrap();
    let result = run_request(
        directory.path().to_owned(),
        &json!({"kind":"page", "origin":origin, "url":format!("{origin}/data")}),
    );
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
    assert_eq!(result.unwrap()["body"], "local response");
}
