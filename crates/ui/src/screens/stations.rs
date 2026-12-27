//! The station list, whole or only the favorites.

use alloc::{string::ToString, vec::Vec};

use crate::{
    canvas::Canvas,
    color::Color,
    font::{BOLD_14, BOLD_20, Font, SANS_19, SANS_22, choose},
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    picture::Logos,
    playlist::Station,
    screens::pager::{self, CELLS, CLOCK, Minute, PAGE, Pager, Tab},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Nothing,
    Back,
    Tab(Tab),
    /// 1 is the first station.
    Station(u16),
}

/// Switches between all stations and the favorites.
const FAVORITES: Rect = Rect::new(682, 408, 106, 58);
const MARK: i32 = 24;
const LOGO: i32 = Logos::SIZE as i32;

pub struct Stations {
    strings: &'static Strings,
    pager: Pager,
    favorites: bool,
    shown: Option<Shown>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    revision: u32,
    favorites: bool,
    page: usize,
    current: Option<u16>,
    /// The last logo that was there.
    logo: u32,
    minute: Minute,
}

impl Stations {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, pager: Pager::two_columns(), favorites: false, shown: None }
    }

    /// Opens the page with the current station.
    pub fn open(&mut self, stations: &[Station], current: Option<u16>) {
        self.find(stations, current);
        self.shown = None;
    }

    fn find(&mut self, stations: &[Station], current: Option<u16>) {
        let numbers = self.numbers(stations);
        self.pager.open(numbers.iter().position(|&number| Some(number) == current));
    }

    /// The stations in the list; 1 is the first one of all.
    fn numbers(&self, stations: &[Station]) -> Vec<u16> {
        (1..).zip(stations).filter(|(_, s)| s.favorite || !self.favorites).map(|(n, _)| n).collect()
    }

    pub fn next_page(&mut self, stations: &[Station]) {
        self.pager.next(self.numbers(stations).len());
    }

    pub fn previous_page(&mut self, stations: &[Station]) {
        self.pager.previous(self.numbers(stations).len());
    }

    /// The stations on the open page.
    pub fn visible<'a>(&self, stations: &'a [Station]) -> impl Iterator<Item = &'a Station> {
        let per_page = self.pager.per_page();
        let numbers = self.numbers(stations).into_iter().skip(self.pager.page() * per_page);
        numbers.take(per_page).map(|number| &stations[usize::from(number) - 1])
    }

    pub fn tap(&mut self, p: Point, stations: &[Station], current: Option<u16>) -> Tap {
        if let Some(tab) = Tab::at(p) {
            return Tap::Tab(tab);
        }
        if FAVORITES.contains(p) {
            self.favorites = !self.favorites;
            self.find(stations, current);
            return Tap::Nothing;
        }
        let numbers = self.numbers(stations);
        match self.pager.tap(p, numbers.len()) {
            pager::Tap::Nothing => Tap::Nothing,
            pager::Tap::Back => Tap::Back,
            pager::Tap::Item(index) => Tap::Station(numbers[index]),
        }
    }

    /// `revision` tells one state of the list from another.
    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        (stations, revision, logos): (&[Station], u32, &Logos),
        current: Option<u16>,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let numbers = self.numbers(stations);
        self.pager.limit(numbers.len());
        let (page, favorites) = (self.pager.page(), self.favorites);
        let next = Shown { revision, favorites, page, current, logo: logos.serial(), minute };
        let last = self.shown.replace(next);
        if last == Some(next) {
            return Ok(());
        }
        let draw = |canvas: &mut Canvas| self.draw(canvas, (stations, logos), &numbers, &next);
        let same_list = |last: &Shown| (last.revision, last.favorites) == (revision, favorites);
        let Some(last) = last.filter(same_list) else { return painter.paint(Rect::SCREEN, draw) };
        if last.minute != next.minute {
            painter.paint(CLOCK, draw)?;
        }
        if last.page != next.page {
            painter.paint(CELLS, draw)?;
            painter.paint(PAGE, draw)?;
            return Ok(());
        }
        let per_page = self.pager.per_page();
        let page = numbers.iter().skip(page * per_page).take(per_page);
        for (index, &number) in page.enumerate() {
            let is_current = |shown: &Shown| shown.current == Some(number);
            let logo = &stations[usize::from(number) - 1].logo;
            if is_current(&last) != is_current(&next) || logos.is_newer(logo, last.logo) {
                painter.paint(self.pager.place(index).grow(4), draw)?;
            }
        }
        Ok(())
    }

    fn draw(
        &self,
        canvas: &mut Canvas,
        (stations, logos): (&[Station], &Logos),
        numbers: &[u16],
        shown: &Shown,
    ) {
        pager::draw_tabs(canvas, self.strings, Tab::Stations);
        self.pager.draw_buttons(canvas, self.strings, shown.minute, numbers.len());
        pager::panel(canvas, FAVORITES, 14);
        let center = FAVORITES.center();
        if shown.favorites {
            canvas.star(center, 20, canvas.palette.accent);
        } else {
            canvas.star(center, 20, canvas.palette.text);
            canvas.star(center, 14, canvas.palette.panel);
        }
        if numbers.is_empty() && shown.favorites {
            let place = pager::cell(0, 0);
            let text = self.strings.no_favorites;
            canvas.text_left(&SANS_19, text, Rect { w: CELLS.w, ..place }, canvas.palette.text);
        }

        let per_page = self.pager.per_page();
        let first = shown.page * per_page;
        for (index, &number) in numbers.iter().skip(first).take(per_page).enumerate() {
            let station = &stations[usize::from(number) - 1];
            let current = shown.current == Some(number);
            draw_station(canvas, self.pager.place(index), number, (station, logos), current);
        }
    }
}

fn draw_station(
    canvas: &mut Canvas,
    rect: Rect,
    number: u16,
    (station, logos): (&Station, &Logos),
    current: bool,
) {
    if !canvas.touches(rect.grow(4)) {
        return;
    }
    pager::draw_cell(canvas, rect, current);
    let disc = Point { x: rect.x + 28, y: rect.center().y };
    canvas.disc(disc, 18, canvas.palette.disc);
    // Two digits have to fit into the disc.
    let font: &Font = if number > 9 { &BOLD_14 } else { &BOLD_20 };
    let color: Color = if current { canvas.palette.accent } else { canvas.palette.text };
    let box_of_number = Rect { x: disc.x - 18, w: 36, ..rect };
    canvas.text_center(font, &number.to_string(), box_of_number, color);

    let mut place = Rect { x: rect.x + 56, w: rect.w - 68, ..rect };
    if let Some(logo) = logos.picture(&station.logo) {
        canvas.picture(Rect::new(rect.right() - LOGO - 6, rect.y + 5, LOGO, LOGO), logo, 6);
        place.w -= LOGO + 2;
    }
    if station.favorite {
        place.w -= MARK;
        let center = Point { x: place.right() + MARK / 2, y: disc.y };
        canvas.star(center, 11, canvas.palette.accent);
    }
    let name = &station.name;
    let font = choose(name, place.w, &SANS_22, &SANS_19);
    canvas.text_left(font, &font.fit(name, place.w), place, canvas.palette.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{l10n::EN, playlist};

    fn stations() -> Vec<Station> {
        let mut stations = playlist::parse(playlist::DEFAULT);
        stations.truncate(20);
        stations
    }

    #[test]
    fn stations_are_counted_from_one() {
        let (stations, mut list) = (stations(), Stations::new(&EN));
        list.open(&stations, Some(16));
        assert_eq!(list.tap(pager::cell(0, 0).center(), &stations, None), Tap::Station(15));
        assert_eq!(list.tap(pager::cell(0, 6).center(), &stations, None), Tap::Nothing);
        assert_eq!(list.tap(pager::BACK.center(), &stations, None), Tap::Back);
    }

    #[test]
    fn favorites_keep_their_numbers() {
        let (mut stations, mut list) = (stations(), Stations::new(&EN));
        stations[3].favorite = true;
        stations[17].favorite = true;
        list.open(&stations, Some(18));
        assert_eq!(list.tap(FAVORITES.center(), &stations, Some(18)), Tap::Nothing);
        assert_eq!(list.tap(pager::cell(0, 0).center(), &stations, None), Tap::Station(4));
        assert_eq!(list.tap(pager::cell(0, 1).center(), &stations, None), Tap::Station(18));
        assert_eq!(list.tap(pager::cell(0, 2).center(), &stations, None), Tap::Nothing);
    }
}
