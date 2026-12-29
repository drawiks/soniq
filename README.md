# soniq

Native, lightweight SoundCloud player for Windows, written in Rust with
[GPUI](https://gpui.rs) and [sc-rs-v2](https://github.com/drawiks/sc-rs-v2).

Soniq is an unofficial open-source project, not affiliated with or endorsed by
SoundCloud.

## Features

- Original native interface with three built-in themes: light «Рассвет», dark
  «Ночная смена» and AMOLED «Чёрный винил».
- Custom colour themes in TOML or JSON, with WCAG contrast checks before a
  theme can be activated. Import and export without restarting the player.
- Trending tracks, tracks / playlists / people search, virtualized track lists,
  playback queue with shuffle and repeat modes, volume and mute controls.
- Likes and playlists backed by your SoundCloud account: view liked tracks,
  list and create playlists, add tracks to a playlist.
- Native audio output through CPAL/WASAPI. SoundCloud AAC-LC HLS streams are
  prefetched in memory, decoded with Symphonia and resampled for the output
  device. Legacy progressive MP3 streams are used as a fallback.
- No embedded analytics, telemetry or advertising. No bundled SoundCloud
  credentials.

## Experimental status

Soniq uses SoundCloud's internal v2 API through `sc-rs-v2`. This API is not
documented or supported by SoundCloud and can change at any time. Keep that in
mind before relying on the player.

Account features use a session `oauth_token` cookie supplied by the user. The
token is stored in Windows Credential Manager and is only kept in memory by
the API client. The token is not refreshed automatically and usually expires
with the browser session. Without an account, search and playback are still
available using a discovered public `client_id` (or your own `client_id` from
the settings screen).

Audio and artwork are never downloaded to disk for offline use. Track streams
are prefetched into a bounded in-memory buffer for responsive playback only.
HLS playlists protected by DRM or unsupported encryption are reported as
unavailable and are not bypassed. Preview-only or region-restricted tracks are
shown as such.

You are responsible for using the application in accordance with SoundCloud's
terms and the rights of content owners.

## Requirements

- Windows 10 or 11 x64, Direct3D 11 capable GPU and an audio output device.
- MSVC Build Tools and Windows SDK (including `fxc.exe` for release shaders).
- Rust 1.101 (`rust-toolchain.toml` pins the toolchain).

## Build

```powershell
cargo build --release
cargo test --workspace
cargo run --release -p soniq --example probe --locked
```

The executable is written to `target\release\soniq.exe`. CI builds it on
`windows-latest` and publishes the executable as an Actions artifact.
The optional `probe` example discovers a public track, resolves its AAC HLS
stream, decodes the whole track in memory and prints frame statistics without
opening the player or touching the disk.

Formatting and lint checks:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Custom themes

Open **Настройки → Тема оформления → Открыть папку тем**. The folder is
`%APPDATA%\soniq\themes`. Add a `.toml` or `.json` theme with an id starting
with `user.` and press **Обновить темы**. A built-in theme can be exported as
a starting point with **Экспортировать текущую**.

The theme schema is version 1. Colours are opaque `#RRGGBB` values:

```toml
schema_version = 1
id = "user.ocean"
name = "Ocean"
author = "you"
appearance = "dark"

[colors]
canvas = "#081018"
raised = "#14212B"
sunken = "#05090D"
hover = "#1E3140"
border_subtle = "#263B4A"
border_control = "#7E9AAC"
text_primary = "#EFF6FA"
text_secondary = "#BED1DD"
text_muted = "#93A9B8"
accent_solid = "#6DD7FF"
accent_hover = "#9BE5FF"
accent_on = "#042433"
accent_fg = "#6DD7FF"
accent_subtle = "#12394C"
focus_ring = "#FFD166"
like_fg = "#FF8FB3"
like_subtle = "#431E30"
success_fg = "#70E2AA"
success_subtle = "#123A2B"
warning_fg = "#FFD166"
warning_subtle = "#41351A"
danger_fg = "#FF9191"
danger_subtle = "#442223"
danger_solid = "#FF9191"
danger_on = "#351013"
```

Font, density and scale are deliberately separate from colour themes. Text
and controls must meet the contrast thresholds shown in the validation error;
the last working theme stays active if a file is invalid.

## Workspace

| Crate | Purpose |
|---|---|
| `crates/core` | Playback queue, shuffle/repeat, player state and shared models |
| `crates/theme` | Semantic colour tokens, built-in themes, parsing and validation |
| `crates/audio` | HLS/fMP4 loader, Symphonia decoding, resampling, CPAL output |
| `crates/soundcloud` | `sc-rs-v2` adapter and mapping to Soniq models |
| `crates/app` | GPUI interface, settings, HTTP image loading and account actions |

The UI talks to the provider through owned models, and audio work runs outside
the GPUI thread. Network requests use one Tokio runtime; PCM passes through a
lock-free ring buffer to the real-time CPAL callback.

## Limitations

- Windows x64 is the supported release target.
- OAuth tokens for the internal API are not refreshed automatically.
- Following/unfollowing users is not available in `sc-rs-v2`.
- Standard HLS AES-128 decryption is not implemented yet; DRM streams are
  never supported.
- The current stream loader buffers the complete compressed track in memory
  before decoding. Very large mixes are limited to 128 MiB per stream.
- The queue and playback position are kept for the current session only.
- No uploads, comments, messages, downloads or offline library.

## License

MIT. See [LICENSE](LICENSE). Third-party components keep their respective
licences.
