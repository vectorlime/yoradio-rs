//! The main screen.

use alloc::{
    format,
    string::{String, ToString},
};

use crate::{
    backdrop,
    canvas::Canvas,
    font::{
        BOLD_14, BOLD_20, BOLD_24, BOLD_27, CLOCK_28, CLOCK_56, Font, SANS_19, SANS_22, choose,
    },
    geometry::{Point, Rect, WIDTH},
    l10n::{Setup, Strings},
    marquee::Marquee,
    painter::{Painter, Panel},
    picture::Art,
    screens::{analog, flip::Flip, nixie, pager::panel, shelf},
    skin::ClockFace,
    weather::Weather,
};

/// The frames below are painted into the backdrop, see `backdrop`.
pub const CLOCK_FRAME: Rect = Rect::new(236, 168, 436, 120);
pub const STATUS_BAR: Rect = Rect::new(12, 362, 776, 40);
pub const BUTTONS: [(Button, Rect); 4] = [
    (Button::List, button_rect(0)),
    (Button::Previous, button_rect(1)),
    (Button::Play, button_rect(2)),
    (Button::Next, button_rect(3)),
];

/// Opens the settings.
pub const SETTINGS: Rect = Rect::new(12, 168, 60, 56);
/// Makes the station a favorite, or opens the list of the track. Drawn only with one of them.
pub const FAVORITE: Rect = Rect::new(12, 232, 60, 56);

/// The album cover or the logo of the station.
const ART: Rect = Rect::new(94, 168, 120, 120);

const NUMBER: Rect = Rect::new(12, 5, 100, 50);
/// Opens the Bluetooth speakers.
const BLUETOOTH: Rect = Rect::new(728, 5, 60, 50);
const CLOCK_AREA: Rect = Rect::new(240, 172, 428, 112);
const CLOCK_BASELINE: i32 = 280;
/// Between the right end of the seconds and the side of the screen.
const CLOCK_RIGHT: i32 = 138;
const CLOCK_GAP: i32 = 4;
const BITRATE: Rect = Rect::new(684, 262, 100, 25);
const WEATHER_AREA: Rect = Rect::new(0, 136, WIDTH, SANS_22.height());
const DATE_AREA: Rect = Rect::new(36, 290, 729, 35);
/// Moves back in a track.
const REWIND: Rect = Rect::new(12, 291, 104, 35);
/// Moves on in a track.
const FORWARD: Rect = Rect::new(684, 291, 104, 35);
/// How far, in seconds.
pub const REWIND_SECONDS: u32 = 15;
pub const FORWARD_SECONDS: u32 = 30;
const IP_AREA: Rect = Rect::new(56, 371, 256, 28);
const VOLUME_AREA: Rect = Rect::new(350, 368, 148, 30);
const SLEEP_AREA: Rect = Rect::new(500, 369, 60, 28);
const ALARM_AREA: Rect = Rect::new(586, 369, 26, 28);
const UNPROTECTED_AREA: Rect = Rect::new(560, 369, 26, 28);
/// The height of the texts there.
const STATUS_TEXT: Rect = Rect::new(0, 371, WIDTH, 28);
const SIGNAL_AREA: Rect = Rect::new(654, 371, 122, 28);

const fn button_rect(index: i32) -> Rect {
    Rect::new(12 + index * 197, 410, 184, 60)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    List,
    Previous,
    Play,
    Next,
}

/// Something on the player screen that reacts to a tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Button(Button),
    StationNumber,
    Bluetooth,
    Settings,
    Favorite,
    /// The place of the picture, also when there is none.
    Art,
    /// The places of these buttons, also when there are none.
    Rewind,
    Forward,
}

/// What is under the finger; the areas are a bit larger than what is drawn.
pub fn hit(p: Point) -> Option<Target> {
    let button =
        BUTTONS.iter().find(|(_, r)| Rect::new(r.x - 6, r.y - 4, r.w + 12, r.h + 12).contains(p));
    if let Some((button, _)) = button {
        return Some(Target::Button(*button));
    }
    // Without a gap between them.
    if SETTINGS.grow(4).contains(p) {
        return Some(Target::Settings);
    }
    if FAVORITE.grow(4).contains(p) {
        return Some(Target::Favorite);
    }
    if ART.contains(p) {
        return Some(Target::Art);
    }
    if REWIND.contains(p) {
        return Some(Target::Rewind);
    }
    if FORWARD.contains(p) {
        return Some(Target::Forward);
    }
    if Rect::new(BLUETOOTH.x - 26, 0, WIDTH, BLUETOOTH.bottom() + 26).contains(p) {
        return Some(Target::Bluetooth);
    }
    let number = Rect::new(0, 0, NUMBER.right() + 26, NUMBER.bottom() + 26);
    number.contains(p).then_some(Target::StationNumber)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Mp3,
    Aac,
    Flac,
    Ogg,
    Wav,
    Vorbis,
    Opus,
}

impl Codec {
    const fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Aac => "AAC",
            Self::Flac => "FLC",
            Self::Ogg => "OGG",
            Self::Wav => "WAV",
            Self::Vorbis => "VOR",
            Self::Opus => "OPU",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    /// 1..=12
    pub month: u8,
    pub day: u8,
}

/// How far a track is, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timeline {
    pub at: u32,
    /// Not always known.
    pub length: Option<u32>,
}

/// Everything the screen shows. What is not known is `None` and leaves its place empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// 1 is the first station of the list.
    pub station: Option<u16>,
    pub station_name: String,
    pub favorite: bool,
    pub artist: String,
    pub title: String,
    /// The album cover, otherwise the logo of the station.
    pub art: Option<Art>,
    pub weather: Option<Weather>,
    /// Takes the place of the weather.
    pub setup: Option<Setup>,
    pub clock: ClockFace,
    pub time: Option<Time>,
    pub date: Option<Date>,
    /// Takes the place of the date while a track is on the player.
    pub timeline: Option<Timeline>,
    pub playing: bool,
    /// The connection to the station is not encrypted, or not with a valid certificate.
    pub unprotected: bool,
    pub kbps: Option<(u16, Codec)>,
    pub volume: u8,
    /// Minutes until the radio turns itself off.
    pub sleep: Option<u8>,
    /// The alarm is on.
    pub alarm: bool,
    /// Whether the chosen Bluetooth speaker is connected, `None` without one.
    pub speaker: Option<bool>,
    pub ip: Option<String>,
    pub signal_dbm: Option<i8>,
}

pub struct Player {
    strings: &'static Strings,
    /// What is on the display; `None` when everything has to be drawn.
    shown: Option<View>,
    station: Marquee,
    artist: Marquee,
    title: Marquee,
    flip: Flip,
}

impl Player {
    pub const fn new(strings: &'static Strings) -> Self {
        Self {
            strings,
            shown: None,
            station: Marquee::new(&BOLD_27, 118, 3, 564, |palette| palette.station),
            artist: Marquee::new(&BOLD_24, 16, 64, 768, |palette| palette.artist),
            title: Marquee::new(&BOLD_27, 16, 97, 768, |palette| palette.title),
            flip: Flip::new(),
        }
    }

    /// The display shows something else now.
    pub fn invalidate(&mut self) {
        self.shown = None;
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        view: &View,
        now: u64,
    ) -> Result<(), P::Error> {
        let shown = self.shown.take();
        let is_new = |text: fn(&View) -> &String| {
            shown.as_ref().is_none_or(|shown| text(shown) != text(view))
        };
        let lines = [
            is_new(|view| &view.station_name)
                && self.station.set_text(&view.station_name.to_uppercase(), now),
            is_new(|view| &view.artist) && self.artist.set_text(&view.artist.to_uppercase(), now),
            is_new(|view| &view.title) && self.title.set_text(&view.title, now),
        ];
        if let Some(shown) = shown {
            self.move_lines(painter, view, lines, now)?;
            self.update(painter, &shown, view, now)?;
            self.shown = Some(if shown == *view { shown } else { view.clone() });
        } else {
            for line in [&mut self.station, &mut self.artist, &mut self.title] {
                line.rewind(now);
            }
            self.flip.stop();
            painter.paint(Rect::SCREEN, |canvas| self.draw(canvas, view))?;
            self.shown = Some(view.clone());
        }
        Ok(())
    }

    /// Lets the long texts run and draws those that are `new`.
    fn move_lines<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        view: &View,
        new: [bool; 3],
        now: u64,
    ) -> Result<(), P::Error> {
        let mut lines = [&mut self.station, &mut self.artist, &mut self.title];
        // One line at a time moves: the one that is under way, otherwise the first that is due.
        let mut moving = lines.iter().position(|line| line.is_moving());
        let mut areas = [None; 3];
        for (index, (line, area)) in lines.iter_mut().zip(&mut areas).enumerate() {
            let moved = moving.is_none_or(|m| m == index) && line.advance(now);
            if moved {
                moving = Some(index);
            }
            *area = (moved || new[index]).then_some(line.area());
        }
        for area in areas.into_iter().flatten() {
            painter.paint(area, |canvas| self.draw_song(canvas, view))?;
        }
        Ok(())
    }

    /// Draws what is different from `shown`, but for the lines that can move.
    fn update<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        shown: &View,
        view: &View,
        now: u64,
    ) -> Result<(), P::Error> {
        match view.clock {
            ClockFace::Flip => self.flip.render(painter, shown.time, view.time, now)?,
            ClockFace::Nixie => nixie::render(painter, shown.time, view.time)?,
            ClockFace::Analog => {
                if shown.time != view.time {
                    painter.paint(analog::DIAL, |canvas| analog::draw_hands(canvas, view.time))?;
                }
            }
            ClockFace::Digital => {
                if shown.time != view.time {
                    painter.paint(CLOCK_AREA, |canvas| draw_clock(canvas, view))?;
                }
            }
        }

        let this = &*self;
        let strings = this.strings;
        let mut update = |changed: bool, area: Rect, draw: &dyn Fn(&mut Canvas)| {
            if changed { painter.paint(area, draw) } else { Ok(()) }
        };
        update(shown.station != view.station, NUMBER, &|c| draw_number(c, view))?;
        update(shown.speaker != view.speaker, BLUETOOTH, &|c| draw_bluetooth(c, view))?;
        let star = |view: &View| (view.station, view.favorite, view.timeline.is_some());
        update(star(shown) != star(view), FAVORITE, &|c| {
            draw_favorite(c, view);
        })?;
        update(shown.art != view.art, ART, &|c| this.draw_song(c, view))?;
        let line_changed = (&shown.weather, &shown.setup) != (&view.weather, &view.setup);
        update(line_changed, WEATHER_AREA, &|c| this.draw_song(c, view))?;
        let date_area = if view.clock == ClockFace::Analog { analog::CALENDAR } else { DATE_AREA };
        let date_changed = (shown.date, shown.timeline) != (view.date, view.timeline);
        // The buttons on both sides come and go with the track.
        let draw_line = |canvas: &mut Canvas| {
            draw_buttons(canvas, view, strings);
            draw_date(canvas, view, strings);
        };
        update(date_changed, date_area, &draw_line)?;
        let buttons_changed = shown.timeline.is_some() != view.timeline.is_some();
        for area in [REWIND, FORWARD] {
            update(buttons_changed, area, &draw_line)?;
        }
        update(shown.kbps != view.kbps, BITRATE, &|c| draw_bitrate(c, view))?;
        update(shown.playing != view.playing, play_icon_area(), &|c| draw_play(c, view))?;
        update(shown.ip != view.ip, IP_AREA, &|c| draw_ip(c, view, strings))?;
        update(shown.volume != view.volume, VOLUME_AREA, &|c| draw_volume(c, view, strings))?;
        update(shown.unprotected != view.unprotected, UNPROTECTED_AREA, &|c| {
            draw_unprotected(c, view)
        })?;
        update(shown.sleep != view.sleep, SLEEP_AREA, &|c| draw_sleep(c, view))?;
        update(shown.alarm != view.alarm, ALARM_AREA, &|c| draw_alarm(c, view))?;
        update(shown.signal_dbm != view.signal_dbm, SIGNAL_AREA, &|c| {
            draw_signal(c, view, strings);
        })
    }

    fn draw(&self, canvas: &mut Canvas, view: &View) {
        self.draw_song(canvas, view);
        draw_number(canvas, view);
        draw_bluetooth(canvas, view);
        draw_favorite(canvas, view);
        match view.clock {
            ClockFace::Digital => draw_clock(canvas, view),
            ClockFace::Analog => analog::draw_hands(canvas, view.time),
            ClockFace::Flip => self.flip.draw(canvas, view.time),
            ClockFace::Nixie => nixie::draw_light(canvas, view.time),
        }
        draw_date(canvas, view, self.strings);
        draw_buttons(canvas, view, self.strings);
        draw_bitrate(canvas, view);
        draw_play(canvas, view);
        draw_footer(canvas, view, self.strings);
    }

    /// The texts at the top and the picture. Letters such as `g` reach into the place of what is
    /// below them, so whatever changes there is drawn together with its neighbours.
    fn draw_song(&self, canvas: &mut Canvas, view: &View) {
        for line in [&self.station, &self.artist, &self.title] {
            line.draw(canvas);
        }
        draw_art(canvas, view);
        draw_weather(canvas, view, self.strings);
    }
}

/// The texts of the status bar.
pub fn draw_footer(canvas: &mut Canvas, view: &View, strings: &Strings) {
    draw_ip(canvas, view, strings);
    draw_volume(canvas, view, strings);
    draw_sleep(canvas, view);
    draw_unprotected(canvas, view);
    draw_alarm(canvas, view);
    draw_signal(canvas, view, strings);
}

fn badge(canvas: &mut Canvas, rect: Rect, filled: bool) {
    canvas.glass(rect, 12, canvas.palette.accent, 255);
    if !filled {
        canvas.glass(rect.grow(-2), 10, canvas.palette.disc, 225);
    }
}

fn draw_number(canvas: &mut Canvas, view: &View) {
    let Some(number) = view.station else { return };
    badge(canvas, NUMBER, false);
    let font: &Font = if number > 999 { &BOLD_20 } else { &BOLD_27 };
    canvas.text_center(font, &number.to_string(), NUMBER, canvas.palette.accent);
}

/// Blue with a speaker; only the border is blue as long as it does not answer.
fn draw_bluetooth(canvas: &mut Canvas, view: &View) {
    let blue = canvas.palette.bluetooth;
    let sign = match view.speaker {
        Some(true) => {
            canvas.glass(BLUETOOTH, 12, blue.fill, 255);
            blue.sign
        }
        Some(false) => {
            canvas.glass(BLUETOOTH, 12, blue.fill, 255);
            canvas.glass(BLUETOOTH.grow(-3), 9, canvas.palette.panel, 255);
            canvas.palette.text
        }
        None => {
            panel(canvas, BLUETOOTH, 12);
            canvas.palette.text
        }
    };
    canvas.bluetooth(BLUETOOTH.center(), sign);
}

/// A star, filled for a favorite. A folder leads to the other tracks. Nothing without a station
/// and a track.
fn draw_favorite(canvas: &mut Canvas, view: &View) {
    if view.timeline.is_none() && view.station.is_none() {
        return;
    }
    backdrop::panel(canvas, FAVORITE, 16, 170);
    if view.timeline.is_some() {
        return shelf::folder(canvas, FAVORITE.center());
    }
    let center = FAVORITE.center();
    if view.favorite {
        canvas.star(center, 20, canvas.palette.accent);
    } else {
        canvas.star(center, 20, canvas.palette.text);
        canvas.star(center, 14, canvas.palette.panel);
    }
}

fn draw_art(canvas: &mut Canvas, view: &View) {
    if let Some(art) = &view.art {
        canvas.picture(ART, art.small(), 12);
    }
}

fn draw_weather(canvas: &mut Canvas, view: &View, strings: &Strings) {
    if !canvas.touches(WEATHER_AREA) {
        return;
    }
    if let Some(setup) = &view.setup {
        let text = strings.setup(setup);
        let font = choose(&text, 780, &SANS_22, &SANS_19);
        canvas.text_center(font, &font.fit(&text, 780), WEATHER_AREA, canvas.palette.weather);
        return;
    }
    if let Some(weather) = &view.weather {
        let text = SANS_22.fit(&strings.weather(weather), 760);
        canvas.text_center(&SANS_22, &text, WEATHER_AREA, canvas.palette.weather);
    }
}

fn draw_clock(canvas: &mut Canvas, view: &View) {
    let digits = CLOCK_56.width("88:88");
    // The digits have empty columns on their left, the first one counts for the seconds.
    let bearing = CLOCK_28.glyph('8').map_or(0, |g| g.x);
    let seconds_width = CLOCK_28.width("88") - bearing;
    let x = WIDTH - CLOCK_RIGHT - digits - seconds_width - 2 * CLOCK_GAP;
    let (seconds_x, seconds_y) = (x + digits + CLOCK_GAP - bearing, CLOCK_BASELINE - 4);

    canvas.text(&CLOCK_56, "88:88", x, CLOCK_BASELINE, canvas.palette.clock_ghost);
    canvas.text(&CLOCK_28, "88", seconds_x, seconds_y, canvas.palette.clock_ghost);
    let Some(time) = view.time else { return };
    let (hour, minute) = (format!("{:02}", time.hour), format!("{:02}", time.minute));
    canvas.text(&CLOCK_56, &hour, x, CLOCK_BASELINE, canvas.palette.clock);
    let colon_x = x + CLOCK_56.width("88");
    if time.second.is_multiple_of(2) {
        canvas.text(&CLOCK_56, ":", colon_x, CLOCK_BASELINE, canvas.palette.clock);
    }
    canvas.text(
        &CLOCK_56,
        &minute,
        x + CLOCK_56.width("88:"),
        CLOCK_BASELINE,
        canvas.palette.clock,
    );
    canvas.text(
        &CLOCK_28,
        &format!("{:02}", time.second),
        seconds_x,
        seconds_y,
        canvas.palette.pale,
    );
}

fn draw_buttons(canvas: &mut Canvas, view: &View, strings: &Strings) {
    if view.timeline.is_none() {
        return;
    }
    for (rect, direction, seconds) in [(REWIND, -1, REWIND_SECONDS), (FORWARD, 1, FORWARD_SECONDS)]
    {
        panel(canvas, rect, 11);
        let c = rect.center();
        // The arrows stand at the outer side.
        for x in [c.x + 24 * direction, c.x + 35 * direction] {
            let at = |dx: i32, dy| Point { x: x + dx * direction, y: c.y + dy };
            canvas.triangle([at(-5, -8), at(-5, 8), at(6, 0)], canvas.palette.accent);
        }
        let label = Rect { x: rect.x - 14 * direction, ..rect };
        canvas.text_center(&SANS_19, &strings.seconds(seconds), label, canvas.palette.text);
    }
}

fn draw_timeline(canvas: &mut Canvas, Timeline { at, length }: Timeline, analog: bool) {
    let (at, length) = (shelf::time(at), length.map(shelf::time));
    if analog {
        return analog::draw_timeline(canvas, &at, length.as_deref());
    }
    let text = length.map_or_else(|| at.clone(), |length| format!("{at} / {length}"));
    let place = Rect { x: 0, w: WIDTH, ..DATE_AREA };
    canvas.text_center(&SANS_22, &text, place, canvas.palette.pale);
}

fn draw_date(canvas: &mut Canvas, view: &View, strings: &Strings) {
    if let Some(timeline) = view.timeline {
        return draw_timeline(canvas, timeline, view.clock == ClockFace::Analog);
    }
    let Some(date) = view.date else { return };
    if view.clock == ClockFace::Analog {
        return analog::draw_calendar(canvas, date, strings);
    }
    let Some(text) = strings.date(date) else { return };
    canvas.text_center(&SANS_22, &text, Rect { x: 0, w: WIDTH, ..DATE_AREA }, canvas.palette.pale);
}

fn draw_bitrate(canvas: &mut Canvas, view: &View) {
    let Some((kbps, codec)) = view.kbps else { return };
    let value =
        if kbps < 1000 { kbps.to_string() } else { format!("{:.1}", f32::from(kbps) / 1000.0) };
    let left = Rect { w: BITRATE.w / 2, ..BITRATE };
    let right = Rect { x: left.right(), ..left };
    canvas.glass(BITRATE, 7, canvas.palette.accent, 255);
    canvas.clipped(left, |canvas| {
        canvas.glass(BITRATE.grow(-2), 5, canvas.palette.disc, 230);
    });
    canvas.text_center(&BOLD_14, &value, left, canvas.palette.accent);
    canvas.text_center(&BOLD_14, codec.label(), right, canvas.palette.ink);
}

const fn play_icon_area() -> Rect {
    let c = button_rect(2).center();
    Rect::new(c.x - 24, c.y - 18, 48, 36)
}

fn draw_play(canvas: &mut Canvas, view: &View) {
    let c = button_rect(2).center();
    if view.playing {
        canvas.round(Rect::new(c.x - 14, c.y - 15, 10, 30), 3, canvas.palette.accent, 255);
        canvas.round(Rect::new(c.x + 4, c.y - 15, 10, 30), 3, canvas.palette.accent, 255);
    } else {
        let at = |dx, dy| Point { x: c.x + dx, y: c.y + dy };
        canvas.triangle([at(-11, -16), at(-11, 16), at(17, 0)], canvas.palette.accent);
    }
}

fn draw_ip(canvas: &mut Canvas, view: &View, strings: &Strings) {
    if let Some(ip) = &view.ip {
        canvas.text_left(&SANS_19, &strings.ip_address(ip), IP_AREA, canvas.palette.pale);
    }
}

fn draw_volume(canvas: &mut Canvas, view: &View, strings: &Strings) {
    canvas.text_left(
        &SANS_19,
        &strings.volume_percent(view.volume),
        VOLUME_AREA,
        canvas.palette.volume,
    );
}

/// A crossed-out shield: the connection is not protected.
fn draw_unprotected(canvas: &mut Canvas, view: &View) {
    if !view.unprotected {
        return;
    }
    let at = |(x, y): (f32, f32)| (UNPROTECTED_AREA.x as f32 + x, UNPROTECTED_AREA.y as f32 + y);
    let half = [(12.5, 3.5), (4.5, 6.5), (4.5, 14.0), (7.0, 19.5), (12.5, 24.0)];
    let color = canvas.palette.weather;
    for side in half.windows(2) {
        let mirrored = |(x, y): (f32, f32)| (25.0 - x, y);
        canvas.stroke(at(side[0]), at(side[1]), 2.0, color);
        canvas.stroke(at(mirrored(side[0])), at(mirrored(side[1])), 2.0, color);
    }
    canvas.stroke(at((2.5, 3.5)), at((22.5, 24.5)), 2.0, color);
}

/// A moon with the minutes.
fn draw_sleep(canvas: &mut Canvas, view: &View) {
    let Some(minutes) = view.sleep else { return };
    let c = Point { x: SLEEP_AREA.x + 13, y: SLEEP_AREA.center().y };
    let (radius, color) = (10, canvas.palette.highlight);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let (cut_x, cut_y) = (dx - 5, dy + 4);
            if dx * dx + dy * dy <= radius * radius && cut_x * cut_x + cut_y * cut_y > 72 {
                canvas.pixel(c.x + dx, c.y + dy, color);
            }
        }
    }
    let text = Rect { x: SLEEP_AREA.x + 28, w: SLEEP_AREA.w - 28, ..STATUS_TEXT };
    canvas.text_left(&SANS_19, &minutes.to_string(), text, canvas.palette.pale);
}

/// A bell.
fn draw_alarm(canvas: &mut Canvas, view: &View) {
    if !view.alarm {
        return;
    }
    let (c, color) = (ALARM_AREA.center(), canvas.palette.highlight);
    canvas.disc(Point { x: c.x, y: c.y - 4 }, 6, color);
    canvas.fill(Rect::new(c.x - 6, c.y - 4, 13, 8), color);
    canvas.round(Rect::new(c.x - 10, c.y + 4, 21, 3), 1, color, 255);
    canvas.disc(Point { x: c.x, y: c.y + 9 }, 2, color);
}

fn draw_signal(canvas: &mut Canvas, view: &View, strings: &Strings) {
    if let Some(dbm) = view.signal_dbm {
        let text = strings.signal(dbm);
        let x = SIGNAL_AREA.right() - SANS_19.width(&text);
        canvas.text_left(&SANS_19, &text, Rect { x, ..SIGNAL_AREA }, canvas.palette.pale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backdrop::Layer, l10n::EN, painter::testing};

    #[test]
    fn a_moving_station_name_leaves_its_neighbours_alone() {
        let line = Player::new(&EN).station.area();
        assert_eq!(line.intersect(NUMBER), None);
        assert_eq!(line.intersect(BLUETOOTH), None);
    }

    #[test]
    fn lines_do_not_cut_the_letters_of_their_neighbours() {
        let (mut parts, mut whole) = (testing::painter(), testing::painter());
        for painter in [&mut parts, &mut whole] {
            painter.set_layer(Layer::Player);
        }
        let mut player = Player::new(&EN);
        let start = View { station: Some(1), ..View::default() };
        assert!(player.render(&mut parts, &start, 0).is_ok());
        let song =
            View {
                artist: "Щука, Цой, Queen".into(), title: "Jumping Ágyúgolyó".into(), ..start
            };
        let place = "Nagykanizsa".into();
        let weather = Some(Weather { place, celsius: 5, code: 61, wind: 3 });
        let weather = View { weather, ..song.clone() };
        let title = View { title: "Åg".into(), ..weather.clone() };
        let artist = View { artist: "ABC".into(), ..title.clone() };
        let track = View { timeline: Some(Timeline::default()), ..artist.clone() };
        for view in [song, weather, title, artist, track] {
            assert!(player.render(&mut parts, &view, 100).is_ok());
            assert!(Player::new(&EN).render(&mut whole, &view, 100).is_ok());
            assert!(parts.panel() == whole.panel(), "{view:?}");
        }
    }

    #[test]
    fn the_status_bar_has_room() {
        let areas = [VOLUME_AREA, SLEEP_AREA, UNPROTECTED_AREA, ALARM_AREA, SIGNAL_AREA];
        for (index, area) in areas.iter().enumerate() {
            assert!(areas[..index].iter().all(|other| other.intersect(*area).is_none()));
        }
        assert!(SANS_19.width("90") <= SLEEP_AREA.w - 28);
        for strings in [&EN, &crate::l10n::RU] {
            assert!(SANS_19.width(&strings.signal(-99)) <= SIGNAL_AREA.w);
        }
    }

    #[test]
    fn targets() {
        for (button, rect) in BUTTONS {
            assert_eq!(hit(rect.center()), Some(Target::Button(button)));
        }
        assert_eq!(hit(NUMBER.center()), Some(Target::StationNumber));
        assert_eq!(hit(BLUETOOTH.center()), Some(Target::Bluetooth));
        assert_eq!(hit(SETTINGS.center()), Some(Target::Settings));
        assert_eq!(hit(FAVORITE.center()), Some(Target::Favorite));
        assert_eq!(hit(ART.center()), Some(Target::Art));
        assert_eq!(hit(CLOCK_FRAME.center()), None);
    }
}
