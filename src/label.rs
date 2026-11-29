//! Labels: the tabs jobs are sorted under.
use crate::job;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The id of the label that is always there. A job that names no label is under it.
pub const DEFAULT: &str = "default";
const DEFAULT_NAME: &str = "未分類";
/// The most characters a label's name has.
pub const NAME_MAX: usize = 24;

/// For serde: the label of a job that names none.
#[must_use]
pub fn default_id() -> String {
    DEFAULT.into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub id: String,
    pub name: String,
}

/// Why the labels were not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NameEmpty,
    NameTooLong,
    /// Another label has the name.
    NameTaken,
    NoSuchLabel,
    /// The default label is never removed.
    DefaultLabel,
    /// Jobs are still under the label.
    NotEmpty,
}

/// A name as it is kept: without the space around it, on one line.
pub fn name(text: &str) -> Result<String, Refusal> {
    let shown: String = text
        .chars()
        .filter(|c| c.is_whitespace() || !c.is_control())
        .collect();
    let name = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err(Refusal::NameEmpty)
    } else if name.chars().count() > NAME_MAX {
        Err(Refusal::NameTooLong)
    } else {
        Ok(name)
    }
}

/// The file the labels are kept in.
#[derive(Serialize, Deserialize)]
struct Kept {
    labels: Vec<Label>,
}

/// The labels, in the order of the tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf(Vec<Label>);

impl Default for Shelf {
    fn default() -> Self {
        Self::new()
    }
}

impl Shelf {
    /// Only the default label.
    #[must_use]
    pub fn new() -> Self {
        Self(vec![Label {
            id: DEFAULT.into(),
            name: DEFAULT_NAME.into(),
        }])
    }

    /// Reads what [`Shelf::json`] wrote. The default label is put back when it is missing.
    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut shelf = Self(Vec::new());
        for label in kept.labels {
            if !job::is_id(&label.id) {
                return Err(format!("{:?} cannot be the id of a label", label.id));
            }
            if shelf.get(&label.id).is_some() {
                return Err(format!("two labels have the id {:?}", label.id));
            }
            shelf.0.push(label);
        }
        if shelf.get(DEFAULT).is_none() {
            shelf.0.splice(0..0, Self::new().0);
        }
        Ok(shelf)
    }

    #[must_use]
    pub fn json(&self) -> String {
        json!({"labels": self.0}).to_string()
    }

    #[must_use]
    pub fn all(&self) -> &[Label] {
        &self.0
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Label> {
        self.0.iter().find(|label| label.id == id)
    }

    /// Whether a list shows a job under `label`: all jobs when `asked` is `None`, or only the
    /// asked label's jobs.
    #[must_use]
    pub fn shows(&self, label: &str, asked: Option<&str>) -> bool {
        asked.is_none_or(|asked| label == asked)
    }

    /// Whether a label other than `id` has the name.
    fn taken(&self, name: &str, id: &str) -> bool {
        self.0
            .iter()
            .any(|label| label.name == name && label.id != id)
    }

    /// An id no label has, from a timestamp and some noise.
    #[must_use]
    pub fn fresh_id(&self, stamp: &str, noise: u32) -> String {
        let mut noise = noise;
        loop {
            let id = job::id(stamp, noise);
            if self.get(&id).is_none() {
                return id;
            }
            noise = noise.wrapping_add(1);
        }
    }

    /// Adds a label after the others.
    pub fn add(&mut self, id: String, text: &str) -> Result<Label, Refusal> {
        let name = name(text)?;
        if self.taken(&name, &id) {
            return Err(Refusal::NameTaken);
        }
        let label = Label { id, name };
        self.0.push(label.clone());
        Ok(label)
    }

    /// Gives a label another name.
    pub fn change(&mut self, id: &str, text: Option<&str>) -> Result<Label, Refusal> {
        let name = text.map(name).transpose()?;
        if name.as_deref().is_some_and(|name| self.taken(name, id)) {
            return Err(Refusal::NameTaken);
        }
        let label = self
            .0
            .iter_mut()
            .find(|label| label.id == id)
            .ok_or(Refusal::NoSuchLabel)?;
        if let Some(name) = name {
            label.name = name;
        }
        Ok(label.clone())
    }

    /// Removes a label that `jobs` jobs are under.
    pub fn remove(&mut self, id: &str, jobs: usize) -> Result<(), Refusal> {
        if id == DEFAULT {
            return Err(Refusal::DefaultLabel);
        }
        let at = self
            .0
            .iter()
            .position(|label| label.id == id)
            .ok_or(Refusal::NoSuchLabel)?;
        if jobs > 0 {
            return Err(Refusal::NotEmpty);
        }
        self.0.remove(at);
        Ok(())
    }

    /// Reorders the labels according to `order` (by label id). Known labels named in `order` come
    /// first in that order (duplicates and unknown ids are ignored); any remaining labels follow
    /// in their prior relative order. Returns whether the order changed.
    pub fn reorder(&mut self, order: &[String]) -> bool {
        let before: Vec<String> = self.0.iter().map(|label| label.id.clone()).collect();
        let mut remaining = std::mem::take(&mut self.0);
        let mut next = Vec::with_capacity(remaining.len());
        for id in order {
            if let Some(pos) = remaining.iter().position(|label| label.id == *id) {
                next.push(remaining.remove(pos));
            }
        }
        next.extend(remaining);
        let changed = next
            .iter()
            .map(|label| label.id.as_str())
            .ne(before.iter().map(String::as_str));
        self.0 = next;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf() -> Shelf {
        let mut shelf = Shelf::new();
        shelf.add("work".into(), "解説").expect("a label");
        shelf.add("scenes".into(), "風景").expect("another label");
        shelf
    }

    fn names(shelf: &Shelf) -> Vec<&str> {
        shelf
            .all()
            .iter()
            .map(|label| label.name.as_str())
            .collect()
    }

    #[test]
    fn a_new_shelf_has_the_default_label_alone() {
        let shelf = Shelf::new();
        assert_eq!(
            shelf.all(),
            [Label {
                id: DEFAULT.into(),
                name: "未分類".into(),
            }]
        );
        assert_eq!(default_id(), DEFAULT);
    }

    #[test]
    fn names_lose_the_space_around_them_and_stay_on_one_line() {
        assert_eq!(name("  解説  "), Ok("解説".into()));
        assert_eq!(name("a\n b\t\tc"), Ok("a b c".into()));
        assert_eq!(name("a\u{0}b"), Ok("ab".into()));
        assert_eq!(name(" \n\t"), Err(Refusal::NameEmpty));
        assert_eq!(name(&"あ".repeat(NAME_MAX)), Ok("あ".repeat(NAME_MAX)));
        assert_eq!(name(&"あ".repeat(NAME_MAX + 1)), Err(Refusal::NameTooLong));
    }

    #[test]
    fn labels_are_added_after_the_others_under_names_of_their_own() {
        let mut shelf = shelf();
        assert_eq!(names(&shelf), ["未分類", "解説", "風景"]);
        assert_eq!(shelf.add("x".into(), " 解説 "), Err(Refusal::NameTaken));
        assert_eq!(shelf.add("x".into(), ""), Err(Refusal::NameEmpty));
        assert_eq!(
            names(&shelf),
            ["未分類", "解説", "風景"],
            "nothing was added"
        );
    }

    #[test]
    fn a_label_gets_another_name() {
        let mut shelf = shelf();
        let renamed = shelf.change("work", Some(" 講座 ")).expect("renamed");
        assert_eq!(renamed.name, "講座");
        shelf
            .change("work", Some("講座"))
            .expect("its own name is not taken");
        assert_eq!(shelf.change("work", Some("風景")), Err(Refusal::NameTaken));
        assert_eq!(
            shelf.change("nowhere", Some("x")),
            Err(Refusal::NoSuchLabel)
        );
    }

    #[test]
    fn the_default_label_is_renamed_but_never_removed() {
        let mut shelf = shelf();
        shelf.change(DEFAULT, Some("ふつう")).expect("renamed");
        assert_eq!(names(&shelf)[0], "ふつう");
        assert_eq!(shelf.remove(DEFAULT, 0), Err(Refusal::DefaultLabel));
    }

    #[test]
    fn only_a_label_without_jobs_is_removed() {
        let mut shelf = shelf();
        assert_eq!(shelf.remove("scenes", 2), Err(Refusal::NotEmpty));
        assert_eq!(shelf.remove("nowhere", 0), Err(Refusal::NoSuchLabel));
        assert_eq!(names(&shelf), ["未分類", "解説", "風景"]);
        assert_eq!(shelf.remove("scenes", 0), Ok(()));
        assert_eq!(names(&shelf), ["未分類", "解説"]);
    }

    #[test]
    fn a_list_filters_by_label_or_shows_all() {
        let shelf = shelf();
        for (label, asked, shown) in [
            (DEFAULT, None, true),
            ("work", None, true),
            ("scenes", None, true),
            ("scenes", Some("scenes"), true),
            ("work", Some("scenes"), false),
            ("scenes", Some("work"), false),
            ("work", Some("work"), true),
            (DEFAULT, Some(DEFAULT), true),
        ] {
            assert_eq!(shelf.shows(label, asked), shown, "{label} for {asked:?}");
        }
    }

    #[test]
    fn the_labels_are_written_down_and_read_back_and_ignore_legacy_fields() {
        let shelf = shelf();
        assert_eq!(Shelf::read(&shelf.json()), Ok(shelf));
        let legacy = Shelf::read(
            r#"{"labels": [{"id": "work", "name": "解説", "r18": false, "depot_rename": ["旧"]}]}"#,
        )
        .expect("legacy JSON tolerated");
        assert_eq!(names(&legacy), ["未分類", "解説"]);
    }

    #[test]
    fn a_file_that_is_not_a_list_of_labels_is_refused() {
        for bad in [
            "",
            "[]",
            r#"{"labels": [{"id": "a/b", "name": "A"}]}"#,
            r#"{"labels": [{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]}"#,
            r#"{"labels": [{"id": "a"}]}"#,
        ] {
            assert!(Shelf::read(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn fresh_ids_are_not_ids_in_use() {
        let mut shelf = Shelf::new();
        let first = shelf.fresh_id("20261125-101500", 0x1_2abc);
        assert_eq!(first, "20261125-101500-2abc");
        assert!(job::is_id(&first), "{first}");
        shelf.add(first.clone(), "A").expect("added");
        let second = shelf.fresh_id("20261125-101500", 0x1_2abc);
        assert_ne!(second, first);
        assert!(job::is_id(&second), "{second}");
    }

    #[test]
    fn shelf_reorder_reorders_known_labels_keeps_unlisted_and_persists_json() {
        let mut shelf = shelf();
        assert_eq!(names(&shelf), ["未分類", "解説", "風景"]);
        assert!(
            !shelf.reorder(&[DEFAULT.into(), "work".into(), "scenes".into()]),
            "unchanged order"
        );
        assert!(
            shelf.reorder(&[
                "scenes".into(),
                "unknown".into(),
                "scenes".into(),
                DEFAULT.into()
            ]),
            "reordered"
        );
        assert_eq!(names(&shelf), ["風景", "未分類", "解説"]);
        let roundtrip = Shelf::read(&shelf.json()).expect("roundtrip");
        assert_eq!(names(&roundtrip), ["風景", "未分類", "解説"]);
    }
}
