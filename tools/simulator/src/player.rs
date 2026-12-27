//! Plays a station or a file in a thread of its own; the sound device takes the samples.

use std::{
    io,
    num::NonZero,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
    vec,
};

use anyhow::{Context, Result};
use rodio::{
    DeviceSinkBuilder, MixerDeviceSink, Source,
    cpal::{
        BufferSize, SupportedBufferSize, default_host,
        traits::{DeviceTrait, HostTrait},
    },
};
use yoradio_memory::OutOfMemory;
use yoradio_net::Url;
use yoradio_player::{
    self as station, Deck, Equalizer, PIECE, Program, RATE, Radio, Stopped, level,
};
use yoradio_ui::sound::Gains;

use crate::{
    card::{Card, File},
    connection::Connection,
};

/// Time between two looks at whether all of the sound was heard and whether it is still wanted.
const SLICE: Duration = Duration::from_millis(50);
/// Decoded pieces of 25 ms waiting for the sound device, about 2.5 seconds.
const QUEUE: usize = 100;
const STEREO: NonZero<u16> = NonZero::<u16>::MIN.saturating_add(1);
const HZ: NonZero<u32> = NonZero::<u32>::MIN.saturating_add(RATE - 1);

/// The sound device gets this many pieces per second, when it takes such large ones.
const BUFFERS_PER_SECOND: u32 = 20;

pub type Event = station::Event<io::Error>;

/// The thread's end of a station that plays.
struct Studio {
    events: Sender<Event>,
    frames: SyncSender<Vec<i16>>,
    card: Card,
    /// Pieces that were handed over, and those that were heard.
    sent: u32,
    heard: Arc<AtomicU32>,
}

impl Studio {
    fn sleep(&self) -> Result<(), Stopped> {
        thread::sleep(SLICE);
        if self.wanted() { Ok(()) } else { Err(Stopped) }
    }
}

impl Radio for Studio {
    type Connection = Connection;
    type File = File;

    fn open(&mut self, path: &str) -> Result<Option<File>, OutOfMemory> {
        Ok(self.card.open(path))
    }

    fn connect(&mut self, url: &Url) -> io::Result<Connection> {
        Connection::open(url)
    }

    fn report(&mut self, event: Event) -> Result<(), Stopped> {
        self.events.send(event).map_err(|_| Stopped)
    }

    fn sound(&mut self, samples: Vec<i16>) -> Result<(), Stopped> {
        self.frames.send(samples).map_err(|_| Stopped)?;
        self.sent += 1;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Stopped> {
        while self.heard.load(Ordering::Relaxed) < self.sent {
            self.sleep()?;
        }
        Ok(())
    }

    fn pause(&mut self, milliseconds: u32) -> Result<(), Stopped> {
        let end = Instant::now() + Duration::from_millis(milliseconds.into());
        while Instant::now() < end {
            self.sleep()?;
        }
        Ok(())
    }

    fn wanted(&self) -> bool {
        // Nobody else holds it when the sound was stopped.
        Arc::strong_count(&self.heard) > 1
    }
}

/// Samples of a station. Silence when the network is too slow.
struct Sound {
    frames: Receiver<Vec<i16>>,
    now: vec::IntoIter<f32>,
    equalizer: Equalizer,
    /// The code of its gains.
    gains: Arc<AtomicU32>,
    /// What has been played, for the display.
    played: Sender<Vec<f32>>,
    heard: Arc<AtomicU32>,
}

impl Iterator for Sound {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(sample) = self.now.next() {
                return Some(sample / 32768.0);
            }
            self.now = match self.frames.try_recv() {
                Ok(frame) => {
                    if let Some(gains) = Gains::from_code(self.gains.load(Ordering::Relaxed)) {
                        self.equalizer.set(gains);
                    }
                    let samples = self.equalizer.apply(&frame).ok()?;
                    // Nobody looks at it any more when the station changes.
                    self.played.send(samples.clone()).ok()?;
                    self.heard.fetch_add(1, Ordering::Relaxed);
                    samples.into_iter()
                }
                // A tenth of a second for both channels, in which frames can gather.
                Err(TryRecvError::Empty) => vec![0.0; RATE as usize / 10 * 2].into_iter(),
                Err(TryRecvError::Disconnected) => return None,
            };
        }
    }
}

impl Source for Sound {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        STEREO
    }

    fn sample_rate(&self) -> NonZero<u32> {
        HZ
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct Player {
    device: MixerDeviceSink,
    volume: u8,
    gains: Arc<AtomicU32>,
    card: Card,
    playing: Option<Playing>,
}

/// Dropping it ends the sound at once and the thread as soon as it has something to say.
struct Playing {
    events: Receiver<Event>,
    played: Receiver<Vec<f32>>,
    heard: Arc<AtomicU32>,
    output: rodio::Player,
    volume_correction: i8,
}

/// By itself `rodio` asks for a size that some devices, such as Bluetooth headphones, refuse.
fn open_device() -> Result<MixerDeviceSink> {
    let device = default_host().default_output_device().context("no sound device")?;
    let config = device.default_output_config()?;
    let buffer = match *config.buffer_size() {
        SupportedBufferSize::Range { min, max } => {
            let wanted = config.sample_rate() / BUFFERS_PER_SECOND;
            BufferSize::Fixed(wanted.max(min).min(max))
        }
        SupportedBufferSize::Unknown => BufferSize::Default,
    };
    Ok(DeviceSinkBuilder::from_device(device)?.with_buffer_size(buffer).open_stream()?)
}

impl Player {
    pub fn new(volume: u8, card: Card) -> Result<Self> {
        let mut device = open_device()?;
        device.log_on_drop(false);
        let gains = Arc::new(AtomicU32::new(Gains::default().code()));
        Ok(Self { device, volume, gains, card, playing: None })
    }

    pub fn play(&mut self, program: Program, volume_correction: i8) {
        let output = rodio::Player::connect_new(self.device.mixer());
        output.set_volume(level(self.volume, volume_correction));
        let ((sender, events), (samples, frames)) = (mpsc::channel(), mpsc::sync_channel(QUEUE));
        let (played_out, played) = mpsc::channel();
        let heard = Arc::new(AtomicU32::new(0));
        output.append(Sound {
            frames,
            now: Vec::new().into_iter(),
            equalizer: Equalizer::default(),
            gains: Arc::clone(&self.gains),
            played: played_out,
            heard: Arc::clone(&heard),
        });
        let mut studio = Studio {
            events: sender,
            frames: samples,
            card: self.card.clone(),
            sent: 0,
            heard: Arc::clone(&heard),
        };
        thread::spawn(move || Deck::default().play(&program, &mut studio));
        self.playing = Some(Playing { events, played, heard, output, volume_correction });
    }

    pub fn stop(&mut self) {
        self.playing = None;
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume;
        if let Some(playing) = &self.playing {
            playing.output.set_volume(level(volume, playing.volume_correction));
        }
    }

    pub fn set_equalizer(&self, gains: Gains) {
        self.gains.store(gains.code(), Ordering::Relaxed);
    }

    /// The next stereo samples that have been played.
    pub fn played(&self) -> Option<Vec<f32>> {
        self.playing.as_ref()?.played.try_recv().ok()
    }

    /// Seconds of the current program that were heard.
    pub fn elapsed(&self) -> u32 {
        let pieces = self.playing.as_ref().map_or(0, |p| p.heard.load(Ordering::Relaxed));
        pieces / (2 * RATE / PIECE as u32)
    }

    /// The next thing that happened.
    pub fn event(&self) -> Option<Event> {
        self.playing.as_ref()?.events.try_recv().ok()
    }
}
