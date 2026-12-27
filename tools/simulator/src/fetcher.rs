//! Loads files from the internet and looks at the card while the window goes on.

use std::{
    sync::mpsc::{Receiver, channel},
    thread,
};

use yoradio_extras::{Order, Reply, carry_out};

use crate::{card::Card, connection::Connection};

/// Enough for every picture.
const MEMORY: usize = usize::MAX;

/// Takes one order at a time.
pub struct Fetcher {
    card: Card,
    reply: Option<Receiver<Option<Reply>>>,
}

impl Fetcher {
    pub const fn new(card: Card) -> Self {
        Self { card, reply: None }
    }

    pub fn order(&mut self, order: Order) {
        let (sender, receiver) = channel();
        let mut card = self.card.clone();
        thread::spawn(move || {
            let result = carry_out(&order, MEMORY, &mut card, Connection::open);
            if let Err(error) = &result {
                println!("{order:?}: {error:?}");
            }
            // Fails when the window is closed.
            sender.send(result.ok())
        });
        self.reply = Some(receiver);
    }

    /// An inner `None` when the order could not be carried out.
    pub fn reply(&self) -> Option<Option<Reply>> {
        self.reply.as_ref()?.try_recv().ok()
    }
}
