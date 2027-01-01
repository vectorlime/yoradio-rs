//! Finds the speaker, stays connected to it and decides where the sound goes. Asks nothing of the chip
//! itself: `Link` takes what has happened and tells the next step.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};
use core::mem;

use yoradio_ui::bluetooth::{Bluetooth, Status};

/// The first pause after an attempt; each one is twice as long as the last.
const FIRST_PAUSE_MS: u64 = 10_000;
const LAST_PAUSE_MS: u64 = 300_000;
/// Much longer than an attempt takes: the answer was lost.
const ATTEMPT_MS: u64 = 40_000;
/// The same for everything else.
const ANSWER_MS: u64 = 5_000;
/// Between two attempts to start the stream.
const START_PAUSE_MS: u64 = 1_000;
const STARTS: u8 = 5;
/// The speaker may sleep when there was no sound for so long.
const QUIET_MS: u64 = 10_000;
/// More speakers than anybody has at home.
const MAX_FOUND: usize = 20;
/// In bytes, as the specification says.
const MAX_NAME: usize = 248;

/// The longest text of a speaker, in bytes.
pub const MAX_TEXT: usize = 6 + MAX_NAME;

pub type Address = [u8; 6];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Speaker {
    pub address: Address,
    pub name: String,
}

impl Speaker {
    /// The address and the name behind it.
    pub fn parse(text: &[u8]) -> Option<Self> {
        let (&address, name) = text.split_first_chunk()?;
        let name = core::str::from_utf8(name).ok().filter(|name| !name.is_empty())?;
        Some(Self { address, name: name.to_owned() })
    }

    /// The text `parse` reads.
    pub fn text(&self) -> Vec<u8> {
        [&self.address[..], self.name.as_bytes()].concat()
    }
}

/// What has happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The radio can connect now.
    Ready,
    /// Names arrive later, or never.
    Found(Address, Option<String>),
    SearchOver,
    /// The bitpool of the encoding, `None` when the speaker wants another one than `Packer` has.
    Encoding(Option<u8>),
    Connected {
        address: Address,
        handle: u16,
        /// The most bytes of a packet.
        bytes: u16,
    },
    Disconnected(Address),
    Started,
    NotStarted,
    /// Also when the speaker itself has stopped the stream.
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Search,
    EndSearch,
    Connect(Address),
    Disconnect(Address),
    /// Delete the keys of this speaker.
    Forget(Address),
    Start,
    Stop,
    /// `Link::speaker` has changed.
    Save,
}

/// The way of the packets to the speaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    pub handle: u16,
    pub bytes: u16,
    pub bitpool: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Output {
    /// The built-in loudspeaker.
    #[default]
    BuiltIn,
    /// The speaker is not ready yet; the sound waits.
    Waiting,
    Speaker(Stream),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Off,
    Starting { since: u64 },
    On,
    Stopping { since: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Before `Event::Ready`.
    Off,
    Idle,
    Connecting {
        address: Address,
        since: u64,
    },
    Connected {
        address: Address,
        handle: u16,
        bytes: u16,
        flow: Flow,
        /// When the stream may be started.
        start_at: u64,
        refused: u8,
    },
    Leaving {
        since: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search {
    Off,
    On,
    Ending { since: u64 },
}

pub struct Link {
    state: State,
    search: Search,
    /// The chosen one.
    speaker: Option<Speaker>,
    /// It was connected once, so it is worth waiting for.
    known: bool,
    /// `known` or the known speaker has changed.
    changed: bool,
    /// Its keys still have to be deleted.
    forgotten: Option<Address>,
    found: Vec<(Address, Option<String>)>,
    /// The last one that was chosen did not answer.
    failed: bool,
    bitpool: Option<u8>,
    pause: u64,
    retry_at: u64,
    /// When there was sound last.
    heard_at: u64,
}

impl Link {
    /// `speaker` is the one of the last run.
    pub const fn new(speaker: Option<Speaker>) -> Self {
        Self {
            state: State::Off,
            search: Search::Off,
            known: speaker.is_some(),
            speaker,
            changed: false,
            forgotten: None,
            found: Vec::new(),
            failed: false,
            bitpool: None,
            pause: FIRST_PAUSE_MS,
            retry_at: 0,
            heard_at: 0,
        }
    }

    /// The one to be stored for the next run.
    pub fn speaker(&self) -> Option<&Speaker> {
        self.speaker.as_ref().filter(|_| self.known)
    }

    /// The found ones without the chosen one.
    fn others(&self) -> impl Iterator<Item = &(Address, Option<String>)> {
        self.found.iter().filter(|(address, _)| !self.is_chosen(*address))
    }

    fn is_chosen(&self, address: Address) -> bool {
        self.speaker.as_ref().is_some_and(|speaker| speaker.address == address)
    }

    /// Connects to a speaker of the list in `view`.
    pub fn choose(&mut self, index: usize, now: u64) {
        let Some((address, name)) = self.others().nth(index).cloned() else { return };
        self.forget();
        self.speaker = Some(Speaker { address, name: name.unwrap_or_else(|| written(address)) });
        self.failed = false;
        self.pause = FIRST_PAUSE_MS;
        self.retry_at = now;
    }

    /// Disconnects and does not come back to this speaker.
    pub fn forget(&mut self) {
        if let Some(speaker) = self.speaker.take() {
            self.forgotten = Some(speaker.address);
        }
        self.changed |= mem::take(&mut self.known);
    }

    /// Takes what has happened.
    pub fn take(&mut self, event: Event, now: u64) {
        match event {
            Event::Ready => {
                if self.state == State::Off {
                    self.state = State::Idle;
                }
            }
            Event::Found(address, name) => self.add(address, name, now),
            Event::SearchOver => self.search = Search::Off,
            Event::Encoding(bitpool) => self.bitpool = bitpool,
            Event::Connected { address, handle, bytes } => {
                if self.is_chosen(address) {
                    self.changed |= !mem::replace(&mut self.known, true);
                    self.failed = false;
                    self.pause = FIRST_PAUSE_MS;
                }
                // Somebody else is sent away with the next step.
                (self.heard_at, self.state) = (
                    now,
                    State::Connected {
                        address,
                        handle,
                        bytes,
                        flow: Flow::Off,
                        start_at: now,
                        refused: 0,
                    },
                );
            }
            Event::Disconnected(address) => self.disconnected(address, now),
            Event::Started | Event::NotStarted | Event::Stopped => self.flow(&event, now),
        }
    }

    fn add(&mut self, address: Address, name: Option<String>, now: u64) {
        // The speaker was turned on.
        if self.known && self.is_chosen(address) {
            self.retry_at = self.retry_at.min(now);
        }
        if let Some((_, known)) = self.found.iter_mut().find(|(other, _)| *other == address) {
            if name.is_some() {
                *known = name;
            }
        } else if self.found.len() < MAX_FOUND {
            self.found.push((address, name));
        }
    }

    fn disconnected(&mut self, address: Address, now: u64) {
        match self.state {
            State::Connecting { address: other, .. } | State::Connected { address: other, .. }
                if other != address =>
            {
                return;
            }
            State::Off => return,
            State::Connecting { .. } if self.is_chosen(address) => self.attempt_failed(now),
            State::Connected { .. } if self.is_chosen(address) => self.retry_later(now),
            _ => {}
        }
        self.bitpool = None;
        self.state = State::Idle;
    }

    const fn retry_later(&mut self, now: u64) {
        self.retry_at = now + self.pause;
        self.pause = if self.pause * 2 < LAST_PAUSE_MS { self.pause * 2 } else { LAST_PAUSE_MS };
    }

    fn attempt_failed(&mut self, now: u64) {
        if self.known {
            self.retry_later(now);
        } else {
            // It can be chosen again.
            self.forget();
            self.failed = true;
        }
    }

    fn flow(&mut self, event: &Event, now: u64) {
        let State::Connected { flow, start_at, refused, .. } = &mut self.state else { return };
        match event {
            Event::Started => (*flow, *refused) = (Flow::On, 0),
            Event::NotStarted => {
                if let Flow::Starting { .. } = flow {
                    (*flow, *start_at) = (Flow::Off, now + START_PAUSE_MS);
                    *refused += 1;
                }
            }
            _ => (*flow, *start_at) = (Flow::Off, now + START_PAUSE_MS),
        }
    }

    /// The next thing to do, to be asked until there is none. `wanted` says that the user looks for a
    /// speaker, `playing` that there is sound or will be soon.
    pub fn step(&mut self, wanted: bool, playing: bool, now: u64) -> Option<Step> {
        if mem::take(&mut self.changed) {
            return Some(Step::Save);
        }
        if playing {
            self.heard_at = now;
        }
        if !wanted {
            self.failed = false;
        }
        match self.state {
            State::Off => None,
            State::Idle => self.idle(wanted, now),
            State::Leaving { since } => {
                if now.saturating_sub(since) >= ANSWER_MS {
                    self.state = State::Idle;
                }
                None
            }
            State::Connecting { address, since } => {
                if !self.is_chosen(address) {
                    return Some(self.leave(address, now));
                }
                if now.saturating_sub(since) >= ATTEMPT_MS {
                    self.attempt_failed(now);
                    return Some(self.leave(address, now));
                }
                None
            }
            State::Connected { address, .. } => {
                if !self.is_chosen(address) {
                    return Some(self.leave(address, now));
                }
                self.stream(playing, now)
            }
        }
    }

    const fn leave(&mut self, address: Address, now: u64) -> Step {
        self.state = State::Leaving { since: now };
        Step::Disconnect(address)
    }

    fn idle(&mut self, wanted: bool, now: u64) -> Option<Step> {
        // Unless it was chosen again.
        if let Some(address) = self.forgotten.take().filter(|&address| !self.is_chosen(address)) {
            return Some(Step::Forget(address));
        }
        let due = self.speaker.as_ref().filter(|_| now >= self.retry_at).map(|s| s.address);
        match self.search {
            Search::Off => {
                if let Some(address) = due {
                    self.state = State::Connecting { address, since: now };
                    return Some(Step::Connect(address));
                }
                wanted.then(|| {
                    self.search = Search::On;
                    Step::Search
                })
            }
            // A speaker is not called while the radio looks for others.
            Search::On => (due.is_some() || !wanted).then(|| {
                self.search = Search::Ending { since: now };
                Step::EndSearch
            }),
            Search::Ending { since } => {
                if now.saturating_sub(since) >= ANSWER_MS {
                    self.search = Search::Off;
                }
                None
            }
        }
    }

    fn stream(&mut self, playing: bool, now: u64) -> Option<Step> {
        if self.search == Search::On {
            self.search = Search::Ending { since: now };
            return Some(Step::EndSearch);
        }
        let State::Connected { address, flow, start_at, refused, .. } = &mut self.state else {
            return None;
        };
        let address = *address;
        match *flow {
            Flow::Off if *refused >= STARTS => {
                self.attempt_failed(now);
                return Some(self.leave(address, now));
            }
            Flow::Off if playing && now >= *start_at => {
                if self.bitpool.is_none() {
                    // Nothing to talk about in common.
                    *refused = STARTS;
                    return None;
                }
                *flow = Flow::Starting { since: now };
                return Some(Step::Start);
            }
            Flow::On if now.saturating_sub(self.heard_at) >= QUIET_MS => {
                *flow = Flow::Stopping { since: now };
                return Some(Step::Stop);
            }
            Flow::Starting { since } | Flow::Stopping { since }
                if now.saturating_sub(since) >= ANSWER_MS =>
            {
                *refused += 1;
                *flow = Flow::Off;
            }
            _ => {}
        }
        None
    }

    /// Where the sound goes.
    pub fn output(&self) -> Output {
        match (self.state, self.bitpool) {
            (State::Connected { handle, bytes, flow: Flow::On, .. }, Some(bitpool)) => {
                Output::Speaker(Stream { handle, bytes, bitpool })
            }
            (State::Connected { address, .. }, _) if self.is_chosen(address) => Output::Waiting,
            _ => Output::BuiltIn,
        }
    }

    /// What the display shows.
    pub fn view(&self) -> Bluetooth {
        let connected = self.speaker.is_some() && self.output() != Output::BuiltIn;
        Bluetooth {
            speaker: self.speaker.as_ref().map(|speaker| speaker.name.clone()),
            connected,
            found: self
                .others()
                .map(|(address, name)| name.clone().unwrap_or_else(|| written(*address)))
                .collect(),
            status: if self.failed { Status::Failed } else { Status::Searching },
        }
    }
}

/// Such as `20:1A:06:C3:00:7F`.
fn written([a, b, c, d, e, f]: Address) -> String {
    format!("{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{f:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KITCHEN: Address = [1; 6];
    const GARDEN: Address = [2; 6];
    const STREAM: Stream = Stream { handle: 65, bytes: 900, bitpool: 40 };

    fn speaker() -> Speaker {
        Speaker { address: KITCHEN, name: "Кухня".into() }
    }

    fn connect(link: &mut Link, address: Address, now: u64) {
        link.take(Event::Encoding(Some(40)), now);
        link.take(Event::Connected { address, handle: 65, bytes: 900 }, now);
    }

    /// Chosen from the list and connected at 1000.
    fn chosen() -> Link {
        let mut link = Link::new(None);
        link.take(Event::Ready, 0);
        assert_eq!(link.step(false, false, 0), None);
        assert_eq!(link.step(true, false, 0), Some(Step::Search));
        link.take(Event::Found(GARDEN, None), 10);
        link.take(Event::Found(KITCHEN, None), 10);
        link.take(Event::Found(KITCHEN, Some("Кухня".into())), 20);
        assert_eq!(link.view().found, ["02:02:02:02:02:02", "Кухня"]);
        link.choose(1, 30);
        assert_eq!(link.step(true, false, 30), Some(Step::EndSearch));
        assert_eq!(link.step(true, false, 40), None);
        link.take(Event::SearchOver, 50);
        assert_eq!(link.step(true, false, 50), Some(Step::Connect(KITCHEN)));
        assert_eq!(link.speaker(), None, "not before it has answered");
        link
    }

    #[test]
    fn a_speaker_is_stored_as_text() {
        assert_eq!(Speaker::parse(&speaker().text()), Some(speaker()));
        assert_eq!(Speaker::parse(&[]), None);
        assert_eq!(Speaker::parse(&KITCHEN), None);
        assert_eq!(Speaker::parse(&[0xFF; 9]), None);
    }

    #[test]
    fn the_sound_moves_to_the_chosen_speaker() {
        let mut link = chosen();
        assert_eq!(link.output(), Output::BuiltIn);
        connect(&mut link, KITCHEN, 1000);
        assert_eq!(link.step(true, true, 1000), Some(Step::Save));
        assert_eq!(link.speaker(), Some(&speaker()));
        assert_eq!(link.view().found, ["02:02:02:02:02:02"], "the chosen one stands above");
        assert!(link.view().connected);
        assert_eq!(link.step(true, true, 1000), Some(Step::Start));
        assert_eq!(link.output(), Output::Waiting);
        link.take(Event::Started, 1100);
        assert_eq!(link.output(), Output::Speaker(STREAM));
        // Nothing plays: the speaker may sleep, and is called again.
        assert_eq!(link.step(false, false, 1000 + QUIET_MS - 1), None);
        assert_eq!(link.step(false, false, 1000 + QUIET_MS), Some(Step::Stop));
        link.take(Event::Stopped, 12_000);
        assert_eq!(link.step(false, false, 20_000), None);
        assert_eq!(link.step(false, true, 20_000), Some(Step::Start));
    }

    #[test]
    fn a_speaker_that_does_not_answer_is_not_kept() {
        let mut link = chosen();
        link.take(Event::Disconnected(KITCHEN), 6000);
        assert_eq!((link.view().status, link.view().speaker), (Status::Failed, None));
        assert_eq!(link.step(true, false, 6000), Some(Step::Forget(KITCHEN)));
        assert_eq!(link.step(true, false, 6000), Some(Step::Search));
        assert_eq!(link.step(false, false, 7000), Some(Step::EndSearch));
        assert_eq!(link.view().status, Status::Searching, "a new beginning");
    }

    #[test]
    fn a_known_speaker_is_called_again_and_again() {
        let mut link = Link::new(Some(speaker()));
        assert_eq!(link.step(false, false, 0), None, "not ready");
        link.take(Event::Ready, 0);
        let (mut now, mut pauses) = (0, Vec::new());
        for _ in 0..7 {
            assert_eq!(link.step(false, false, now), Some(Step::Connect(KITCHEN)));
            link.take(Event::Disconnected(KITCHEN), now);
            let called = now;
            while now < link.retry_at {
                assert_eq!(link.step(false, false, now), None);
                now += 1000;
            }
            pauses.push((now - called) / 1000);
        }
        assert_eq!(pauses, [10, 20, 40, 80, 160, 300, 300]);
        // It was turned on and calls by itself.
        link.take(Event::Disconnected(KITCHEN), now);
        connect(&mut link, KITCHEN, now);
        assert_eq!(link.output(), Output::Waiting);
    }

    #[test]
    fn a_known_speaker_that_was_found_is_called_at_once() {
        let mut link = Link::new(Some(speaker()));
        link.take(Event::Ready, 0);
        assert_eq!(link.step(true, false, 0), Some(Step::Connect(KITCHEN)));
        link.take(Event::Disconnected(KITCHEN), 5000);
        assert_eq!(link.step(true, false, 5000), Some(Step::Search));
        link.take(Event::Found(KITCHEN, None), 6000);
        assert_eq!(link.step(true, false, 6000), Some(Step::EndSearch));
        link.take(Event::SearchOver, 6100);
        assert_eq!(link.step(true, false, 6100), Some(Step::Connect(KITCHEN)));
    }

    #[test]
    fn the_sound_comes_back_when_the_speaker_is_gone() {
        let mut link = Link::new(Some(speaker()));
        link.take(Event::Ready, 0);
        connect(&mut link, KITCHEN, 0);
        assert_eq!(link.step(false, true, 0), Some(Step::Start));
        link.take(Event::Started, 10);
        link.take(Event::Disconnected(GARDEN), 20);
        assert_eq!(link.output(), Output::Speaker(STREAM), "somebody else");
        link.take(Event::Disconnected(KITCHEN), 30);
        assert_eq!(link.output(), Output::BuiltIn);
        assert_eq!(link.speaker(), Some(&speaker()));
    }

    #[test]
    fn strangers_are_sent_away() {
        let mut link = Link::new(Some(speaker()));
        link.take(Event::Ready, 0);
        connect(&mut link, GARDEN, 0);
        assert_eq!(link.output(), Output::BuiltIn);
        assert!(!link.view().connected);
        assert_eq!(link.step(false, true, 0), Some(Step::Disconnect(GARDEN)));
        link.take(Event::Disconnected(GARDEN), 10);
        assert_eq!(link.step(false, true, 10), Some(Step::Connect(KITCHEN)));
    }

    #[test]
    fn a_forgotten_speaker_stays_away() {
        let mut link = Link::new(Some(speaker()));
        link.take(Event::Ready, 0);
        connect(&mut link, KITCHEN, 0);
        link.forget();
        assert_eq!(link.output(), Output::BuiltIn);
        assert_eq!(link.step(false, true, 0), Some(Step::Save));
        assert_eq!(link.speaker(), None);
        assert_eq!(link.step(false, true, 0), Some(Step::Disconnect(KITCHEN)));
        link.take(Event::Disconnected(KITCHEN), 10);
        assert_eq!(link.step(false, true, 10), Some(Step::Forget(KITCHEN)));
        assert_eq!(link.step(false, true, 10), None);
    }

    #[test]
    fn a_speaker_that_takes_no_sound_is_given_up() {
        let mut link = Link::new(Some(speaker()));
        link.take(Event::Ready, 0);
        connect(&mut link, KITCHEN, 0);
        let mut now = 0;
        for _ in 0..STARTS {
            assert_eq!(link.step(false, true, now), Some(Step::Start));
            link.take(Event::NotStarted, now);
            assert_eq!(link.output(), Output::Waiting);
            now += START_PAUSE_MS;
        }
        assert_eq!(link.step(false, true, now), Some(Step::Disconnect(KITCHEN)));
        assert_eq!(link.output(), Output::BuiltIn);
    }

    #[test]
    fn another_encoding_is_refused() {
        let mut link = chosen();
        link.take(Event::Encoding(None), 1000);
        link.take(Event::Connected { address: KITCHEN, handle: 65, bytes: 900 }, 1000);
        assert_eq!(link.step(true, true, 1000), Some(Step::Save));
        assert_eq!(link.step(true, true, 1000), None);
        assert_eq!(link.step(true, true, 1000), Some(Step::Disconnect(KITCHEN)));
        assert_eq!(link.output(), Output::BuiltIn);
    }

    #[test]
    fn lost_answers_do_not_stop_the_radio() {
        let mut link = chosen();
        let now = 50 + ATTEMPT_MS;
        assert_eq!(link.step(true, false, now), Some(Step::Disconnect(KITCHEN)));
        assert_eq!(link.step(true, false, now), None);
        assert_eq!(link.step(true, false, now + ANSWER_MS), None);
        assert_eq!(link.step(true, false, now + ANSWER_MS), Some(Step::Forget(KITCHEN)));
        assert_eq!(link.step(true, false, now + ANSWER_MS), Some(Step::Search));
    }
}
