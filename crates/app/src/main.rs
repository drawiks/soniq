#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod http;
mod settings;
mod text_input;
mod view;

use std::sync::Arc;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use crate::app::SoniqApp;
use crate::http::GpuiHttpClient;

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("soniq-net")
        .build()
        .expect("failed to create network runtime");
    let http = match GpuiHttpClient::new(runtime.handle().clone()) {
        Ok(client) => Arc::new(client) as Arc<dyn http_client::HttpClient>,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    application()
        .with_http_client(http)
        .run(move |cx: &mut App| {
            text_input::init(cx);
            let paths = settings::AppPaths::discover();
            let loaded = settings::load_settings(&paths.settings_file);
            let token = settings::load_token();
            let bounds = Bounds::centered(None, size(px(1240.0), px(820.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("soniq".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |_window, cx| cx.new(|cx| SoniqApp::new(runtime, loaded, token, cx)),
            )
            .detach();
            cx.activate(true);
        });
}
