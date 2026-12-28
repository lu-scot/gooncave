use super::sound::Sound;
use crate::viewer::{frame_action, FrameAction};
use makepad_video::{DecodedVideoFrame, VideoFileDecoder, VideoMatrix, VideoRange};
use makepad_widgets::makepad_platform::{
    video_decode::yuv::{YuvColorMatrix, YuvLayout, YuvPlaneData},
    MediaPlaybackSession, PlaybackPrepared,
};
use std::{
    cell::Cell,
    sync::mpsc::{channel, sync_channel, Receiver, Sender},
    time::Instant,
};

enum Event {
    Ready(PlaybackPrepared, Option<Sound>),
    Frame(u64, Option<DecodedVideoFrame>),
    Failed(String),
}

pub(super) struct Session {
    audio: Option<Sound>,
    gain: Cell<f64>,
    muted: Cell<bool>,
    events: Receiver<Event>,
    seek: Option<Sender<(u64, u64)>>,
    generation: u64,
    duration: u64,
    ready: bool,
    playing: bool,
    ended: bool,
    decoder_exhausted: bool,
    seeking: bool,
    start: Cell<Instant>,
    position: Cell<u64>,
    rate: Cell<f64>,
    next: Option<DecodedVideoFrame>,
    frame: Option<YuvPlaneData>,
}

impl Session {
    pub fn open(path: String) -> Self {
        let (send, events) = sync_channel(2);
        let (seek, commands) = channel::<(u64, u64)>();
        std::thread::spawn(move || {
            let decode = || -> Result<(), String> {
                let mut decoder = VideoFileDecoder::open(&path).map_err(|e| e.to_string())?;
                let info = decoder.info();
                let duration = info.duration_100ns.max(0) as u128 / 10000;
                let audio = if info.has_audio {
                    match Sound::prepare(&path) {
                        Ok(sound) => Some(sound),
                        Err(error) => {
                            eprintln!("[developer] {error}");
                            None
                        }
                    }
                } else {
                    None
                };
                if send
                    .send(Event::Ready(
                        PlaybackPrepared::new(
                            info.width,
                            info.height,
                            duration,
                            true,
                            vec![],
                            if audio.is_some() {
                                vec!["Audio".into()]
                            } else {
                                vec![]
                            },
                        ),
                        audio,
                    ))
                    .is_err()
                {
                    return Ok(());
                }
                let mut generation = 0;
                let mut ended = false;
                loop {
                    let command = if ended {
                        match commands.recv() {
                            Ok(c) => Some(c),
                            Err(_) => break,
                        }
                    } else {
                        None
                    };
                    if let Some((id, ms)) = commands.try_iter().last().or(command) {
                        generation = id;
                        decoder
                            .seek(ms.saturating_mul(10000) as i64)
                            .map_err(|e| e.to_string())?;
                    }
                    let frame = decoder.next_frame().map_err(|e| e.to_string())?;
                    ended = frame.is_none();
                    if send.send(Event::Frame(generation, frame)).is_err() {
                        break;
                    }
                }
                Ok(())
            };
            if let Err(e) = decode() {
                let _ = send.send(Event::Failed(e));
            }
        });
        Self {
            audio: None,
            gain: Cell::new(1.),
            muted: Cell::new(false),
            events,
            seek: Some(seek),
            generation: 0,
            duration: 0,
            ready: false,
            playing: true,
            ended: false,
            decoder_exhausted: false,
            seeking: false,
            start: Cell::new(Instant::now()),
            position: Cell::new(0),
            rate: Cell::new(1.),
            next: None,
            frame: None,
        }
    }

    fn clock(&self) -> u64 {
        if self.playing {
            if let Some(ms) = self.audio.as_ref().and_then(Sound::position) {
                self.reset(ms);
                return ms;
            }
        }
        let elapsed = if self.playing && self.ready {
            (self.start.get().elapsed().as_secs_f64() * 1000. * self.rate.get()) as u64
        } else {
            0
        };
        self.position.get().saturating_add(elapsed)
    }
    fn start_audio(&self) {
        if let Some(audio) = &self.audio {
            audio.play(true);
            if self.rate.get() != 1. {
                audio.speed(self.rate.get());
            }
        }
    }
    fn apply_gain(&self) {
        if let Some(audio) = &self.audio {
            audio.gain(if self.muted.get() {
                0.
            } else {
                self.gain.get()
            });
        }
    }
    fn reset(&self, ms: u64) {
        self.position.set(ms);
        self.start.set(Instant::now());
    }
}

impl MediaPlaybackSession for Session {
    fn check_prepared(&mut self) -> Option<Result<PlaybackPrepared, String>> {
        if self.ready {
            return None;
        }
        match self.events.try_recv().ok()? {
            Event::Ready(info, audio) => {
                self.audio = audio;
                self.apply_gain();
                if self.playing {
                    self.start_audio();
                }
                self.duration = info.duration_ms as u64;
                self.ready = true;
                self.reset(0);
                Some(Ok(info))
            }
            Event::Failed(e) => Some(Err(e)),
            _ => None,
        }
    }
    fn poll_frame(&mut self) -> bool {
        if !self.ready || self.ended {
            return false;
        }
        let now = self.clock();
        loop {
            if self.next.is_none() && !self.decoder_exhausted {
                match self.events.try_recv() {
                    Ok(Event::Frame(id, frame)) if id == self.generation => {
                        self.decoder_exhausted = frame.is_none();
                        self.next = frame;
                    }
                    Ok(Event::Failed(error)) => {
                        eprintln!("[developer] Android playback stopped: {error}");
                        self.pause();
                        self.ended = true;
                        break;
                    }
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            let pts = self
                .next
                .as_ref()
                .map(|f| f.pts_100ns.max(0) as u64 / 10000);
            match frame_action(pts, now, self.duration, self.seeking, self.playing) {
                FrameAction::Wait => break,
                FrameAction::Show => self.seeking = false,
                FrameAction::Loop => {
                    self.seek_to(0);
                    self.start_audio();
                    break;
                }
                FrameAction::End => {
                    self.ended = true;
                    self.reset(self.duration);
                    break;
                }
            }
            let Some(frame) = self.next.take() else { break };
            let matrix = match frame.color.matrix {
                VideoMatrix::Bt709 => YuvColorMatrix::BT709,
                VideoMatrix::Bt601 => YuvColorMatrix::BT601,
                VideoMatrix::Bt2020 => YuvColorMatrix::BT2020,
            };
            self.frame = Some(YuvPlaneData {
                width: frame.width,
                height: frame.height,
                layout: YuvLayout::Nv12,
                matrix,
                full_range: frame.color.range == VideoRange::Full,
                y: frame.nv12,
                u: vec![],
                v: vec![],
                y_stride: 0,
                u_stride: 0,
                v_stride: 0,
            });
            break;
        }
        self.frame.is_some()
    }
    fn take_yuv_frame(&mut self) -> Option<YuvPlaneData> {
        self.frame.take()
    }
    fn check_eos(&mut self) -> bool {
        self.ended
    }
    fn play(&mut self) {
        if self.ended {
            self.seek_to(0)
        }
        self.reset(self.clock());
        self.playing = true;
        self.start_audio();
    }
    fn pause(&mut self) {
        self.reset(self.clock());
        if self.playing {
            if let Some(audio) = &self.audio {
                audio.play(false);
            }
        }
        self.playing = false;
    }
    fn resume(&mut self) {
        self.play()
    }
    fn is_playing(&self) -> bool {
        self.playing
    }
    fn seek_to(&mut self, ms: u64) {
        self.generation = self.generation.wrapping_add(1);
        self.ended = false;
        self.decoder_exhausted = false;
        self.seeking = true;
        self.next = None;
        self.frame = None;
        self.reset(ms);
        if let Some(audio) = &self.audio {
            audio.seek(ms);
        }
        if let Some(sender) = &self.seek {
            if sender.send((self.generation, ms)).is_err() {
                self.ended = true;
            }
        }
    }
    fn set_volume(&self, volume: f64) {
        self.gain.set(volume);
        self.apply_gain();
    }
    fn mute(&self) {
        self.muted.set(true);
        self.apply_gain();
    }
    fn unmute(&self) {
        self.muted.set(false);
        self.apply_gain();
    }
    fn current_position_ms(&self) -> u128 {
        self.clock() as u128
    }
    fn set_playback_rate(&self, rate: f64) {
        self.reset(self.clock());
        self.rate.set(rate);
        if self.playing {
            if let Some(audio) = &self.audio {
                audio.speed(rate);
            }
        }
    }
    fn seekable_ranges(&self) -> Vec<(f64, f64)> {
        vec![(0., self.duration as f64 / 1000.)]
    }
    fn buffered_ranges(&self) -> Vec<(f64, f64)> {
        self.seekable_ranges()
    }
    fn is_active(&self) -> bool {
        self.seek.is_some() && !self.ended
    }
    fn cleanup(&mut self) {
        self.audio = None;
        self.seek = None;
    }
}
