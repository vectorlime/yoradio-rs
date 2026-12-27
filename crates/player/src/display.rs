//! What the interface shows about the station.

use yoradio_codecs::Codec;
use yoradio_net::station;
use yoradio_ui::{
    app::{App, Command},
    screens::player::Codec as Badge,
};

use crate::{CARD, Event};

pub fn show_connecting(app: &mut App) {
    app.set_unprotected(false);
    app.set_playing(true, None);
    let is_local = app.track().is_some_and(|(address, _)| address.starts_with(CARD));
    let strings = app.strings();
    app.set_song(if is_local { strings.loading } else { strings.connecting }, "");
}

/// The sound of `alarm` plays.
pub fn show_ringing(app: &mut App) {
    app.set_unprotected(false);
    app.set_playing(true, None);
    app.set_song(app.strings().alarm, "");
}

pub fn show_stopped(app: &mut App) {
    app.set_unprotected(false);
    app.set_playing(false, None);
    app.show_song();
}

/// `again` when the station will be tried once more.
pub fn show_failure(app: &mut App, again: bool) {
    app.set_unprotected(false);
    app.set_playing(again, None);
    let strings = app.strings();
    let message = match (again, app.plays_track()) {
        (true, _) => strings.no_connection,
        (false, true) => strings.cannot_play_file,
        (false, false) => strings.cannot_play,
    };
    app.set_song(message, "");
}

/// Returns what has to be done now.
pub fn show_event<E>(app: &mut App, event: &Event<E>) -> Option<Command> {
    match event {
        Event::Playing { codec, kbps, protected } => {
            let badge = match codec {
                Codec::Mp3 => Badge::Mp3,
                Codec::Aac => Badge::Aac,
                Codec::Flac => Badge::Flac,
                Codec::Opus => Badge::Opus,
                Codec::Vorbis => Badge::Vorbis,
                Codec::Wav => Badge::Wav,
            };
            app.set_playing(true, kbps.map(|kbps| (kbps, badge)));
            app.set_on_air();
            app.set_unprotected(!protected);
            let strings = app.strings();
            let messages = [strings.connecting, strings.loading, strings.no_connection];
            if messages.contains(&app.view().artist.as_str()) {
                app.show_song();
            }
        }
        Event::Title(title) => {
            let (artist, title) = station::song(title);
            app.set_tags(artist, title);
        }
        Event::Failed(error) => show_failure(app, error.passes()),
        Event::Started { at, length } => {
            let seconds =
                |milliseconds: u64| u32::try_from(milliseconds / 1000).unwrap_or(u32::MAX);
            app.set_timeline(seconds(*at), length.map(seconds));
        }
        Event::Ended => return app.end_track(),
    }
    None
}

#[cfg(test)]
mod tests {
    use alloc::{borrow::ToOwned, vec::Vec};

    use yoradio_ui::{
        l10n::{EN, Locale},
        skin::Look,
    };

    use super::*;
    use crate::Error;

    const fn playing(kbps: Option<u16>, protected: bool) -> Event<()> {
        Event::Playing { codec: Codec::Mp3, kbps, protected }
    }

    #[test]
    fn the_song_replaces_the_message() {
        let mut app = App::new(Locale::default(), Look::default(), Vec::new(), None, 50);
        show_connecting(&mut app);
        assert_eq!(app.view().artist, EN.connecting);
        show_event::<()>(&mut app, &playing(None, true));
        assert_eq!(app.view().artist, "");
        show_event::<()>(&mut app, &Event::Title("A - B".to_owned()));
        // The bit rate comes later and leaves the song alone.
        show_event::<()>(&mut app, &playing(Some(128), true));
        assert_eq!((app.view().artist.as_str(), app.view().title.as_str()), ("A", "B"));
        assert_eq!(app.view().kbps, Some((128, Badge::Mp3)));
    }

    #[test]
    fn a_connection_without_protection_is_marked() {
        let mut app = App::new(Locale::default(), Look::default(), Vec::new(), None, 50);
        show_event::<()>(&mut app, &playing(None, false));
        assert!(app.view().unprotected);
        show_event::<()>(&mut app, &playing(None, true));
        assert!(!app.view().unprotected);
        show_event::<()>(&mut app, &playing(None, false));
        show_stopped(&mut app);
        assert!(!app.view().unprotected);
    }

    #[test]
    fn failures() {
        let mut app = App::new(Locale::default(), Look::default(), Vec::new(), None, 50);
        let failed = |error| Event::<()>::Failed(Error::Station(error));
        show_event(&mut app, &failed(station::Error::Closed));
        assert!(app.view().playing);
        assert_eq!(app.view().artist, EN.no_connection);
        show_event(&mut app, &failed(station::Error::Address));
        assert!(!app.view().playing);
        assert_eq!(app.view().artist, EN.cannot_play);
    }
}
