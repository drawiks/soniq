use crate::models::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerState {
    status: PlaybackStatus,
    track: Option<Track>,
    position_ms: u64,
    duration_ms: u64,
    volume: f32,
    muted: bool,
    error: Option<String>,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            track: None,
            position_ms: 0,
            duration_ms: 0,
            volume: 0.8,
            muted: false,
            error: None,
        }
    }
}

impl PlayerState {
    pub fn status(&self) -> PlaybackStatus {
        self.status
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    pub fn position_ms(&self) -> u64 {
        self.position_ms
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.status,
            PlaybackStatus::Loading | PlaybackStatus::Playing
        )
    }

    pub fn progress(&self) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        (self.position_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }

    pub fn load(&mut self, track: Track) {
        self.duration_ms = track.duration_ms;
        self.track = Some(track);
        self.position_ms = 0;
        self.error = None;
        self.status = PlaybackStatus::Loading;
    }

    pub fn loading(&mut self, position_ms: u64) {
        self.status = PlaybackStatus::Loading;
        self.position_ms = position_ms.min(self.duration_ms.max(position_ms));
        self.error = None;
    }

    pub fn playing(&mut self) {
        self.status = PlaybackStatus::Playing;
        self.error = None;
    }

    pub fn pause(&mut self) {
        if self.status == PlaybackStatus::Playing || self.status == PlaybackStatus::Loading {
            self.status = PlaybackStatus::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.status == PlaybackStatus::Paused {
            self.status = PlaybackStatus::Playing;
        }
    }

    pub fn stop(&mut self) {
        self.status = PlaybackStatus::Stopped;
        self.position_ms = 0;
        self.error = None;
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.status = PlaybackStatus::Error;
        self.error = Some(message.into());
    }

    pub fn tick(&mut self, position_ms: u64) {
        self.position_ms = if self.duration_ms > 0 {
            position_ms.min(self.duration_ms)
        } else {
            position_ms
        };
    }

    pub fn seek_preview(&mut self, position_ms: u64) {
        self.position_ms = if self.duration_ms > 0 {
            position_ms.min(self.duration_ms)
        } else {
            position_ms
        };
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn toggle_muted(&mut self) {
        self.muted = !self.muted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_track_resets_position_and_uses_metadata_duration() {
        let mut state = PlayerState::default();
        state.load(Track::new(1, "A", "B", 120_000));
        assert_eq!(state.status(), PlaybackStatus::Loading);
        assert_eq!(state.duration_ms(), 120_000);
        assert_eq!(state.position_ms(), 0);
        state.tick(150_000);
        assert_eq!(state.position_ms(), 120_000);
        assert_eq!(state.progress(), 1.0);
    }

    #[test]
    fn pause_and_resume_only_affect_active_playback() {
        let mut state = PlayerState::default();
        state.pause();
        assert_eq!(state.status(), PlaybackStatus::Stopped);
        state.load(Track::new(1, "A", "B", 1000));
        state.playing();
        state.pause();
        assert_eq!(state.status(), PlaybackStatus::Paused);
        state.resume();
        assert_eq!(state.status(), PlaybackStatus::Playing);
    }

    #[test]
    fn volume_is_clamped_and_can_be_muted() {
        let mut state = PlayerState::default();
        state.set_volume(2.5);
        assert_eq!(state.volume(), 1.0);
        state.set_volume(-1.0);
        assert_eq!(state.volume(), 0.0);
        state.toggle_muted();
        assert!(state.muted());
    }
}
