use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;
use unicode_width::UnicodeWidthStr;

pub trait Action: Copy + Eq + 'static {
    const VIEW: &'static str;
    const WHERE: &'static str = "";
    const TABLE: &'static [(&'static str, Self, &'static [&'static str])];
    const ABOUT: &'static [&'static str] = &[];
}

macro_rules! actions {
    (
        $(#[$meta:meta])*
        pub enum $name:ident in $view:literal, $where:literal {
            $($variant:ident = $key:literal [$($chord:literal),* $(,)?] $about:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $crate::keymap::Action for $name {
            const VIEW: &'static str = $view;
            const WHERE: &'static str = $where;
            const TABLE: &'static [(&'static str, Self, &'static [&'static str])] =
                &[$(($key, $name::$variant, &[$($chord),*])),+];
            const ABOUT: &'static [&'static str] = &[$($about),+];
        }
    };
}

pub(crate) use actions;

pub fn defaults_toml<A: Action>() -> String {
    let mut out = format!("# {}\n[keys.{}]\n", A::WHERE, A::VIEW);
    for (i, (name, _, keys)) in A::TABLE.iter().enumerate() {
        let keys: Vec<String> = keys.iter().map(|key| format!("{key:?}")).collect();
        let line = format!("{name} = [{}]", keys.join(", "));
        match A::ABOUT.get(i) {
            Some(about) => out.push_str(&format!("{line:<44} # {about}\n")),
            None => out.push_str(&format!("{line}\n")),
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    code: KeyCode,
    mods: KeyModifiers,
}

const HELD: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::ALT);

impl Chord {
    pub fn parse(text: &str) -> Result<Chord, String> {
        let bad = |why: &str| format!("`{text}` is not a key: {why}");
        if text.is_empty() {
            return Err(bad("it is empty"));
        }
        let (mods_text, key) = match text.strip_suffix('+') {
            Some("") => (None, "+"),
            Some(rest) if rest.ends_with('+') => (rest.strip_suffix('+'), "+"),
            _ => match text.rsplit_once('+') {
                Some((mods, key)) => (Some(mods), key),
                None => (None, text),
            },
        };
        let mut mods = KeyModifiers::NONE;
        for name in mods_text.into_iter().flat_map(|mods| mods.split('+')) {
            mods |= match name.to_ascii_lowercase().as_str() {
                "" => return Err(bad("a `+` stands between two names, as in ctrl+d")),
                "ctrl" | "control" => KeyModifiers::CONTROL,
                "alt" | "option" | "opt" | "meta" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                other => {
                    return Err(bad(&format!(
                        "`{other}` is not a modifier; use ctrl, alt or shift"
                    )));
                }
            };
        }
        let mut chars = key.chars();
        let code = match (chars.next(), chars.next()) {
            (Some(c), None) => KeyCode::Char(c),
            _ => match key.to_ascii_lowercase().as_str() {
                "space" => KeyCode::Char(' '),
                "enter" | "return" => KeyCode::Enter,
                "esc" | "escape" => KeyCode::Esc,
                "tab" => KeyCode::Tab,
                "backtab" => KeyCode::BackTab,
                "backspace" => KeyCode::Backspace,
                "delete" | "del" => KeyCode::Delete,
                "insert" => KeyCode::Insert,
                "up" => KeyCode::Up,
                "down" => KeyCode::Down,
                "left" => KeyCode::Left,
                "right" => KeyCode::Right,
                "home" => KeyCode::Home,
                "end" => KeyCode::End,
                "pageup" | "pgup" => KeyCode::PageUp,
                "pagedown" | "pgdn" => KeyCode::PageDown,
                name => match name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                    Some(n @ 1..=12) => KeyCode::F(n),
                    _ => {
                        return Err(bad(
                            "name one character, or space, enter, esc, tab, backspace, delete, \
                             insert, up, down, left, right, home, end, pageup, pagedown or f1–f12",
                        ));
                    }
                },
            },
        };
        Ok(Chord::new(code, mods))
    }

    fn new(code: KeyCode, mods: KeyModifiers) -> Chord {
        let shift = mods.contains(KeyModifiers::SHIFT);
        let code = match code {
            KeyCode::Char(c) if shift => KeyCode::Char(c.to_ascii_uppercase()),
            KeyCode::Tab if shift => KeyCode::BackTab,
            code => code,
        };
        let mods = match code {
            KeyCode::Char(c) if c.is_alphabetic() => mods & HELD,
            KeyCode::BackTab => mods & HELD,
            _ => mods & (HELD | KeyModifiers::SHIFT),
        };
        Chord { code, mods }
    }

    fn of(key: &KeyEvent) -> Chord {
        Chord::new(key.code, key.modifiers)
    }

    pub fn matches(self, key: &KeyEvent) -> bool {
        Chord::of(key) == self
    }

    pub fn label(self) -> String {
        let mut label = String::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            label.push('^');
        }
        if self.mods.contains(KeyModifiers::ALT) {
            label.push('⌥');
        }
        if self.mods.contains(KeyModifiers::SHIFT) {
            label.push('⇧');
        }
        match self.code {
            KeyCode::Char(' ') => label.push_str("space"),
            KeyCode::Char(c) => label.push(c),
            KeyCode::Enter => label.push_str("enter"),
            KeyCode::Esc => label.push_str("esc"),
            KeyCode::Tab => label.push_str("tab"),
            KeyCode::BackTab => label.push_str("⇧tab"),
            KeyCode::Backspace => label.push_str("backspace"),
            KeyCode::Delete => label.push_str("delete"),
            KeyCode::Insert => label.push_str("insert"),
            KeyCode::Up => label.push('↑'),
            KeyCode::Down => label.push('↓'),
            KeyCode::Left => label.push('←'),
            KeyCode::Right => label.push('→'),
            KeyCode::Home => label.push_str("home"),
            KeyCode::End => label.push_str("end"),
            KeyCode::PageUp => label.push_str("pgup"),
            KeyCode::PageDown => label.push_str("pgdn"),
            KeyCode::F(n) => label.push_str(&format!("f{n}")),
            _ => label.push('?'),
        }
        label
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Layout {
    places: Vec<(char, char)>,
}

impl Layout {
    pub fn with(rows: &BTreeMap<String, String>) -> Result<Self, String> {
        let mut places: Vec<(char, char)> = Vec::new();
        for (typed, latin) in rows {
            let (count, keys) = (typed.chars().count(), latin.chars().count());
            if count != keys {
                return Err(format!(
                    "keys.layout: `{typed}` has {count} characters and `{latin}` has {keys}. Give each typed character the key in its place."
                ));
            }
            for (typed, latin) in typed.chars().zip(latin.chars()) {
                match places.iter().find(|(known, _)| *known == typed) {
                    Some((_, other)) if *other != latin => {
                        return Err(format!(
                            "keys.layout: `{typed}` stands for both `{other}` and `{latin}`. Give it one key."
                        ));
                    }
                    Some(_) => {}
                    None => places.push((typed, latin)),
                }
            }
        }
        let mut capitals: Vec<(char, char)> = Vec::new();
        for &(typed, latin) in &places {
            let mut upper = typed.to_uppercase();
            let capital = match (upper.next(), upper.next()) {
                (Some(capital), None) if capital != typed => capital,
                _ => continue,
            };
            if places.iter().any(|(known, _)| *known == capital) {
                continue;
            }
            let key = shifted(latin);
            match capitals.iter().find(|(known, _)| *known == capital) {
                Some((_, other)) if *other != key => {
                    return Err(format!(
                        "keys.layout: `{capital}` is the capital of two letters, so it stands for both `{other}` and `{key}`. Add a row that gives `{capital}` one key."
                    ));
                }
                Some(_) => {}
                None => capitals.push((capital, key)),
            }
        }
        places.extend(capitals);
        Ok(Layout { places })
    }

    fn latin(&self, typed: char) -> Option<char> {
        self.places
            .iter()
            .find(|(known, _)| *known == typed)
            .map(|(_, latin)| *latin)
    }
}

fn shifted(key: char) -> char {
    const PLAIN: &str = "`1234567890-=[]\\;',./";
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    match PLAIN.chars().position(|plain| plain == key) {
        Some(at) => SHIFTED.chars().nth(at).unwrap_or(key),
        None => key.to_ascii_uppercase(),
    }
}

impl<'de> Deserialize<'de> for Layout {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let rows = BTreeMap::<String, String>::deserialize(deserializer)?;
        Layout::with(&rows).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap<A> {
    bindings: Vec<(A, Vec<Chord>)>,
    layout: Layout,
}

impl<A: Action> Default for Keymap<A> {
    fn default() -> Self {
        let bindings = A::TABLE
            .iter()
            .map(|(_, action, keys)| {
                let chords = keys
                    .iter()
                    .map(|key| match Chord::parse(key) {
                        Ok(chord) => chord,
                        Err(why) => panic!("a default key of keys.{}: {why}", A::VIEW),
                    })
                    .collect();
                (*action, chords)
            })
            .collect();
        Keymap {
            bindings,
            layout: Layout::default(),
        }
    }
}

impl<A: Action> Keymap<A> {
    pub fn with(overrides: &BTreeMap<String, Keys>) -> Result<Self, String> {
        let view = A::VIEW;
        let mut chosen: Vec<(A, &str, Vec<Chord>)> = Vec::new();
        for (name, keys) in overrides {
            let Some((_, action, _)) = A::TABLE.iter().find(|(known, _, _)| known == name) else {
                let names: Vec<&str> = A::TABLE.iter().map(|(name, _, _)| *name).collect();
                return Err(format!(
                    "keys.{view} has no action `{name}`. The actions are: {}.",
                    names.join(", ")
                ));
            };
            let chords = keys
                .list()
                .iter()
                .map(|key| Chord::parse(key).map_err(|why| format!("keys.{view}.{name}: {why}")))
                .collect::<Result<Vec<_>, _>>()?;
            chosen.push((*action, name, chords));
        }
        let defaults = Keymap::<A>::default();
        let default_of = |action: A, chord: &Chord| {
            defaults
                .bindings
                .iter()
                .any(|(mine, chords)| *mine == action && chords.contains(chord))
        };
        for (i, (action, name, chords)) in chosen.iter().enumerate() {
            for (theirs_action, other, theirs) in &chosen[i + 1..] {
                let clash = chords.iter().find(|chord| {
                    theirs.contains(chord)
                        && !(default_of(*action, chord) && default_of(*theirs_action, chord))
                });
                if let Some(chord) = clash {
                    return Err(format!(
                        "keys.{view}: `{}` is bound to both `{name}` and `{other}`. Give it to one of them.",
                        chord.label()
                    ));
                }
            }
        }
        let taken: Vec<Chord> = chosen
            .iter()
            .flat_map(|(action, _, chords)| {
                chords
                    .iter()
                    .filter(|chord| !default_of(*action, chord))
                    .copied()
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut keymap = defaults.clone();
        for (action, chords) in &mut keymap.bindings {
            match chosen.iter().find(|(mine, _, _)| mine == action) {
                Some((_, _, mine)) => *chords = mine.clone(),
                None => chords.retain(|chord| !taken.contains(chord)),
            }
        }
        Ok(keymap)
    }

    pub fn actions(&self, key: &KeyEvent) -> Vec<A> {
        self.actions_for(Chord::of(key))
    }

    pub fn actions_while_typing(&self, key: &KeyEvent) -> Vec<A> {
        let pressed = Chord::of(key);
        if matches!(key.code, KeyCode::Char(c) if !c.is_control())
            && !key.modifiers.contains(KeyModifiers::CONTROL)
        {
            self.bound(pressed)
        } else {
            self.actions_for(pressed)
        }
    }

    fn actions_for(&self, pressed: Chord) -> Vec<A> {
        let direct = self.bound(pressed);
        if direct.is_empty()
            && let KeyCode::Char(typed) = pressed.code
            && let Some(latin) = self.layout.latin(typed)
        {
            return self.bound(Chord::new(KeyCode::Char(latin), pressed.mods & HELD));
        }
        direct
    }

    pub fn effective_chords(&self, action: A) -> impl Iterator<Item = Chord> + '_ {
        self.chords(action).iter().flat_map(move |&chord| {
            let aliases = self
                .layout
                .places
                .iter()
                .filter(move |(_, latin)| chord.code == KeyCode::Char(*latin))
                .flat_map(move |&(typed, _)| {
                    let code = KeyCode::Char(typed);
                    let plain = Chord::new(code, chord.mods);
                    let shifted = Chord::new(code, chord.mods | KeyModifiers::SHIFT);
                    std::iter::once(plain).chain((plain != shifted).then_some(shifted))
                })
                .filter(move |alias| self.hears(*alias, action));
            std::iter::once(chord).chain(aliases)
        })
    }

    pub fn hears(&self, chord: Chord, action: A) -> bool {
        self.actions_for(chord).contains(&action)
    }

    fn bound(&self, pressed: Chord) -> Vec<A> {
        let held = |exact: bool| {
            self.bindings.iter().filter_map(move |(action, chords)| {
                chords
                    .iter()
                    .any(|chord| {
                        chord.code == pressed.code
                            && if exact {
                                chord.mods == pressed.mods
                            } else {
                                chord.mods != pressed.mods && pressed.mods.contains(chord.mods)
                            }
                    })
                    .then_some(*action)
            })
        };
        held(true).chain(held(false)).collect()
    }

    pub fn set_layout(&mut self, layout: &Layout) {
        self.layout = layout.clone();
    }

    pub fn label(&self, action: A) -> String {
        self.bindings
            .iter()
            .find(|(mine, _)| *mine == action)
            .map(|(_, chords)| {
                chords
                    .iter()
                    .map(|chord| chord.label())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default()
    }

    pub fn chords(&self, action: A) -> &[Chord] {
        self.bindings
            .iter()
            .find(|(mine, _)| *mine == action)
            .map_or(&[], |(_, chords)| chords.as_slice())
    }

    pub fn first(&self, action: A) -> String {
        self.bindings
            .iter()
            .find(|(mine, _)| *mine == action)
            .and_then(|(_, chords)| chords.first())
            .map(|chord| chord.label())
            .unwrap_or_default()
    }

    pub fn arrow(&self, action: A) -> String {
        let arrows = [KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right];
        self.bindings
            .iter()
            .find(|(mine, _)| *mine == action)
            .and_then(|(_, chords)| {
                chords
                    .iter()
                    .find(|chord| arrows.contains(&chord.code) && chord.mods.is_empty())
                    .or(chords.first())
            })
            .map(|chord| chord.label())
            .unwrap_or_default()
    }

    pub fn pair(&self, one: A, other: A) -> String {
        let (one, other) = (self.first(one), self.first(other));
        match (one.is_empty(), other.is_empty()) {
            (false, false) => format!("{one}/{other}"),
            _ => format!("{one}{other}"),
        }
    }

    pub fn labels(&self, actions: &[A]) -> String {
        actions
            .iter()
            .map(|action| self.label(*action))
            .filter(|label| !label.is_empty())
            .collect::<Vec<_>>()
            .join("  ")
    }
}

pub fn pad_end(label: &str, cells: usize) -> String {
    let fill = cells.saturating_sub(UnicodeWidthStr::width(label));
    format!("{label}{}", " ".repeat(fill))
}

pub fn pad_start(label: &str, cells: usize) -> String {
    let fill = cells.saturating_sub(UnicodeWidthStr::width(label));
    format!("{}{label}", " ".repeat(fill))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Keys {
    One(String),
    Many(Vec<String>),
}

impl Keys {
    fn list(&self) -> &[String] {
        match self {
            Keys::One(key) => std::slice::from_ref(key),
            Keys::Many(keys) => keys,
        }
    }
}

impl<'de, A: Action> Deserialize<'de> for Keymap<A> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let overrides = BTreeMap::<String, Keys>::deserialize(deserializer)?;
        Keymap::with(&overrides).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
pub fn check<A: Action + std::fmt::Debug>() {
    let view = A::VIEW;
    assert_eq!(
        A::ABOUT.len(),
        A::TABLE.len(),
        "keys.{view}: one description per action"
    );
    for (i, (name, action, keys)) in A::TABLE.iter().enumerate() {
        for (other, theirs, _) in &A::TABLE[i + 1..] {
            assert_ne!(name, other, "keys.{view}");
            assert_ne!(action, theirs, "keys.{view}.{name}");
        }
        for key in *keys {
            assert!(Chord::parse(key).is_ok(), "keys.{view}.{name}: {key}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Test {
        Down,
        HalfDown,
        Next,
        Turn,
        Quit,
    }

    impl Action for Test {
        const VIEW: &'static str = "test";
        const TABLE: &'static [(&'static str, Self, &'static [&'static str])] = &[
            ("down", Test::Down, &["j", "down"]),
            ("half_down", Test::HalfDown, &["ctrl+d"]),
            ("next", Test::Next, &["n"]),
            ("turn", Test::Turn, &["n", "d"]),
            ("quit", Test::Quit, &["q"]),
        ];
    }

    fn press(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: crossterm::event::KeyEventState::NONE,
        }
    }

    fn char(c: char) -> KeyEvent {
        press(KeyCode::Char(c), KeyModifiers::NONE)
    }

    fn overrides(text: &str) -> Result<Keymap<Test>, String> {
        let table: BTreeMap<String, Keys> = toml::from_str(text).map_err(|e| e.to_string())?;
        Keymap::with(&table)
    }

    #[test]
    fn parses_keys_with_modifiers() {
        let parse = |text| Chord::parse(text).unwrap();
        assert_eq!(
            parse("ctrl+d"),
            Chord::new(KeyCode::Char('d'), KeyModifiers::CONTROL)
        );
        assert_eq!(parse("shift+g"), parse("G"));
        assert_eq!(parse("shift+tab"), parse("backtab"));
        assert_eq!(
            parse("+"),
            Chord::new(KeyCode::Char('+'), KeyModifiers::NONE)
        );
        assert_eq!(
            parse("ctrl++"),
            Chord::new(KeyCode::Char('+'), KeyModifiers::CONTROL)
        );
        assert_eq!(
            parse("Alt+Enter"),
            Chord::new(KeyCode::Enter, KeyModifiers::ALT)
        );
        assert_eq!(parse("space"), parse(" "));
        assert_eq!(parse("f5"), Chord::new(KeyCode::F(5), KeyModifiers::NONE));
        assert!(Chord::parse("hyper+x").is_err());
        assert!(Chord::parse("f13").is_err());
        assert!(Chord::parse("").is_err());
        assert!(Chord::parse("ctrl+").is_err());
        assert!(Chord::parse("ctrl++q").is_err());
        assert!(Chord::parse("+q").is_err());
        assert_ne!(parse("shift+space"), parse("space"));
    }

    #[test]
    fn labels_keys_as_the_help_screens_do() {
        for (text, label) in [
            ("ctrl+d", "^d"),
            ("G", "G"),
            ("space", "space"),
            ("alt+enter", "⌥enter"),
            ("shift+up", "⇧↑"),
            ("f3", "f3"),
            ("pagedown", "pgdn"),
        ] {
            assert_eq!(Chord::parse(text).unwrap().label(), label, "{text}");
        }
    }

    #[test]
    fn exact_modifiers_win_over_fewer() {
        let keys = Keymap::<Test>::default();
        assert_eq!(
            keys.actions(&press(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            vec![Test::HalfDown, Test::Turn]
        );
        assert_eq!(keys.actions(&char('d')), vec![Test::Turn]);
        assert_eq!(
            keys.actions(&press(KeyCode::Char('j'), KeyModifiers::CONTROL)),
            vec![Test::Down]
        );
        assert_eq!(
            keys.actions(&press(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
            Vec::<Test>::new()
        );
    }

    #[test]
    fn a_shared_key_tries_actions_in_table_order() {
        let keys = Keymap::<Test>::default();
        assert_eq!(keys.actions(&char('n')), vec![Test::Next, Test::Turn]);
    }

    #[test]
    fn an_override_replaces_that_actions_keys_only() {
        let keys = overrides("down = [\"e\", \"down\"]").unwrap();
        assert!(keys.actions(&char('j')).is_empty());
        assert_eq!(keys.actions(&char('e')), vec![Test::Down]);
        assert_eq!(keys.actions(&char('q')), vec![Test::Quit]);
        assert_eq!(keys.label(Test::Down), "e/↓");
    }

    #[test]
    fn a_key_taken_by_an_override_leaves_other_defaults() {
        let keys = overrides("quit = \"n\"").unwrap();
        assert_eq!(keys.actions(&char('n')), vec![Test::Quit]);
        assert!(keys.actions(&char('q')).is_empty());
        assert_eq!(keys.label(Test::Turn), "d");
    }

    #[test]
    fn help_labels_pad_by_cells() {
        assert_eq!(pad_end("全", 4), "全  ");
        assert_eq!(pad_start("全", 4), "  全");
        assert_eq!(pad_end("j/k", 2), "j/k");
    }

    #[test]
    fn restating_defaults_changes_nothing() {
        let keys = overrides("next = \"n\"\nturn = [\"n\", \"d\"]").unwrap();
        assert_eq!(keys, Keymap::default());
        assert_eq!(keys.actions(&char('n')), vec![Test::Next, Test::Turn]);
    }

    #[test]
    fn an_empty_list_unbinds() {
        let keys = overrides("quit = []").unwrap();
        assert!(keys.actions(&char('q')).is_empty());
        assert_eq!(keys.labels(&[Test::Quit, Test::Next]), "n");
    }

    fn layout(text: &str) -> Result<Layout, String> {
        Layout::with(&toml::from_str(text).unwrap())
    }

    const RUSSIAN: &str = "\"йцукенгшщзхъ\" = \"qwertyuiop[]\"\n\"фывапролджэ\" = \"asdfghjkl;'\"\n\"ячсмитьбю\" = \"zxcvbnm,.\"";

    #[test]
    fn a_layout_key_acts_as_the_latin_key_in_its_place() {
        let mut keys = Keymap::<Test>::default();
        assert!(keys.actions(&char('о')).is_empty());
        keys.set_layout(&layout(RUSSIAN).unwrap());
        assert_eq!(keys.actions(&char('о')), vec![Test::Down]);
        assert_eq!(keys.actions(&char('т')), vec![Test::Next, Test::Turn]);
        assert_eq!(
            keys.actions(&press(KeyCode::Char('в'), KeyModifiers::CONTROL)),
            vec![Test::HalfDown, Test::Turn]
        );
        let chord = Chord::parse("ctrl+в").unwrap();
        assert!(keys.hears(chord, Test::HalfDown));
        assert!(keys.hears(chord, Test::Turn));
        assert!(!keys.hears(chord, Test::Quit));
        assert!(keys.actions(&char('ё')).is_empty());
    }

    #[test]
    fn a_layout_capital_is_the_shifted_latin_key() {
        let placed = layout(RUSSIAN).unwrap();
        assert_eq!(placed.latin('Й'), Some('Q'));
        assert_eq!(placed.latin('Х'), Some('{'));
        assert_eq!(placed.latin('Ж'), Some(':'));
        assert_eq!(placed.latin('Ю'), Some('>'));
        let own = layout("\"ж\" = \";\"\n\"Ж\" = \"J\"").unwrap();
        assert_eq!(own.latin('Ж'), Some('J'));
    }

    #[test]
    fn a_layout_key_is_the_same_with_shift_reported_or_not() {
        let mut keys = Keymap::<Test>::default();
        keys.set_layout(&layout("\"Ж\" = \"j\"\n\"й\" = \"q\"").unwrap());
        for mods in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
            assert_eq!(
                keys.actions(&press(KeyCode::Char('Ж'), mods)),
                vec![Test::Down]
            );
            assert!(keys.actions(&press(KeyCode::Char('Й'), mods)).is_empty());
        }
    }

    #[test]
    fn refuses_a_capital_two_letters_share() {
        let shared = layout("\"ςσ\" = \"ws\"").unwrap_err();
        assert!(
            shared.contains("`Σ` is the capital of two letters"),
            "{shared}"
        );
        let placed = layout("\"ςσ\" = \"ws\"\n\"Σ\" = \"S\"").unwrap();
        assert_eq!(placed.latin('Σ'), Some('S'));
    }

    #[test]
    fn a_key_with_its_own_binding_ignores_the_layout() {
        let mut keys = overrides("quit = \"о\"").unwrap();
        keys.set_layout(&layout(RUSSIAN).unwrap());
        assert_eq!(keys.actions(&char('о')), vec![Test::Quit]);
    }

    #[test]
    fn refuses_layout_rows_that_do_not_line_up() {
        let uneven = layout("\"йцу\" = \"qw\"").unwrap_err();
        assert!(
            uneven.contains("`йцу` has 3 characters and `qw` has 2"),
            "{uneven}"
        );
        let twice = layout("\"й\" = \"q\"\n\"йц\" = \"jw\"").unwrap_err();
        assert!(twice.contains("`й` stands for both"), "{twice}");
    }

    #[test]
    fn refuses_unknown_actions_bad_keys_and_clashes() {
        let unknown = overrides("jump = \"x\"").unwrap_err();
        assert!(
            unknown.contains("no action `jump`") && unknown.contains("half_down"),
            "{unknown}"
        );
        let bad = overrides("quit = \"ctl+q\"").unwrap_err();
        assert!(
            bad.contains("keys.test.quit") && bad.contains("`ctl`"),
            "{bad}"
        );
        let clash = overrides("quit = \"x\"\nnext = [\"y\", \"x\"]").unwrap_err();
        assert!(clash.contains("`x` is bound to both"), "{clash}");
    }
}
