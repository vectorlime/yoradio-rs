//! Loads files from the internet and looks at the card while the interface goes on.

use alloc::sync::Arc;

use log::warn;
use yoradio_extras::{Error as Failure, Order, Reply, carry_out};
use yoradio_net::station;

use crate::{
    card::Card,
    connection::{Audience, Connection},
    error::Error,
    heap,
    queue::{FOREVER, Queue},
    task::{self, Task},
};

/// Decoding pictures needs most of the stack. The decoder on the same core goes first.
const TASK: Task =
    Task { name: c"fetcher", stack: 64 * 1024, priority: 2, core: task::SECOND_CORE };
/// A server that sends very slowly must not keep the others and the card waiting.
const ORDER_MS: u64 = 60_000;

/// The moment, in milliseconds, up to which an order may take.
struct Deadline(u64);

impl Audience for Deadline {
    fn wants_more(&self) -> bool {
        task::now_ms() < self.0
    }
}

struct Channel {
    orders: Queue<Order>,
    replies: Queue<Option<Reply>>,
}

/// Takes one order at a time.
pub struct Fetcher(Arc<Channel>);

impl Fetcher {
    pub fn new() -> Result<Self, Error> {
        let channel = Arc::new(Channel { orders: Queue::new(1)?, replies: Queue::new(1)? });
        let work = Arc::clone(&channel);
        TASK.start(move || run(&work))?;
        Ok(Self(channel))
    }

    /// To be called again only after `reply` has returned something.
    pub fn order(&self, order: Order) {
        if self.0.orders.send(order, 0).is_err() {
            warn!("the fetcher is busy");
        }
    }

    /// An inner `None` when the order could not be carried out. Does not wait.
    pub fn reply(&self) -> Option<Option<Reply>> {
        self.0.replies.receive(0)
    }
}

fn run(channel: &Channel) -> ! {
    let mut card = Card::new();
    loop {
        let Some(order) = channel.orders.receive(FOREVER) else { continue };
        // The rest stays for the sound and the web interface.
        let free = heap::free().1 / 2;
        let end = task::now_ms() + ORDER_MS;
        let result = carry_out(&order, free, &mut card, |url| Connection::open(url, Deadline(end)));
        // Not the address: it says where the user lives.
        match &result {
            Ok(_) => {}
            Err(Failure::Fetch(station::Error::Connection(failure))) => {
                warn!("fetching: {failure}")
            }
            Err(error) => warn!("fetching: {error:?}"),
        }
        if channel.replies.send(result.ok(), FOREVER).is_err() {
            warn!("nobody takes the reply");
        }
    }
}
