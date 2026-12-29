use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, ElementId, FontWeight, MouseButton, MouseDownEvent, ObjectFit, Rgba,
    SharedString, StatefulInteractiveElement, StyledImage, Window, canvas, div, fill, img, point,
    prelude::*, px, rgb, rgba, size, uniform_list,
};
use soniq_core::{Access, PlaybackStatus, PlaylistSummary, Repeat, Track, UserSummary};
use soniq_theme::{Palette, Rgb};

use crate::app::{SearchTab, Section, SoniqApp};

const BG_OVERLAY: u32 = 0x99000000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

fn color(value: Rgb) -> Rgba {
    rgb(value.packed())
}

fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    colors: &Palette,
    kind: ButtonKind,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    let (background, foreground, hover) = match kind {
        ButtonKind::Primary => (colors.accent_solid, colors.accent_on, colors.accent_hover),
        ButtonKind::Secondary => (colors.raised, colors.text_primary, colors.hover),
        ButtonKind::Ghost => (colors.canvas, colors.text_secondary, colors.hover),
    };
    let (background, foreground, hover) =
        (background.packed(), foreground.packed(), hover.packed());
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(15.0))
        .rounded(px(10.0))
        .bg(rgb(background))
        .text_color(rgb(foreground))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn icon_button(
    id: impl Into<ElementId>,
    glyph: impl Into<SharedString>,
    active: bool,
    colors: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let glyph: SharedString = glyph.into();
    let foreground = if active {
        colors.accent_fg
    } else {
        colors.text_secondary
    };
    let foreground = foreground.packed();
    let hover = colors.hover.packed();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(34.0))
        .rounded(px(10.0))
        .text_color(rgb(foreground))
        .text_size(px(16.0))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .on_click(on_click)
        .child(glyph)
        .into_any_element()
}

fn artwork(url: Option<&str>, dimension: f32, colors: &Palette) -> AnyElement {
    let radius = if dimension >= 100.0 { 16.0 } else { 8.0 };
    let base = div()
        .size(px(dimension))
        .flex_none()
        .rounded(px(radius))
        .overflow_hidden()
        .bg(color(colors.hover))
        .flex()
        .items_center()
        .justify_center()
        .text_color(color(colors.text_muted))
        .text_size(px(dimension * 0.3));
    if let Some(url) = url {
        base.child(
            img(SharedString::from(url.to_owned()))
                .size_full()
                .object_fit(ObjectFit::Cover),
        )
        .into_any_element()
    } else {
        base.child("♪").into_any_element()
    }
}

fn format_time(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn seek_bar(
    position_ms: u64,
    duration_ms: u64,
    colors: &Palette,
    cx: &mut gpui::Context<SoniqApp>,
) -> AnyElement {
    let progress = if duration_ms == 0 {
        0.0
    } else {
        (position_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    };
    let track = color(colors.border_subtle);
    let accent = color(colors.accent_solid);
    let thumb = color(colors.text_primary);
    let entity = cx.entity();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let height = px(4.0);
            let y = bounds.top() + (bounds.size.height - height) * 0.5;
            let track_bounds =
                gpui::Bounds::new(point(bounds.left(), y), size(bounds.size.width, height));
            window.paint_quad(fill(track_bounds, track).corner_radii(px(2.0)));
            if progress > 0.0 {
                let filled = gpui::Bounds::new(
                    point(bounds.left(), y),
                    size(bounds.size.width * progress, height),
                );
                window.paint_quad(fill(filled, accent).corner_radii(px(2.0)));
            }
            let thumb_size = px(12.0);
            let thumb_x = bounds.left() + bounds.size.width * progress - thumb_size * 0.5;
            let thumb_y = bounds.top() + (bounds.size.height - thumb_size) * 0.5;
            window.paint_quad(
                fill(
                    gpui::Bounds::new(point(thumb_x, thumb_y), size(thumb_size, thumb_size)),
                    thumb,
                )
                .corner_radii(px(6.0)),
            );
            if duration_ms > 0 {
                window.on_mouse_event(move |event: &MouseDownEvent, _, _, cx| {
                    if event.button != MouseButton::Left || !bounds.contains(&event.position) {
                        return;
                    }
                    let fraction = ((event.position.x - bounds.left()) / bounds.size.width)
                        .clamp(0.0, 1.0) as f64;
                    let position = (duration_ms as f64 * fraction) as u64;
                    entity.update(cx, |this, cx| this.seek_to(position, cx));
                });
            }
        },
    )
    .size_full()
    .into_any_element()
}

fn input_shell(colors: &Palette) -> gpui::Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .gap(px(8.0))
        .h(px(46.0))
        .px(px(14.0))
        .rounded(px(12.0))
        .bg(color(colors.raised))
        .border_1()
        .border_color(color(colors.border_control))
        .text_color(color(colors.text_primary))
}

impl SoniqApp {
    fn sidebar(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let mut navigation = div().flex().flex_col().gap(px(4.0));
        let entries = [
            ("nav-home", Section::Home, "◆", "Обзор"),
            ("nav-search", Section::Search, "⌕", "Поиск"),
            ("nav-liked", Section::Liked, "♥", "Мне нравится"),
            ("nav-playlists", Section::Playlists, "≡", "Плейлисты"),
        ];
        for (id, section, glyph, label) in entries {
            let active = self.section == section;
            let (background, foreground) = if active {
                (colors.accent_subtle.packed(), colors.accent_fg.packed())
            } else {
                (colors.sunken.packed(), colors.text_secondary.packed())
            };
            let hover = colors.hover.packed();
            navigation = navigation.child(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .h(px(42.0))
                    .px(px(12.0))
                    .rounded(px(10.0))
                    .bg(rgb(background))
                    .text_color(rgb(foreground))
                    .text_size(px(14.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_section(section, cx)))
                    .child(div().w(px(18.0)).text_size(px(15.0)).child(glyph))
                    .child(label),
            );
        }
        let account_text = match &self.account {
            Some(user) => format!("@{}", user.username),
            None => "Гостевой режим".into(),
        };
        let account_caption = if self.account_loading {
            "Проверяем аккаунт…".to_string()
        } else if self.account.is_some() {
            "SoundCloud подключён".to_string()
        } else {
            "Войдите, чтобы ставить лайки".to_string()
        };
        div()
            .w(px(228.0))
            .flex_none()
            .h_full()
            .bg(color(colors.sunken))
            .border_r_1()
            .border_color(color(colors.border_subtle))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(6.0))
                    .pb(px(18.0))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(3.0))
                            .h(px(28.0))
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(12.0))
                                    .rounded(px(2.0))
                                    .bg(color(colors.accent_solid)),
                            )
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(22.0))
                                    .rounded(px(2.0))
                                    .bg(color(colors.accent_solid)),
                            )
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(28.0))
                                    .rounded(px(2.0))
                                    .bg(color(colors.accent_solid)),
                            )
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(16.0))
                                    .rounded(px(2.0))
                                    .bg(color(colors.accent_solid)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(24.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color(colors.text_primary))
                                    .child("soniq"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(color(colors.text_muted))
                                    .child("NATIVE SOUNDCLOUD"),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(8.0))
                    .pb(px(6.0))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(colors.text_muted))
                    .child("НАВИГАЦИЯ"),
            )
            .child(navigation)
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(color(colors.raised))
                    .border_1()
                    .border_color(color(colors.border_subtle))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(colors.text_primary))
                            .truncate()
                            .child(account_text),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(color(colors.text_muted))
                            .child(account_caption),
                    ),
            )
            .child(button(
                "nav-settings",
                "Настройки",
                colors,
                if self.section == Section::Settings {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Ghost
                },
                cx.listener(|this, _, _, cx| this.select_section(Section::Settings, cx)),
            ))
            .into_any_element()
    }

    fn topbar(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let (title, subtitle) = match self.section {
            Section::Home => ("Обзор", "Тренды SoundCloud"),
            Section::Search => ("Поиск", "Треки, плейлисты и люди"),
            Section::Liked => ("Мне нравится", "Треки, отмеченные вашим сердцем"),
            Section::Playlists => ("Плейлисты", "Ваша коллекция в SoundCloud"),
            Section::Settings => ("Настройки", "Темы, аккаунт и внешний вид"),
        };
        div()
            .h(px(74.0))
            .flex_none()
            .px(px(28.0))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(color(colors.border_subtle))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(colors.text_primary))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(color(colors.text_muted))
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(34.0))
                            .px(px(12.0))
                            .rounded(px(10.0))
                            .bg(color(colors.raised))
                            .border_1()
                            .border_color(color(colors.border_subtle))
                            .child(
                                div()
                                    .size(px(9.0))
                                    .rounded(px(5.0))
                                    .bg(color(colors.accent_solid)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(color(colors.text_secondary))
                                    .child(self.theme.name.clone()),
                            ),
                    )
                    .child(button(
                        "theme-cycle",
                        "Сменить тему",
                        colors,
                        ButtonKind::Secondary,
                        cx.listener(|this, _, _, cx| this.cycle_theme(cx)),
                    ))
                    .child(icon_button(
                        "top-settings",
                        "⚙",
                        self.section == Section::Settings,
                        colors,
                        cx.listener(|this, _, _, cx| this.select_section(Section::Settings, cx)),
                    )),
            )
            .into_any_element()
    }

    fn player_bar(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let track = self.player.track().cloned();
        let status = self.player.status();
        let (title, artist, artwork_url) = match &track {
            Some(track) => (
                track.title.to_string(),
                track.artist.to_string(),
                track.artwork_url.as_deref(),
            ),
            None => (
                "Ничего не играет".to_string(),
                "Выберите трек из подборки или поиска".to_string(),
                None,
            ),
        };
        let status_line = if let Some(error) = self.player.error() {
            error.to_string()
        } else {
            match status {
                PlaybackStatus::Loading => format!("Буферизация · {artist}"),
                PlaybackStatus::Error => format!("Ошибка воспроизведения · {artist}"),
                _ => format!("{artist} · SoundCloud"),
            }
        };
        let status_color = if status == PlaybackStatus::Error {
            color(colors.danger_fg)
        } else {
            color(colors.text_muted)
        };
        let play_glyph = match status {
            PlaybackStatus::Playing => "⏸",
            PlaybackStatus::Loading => "…",
            _ => "▶",
        };
        let repeat_active = self.queue.repeat() != Repeat::Off;
        let repeat_glyph = match self.queue.repeat() {
            Repeat::Off => "↻",
            Repeat::All => "↻",
            Repeat::One => "↻ 1",
        };
        let volume = (self.player.volume() * 100.0).round() as i32;
        let mute_label = if self.player.muted() {
            "Muted"
        } else {
            "Звук"
        };
        div()
            .h(px(98.0))
            .flex_none()
            .bg(color(colors.raised))
            .border_t_1()
            .border_color(color(colors.border_subtle))
            .px(px(24.0))
            .flex()
            .items_center()
            .gap(px(22.0))
            .child(
                div()
                    .w(px(264.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(artwork(artwork_url, 58.0, colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .min_w(px(0.0))
                            .flex_1()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color(colors.text_primary))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(status_color)
                                    .child(status_line),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(icon_button(
                                "player-shuffle",
                                "⇄",
                                self.queue.is_shuffled(),
                                colors,
                                cx.listener(|this, _, _, cx| this.toggle_shuffle(cx)),
                            ))
                            .child(icon_button(
                                "player-prev",
                                "⏮",
                                false,
                                colors,
                                cx.listener(|this, _, _, cx| this.previous_track(cx)),
                            ))
                            .child(
                                div()
                                    .id("player-toggle")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(44.0))
                                    .rounded(px(22.0))
                                    .bg(color(colors.accent_solid))
                                    .text_color(color(colors.accent_on))
                                    .text_size(px(17.0))
                                    .cursor_pointer()
                                    .hover(|style| style.opacity(0.86))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)))
                                    .child(play_glyph),
                            )
                            .child(icon_button(
                                "player-next",
                                "⏭",
                                false,
                                colors,
                                cx.listener(|this, _, _, cx| this.next_track(cx)),
                            ))
                            .child(icon_button(
                                "player-repeat",
                                repeat_glyph,
                                repeat_active,
                                colors,
                                cx.listener(|this, _, _, cx| this.cycle_repeat(cx)),
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(580.0))
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_size(px(11.0))
                                    .text_color(color(colors.text_muted))
                                    .child(format_time(self.player.position_ms())),
                            )
                            .child(div().flex_1().h(px(18.0)).child(seek_bar(
                                self.player.position_ms(),
                                self.player.duration_ms(),
                                colors,
                                cx,
                            )))
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_size(px(11.0))
                                    .text_color(color(colors.text_muted))
                                    .child(format_time(self.player.duration_ms())),
                            ),
                    ),
            )
            .child(
                div()
                    .w(px(250.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.0))
                    .child(button(
                        "player-volume-down",
                        "−",
                        colors,
                        ButtonKind::Ghost,
                        cx.listener(|this, _, _, cx| this.change_volume(-0.1, cx)),
                    ))
                    .child(
                        div()
                            .w(px(42.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.5))
                            .text_color(color(colors.text_secondary))
                            .child(format!("{volume}%")),
                    )
                    .child(button(
                        "player-volume-up",
                        "+",
                        colors,
                        ButtonKind::Ghost,
                        cx.listener(|this, _, _, cx| this.change_volume(0.1, cx)),
                    ))
                    .child(button(
                        "player-mute",
                        mute_label,
                        colors,
                        ButtonKind::Ghost,
                        cx.listener(|this, _, _, cx| this.toggle_mute(cx)),
                    ))
                    .child(icon_button(
                        "player-queue",
                        "☰",
                        self.queue_open,
                        colors,
                        cx.listener(|this, _, _, cx| this.toggle_queue(cx)),
                    )),
            )
            .into_any_element()
    }
}

impl Render for SoniqApp {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let colors = self.theme.colors.clone();
        let content = match self.section {
            Section::Home => self.home_view(&colors, cx),
            Section::Search => self.search_view(&colors, cx),
            Section::Liked => self.liked_view(&colors, cx),
            Section::Playlists => self.playlists_view(&colors, cx),
            Section::Settings => self.settings_view(&colors, cx),
        };
        let mut body = div()
            .flex()
            .flex_1()
            .min_h(px(0.0))
            .child(self.sidebar(&colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(self.topbar(&colors, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            );
        if self.queue_open {
            body = body.child(self.queue_panel(&colors, cx));
        }
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(color(colors.canvas))
            .text_color(color(colors.text_primary))
            .font_family("Segoe UI")
            .child(body)
            .child(self.player_bar(&colors, cx))
            .children(
                self.playlist_picker
                    .as_ref()
                    .map(|_| self.picker_overlay(&colors, cx)),
            )
            .children(
                self.banner
                    .as_ref()
                    .map(|text| self.toast(text, &colors, cx)),
            )
    }
}

impl SoniqApp {
    fn home_view(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let mut column = div().size_full().flex().flex_col().child(
            div()
                .flex_none()
                .px(px(28.0))
                .pt(px(24.0))
                .pb(px(14.0))
                .flex()
                .items_end()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(27.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Сейчас в тренде"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(color(colors.text_muted))
                                .child("Популярное на SoundCloud прямо сейчас"),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(color(colors.accent_fg))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(8.0))
                        .bg(color(colors.accent_subtle))
                        .child("private-v2"),
                ),
        );
        if self.home_loading && self.home_tracks.is_empty() {
            column = column.child(status_state("Загружаем подборку…", colors, None));
        } else if let Some(error) = &self.home_error {
            column = column.child(status_state(
                &format!("Не удалось загрузить подборку: {error}"),
                colors,
                Some(button(
                    "home-retry",
                    "Повторить",
                    colors,
                    ButtonKind::Primary,
                    cx.listener(|this, _, _, cx| this.retry_home(cx)),
                )),
            ));
        } else if self.home_tracks.is_empty() {
            column = column.child(status_state("В подборке пока нет треков.", colors, None));
        } else {
            column = column.child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .px(px(14.0))
                    .pb(px(12.0))
                    .child(self.tracks_list(self.home_tracks.clone(), "home-tracks", colors, cx)),
            );
        }
        column.into_any_element()
    }

    fn search_view(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let has_query = !self.search_text.trim().is_empty();
        let shell = input_shell(colors)
            .child(
                div()
                    .text_size(px(18.0))
                    .text_color(color(colors.text_muted))
                    .child("⌕"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(self.search_input.clone()),
            );
        let shell = if has_query {
            shell.child(
                div()
                    .id("search-clear")
                    .cursor_pointer()
                    .text_color(color(colors.text_muted))
                    .hover(|style| style.text_color(color(colors.text_primary)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.search_input
                            .update(cx, |input, cx| input.set_text("", cx));
                        this.search_changed(cx);
                    }))
                    .child("×"),
            )
        } else {
            shell
        };
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(self.search_tab_button(
                "search-tab-tracks",
                &format!("Треки · {}", self.search_results.tracks.len()),
                SearchTab::Tracks,
                colors,
                cx,
            ))
            .child(self.search_tab_button(
                "search-tab-playlists",
                &format!("Плейлисты · {}", self.search_results.playlists.len()),
                SearchTab::Playlists,
                colors,
                cx,
            ))
            .child(self.search_tab_button(
                "search-tab-people",
                &format!("Люди · {}", self.search_results.users.len()),
                SearchTab::People,
                colors,
                cx,
            ));
        let mut column = div().size_full().flex().flex_col().child(
            div()
                .flex_none()
                .px(px(28.0))
                .pt(px(22.0))
                .pb(px(12.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(shell)
                .child(tabs),
        );
        if !has_query {
            column = column.child(status_state(
                "Найдите трек, исполнителя или плейлист. Поиск идёт по каталогу SoundCloud.",
                colors,
                None,
            ));
        } else if self.search_pending || self.search_loading {
            column = column.child(status_state("Ищем в SoundCloud…", colors, None));
        } else if let Some(error) = &self.search_error {
            column = column.child(status_state(
                &format!("Поиск не удался: {error}"),
                colors,
                None,
            ));
        } else if self.search_results.is_empty() {
            column = column.child(status_state(
                "Ничего не найдено. Попробуйте другой запрос.",
                colors,
                None,
            ));
        } else {
            match self.search_tab {
                SearchTab::Tracks if self.search_results.tracks.is_empty() => {
                    column =
                        column.child(status_state("Треков по этому запросу нет.", colors, None));
                }
                SearchTab::Tracks => {
                    column = column.child(div().flex_1().min_h(px(0.0)).px(px(14.0)).child(
                        self.tracks_list(
                            Arc::new(self.search_results.tracks.clone()),
                            "search-tracks",
                            colors,
                            cx,
                        ),
                    ));
                }
                SearchTab::Playlists => {
                    if self.search_results.playlists.is_empty() {
                        column = column.child(status_state(
                            "Плейлистов по этому запросу нет.",
                            colors,
                            None,
                        ));
                    } else {
                        column = column.child(
                            div()
                                .id("search-playlists-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .px(px(22.0))
                                .pb(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .children(
                                    self.search_results
                                        .playlists
                                        .iter()
                                        .map(|playlist| self.playlist_row(playlist, colors, cx)),
                                ),
                        );
                    }
                }
                SearchTab::People => {
                    if self.search_results.users.is_empty() {
                        column =
                            column.child(status_state("Людей по этому запросу нет.", colors, None));
                    } else {
                        column = column.child(
                            div()
                                .id("search-people-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .px(px(22.0))
                                .pb(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .children(
                                    self.search_results
                                        .users
                                        .iter()
                                        .map(|user| self.user_row(user, colors)),
                                ),
                        );
                    }
                }
            }
        }
        column.into_any_element()
    }

    fn search_tab_button(
        &self,
        id: &'static str,
        label: &str,
        tab: SearchTab,
        colors: &Palette,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let active = self.search_tab == tab;
        let (background, foreground) = if active {
            (colors.accent_subtle.packed(), colors.accent_fg.packed())
        } else {
            (colors.canvas.packed(), colors.text_secondary.packed())
        };
        let hover = colors.hover.packed();
        div()
            .id(id)
            .h(px(32.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded(px(8.0))
            .bg(rgb(background))
            .text_color(rgb(foreground))
            .text_size(px(12.5))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.search_tab = tab;
                cx.notify();
            }))
            .child(SharedString::from(label.to_owned()))
            .into_any_element()
    }

    fn tracks_list(
        &self,
        tracks: Arc<Vec<Track>>,
        list_id: &'static str,
        colors: &Palette,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let count = tracks.len();
        let palette = colors.clone();
        let list = uniform_list(
            list_id,
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let mut rows = Vec::with_capacity(range.len());
                for index in range {
                    let Some(track) = tracks.get(index).cloned() else {
                        continue;
                    };
                    rows.push(this.track_row(track, tracks.clone(), index, &palette, cx));
                }
                rows
            }),
        )
        .flex_1()
        .w_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(list)
            .into_any_element()
    }

    fn track_row(
        &self,
        track: Track,
        tracks: Arc<Vec<Track>>,
        index: usize,
        colors: &Palette,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let is_current = self
            .player
            .track()
            .is_some_and(|current| current.id == track.id);
        let is_liked = self.likes.contains(&track.id);
        let background = if is_current {
            colors.accent_subtle.packed()
        } else {
            colors.canvas.packed()
        };
        let hover = colors.hover.packed();
        let title_color = if is_current {
            colors.accent_fg.packed()
        } else {
            colors.text_primary.packed()
        };
        let subtitle = match &track.genre {
            Some(genre) => format!("{} · {}", track.artist, genre),
            None => track.artist.to_string(),
        };
        let preview_note = if track.access == Access::Preview {
            " · фрагмент"
        } else {
            ""
        };
        let subtitle = format!("{subtitle}{preview_note}");
        let like_color = if is_liked {
            colors.like_fg.packed()
        } else {
            colors.text_muted.packed()
        };
        let like_hover = colors.hover.packed();
        let like_track = track.clone();
        let picker_track = track.clone();
        let play_tracks = tracks.clone();
        let play_index = index;
        div()
            .id(("track", index))
            .h(px(64.0))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .rounded(px(10.0))
            .bg(rgb(background))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_context(play_tracks.clone(), play_index, cx)
            }))
            .child(artwork(track.artwork_url.as_deref(), 44.0, colors))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.5))
                            .font_weight(if is_current {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(rgb(title_color))
                            .child(SharedString::from(track.title.to_string())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(color(colors.text_muted))
                            .child(SharedString::from(subtitle)),
                    ),
            )
            .child(
                div()
                    .w(px(46.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_size(px(11.5))
                    .text_color(color(colors.text_muted))
                    .child(format_time(track.duration_ms)),
            )
            .child(
                div()
                    .id(("like", index))
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(17.0))
                    .text_color(rgb(like_color))
                    .hover(move |style| style.bg(rgb(like_hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_like(like_track.clone(), cx);
                    }))
                    .child(if is_liked { "♥" } else { "♡" }),
            )
            .child(
                div()
                    .id(("add-to-playlist", index))
                    .size(px(30.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(18.0))
                    .text_color(color(colors.text_muted))
                    .hover(move |style| {
                        style
                            .bg(rgb(like_hover))
                            .text_color(color(colors.text_primary))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_playlist_picker(picker_track.clone(), cx);
                    }))
                    .child("+"),
            )
            .into_any_element()
    }
}

fn status_state(message: &str, colors: &Palette, action: Option<AnyElement>) -> AnyElement {
    div()
        .flex_1()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.0))
        .px(px(36.0))
        .text_align(gpui::TextAlign::Center)
        .child(
            div()
                .max_w(px(520.0))
                .text_size(px(14.0))
                .line_height(px(21.0))
                .text_color(color(colors.text_secondary))
                .child(SharedString::from(message.to_owned())),
        )
        .children(action)
        .into_any_element()
}

impl SoniqApp {
    fn playlist_row(
        &self,
        playlist: &PlaylistSummary,
        colors: &Palette,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let id = playlist.id;
        let hover = colors.hover.packed();
        let count = playlist
            .track_count
            .map_or_else(|| "Плейлист".to_string(), |count| format!("{count} треков"));
        let meta = match playlist.duration_ms {
            Some(duration) => format!("{} · {}", playlist.owner, format_time(duration)),
            None => format!("{} · {count}", playlist.owner),
        };
        div()
            .id(("playlist", id as usize))
            .h(px(74.0))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .bg(color(colors.canvas))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover)))
            .on_click(cx.listener(move |this, _, _, cx| this.open_playlist(id, cx)))
            .child(artwork(playlist.artwork_url.as_deref(), 54.0, colors))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(playlist.title.to_string())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(color(colors.text_muted))
                            .child(SharedString::from(meta)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(8.0))
                    .bg(color(colors.raised))
                    .text_size(px(11.5))
                    .text_color(color(colors.text_secondary))
                    .child(if playlist.is_album {
                        "Альбом"
                    } else {
                        "Плейлист"
                    }),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .text_color(color(colors.text_muted))
                    .child("›"),
            )
            .into_any_element()
    }

    fn user_row(&self, user: &UserSummary, colors: &Palette) -> AnyElement {
        let meta = match (user.track_count, user.followers_count) {
            (Some(tracks), Some(followers)) => format!("{tracks} треков · {followers} подписчиков"),
            (Some(tracks), None) => format!("{tracks} треков"),
            _ => user
                .full_name
                .as_deref()
                .unwrap_or("Автор на SoundCloud")
                .to_string(),
        };
        div()
            .h(px(70.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .child(artwork(user.avatar_url.as_deref(), 48.0, colors))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(user.username.to_string())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(color(colors.text_muted))
                            .child(SharedString::from(meta)),
                    ),
            )
            .into_any_element()
    }

    fn liked_view(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let mut column = div().size_full().flex().flex_col().child(
            div()
                .flex_none()
                .px(px(28.0))
                .pt(px(24.0))
                .pb(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(26.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Ваши лайки"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(color(colors.text_muted))
                        .child(format!("{} треков", self.liked_tracks.len())),
                ),
        );
        if self.account.is_none() {
            let action = if self.account_loading {
                None
            } else {
                Some(button(
                    "liked-sign-in",
                    "Открыть настройки",
                    colors,
                    ButtonKind::Primary,
                    cx.listener(|this, _, _, cx| this.select_section(Section::Settings, cx)),
                ))
            };
            column = column.child(status_state(
                if self.account_loading {
                    "Проверяем аккаунт…"
                } else {
                    "Войдите в SoundCloud, чтобы видеть любимые треки и ставить лайки."
                },
                colors,
                action,
            ));
        } else if let Some(error) = &self.liked_error {
            column = column.child(status_state(
                &format!("Не удалось загрузить лайки: {error}"),
                colors,
                Some(button(
                    "likes-retry",
                    "Повторить",
                    colors,
                    ButtonKind::Primary,
                    cx.listener(|this, _, _, cx| this.reload_likes(cx)),
                )),
            ));
        } else if self.liked_loading && self.liked_tracks.is_empty() {
            column = column.child(status_state("Загружаем любимые треки…", colors, None));
        } else if self.liked_tracks.is_empty() {
            column = column.child(status_state(
                "Пока нет лайков. Нажмите ♡ на треке, чтобы добавить его сюда.",
                colors,
                None,
            ));
        } else {
            column = column.child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .px(px(14.0))
                    .child(self.tracks_list(self.liked_tracks.clone(), "liked-tracks", colors, cx)),
            );
        }
        column.into_any_element()
    }

    fn playlists_view(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        if let Some(playlist) = &self.open_playlist {
            return self.playlist_detail_view(playlist, colors, cx);
        }
        if self.opened_playlist_id.is_some() {
            let action = button(
                "playlist-back-loading",
                "Назад",
                colors,
                ButtonKind::Secondary,
                cx.listener(|this, _, _, cx| this.close_playlist(cx)),
            );
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(status_state(
                    self.playlist_error
                        .as_deref()
                        .unwrap_or("Загружаем плейлист…"),
                    colors,
                    Some(action),
                ))
                .into_any_element();
        }
        let mut column = div().size_full().flex().flex_col().child(
            div()
                .flex_none()
                .px(px(28.0))
                .pt(px(24.0))
                .pb(px(14.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(26.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Ваши плейлисты"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(color(colors.text_muted))
                                .child(format!("{} в аккаунте", self.own_playlists.len())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            input_shell(colors).child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(self.new_playlist_input.clone()),
                            ),
                        )
                        .child(button(
                            "playlist-create",
                            "Создать",
                            colors,
                            ButtonKind::Primary,
                            cx.listener(|this, _, _, cx| this.create_playlist(cx)),
                        )),
                ),
        );
        if self.account.is_none() {
            let action = if self.account_loading {
                None
            } else {
                Some(button(
                    "playlists-sign-in",
                    "Открыть настройки",
                    colors,
                    ButtonKind::Primary,
                    cx.listener(|this, _, _, cx| this.select_section(Section::Settings, cx)),
                ))
            };
            column = column.child(status_state(
                "Войдите в SoundCloud, чтобы видеть свои плейлисты, создавать их и добавлять треки.",
                colors,
                action,
            ));
        } else if let Some(error) = &self.playlists_error {
            column = column.child(status_state(
                &format!("Не удалось загрузить плейлисты: {error}"),
                colors,
                Some(button(
                    "playlists-retry",
                    "Повторить",
                    colors,
                    ButtonKind::Primary,
                    cx.listener(|this, _, _, cx| this.reload_playlists(cx)),
                )),
            ));
        } else if self.playlists_loading && self.own_playlists.is_empty() {
            column = column.child(status_state("Загружаем плейлисты…", colors, None));
        } else if self.own_playlists.is_empty() {
            column = column.child(status_state(
                "У вас пока нет плейлистов. Создайте первый — он появится в вашем профиле SoundCloud.",
                colors,
                None,
            ));
        } else {
            column = column.child(
                div()
                    .id("library-playlists-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .px(px(22.0))
                    .pb(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(
                        self.own_playlists
                            .iter()
                            .map(|playlist| self.playlist_row(playlist, colors, cx)),
                    ),
            );
        }
        column.into_any_element()
    }

    fn playlist_detail_view(
        &self,
        playlist: &soniq_core::PlaylistDetail,
        colors: &Palette,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let tracks = self.playlist_tracks.clone();
        let has_tracks = !tracks.is_empty();
        let tracks_for_play = tracks.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(28.0))
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .flex()
                    .gap(px(22.0))
                    .child(artwork(
                        playlist.summary.artwork_url.as_deref(),
                        142.0,
                        colors,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.0))
                            .child(button(
                                "playlist-back",
                                "‹ Назад к плейлистам",
                                colors,
                                ButtonKind::Ghost,
                                cx.listener(|this, _, _, cx| this.close_playlist(cx)),
                            ))
                            .child(
                                div()
                                    .text_size(px(26.0))
                                    .font_weight(FontWeight::BOLD)
                                    .truncate()
                                    .max_w(px(620.0))
                                    .child(SharedString::from(playlist.summary.title.to_string())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(color(colors.text_muted))
                                    .child(SharedString::from(format!(
                                        "{} · {} · {}",
                                        playlist.summary.owner,
                                        playlist.summary.track_count.unwrap_or(tracks.len() as u64),
                                        playlist
                                            .summary
                                            .duration_ms
                                            .map_or_else(|| "плейлист".into(), format_time)
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(button(
                                        "playlist-play",
                                        "▶ Слушать",
                                        colors,
                                        ButtonKind::Primary,
                                        cx.listener(move |this, _, _, cx| {
                                            if has_tracks {
                                                this.play_context(tracks_for_play.clone(), 0, cx);
                                            }
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .h(px(36.0))
                                            .px(px(10.0))
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .text_color(color(colors.text_muted))
                                            .child("Источник: SoundCloud"),
                                    ),
                            ),
                    ),
            )
            .child(if tracks.is_empty() {
                status_state(
                    "В этом плейлисте пока нет треков. Добавьте их кнопкой + в списках.",
                    colors,
                    None,
                )
            } else {
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .px(px(14.0))
                    .pb(px(12.0))
                    .child(self.tracks_list(tracks, "playlist-tracks", colors, cx))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn settings_view(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let mut theme_rows = div().flex().flex_col().gap(px(8.0));
        for (index, theme) in self.themes.iter().enumerate() {
            let active = theme.id == self.theme.id;
            let background = if active {
                colors.accent_subtle.packed()
            } else {
                colors.canvas.packed()
            };
            let border = if active {
                colors.accent_solid.packed()
            } else {
                colors.border_subtle.packed()
            };
            let hover = colors.hover.packed();
            let swatches = [
                theme.colors.canvas,
                theme.colors.raised,
                theme.colors.accent_solid,
                theme.colors.like_fg,
            ];
            let appearance = match theme.appearance {
                soniq_theme::Appearance::Light => "светлая",
                soniq_theme::Appearance::Dark => "тёмная",
            };
            let origin = if theme.id.starts_with("user.") {
                "пользовательская"
            } else {
                "встроенная"
            };
            theme_rows = theme_rows.child(
                div()
                    .id(("theme-option", index))
                    .h(px(56.0))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .rounded(px(10.0))
                    .bg(rgb(background))
                    .border_1()
                    .border_color(rgb(border))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| this.apply_theme(index, cx)))
                    .children(swatches.into_iter().map(|swatch| {
                        div()
                            .size(px(20.0))
                            .rounded(px(6.0))
                            .bg(color(swatch))
                            .into_any_element()
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(theme.name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(color(colors.text_muted))
                                    .child(SharedString::from(format!(
                                        "{origin} · {appearance} · {}",
                                        theme.id
                                    ))),
                            ),
                    )
                    .child(if active {
                        div()
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(7.0))
                            .bg(color(colors.accent_solid))
                            .text_color(color(colors.accent_on))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Активна")
                    } else {
                        div()
                            .text_size(px(11.0))
                            .text_color(color(colors.text_muted))
                            .child("Выбрать")
                    }),
            );
        }
        let mut content = div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                div()
                    .text_size(px(26.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Настройки Soniq"),
            )
            .child(
                card(colors)
                    .child(card_title("Тема оформления", "Цвета применяются сразу и сохраняются между запусками.", colors))
                    .child(theme_rows)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(button(
                                "themes-refresh",
                                "Обновить темы",
                                colors,
                                ButtonKind::Secondary,
                                cx.listener(|this, _, _, cx| this.reload_themes(cx)),
                            ))
                            .child(button(
                                "theme-export",
                                "Экспортировать текущую",
                                colors,
                                ButtonKind::Secondary,
                                cx.listener(|this, _, _, cx| this.export_theme(cx)),
                            ))
                            .child(button(
                                "themes-folder",
                                "Открыть папку тем",
                                colors,
                                ButtonKind::Ghost,
                                cx.listener(|this, _, _, cx| this.open_themes_folder(cx)),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .line_height(px(17.0))
                            .text_color(color(colors.text_muted))
                            .child(SharedString::from(format!(
                                "Свои темы: {} — это TOML или JSON с ролями цветов. После добавления файла нажмите «Обновить темы». Папка: {}",
                                self.paths.themes_dir.display(),
                                "user.*"
                            ))),
                    ),
            )
            .child(self.account_card(colors, cx))
            .child(
                card(colors)
                    .child(card_title("О приложении", "soniq 0.1.0 · GPUI + sc-rs-v2", colors))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(19.0))
                            .text_color(color(colors.text_secondary))
                            .child("Экспериментальный open-source клиент SoundCloud для Windows. Неофициальный проект, не связан с SoundCloud. Треки и обложки принадлежат их авторам. Приложение не сохраняет аудио на диск и не поддерживает офлайн-загрузки."),
                    ),
            );
        if let Some(message) = &self.settings_message {
            let message_color = if self.settings_error {
                colors.danger_fg
            } else {
                colors.success_fg
            };
            content = content.child(
                div()
                    .px(px(14.0))
                    .py(px(11.0))
                    .rounded(px(10.0))
                    .bg(color(if self.settings_error {
                        colors.danger_subtle
                    } else {
                        colors.success_subtle
                    }))
                    .text_color(color(message_color))
                    .text_size(px(12.5))
                    .child(SharedString::from(message.clone())),
            );
        }
        if let Some(error) = &self.audio_error {
            content = content.child(
                div()
                    .px(px(14.0))
                    .py(px(11.0))
                    .rounded(px(10.0))
                    .bg(color(colors.warning_subtle))
                    .text_color(color(colors.warning_fg))
                    .text_size(px(12.5))
                    .child(SharedString::from(format!(
                        "Аудиоустройство недоступно: {error}"
                    ))),
            );
        }
        content.into_any_element()
    }

    fn account_card(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let mut body = card(colors).child(card_title(
            "Аккаунт SoundCloud",
            "Экспериментальный вход через сессионный oauth_token. Токен хранится в Windows Credential Manager и не записывается в настройки; без него доступны поиск и прослушивание.",
            colors,
        ));
        if let Some(user) = &self.account {
            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(artwork(user.avatar_url.as_deref(), 46.0, colors))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(SharedString::from(format!("@{}", user.username))),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(color(colors.text_muted))
                                        .child(format!(
                                            "{} лайков · {} плейлистов",
                                            self.liked_tracks.len(),
                                            self.own_playlists.len()
                                        )),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(button(
                            "account-refresh",
                            "Обновить данные",
                            colors,
                            ButtonKind::Secondary,
                            cx.listener(|this, _, _, cx| this.reload_playlists(cx)),
                        ))
                        .child(button(
                            "account-logout",
                            "Выйти",
                            colors,
                            ButtonKind::Ghost,
                            cx.listener(|this, _, _, cx| this.logout(cx)),
                        )),
                );
        } else {
            body = body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(field_label(
                            "client_id — необязательно, по умолчанию используется discovery",
                            colors,
                        ))
                        .child(
                            input_shell(colors).child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(self.client_id_input.clone()),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(field_label(
                            "OAuth token из cookie oauth_token на soundcloud.com",
                            colors,
                        ))
                        .child(
                            input_shell(colors).child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(self.token_input.clone()),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "account-connect",
                            if self.account_loading {
                                "Проверяем…"
                            } else {
                                "Войти"
                            },
                            colors,
                            ButtonKind::Primary,
                            cx.listener(|this, _, window, cx| {
                                if !this.account_loading {
                                    this.connect_account(window, cx);
                                }
                            }),
                        ))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(colors.text_muted))
                                .child("Токен действует до конца браузерной сессии SoundCloud."),
                        ),
                );
        }
        body.into_any_element()
    }

    fn queue_panel(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let current = self.queue.current().cloned();
        let start = self.queue.current_index().map_or(0, |cursor| cursor + 1);
        let upcoming: Vec<(usize, Track)> = self
            .queue
            .upcoming()
            .enumerate()
            .map(|(offset, track)| (start + offset, track.clone()))
            .collect();
        let mut list = div()
            .id("queue-scroll")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.0));
        if current.is_none() && upcoming.is_empty() {
            list = list.child(
                div()
                    .p(px(20.0))
                    .text_size(px(12.5))
                    .text_color(color(colors.text_muted))
                    .child("Очередь пуста. Нажмите на трек в любой подборке."),
            );
        }
        if let Some(track) = current {
            list = list.child(queue_label("Сейчас играет", colors)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .p(px(8.0))
                    .rounded(px(10.0))
                    .bg(color(colors.accent_subtle))
                    .child(artwork(track.artwork_url.as_deref(), 38.0, colors))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color(colors.accent_fg))
                                    .child(SharedString::from(track.title.to_string())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(color(colors.text_muted))
                                    .child(SharedString::from(track.artist.to_string())),
                            ),
                    ),
            );
        }
        if !upcoming.is_empty() {
            list = list.child(queue_label("Далее", colors));
            for (position, track) in upcoming {
                let hover = colors.hover.packed();
                list = list.child(
                    div()
                        .id(("queue-item", position))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(10.0))
                        .p(px(8.0))
                        .rounded(px(10.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_queue_position(position, cx);
                        }))
                        .child(artwork(track.artwork_url.as_deref(), 36.0, colors))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(SharedString::from(track.title.to_string())),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.0))
                                        .text_color(color(colors.text_muted))
                                        .child(SharedString::from(track.artist.to_string())),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(color(colors.text_muted))
                                .child(format_time(track.duration_ms)),
                        ),
                );
            }
        }
        div()
            .w(px(310.0))
            .flex_none()
            .h_full()
            .bg(color(colors.sunken))
            .border_l_1()
            .border_color(color(colors.border_subtle))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(px(58.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(color(colors.border_subtle))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Очередь"),
                    )
                    .child(icon_button(
                        "queue-close",
                        "×",
                        false,
                        colors,
                        cx.listener(|this, _, _, cx| this.toggle_queue(cx)),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .px(px(10.0))
                    .py(px(10.0))
                    .child(list),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(color(colors.border_subtle))
                    .text_size(px(10.5))
                    .text_color(color(colors.text_muted))
                    .child("Без загрузок и офлайн-кэша"),
            )
            .into_any_element()
    }

    fn picker_overlay(&self, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        let track_title = self
            .playlist_picker
            .as_ref()
            .map(|track| format!("{} — {}", track.title, track.artist))
            .unwrap_or_default();
        let mut list = div()
            .id("picker-scroll")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .max_h(px(300.0))
            .overflow_y_scroll();
        if self.own_playlists.is_empty() {
            list = list.child(
                div()
                    .text_size(px(12.5))
                    .text_color(color(colors.text_muted))
                    .child("Плейлистов пока нет. Создайте его в разделе «Плейлисты»."),
            );
        } else {
            for playlist in self.own_playlists.iter() {
                let id = playlist.id;
                let hover = colors.hover.packed();
                list = list.child(
                    div()
                        .id(("picker-playlist", id as usize))
                        .h(px(52.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(10.0))
                        .rounded(px(9.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(hover)))
                        .on_click(cx.listener(move |this, _, _, cx| this.add_to_playlist(id, cx)))
                        .child(artwork(playlist.artwork_url.as_deref(), 36.0, colors))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(SharedString::from(playlist.title.to_string())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(color(colors.text_muted))
                                        .child(SharedString::from(format!(
                                            "{} · {} треков",
                                            playlist.owner,
                                            playlist.track_count.unwrap_or(0)
                                        ))),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(color(colors.accent_fg))
                                .child("Добавить"),
                        ),
                );
            }
        }
        let panel = div()
            .id("playlist-picker-panel")
            .w(px(430.0))
            .max_h(px(470.0))
            .bg(color(colors.raised))
            .border_1()
            .border_color(color(colors.border_subtle))
            .rounded(px(16.0))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Добавить в плейлист"),
                    )
                    .child(icon_button(
                        "picker-close",
                        "×",
                        false,
                        colors,
                        cx.listener(|this, _, _, cx| this.close_playlist_picker(cx)),
                    )),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(color(colors.text_muted))
                    .truncate()
                    .child(SharedString::from(track_title)),
            )
            .child(list);
        div()
            .id("playlist-picker-overlay")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(BG_OVERLAY))
            .on_click(cx.listener(|this, _, _, cx| this.close_playlist_picker(cx)))
            .child(panel)
            .into_any_element()
    }

    fn toast(&self, message: &str, colors: &Palette, cx: &mut gpui::Context<Self>) -> AnyElement {
        div()
            .absolute()
            .top(px(86.0))
            .right(px(24.0))
            .max_w(px(460.0))
            .occlude()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .bg(color(colors.raised))
            .border_1()
            .border_color(color(colors.border_control))
            .text_color(color(colors.text_primary))
            .text_size(px(12.5))
            .child(SharedString::from(message.to_owned()))
            .child(icon_button(
                "toast-close",
                "×",
                false,
                colors,
                cx.listener(|this, _, _, cx| this.clear_banner(cx)),
            ))
            .into_any_element()
    }
}

fn card(colors: &Palette) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .p(px(20.0))
        .rounded(px(14.0))
        .bg(color(colors.raised))
        .border_1()
        .border_color(color(colors.border_subtle))
}

fn card_title(title: &str, subtitle: &str, colors: &Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(title.to_owned())),
        )
        .child(
            div()
                .max_w(px(760.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(color(colors.text_muted))
                .child(SharedString::from(subtitle.to_owned())),
        )
        .into_any_element()
}

fn field_label(label: &str, colors: &Palette) -> AnyElement {
    div()
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(colors.text_secondary))
        .child(SharedString::from(label.to_owned()))
        .into_any_element()
}

fn queue_label(label: &str, colors: &Palette) -> AnyElement {
    div()
        .flex_none()
        .px(px(8.0))
        .pt(px(8.0))
        .pb(px(4.0))
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(colors.text_muted))
        .child(SharedString::from(label.to_owned()))
        .into_any_element()
}
