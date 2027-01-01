//! The radio in a window: the interface the firmware runs, with the mouse as the finger.
//!
//! usage: simulator               opens the window
//!        simulator --card FOLDER takes the folder for the SD card
//!        simulator --stations    tries every station of the list

mod card;
mod connection;
mod fetcher;
mod mouse;
mod player;
mod survey;
mod web;

use std::{
    convert::Infallible,
    env,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, bail};
use minifb::{MouseButton, MouseMode, Window, WindowOptions};
use yoradio_extras::Extras;
use yoradio_player::{
    Analyzer, Event, Program, show_connecting, show_event, show_ringing, show_stopped,
};
use yoradio_ui::{
    app::{App, Command},
    backdrop::Backdrop,
    color::Color,
    geometry::{HEIGHT, PIXELS, Point, Rect, WIDTH},
    l10n::Locale,
    painter::{Painter, Panel},
    playlist,
    skin::Look,
};

use crate::{card::Card, fetcher::Fetcher, mouse::Finger, player::Player, web::Memory};

/// The firmware looks at the touch panel this often too.
const FRAMES_PER_SECOND: usize = 100;
const VOLUME: u8 = 50;

/// The display as `0RGB` pixels.
struct Display(Vec<u32>);

impl Panel for Display {
    type Error = Infallible;

    fn show(&mut self, area: Rect, pixels: &[Color]) -> Result<(), Infallible> {
        for (row, line) in pixels.chunks_exact(area.w as usize).enumerate() {
            let start = (area.y as usize + row) * WIDTH as usize + area.x as usize;
            for (to, &from) in self.0[start..start + line.len()].iter_mut().zip(line) {
                *to = rgb888(from);
            }
        }
        Ok(())
    }
}

fn rgb888(color: Color) -> u32 {
    let color = u32::from(color);
    let (r, g, b) = (color >> 11, color >> 5 & 0x3F, color & 0x1F);
    (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
}

/// Where the button is held down; leaving the window releases it.
fn pressed(window: &Window) -> Option<Point> {
    if !window.get_mouse_down(MouseButton::Left) {
        return None;
    }
    let (x, y) = window.get_mouse_pos(MouseMode::Discard)?;
    Some(Point { x: x as i32, y: y as i32 })
}

fn command(command: Command, app: &mut App, player: &mut Player) {
    match command {
        Command::Play(number) => {
            let Some(station) = app.station(number) else { return };
            println!("{}: {}", station.name, station.url);
            player.play(Program::Station(station.url.clone()), station.volume_correction);
            show_connecting(app);
        }
        Command::PlayTrack => {
            let Some((address, second)) = app.track() else { return };
            println!("{address} from {second} s");
            let program =
                Program::Track { address: address.to_owned(), at: u64::from(second) * 1000 };
            player.play(program, 0);
            show_connecting(app);
        }
        Command::Stop => {
            player.stop();
            show_stopped(app);
        }
        Command::SetVolume(volume) => player.set_volume(volume),
        Command::SetEqualizer(gains) => player.set_equalizer(gains),
        Command::SetLeveling(on) => player.set_leveling(on),
        Command::Ring => {
            player.play(Program::Alarm, 0);
            show_ringing(app);
        }
        // Nothing is kept for the next start.
        Command::SetLocale(_)
        | Command::SetLook(_)
        | Command::SetAlarm(_)
        | Command::SaveStations
        | Command::SavePlaces
        // There is no Bluetooth here, so the list of the speakers stays empty.
        | Command::ChooseSpeaker(_)
        | Command::ForgetSpeaker => {}
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => window(None),
        ["--card", folder] => window(Some(folder.into())),
        ["--stations"] => {
            survey::run();
            Ok(())
        }
        _ => bail!("usage: simulator [--card FOLDER | --stations]"),
    }
}

/// `card` is the folder that stands for the card.
fn window(card: Option<PathBuf>) -> Result<()> {
    let card = Card(card);
    let look = Look::default();
    let backdrop = Backdrop::new(look);
    let mut painter = Painter::new(Display(vec![0; PIXELS]), backdrop);
    let mut app =
        App::new(Locale::default(), look, playlist::parse(playlist::DEFAULT), None, VOLUME);
    let mut player = Player::new(VOLUME, card.clone())?;
    let mut finger = Finger::default();
    let mut memory = Memory::default();
    let mut place = None;
    let questions = web::start()?;

    let (width, height) = (WIDTH as usize, HEIGHT as usize);
    let mut window = Window::new("yoradio-rs", width, height, WindowOptions::default())?;
    window.set_target_fps(FRAMES_PER_SECOND);
    let (mut extras, mut fetcher) = (Extras::new(None), Fetcher::new(card));
    let mut analyzer = Analyzer::default();
    let started = Instant::now();
    while window.is_open() {
        let now = u64::try_from(started.elapsed().as_millis())?;
        if let Some(next) = app.touch(finger.update(pressed(&window), now), now) {
            command(next, &mut app, &mut player);
        }
        while let Ok(question) = questions.try_recv() {
            let (response, next) = yoradio_web::answer(&question.request, &mut app, &mut memory);
            if let Some(next) = next {
                command(next, &mut app, &mut player);
            }
            if memory.place != place {
                place.clone_from(&memory.place);
                extras.set_place(place.clone(), &mut app);
            }
            // Fails when the browser has gone.
            if question.reply.send(response).is_err() {
                println!("web interface: nobody waits for the answer");
            }
        }
        while let Some(next) = player.event() {
            match &next {
                Event::Title(title) => println!("{title}"),
                Event::Failed(error) => println!("{error:?}"),
                Event::Playing { .. } | Event::Started { .. } | Event::Ended => {}
            }
            if let Some(next) = show_event(&mut app, &next) {
                command(next, &mut app, &mut player);
            }
        }
        app.set_elapsed(player.elapsed());
        player.learn(app.stations());
        app.set_network(Some("127.0.0.1:8080".to_owned()), None);
        app.set_time(u32::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?);
        if let Some(next) = app.tick(now) {
            command(next, &mut app, &mut player);
        }
        if let Some(reply) = fetcher.reply() {
            extras.take(reply, &mut app, now);
        }
        if let Some(order) = extras.update(&mut app, true, now) {
            fetcher.order(order);
        }
        while let Some(samples) = player.played() {
            if app.needs_levels()
                && let Some(levels) = analyzer.push(&samples)
            {
                app.set_levels(&levels);
            }
        }
        app.render(&mut painter, now)?;
        window.update_with_buffer(&painter.panel().0, width, height)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_keep_their_channels() {
        assert_eq!(rgb888(0xFFFF), 0xFF_FFFF);
        assert_eq!(rgb888(0xF800), 0xFF_0000);
        assert_eq!(rgb888(0x07E0), 0x00_FF00);
        assert_eq!(rgb888(0x001F), 0x00_00FF);
    }

    #[test]
    fn an_area_lands_in_its_place() {
        let mut display = Display(vec![0; PIXELS]);
        assert!(display.show(Rect::new(3, 2, 2, 1), &[0xFFFF, 0x001F]).is_ok());
        let start = 2 * WIDTH as usize + 3;
        assert_eq!(display.0[start - 1..start + 3], [0, 0xFF_FFFF, 0xFF, 0]);
    }
}
