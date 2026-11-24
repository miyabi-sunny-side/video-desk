//! Labels: the tabs the jobs are sorted under. An R18 label is a zone: what is in it is
//! answered only to a request that names the label.
use crate::job;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The id of the label that is always there. A job that names no label is under it.
pub const DEFAULT: &str = "default";
const DEFAULT_NAME: &str = "未分類";
/// The id given to jobs found in the R18 place under a label that cannot be an id.
const RECOVERED: &str = "recovered";
const RECOVERED_NAME: &str = "R18";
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
    #[serde(default)]
    pub r18: bool,
}

/// Why the labels were not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NameEmpty,
    NameTooLong,
    /// Another label has the name.
    NameTaken,
    NoSuchLabel,
    /// The default label is never R18 and is never removed.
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
            r18: false,
        }])
    }

    /// Reads what [`Shelf::json`] wrote. The default label is put back when it is missing,
    /// and is not R18 whatever the file says.
    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut shelf = Self(Vec::new());
        for mut label in kept.labels {
            if !job::is_id(&label.id) {
                return Err(format!("{:?} cannot be the id of a label", label.id));
            }
            if shelf.get(&label.id).is_some() {
                return Err(format!("two labels have the id {:?}", label.id));
            }
            label.r18 &= label.id != DEFAULT;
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

    /// Whether `id` is an R18 label.
    #[must_use]
    pub fn r18(&self, id: &str) -> bool {
        self.get(id).is_some_and(|label| label.r18)
    }

    /// Whether a list shows a job under `label`: a list of the label `asked` for shows the
    /// jobs under it, a list that names no label shows the jobs outside the R18 labels.
    #[must_use]
    pub fn shows(&self, label: &str, asked: Option<&str>) -> bool {
        match asked {
            Some(asked) => label == asked,
            None => !self.r18(label),
        }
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
    pub fn add(&mut self, id: String, text: &str, r18: bool) -> Result<Label, Refusal> {
        let name = name(text)?;
        if self.taken(&name, &id) {
            return Err(Refusal::NameTaken);
        }
        let label = Label { id, name, r18 };
        self.0.push(label.clone());
        Ok(label)
    }

    /// Gives a label another name, or makes it R18 or not.
    pub fn change(
        &mut self,
        id: &str,
        text: Option<&str>,
        r18: Option<bool>,
    ) -> Result<Label, Refusal> {
        let name = text.map(name).transpose()?;
        if name.as_deref().is_some_and(|name| self.taken(name, id)) {
            return Err(Refusal::NameTaken);
        }
        if id == DEFAULT && r18 == Some(true) {
            return Err(Refusal::DefaultLabel);
        }
        let label = self
            .0
            .iter_mut()
            .find(|label| label.id == id)
            .ok_or(Refusal::NoSuchLabel)?;
        if let Some(name) = name {
            label.name = name;
        }
        if let Some(r18) = r18 {
            label.r18 = r18;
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

    /// The label for a job that was found in the R18 place under `id`, a label that is gone
    /// or is not R18: an R18 label takes it, made for it when there is none, so that the job
    /// stays in the zone. Answers with the label's id.
    pub fn recover(&mut self, id: &str) -> String {
        // the label the job names, else one kept for such jobs: never one that is not R18
        let named = (job::is_id(id) && id != DEFAULT).then(|| id.to_owned());
        let kept = (1..).map(|n| match n {
            1 => RECOVERED.to_owned(),
            n => format!("{RECOVERED}-{n}"),
        });
        let id = named
            .into_iter()
            .chain(kept)
            .find(|id| self.get(id).is_none_or(|label| label.r18))
            .unwrap_or_else(|| RECOVERED.to_owned());
        if self.get(&id).is_none() {
            let mut name = RECOVERED_NAME.to_owned();
            let mut n = 1;
            while self.taken(&name, &id) {
                n += 1;
                name = format!("{RECOVERED_NAME} {n}");
            }
            self.0.push(Label {
                id: id.clone(),
                name,
                r18: true,
            });
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf() -> Shelf {
        let mut shelf = Shelf::new();
        shelf.add("work".into(), "解説", false).expect("a label");
        shelf.add("night".into(), "夜", true).expect("an R18 label");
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
                r18: false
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
        assert_eq!(names(&shelf), ["未分類", "解説", "夜"]);
        assert!(shelf.r18("night") && !shelf.r18("work"), "as asked");
        assert!(!shelf.r18("nowhere"), "an unknown label");
        assert_eq!(
            shelf.add("x".into(), " 解説 ", true),
            Err(Refusal::NameTaken)
        );
        assert_eq!(shelf.add("x".into(), "", false), Err(Refusal::NameEmpty));
        assert_eq!(names(&shelf), ["未分類", "解説", "夜"], "nothing was added");
    }

    #[test]
    fn a_label_gets_another_name_or_becomes_r18_or_not() {
        let mut shelf = shelf();
        let renamed = shelf.change("work", Some(" 講座 "), None).expect("renamed");
        assert_eq!((renamed.name.as_str(), renamed.r18), ("講座", false));
        let zoned = shelf.change("work", None, Some(true)).expect("zoned");
        assert_eq!((zoned.name.as_str(), zoned.r18), ("講座", true));
        let both = shelf
            .change("work", Some("解説"), Some(false))
            .expect("both at once");
        assert_eq!((both.name.as_str(), both.r18), ("解説", false));
        shelf
            .change("work", Some("解説"), None)
            .expect("its own name is not taken");
        assert_eq!(shelf.get("work"), Some(&both));

        assert_eq!(
            shelf.change("work", Some("夜"), Some(true)),
            Err(Refusal::NameTaken)
        );
        assert!(!shelf.r18("work"), "a refused change changes nothing");
        assert_eq!(
            shelf.change("nowhere", Some("x"), None),
            Err(Refusal::NoSuchLabel)
        );
    }

    #[test]
    fn the_default_label_is_renamed_but_never_r18_and_never_removed() {
        let mut shelf = shelf();
        shelf
            .change(DEFAULT, Some("ふつう"), Some(false))
            .expect("renamed");
        assert_eq!(names(&shelf)[0], "ふつう");
        assert_eq!(
            shelf.change(DEFAULT, None, Some(true)),
            Err(Refusal::DefaultLabel)
        );
        assert_eq!(shelf.remove(DEFAULT, 0), Err(Refusal::DefaultLabel));
        assert!(!shelf.r18(DEFAULT), "still not R18");
    }

    #[test]
    fn only_a_label_without_jobs_is_removed() {
        let mut shelf = shelf();
        assert_eq!(shelf.remove("night", 2), Err(Refusal::NotEmpty));
        assert_eq!(shelf.remove("nowhere", 0), Err(Refusal::NoSuchLabel));
        assert_eq!(names(&shelf), ["未分類", "解説", "夜"]);
        assert_eq!(shelf.remove("night", 0), Ok(()));
        assert_eq!(names(&shelf), ["未分類", "解説"]);
    }

    #[test]
    fn a_list_that_names_no_label_leaves_the_r18_labels_out() {
        let shelf = shelf();
        for (label, asked, shown) in [
            (DEFAULT, None, true),
            ("work", None, true),
            ("night", None, false),
            ("night", Some("night"), true),
            ("work", Some("night"), false),
            ("night", Some("work"), false),
            ("work", Some("work"), true),
            (DEFAULT, Some(DEFAULT), true),
        ] {
            assert_eq!(shelf.shows(label, asked), shown, "{label} for {asked:?}");
        }
    }

    #[test]
    fn the_labels_are_written_down_and_read_back() {
        let shelf = shelf();
        assert_eq!(Shelf::read(&shelf.json()), Ok(shelf));
    }

    #[test]
    fn a_file_cannot_take_the_default_label_away_or_make_it_r18() {
        let read = Shelf::read(r#"{"labels": [{"id": "night", "name": "夜", "r18": true}]}"#)
            .expect("readable");
        assert_eq!(names(&read), ["未分類", "夜"], "put back in front");
        let read = Shelf::read(
            r#"{"labels": [{"id": "a", "name": "A"}, {"id": "default", "name": "ふつう", "r18": true}]}"#,
        )
        .expect("readable");
        assert_eq!(names(&read), ["A", "ふつう"], "left where it was");
        assert!(!read.r18(DEFAULT) && !read.r18("a"), "not R18");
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
        shelf.add(first.clone(), "A", false).expect("added");
        let second = shelf.fresh_id("20261125-101500", 0x1_2abc);
        assert_ne!(second, first);
        assert!(job::is_id(&second), "{second}");
    }

    #[test]
    fn a_job_found_in_the_r18_place_without_its_label_stays_in_an_r18_label() {
        let mut shelf = shelf();
        assert_eq!(shelf.recover("gone"), "gone");
        let label = shelf.get("gone").expect("made");
        assert!(label.r18, "R18");
        assert_eq!(label.name, "R18");
        assert_eq!(shelf.recover("gone-too"), "gone-too");
        assert_eq!(names(&shelf)[4], "R18 2", "a name of its own");

        let id = shelf.recover("not/an id");
        assert!(job::is_id(&id) && shelf.r18(&id), "{id}");
        assert_eq!(shelf.recover(".."), id, "one label for all of those");
        assert_eq!(shelf.recover(DEFAULT), id, "never the default label");
        assert_eq!(shelf.all().len(), 6);
    }

    #[test]
    fn the_label_a_job_is_recovered_under_is_always_r18() {
        let mut shelf = shelf();
        // a label that is there but is not R18 does not take the job: it would leave the zone
        let id = shelf.recover("work");
        assert_ne!(id, "work");
        assert!(shelf.r18(&id), "{id}");
        assert!(!shelf.r18("work"), "the ordinary label stays as it was");
        // nor does the label for such jobs, once someone has made it an ordinary one
        shelf.change(&id, None, Some(false)).expect("made ordinary");
        let other = shelf.recover("work");
        assert_ne!(other, id);
        assert!(shelf.r18(&other) && job::is_id(&other), "{other}");
        assert_eq!(
            shelf.recover("night"),
            "night",
            "an R18 label that is there"
        );
    }
}
