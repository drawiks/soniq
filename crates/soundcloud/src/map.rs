use std::sync::Arc;

use soniq_core::{
    Access, PlaylistDetail, PlaylistSummary, Track, TrackId, UserId, UserSummary,
};

pub(crate) fn track(value: sc_rs_v2::Track) -> Track {
    let artist = value
        .user
        .as_ref()
        .map(|user| user.username.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Неизвестный автор".into());
    let access = match value.access.as_deref() {
        Some("playable") => Access::Playable,
        Some("preview") => Access::Preview,
        Some("blocked") => Access::Blocked,
        _ if value.streamable == Some(false) => Access::Blocked,
        _ => Access::Unknown,
    };
    Track {
        id: TrackId(value.id.0),
        title: Arc::from(if value.title.is_empty() {
            "Без названия"
        } else {
            value.title.as_str()
        }),
        artist: Arc::from(artist.as_str()),
        artist_id: value.user.as_ref().map(|user| UserId(user.id.0)),
        artwork_url: value
            .artwork_url
            .as_deref()
            .map(large_artwork)
            .map(Arc::from),
        duration_ms: value.full_duration.unwrap_or(value.duration),
        permalink_url: value.permalink_url.as_deref().map(Arc::from),
        artist_url: value
            .user
            .as_ref()
            .and_then(|user| user.permalink_url.as_deref())
            .map(Arc::from),
        genre: value
            .genre
            .as_deref()
            .filter(|genre| !genre.is_empty())
            .map(Arc::from),
        playback_count: value.playback_count,
        likes_count: value.likes_count,
        access,
    }
}

fn large_artwork(url: &str) -> String {
    if url.contains("-large.") {
        url.replace("-large.", "-t500x500.")
    } else {
        url.to_string()
    }
}

pub(crate) fn user(value: sc_rs_v2::User) -> UserSummary {
    UserSummary {
        id: UserId(value.id.0),
        username: Arc::from(if value.username.is_empty() {
            "Без имени"
        } else {
            value.username.as_str()
        }),
        full_name: value
            .full_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .map(Arc::from),
        avatar_url: value
            .avatar_url
            .as_deref()
            .map(large_artwork)
            .map(Arc::from),
        permalink_url: value.permalink_url.as_deref().map(Arc::from),
        track_count: value.track_count,
        followers_count: value.followers_count,
    }
}

pub(crate) fn playlist_summary(value: &sc_rs_v2::Playlist) -> PlaylistSummary {
    PlaylistSummary {
        id: value.id.0,
        title: Arc::from(if value.title.is_empty() {
            "Без названия"
        } else {
            value.title.as_str()
        }),
        owner: Arc::from(
            value
                .user
                .as_ref()
                .map(|user| user.username.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or("SoundCloud"),
        ),
        artwork_url: value
            .artwork_url
            .as_deref()
            .or_else(|| {
                value
                    .tracks
                    .first()
                    .and_then(|track| track.artwork_url.as_deref())
            })
            .map(large_artwork)
            .map(Arc::from),
        track_count: value.track_count.or_else(|| {
            (!value.tracks.is_empty()).then_some(value.tracks.len() as u64)
        }),
        duration_ms: (value.duration > 0).then_some(value.duration),
        is_album: value.is_album,
        permalink_url: value.permalink_url.as_deref().map(Arc::from),
    }
}

pub(crate) fn playlist_detail(value: sc_rs_v2::Playlist) -> PlaylistDetail {
    let summary = playlist_summary(&value);
    let tracks = value.tracks.into_iter().map(track).collect();
    PlaylistDetail { summary, tracks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_url_uses_a_larger_rendition() {
        assert_eq!(
            large_artwork("https://i1.sndcdn.com/artworks-abc-large.jpg"),
            "https://i1.sndcdn.com/artworks-abc-t500x500.jpg"
        );
        assert_eq!(
            large_artwork("https://example.test/cover.png"),
            "https://example.test/cover.png"
        );
    }
}

