use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{AppContext, Context, Entity, Subscription, rgb};
use soniq_audio::{AudioEngine, AudioEvent, PlaybackRequest};
use soniq_core::{
    PlaybackStatus, PlayerState, PlaylistDetail, PlaylistSummary, Queue, Repeat, SearchResults,
    Track, TrackId, UserSummary,
};
use soniq_soundcloud::{ResolvedAudio, SoundCloud};
use soniq_theme::{Theme, builtin_themes};

use crate::settings::{self, AppPaths, Settings};
use crate::text_input::{TextInput, TextInputEvent};

type AccountData = (UserSummary, Vec<Track>, Vec<PlaylistSummary>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Home,
    Search,
    Liked,
    Playlists,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchTab {
    Tracks,
    Playlists,
    People,
}

pub(crate) enum Message {
    Provider(Result<(SoundCloud, bool), String>),
    Home {
        request: u64,
        result: Result<Vec<Track>, String>,
    },
    Search {
        request: u64,
        result: Result<SearchResults, String>,
    },
    AccountReady {
        provider: Option<SoundCloud>,
        user: UserSummary,
        likes: Vec<Track>,
        playlists: Vec<PlaylistSummary>,
    },
    AccountFailed {
        error: String,
    },
    PlaylistLoaded {
        request: u64,
        result: Result<PlaylistDetail, String>,
    },
    StreamResolved {
        request: u64,
        result: Result<ResolvedAudio, String>,
    },
    LikeFinished {
        track: Track,
        liked: bool,
        result: Result<(), String>,
    },
    LikesLoaded(Result<Vec<Track>, String>),
    PlaylistCreated(Result<PlaylistSummary, String>),
    PlaylistUpdated {
        playlist_id: u64,
        result: Result<PlaylistDetail, String>,
    },
}

pub struct SoniqApp {
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) paths: AppPaths,
    pub(crate) settings: Settings,
    pub(crate) themes: Vec<Theme>,
    pub(crate) theme: Theme,
    pub(crate) provider: Option<SoundCloud>,
    pub(crate) provider_error: Option<String>,
    messages_tx: Sender<Message>,
    messages_rx: Receiver<Message>,
    pub(crate) audio: Option<AudioEngine>,
    pub(crate) audio_error: Option<String>,
    pub(crate) queue: Queue,
    pub(crate) player: PlayerState,
    pub(crate) section: Section,
    pub(crate) search_input: Entity<TextInput>,
    pub(crate) token_input: Entity<TextInput>,
    pub(crate) client_id_input: Entity<TextInput>,
    pub(crate) new_playlist_input: Entity<TextInput>,
    pub(crate) search_text: String,
    search_request: u64,
    pub(crate) search_results: SearchResults,
    pub(crate) search_loading: bool,
    pub(crate) search_pending: bool,
    pub(crate) search_error: Option<String>,
    pub(crate) search_tab: SearchTab,
    pub(crate) home_tracks: Arc<Vec<Track>>,
    pub(crate) home_loading: bool,
    pub(crate) home_error: Option<String>,
    home_request: u64,
    pub(crate) account: Option<UserSummary>,
    pub(crate) account_loading: bool,
    pub(crate) likes: HashSet<TrackId>,
    pub(crate) liked_tracks: Arc<Vec<Track>>,
    pub(crate) liked_loading: bool,
    pub(crate) liked_error: Option<String>,
    pub(crate) own_playlists: Arc<Vec<PlaylistSummary>>,
    pub(crate) playlists_loading: bool,
    pub(crate) playlists_error: Option<String>,
    pub(crate) open_playlist: Option<PlaylistDetail>,
    pub(crate) opened_playlist_id: Option<u64>,
    pub(crate) playlist_loading: bool,
    pub(crate) playlist_error: Option<String>,
    playlist_request: u64,
    pub(crate) playlist_tracks: Arc<Vec<Track>>,
    pub(crate) playlist_picker: Option<Track>,
    pub(crate) queue_open: bool,
    pub(crate) banner: Option<String>,
    pub(crate) settings_message: Option<String>,
    pub(crate) settings_error: bool,
    play_request: u64,
    shuffle_seed: u64,
    _subscriptions: Vec<Subscription>,
}

impl SoniqApp {
    pub(crate) fn new(
        runtime: tokio::runtime::Runtime,
        loaded_settings: Settings,
        stored_token: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let paths = AppPaths::discover();
        let mut settings = loaded_settings;
        settings.volume = settings.volume.clamp(0.0, 1.0);
        let mut themes = builtin_themes();
        themes.extend(settings::load_custom_themes(&paths.themes_dir));
        if !themes.iter().any(|theme| theme.id == settings.theme_id) {
            settings.theme_id = themes
                .iter()
                .find(|theme| theme.id == "soniq.night")
                .or_else(|| themes.first())
                .map(|theme| theme.id.clone())
                .unwrap_or_default();
        }
        let theme = themes
            .iter()
            .find(|theme| theme.id == settings.theme_id)
            .cloned()
            .unwrap_or_else(|| themes[0].clone());
        let (messages_tx, messages_rx) = mpsc::channel();
        let search_input = cx.new(|cx| TextInput::new("Найти трек, исполнителя или плейлист…", cx));
        let token_input = cx.new(|cx| TextInput::new("OAuth token из cookie oauth_token", cx));
        let client_id_input = cx.new(|cx| TextInput::new("client_id (необязательно)", cx));
        let new_playlist_input = cx.new(|cx| TextInput::new("Название нового плейлиста", cx));
        let subscription = cx.subscribe(&search_input, |this, _, _: &TextInputEvent, cx| {
            this.search_changed(cx);
        });
        let (audio, audio_error) = match AudioEngine::start() {
            Ok(audio) => {
                audio.set_volume(settings.volume);
                (Some(audio), None)
            }
            Err(error) => (None, Some(error)),
        };
        let env_client_id = std::env::var("SONIQ_CLIENT_ID")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let env_token = std::env::var("SONIQ_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let effective_token = env_token.or(stored_token);
        let client_id = env_client_id.unwrap_or_else(|| settings.client_id.trim().to_string());
        let startup_sender = messages_tx.clone();
        runtime.spawn(async move {
            let result = async {
                let provider = if client_id.is_empty() {
                    let provider = SoundCloud::discover()
                        .await
                        .map_err(|error| error.to_string())?;
                    if let Some(token) = effective_token.as_deref() {
                        provider
                            .set_token(Some(token))
                            .await
                            .map_err(|error| error.to_string())?;
                    }
                    provider
                } else {
                    SoundCloud::with_client_id(&client_id, effective_token.as_deref())
                        .map_err(|error| error.to_string())?
                };
                let has_token = provider.has_token().await;
                Ok((provider, has_token))
            }
            .await;
            let _ = startup_sender.send(Message::Provider(result));
        });
        let mut app = Self {
            runtime,
            paths,
            settings,
            themes,
            theme,
            provider: None,
            provider_error: None,
            messages_tx,
            messages_rx,
            audio,
            audio_error,
            queue: Queue::new(),
            player: PlayerState::default(),
            section: Section::Home,
            search_input,
            token_input,
            client_id_input,
            new_playlist_input,
            search_text: String::new(),
            search_request: 0,
            search_results: SearchResults::default(),
            search_loading: false,
            search_pending: false,
            search_error: None,
            search_tab: SearchTab::Tracks,
            home_tracks: Arc::new(Vec::new()),
            home_loading: false,
            home_error: None,
            home_request: 0,
            account: None,
            account_loading: false,
            likes: HashSet::new(),
            liked_tracks: Arc::new(Vec::new()),
            liked_loading: false,
            liked_error: None,
            own_playlists: Arc::new(Vec::new()),
            playlists_loading: false,
            playlists_error: None,
            open_playlist: None,
            opened_playlist_id: None,
            playlist_loading: false,
            playlist_error: None,
            playlist_request: 0,
            playlist_tracks: Arc::new(Vec::new()),
            playlist_picker: None,
            queue_open: false,
            banner: None,
            settings_message: None,
            settings_error: false,
            play_request: 0,
            shuffle_seed: unix_seed(),
            _subscriptions: vec![subscription],
        };
        app.player.set_volume(app.settings.volume);
        app.apply_input_colors(cx);
        app.start_ticker(cx);
        app
    }

    fn start_ticker(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let messages: Vec<Message> = self.messages_rx.try_iter().collect();
        let mut changed = false;
        for message in messages {
            self.handle_message(message, cx);
            changed = true;
        }
        let events = self
            .audio
            .as_ref()
            .map(AudioEngine::drain_events)
            .unwrap_or_default();
        if !events.is_empty() {
            for event in events {
                self.handle_audio_event(event);
            }
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn handle_message(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Provider(Ok((provider, has_token))) => {
                self.provider = Some(provider.clone());
                self.provider_error = None;
                self.load_home();
                if has_token {
                    self.fetch_account(provider, None);
                } else if !self.search_text.trim().is_empty() && !self.search_loading {
                    self.begin_search();
                }
            }
            Message::Provider(Err(error)) => {
                self.provider_error = Some(error.clone());
                self.home_loading = false;
                self.home_error = Some(error);
            }
            Message::Home { request, result } => {
                if request != self.home_request {
                    return;
                }
                self.home_loading = false;
                match result {
                    Ok(tracks) => {
                        self.home_tracks = Arc::new(tracks);
                        self.home_error = None;
                    }
                    Err(error) => self.home_error = Some(error),
                }
            }
            Message::Search { request, result } => {
                if request != self.search_request {
                    return;
                }
                self.search_loading = false;
                match result {
                    Ok(results) => {
                        self.search_results = results;
                        self.search_error = None;
                    }
                    Err(error) => {
                        self.search_results = SearchResults::default();
                        self.search_error = Some(error);
                    }
                }
            }
            Message::AccountReady {
                provider,
                user,
                likes,
                playlists,
            } => {
                if let Some(provider) = provider {
                    self.provider = Some(provider);
                }
                self.likes = likes.iter().map(|track| track.id).collect();
                self.liked_tracks = Arc::new(likes);
                self.own_playlists = Arc::new(playlists);
                self.account = Some(user);
                self.account_loading = false;
                self.liked_loading = false;
                self.playlists_loading = false;
                self.liked_error = None;
                self.playlists_error = None;
                self.settings_error = false;
                self.settings_message = Some("Аккаунт подключён".into());
                self.banner = None;
                self.token_input
                    .update(cx, |input, cx| input.set_text("", cx));
            }
            Message::AccountFailed { error } => {
                self.account = None;
                self.likes.clear();
                self.liked_tracks = Arc::new(Vec::new());
                self.own_playlists = Arc::new(Vec::new());
                self.account_loading = false;
                self.liked_loading = false;
                self.playlists_loading = false;
                self.settings_error = true;
                self.settings_message = Some(error.clone());
                self.liked_error = Some(error.clone());
                self.playlists_error = Some(error);
            }
            Message::PlaylistLoaded { request, result } => {
                if request != self.playlist_request {
                    return;
                }
                self.playlist_loading = false;
                match result {
                    Ok(detail) => {
                        self.playlist_tracks = Arc::new(detail.tracks.clone());
                        self.open_playlist = Some(detail);
                        self.playlist_error = None;
                    }
                    Err(error) => self.playlist_error = Some(error),
                }
            }
            Message::StreamResolved { request, result } => {
                if request != self.play_request {
                    return;
                }
                match result {
                    Ok(resolved) => {
                        if let Some(audio) = &self.audio {
                            let duration_ms = self.player.duration_ms().max(resolved.duration_ms);
                            audio.play(PlaybackRequest {
                                url: resolved.url,
                                duration_ms,
                            });
                        }
                    }
                    Err(error) => self
                        .player
                        .fail(format!("Не удалось получить поток: {error}")),
                }
            }
            Message::LikeFinished {
                track,
                liked,
                result,
            } => {
                if let Err(error) = result {
                    if liked {
                        self.likes.remove(&track.id);
                        let filtered: Vec<Track> = self
                            .liked_tracks
                            .iter()
                            .filter(|item| item.id != track.id)
                            .cloned()
                            .collect();
                        self.liked_tracks = Arc::new(filtered);
                    } else {
                        self.likes.insert(track.id);
                        let mut restored = Vec::with_capacity(self.liked_tracks.len() + 1);
                        restored.push(track);
                        restored.extend(self.liked_tracks.iter().cloned());
                        self.liked_tracks = Arc::new(restored);
                    }
                    self.banner = Some(format!("Не удалось изменить лайк: {error}"));
                }
            }
            Message::LikesLoaded(result) => {
                self.liked_loading = false;
                match result {
                    Ok(tracks) => {
                        self.likes = tracks.iter().map(|track| track.id).collect();
                        self.liked_tracks = Arc::new(tracks);
                        self.liked_error = None;
                    }
                    Err(error) => self.liked_error = Some(error),
                }
            }
            Message::PlaylistCreated(result) => match result {
                Ok(summary) => {
                    let mut playlists = self.own_playlists.as_ref().clone();
                    playlists.insert(0, summary);
                    self.own_playlists = Arc::new(playlists);
                    self.new_playlist_input
                        .update(cx, |input, cx| input.set_text("", cx));
                }
                Err(error) => {
                    self.playlists_error = Some(error.clone());
                    self.banner = Some(format!("Не удалось создать плейлист: {error}"));
                }
            },
            Message::PlaylistUpdated {
                playlist_id,
                result,
            } => match result {
                Ok(detail) => {
                    let title = detail.summary.title.to_string();
                    let mut playlists = self.own_playlists.as_ref().clone();
                    if let Some(summary) = playlists
                        .iter_mut()
                        .find(|summary| summary.id == playlist_id)
                    {
                        summary.track_count = detail.summary.track_count;
                        summary.duration_ms = detail.summary.duration_ms;
                    }
                    self.own_playlists = Arc::new(playlists);
                    if self.opened_playlist_id == Some(playlist_id) {
                        self.playlist_tracks = Arc::new(detail.tracks.clone());
                        self.open_playlist = Some(detail);
                    }
                    self.playlist_picker = None;
                    self.banner = Some(format!("Трек добавлен в плейлист «{title}»"));
                }
                Err(error) => {
                    self.banner = Some(format!("Не удалось изменить плейлист: {error}"));
                }
            },
        }
    }

    fn handle_audio_event(&mut self, event: AudioEvent) {
        match event {
            AudioEvent::Playing { position_ms } => {
                self.player.tick(position_ms);
                self.player.playing();
            }
            AudioEvent::Paused { position_ms } => {
                self.player.tick(position_ms);
                self.player.pause();
            }
            AudioEvent::Progress { position_ms } => {
                self.player.tick(position_ms);
            }
            AudioEvent::Finished => {
                if self.player.duration_ms() > 0 {
                    self.player.tick(self.player.duration_ms());
                }
                if let Some(track) = self.queue.advance(true).cloned() {
                    self.start_track(track);
                } else {
                    self.player.stop();
                }
            }
            AudioEvent::Failed(error) => {
                self.player
                    .fail(format!("Не удалось воспроизвести трек: {error}"));
            }
        }
    }

    fn load_home(&mut self) {
        let Some(provider) = self.provider.clone() else {
            return;
        };
        self.home_request = self.home_request.wrapping_add(1);
        let request = self.home_request;
        self.home_loading = true;
        self.home_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = provider.charts(40).await.map_err(|error| error.to_string());
            let _ = sender.send(Message::Home { request, result });
        });
    }

    pub(crate) fn retry_home(&mut self, cx: &mut Context<Self>) {
        if self.provider.is_none() {
            self.restart_discovery();
        } else {
            self.load_home();
        }
        cx.notify();
    }

    fn restart_discovery(&mut self) {
        self.provider_error = None;
        self.home_loading = true;
        self.home_error = None;
        let sender = self.messages_tx.clone();
        let client_id = self.settings.client_id.trim().to_string();
        self.runtime.spawn(async move {
            let result = if client_id.is_empty() {
                SoundCloud::discover()
                    .await
                    .map(|provider| (provider, false))
            } else {
                SoundCloud::with_client_id(&client_id, None).map(|provider| (provider, false))
            }
            .map_err(|error| error.to_string());
            let _ = sender.send(Message::Provider(result));
        });
    }

    pub(crate) fn search_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.search_input.read(cx).content().to_string();
        self.search_text = text;
        self.search_request = self.search_request.wrapping_add(1);
        self.search_results = SearchResults::default();
        self.search_error = None;
        self.search_loading = false;
        if self.search_text.trim().is_empty() {
            self.search_pending = false;
            cx.notify();
            return;
        }
        self.search_pending = true;
        let generation = self.search_request;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(320))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.search_request == generation {
                    this.begin_search();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn begin_search(&mut self) {
        let query = self.search_text.trim().to_string();
        if query.is_empty() {
            return;
        }
        let Some(provider) = self.provider.clone() else {
            self.search_error = Some("Провайдер ещё не готов. Попробуйте ещё раз.".into());
            self.search_pending = false;
            return;
        };
        self.search_request = self.search_request.wrapping_add(1);
        let request = self.search_request;
        self.search_pending = false;
        self.search_loading = true;
        self.search_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = provider
                .search(&query, 50)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::Search { request, result });
        });
    }

    fn fetch_account(&mut self, provider: SoundCloud, replace_provider: Option<SoundCloud>) {
        self.account_loading = true;
        self.liked_loading = true;
        self.playlists_loading = true;
        self.liked_error = None;
        self.playlists_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            match load_account(&provider).await {
                Ok((user, likes, playlists)) => {
                    let _ = sender.send(Message::AccountReady {
                        provider: replace_provider,
                        user,
                        likes,
                        playlists,
                    });
                }
                Err(error) => {
                    let _ = sender.send(Message::AccountFailed { error });
                }
            }
        });
    }

    pub(crate) fn connect_account(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).content().trim().to_string();
        if token.is_empty() {
            self.settings_error = true;
            self.settings_message =
                Some("Вставьте OAuth token из cookie oauth_token на soundcloud.com".into());
            cx.notify();
            return;
        }
        let client_id = {
            let typed = self.client_id_input.read(cx).content().trim().to_string();
            if typed.is_empty() {
                self.settings.client_id.trim().to_string()
            } else {
                typed
            }
        };
        let mut storage_warning = None;
        if let Err(error) = settings::store_token(&token) {
            storage_warning = Some(error);
        }
        self.settings.client_id = client_id.clone();
        self.client_id_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.token_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.save_settings();
        self.account_loading = true;
        self.liked_loading = true;
        self.playlists_loading = true;
        self.settings_message = Some("Проверяем доступ к аккаунту…".into());
        self.settings_error = false;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = async {
                let provider = if client_id.is_empty() {
                    let provider = match SoundCloud::discover().await {
                        Ok(provider) => provider,
                        Err(error) => return Err(error.to_string()),
                    };
                    if let Err(error) = provider.set_token(Some(&token)).await {
                        return Err(error.to_string());
                    }
                    provider
                } else {
                    SoundCloud::with_client_id(&client_id, Some(&token))
                        .map_err(|error| error.to_string())?
                };
                let data = load_account(&provider).await?;
                Ok((provider, data))
            }
            .await;
            match result {
                Ok((provider, (user, likes, playlists))) => {
                    let _ = sender.send(Message::AccountReady {
                        provider: Some(provider),
                        user,
                        likes,
                        playlists,
                    });
                }
                Err(mut error) => {
                    if let Some(warning) = storage_warning {
                        error = format!("{error}. {warning}");
                    }
                    let _ = sender.send(Message::AccountFailed { error });
                }
            }
        });
        let _ = window;
        cx.notify();
    }

    pub(crate) fn logout(&mut self, cx: &mut Context<Self>) {
        settings::clear_token();
        self.account = None;
        self.likes.clear();
        self.liked_tracks = Arc::new(Vec::new());
        self.own_playlists = Arc::new(Vec::new());
        self.open_playlist = None;
        self.opened_playlist_id = None;
        self.account_loading = false;
        self.settings_message = Some("Вы вышли из аккаунта. Токен удалён с устройства.".into());
        self.settings_error = false;
        self.banner = None;
        if let Some(provider) = self.provider.clone() {
            self.runtime.spawn(async move {
                provider.set_token(None).await.ok();
            });
        }
        cx.notify();
    }

    pub(crate) fn reload_playlists(&mut self, cx: &mut Context<Self>) {
        let Some(user) = self.account.clone() else {
            return;
        };
        let Some(provider) = self.provider.clone() else {
            return;
        };
        self.playlists_loading = true;
        self.playlists_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            match load_account(&provider).await {
                Ok((loaded_user, likes, playlists)) => {
                    let _ = sender.send(Message::AccountReady {
                        provider: None,
                        user: if loaded_user.id == user.id {
                            loaded_user
                        } else {
                            user
                        },
                        likes,
                        playlists,
                    });
                }
                Err(error) => {
                    let _ = sender.send(Message::AccountFailed { error });
                }
            }
        });
        cx.notify();
    }

    pub(crate) fn reload_likes(&mut self, cx: &mut Context<Self>) {
        let Some(user) = self.account.clone() else {
            return;
        };
        let Some(provider) = self.provider.clone() else {
            return;
        };
        self.liked_loading = true;
        self.liked_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = provider
                .liked_tracks(user.id.0)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::LikesLoaded(result));
        });
        cx.notify();
    }

    pub(crate) fn open_playlist(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(provider) = self.provider.clone() else {
            return;
        };
        self.opened_playlist_id = Some(id);
        self.open_playlist = None;
        self.playlist_request = self.playlist_request.wrapping_add(1);
        let request = self.playlist_request;
        self.playlist_loading = true;
        self.playlist_error = None;
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = provider
                .playlist(id)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::PlaylistLoaded { request, result });
        });
        cx.notify();
    }

    pub(crate) fn close_playlist(&mut self, cx: &mut Context<Self>) {
        self.open_playlist = None;
        self.opened_playlist_id = None;
        self.playlist_loading = false;
        self.playlist_error = None;
        self.playlist_tracks = Arc::new(Vec::new());
        cx.notify();
    }

    pub(crate) fn create_playlist(&mut self, cx: &mut Context<Self>) {
        let title = self
            .new_playlist_input
            .read(cx)
            .content()
            .trim()
            .to_string();
        if title.is_empty() {
            self.playlists_error = Some("Введите название плейлиста".into());
            cx.notify();
            return;
        }
        let Some(provider) = self.provider.clone() else {
            self.playlists_error = Some("Нужно войти в аккаунт".into());
            cx.notify();
            return;
        };
        if self.account.is_none() {
            self.section = Section::Settings;
            self.settings_error = true;
            self.settings_message = Some("Войдите в SoundCloud, чтобы создавать плейлисты".into());
            cx.notify();
            return;
        }
        self.playlists_error = None;
        let sender = self.messages_tx.clone();
        let title_for_task = title.clone();
        self.new_playlist_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.runtime.spawn(async move {
            let result = provider
                .create_playlist(&title_for_task, &[])
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::PlaylistCreated(result));
        });
        cx.notify();
    }

    pub(crate) fn toggle_like(&mut self, track: Track, cx: &mut Context<Self>) {
        let Some(user) = self.account.clone() else {
            self.section = Section::Settings;
            self.settings_error = true;
            self.settings_message = Some("Войдите в SoundCloud, чтобы ставить лайки".into());
            cx.notify();
            return;
        };
        let Some(provider) = self.provider.clone() else {
            return;
        };
        let liked = !self.likes.contains(&track.id);
        if liked {
            self.likes.insert(track.id);
            let mut tracks = Vec::with_capacity(self.liked_tracks.len() + 1);
            tracks.push(track.clone());
            tracks.extend(
                self.liked_tracks
                    .iter()
                    .filter(|item| item.id != track.id)
                    .cloned(),
            );
            self.liked_tracks = Arc::new(tracks);
        } else {
            self.likes.remove(&track.id);
            let tracks: Vec<Track> = self
                .liked_tracks
                .iter()
                .filter(|item| item.id != track.id)
                .cloned()
                .collect();
            self.liked_tracks = Arc::new(tracks);
        }
        let sender = self.messages_tx.clone();
        let track_clone = track.clone();
        self.runtime.spawn(async move {
            let result = provider
                .like_track(user.id.0, track.id.0, liked)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::LikeFinished {
                track: track_clone,
                liked,
                result,
            });
        });
        cx.notify();
    }

    pub(crate) fn open_playlist_picker(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.account.is_none() {
            self.section = Section::Settings;
            self.settings_error = true;
            self.settings_message =
                Some("Войдите в SoundCloud, чтобы добавлять треки в плейлисты".into());
            cx.notify();
            return;
        }
        self.playlist_picker = Some(track);
        cx.notify();
    }

    pub(crate) fn close_playlist_picker(&mut self, cx: &mut Context<Self>) {
        self.playlist_picker = None;
        cx.notify();
    }

    pub(crate) fn add_to_playlist(&mut self, playlist_id: u64, cx: &mut Context<Self>) {
        let Some(track) = self.playlist_picker.clone() else {
            return;
        };
        let Some(provider) = self.provider.clone() else {
            return;
        };
        let sender = self.messages_tx.clone();
        self.banner = None;
        self.runtime.spawn(async move {
            let result = provider
                .add_to_playlist(playlist_id, track.id.0)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::PlaylistUpdated {
                playlist_id,
                result,
            });
        });
        cx.notify();
    }

    fn start_track(&mut self, track: Track) {
        self.player.load(track.clone());
        self.play_request = self.play_request.wrapping_add(1);
        let request = self.play_request;
        let Some(provider) = self.provider.clone() else {
            self.player.fail("Провайдер SoundCloud недоступен");
            return;
        };
        let sender = self.messages_tx.clone();
        self.runtime.spawn(async move {
            let result = provider
                .resolve_audio(track.id.0)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(Message::StreamResolved { request, result });
        });
    }

    pub(crate) fn play_context(
        &mut self,
        tracks: Arc<Vec<Track>>,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.shuffle_seed = next_seed(self.shuffle_seed);
        let seed = self.shuffle_seed;
        self.queue.replace(tracks.as_ref().clone(), index, seed);
        if let Some(track) = self.queue.current().cloned() {
            self.start_track(track);
        }
        cx.notify();
    }

    pub(crate) fn play_queue_position(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(track) = self.queue.jump_to(position).cloned() {
            self.start_track(track);
            cx.notify();
        }
    }

    pub(crate) fn toggle_play(&mut self, cx: &mut Context<Self>) {
        match self.player.status() {
            PlaybackStatus::Playing | PlaybackStatus::Loading => {
                if let Some(audio) = &self.audio {
                    audio.pause();
                }
                self.player.pause();
            }
            PlaybackStatus::Paused => {
                if let Some(audio) = &self.audio {
                    audio.resume();
                }
                self.player.resume();
            }
            PlaybackStatus::Stopped | PlaybackStatus::Error => {
                if let Some(track) = self.queue.current().cloned() {
                    self.start_track(track);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn next_track(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.queue.advance(false).cloned() {
            self.start_track(track);
            cx.notify();
        }
    }

    pub(crate) fn previous_track(&mut self, cx: &mut Context<Self>) {
        if self.player.position_ms() > 3_000 {
            self.seek_to(0, cx);
            return;
        }
        if let Some(track) = self.queue.previous().cloned() {
            self.start_track(track);
            cx.notify();
        }
    }

    pub(crate) fn seek_to(&mut self, position_ms: u64, cx: &mut Context<Self>) {
        let duration = self.player.duration_ms();
        let target = if duration > 0 {
            position_ms.min(duration.saturating_sub(1))
        } else {
            position_ms
        };
        self.player.tick(target);
        if let Some(audio) = &self.audio {
            audio.seek(target);
        }
        cx.notify();
    }

    pub(crate) fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.shuffle_seed = next_seed(self.shuffle_seed);
        let seed = self.shuffle_seed;
        self.queue.set_shuffle(!self.queue.is_shuffled(), seed);
        cx.notify();
    }

    pub(crate) fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        let next = match self.queue.repeat() {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.queue.set_repeat(next);
        cx.notify();
    }

    pub(crate) fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.player.toggle_muted();
        if let Some(audio) = &self.audio {
            audio.set_muted(self.player.muted());
        }
        cx.notify();
    }

    pub(crate) fn change_volume(&mut self, delta: f32, cx: &mut Context<Self>) {
        let volume = (self.player.volume() + delta).clamp(0.0, 1.0);
        self.player.set_volume(volume);
        self.settings.volume = volume;
        if let Some(audio) = &self.audio {
            audio.set_volume(volume);
        }
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        cx.notify();
    }

    pub(crate) fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.banner = None;
        if section == Section::Playlists {
            self.open_playlist = None;
            self.opened_playlist_id = None;
            self.playlist_loading = false;
            self.playlist_error = None;
        }
        if section == Section::Settings {
            self.settings_message = None;
            self.settings_error = false;
        }
        cx.notify();
    }

    pub(crate) fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        if self.themes.is_empty() {
            return;
        }
        let index = self
            .themes
            .iter()
            .position(|theme| theme.id == self.theme.id)
            .map_or(0, |index| (index + 1) % self.themes.len());
        self.apply_theme(index, cx);
    }

    pub(crate) fn apply_theme(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.get(index).cloned() else {
            return;
        };
        self.theme = theme;
        self.settings.theme_id = self.theme.id.clone();
        self.save_settings();
        self.apply_input_colors(cx);
        cx.notify();
    }

    fn apply_input_colors(&mut self, cx: &mut Context<Self>) {
        let placeholder = rgb(self.theme.colors.text_muted.packed());
        let cursor = rgb(self.theme.colors.accent_solid.packed());
        let selection = rgb(self.theme.colors.accent_subtle.packed());
        for input in [
            &self.search_input,
            &self.token_input,
            &self.client_id_input,
            &self.new_playlist_input,
        ] {
            input.update(cx, |input, cx| {
                input.set_colors(placeholder, cursor, selection, cx);
            });
        }
    }

    pub(crate) fn reload_themes(&mut self, cx: &mut Context<Self>) {
        let mut themes = builtin_themes();
        let custom = settings::load_custom_themes(&self.paths.themes_dir);
        let custom_count = custom.len();
        themes.extend(custom);
        let current_id = self.theme.id.clone();
        let index = themes
            .iter()
            .position(|theme| theme.id == current_id)
            .unwrap_or(0);
        self.themes = themes;
        self.theme = self.themes[index].clone();
        self.apply_input_colors(cx);
        self.settings_error = false;
        self.settings_message = Some(format!(
            "Тем загружено: {}. Пользовательских: {custom_count}",
            self.themes.len()
        ));
        cx.notify();
    }

    pub(crate) fn export_theme(&mut self, cx: &mut Context<Self>) {
        match settings::export_theme(&self.paths.themes_dir, &self.theme) {
            Ok(path) => {
                self.settings_error = false;
                self.settings_message = Some(format!("Тема сохранена: {}", path.display()));
            }
            Err(error) => {
                self.settings_error = true;
                self.settings_message = Some(error);
            }
        }
        cx.notify();
    }

    pub(crate) fn open_themes_folder(&mut self, cx: &mut Context<Self>) {
        let result = std::fs::create_dir_all(&self.paths.themes_dir)
            .map_err(|error| format!("Не удалось создать папку тем: {error}"))
            .and_then(|_| {
                std::process::Command::new("explorer")
                    .arg(&self.paths.themes_dir)
                    .spawn()
                    .map(|_| ())
                    .map_err(|error| format!("Не удалось открыть папку тем: {error}"))
            });
        match result {
            Ok(()) => {
                self.settings_error = false;
                self.settings_message =
                    Some("Добавьте .toml или .json в папку тем и нажмите «Обновить темы».".into());
            }
            Err(error) => {
                self.settings_error = true;
                self.settings_message = Some(error);
            }
        }
        cx.notify();
    }

    fn save_settings(&mut self) {
        if let Err(error) = settings::save_settings(&self.paths.settings_file, &self.settings) {
            self.banner = Some(error);
        }
    }

    pub(crate) fn clear_banner(&mut self, cx: &mut Context<Self>) {
        self.banner = None;
        cx.notify();
    }
}

async fn load_account(provider: &SoundCloud) -> Result<AccountData, String> {
    let user = provider.me().await.map_err(|error| error.to_string())?;
    let user_id = user.id.0;
    let likes = provider
        .liked_tracks(user_id)
        .await
        .map_err(|error| error.to_string())?;
    let playlists = provider
        .own_playlists(user_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok((user, likes, playlists))
}

fn unix_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x51a7_9c3d, |duration| duration.as_nanos() as u64)
}

fn next_seed(seed: u64) -> u64 {
    seed.wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}
