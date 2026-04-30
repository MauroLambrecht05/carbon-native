// Tiny static-file HTTP server bound to 127.0.0.1 on a random ephemeral port.
//
// Why: Servo refuses `<script type="module">` loaded from `file://` URLs
// ("Non-http scheme"). The Vite-built bundle uses ES modules. Serving the
// dist/ui directory over plain HTTP from localhost gets us past that policy
// without requiring any change to the example apps.
//
// Spec: GET only, serves files under a fixed root, no traversal, returns 404
// on missing/escape, sets a sensible Content-Type by extension.

use anyhow::{anyhow, Context, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

pub fn spawn(root: PathBuf) -> Result<u16> {
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .context("binding loopback HTTP server")?;
    let addr = listener.local_addr().context("local_addr")?;
    let port = addr.port();
    thread::Builder::new()
        .name("carbon-static-http".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                match incoming {
                    Ok(stream) => {
                        let root = root.clone();
                        thread::spawn(move || {
                            if let Err(e) = handle(stream, &root) {
                                tracing::debug!("static http error: {e}");
                            }
                        });
                    }
                    Err(e) => {
                        tracing::warn!("accept failed: {e}");
                        break;
                    }
                }
            }
        })
        .map_err(|e| anyhow!("spawning static http: {e}"))?;
    Ok(port)
}

fn handle(mut stream: TcpStream, root: &Path) -> Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    if request_line.is_empty() {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    // Drain headers (we ignore them).
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }

    if method != "GET" && method != "HEAD" {
        return write_response(&mut stream, 405, "Method Not Allowed", "text/plain", b"405");
    }

    // Strip query / fragment.
    let path_only = target
        .split('?')
        .next()
        .unwrap_or(target)
        .split('#')
        .next()
        .unwrap_or(target);
    let mut rel = path_only.trim_start_matches('/').to_string();
    if rel.is_empty() {
        rel = "index.html".to_string();
    }

    // Reject traversal and absolute drive paths.
    if rel.contains("..") || rel.starts_with('/') || rel.contains(':') {
        return write_response(&mut stream, 400, "Bad Request", "text/plain", b"bad path");
    }

    // Decode percent-escapes in the path component.
    let rel_decoded = percent_encoding::percent_decode_str(&rel)
        .decode_utf8_lossy()
        .into_owned();

    let mut full = PathBuf::from(root);
    for part in rel_decoded.split('/') {
        if part.is_empty() {
            continue;
        }
        full.push(part);
    }
    // Disambiguate that we're still inside root.
    if !full.starts_with(root) {
        return write_response(&mut stream, 400, "Bad Request", "text/plain", b"escape");
    }

    if full.is_dir() {
        full.push("index.html");
    }

    match std::fs::read(&full) {
        Ok(bytes) => {
            let mime = guess_mime(&full);
            write_response(&mut stream, 200, "OK", mime, &bytes)?;
        }
        Err(e) => {
            tracing::debug!("static 404 {} ({})", full.display(), e);
            write_response(
                &mut stream,
                404,
                "Not Found",
                "text/plain",
                format!("not found: {}", path_only).as_bytes(),
            )?;
        }
    }
    Ok(())
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {len}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status = status,
        reason = reason,
        content_type = content_type,
        len = body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

fn guess_mime(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "js" | "mjs" => "application/javascript",
        "css" => "text/css",
        "html" | "htm" => "text/html; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

// Silence unused-import warnings when Read is not used in dead code paths.
#[allow(dead_code)]
fn _force_read_import(_: &mut dyn Read) {}
