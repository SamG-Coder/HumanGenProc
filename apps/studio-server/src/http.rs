use crate::model::{self, Model};
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const BAD_REQUEST: &str = "400 Bad Request";
const FORBIDDEN: &str = "403 Forbidden";
const NOT_FOUND: &str = "404 Not Found";
const METHOD: &str = "405 Method Not Allowed";
const TOO_LARGE: &str = "431 Request Header Fields Too Large";
const POLICY: &str = "Connection: close\r\n\
    Cache-Control: no-store\r\n\
    Cross-Origin-Resource-Policy: same-origin\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Permissions-Policy: tools=(self)\r\n\
    Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
    img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'\r\n";

#[derive(Debug, PartialEq)]
enum Route<'a> {
    Web(&'a str),
    Bake(&'a str),
    Model(&'a str),
}

fn baked_file(name: &str) -> bool {
    if matches!(
        name,
        "edit.bin"
            | "eyes.bin"
            | "detail.bin"
            | "walk.bin"
            | "legs.bin"
            | "fit-legs.bin"
            | "exterior.bin"
            | "adipose.bin"
            | "full.json"
            | "viewport.json"
    ) {
        return true;
    }
    if let Some(parts) = name
        .strip_prefix("legs-")
        .or_else(|| name.strip_prefix("fit-legs-"))
        .and_then(|s| s.strip_suffix(".bin"))
    {
        return parts.split_once('-').is_some_and(|(view, pct)| {
            matches!(view, "0" | "1" | "2" | "3") && (pct == "12" || model::preset_percent(pct))
        });
    }
    // Split streams share the archive's exact preset range. The 12% base
    // is available only through the two unnumbered files above.
    if let Some(percent) = name
        .strip_prefix("exterior-")
        .or_else(|| name.strip_prefix("adipose-"))
        .and_then(|s| s.strip_suffix(".bin"))
    {
        return model::preset_percent(percent);
    }
    name.strip_prefix("full-")
        .or_else(|| name.strip_prefix("viewport-"))
        .and_then(|s| s.strip_suffix(".bin"))
        .is_some_and(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
}

fn parse(bytes: &[u8], port: u16) -> Result<Option<Route<'_>>, &'static str> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    let consumed = match request.parse(bytes) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(httparse::Error::TooManyHeaders) => return Err(TOO_LARGE),
        Err(_) => return Err(BAD_REQUEST),
    };
    let header = |key: &str| {
        let mut matching = request
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(key));
        let value = matching.next().map(|h| h.value);
        if matching.next().is_some() {
            return Err(BAD_REQUEST);
        }
        Ok(value)
    };
    let host = header("Host")?.ok_or(FORBIDDEN)?;
    if host != format!("127.0.0.1:{port}").as_bytes()
        && host != format!("localhost:{port}").as_bytes()
    {
        return Err(FORBIDDEN);
    }
    if request.method != Some("GET") {
        return Err(METHOD);
    }
    // One bodyless request per connection. No pipelining or decoding paths.
    if consumed != bytes.len()
        || header("Transfer-Encoding")?.is_some()
        || header("Content-Length")?.is_some_and(|len| len != b"0")
    {
        return Err(BAD_REQUEST);
    }
    let path = request.path.ok_or(BAD_REQUEST)?;
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    let route = match path {
        "/" => Route::Web("index.html"),
        "/index.html"
        | "/assembly.css"
        | "/portraits.webp"
        | "/export.css"
        | "/assembly.js"
        | "/pkg/human_host.js"
        | "/pkg/human_host_bg.wasm" => Route::Web(&path[1..]),
        _ => {
            let name = path.strip_prefix("/local/").ok_or(NOT_FOUND)?;
            let route = if let Some(file) = name.strip_prefix("bake/").filter(|s| baked_file(s)) {
                Route::Bake(file)
            } else if model::editable(name) {
                Route::Model(name)
            } else {
                return Err(NOT_FOUND);
            };
            if header("X-Assembly-Intent")? != Some(b"accepted")
                || header("Sec-Fetch-Site")? != Some(b"same-origin")
                || header("Origin")?
                    .is_some_and(|origin| origin.strip_prefix(b"http://") != Some(host))
            {
                return Err(FORBIDDEN);
            }
            route
        }
    };
    Ok(Some(route))
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("html") => "text/html; charset=utf-8",
        Some("webp") => "image/webp",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn error(mut out: impl Write, status: &str) -> io::Result<()> {
    let allow = if status == METHOD {
        "Allow: GET\r\n"
    } else {
        ""
    };
    write!(
        out,
        "HTTP/1.1 {status}\r\n{POLICY}{allow}Content-Length: 0\r\n\r\n"
    )
}

fn send(out: impl Write, name: &str, len: u64, extra: &str, mut body: impl Read) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    write!(
        out,
        "HTTP/1.1 200 OK\r\n{POLICY}{extra}Content-Type: {}\r\nContent-Length: {len}\r\n\r\n",
        content_type(name)
    )?;
    let mut remaining = len;
    let mut buffer = vec![0; len.min(256 * 1024) as usize];
    loop {
        let n = remaining.min(buffer.len() as u64) as usize;
        body.read_exact(&mut buffer[..n])?;
        remaining -= n as u64;
        // ZIP checks CRC on the EOF read. Keep the final block back until it
        // succeeds, so a corrupt transfer cannot satisfy Content-Length.
        if remaining == 0 && body.read(&mut [0])? != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unexpected stream length",
            ));
        }
        out.write_all(&buffer[..n])?;
        if remaining == 0 {
            break;
        }
    }
    out.flush()
}

// The root is canonical. Check both the requested file and any target.
// Never follow filesystem links, including in public web paths.
fn open_file(root: &Path, directory: &str, name: &str) -> Option<(File, u64)> {
    let path = root.join(directory).join(name);
    if path.canonicalize().ok()? != path || !path.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    Some((file, len))
}

// One hop, exclusively from a private viewport binary to a private
// full-detail binary. Neither the URL nor a file can supply a path.
fn shared_name(bytes: &[u8; 12]) -> Option<&str> {
    let name = std::str::from_utf8(bytes).ok()?;
    (name.starts_with("full-") && baked_file(name)).then_some(name)
}

fn respond<R: Read + Seek>(
    out: impl Write,
    route: Route<'_>,
    root: &Path,
    model: &mut Model<R>,
) -> io::Result<()> {
    let (directory, name) = match route {
        Route::Web(name) => ("apps/web", name),
        Route::Bake(name) => ("bake", name),
        Route::Model(name) => {
            let Ok(entry) = model.archive.by_name(name) else {
                return error(out, NOT_FOUND);
            };
            let extra = if name == "manifest.json" {
                &model.manifest_headers
            } else {
                ""
            };
            return send(out, name, entry.size(), extra, entry);
        }
    };
    let Some((mut file, mut len)) = open_file(root, directory, name) else {
        return error(out, NOT_FOUND);
    };
    if directory == "bake" && name.starts_with("viewport-") && len == 12 {
        let mut bytes = [0; 12];
        file.read_exact(&mut bytes)?;
        let Some(target) = shared_name(&bytes)
            .and_then(|target| open_file(root, "bake", target))
            .filter(|(_, size)| *size >= 20)
        else {
            return error(out, NOT_FOUND);
        };
        (file, len) = target;
    }
    send(out, name, len, "", file.take(len))
}

pub fn handle(
    stream: &mut TcpStream,
    port: u16,
    root: &Path,
    model: &mut Model<File>,
) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bytes = [0; 16 * 1024];
    let mut used = 0;
    while used < bytes.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return error(stream, "408 Request Timeout");
        }
        stream.set_read_timeout(Some(remaining))?;
        let n = stream.read(&mut bytes[used..])?;
        if n == 0 {
            return Ok(());
        }
        used += n;
        match parse(&bytes[..used], port) {
            Ok(None) => continue,
            Ok(Some(route)) => return respond(stream, route, root, model),
            Err(status) => return error(stream, status),
        }
    }
    error(stream, TOO_LARGE)
}
