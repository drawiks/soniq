use std::fmt;

use sc_rs_v2::{
    ChartParams, Client, CreatePlaylist, PageParams, PlaylistTrack, TrackId as ScTrackId,
    Transcoding, UpdatePlaylist,
};
use soniq_core::{PlaylistDetail, PlaylistSummary, SearchResults, Track, UserSummary};

use crate::error::{Result, SoundCloudError};
use crate::map;

const PAGE_SIZE: u32 = 50;

#[derive(Clone)]
pub struct ResolvedAudio {
    pub url: String,
    pub duration_ms: u64,
    pub quality: String,
}

impl fmt::Debug for ResolvedAudio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedAudio")
            .field("url", &"[REDACTED]")
            .field("duration_ms", &self.duration_ms)
            .field("quality", &self.quality)
            .finish()
    }
}

#[derive(Clone)]
pub struct SoundCloud {
    client: Client,
}

impl SoundCloud {
    pub async fn discover() -> Result<Self> {
        Ok(Self {
            client: Client::discover().await?,
        })
    }

    pub fn with_client_id(client_id: &str, token: Option<&str>) -> Result<Self> {
        let mut builder = Client::builder().client_id(client_id.trim());
        if let Some(token) = token.map(str::trim).filter(|token| !token.is_empty()) {
            builder = builder.oauth_token(token);
        }
        Ok(Self {
            client: builder.build()?,
        })
    }

    pub async fn set_token(&self, token: Option<&str>) -> Result<()> {
        match token.map(str::trim).filter(|token| !token.is_empty()) {
            Some(token) => self.client.set_oauth_token(token).await?,
            None => self.client.clear_oauth_token().await,
        }
        Ok(())
    }

    pub async fn has_token(&self) -> bool {
        self.client.has_oauth_token().await
    }

    pub async fn me(&self) -> Result<UserSummary> {
        Ok(map::user(self.client.me().await?))
    }

    pub async fn charts(&self, limit: u32) -> Result<Vec<Track>> {
        let page = self
            .client
            .charts(&ChartParams::new("trending").limit(limit))
            .await?;
        Ok(page
            .collection
            .into_iter()
            .map(|entry| entry.track)
            .filter(|track| track.streamable != Some(false))
            .map(map::track)
            .collect())
    }

    pub async fn search_tracks(&self, query: &str, limit: u32) -> Result<Vec<Track>> {
        let params = PageParams::new().limit(limit.min(PAGE_SIZE));
        let mut pages = self.client.search_tracks(query.trim(), &params)?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        Ok(page.into_iter().map(map::track).collect())
    }

    pub async fn search_playlists(&self, query: &str, limit: u32) -> Result<Vec<PlaylistSummary>> {
        let params = PageParams::new().limit(limit.min(PAGE_SIZE));
        let mut pages = self.client.search_playlists(query.trim(), &params)?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        Ok(page.iter().map(map::playlist_summary).collect())
    }

    pub async fn search_users(&self, query: &str, limit: u32) -> Result<Vec<UserSummary>> {
        let params = PageParams::new().limit(limit.min(PAGE_SIZE));
        let mut pages = self.client.search_users(query.trim(), &params)?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        Ok(page.into_iter().map(map::user).collect())
    }

    pub async fn search(&self, query: &str, limit: u32) -> Result<SearchResults> {
        let params = PageParams::new().limit(limit.min(PAGE_SIZE));
        let mut pages = self.client.search_all(query.trim(), &params)?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        let mut results = SearchResults::default();
        for item in page {
            match item {
                sc_rs_v2::Resolved::Track(track) => results.tracks.push(map::track(*track)),
                sc_rs_v2::Resolved::Playlist(playlist) => {
                    results.playlists.push(map::playlist_summary(&playlist))
                }
                sc_rs_v2::Resolved::User(user) => results.users.push(map::user(*user)),
                _ => results.other += 1,
            }
        }
        Ok(results)
    }

    pub async fn playlist(&self, id: u64) -> Result<PlaylistDetail> {
        let playlist = self.client.playlist(sc_rs_v2::PlaylistId(id)).await?;
        Ok(map::playlist_detail(playlist))
    }

    pub async fn liked_tracks(&self, user_id: u64) -> Result<Vec<Track>> {
        let mut pages = self.client.user_track_likes(
            sc_rs_v2::UserId(user_id),
            &PageParams::new().limit(PAGE_SIZE),
        )?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        Ok(page
            .into_iter()
            .filter_map(|item| item.track)
            .map(map::track)
            .collect())
    }

    pub async fn own_playlists(&self, user_id: u64) -> Result<Vec<PlaylistSummary>> {
        let mut pages = self.client.user_playlists(
            sc_rs_v2::UserId(user_id),
            &PageParams::new().limit(PAGE_SIZE),
        )?;
        let page = pages
            .next_page()
            .await?
            .map(|page| page.collection)
            .unwrap_or_default();
        Ok(page.iter().map(map::playlist_summary).collect())
    }

    pub async fn like_track(&self, user_id: u64, track_id: u64, liked: bool) -> Result<()> {
        let user = sc_rs_v2::UserId(user_id);
        let track = ScTrackId(track_id);
        if liked {
            self.client.like_track(user, track).await?;
        } else {
            self.client.unlike_track(user, track).await?;
        }
        Ok(())
    }

    pub async fn create_playlist(&self, title: &str, track_ids: &[u64]) -> Result<PlaylistSummary> {
        let tracks: Vec<PlaylistTrack> = track_ids
            .iter()
            .map(|&id| PlaylistTrack::from(ScTrackId(id)))
            .collect();
        let request = CreatePlaylist::new(title.trim(), "private", tracks);
        let created = self.client.create_playlist(&request).await?;
        Ok(map::playlist_summary(&created))
    }

    pub async fn add_to_playlist(&self, playlist_id: u64, track_id: u64) -> Result<PlaylistDetail> {
        let playlist = self
            .client
            .playlist(sc_rs_v2::PlaylistId(playlist_id))
            .await?;
        let mut ids: Vec<u64> = playlist.tracks.iter().map(|track| track.id.0).collect();
        if !ids.contains(&track_id) {
            ids.push(track_id);
        }
        self.replace_playlist_tracks(playlist_id, ids).await
    }

    pub async fn remove_from_playlist(
        &self,
        playlist_id: u64,
        track_id: u64,
    ) -> Result<PlaylistDetail> {
        let playlist = self
            .client
            .playlist(sc_rs_v2::PlaylistId(playlist_id))
            .await?;
        let ids: Vec<u64> = playlist
            .tracks
            .iter()
            .map(|track| track.id.0)
            .filter(|&id| id != track_id)
            .collect();
        self.replace_playlist_tracks(playlist_id, ids).await
    }

    async fn replace_playlist_tracks(
        &self,
        playlist_id: u64,
        track_ids: Vec<u64>,
    ) -> Result<PlaylistDetail> {
        let tracks = track_ids
            .into_iter()
            .map(|id| PlaylistTrack::from(ScTrackId(id)))
            .collect();
        let update = UpdatePlaylist {
            tracks: Some(tracks),
            ..UpdatePlaylist::default()
        };
        let updated = self
            .client
            .update_playlist(sc_rs_v2::PlaylistId(playlist_id), &update)
            .await?;
        Ok(map::playlist_detail(updated))
    }

    pub async fn resolve_audio(&self, track_id: u64) -> Result<ResolvedAudio> {
        let track = self.client.track(ScTrackId(track_id)).await?;
        let transcoding = choose_transcoding(track.transcodings()).ok_or_else(|| {
            SoundCloudError::Unavailable("у трека нет доступного аудиопотока".into())
        })?;
        let resolved = self.client.resolve_transcoding(transcoding).await?;
        Ok(ResolvedAudio {
            url: resolved.url().to_string(),
            duration_ms: track.full_duration.unwrap_or(track.duration),
            quality: transcoding
                .preset
                .clone()
                .or_else(|| {
                    transcoding
                        .format
                        .as_ref()
                        .and_then(|format| format.mime_type.clone())
                })
                .unwrap_or_else(|| "audio".into()),
        })
    }
}

fn choose_transcoding(transcodings: &[Transcoding]) -> Option<&Transcoding> {
    transcodings
        .iter()
        .max_by_key(|transcoding| {
            let format = transcoding.format.as_ref();
            let protocol = format
                .and_then(|format| format.protocol.as_deref())
                .unwrap_or_default();
            let mime = format
                .and_then(|format| format.mime_type.as_deref())
                .unwrap_or_default();
            let preset = transcoding.preset.as_deref().unwrap_or_default();
            let score = if protocol.eq_ignore_ascii_case("hls") && mime.contains("mp4") {
                if preset.contains("160") {
                    500
                } else if preset.contains("96") {
                    450
                } else {
                    400
                }
            } else if protocol.eq_ignore_ascii_case("hls") && mime.contains("mpeg") {
                300
            } else if protocol.eq_ignore_ascii_case("progressive") {
                200
            } else {
                0
            };
            score
                - if transcoding.snipped == Some(true) {
                    1_000
                } else {
                    0
                }
        })
        .filter(|transcoding| {
            let format = transcoding.format.as_ref();
            let protocol = format
                .and_then(|format| format.protocol.as_deref())
                .unwrap_or_default();
            protocol.eq_ignore_ascii_case("hls") || protocol.eq_ignore_ascii_case("progressive")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcoding(preset: &str, protocol: &str, mime: &str) -> Transcoding {
        Transcoding {
            url: "https://api-v2.soundcloud.com/media/example".into(),
            preset: Some(preset.into()),
            duration: None,
            snipped: Some(false),
            format: Some(sc_rs_v2::Format {
                protocol: Some(protocol.into()),
                mime_type: Some(mime.into()),
            }),
            quality: None,
        }
    }

    #[test]
    fn prefers_aac_hls_over_legacy_formats() {
        let items = vec![
            transcoding("abr_sq", "hls", "audio/mpegurl"),
            transcoding("aac_96k", "hls", "audio/mp4; codecs=\"mp4a.40.2\""),
            transcoding("aac_160k", "hls", "audio/mp4; codecs=\"mp4a.40.2\""),
        ];
        assert_eq!(
            choose_transcoding(&items).and_then(|item| item.preset.as_deref()),
            Some("aac_160k")
        );
    }

    #[test]
    fn ignores_snipped_and_unknown_protocols() {
        let items = vec![transcoding("aac_160k", "progressive", "audio/mpeg")];
        assert_eq!(
            choose_transcoding(&items).and_then(|item| item.preset.as_deref()),
            Some("aac_160k")
        );
        let mut preview = transcoding("aac_160k", "hls", "audio/mp4");
        preview.snipped = Some(true);
        assert!(choose_transcoding(&[preview]).is_some());
        let unknown = transcoding("x", "ftp", "application/octet-stream");
        assert!(choose_transcoding(&[unknown]).is_none());
    }
}
