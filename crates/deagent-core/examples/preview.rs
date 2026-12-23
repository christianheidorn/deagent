//! Shows the real user interface in a browser, with the fake Mac from the
//! tests. It uses the same scan and reset code as the app, but it never reads
//! or changes the real Mac.
//!
//! cargo run -p deagent-core --example preview

#[path = "../tests/support/mod.rs"]
mod support;

use deagent_core::Session;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

/// Gives the page the same `invoke` function that Tauri gives to the app.
const BRIDGE: &str = r#"
window.__TAURI__ = {
  core: { async invoke(command, args = {}) {
    const r = await fetch('/api/' + command, { method: 'POST', body: JSON.stringify(args) });
    const v = await r.json();
    if (!r.ok) throw v;
    return v;
  } },
  event: { async listen() { return () => {}; } },
};
"#;

fn main() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let base = std::fs::canonicalize(dir.path()).expect("the temporary folder");
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let mac = support::build_with(&base, !has("--only-chatgpt"), !has("--only-claude"));
    if has("--no-full-disk-access") {
        for folder in [mac.env.app_support(), base.join("Library/Application Support")] {
            std::fs::remove_dir_all(folder.join("com.apple.TCC")).expect("the permission database");
        }
    }
    *mac.tools.desktop_open.lock().unwrap() = has("--app-open");
    *mac.tools.chatgpt_open.lock().unwrap() = has("--app-open");
    let session = Session::new(mac.env.clone());
    let port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4173);
    let server = TcpListener::bind(("127.0.0.1", port)).expect("a free port");
    println!("Preview with a fake Mac: http://127.0.0.1:{port}");
    for stream in server.incoming().flatten() {
        let _ = answer(stream, &session);
    }
}

fn answer(mut stream: TcpStream, session: &Session) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split('?').next().unwrap_or("/");

    let (status, kind, data) = if let Some(command) = path.strip_prefix("/api/") {
        let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match call(session, command, &args) {
            Ok(v) => ("200 OK", "application/json", serde_json::to_vec(&v)?),
            Err(e) => ("400 Bad Request", "application/json", serde_json::to_vec(&json!(e))?),
        }
    } else if path == "/bridge.js" {
        ("200 OK", "text/javascript", BRIDGE.into())
    } else {
        file(path)
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        data.len()
    )?;
    stream.write_all(&data)
}

fn file(path: &str) -> (&'static str, &'static str, Vec<u8>) {
    let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let kind = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("svg") => "image/svg+xml",
        Some("jpg") => "image/jpeg",
        _ => "application/octet-stream",
    };
    match std::fs::read(ui.join(name)) {
        Ok(data) if name == "index.html" => {
            let page = String::from_utf8_lossy(&data);
            let page = page.replacen("<script", "<script src=\"/bridge.js\"></script><script", 1);
            ("200 OK", kind, page.into_bytes())
        }
        Ok(data) if !name.contains("..") => ("200 OK", kind, data),
        _ => ("404 Not Found", "text/plain", b"not found".to_vec()),
    }
}

fn call(session: &Session, command: &str, args: &Value) -> Result<Value, String> {
    let id = args["id"].as_str().unwrap_or("");
    let ids: Vec<String> =
        args["ids"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let to = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
    let done = |r: Result<(), String>| r.map(|()| Value::Null);
    match command {
        "scan" => to(serde_json::to_value(&*session.scan(&|_| {}))),
        "reset" => to(serde_json::to_value(session.reset(&ids)?)),
        "running" => to(serde_json::to_value(session.running())),
        "backups" => to(serde_json::to_value(session.backups())),
        "restore" => to(serde_json::to_value(session.restore(id)?)),
        "delete_backup" => done(session.delete_backup(id)),
        "show_in_finder" => done(session.show_in_finder(id)),
        "open_link" => done(session.open_link(id)),
        "settings" => to(serde_json::to_value(session.settings())),
        "save_settings" => {
            let settings = serde_json::from_value(args["settings"].clone()).map_err(|e| e.to_string())?;
            session.save_settings(&settings)?;
            session.delete_old_backups();
            Ok(Value::Null)
        }
        "backups_size" => Ok(json!(session.backups_size())),
        "show_backups" => done(session.show_backups()),
        "open_page" => done(session.open_page(args["page"].as_str().unwrap_or(""))),
        "about" => to(serde_json::to_value(deagent_core::about::ABOUT)),
        "open_full_disk_access" => done(session.open_full_disk_access()),
        _ => Err("Unknown command".into()),
    }
}
