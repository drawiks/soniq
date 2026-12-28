use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{CONTENT_TYPE, RANGE};
use reqwest::{Client, Response, Url};
use sc_rs_v2::hls::{HlsPlaylist, HlsSegment};

const MAX_PLAYLIST_BYTES: usize = 2 * 1024 * 1024;
const MAX_MEDIA_BYTES: usize = 128 * 1024 * 1024;
const MAX_SEGMENTS: usize = 5_000;

pub(crate) async fn fetch_media(raw_url: &str) -> Result<Arc<[u8]>, String> {
    let client = Client::builder()
        .user_agent(concat!("soniq/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("could not create media client: {error}"))?;
    let response = client
        .get(raw_url)
        .send()
        .await
        .map_err(|error| format!("stream request failed: {error}"))?;
    ensure_success(&response)?;
    let final_url = response.url().clone();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let looks_like_playlist = content_type.contains("mpegurl")
        || final_url.path().to_ascii_lowercase().ends_with(".m3u8");
    if !looks_like_playlist {
        let bytes = read_limited(response, MAX_MEDIA_BYTES).await?;
        return if bytes.starts_with(b"#EXTM3U") {
            parse_and_fetch_playlist(&client, &bytes, final_url).await
        } else {
            Ok(Arc::from(bytes))
        };
    }
    let bytes = read_limited(response, MAX_PLAYLIST_BYTES).await?;
    parse_and_fetch_playlist(&client, &bytes, final_url).await
}

async fn parse_and_fetch_playlist(
    client: &Client,
    bytes: &[u8],
    base_url: Url,
) -> Result<Arc<[u8]>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "playlist is not valid UTF-8".to_string())?;
    let mut playlist = HlsPlaylist::parse(text, &base_url).map_err(|error| error.to_string())?;
    if playlist.is_master() {
        let variant = playlist
            .variants
            .iter()
            .max_by_key(|variant| {
                variant
                    .average_bandwidth
                    .unwrap_or(variant.bandwidth.unwrap_or(0))
            })
            .ok_or_else(|| "master playlist has no variants".to_string())?;
        let response = client
            .get(variant.uri.clone())
            .send()
            .await
            .map_err(|error| format!("variant request failed: {error}"))?;
        ensure_success(&response)?;
        let variant_url = response.url().clone();
        let variant_bytes = read_limited(response, MAX_PLAYLIST_BYTES).await?;
        let variant_text = std::str::from_utf8(&variant_bytes)
            .map_err(|_| "variant playlist is not valid UTF-8".to_string())?;
        playlist =
            HlsPlaylist::parse(variant_text, &variant_url).map_err(|error| error.to_string())?;
        if playlist.is_master() {
            return Err("nested master playlists are not supported".into());
        }
    }
    if playlist.segments.is_empty() {
        return Err("media playlist has no segments".into());
    }
    if playlist.segments.len() > MAX_SEGMENTS {
        return Err("media playlist is too long".into());
    }
    let mut output = Vec::new();
    let mut last_map: Option<String> = None;
    for segment in &playlist.segments {
        reject_encryption(segment)?;
        if let Some(map) = &segment.map {
            let uri = map
                .uri
                .as_ref()
                .ok_or_else(|| "init map has no URI".to_string())?;
            let identity = format!("{}|{}", uri, map.byterange.as_deref().unwrap_or_default());
            if last_map.as_deref() != Some(identity.as_str()) {
                if last_map.is_some() {
                    return Err("changing init maps are not supported".into());
                }
                let bytes = fetch_part(client, uri, map.byterange.as_deref(), &output).await?;
                output.extend_from_slice(&bytes);
                last_map = Some(identity);
            }
        }
        let bytes =
            fetch_part(client, &segment.uri, segment.byterange.as_deref(), &output).await?;
        output.extend_from_slice(&bytes);
    }
    Ok(Arc::from(output))
}

fn reject_encryption(segment: &HlsSegment) -> Result<(), String> {
    let Some(key) = &segment.key else {
        return Ok(());
    };
    if key.method.eq_ignore_ascii_case("NONE") {
        return Ok(());
    }
    if key.method.eq_ignore_ascii_case("AES-128")
        && key
            .key_format
            .as_deref()
            .is_none_or(|format| format.eq_ignore_ascii_case("identity"))
    {
        return Err("AES-128 encrypted HLS is not supported yet".into());
    }
    Err(format!(
        "stream is protected by unsupported DRM or encryption ({})",
        key.method
    ))
}

async fn fetch_part(
    client: &Client,
    url: &Url,
    byterange: Option<&str>,
    output: &[u8],
) -> Result<Vec<u8>, String> {
    let range = byterange
        .map(parse_byterange)
        .transpose()?
        .map(|(start, length)| format!("bytes={}-{}", start, start + length - 1));
    let mut request = client.get(url.clone());
    if let Some(range) = range {
        request = request.header(RANGE, range);
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("segment request failed: {error}"))?;
    ensure_success(&response)?;
    let remaining = MAX_MEDIA_BYTES.saturating_sub(output.len());
    read_limited(response, remaining).await
}

fn parse_byterange(value: &str) -> Result<(usize, usize), String> {
    let (length, start) = value
        .split_once('@')
        .ok_or_else(|| "byterange without an explicit offset is not supported".to_string())?;
    let length = length
        .trim()
        .parse::<usize>()
        .map_err(|_| "invalid byterange length".to_string())?;
    let start = start
        .trim()
        .parse::<usize>()
        .map_err(|_| "invalid byterange offset".to_string())?;
    if length == 0 {
        return Err("invalid empty byterange".into());
    }
    start
        .checked_add(length)
        .ok_or_else(|| "byterange overflow".to_string())?;
    Ok((start, length))
}

fn ensure_success(response: &Response) -> Result<(), String> {
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("media server returned HTTP {}", response.status()))
    }
}

async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err("media response is too large".into());
    }
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("media download failed: {error}"))?
    {
        if data.len().saturating_add(chunk.len()) > limit {
            return Err("media response is too large".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byterange_is_strict() {
        assert_eq!(parse_byterange("720@10"), Ok((10, 720)));
        assert!(parse_byterange("720").is_err());
        assert!(parse_byterange("0@0").is_err());
        assert!(parse_byterange("x@y").is_err());
    }
}

