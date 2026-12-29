use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::decode::{decode_media, send_message};
use crate::loader::fetch_media;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackRequest {
    pub url: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioEvent {
    Playing { position_ms: u64 },
    Paused { position_ms: u64 },
    Progress { position_ms: u64 },
    Finished,
    Failed(String),
}

enum AudioCommand {
    Play(PlaybackRequest),
    Pause,
    Resume,
    Seek(u64),
    Stop,
    SetVolume(f32),
    SetMuted(bool),
}

pub struct AudioEngine {
    commands: Sender<AudioCommand>,
    events: Receiver<AudioEvent>,
}

impl AudioEngine {
    pub fn start() -> Result<Self, String> {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("soniq-audio".into())
            .spawn(move || run_controller(command_rx, event_tx, ready_tx))
            .map_err(|error| format!("could not start audio thread: {error}"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                commands: command_tx,
                events: event_rx,
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err("audio thread stopped during startup".into()),
        }
    }

    pub fn play(&self, request: PlaybackRequest) {
        let _ = self.commands.send(AudioCommand::Play(request));
    }

    pub fn pause(&self) {
        let _ = self.commands.send(AudioCommand::Pause);
    }

    pub fn resume(&self) {
        let _ = self.commands.send(AudioCommand::Resume);
    }

    pub fn seek(&self, position_ms: u64) {
        let _ = self.commands.send(AudioCommand::Seek(position_ms));
    }

    pub fn stop(&self) {
        let _ = self.commands.send(AudioCommand::Stop);
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self
            .commands
            .send(AudioCommand::SetVolume(volume.clamp(0.0, 1.0)));
    }

    pub fn set_muted(&self, muted: bool) {
        let _ = self.commands.send(AudioCommand::SetMuted(muted));
    }

    pub fn drain_events(&self) -> Vec<AudioEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    left: f32,
    right: f32,
    epoch: u64,
}

struct OutputState {
    volume_bits: AtomicU32,
    muted: AtomicBool,
    paused: AtomicBool,
    epoch: AtomicU64,
    played_frames: AtomicU64,
    underruns: AtomicU64,
    sample_rate: u32,
}

impl OutputState {
    fn new(sample_rate: u32, volume: f32) -> Self {
        Self {
            volume_bits: AtomicU32::new(volume.to_bits()),
            muted: AtomicBool::new(false),
            paused: AtomicBool::new(true),
            epoch: AtomicU64::new(0),
            played_frames: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            sample_rate,
        }
    }
}

pub(crate) enum LoaderMessage {
    Prepared { job: u64, media: Arc<[u8]> },
    Chunk { job: u64, pcm: Vec<f32> },
    Finished { job: u64 },
    Failed { job: u64, error: String },
}

fn run_controller(
    commands: Receiver<AudioCommand>,
    events: Sender<AudioEvent>,
    ready: SyncSender<Result<(), String>>,
) {
    let (stream, producer, state) = match start_output() {
        Ok(output) => output,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let mut controller = Controller {
        _stream: stream,
        producer,
        state,
        commands,
        events,
        loader_rx: None,
        cancel: None,
        current_job: 0,
        epoch: 0,
        current_url: String::new(),
        cached_url: None,
        media_cache: None,
        duration_ms: 0,
        origin_ms: 0,
        pending: VecDeque::new(),
        active: false,
        paused: true,
        started: false,
        playing_announced: false,
        decoder_finished: false,
        last_progress: Instant::now(),
        last_emitted_position: None,
    };
    controller.run();
}

struct Controller {
    _stream: Stream,
    producer: Producer<Frame>,
    state: Arc<OutputState>,
    commands: Receiver<AudioCommand>,
    events: Sender<AudioEvent>,
    loader_rx: Option<Receiver<LoaderMessage>>,
    cancel: Option<Arc<AtomicBool>>,
    current_job: u64,
    epoch: u64,
    current_url: String,
    cached_url: Option<String>,
    media_cache: Option<Arc<[u8]>>,
    duration_ms: u64,
    origin_ms: u64,
    pending: VecDeque<f32>,
    active: bool,
    paused: bool,
    started: bool,
    playing_announced: bool,
    decoder_finished: bool,
    last_progress: Instant,
    last_emitted_position: Option<u64>,
}

impl Controller {
    fn run(&mut self) {
        loop {
            let timeout = if self.active {
                Duration::from_millis(5)
            } else {
                Duration::from_millis(100)
            };
            match self.commands.recv_timeout(timeout) {
                Ok(command) => self.handle_command(command),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            self.drain_commands();
            self.drain_loader();
            self.pump_audio();
            self.emit_progress();
            self.finish_if_drained();
        }
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.active = false;
        self.state.paused.store(true, Ordering::Relaxed);
    }

    fn drain_commands(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            self.handle_command(command);
        }
    }

    fn handle_command(&mut self, command: AudioCommand) {
        match command {
            AudioCommand::Play(request) => {
                if self.cached_url.as_deref() != Some(request.url.as_str()) {
                    self.media_cache = None;
                    self.cached_url = None;
                }
                self.current_url = request.url;
                self.duration_ms = request.duration_ms;
                self.start_job(0);
            }
            AudioCommand::Pause => {
                if self.active && !self.paused {
                    self.paused = true;
                    self.state.paused.store(true, Ordering::Relaxed);
                    let position_ms = self.position_ms();
                    let _ = self.events.send(AudioEvent::Paused { position_ms });
                }
            }
            AudioCommand::Resume => {
                if self.active && self.paused {
                    self.paused = false;
                    self.state.paused.store(false, Ordering::Relaxed);
                    self.playing_announced = false;
                }
            }
            AudioCommand::Seek(target_ms) => {
                if !self.active {
                    return;
                }
                let target = if self.duration_ms > 0 {
                    target_ms.min(self.duration_ms.saturating_sub(1))
                } else {
                    target_ms
                };
                self.start_job(target);
            }
            AudioCommand::Stop => {
                if let Some(cancel) = self.cancel.take() {
                    cancel.store(true, Ordering::Relaxed);
                }
                self.active = false;
                self.paused = true;
                self.state.paused.store(true, Ordering::Relaxed);
                self.epoch = self.epoch.wrapping_add(1);
                self.state.epoch.store(self.epoch, Ordering::Relaxed);
                self.state.played_frames.store(0, Ordering::Relaxed);
                self.loader_rx = None;
                self.media_cache = None;
                self.cached_url = None;
                self.pending.clear();
                self.started = false;
                self.playing_announced = false;
                self.decoder_finished = false;
            }
            AudioCommand::SetVolume(volume) => {
                self.state
                    .volume_bits
                    .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            }
            AudioCommand::SetMuted(muted) => {
                self.state.muted.store(muted, Ordering::Relaxed);
            }
        }
    }

    fn start_job(&mut self, start_ms: u64) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.current_job = self.current_job.wrapping_add(1);
        let job = self.current_job;
        self.epoch = self.epoch.wrapping_add(1);
        self.state.epoch.store(self.epoch, Ordering::Relaxed);
        self.state.played_frames.store(0, Ordering::Relaxed);
        self.paused = false;
        self.state.paused.store(false, Ordering::Relaxed);
        self.started = false;
        self.playing_announced = false;
        self.decoder_finished = false;
        self.pending.clear();
        self.active = true;
        self.origin_ms = start_ms;
        self.last_progress = Instant::now();
        self.last_emitted_position = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (sender, receiver) = mpsc::sync_channel(24);
        self.loader_rx = Some(receiver);
        let media = self
            .media_cache
            .clone()
            .filter(|_| self.cached_url.as_deref() == Some(self.current_url.as_str()));
        spawn_loader(
            job,
            self.current_url.clone(),
            media,
            start_ms,
            self.state.sample_rate,
            sender,
            cancel,
        );
    }

    fn drain_loader(&mut self) {
        let messages: Vec<LoaderMessage> = match self.loader_rx.as_ref() {
            Some(receiver) => receiver.try_iter().collect(),
            None => return,
        };
        let job = self.current_job;
        for message in messages {
            match message {
                LoaderMessage::Prepared {
                    job: sender_job,
                    media,
                } if sender_job == job => {
                    self.media_cache = Some(media);
                    self.cached_url = Some(self.current_url.clone());
                }
                LoaderMessage::Chunk {
                    job: sender_job,
                    pcm,
                } if sender_job == job => {
                    if pcm.is_empty() {
                        continue;
                    }
                    self.pending.extend(pcm);
                    self.started = true;
                }
                LoaderMessage::Finished { job: sender_job } if sender_job == job => {
                    self.decoder_finished = true;
                    self.loader_rx = None;
                }
                LoaderMessage::Failed {
                    job: sender_job,
                    error,
                } if sender_job == job => {
                    self.active = false;
                    self.paused = true;
                    self.state.paused.store(true, Ordering::Relaxed);
                    self.loader_rx = None;
                    let _ = self.events.send(AudioEvent::Failed(error));
                }
                _ => {}
            }
        }
    }

    fn pump_audio(&mut self) {
        while self.pending.len() >= 2 {
            let frame = Frame {
                left: self.pending[0],
                right: self.pending[1],
                epoch: self.epoch,
            };
            if self.producer.push(frame).is_err() {
                break;
            }
            self.pending.pop_front();
            self.pending.pop_front();
        }
    }

    fn emit_progress(&mut self) {
        if !self.active || !self.started || self.paused {
            return;
        }
        if !self.playing_announced {
            self.playing_announced = true;
            self.last_progress = Instant::now();
            let position_ms = self.position_ms();
            self.last_emitted_position = Some(position_ms);
            let _ = self.events.send(AudioEvent::Playing { position_ms });
            return;
        }
        if self.last_progress.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.last_progress = Instant::now();
        let position_ms = self.position_ms();
        if self.last_emitted_position != Some(position_ms) {
            self.last_emitted_position = Some(position_ms);
            let _ = self.events.send(AudioEvent::Progress { position_ms });
        }
    }

    fn finish_if_drained(&mut self) {
        if !self.active || !self.decoder_finished || !self.pending.is_empty() {
            return;
        }
        let capacity = self.producer.buffer().capacity();
        if self.producer.slots() != capacity {
            return;
        }
        self.active = false;
        self.paused = true;
        self.state.paused.store(true, Ordering::Relaxed);
        let last_position = if self.duration_ms > 0 {
            self.duration_ms
        } else {
            self.position_ms()
        };
        if self.last_emitted_position != Some(last_position) {
            let _ = self.events.send(AudioEvent::Progress {
                position_ms: last_position,
            });
        }
        let _ = self.events.send(AudioEvent::Finished);
    }

    fn position_ms(&self) -> u64 {
        let frames = self.state.played_frames.load(Ordering::Relaxed);
        let elapsed = (frames as u128 * 1000 / self.state.sample_rate.max(1) as u128) as u64;
        let position = self.origin_ms.saturating_add(elapsed);
        if self.duration_ms > 0 {
            position.min(self.duration_ms)
        } else {
            position
        }
    }
}

fn spawn_loader(
    job: u64,
    url: String,
    media: Option<Arc<[u8]>>,
    start_ms: u64,
    target_rate: u32,
    sender: SyncSender<LoaderMessage>,
    cancel: Arc<AtomicBool>,
) {
    let thread_sender = sender.clone();
    let thread_cancel = cancel.clone();
    let spawned = thread::Builder::new()
        .name(format!("soniq-load-{job}"))
        .spawn(move || {
            let bytes = match media {
                Some(bytes) => Ok(bytes),
                None => match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(fetch_media(&url)),
                    Err(error) => Err(format!("could not start media runtime: {error}")),
                },
            };
            let bytes = match bytes {
                Ok(bytes) => bytes,
                Err(error) => {
                    if !thread_cancel.load(Ordering::Relaxed) {
                        let _ = send_message(
                            &thread_sender,
                            LoaderMessage::Failed {
                                job,
                                error: error.clone(),
                            },
                            &thread_cancel,
                        );
                    }
                    return;
                }
            };
            if thread_cancel.load(Ordering::Relaxed) {
                return;
            }
            if send_message(
                &thread_sender,
                LoaderMessage::Prepared {
                    job,
                    media: bytes.clone(),
                },
                &thread_cancel,
            )
            .is_err()
            {
                return;
            }
            decode_media(
                job,
                bytes,
                start_ms,
                target_rate,
                &thread_sender,
                &thread_cancel,
            );
        });
    if let Err(error) = spawned {
        let _ = send_message(
            &sender,
            LoaderMessage::Failed {
                job,
                error: format!("could not start media loader: {error}"),
            },
            &cancel,
        );
    }
}

fn start_output() -> Result<(Stream, Producer<Frame>, Arc<OutputState>), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no audio output device is available".to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|error| format!("could not query the output device: {error}"))?;
    let sample_format = supported.sample_format();
    let config = supported.config();
    let capacity = (config.sample_rate as usize * 2).next_power_of_two();
    let (producer, consumer) = RingBuffer::<Frame>::new(capacity);
    let state = Arc::new(OutputState::new(config.sample_rate, 0.8));
    let stream = match sample_format {
        SampleFormat::F32 => build_output::<f32>(&device, config, consumer, state.clone())
            .map_err(|error| error.to_string()),
        SampleFormat::F64 => build_output::<f64>(&device, config, consumer, state.clone())
            .map_err(|error| error.to_string()),
        SampleFormat::I16 => build_output::<i16>(&device, config, consumer, state.clone())
            .map_err(|error| error.to_string()),
        SampleFormat::I32 => build_output::<i32>(&device, config, consumer, state.clone())
            .map_err(|error| error.to_string()),
        SampleFormat::U16 => build_output::<u16>(&device, config, consumer, state.clone())
            .map_err(|error| error.to_string()),
        other => Err(format!("unsupported output sample format: {other}")),
    }
    .map_err(|error| format!("could not open the audio output: {error}"))?;
    stream
        .play()
        .map_err(|error| format!("could not start audio output: {error}"))?;
    Ok((stream, producer, state))
}

fn build_output<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut consumer: Consumer<Frame>,
    state: Arc<OutputState>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = config.channels as usize;
    let ramp = 1.0 / (state.sample_rate as f32 * 0.02).max(1.0);
    let initial_volume = f32::from_bits(state.volume_bits.load(Ordering::Relaxed));
    let mut gain = initial_volume.clamp(0.0, 1.0);
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            let target = if state.muted.load(Ordering::Relaxed) {
                0.0
            } else {
                f32::from_bits(state.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
            };
            if state.paused.load(Ordering::Relaxed) {
                for sample in data.iter_mut() {
                    *sample = T::from_sample(0.0);
                }
                return;
            }
            let epoch = state.epoch.load(Ordering::Relaxed);
            for frame in data.chunks_mut(channels) {
                let mut current = None;
                loop {
                    match consumer.pop() {
                        Ok(sample) if sample.epoch != epoch => continue,
                        Ok(sample) => {
                            current = Some(sample);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let (left, right) = match current {
                    Some(sample) => {
                        state.played_frames.fetch_add(1, Ordering::Relaxed);
                        (sample.left, sample.right)
                    }
                    None => {
                        state.underruns.fetch_add(1, Ordering::Relaxed);
                        (0.0, 0.0)
                    }
                };
                if gain < target {
                    gain = (gain + ramp).min(target);
                } else if gain > target {
                    gain = (gain - ramp).max(target);
                }
                for (index, output) in frame.iter_mut().enumerate() {
                    let sample = match index {
                        0 if channels == 1 => (left + right) * 0.5,
                        0 => left,
                        1 => right,
                        _ => 0.0,
                    };
                    *output = T::from_sample((sample * gain).clamp(-1.0, 1.0));
                }
            }
        },
        |_| {},
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_output_state_is_paused_and_silent_until_resumed() {
        let state = OutputState::new(48_000, 0.8);
        assert!(state.paused.load(Ordering::Relaxed));
        assert_eq!(state.underruns.load(Ordering::Relaxed), 0);
        assert_eq!(state.played_frames.load(Ordering::Relaxed), 0);
    }
}
