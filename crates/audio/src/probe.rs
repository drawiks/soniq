use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::decode::decode_media;
use crate::engine::LoaderMessage;
use crate::loader::fetch_media;

#[derive(Debug, Clone, PartialEq)]
pub struct StreamProbe {
    pub compressed_bytes: usize,
    pub pcm_frames: u64,
    pub peak: f32,
    pub non_silent_samples: u64,
}

pub async fn probe_stream(raw_url: &str) -> Result<StreamProbe, String> {
    let bytes = fetch_media(raw_url).await?;
    let compressed_bytes = bytes.len();
    let (sender, receiver) = mpsc::sync_channel(24);
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let worker = thread::spawn(move || {
        decode_media(1, bytes, 0, 48_000, &sender, &worker_cancel);
    });
    let mut probe = StreamProbe {
        compressed_bytes,
        pcm_frames: 0,
        peak: 0.0,
        non_silent_samples: 0,
    };
    loop {
        match receiver.recv_timeout(Duration::from_secs(45)) {
            Ok(LoaderMessage::Chunk { pcm, .. }) => {
                probe.pcm_frames += (pcm.len() / 2) as u64;
                for sample in pcm {
                    if !sample.is_finite() {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        let _ = worker.join();
                        return Err("decoder produced a non-finite sample".into());
                    }
                    let magnitude = sample.abs();
                    probe.peak = probe.peak.max(magnitude);
                    if magnitude > 0.0001 {
                        probe.non_silent_samples += 1;
                    }
                }
            }
            Ok(LoaderMessage::Finished { .. }) => break,
            Ok(LoaderMessage::Failed { error, .. }) => {
                let _ = worker.join();
                return Err(error);
            }
            Ok(_) => continue,
            Err(error) => {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                let _ = worker.join();
                return Err(format!("decoder stopped responding: {error}"));
            }
        }
    }
    let _ = worker.join();
    if probe.pcm_frames == 0 || probe.non_silent_samples == 0 {
        return Err("decoded stream contains no audible samples".into());
    }
    Ok(probe)
}
