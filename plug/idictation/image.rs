//! Only public PNGs returned by the selected paper. Never forward WebView credentials.
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{Client, Url};
use std::{io::Cursor, time::Duration};

const LIMIT: usize = 3 * 1024 * 1024;
const DECODED_LIMIT: usize = 32 * 1024 * 1024;
const PREFIX: &str = "data:image/png;base64,";
const INVALID: &str = "爱听写题图格式或尺寸异常，无法安全显示";
const FAILED: &str = "爱听写题图加载失败，请稍后重试";

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Map,
    Chart,
}

fn target(kind: Kind, raw: &str) -> Result<Url, String> {
    let host = match kind {
        Kind::Map => "idictation-article.oss-cn-beijing.aliyuncs.com",
        Kind::Chart => "xxf-audio.oss-cn-beijing.aliyuncs.com",
    };
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if raw.len() > 4096 || !raw.starts_with(&format!("https://{host}/"))
        || url.host_str() != Some(host) || url.fragment().is_some()
        || !url.path().to_ascii_lowercase().ends_with(".png")
    {
        return Err("爱听写题图来源尚未支持".into());
    }
    Ok(url)
}

fn png_data(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > LIMIT { return Err(INVALID.into()); }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: DECODED_LIMIT });
    let mut reader = decoder.read_info().map_err(|_| INVALID)?;
    let info = reader.info();
    if info.animation_control.is_some() || info.width > 8192 || info.height > 8192
        || u64::from(info.width) * u64::from(info.height) > 8_388_608
    {
        return Err(INVALID.into());
    }
    let size = reader.output_buffer_size().filter(|n| *n <= DECODED_LIMIT).ok_or(INVALID)?;
    reader.next_frame(&mut vec![0; size]).map_err(|_| INVALID)?;
    reader.finish().map_err(|_| INVALID)?;
    Ok(format!("{PREFIX}{}", STANDARD.encode(bytes)))
}

pub(super) async fn download(kind: Kind, raw: &str) -> Result<String, String> {
    let url = target(kind, raw)?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(12))
        .build().map_err(|_| FAILED)?;
    let mut response = client.get(url).send().await.map_err(|_| FAILED)?;
    if response.status() != reqwest::StatusCode::OK { return Err(FAILED.into()); }
    let mime = response.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok()).and_then(|s| s.split(';').next()).unwrap_or("");
    if !mime.trim().eq_ignore_ascii_case("image/png")
        || response.content_length().is_some_and(|n| n > LIMIT as u64)
    {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| FAILED)? {
        if bytes.len() + chunk.len() > LIMIT { return Err(INVALID.into()); }
        bytes.extend_from_slice(&chunk);
    }
    png_data(&bytes)
}

// map_data is produced only by download(), never copied from an upstream group.
pub(super) fn validate_map(data: &str) -> Result<(), String> {
    let encoded = data.strip_prefix(PREFIX).ok_or(INVALID)?;
    if encoded.len() > LIMIT / 3 * 4 || !encoded.starts_with("iVBORw0KGgo")
        || !encoded.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../developer/tests/rust/idictation_image.rs"]
mod tests;
