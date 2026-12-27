//! The lists of the podcasts and of the card, one line per entry.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

use crate::{
    canvas::Canvas,
    font::{BOLD_14, BOLD_20, Font, SANS_19, SANS_22, choose},
    geometry::{Point, Rect},
    l10n::Strings,
    library::{CARD, Entry, Heard, Listing, Places},
    painter::{Painter, Panel},
    picture::Logos,
    screens::pager::{self, CELLS, CLOCK, Minute, Pager, Tab},
};

const LOGO: i32 = Logos::SIZE as i32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tap {
    Nothing,
    /// To the player.
    Close,
    Tab(Tab),
    /// Play the entry with this number of the open list.
    Play(usize),
}

/// Where the entries of the open list are.
enum State {
    /// They still have to be loaded.
    Loading,
    Failed,
    Ready(Listing),
}

/// An open folder or podcast.
struct Level {
    name: String,
    address: String,
    pager: Pager,
    state: State,
}

pub struct Shelf {
    strings: &'static Strings,
    tab: Tab,
    /// From the top to the open one.
    levels: Vec<Level>,
    /// Counts what changes the picture.
    revision: u32,
    shown: Option<Shown>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    revision: u32,
    logo: u32,
    minute: Minute,
}

impl Shelf {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, tab: Tab::Podcasts, levels: Vec::new(), revision: 0, shown: None }
    }

    pub const fn set_strings(&mut self, strings: &'static Strings) {
        self.strings = strings;
        self.shown = None;
    }

    pub const fn tab(&self) -> Tab {
        self.tab
    }

    /// Opens the list of a tab; the one that was open before stays as it is.
    pub fn open(&mut self, tab: Tab, podcasts: Listing) {
        self.shown = None;
        if tab == Tab::Podcasts && (self.tab != tab || self.levels.len() < 2) {
            self.levels.clear();
            self.push(String::new(), String::new(), State::Ready(podcasts));
        } else if tab == Tab::Card && (self.tab != tab || self.levels.len() < 2) {
            self.levels.clear();
            self.push(String::new(), CARD.to_owned(), State::Loading);
        }
        self.tab = tab;
        // The card may be there now.
        if let Some(level) = self.levels.last_mut()
            && matches!(level.state, State::Failed)
        {
            level.state = State::Loading;
        }
    }

    /// Shows other podcasts, also behind the open one.
    pub fn set_podcasts(&mut self, podcasts: Listing) {
        if self.tab == Tab::Podcasts
            && let Some(level) = self.levels.first_mut()
        {
            level.pager.limit(podcasts.entries.len());
            level.state = State::Ready(podcasts);
            self.refresh();
        }
    }

    fn push(&mut self, name: String, address: String, state: State) {
        self.levels.push(Level { name, address, pager: Pager::wide(), state });
        self.revision = self.revision.wrapping_add(1);
    }

    /// The address of the list that has to be loaded.
    pub fn wanted(&self) -> Option<&str> {
        let level = self.levels.last()?;
        matches!(level.state, State::Loading).then_some(&level.address)
    }

    /// Takes the entries of a list, `None` when it cannot be loaded. The page with `last` opens.
    pub fn set(&mut self, address: &str, listing: Option<Listing>, last: Option<&str>) {
        let waits =
            |level: &&mut Level| matches!(level.state, State::Loading) && level.address == address;
        let Some(level) = self.levels.iter_mut().find(waits) else { return };
        level.state = listing.map_or(State::Failed, |listing| {
            let position = |last| listing.entries.iter().position(|entry| entry.address == last);
            level.pager.open(last.and_then(position));
            State::Ready(listing)
        });
        self.revision = self.revision.wrapping_add(1);
    }

    /// The open list with its name and address.
    pub fn listing(&self) -> Option<(&str, &str, &Listing)> {
        let level = self.levels.last()?;
        let State::Ready(listing) = &level.state else { return None };
        Some((&level.name, &level.address, listing))
    }

    fn count(&self) -> usize {
        self.listing().map_or(0, |(_, _, listing)| listing.entries.len())
    }

    /// The entries on the open page.
    pub fn visible(&self) -> impl Iterator<Item = &Entry> {
        let level = self.levels.last();
        let pages = level.map_or((0, 0), |level| (level.pager.page(), level.pager.per_page()));
        let entries = self.listing().map_or(&[][..], |(_, _, listing)| &listing.entries);
        entries.iter().skip(pages.0 * pages.1).take(pages.1)
    }

    /// Shows changes that were made elsewhere.
    pub const fn refresh(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn next_page(&mut self) {
        let count = self.count();
        if let Some(level) = self.levels.last_mut() {
            level.pager.next(count);
            self.refresh();
        }
    }

    pub fn previous_page(&mut self) {
        let count = self.count();
        if let Some(level) = self.levels.last_mut() {
            level.pager.previous(count);
            self.refresh();
        }
    }

    pub fn tap(&mut self, p: Point) -> Tap {
        if self.levels.len() < 2
            && let Some(tab) = Tab::at(p)
        {
            return Tap::Tab(tab);
        }
        let count = self.count();
        let Some(level) = self.levels.last_mut() else { return Tap::Close };
        let tap = level.pager.tap(p, count);
        self.refresh();
        match tap {
            pager::Tap::Nothing => Tap::Nothing,
            pager::Tap::Back if self.levels.len() > 1 => {
                self.levels.pop();
                Tap::Nothing
            }
            pager::Tap::Back => Tap::Close,
            pager::Tap::Item(index) => {
                let Some((_, _, listing)) = self.listing() else { return Tap::Nothing };
                let entry = &listing.entries[index];
                if !entry.folder {
                    return Tap::Play(index);
                }
                let (name, address) = (entry.name.clone(), entry.address.clone());
                self.push(name, address, State::Loading);
                Tap::Nothing
            }
        }
    }

    /// `playing` is the address of the track on the player, `ip` that of the web interface.
    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        (logos, places): (&Logos, &Places),
        (playing, ip): (Option<&str>, Option<&str>),
        minute: Minute,
    ) -> Result<(), P::Error> {
        let next = Shown { revision: self.revision, logo: logos.serial(), minute };
        let last = self.shown.replace(next);
        if last == Some(next) {
            return Ok(());
        }
        let draw = |canvas: &mut Canvas| self.draw(canvas, (logos, places), (playing, ip), minute);
        let Some(last) = last.filter(|last| last.revision == next.revision) else {
            return painter.paint(Rect::SCREEN, draw);
        };
        if last.logo != next.logo {
            painter.paint(CELLS, draw)?;
        }
        if last.minute == next.minute { Ok(()) } else { painter.paint(CLOCK, draw) }
    }

    fn draw(
        &self,
        canvas: &mut Canvas,
        (logos, places): (&Logos, &Places),
        (playing, ip): (Option<&str>, Option<&str>),
        minute: Minute,
    ) {
        let Some(level) = self.levels.last() else { return };
        let strings = self.strings;
        if self.levels.len() == 1 {
            pager::draw_tabs(canvas, strings, self.tab);
        } else {
            pager::draw_title(canvas, &level.name);
        }
        level.pager.draw_buttons(canvas, strings, minute, self.count());
        let message = match &level.state {
            State::Loading => strings.loading.to_owned(),
            State::Failed if level.address == CARD => strings.no_card.to_owned(),
            State::Failed => strings.not_loaded.to_owned(),
            State::Ready(listing) if !listing.entries.is_empty() => String::new(),
            State::Ready(_) if level.address.is_empty() => strings.no_podcasts(ip),
            State::Ready(_) => strings.nothing_here.to_owned(),
        };
        let font = choose(&message, CELLS.w - 40, &SANS_22, &SANS_19);
        let place = Rect { w: CELLS.w - 40, ..pager::cell(0, 0) };
        canvas.text_left(font, &message, place, canvas.palette.text);

        let entries = self.listing().map_or(&[][..], |(_, _, listing)| &listing.entries);
        let folders = entries.iter().filter(|entry| entry.folder).count();
        let first = level.pager.page() * level.pager.per_page();
        for (index, entry) in self.visible().enumerate() {
            let rect = level.pager.place(index);
            let heard = places.heard(&entry.address);
            let current = playing == Some(&entry.address);
            // Only the files are counted; the folders stand in front of them.
            let number = (first + index + 1).saturating_sub(folders);
            draw_entry(canvas, rect, (number, entry), (logos, heard), current, strings);
        }
    }
}

fn draw_entry(
    canvas: &mut Canvas,
    rect: Rect,
    (number, entry): (usize, &Entry),
    (logos, heard): (&Logos, Option<Heard>),
    current: bool,
    strings: &Strings,
) {
    if !canvas.touches(rect.grow(4)) {
        return;
    }
    pager::draw_cell(canvas, rect, current);
    let c = Point { x: rect.x + 28, y: rect.center().y };
    let picture = logos.picture(&entry.picture);
    if let Some(logo) = picture {
        canvas.picture(Rect::new(rect.x + 8, rect.y + 5, LOGO, LOGO), logo, 6);
    } else if entry.folder {
        folder(canvas, c);
    } else {
        canvas.disc(c, 18, canvas.palette.disc);
        if heard == Some(Heard::All) {
            check(canvas, c);
        } else {
            let font: &Font = if number > 9 { &BOLD_14 } else { &BOLD_20 };
            let place = Rect { x: c.x - 18, w: 36, ..rect };
            let color = if current { canvas.palette.accent } else { canvas.palette.text };
            canvas.text_center(font, &format!("{number}"), place, color);
        }
    }

    let mut place = Rect { x: rect.x + 56, w: rect.w - 68, ..rect };
    let detail = detail(entry, heard, strings);
    let width = SANS_19.width(&detail);
    if width > 0 {
        let right = Rect { x: place.right() - width, w: width, ..rect };
        canvas.text_left(&SANS_19, &detail, right, canvas.palette.highlight);
        place.w -= width + 16;
    }
    let font = choose(&entry.name, place.w, &SANS_22, &SANS_19);
    canvas.text_left(font, &font.fit(&entry.name, place.w), place, canvas.palette.text);
}

/// The date of an episode and its length, or what is left of it.
fn detail(entry: &Entry, heard: Option<Heard>, strings: &Strings) -> String {
    let mut detail = String::new();
    if let Some(date) = entry.date {
        detail = format!("{:02}.{:02}.{:02}", date.day, date.month, date.year % 100);
    }
    let left = match (entry.seconds, heard) {
        (Some(seconds), Some(Heard::Until(done))) => strings.left(seconds.saturating_sub(done)),
        (Some(seconds), _) => strings.length(seconds),
        (None, Some(Heard::Until(done))) => time(done),
        (None, _) => return detail,
    };
    if !detail.is_empty() {
        detail.push_str("  ");
    }
    detail + &left
}

/// Such as `1:02:03` or `2:03`.
pub fn time(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn folder(canvas: &mut Canvas, c: Point) {
    let color = canvas.palette.highlight;
    canvas.round(Rect::new(c.x - 16, c.y - 13, 15, 10), 3, color, 255);
    canvas.round(Rect::new(c.x - 16, c.y - 9, 32, 22), 3, color, 255);
}

fn check(canvas: &mut Canvas, c: Point) {
    let at = |dx: i32, dy: i32| ((c.x + dx) as f32, (c.y + dy) as f32);
    canvas.stroke(at(-8, 0), at(-2, 7), 3.0, canvas.palette.accent);
    canvas.stroke(at(-2, 7), at(9, -6), 3.0, canvas.palette.accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::EN;

    fn entry(name: &str, folder: bool) -> Entry {
        let address = format!("{CARD}{name}");
        Entry { name: name.to_owned(), address, folder, ..Entry::default() }
    }

    #[test]
    fn folders_open_and_close() {
        let mut shelf = Shelf::new(&EN);
        shelf.open(Tab::Card, Listing::default());
        assert_eq!(shelf.wanted(), Some(CARD));
        let entries = [entry("Books", true), entry("a.mp3", false)].to_vec();
        shelf.set(CARD, Some(Listing { entries, picture: String::new() }), None);
        assert_eq!(shelf.wanted(), None);
        let row = |index| Pager::wide().place(index).center();
        assert_eq!(shelf.tap(row(1)), Tap::Play(1));
        assert_eq!(shelf.tap(row(2)), Tap::Nothing);
        assert_eq!(shelf.tap(row(0)), Tap::Nothing);
        assert_eq!(shelf.wanted(), Some("card:/Books"));
        shelf.set("card:/Books", None, None);
        assert!(shelf.listing().is_none());
        // Opened again, it tries once more.
        shelf.open(Tab::Card, Listing::default());
        assert_eq!(shelf.wanted(), Some("card:/Books"));
        assert_eq!(shelf.tap(pager::BACK.center()), Tap::Nothing);
        assert_eq!(shelf.visible().count(), 2);
        assert_eq!(shelf.tap(pager::BACK.center()), Tap::Close);
    }

    #[test]
    fn the_last_file_is_on_the_open_page() {
        let mut shelf = Shelf::new(&EN);
        shelf.open(Tab::Card, Listing::default());
        let entries: Vec<_> = (0..20).map(|n| entry(&format!("{n}"), false)).collect();
        shelf.set(CARD, Some(Listing { entries, picture: String::new() }), Some("card:/9"));
        assert_eq!(shelf.visible().next().map(|entry| entry.name.as_str()), Some("7"));
    }

    #[test]
    fn times() {
        assert_eq!((time(59), time(3600)), ("0:59".to_owned(), "1:00:00".to_owned()));
    }
}
