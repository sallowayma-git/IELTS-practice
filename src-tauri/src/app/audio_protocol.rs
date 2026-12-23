//! `ielts-audio` custom URI scheme: streams listening audio to the `<audio>`
//! element with HTTP range support.
//!
//! The database lock is held only while the asset is resolved to a file path;
//! all file IO happens afterwards on a blocking thread. The URL path is the
//! percent-encoded asset id (see `convertFileSrc(assetId, 'ielts-audio')`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::app::state::AppDb;

pub const SCHEME: &str = "ielts-audio";

/// An open-ended range is answered in chunks this large; the browser asks for
/// the rest as playback proceeds.
const MAX_CHUNK: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RangeSpec {
    Full,
    Partial { start: u64, end: u64 },
    Unsatisfiable,
}

/// Resolve a `Range` header against a file of `len` bytes (`len > 0`).
/// `end` is inclusive. Only the first range of a multi-range request is served.
pub(crate) fn parse_range(header: Option<&str>, len: u64) -> RangeSpec {
    let Some(raw) = header else {
        return RangeSpec::Full;
    };
    let Some(spec) = raw.trim().strip_prefix("bytes=") else {
        return RangeSpec::Full;
    };
    let first = spec.split(',').next().unwrap_or("").trim();
    let Some((from, to)) = first.split_once('-') else {
        return RangeSpec::Unsatisfiable;
    };
    let (from, to) = (from.trim(), to.trim());
    let (start, end) = match (from.is_empty(), to.is_empty()) {
        (true, true) => return RangeSpec::Unsatisfiable,
        (true, false) => {
            let Ok(suffix) = to.parse::<u64>() else {
                return RangeSpec::Unsatisfiable;
            };
            if suffix == 0 {
                return RangeSpec::Unsatisfiable;
            }
            (len.saturating_sub(suffix), len - 1)
        }
        (false, _) => {
            let Ok(start) = from.parse::<u64>() else {
                return RangeSpec::Unsatisfiable;
            };
            let end = if to.is_empty() {
                start.saturating_add(MAX_CHUNK - 1)
            } else {
                match to.parse::<u64>() {
                    Ok(end) => end,
                    Err(_) => return RangeSpec::Unsatisfiable,
                }
            };
            (start, end.min(len - 1))
        }
    };
    if start >= len || start > end {
        return RangeSpec::Unsatisfiable;
    }
    RangeSpec::Partial {
        start,
        end: end.min(start + MAX_CHUNK - 1),
    }
}

/// Decode `%XX` escapes; `None` for malformed escapes or non-UTF-8 output.
fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The asset id carried by the request path (`/<encoded id>`).
pub(crate) fn asset_id_from_path(path: &str) -> Option<String> {
    let id = percent_decode(path.strip_prefix('/')?)?;
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

pub(crate) fn reply(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .body(Vec::new())
        .expect("static response")
}

pub(crate) fn serve(path: PathBuf, mime: &'static str, range: Option<String>) -> Response<Vec<u8>> {
    let Ok(mut file) = File::open(&path) else {
        return reply(StatusCode::NOT_FOUND);
    };
    let Ok(len) = file.metadata().map(|meta| meta.len()) else {
        return reply(StatusCode::INTERNAL_SERVER_ERROR);
    };
    // The file may have been truncated since it was resolved; parse_range needs len > 0.
    if len == 0 {
        return reply(StatusCode::NOT_FOUND);
    }
    let (status, start, end) = match parse_range(range.as_deref(), len) {
        RangeSpec::Full => (StatusCode::OK, 0, len.saturating_sub(1)),
        RangeSpec::Partial { start, end } => (StatusCode::PARTIAL_CONTENT, start, end),
        RangeSpec::Unsatisfiable => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Vec::new())
                .expect("static response");
        }
    };
    let mut body = vec![0u8; (end + 1 - start) as usize];
    if len > 0
        && (file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut body).is_err())
    {
        return reply(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, body.len());
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    builder.body(body).expect("static response")
}

/// The file and MIME type behind an asset id. The database lock covers the
/// lookup only; callers do the file IO after it is released.
pub(crate) fn resolve<R: Runtime>(app: &AppHandle<R>, asset_id: &str) -> Option<(PathBuf, &'static str)> {
    let root = if asset_id.starts_with(ielts_domain::authored::AUTHORED_ASSET_PREFIX) {
        app.state::<super::state::AppPaths>().authored.clone()
    } else {
        crate::commands::listening::pack_root(app).ok()?
    };
    let db = app.state::<AppDb>();
    db.with_conn(|conn| ielts_db::resolve_listening_audio(conn, asset_id, &root)).ok()
}

pub fn handle(
    ctx: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let Some(asset_id) = asset_id_from_path(request.uri().path()) else {
        return responder.respond(reply(StatusCode::BAD_REQUEST));
    };
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        responder.respond(match resolve(&app, &asset_id) {
            Some((path, mime)) => serve(path, mime, range),
            None => reply(StatusCode::NOT_FOUND),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: u64 = 10_000_000;

    #[test]
    fn no_header_is_a_full_response() {
        assert_eq!(parse_range(None, LEN), RangeSpec::Full);
        assert_eq!(parse_range(Some("items=0-1"), LEN), RangeSpec::Full);
    }

    #[test]
    fn closed_range_is_inclusive_and_clamped() {
        assert_eq!(
            parse_range(Some("bytes=0-99"), LEN),
            RangeSpec::Partial { start: 0, end: 99 }
        );
        assert_eq!(
            parse_range(Some("bytes=9999990-99999999"), LEN),
            RangeSpec::Partial {
                start: 9_999_990,
                end: 9_999_999
            }
        );
    }

    #[test]
    fn open_ended_range_is_capped_to_a_chunk() {
        assert_eq!(
            parse_range(Some("bytes=100-"), LEN),
            RangeSpec::Partial {
                start: 100,
                end: 100 + MAX_CHUNK - 1
            }
        );
        assert_eq!(
            parse_range(Some("bytes=9999000-"), LEN),
            RangeSpec::Partial {
                start: 9_999_000,
                end: 9_999_999
            }
        );
    }

    #[test]
    fn suffix_range_counts_from_the_end() {
        assert_eq!(
            parse_range(Some("bytes=-500"), LEN),
            RangeSpec::Partial {
                start: LEN - 500,
                end: LEN - 1
            }
        );
        assert_eq!(
            parse_range(Some("bytes=-99999999"), 100),
            RangeSpec::Partial { start: 0, end: 99 }
        );
    }

    #[test]
    fn bad_ranges_are_unsatisfiable() {
        for raw in [
            "bytes=10000000-",
            "bytes=5-2",
            "bytes=-0",
            "bytes=-",
            "bytes=a-b",
            "bytes=7",
        ] {
            assert_eq!(
                parse_range(Some(raw), LEN),
                RangeSpec::Unsatisfiable,
                "{raw}"
            );
        }
    }

    #[test]
    fn asset_id_is_decoded_from_the_path() {
        assert_eq!(asset_id_from_path("/l1-test").as_deref(), Some("l1-test"));
        assert_eq!(asset_id_from_path("/a%20b%3Ac").as_deref(), Some("a b:c"));
        assert_eq!(asset_id_from_path("/"), None);
        assert_eq!(asset_id_from_path("/a%2Fb"), None);
        assert_eq!(asset_id_from_path("/%zz"), None);
        assert_eq!(asset_id_from_path("/%ff"), None);
    }
}
