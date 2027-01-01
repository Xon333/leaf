use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices};

const LABEL_LIMIT: usize = 80;

const PASSIVE: [&str; 10] = [
    "StaticText",
    "Heading",
    "Image",
    "Group",
    "ScrollArea",
    "Table",
    "List",
    "Outline",
    "Unknown",
    "Window",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Element {
    pub depth: usize,
    pub role: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub id: String,
    pub frame: [i64; 4],
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tree {
    pub width: i64,
    pub height: i64,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub pid: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub role: String,
    pub label: String,
    pub id: String,
    pub nth: usize,
    #[serde(default)]
    pub of: usize,
    #[serde(default)]
    pub context: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub number: u32,
    pub key: Key,
    #[serde(default)]
    pub frame: [i64; 4],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub next: u32,
    pub entries: Vec<Entry>,
    pub text: String,
    #[serde(default)]
    pub screen: u64,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub pid: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    Unknown,
    OtherApp { then: String, now: String },
    Gone(Box<Key>),
    Ambiguous { key: Box<Key>, at: (i64, i64) },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Full,
    Interactive,
}

pub fn parse_ref(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('@').unwrap_or(text).strip_prefix('e')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

impl Element {
    fn visible(&self, width: i64, height: i64) -> bool {
        let [x, y, w, h] = self.frame;
        w > 0 && h > 0 && x < width && y < height && x + w > 0 && y + h > 0
    }

    fn hollow(&self) -> bool {
        matches!(self.role.as_str(), "Group" | "Unknown" | "ScrollArea" | "")
            && self.label.is_empty()
            && self.value.is_empty()
    }

    fn passive(&self) -> bool {
        PASSIVE.contains(&self.role.as_str())
    }

    pub fn tap_point(&self, width: i64, height: i64) -> (i64, i64) {
        let h = self.frame[3];
        let [left, top, w, visible_h] = self.visible_frame(width, height);
        let (right, bottom) = (left + w, top + visible_h);
        let middle = (top + bottom) / 2;
        if self.role == "CheckBox" && right - left > 2 * h {
            return (right - h * 9 / 10, middle);
        }
        ((left + right) / 2, middle)
    }

    pub fn visible_frame(&self, width: i64, height: i64) -> [i64; 4] {
        let [x, y, w, h] = self.frame;
        let (left, top) = (x.max(0), y.max(0));
        let (right, bottom) = ((x + w).min(width), (y + h).min(height));
        [left, top, (right - left).max(0), (bottom - top).max(0)]
    }

    fn line(&self, number: u32) -> String {
        let role = match self.role.as_str() {
            "StaticText" => "text".to_owned(),
            role => role.to_lowercase(),
        };
        let mut line = format!("@e{number} {role}");
        if !self.label.is_empty() {
            line.push_str(&format!(" \"{}\"", clip(&self.label)));
        } else if !self.id.is_empty() {
            line.push_str(&format!(" #{}", clip(&self.id)));
        }
        if !self.value.is_empty() && self.value != self.label {
            line.push_str(&format!(" = \"{}\"", clip(&self.value)));
        }
        if self.disabled {
            line.push_str(" (disabled)");
        }
        line
    }
}

fn clip(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    match flat.char_indices().nth(LABEL_LIMIT) {
        Some((cut, _)) => format!("{}…", &flat[..cut]),
        None => flat.to_owned(),
    }
}

impl Tree {
    fn app(&self) -> Option<&Element> {
        self.elements
            .first()
            .filter(|element| element.role == "Application")
    }

    pub fn app_name(&self) -> Option<&str> {
        self.app()
            .map(|app| app.label.trim())
            .filter(|name| !name.is_empty())
    }

    pub fn keyed(&self) -> Vec<(Key, &Element)> {
        let skip = usize::from(self.app().is_some());
        let elements: Vec<&Element> = self.elements.iter().skip(skip).collect();
        let alike =
            |a: &Element, b: &Element| a.role == b.role && a.label == b.label && a.id == b.id;
        let mut contexts = Vec::with_capacity(elements.len());
        let mut path: Vec<(usize, String)> = Vec::new();
        for element in &elements {
            while path
                .last()
                .is_some_and(|(depth, _)| *depth >= element.depth)
            {
                path.pop();
            }
            let names: Vec<&str> = path
                .iter()
                .map(|(_, name)| name.as_str())
                .filter(|name| !name.is_empty())
                .collect();
            contexts.push(names.join(" › "));
            let name = if element.label.is_empty() {
                &element.id
            } else {
                &element.label
            };
            path.push((element.depth, name.clone()));
        }
        let context = |index: usize| {
            let element = elements[index];
            if elements.iter().filter(|e| alike(e, element)).count() > 1 {
                contexts[index].clone()
            } else {
                String::new()
            }
        };
        let keys: Vec<(String, &Element)> = (0..elements.len())
            .map(|index| (context(index), elements[index]))
            .collect();
        let same = |a: &(String, &Element), b: &(String, &Element)| a.0 == b.0 && alike(a.1, b.1);
        keys.iter()
            .enumerate()
            .map(|(index, keyed)| {
                let (context, element) = keyed;
                let key = Key {
                    role: element.role.clone(),
                    label: element.label.clone(),
                    id: element.id.clone(),
                    nth: keys[..index]
                        .iter()
                        .filter(|other| same(other, keyed))
                        .count(),
                    of: keys.iter().filter(|other| same(other, keyed)).count(),
                    context: context.clone(),
                };
                (key, *element)
            })
            .collect()
    }

    pub fn find(&self, key: &Key) -> Option<&Element> {
        self.keyed()
            .into_iter()
            .find(|(found, _)| found == key)
            .map(|(_, element)| element)
            .filter(|element| element.visible(self.width, self.height))
    }

    pub fn resolve(&self, snapshot: &Snapshot, number: u32) -> Result<&Element, Unresolved> {
        let entry = snapshot.entry(number).ok_or(Unresolved::Unknown)?;
        let now = self.app_name().unwrap_or_default();
        if now != snapshot.app || !self.same_process(snapshot) {
            return Err(Unresolved::OtherApp {
                then: snapshot.app.clone(),
                now: now.to_owned(),
            });
        }
        let element = self
            .find(&entry.key)
            .ok_or_else(|| Unresolved::Gone(Box::new(entry.key.clone())))?;
        if entry.key.of > 1 {
            let [x, y, w, h] = entry.frame;
            return Err(Unresolved::Ambiguous {
                key: Box::new(entry.key.clone()),
                at: (x + w / 2, y + h / 2),
            });
        }
        Ok(element)
    }

    fn same_process(&self, snapshot: &Snapshot) -> bool {
        match (self.pid, snapshot.pid) {
            (Some(now), Some(then)) => now == then,
            _ => true,
        }
    }

    pub fn matching(&self, snapshot: &Snapshot, wanted: &str) -> Vec<String> {
        let wanted = wanted.to_lowercase();
        self.keyed()
            .into_iter()
            .filter(|(_, element)| {
                element.visible(self.width, self.height)
                    && !element.hollow()
                    && [&element.label, &element.value, &element.id]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&wanted))
            })
            .filter_map(|(key, element)| {
                let entry = snapshot.entries.iter().find(|entry| entry.key == key)?;
                Some(element.line(entry.number))
            })
            .collect()
    }

    pub fn snapshot(&self, previous: &Snapshot, detail: Detail) -> Snapshot {
        let mut next = previous.next.max(1);
        let app = self.app_name().unwrap_or_default().to_owned();
        let kept: &[Entry] = if previous.app == app && self.same_process(previous) {
            &previous.entries
        } else {
            &[]
        };
        let mut entries = Vec::new();
        let mut lines = Vec::new();
        let size = format!("{}×{}px", self.width, self.height);
        lines.push(match self.app_name() {
            Some(name) => format!("{} {size}", clip(name)),
            None => size,
        });
        let mut shown: Vec<usize> = Vec::new();
        for (key, element) in self.keyed() {
            while shown.last().is_some_and(|&depth| depth >= element.depth) {
                shown.pop();
            }
            if !element.visible(self.width, self.height) || element.hollow() {
                continue;
            }
            let number = match kept.iter().find(|entry| entry.key == key) {
                Some(entry) => entry.number,
                None => {
                    next += 1;
                    next - 1
                }
            };
            entries.push(Entry {
                number,
                key,
                frame: element.frame,
            });
            if detail == Detail::Interactive && element.passive() {
                continue;
            }
            let indent = match detail {
                Detail::Full => "  ".repeat(shown.len()),
                Detail::Interactive => String::new(),
            };
            lines.push(format!("{indent}{}", element.line(number)));
            shown.push(element.depth);
        }
        let mut text = lines.join("\n");
        text.push('\n');
        Snapshot {
            next,
            entries,
            text,
            screen: crate::plugin::fnv1a(&format!("{:?}", self.elements)),
            app,
            pid: self.pid,
        }
    }
}

impl Snapshot {
    pub fn entry(&self, number: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.number == number)
    }

    pub fn diff(&self, before: &Snapshot) -> String {
        let old: Vec<&str> = before.text.lines().collect();
        let new: Vec<&str> = self.text.lines().collect();
        let mut out = String::new();
        for op in capture_diff_slices(Algorithm::Myers, &old, &new) {
            let (tag, gone, added) = op.as_tag_tuple();
            if tag == DiffTag::Equal {
                continue;
            }
            for line in &old[gone] {
                out.push_str(&format!("- {line}\n"));
            }
            for line in &new[added] {
                out.push_str(&format!("+ {line}\n"));
            }
        }
        if out.is_empty() {
            out.push_str("no changes\n");
        } else if out.len() > self.text.len() {
            return self.text.clone();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(depth: usize, role: &str, label: &str, frame: [i64; 4]) -> Element {
        Element {
            depth,
            role: role.into(),
            label: label.into(),
            value: String::new(),
            id: String::new(),
            frame,
            disabled: false,
        }
    }

    fn settings() -> Tree {
        Tree {
            width: 1206,
            height: 2622,
            pid: None,
            elements: vec![
                element(0, "Application", "Settings", [0, 0, 1206, 2622]),
                element(1, "Heading", "Settings", [48, 359, 399, 122]),
                Element {
                    id: "com.apple.settings.sidebar.collectionView".into(),
                    ..element(1, "Group", "", [0, 0, 1206, 2622])
                },
                element(2, "Button", "General", [48, 1141, 1110, 156]),
                element(2, "Button", "Camera", [48, 1765, 1110, 156]),
                Element {
                    value: "Search".into(),
                    ..element(1, "TextField", "", [84, 2424, 1038, 84])
                },
            ],
        }
    }

    #[test]
    fn refs_parse_with_or_without_the_at() {
        assert_eq!(parse_ref("@e3"), Some(3));
        assert_eq!(parse_ref("e12"), Some(12));
        assert_eq!(parse_ref("@e"), None);
        assert_eq!(parse_ref("3"), None);
        assert_eq!(parse_ref("@e3x"), None);
    }

    #[test]
    fn the_outline_drops_hollow_groups_and_names_the_app() {
        let snapshot = settings().snapshot(&Snapshot::default(), Detail::Full);
        assert_eq!(
            snapshot.text,
            "Settings 1206×2622px\n\
             @e1 heading \"Settings\"\n\
             @e2 button \"General\"\n\
             @e3 button \"Camera\"\n\
             @e4 textfield = \"Search\"\n"
        );
    }

    #[test]
    fn children_of_a_shown_element_are_indented() {
        let tree = Tree {
            width: 100,
            height: 100,
            pid: None,
            elements: vec![
                element(0, "Application", "App", [0, 0, 100, 100]),
                element(1, "NavigationBar", "Title", [0, 0, 100, 10]),
                element(2, "Button", "Back", [0, 0, 10, 10]),
                element(1, "Button", "Go", [0, 50, 10, 10]),
            ],
        };
        let text = tree.snapshot(&Snapshot::default(), Detail::Full).text;
        assert_eq!(
            text,
            "App 100×100px\n@e1 navigationbar \"Title\"\n  @e2 button \"Back\"\n@e3 button \"Go\"\n"
        );
    }

    #[test]
    fn interactive_detail_keeps_only_what_can_be_acted_on() {
        let snapshot = settings().snapshot(&Snapshot::default(), Detail::Interactive);
        assert_eq!(
            snapshot.text,
            "Settings 1206×2622px\n@e2 button \"General\"\n@e3 button \"Camera\"\n@e4 textfield = \"Search\"\n"
        );
    }

    #[test]
    fn refs_hold_when_switching_between_interactive_and_full() {
        let interactive = settings().snapshot(&Snapshot::default(), Detail::Interactive);
        let full = settings().snapshot(&interactive, Detail::Full);
        assert_eq!(
            full.text,
            settings().snapshot(&Snapshot::default(), Detail::Full).text
        );
    }

    #[test]
    fn refs_survive_the_next_snapshot_and_new_elements_get_new_numbers() {
        let first = settings().snapshot(&Snapshot::default(), Detail::Full);
        let mut tree = settings();
        tree.elements.remove(4);
        tree.elements
            .insert(3, element(2, "Button", "About", [48, 900, 1110, 156]));
        let second = tree.snapshot(&first, Detail::Full);
        assert!(second.text.contains("@e2 button \"General\""));
        assert!(second.text.contains("@e5 button \"About\""));
        assert!(!second.text.contains("Camera"));
        assert_eq!(second.next, 6);
        assert_eq!(
            second.diff(&first),
            "+ @e5 button \"About\"\n- @e3 button \"Camera\"\n"
        );
        assert_eq!(second.diff(&second), "no changes\n");
    }

    #[test]
    fn a_new_screen_diffs_as_itself_and_the_home_screen_has_no_name() {
        let first = settings().snapshot(&Snapshot::default(), Detail::Full);
        let home = Tree {
            width: 1206,
            height: 2622,
            pid: None,
            elements: vec![
                element(0, "Application", "", [0, 0, 1206, 2622]),
                element(1, "Button", "Maps", [72, 264, 505, 573]),
            ],
        };
        let second = home.snapshot(&first, Detail::Full);
        assert_eq!(second.text, "1206×2622px\n@e5 button \"Maps\"\n");
        assert_eq!(second.diff(&first), second.text);
    }

    #[test]
    fn a_typed_value_keeps_the_fields_ref() {
        let first = settings().snapshot(&Snapshot::default(), Detail::Full);
        let mut tree = settings();
        tree.elements[5].value = "wi".into();
        let second = tree.snapshot(&first, Detail::Full);
        assert!(second.text.contains("@e4 textfield = \"wi\""));
        assert_ne!(first.screen, second.screen);
    }

    #[test]
    fn the_screen_fingerprint_ignores_the_detail_shown() {
        let full = settings().snapshot(&Snapshot::default(), Detail::Full);
        let interactive = settings().snapshot(&full, Detail::Interactive);
        assert_ne!(full.text, interactive.text);
        assert_eq!(full.screen, interactive.screen);
    }

    #[test]
    fn elements_with_the_same_name_are_told_apart_by_order() {
        let tree = Tree {
            width: 100,
            height: 100,
            pid: None,
            elements: vec![
                element(0, "Button", "Delete", [0, 0, 10, 10]),
                element(0, "Button", "Delete", [0, 20, 10, 10]),
            ],
        };
        let snapshot = tree.snapshot(&Snapshot::default(), Detail::Full);
        let second = snapshot.entry(2).map(|entry| entry.key.clone());
        let found = second.and_then(|key| tree.find(&key).cloned());
        assert_eq!(found.map(|element| element.frame), Some([0, 20, 10, 10]));
    }

    #[test]
    fn a_removed_duplicate_retires_its_siblings_refs() {
        let two = Tree {
            width: 100,
            height: 100,
            pid: None,
            elements: vec![
                element(0, "Button", "Delete", [0, 0, 10, 10]),
                element(0, "Button", "Delete", [0, 20, 10, 10]),
            ],
        };
        let first = two.snapshot(&Snapshot::default(), Detail::Full);
        let mut one = two.clone();
        one.elements.remove(0);
        let second = one.snapshot(&first, Detail::Full);
        assert_eq!(second.text, "100×100px\n@e3 button \"Delete\"\n");
        let old = first.entry(2).map(|entry| entry.key.clone());
        assert_eq!(old.and_then(|key| one.find(&key).cloned()), None);
    }

    #[test]
    fn offscreen_elements_are_left_out_and_cant_be_found() {
        let mut tree = settings();
        tree.elements
            .push(element(2, "Button", "Below", [48, 2700, 1110, 156]));
        let snapshot = tree.snapshot(&Snapshot::default(), Detail::Full);
        assert!(!snapshot.text.contains("Below"));
        let key = Key {
            role: "Button".into(),
            label: "Below".into(),
            id: String::new(),
            nth: 0,
            of: 1,
            context: String::new(),
        };
        assert_eq!(tree.find(&key), None);
    }

    #[test]
    fn taps_land_mid_screen_part_or_on_a_switch() {
        let partly = element(1, "Button", "Half", [-100, 2500, 300, 300]);
        assert_eq!(partly.tap_point(1206, 2622), (100, 2561));
        let switch = element(2, "CheckBox", "Haptic Feedback", [108, 1444, 990, 84]);
        assert_eq!(switch.tap_point(1206, 2622), (1023, 1486));
    }

    #[test]
    fn long_labels_are_cut_and_disabled_ids_show() {
        let long = "a".repeat(100);
        let line = Element {
            id: "save".into(),
            disabled: true,
            ..element(0, "Button", "", [0, 0, 1, 1])
        }
        .line(7);
        assert_eq!(line, "@e7 button #save (disabled)");
        assert_eq!(clip(&long).chars().count(), LABEL_LIMIT + 1);
        assert_eq!(clip("two\nlines"), "two lines");
    }

    #[test]
    fn the_helpers_json_parses() {
        let json = r#"{"width":1206,"height":2622,"elements":[
            {"depth":0,"role":"Application","label":"Settings","frame":[0,0,1206,2622]},
            {"depth":1,"role":"Button","id":"x","disabled":true,"frame":[1,2,3,4]}]}"#;
        let tree: Tree = serde_json::from_str(json).expect("parses");
        assert_eq!(tree.elements.len(), 2);
        assert!(tree.elements[1].disabled);
    }

    fn two_rows(app: &str, first: &str, second: &str) -> Tree {
        Tree {
            width: 100,
            height: 100,
            pid: Some(42),
            elements: vec![
                element(0, "Application", app, [0, 0, 100, 100]),
                element(1, "Cell", first, [0, 0, 100, 20]),
                element(2, "Button", "Delete", [80, 0, 20, 20]),
                element(1, "Cell", second, [0, 20, 100, 20]),
                element(2, "Button", "Delete", [80, 20, 20, 20]),
            ],
        }
    }

    #[test]
    fn refs_resolve_in_their_own_app_only() {
        let notes = two_rows("Notes", "Alice", "Bob");
        let snapshot = notes.snapshot(&Snapshot::default(), Detail::Full);
        assert_eq!(
            notes.resolve(&snapshot, 4).map(|element| element.frame),
            Ok([80, 20, 20, 20])
        );
        assert_eq!(notes.resolve(&snapshot, 9), Err(Unresolved::Unknown));
        let mail = two_rows("Mail", "Alice", "Bob");
        assert_eq!(
            mail.resolve(&snapshot, 2),
            Err(Unresolved::OtherApp {
                then: "Notes".into(),
                now: "Mail".into()
            })
        );
        let fresh = mail.snapshot(&snapshot, Detail::Full);
        assert_eq!(
            fresh.text,
            "Mail 100×100px\n@e5 cell \"Alice\"\n  @e6 button \"Delete\"\n@e7 cell \"Bob\"\n  @e8 button \"Delete\"\n"
        );
    }

    #[test]
    fn another_app_with_the_same_name_is_another_app() {
        let notes = two_rows("Notes", "Alice", "Bob");
        let snapshot = notes.snapshot(&Snapshot::default(), Detail::Full);
        let mut other = notes.clone();
        other.pid = Some(7);
        assert_eq!(
            other.resolve(&snapshot, 2),
            Err(Unresolved::OtherApp {
                then: "Notes".into(),
                now: "Notes".into()
            })
        );
        assert!(
            !other
                .snapshot(&snapshot, Detail::Full)
                .text
                .contains("@e2 ")
        );
    }

    #[test]
    fn swapped_rows_keep_each_buttons_ref() {
        let before = two_rows("Notes", "Alice", "Bob");
        let snapshot = before.snapshot(&Snapshot::default(), Detail::Full);
        let after = two_rows("Notes", "Bob", "Alice");
        assert_eq!(
            after.resolve(&snapshot, 2).map(|element| element.frame),
            Ok([80, 20, 20, 20])
        );
    }

    #[test]
    fn duplicates_nothing_tells_apart_are_refused_not_guessed() {
        let twins = two_rows("Notes", "Alice", "Alice");
        let snapshot = twins.snapshot(&Snapshot::default(), Detail::Full);
        assert!(matches!(
            twins.resolve(&snapshot, 2),
            Err(Unresolved::Ambiguous { at: (90, 10), .. })
        ));
        let mut settings = settings();
        let first = settings.snapshot(&Snapshot::default(), Detail::Full);
        settings.elements[3].frame[1] += 300;
        assert!(settings.resolve(&first, 2).is_ok());
    }

    #[test]
    fn wait_matches_whole_labels_not_shown_lines() {
        let mut tree = settings();
        let long = format!("{}needle", "a".repeat(100));
        tree.elements
            .push(element(1, "StaticText", &long, [48, 2000, 1110, 60]));
        let snapshot = tree.snapshot(&Snapshot::default(), Detail::Full);
        assert_eq!(tree.matching(&snapshot, "NEEDLE").len(), 1);
        assert!(tree.matching(&snapshot, "button").is_empty());
        assert_eq!(
            tree.matching(&snapshot, "gener"),
            vec!["@e2 button \"General\"".to_owned()]
        );
    }
}
