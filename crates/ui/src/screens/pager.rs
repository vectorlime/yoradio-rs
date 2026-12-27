//! What the screens with a list share: the title, the clock, the buttons at the side and the
//! cells, in two columns and on pages.

use alloc::format;

use crate::{
    canvas::Canvas,
    font::{BOLD_14, BOLD_20, BOLD_24, BOLD_27, Font, choose},
    geometry::{Point, Rect},
    l10n::Strings,
};

pub const BACK: Rect = Rect::new(682, 64, 106, 70);
pub const UP: Rect = Rect::new(682, 160, 106, 92);
pub const DOWN: Rect = Rect::new(682, 308, 106, 92);
/// The number of the page.
pub const PAGE: Rect = Rect::new(682, 262, 106, 36);
pub const CLOCK: Rect = Rect::new(628, 8, 160, 46);
/// All cells with the glow around them.
pub const CELLS: Rect = Rect::new(0, 58, 676, 410);
/// The place of the icon in front of the title.
pub const ICON: Point = Point { x: 48, y: 30 };
pub const TITLE: Rect = Rect::new(96, 6, 528, 50);
/// Beside the arrow on the button.
const BACK_LABEL: Rect = Rect::new(BACK.x + 24, BACK.y, BACK.w - 32, BACK.h);
const ROWS: usize = 7;

pub const fn cell(column: i32, row: i32) -> Rect {
    Rect::new(12 + column * 334, 66 + row * 57, 324, 50)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Nothing,
    Back,
    /// 0 is the first item of the list.
    Item(usize),
}

/// The lists that can be reached from each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Stations,
    Podcasts,
    Card,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Stations, Self::Podcasts, Self::Card];

    pub const fn place(self) -> Rect {
        Rect::new(12 + self as i32 * 204, 8, 196, 46)
    }

    /// The one under the finger.
    pub fn at(p: Point) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.place().contains(p))
    }
}

/// The tabs in place of a title.
pub fn draw_tabs(canvas: &mut Canvas, strings: &Strings, open: Tab) {
    for tab in Tab::ALL {
        let place = tab.place();
        draw_cell(canvas, place, tab == open);
        let label = strings.tab(tab);
        let font = choose(label, place.w - 16, &BOLD_24, &BOLD_20);
        canvas.text_center(font, label, place, canvas.palette.text);
    }
}

/// A title without an icon, as long as there is room for it.
pub fn draw_title(canvas: &mut Canvas, title: &str) {
    let place = Rect { x: 16, w: TITLE.right() - 16, ..TITLE };
    let font = choose(title, place.w, &BOLD_27, &BOLD_20);
    canvas.text_left(font, &font.fit(title, place.w), place, canvas.palette.text);
}

/// The hour and the minute.
pub type Minute = Option<(u8, u8)>;

pub struct Pager {
    page: usize,
    /// Rows above the list that are not a part of it.
    skipped: usize,
    columns: usize,
}

impl Pager {
    pub const fn new(skipped: usize) -> Self {
        Self { page: 0, skipped, columns: 2 }
    }

    /// With one column instead of two.
    pub const fn wide() -> Self {
        Self { page: 0, skipped: 0, columns: 1 }
    }

    pub const fn page(&self) -> usize {
        self.page
    }

    pub const fn per_page(&self) -> usize {
        (ROWS - self.skipped) * self.columns
    }

    /// The items of the page.
    pub fn shown<'a, T>(&self, items: &'a [T]) -> &'a [T] {
        items.chunks(self.per_page()).nth(self.page).unwrap_or_default()
    }

    fn pages(&self, count: usize) -> usize {
        count.div_ceil(self.per_page()).max(1)
    }

    /// The place of an item, 0 is the first one of the page.
    pub const fn place(&self, index: usize) -> Rect {
        let rows = ROWS - self.skipped;
        let cell = cell((index / rows) as i32, (index % rows + self.skipped) as i32);
        if self.columns == 1 { Rect { w: 658, ..cell } } else { cell }
    }

    /// Opens the page with this item.
    pub fn open(&mut self, item: Option<usize>) {
        self.page = item.unwrap_or(0) / self.per_page();
    }

    /// The first page follows the last one.
    pub fn next(&mut self, count: usize) {
        self.page = (self.page + 1) % self.pages(count);
    }

    pub fn previous(&mut self, count: usize) {
        self.page = (self.page + self.pages(count) - 1) % self.pages(count);
    }

    /// Back to the last page when the list is shorter now.
    pub fn limit(&mut self, count: usize) {
        self.page = self.page.min(self.pages(count) - 1);
    }

    pub fn tap(&mut self, p: Point, count: usize) -> Tap {
        if BACK.contains(p) {
            return Tap::Back;
        }
        if UP.contains(p) {
            self.previous(count);
        } else if DOWN.contains(p) {
            self.next(count);
        } else if let Some(index) = (0..self.per_page()).find(|&i| self.place(i).contains(p)) {
            let item = self.page * self.per_page() + index;
            if item < count {
                return Tap::Item(item);
            }
        }
        Tap::Nothing
    }

    /// Everything but the icon and the cells.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        strings: &Strings,
        title: &str,
        minute: Minute,
        count: usize,
    ) {
        canvas.text_left(&BOLD_27, title, TITLE, canvas.palette.text);
        self.draw_buttons(canvas, strings, minute, count);
    }

    /// The clock and the buttons at the side.
    pub fn draw_buttons(
        &self,
        canvas: &mut Canvas,
        strings: &Strings,
        minute: Minute,
        count: usize,
    ) {
        draw_clock(canvas, minute);

        panel(canvas, BACK, 14);
        let (x, y) = (BACK.x + 8, BACK.center().y);
        for d in 0..3 {
            canvas.line(
                Point { x: x + 10 + d, y: y - 13 },
                Point { x: x + d, y },
                canvas.palette.text,
            );
            canvas.line(
                Point { x: x + d, y },
                Point { x: x + 10 + d, y: y + 13 },
                canvas.palette.text,
            );
        }
        let font = choose(strings.back, BACK_LABEL.w, &BOLD_20, &BOLD_14);
        canvas.text_center(font, strings.back, BACK_LABEL, canvas.palette.text);

        if self.pages(count) == 1 {
            return;
        }
        arrow_button(canvas, UP, -1);
        arrow_button(canvas, DOWN, 1);
        let page = format!("{} / {}", self.page + 1, self.pages(count));
        canvas.text_center(page_font(&page), &page, PAGE, canvas.palette.highlight);
    }
}

/// The largest font with which the number of the page fits into its place.
fn page_font(page: &str) -> &'static Font {
    let large = [&BOLD_24, &BOLD_20].into_iter().find(|font| font.width(page) <= PAGE.w);
    large.unwrap_or(&BOLD_14)
}

pub fn panel(canvas: &mut Canvas, rect: Rect, radius: i32) {
    canvas.glass(rect, radius, canvas.palette.edge, 255);
    canvas.glass(rect.grow(-1), radius - 1, canvas.palette.panel, 190);
}

/// The background of a cell; `current` makes it glow.
pub fn draw_cell(canvas: &mut Canvas, rect: Rect, current: bool) {
    if current {
        canvas.glass(rect.grow(4), 15, canvas.palette.accent, 50);
        canvas.glass(rect.grow(2), 13, canvas.palette.accent, 120);
        canvas.glass(rect, 11, canvas.palette.accent, 255);
        canvas.glass(rect.grow(-2), 9, canvas.palette.accent_dark, 150);
    } else {
        panel(canvas, rect, 11);
    }
}

fn arrow_button(canvas: &mut Canvas, rect: Rect, direction: i32) {
    panel(canvas, rect, 14);
    let c = rect.center();
    let at = |dx, dy| Point { x: c.x + dx, y: c.y + dy * direction };
    canvas.triangle([at(0, 22), at(-34, -18), at(34, -18)], canvas.palette.arrow_edge);
    canvas.triangle([at(0, 22), at(-26, -13), at(26, -13)], canvas.palette.arrow);
}

fn draw_clock(canvas: &mut Canvas, minute: Minute) {
    let Some((hour, minute)) = minute else { return };
    let text = format!("{hour:02}:{minute:02}");
    let place = Rect { x: CLOCK.right() - BOLD_27.width(&text), ..CLOCK };
    let c = Point { x: place.x - 26, y: CLOCK.center().y };
    for radius in [13.0, 13.5, 14.0, 14.5, 15.0] {
        canvas.arc(c, (radius, radius), (0, 359), 1, canvas.palette.text);
    }
    canvas.fill(Rect::new(c.x - 1, c.y - 9, 3, 10), canvas.palette.text);
    canvas.fill(Rect::new(c.x - 1, c.y - 1, 8, 3), canvas.palette.text);
    canvas.text_left(&BOLD_27, &text, place, canvas.palette.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::Language;

    #[test]
    fn pages_go_round() {
        let mut pager = Pager::new(0);
        pager.open(Some(14));
        assert_eq!(pager.page(), 1);
        pager.next(20);
        assert_eq!(pager.page(), 0);
        pager.previous(20);
        assert_eq!(pager.page(), 1);
        pager.next(0);
        assert_eq!(pager.page(), 0);
    }

    #[test]
    fn taps_find_the_item() {
        let mut pager = Pager::new(0);
        pager.open(Some(15));
        assert_eq!(pager.tap(cell(0, 0).center(), 20), Tap::Item(14));
        assert_eq!(pager.tap(cell(0, 5).center(), 20), Tap::Item(19));
        assert_eq!(pager.tap(cell(0, 6).center(), 20), Tap::Nothing);
        assert_eq!(pager.tap(BACK.center(), 20), Tap::Back);
        assert_eq!(pager.tap(UP.center(), 20), Tap::Nothing);
        assert_eq!(pager.page(), 0);
    }

    #[test]
    fn the_clock_and_the_button_have_room() {
        let clock = BOLD_27.width("00:00");
        // The icon has a radius of 15 and stands 26 before the text.
        assert!(clock + 26 + 15 <= CLOCK.w, "{clock}");
        for language in Language::ALL {
            let label = BOLD_14.width(language.strings().back);
            assert!(label <= BACK_LABEL.w, "{language:?}: {label}");
            for tab in Tab::ALL {
                let label = BOLD_20.width(language.strings().tab(tab));
                assert!(label <= tab.place().w - 16, "{language:?}: {label}");
            }
        }
    }

    #[test]
    fn the_number_of_the_page_has_room() {
        for page in ["1 / 5", "10 / 11", "72 / 72", "888 / 888"] {
            assert!(page_font(page).width(page) <= PAGE.w, "{page}");
        }
    }

    #[test]
    fn skipped_rows_are_not_items() {
        let mut pager = Pager::new(2);
        assert_eq!(pager.tap(cell(0, 1).center(), 20), Tap::Nothing);
        assert_eq!(pager.tap(cell(0, 2).center(), 20), Tap::Item(0));
        assert_eq!(pager.tap(cell(1, 6).center(), 20), Tap::Item(9));
    }
}
