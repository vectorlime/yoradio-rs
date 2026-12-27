//! The Wi-Fi networks: how they arrive over the cable, and which one to join.

use alloc::{borrow::ToOwned, string::String, vec::Vec};

/// Time a network gets to answer and to assign an address.
const ATTEMPT_MS: u64 = 15_000;
pub const MAX_NETWORKS: usize = 10;
/// In bytes, like `MAX_PASSWORD`.
pub const MAX_NAME: usize = 32;
pub const MAX_PASSWORD: usize = 63;
/// What a line with networks starts with; `scripts/send_wifi.py` sends it.
const PREFIX: &str = "wifi\t";

#[derive(Clone, PartialEq, Eq)]
pub struct Network {
    pub name: String,
    /// Empty for an open network.
    pub password: String,
}

/// The longest text of a list of networks, in bytes.
pub const MAX_TEXT: usize = MAX_NETWORKS * (MAX_NAME + 1 + MAX_PASSWORD + 1) - 1;

/// Reads names and passwords in turn, separated by tabs. `None` when that is not a list of
/// networks.
pub fn parse(text: &[u8]) -> Option<Vec<Network>> {
    let mut fields = core::str::from_utf8(text).ok()?.split('\t');
    let mut networks = Vec::new();
    while let Some(name) = fields.next() {
        let password = fields.next()?;
        let valid = (1..=MAX_NAME).contains(&name.len()) && password.len() <= MAX_PASSWORD;
        if !valid || networks.len() == MAX_NETWORKS {
            return None;
        }
        networks.push(Network { name: name.to_owned(), password: password.to_owned() });
    }
    Some(networks)
}

/// The text `parse` reads.
pub fn text(networks: &[Network]) -> String {
    let fields: Vec<_> =
        networks.iter().flat_map(|n| [n.name.as_str(), n.password.as_str()]).collect();
    fields.join("\t")
}

/// Finds lists of networks in what arrives over the cable: a line with `PREFIX`, the CRC-32 of
/// the list as eight hexadecimal digits, a tab and the list.
#[derive(Default)]
pub struct Inbox {
    line: Vec<u8>,
}

impl Inbox {
    /// The checksum and the tab behind it.
    const CHECKSUM: usize = 9;
    /// One byte more than a list can have, so that a line cut off here is never valid.
    const MAX_LINE: usize = PREFIX.len() + Self::CHECKSUM + MAX_TEXT + 1;

    /// Takes the next byte; returns the networks when it ends a line with them.
    pub fn push(&mut self, byte: u8) -> Option<Vec<Network>> {
        if byte != b'\n' {
            if self.line.len() < Self::MAX_LINE {
                self.line.push(byte);
            }
            return None;
        }
        let networks = Self::read(&self.line);
        self.line.clear();
        networks
    }

    fn read(line: &[u8]) -> Option<Vec<Network>> {
        let (checksum, list) =
            line.strip_prefix(PREFIX.as_bytes())?.split_at_checked(Self::CHECKSUM)?;
        let checksum = core::str::from_utf8(checksum).ok()?.strip_suffix('\t')?;
        // Bytes get lost while the board is starting.
        if u32::from_str_radix(checksum, 16) != Ok(crc32(list)) {
            return None;
        }
        parse(list)
    }
}

/// The CRC-32 of zlib.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            if crc & 1 == 0 { crc >> 1 } else { (crc >> 1) ^ 0xEDB8_8320 }
        })
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// End the last attempt; `Join` follows with the next call.
    Leave,
    /// Join the network with this index.
    Join(usize),
}

/// Goes through the networks until one works, and starts again when it is lost.
pub struct Joiner {
    networks: usize,
    next: usize,
    state: State,
}

enum State {
    Idle,
    Joining {
        since: u64,
    },
    Joined,
    /// Still with a network of the old list.
    Changed,
}

impl Joiner {
    pub const fn new(networks: usize) -> Self {
        Self { networks, next: 0, state: State::Idle }
    }

    /// There is another list of networks, of this length.
    pub const fn change(&mut self, networks: usize) {
        *self = Self { networks, next: 0, state: State::Changed };
    }

    /// To be called regularly; `connected` means that there is an address.
    pub fn update(&mut self, connected: bool, now: u64) -> Step {
        if matches!(self.state, State::Changed) {
            self.state = State::Idle;
            return Step::Leave;
        }
        if connected {
            self.state = State::Joined;
            return Step::Wait;
        }
        match self.state {
            State::Idle if self.networks == 0 => Step::Wait,
            State::Idle => {
                self.state = State::Joining { since: now };
                Step::Join(self.next)
            }
            State::Joining { since } if now.saturating_sub(since) < ATTEMPT_MS => Step::Wait,
            State::Joining { .. } => {
                self.next = (self.next + 1) % self.networks;
                self.state = State::Idle;
                Step::Leave
            }
            // The same network first: it is probably only a short interruption.
            State::Joined | State::Changed => {
                self.state = State::Idle;
                Step::Leave
            }
        }
    }
}

/// Decides when the radio offers a network of its own, for entering the networks to join.
#[derive(Default)]
pub struct Portal {
    open: bool,
    /// When the connection to a network appeared or disappeared.
    changed_at: u64,
    connected: bool,
    /// When a browser was here last.
    used_at: Option<u64>,
    /// When the networks were entered.
    entered_at: Option<u64>,
}

impl Portal {
    /// How long the radio looks for the known networks first.
    const SEARCH_MS: u64 = 60_000;
    /// How long the page has to show the new address.
    const FAREWELL_MS: u64 = 60_000;

    /// The page asks for news much more often.
    const LEFT_MS: u64 = 15_000;

    /// To be called for each request of a browser.
    pub const fn used(&mut self, now: u64) {
        self.used_at = Some(now);
    }

    /// There is another list of networks to try.
    pub const fn entered(&mut self, now: u64) {
        self.entered_at = Some(now);
    }

    /// Looking for other networks interrupts the own one, so it has to wait while someone uses
    /// the page there, but not right after they have entered a network.
    pub fn may_join(&self, now: u64) -> bool {
        let recent = |at: Option<u64>, ms| at.is_some_and(|at| now.saturating_sub(at) < ms);
        !self.open
            || self.connected
            || recent(self.entered_at, Self::SEARCH_MS)
            || !recent(self.used_at, Self::LEFT_MS)
    }

    /// Returns whether the network has to be there. To be called regularly; `networks` is the
    /// number of known ones.
    pub const fn update(&mut self, networks: usize, connected: bool, now: u64) -> bool {
        if connected != self.connected {
            self.connected = connected;
            self.changed_at = now;
        }
        let waited = now.saturating_sub(self.changed_at);
        if connected {
            self.open = self.open && waited < Self::FAREWELL_MS;
        } else if networks == 0 || waited >= Self::SEARCH_MS {
            self.open = true;
        }
        self.open
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    fn line(list: &str) -> String {
        format!("{PREFIX}{:08x}\t{list}\n", crc32(list.as_bytes()))
    }

    /// The lists that arrive, as text.
    fn receive(bytes: &str) -> Vec<String> {
        let mut inbox = Inbox::default();
        bytes.bytes().filter_map(|byte| inbox.push(byte)).map(|list| text(&list)).collect()
    }

    #[test]
    fn the_checksum_is_that_of_zlib() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn networks_arrive_between_other_lines() {
        let list = "Дом\tsecret pass\tCafe\t";
        assert_eq!(receive(&format!("noise\n{}\n{}", line(list), line("A\t"))), [list, "A\t"]);
        for broken in ["", "\tx", "name only", "A\tpassword\tB"] {
            assert!(receive(&line(broken)).is_empty(), "{broken}");
        }
    }

    #[test]
    fn the_line_of_the_script_is_understood() {
        let sent = "\nwifi\tee5523a5\tДом\tpass word1\tCafe\t\n";
        assert_eq!(receive(sent), ["Дом\tpass word1\tCafe\t"]);
    }

    #[test]
    fn a_damaged_line_is_ignored() {
        let good = line("Home\tsecret pass");
        for index in 0..good.len() - 1 {
            let mut damaged = good.clone();
            damaged.remove(index);
            assert!(receive(&damaged).is_empty(), "{index}");
        }
    }

    #[test]
    fn the_longest_list_fits_and_a_longer_one_is_refused() {
        let network = format!("{}\t{}", "n".repeat(MAX_NAME), "p".repeat(MAX_PASSWORD));
        let list = [network.as_str(); MAX_NETWORKS].join("\t");
        assert_eq!(list.len(), MAX_TEXT);
        assert_eq!(receive(&line(&list)), [list.as_str()]);
        assert!(receive(&line(&format!("{list}p"))).is_empty());
        assert!(receive(&line(&["A\t"; MAX_NETWORKS + 1].join("\t"))).is_empty());
    }

    #[test]
    fn networks_take_turns() {
        let mut joiner = Joiner::new(2);
        assert_eq!(joiner.update(false, 0), Step::Join(0));
        assert_eq!(joiner.update(false, ATTEMPT_MS - 1), Step::Wait);
        assert_eq!(joiner.update(false, ATTEMPT_MS), Step::Leave);
        assert_eq!(joiner.update(false, ATTEMPT_MS + 1), Step::Join(1));
        assert_eq!(joiner.update(true, ATTEMPT_MS + 2), Step::Wait);
        assert_eq!(joiner.update(false, ATTEMPT_MS + 3), Step::Leave);
        assert_eq!(joiner.update(false, ATTEMPT_MS + 4), Step::Join(1));
    }

    #[test]
    fn the_own_network_comes_when_nothing_else_works() {
        let mut portal = Portal::default();
        assert!(!portal.update(1, false, 0));
        assert!(!portal.update(1, false, 59_999));
        assert!(portal.update(1, false, 60_000));
        assert!(portal.update(1, true, 70_000), "the page shows the address");
        assert!(portal.update(1, true, 129_999));
        assert!(!portal.update(1, true, 130_000));
        assert!(!portal.update(1, false, 200_000), "only an interruption");
        assert!(Portal::default().update(0, false, 0));
    }

    #[test]
    fn whoever_uses_the_own_network_is_not_interrupted() {
        let mut portal = Portal::default();
        portal.used(0);
        assert!(portal.may_join(0), "came over another network");
        portal.update(0, false, 1000);
        assert!(!portal.may_join(1000));
        portal.entered(2000);
        portal.used(61_000);
        assert!(portal.may_join(61_000));
        assert!(!portal.may_join(62_000), "the new network does not work");
        assert!(portal.may_join(76_000), "the page is closed");
    }

    #[test]
    fn a_new_list_replaces_the_connected_network() {
        let mut joiner = Joiner::new(0);
        assert_eq!(joiner.update(false, 0), Step::Wait);
        joiner.change(1);
        assert_eq!(joiner.update(true, 1), Step::Leave);
        assert_eq!(joiner.update(false, 2), Step::Join(0));
    }
}
