use crate::mono::Rgb;

use std::time::{Duration, Instant};

use ratatui::style::Color;

use crate::rextheme;
use crate::theme::{self, Theme};

pub const EVERY: Duration = Duration::from_secs(1);
pub const REX_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub theme: Option<Theme>,
    pub light: bool,
}

impl Colors {
    pub const DARK: Colors = Colors {
        theme: None,
        light: false,
    };

    fn of(theme: Theme) -> Self {
        Colors {
            theme: Some(theme),
            light: theme.is_light(),
        }
    }

    pub fn heading_color(self) -> Color {
        self.readable(|theme| theme.blue, Color::Blue, Color::LightBlue)
    }

    pub fn readable(self, slot: fn(Theme) -> Rgb, on_light: Color, on_dark: Color) -> Color {
        match self.theme {
            Some(theme) => {
                let color = slot(theme);
                let [r, g, b] = if theme::is_light(color) == self.light {
                    let ink = if self.light { [0; 3] } else { [255; 3] };
                    theme::mix(color, ink, 0.4)
                } else {
                    color
                };
                Color::Rgb(r, g, b)
            }
            None if self.light => on_light,
            None => on_dark,
        }
    }
}

#[cfg(test)]
pub(crate) const HEADING_COLOR_CASES: [(Colors, Color); 2] = [
    (Colors::DARK, Color::LightBlue),
    (
        Colors {
            theme: Some(Theme {
                background: [16; 3],
                blue: [90, 170, 230],
                red: [160, 35, 55],
                green: [35, 146, 77],
                accent: [100, 70, 140],
                magenta: [100, 70, 140],
                ansi: [None; 16],
            }),
            light: false,
        },
        Color::Rgb(90, 170, 230),
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Fixed,
    Rex { checked: Instant },
    Followed { light: bool, checked: Instant },
    Pushed {
        light: bool,
        background: Option<Rgb>,
        checked: Instant,
    },
}

impl Scheme {
    #[cfg(not(test))]
    pub fn detect() -> (Self, Colors) {
        use std::io::IsTerminal;

        if let Some(light) = theme_hint(std::env::var("LEAF_THEME").ok().as_deref()) {
            return (Scheme::Fixed, Colors { theme: None, light });
        }
        if rextheme::shown_elsewhere() && std::io::stdin().is_terminal() {
            let background = crate::viewer::query_color(11);
            let colors = pushed(background).unwrap_or_else(|| Colors {
                theme: None,
                light: crate::viewer::query_color_scheme().unwrap_or(false),
            });
            let checked = Instant::now();
            let scheme = Scheme::Pushed {
                light: colors.light,
                background,
                checked,
            };
            return (scheme, colors);
        }
        if let Some(theme) = rextheme::active() {
            let checked = Instant::now();
            return (Scheme::Rex { checked }, Colors::of(theme));
        }
        if !std::io::stdin().is_terminal() {
            return (Scheme::Fixed, Colors::DARK);
        }
        let theme = Theme::query();
        if let Some(light) = crate::viewer::query_color_scheme() {
            let checked = Instant::now();
            return (Scheme::Followed { light, checked }, Colors { theme, light });
        }
        let light = theme.map_or_else(
            || crate::viewer::query_color(11).is_some_and(crate::theme::is_light),
            Theme::is_light,
        );
        (Scheme::Fixed, Colors { theme, light })
    }

    #[cfg(test)]
    pub fn detect() -> (Self, Colors) {
        (Scheme::Fixed, Colors::DARK)
    }

    fn every(self) -> Duration {
        match self {
            Scheme::Rex { .. } => REX_EVERY,
            Scheme::Fixed | Scheme::Followed { .. } | Scheme::Pushed { .. } => EVERY,
        }
    }

    pub fn refresh(&mut self) -> Option<Colors> {
        let every = self.every();
        let checked = match self {
            Scheme::Fixed => return None,
            Scheme::Rex { checked }
            | Scheme::Followed { checked, .. }
            | Scheme::Pushed { checked, .. } => checked,
        };
        if checked.elapsed() < every {
            return None;
        }
        *checked = Instant::now();
        match self {
            Scheme::Fixed => None,
            Scheme::Pushed {
                light, background, ..
            } => {
                let now = crate::viewer::query_color(11);
                if now != *background {
                    *background = now;
                    if now.is_some() {
                        let colors = pushed(now)?;
                        *light = colors.light;
                        return Some(colors);
                    }
                }
                if now.is_none()
                    && let Some(light_now) = crate::viewer::query_color_scheme()
                    && light_now != *light
                {
                    *light = light_now;
                    return Some(Colors {
                        theme: None,
                        light: light_now,
                    });
                }
                None
            }
            Scheme::Rex { .. } => rextheme::active().map(Colors::of),
            Scheme::Followed { light, .. } => match crate::viewer::query_color_scheme() {
                Some(now) if now != *light => {
                    *light = now;
                    Some(Colors {
                        theme: Theme::query(),
                        light: now,
                    })
                }
                _ => None,
            },
        }
    }

    pub fn defer(&mut self) {
        match self {
            Scheme::Fixed | Scheme::Rex { .. } => {}
            Scheme::Followed { checked, .. } | Scheme::Pushed { checked, .. } => {
                *checked = Instant::now();
            }
        }
    }

    pub fn asks_terminal(self) -> bool {
        matches!(self, Scheme::Followed { .. } | Scheme::Pushed { .. })
    }

    pub fn due(self) -> Option<Duration> {
        match self {
            Scheme::Fixed => None,
            Scheme::Rex { checked }
            | Scheme::Followed { checked, .. }
            | Scheme::Pushed { checked, .. } => {
                Some(self.every().saturating_sub(checked.elapsed()))
            }
        }
    }
}

fn pushed(background: Option<Rgb>) -> Option<Colors> {
    let background = background?;
    Some(match Theme::query() {
        Some(theme) => Colors::of(theme),
        None => Colors {
            theme: None,
            light: theme::is_light(background),
        },
    })
}

fn theme_hint(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "light" => Some(true),
        "dark" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_set_the_theme_and_schemes_wait_their_turn() {
        assert_eq!(theme_hint(Some("Light")), Some(true));
        assert_eq!(theme_hint(Some("dark")), Some(false));
        assert_eq!(theme_hint(Some("solarized")), None);
        assert_eq!(theme_hint(None), None);
        assert_eq!(Scheme::Fixed.due(), None);
        let mut fixed = Scheme::Fixed;
        assert_eq!(fixed.refresh(), None);
        let mut followed = Scheme::Followed {
            light: true,
            checked: Instant::now(),
        };
        assert!(followed.due().is_some_and(|wait| wait <= EVERY));
        assert_eq!(followed.refresh(), None);
        let mut rex = Scheme::Rex {
            checked: Instant::now(),
        };
        assert!(rex.due().is_some_and(|wait| wait <= REX_EVERY));
        assert_eq!(rex.refresh(), None);
        let mut pushed = Scheme::Pushed {
            light: false,
            background: None,
            checked: Instant::now(),
        };
        assert!(pushed.asks_terminal());
        assert!(pushed.due().is_some_and(|wait| wait <= EVERY));
        assert_eq!(pushed.refresh(), None);
        let long_ago = Instant::now().checked_sub(EVERY * 2).unwrap();
        let mut overdue = Scheme::Pushed {
            light: false,
            background: None,
            checked: long_ago,
        };
        assert_eq!(overdue.due(), Some(Duration::ZERO));
        overdue.defer();
        assert!(overdue.due().is_some_and(|wait| wait > EVERY / 2));
        let mut rex = Scheme::Rex { checked: long_ago };
        rex.defer();
        assert_eq!(rex.due(), Some(Duration::ZERO));
    }
}
