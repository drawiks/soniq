use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($name:ident) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl From<u64> for $name {
            fn from(value: u64) -> Self {
                Self(value)
            }
        }

        impl FromStr for $name {
            type Err = std::num::ParseIntError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                value.parse().map(Self)
            }
        }
    };
}

id_type!(TrackId);
id_type!(UserId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Playable,
    Preview,
    Blocked,
    #[default]
    Unknown,
}

impl Access {
    pub fn is_playable(self) -> bool {
        matches!(self, Self::Playable | Self::Preview | Self::Unknown)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub title: Arc<str>,
    pub artist: Arc<str>,
    pub artist_id: Option<UserId>,
    pub artwork_url: Option<Arc<str>>,
    pub duration_ms: u64,
    pub permalink_url: Option<Arc<str>>,
    pub artist_url: Option<Arc<str>>,
    pub genre: Option<Arc<str>>,
    pub playback_count: Option<u64>,
    pub likes_count: Option<u64>,
    pub access: Access,
}

impl Track {
    pub fn new(id: u64, title: &str, artist: &str, duration_ms: u64) -> Self {
        Self {
            id: TrackId(id),
            title: Arc::from(title),
            artist: Arc::from(artist),
            artist_id: None,
            artwork_url: None,
            duration_ms,
            permalink_url: None,
            artist_url: None,
            genre: None,
            playback_count: None,
            likes_count: None,
            access: Access::Playable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSummary {
    pub id: UserId,
    pub username: Arc<str>,
    pub full_name: Option<Arc<str>>,
    pub avatar_url: Option<Arc<str>>,
    pub permalink_url: Option<Arc<str>>,
    pub track_count: Option<u64>,
    pub followers_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: u64,
    pub title: Arc<str>,
    pub owner: Arc<str>,
    pub artwork_url: Option<Arc<str>>,
    pub track_count: Option<u64>,
    pub duration_ms: Option<u64>,
    pub is_album: bool,
    pub permalink_url: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistDetail {
    pub summary: PlaylistSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub playlists: Vec<PlaylistSummary>,
    pub users: Vec<UserSummary>,
    pub other: usize,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.playlists.is_empty() && self.users.is_empty()
    }

    pub fn total(&self) -> usize {
        self.tracks.len() + self.playlists.len() + self.users.len()
    }
}
