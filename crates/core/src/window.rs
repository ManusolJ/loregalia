use crate::{Database, Result, settings};

const WINDOW_KEY: &str = "window";
const MAXIMIZED: &str = "maximized";
const WINDOWED: &str = "windowed";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub area: Area,
    pub maximized: bool,
    pub display: Option<u128>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub area: Area,
    pub id: Option<u128>,
}

impl Area {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

impl Placement {
    pub fn key(&self) -> String {
        let state = if self.maximized { MAXIMIZED } else { WINDOWED };
        let Area {
            x,
            y,
            width,
            height,
        } = self.area;
        let display = self
            .display
            .map(|id| format!(" {id:x}"))
            .unwrap_or_default();
        format!("{state} {x} {y} {width} {height}{display}")
    }

    pub fn from_key(value: &str) -> Option<Self> {
        let mut parts = value.split_whitespace();
        let maximized = match parts.next()? {
            MAXIMIZED => true,
            WINDOWED => false,
            _ => return None,
        };
        let mut number = || {
            let number = parts.next()?.parse::<f32>().ok()?;
            number.is_finite().then_some(number)
        };
        let area = Area {
            x: number()?,
            y: number()?,
            width: number()?,
            height: number()?,
        };
        let display = match parts.next() {
            Some(id) => Some(u128::from_str_radix(id, 16).ok()?),
            None => None,
        };
        let valid = area.width > 0.0 && area.height > 0.0 && parts.next().is_none();

        valid.then_some(Self {
            area,
            maximized,
            display,
        })
    }

    pub fn display_among(&self, displays: &[Display]) -> Option<usize> {
        let centre_x = self.area.x + self.area.width / 2.0;
        let centre_y = self.area.y + self.area.height / 2.0;
        let holding = |index: &usize| {
            displays
                .get(*index)
                .is_some_and(|display| display.area.contains(centre_x, centre_y))
        };
        let same = displays
            .iter()
            .position(|display| self.display.is_some() && display.id == self.display)
            .filter(holding);

        same.or_else(|| (0..displays.len()).find(holding))
    }
}

pub fn placement(database: &Database) -> Result<Option<Placement>> {
    Ok(settings::get(database, WINDOW_KEY)?.and_then(|value| Placement::from_key(&value)))
}

pub fn set_placement(database: &Database, placement: Placement) -> Result<()> {
    settings::set(database, WINDOW_KEY, &placement.key())
}

#[cfg(test)]
mod tests {
    use super::{Area, Display, Placement, placement, set_placement};
    use crate::Database;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn windowed(x: f32, y: f32) -> Placement {
        Placement {
            area: area(x, y, 1280.0, 800.0),
            maximized: false,
            display: None,
        }
    }

    fn display(id: u128, area: Area) -> Display {
        Display { area, id: Some(id) }
    }

    #[test]
    fn overlapping_displays_are_told_apart_by_their_identity() {
        let displays = [
            display(1, area(0.0, 0.0, 1920.0, 1080.0)),
            display(2, area(960.0, 0.0, 1920.0, 1080.0)),
        ];
        let on = |id| Placement {
            display: Some(id),
            ..windowed(960.0, 100.0)
        };

        assert_eq!(on(1).display_among(&displays), Some(0));
        assert_eq!(on(2).display_among(&displays), Some(1));
        assert_eq!(on(3).display_among(&displays), Some(0));
        assert_eq!(windowed(960.0, 100.0).display_among(&displays), Some(0));
    }

    #[test]
    fn a_window_saved_by_an_older_version_still_opens() {
        assert_eq!(
            Placement::from_key("windowed 120 60 1280 800"),
            Some(windowed(120.0, 60.0))
        );
    }

    #[test]
    fn a_fresh_library_has_no_saved_window() {
        let database = Database::open_in_memory().unwrap();

        assert_eq!(placement(&database).unwrap(), None);
    }

    #[test]
    fn a_maximized_window_and_its_restore_size_round_trip() {
        let database = Database::open_in_memory().unwrap();
        let saved = Placement {
            area: area(-1700.5, 40.0, 1500.0, 900.25),
            maximized: true,
            display: Some(0xa1b2_c3d4),
        };

        set_placement(&database, saved).unwrap();

        assert_eq!(placement(&database).unwrap(), Some(saved));
    }

    #[test]
    fn a_windowed_window_round_trips_and_replaces_the_last_one() {
        let database = Database::open_in_memory().unwrap();

        set_placement(
            &database,
            Placement {
                area: area(0.0, 0.0, 1000.0, 700.0),
                maximized: true,
                display: None,
            },
        )
        .unwrap();
        set_placement(&database, windowed(120.0, 60.0)).unwrap();

        assert_eq!(placement(&database).unwrap(), Some(windowed(120.0, 60.0)));
    }

    #[test]
    fn unreadable_saved_windows_are_ignored() {
        for value in [
            "",
            "maximized",
            "maximized 1 2 3",
            "maximized 1 2 3 4 5 6",
            "maximized 1 2 3 4 display",
            "sideways 0 0 1280 800",
            "windowed 0 0 wide 800",
            "windowed 0 0 0 800",
            "windowed 0 0 1280 -800",
            "windowed NaN 0 1280 800",
            "windowed 0 0 inf 800",
        ] {
            assert_eq!(Placement::from_key(value), None, "{value:?}");
        }
    }

    #[test]
    fn a_window_reopens_on_the_display_that_holds_its_centre() {
        let displays = [
            display(1, area(0.0, 0.0, 1920.0, 1080.0)),
            display(2, area(1920.0, 0.0, 2560.0, 1440.0)),
        ];

        assert_eq!(windowed(100.0, 100.0).display_among(&displays), Some(0));
        assert_eq!(windowed(2400.0, 200.0).display_among(&displays), Some(1));
        assert_eq!(windowed(1500.0, 100.0).display_among(&displays), Some(1));
    }

    #[test]
    fn a_window_whose_display_is_gone_has_no_display() {
        let displays = [display(1, area(0.0, 0.0, 1920.0, 1080.0))];

        assert_eq!(windowed(2400.0, 200.0).display_among(&displays), None);
        assert_eq!(windowed(-2000.0, 100.0).display_among(&displays), None);
        assert_eq!(windowed(100.0, 100.0).display_among(&[]), None);
    }
}
