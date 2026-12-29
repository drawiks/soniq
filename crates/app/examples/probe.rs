use soniq_audio::probe_stream;
use soniq_core::Access;
use soniq_soundcloud::SoundCloud;

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("live probe failed: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let provider = SoundCloud::discover()
        .await
        .map_err(|error| error.to_string())?;
    let tracks = provider
        .search_tracks("ambient", 10)
        .await
        .map_err(|error| error.to_string())?;
    let mut skipped = Vec::new();
    for track in tracks {
        if !matches!(track.access, Access::Playable | Access::Unknown) {
            continue;
        }
        let audio = match provider.resolve_audio(track.id.0).await {
            Ok(audio) => audio,
            Err(error) => {
                skipped.push(error.to_string());
                continue;
            }
        };
        match probe_stream(&audio.url).await {
            Ok(probe) => {
                println!(
                    "decoded track {} ({}): {} bytes AAC/HLS -> {} frames at 48 kHz, peak {:.3}, quality {}",
                    track.id.0,
                    track.title,
                    probe.compressed_bytes,
                    probe.pcm_frames,
                    probe.peak,
                    audio.quality
                );
                return Ok(());
            }
            Err(error) => skipped.push(error),
        }
    }
    Err(format!(
        "no playable track decoded; first errors: {}",
        skipped.into_iter().take(3).collect::<Vec<_>>().join(" | ")
    ))
}
