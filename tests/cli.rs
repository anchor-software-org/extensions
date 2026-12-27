//! Runs the real tool against a local stand-in for GitHub.

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
};

type Pages = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn serve() -> (String, Pages) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let pages = Pages::default();
    let served = pages.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let path = lines.next().unwrap().unwrap().split(' ').nth(1).unwrap().to_string();
            while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
            let body = served.lock().unwrap().get(&path).cloned();
            let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
            let body = body.unwrap_or_default();
            let length = body.len();
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(&body);
        }
    });
    (url, pages)
}

fn ext(folder: &Path, server: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_ext"))
        .args(args)
        .current_dir(folder)
        .env("EXT_TEST_SERVER", server)
        .env("XDG_CONFIG_HOME", folder.join("config"))
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
}

/// Write a small script extension.
fn write_demo(folder: &Path, version: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(folder).unwrap();
    let manifest = serde_json::json!({
        "id": "demo", "name": "Demo", "version": version, "description": "A demo.",
        "authors": ["Me"], "license": "MIT", "repository": "https://github.com/me/demo",
        "exec": ["./run.sh"], "requires": ["sh"],
    });
    fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
    fs::write(folder.join("LICENSE"), "MIT").unwrap();
    fs::write(folder.join("run.sh"), "#!/bin/sh\ncat").unwrap();
    fs::set_permissions(folder.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
}

fn release(root: &Path, server: &str, pages: &Pages, version: &str) {
    write_demo(&root.join("demo"), version);
    ext(root, server, &["package", "demo", "--tag", version]).unwrap();
    let package = fs::read(root.join("demo/dist/demo-any.tar.gz")).unwrap();
    let latest = serde_json::json!({"tag_name": version, "assets": [{"name": "demo-any.tar.gz"}, {"name": "notes.txt"}]});
    let mut pages = pages.lock().unwrap();
    pages.insert("/repos/me/demo/releases/latest".into(), latest.to_string().into_bytes());
    pages.insert(format!("/me/demo/releases/download/{version}/demo-any.tar.gz"), package);
}

fn git(root: &Path, args: &[&str]) {
    let id = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"];
    assert!(Command::new("git").args(id).args(args).current_dir(root).status().unwrap().success());
}

#[test]
fn add_update_and_check() {
    let (server, pages) = serve();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let run = |args: &[&str]| ext(root, &server, args);
    fs::write(root.join("extensions.json"), r#"{"schema":1,"extensions":[]}"#).unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "extensions.json"]);
    git(root, &["commit", "-qm", "empty"]);

    release(root, &server, &pages, "1.9.0");
    run(&["add", "me/demo"]).unwrap();
    assert!(run(&["check", "--base", "HEAD"]).unwrap().contains("Demo 1.9.0 passed"));
    assert!(run(&["add", "me/demo"]).unwrap_err().contains("already listed"));
    assert!(run(&["update", "demo"]).unwrap_err().contains("higher than 1.9.0"));
    git(root, &["commit", "-qam", "add"]);

    release(root, &server, &pages, "1.10.0");
    run(&["update", "demo"]).unwrap();
    run(&["check", "--base", "HEAD"]).unwrap();

    // Changing the download after review must fail.
    let url = "/me/demo/releases/download/1.10.0/demo-any.tar.gz";
    let old = pages.lock().unwrap()["/me/demo/releases/download/1.9.0/demo-any.tar.gz"].clone();
    pages.lock().unwrap().insert(url.into(), old);
    assert!(run(&["check", "--base", "HEAD"]).unwrap_err().contains("checksum is wrong"));
}

#[test]
fn bad_folders_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let check = || ext(root, "", &["check", "demo"]);
    write_demo(&root.join("demo"), "1.0.0");
    check().unwrap();
    assert!(ext(root, "", &["package", "demo", "--tag", "1.0.1"]).unwrap_err().contains("the tag is 1.0.1"));
    write_demo(&root.join("demo"), "1.0");
    assert!(check().unwrap_err().contains("version"));
    write_demo(&root.join("demo"), "1.0.0");
    fs::remove_file(root.join("demo/LICENSE")).unwrap();
    assert!(check().unwrap_err().contains("LICENSE"));
    write_demo(&root.join("demo"), "1.0.0");
    fs::remove_file(root.join("demo/run.sh")).unwrap();
    assert!(check().unwrap_err().contains("run.sh is missing"));
    std::os::unix::fs::symlink("/etc/passwd", root.join("demo/link")).unwrap();
    assert!(check().unwrap_err().contains("links are not allowed"));
}

#[test]
fn link_never_replaces_another_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_demo(&root.join("demo"), "1.0.0");
    ext(root, "", &["link", "demo"]).unwrap();
    ext(root, "", &["link", "demo"]).unwrap();
    write_demo(&root.join("other"), "1.0.0");
    assert!(ext(root, "", &["link", "other"]).unwrap_err().contains("left alone"));
}
