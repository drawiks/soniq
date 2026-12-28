use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::thread;
use std::time::Duration;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::engine::LoaderMessage;
use crate::resample::LinearResampler;

pub(crate) fn send_message(
    sender: &SyncSender<LoaderMessage>,
    mut message: LoaderMessage,
    cancel: &AtomicBool,
) -> Result<(), ()> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(());
        }
        match sender.try_send(message) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Full(returned)) => {
                message = returned;
                thread::sleep(Duration::from_millis(5));
            }
            Err(TrySendError::Disconnected(_)) => return Err(()),
        }
    }
}

pub(crate) fn decode_media(
    job: u64,
    bytes: Arc<[u8]>,
    start_ms: u64,
    target_rate: u32,
    sender: &SyncSender<LoaderMessage>,
    cancel: &AtomicBool,
) {
    match decode_inner(job, bytes, start_ms, target_rate, sender, cancel) {
        Ok(_) => {
            let _ = send_message(sender, LoaderMessage::Finished { job }, cancel);
        }
        Err(error) => {
            if !cancel.load(Ordering::Relaxed) {
                let _ = send_message(sender, LoaderMessage::Failed { job, error }, cancel);
            }
        }
    }
}

fn decode_inner(
    job: u64,
    bytes: Arc<[u8]>,
    start_ms: u64,
    target_rate: u32,
    sender: &SyncSender<LoaderMessage>,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| format!("could not detect the audio format: {error}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "the stream has no audio track".to_string())?;
    let track_id = track.id;
    let codec = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| "the audio track has no decoder parameters".to_string())?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec, &AudioDecoderOptions::default())
        .map_err(|error| format!("could not create an audio decoder: {error}"))?;
    let mut resampler = LinearResampler::new(44_100, target_rate);
    let mut discard = (start_ms as u128 * target_rate as u128 / 1000) as u64;
    let mut decoded_buffers = 0u64;
    let mut frames_sent = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::IoError(_)) => break,
            Err(error) => return Err(format!("could not read audio packet: {error}")),
        };
        if packet.track_id != track_id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => continue,
            Err(error) => return Err(format!("audio decoding failed: {error}")),
        };
        let spec = audio.spec();
        if decoded_buffers == 0 {
            resampler = LinearResampler::new(spec.rate(), target_rate);
        }
        let channels = spec.channels().count().max(1);
        let mut interleaved = vec![f32::default(); audio.samples_interleaved()];
        audio.copy_to_slice_interleaved(&mut interleaved);
        let stereo = to_stereo(&interleaved, channels);
        let mut resampled = resampler.process(&stereo);
        let output_frames = (resampled.len() / 2) as u64;
        if discard > 0 {
            let skip = discard.min(output_frames) as usize;
            resampled.drain(..skip * 2);
            discard -= skip as u64;
        }
        decoded_buffers += 1;
        if resampled.is_empty() {
            continue;
        }
        frames_sent += (resampled.len() / 2) as u64;
        send_message(
            sender,
            LoaderMessage::Chunk {
                job,
                pcm: resampled,
            },
            cancel,
        )
        .map_err(|_| "cancelled".to_string())?;
    }
    if decoded_buffers == 0 {
        return Err("no audio could be decoded from this stream".into());
    }
    if frames_sent == 0 {
        return Err("seek position is outside the decoded audio".into());
    }
    Ok(frames_sent)
}

fn to_stereo(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let frames = interleaved.len() / channels;
    match channels {
        1 => {
            let mut output = Vec::with_capacity(frames * 2);
            for &sample in interleaved.iter().take(frames) {
                output.extend_from_slice(&[sample, sample]);
            }
            output
        }
        2 => interleaved[..frames * 2].to_vec(),
        _ => {
            let mut output = Vec::with_capacity(frames * 2);
            for frame in interleaved.chunks_exact(channels).take(frames) {
                output.push(frame[0]);
                output.push(frame[1]);
            }
            output
        }
    }
}
