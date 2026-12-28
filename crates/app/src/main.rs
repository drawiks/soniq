use gpui::{
    App, AppContext, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};
use gpui_platform::application;

struct Soniq;

impl Render for Soniq {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .items_center()
            .justify_center()
            .bg(rgb(0x0e1418))
            .text_color(rgb(0xf2f6f7))
            .font_family("Segoe UI")
            .child(
                div()
                    .text_size(px(36.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("soniq"),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(rgb(0x9aaebb))
                    .child("Native SoundCloud player"),
            )
    }
}
fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Soniq),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
