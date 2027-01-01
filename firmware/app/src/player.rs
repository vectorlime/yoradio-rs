//! Plays stations and files with two tasks: one receives and decodes, the other feeds the loudspeaker.

use alloc::{string::String, sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use log::{info, warn};
use yoradio_bluetooth::Output;
use yoradio_memory::OutOfMemory;
use yoradio_net::Url;
use yoradio_player::{
    self as station, Deck, Equalizer, Fader, Heard, Known, Leveler, Measured, PIECE, Program, RATE,
    Radio, Start, Stopped, level,
};
use yoradio_ui::{playlist::Station, sound::Gains};

use crate::{
    bluetooth::Wireless,
    card::File,
    connection::{Audience, Connection, Failure},
    error::Error,
    i2c::Bus,
    queue::{FOREVER, Queue},
    sound::{self, Sound},
    task::{self, Task},
};

/// Time between two looks at whether the station is still wanted.
const SLICE_MS: u32 = 100;
/// Decoded pieces of 25 ms, 5 seconds in PSRAM.
const FRAMES: u32 = 200;
/// Pieces that have to be there before the sound starts.
const FIRST_FRAMES: u32 = 20;
const COLLECT_MS: u32 = 10;
const EVENTS: u32 = 8;
/// Pieces that have been played and not measured yet; when there are more, they are left out.
const PLAYED: u32 = 4;
/// Changes of the way of the sound that were not looked at yet.
const OUTPUTS: u32 = 4;

/// Opus needs some 18 KB of the stack, encrypted connections are the next.
const RECEIVER: Task =
    Task { name: c"receiver", stack: 40 * 1024, priority: 4, core: task::SECOND_CORE };
/// Must never wait for the decoder.
const SPEAKER: Task =
    Task { name: c"speaker", stack: 8 * 1024, priority: 5, core: task::SECOND_CORE };

pub type Event = station::Event<Failure>;

/// Something that belongs to one press of the play button.
struct Of<T> {
    run: u32,
    value: T,
}

/// What the tasks look at while they work.
#[derive(Default)]
struct Wish {
    /// Counts the presses of play and stop; whatever belongs to an older one is thrown away.
    run: AtomicU32,
    /// The run whose last piece is in the queue: no more of them will gather.
    ending: AtomicU32,
    /// Pieces of the current run that were played.
    heard: Heard,
    /// The bits of the factor for the samples.
    level: AtomicU32,
    /// The code of the gains of the equalizer.
    equalizer: AtomicU32,
    /// Whether all stations are equally loud.
    leveling: AtomicBool,
    /// The code of the `Start` of the current run.
    start: AtomicU32,
    /// How loud the current run is.
    measured: Measured,
}

impl Wish {
    fn is(&self, run: u32) -> bool {
        self.run.load(Ordering::Acquire) == run
    }
}

pub struct Player {
    wish: Arc<Wish>,
    programs: Arc<Queue<Of<Program>>>,
    events: Arc<Queue<Of<Event>>>,
    played: Arc<Queue<Vec<f32>>>,
    outputs: Arc<Queue<Output>>,
    /// The last one that was sent there.
    output: Output,
    volume: u8,
    volume_correction: i8,
    known: Known,
    /// The address of the current station.
    station: Option<String>,
}

impl Player {
    /// Takes a moment: the codec has to start.
    pub fn new(bus: &Bus, volume: u8, gains: Gains, known: Known) -> Result<Self, Error> {
        let sound = Sound::new(bus)?;
        let wish = Arc::new(Wish::default());
        let programs = Arc::new(Queue::new(1)?);
        let events = Arc::new(Queue::new(EVENTS)?);
        let frames = Arc::new(Queue::new(FRAMES)?);

        let played = Arc::new(Queue::new(PLAYED)?);
        let outputs = Arc::new(Queue::new(OUTPUTS)?);

        let (from, to, run) = (Arc::clone(&frames), sound, Arc::clone(&wish));
        let (played_out, outputs_in) = (Arc::clone(&played), Arc::clone(&outputs));
        SPEAKER.start(move || speak(&from, (to, &outputs_in), &played_out, &run))?;
        let (from, run) = (Arc::clone(&programs), Arc::clone(&wish));
        let events_out = Arc::clone(&events);
        RECEIVER.start(move || receive(&from, &events_out, &frames, &run))?;

        let mut player = Self {
            wish,
            programs,
            events,
            played,
            outputs,
            output: Output::default(),
            volume,
            volume_correction: 0,
            known,
            station: None,
        };
        player.set_volume(volume);
        player.set_equalizer(gains);
        Ok(player)
    }

    pub fn play(&mut self, program: Program, volume_correction: i8) {
        self.volume_correction = volume_correction;
        self.set_volume(self.volume);
        self.station = match &program {
            Program::Station(url) => Some(url.clone()),
            Program::Track { .. } | Program::Alarm => None,
        };
        let known = self.station.as_ref().and_then(|url| self.known.get(url));
        // Before the run: the speaker looks at it when the run begins.
        self.wish.start.store(Start::of(&program, known).code(), Ordering::Relaxed);
        let run = self.next_run();
        // One that the receiver has not looked at yet is out of date.
        self.programs.receive(0);
        if self.programs.send(Of { run, value: program }, 0).is_err() {
            // Only this task fills the queue, and it has just been emptied.
            warn!("the player does not take the station");
        }
    }

    pub fn stop(&mut self) {
        self.next_run();
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume;
        // Stations that are equally loud need no correction by hand.
        let leveling = self.wish.leveling.load(Ordering::Relaxed);
        let level = level(volume, if leveling { 0 } else { self.volume_correction });
        self.wish.level.store(level.to_bits(), Ordering::Relaxed);
    }

    /// Where the sound goes from now on. To be called regularly.
    pub fn set_output(&mut self, output: Output) {
        // A full queue has room the next time.
        if output != self.output && self.outputs.send(output, 0).is_ok() {
            self.output = output;
        }
    }

    pub fn set_equalizer(&self, gains: Gains) {
        self.wish.equalizer.store(gains.code(), Ordering::Relaxed);
    }

    pub fn set_leveling(&mut self, on: bool) {
        self.wish.leveling.store(on, Ordering::Relaxed);
        self.set_volume(self.volume);
    }

    /// Remembers how loud the current station is. Returns the text to save when that is new.
    pub fn learn(&mut self, stations: &[Station]) -> Option<String> {
        let url = self.station.as_ref()?;
        let loudness = self.wish.measured.take(self.wish.run.load(Ordering::Acquire))?;
        self.known.learn(url, loudness, stations).then(|| self.known.text())
    }

    /// The next stereo samples that have been played, before the volume was applied.
    pub fn played(&self) -> Option<Vec<f32>> {
        self.played.receive(0)
    }

    /// The next thing that happened to the current station.
    pub fn event(&self) -> Option<Event> {
        while let Some(event) = self.events.receive(0) {
            if self.wish.is(event.run) {
                return Some(event.value);
            }
        }
        None
    }

    /// Seconds of the current program that were heard.
    pub fn elapsed(&self) -> u32 {
        let pieces = u64::from(self.wish.heard.pieces(self.wish.run.load(Ordering::Acquire)));
        u32::try_from(pieces * PIECE as u64 / 2 / u64::from(RATE)).unwrap_or(u32::MAX)
    }

    fn next_run(&self) -> u32 {
        let run = self.wish.run.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        self.wish.heard.begin(run);
        run
    }
}

/// Listens to one run.
struct Listener {
    wish: Arc<Wish>,
    run: u32,
}

impl Audience for Listener {
    fn wants_more(&self) -> bool {
        self.wish.is(self.run)
    }
}

/// The surroundings of the current program.
struct Studio<'a> {
    run: u32,
    /// Pieces that were handed over.
    sent: u32,
    wish: &'a Arc<Wish>,
    events: &'a Queue<Of<Event>>,
    frames: &'a Queue<Of<Vec<i16>>>,
}

impl Studio<'_> {
    /// Waits for room in the queue as long as the station is wanted.
    fn send<T: Send>(&self, queue: &Queue<Of<T>>, value: T) -> Result<(), Stopped> {
        let mut value = Of { run: self.run, value };
        while self.wish.is(self.run) {
            match queue.send(value, SLICE_MS) {
                Ok(()) => return Ok(()),
                Err(back) => value = back,
            }
        }
        Err(Stopped)
    }
}

impl Radio for Studio<'_> {
    type Connection = Connection<Listener>;
    type File = File;

    fn open(&mut self, path: &str) -> Result<Option<File>, OutOfMemory> {
        File::open(path)
    }

    fn connect(&mut self, url: &Url) -> Result<Connection<Listener>, Failure> {
        Connection::open(url, Listener { wish: Arc::clone(self.wish), run: self.run })
    }

    fn report(&mut self, event: Event) -> Result<(), Stopped> {
        self.send(self.events, event)
    }

    fn sound(&mut self, samples: Vec<i16>) -> Result<(), Stopped> {
        self.send(self.frames, samples)?;
        self.sent += 1;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Stopped> {
        self.wish.ending.store(self.run, Ordering::Release);
        while self.wish.heard.pieces(self.run) < self.sent {
            if !self.wanted() {
                return Err(Stopped);
            }
            task::sleep_ms(SLICE_MS);
        }
        Ok(())
    }

    fn pause(&mut self, milliseconds: u32) -> Result<(), Stopped> {
        for _ in 0..milliseconds / SLICE_MS {
            if !self.wanted() {
                return Err(Stopped);
            }
            task::sleep_ms(SLICE_MS);
        }
        Ok(())
    }

    fn wanted(&self) -> bool {
        self.wish.is(self.run)
    }
}

fn receive(
    programs: &Queue<Of<Program>>,
    events: &Queue<Of<Event>>,
    frames: &Queue<Of<Vec<i16>>>,
    wish: &Arc<Wish>,
) -> ! {
    let mut deck = Deck::default();
    loop {
        let Some(Of { run, value: program }) = programs.receive(FOREVER) else { continue };
        match deck.play(&program, &mut Studio { run, sent: 0, wish, events, frames }) {
            Ok(()) => info!("{program:?} is over"),
            Err(Stopped) => info!("{program:?} stopped"),
        }
    }
}

/// The way of the sound out of the radio.
enum Way {
    BuiltIn,
    /// The speaker is not ready yet.
    Waiting,
    Wireless(Wireless),
}

impl Way {
    fn new(output: Output) -> Self {
        if let Err(error) = sound::amplifier(output == Output::BuiltIn) {
            warn!("amplifier: {error}");
        }
        match output {
            Output::BuiltIn => Self::BuiltIn,
            Output::Waiting => Self::Waiting,
            Output::Speaker(stream) => Wireless::new(stream).map_or_else(
                |OutOfMemory| {
                    warn!("no memory for the Bluetooth speaker");
                    Self::Waiting
                },
                Self::Wireless,
            ),
        }
    }
}

fn speak(
    frames: &Queue<Of<Vec<i16>>>,
    (mut sound, outputs): (Sound, &Queue<Output>),
    played: &Queue<Vec<f32>>,
    wish: &Wish,
) -> ! {
    let (mut fader, mut output) = (Fader::default(), Vec::new());
    let (mut equalizer, mut leveler, mut leveled) = (Equalizer::default(), Leveler::default(), 0);
    // Collects frames first, at the start and whenever the network was too slow.
    let mut collecting = true;
    let mut way = Way::BuiltIn;
    loop {
        while let Some(output) = outputs.receive(0) {
            way = Way::new(output);
            fader.silence();
        }
        if matches!(way, Way::Waiting) {
            task::sleep_ms(COLLECT_MS);
            continue;
        }
        let run = wish.run.load(Ordering::Acquire);
        let ending = wish.ending.load(Ordering::Acquire) == run;
        if collecting && frames.len() < if ending { 1 } else { FIRST_FRAMES } {
            task::sleep_ms(COLLECT_MS);
            continue;
        }
        collecting = false;
        let Some(Of { run, value: samples }) = frames.receive(0) else {
            collecting = true;
            fader.silence();
            continue;
        };
        if !wish.is(run) {
            fader.silence();
            continue;
        }
        let leveling = wish.leveling.load(Ordering::Relaxed);
        if leveled != run {
            leveled = run;
            leveler.begin(Start::from_code(wish.start.load(Ordering::Relaxed)), leveling);
        }
        if let Some(loudness) = leveler.measure(&samples, leveling) {
            wish.measured.set(run, loudness);
        }
        if let Some(gains) = Gains::from_code(wish.equalizer.load(Ordering::Relaxed)) {
            equalizer.set(gains);
        }
        let level = f32::from_bits(wish.level.load(Ordering::Relaxed));
        let samples = equalizer.apply(&samples).and_then(|mut samples| {
            leveler.apply(&mut samples);
            fader.apply(level, &samples, &mut output)?;
            Ok(samples)
        });
        let Ok(samples) = samples else {
            warn!("no memory for a piece of the sound");
            fader.silence();
            // The end of a track waits for all pieces.
            wish.heard.count(run);
            continue;
        };
        let written = match &mut way {
            Way::Wireless(wireless) => wireless.write(&output),
            Way::BuiltIn | Way::Waiting => sound.write(&output),
        };
        if let Err(error) = written {
            warn!("sound: {error}");
        }
        wish.heard.count(run);
        if played.len() < PLAYED {
            // Only this task fills the queue, so there is still room.
            if played.send(samples, 0).is_err() {
                warn!("the queue of played samples is full");
            }
        }
    }
}
