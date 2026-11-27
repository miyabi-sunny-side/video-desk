//! Phrases: the instructions a label keeps for its stills, to be called up on a row of the
//! form instead of being written again. Each has a short name, which it may go without, and
//! the words a row says.
//!
//! The phrases of a label lie in a file of their own, beside the label's zone: those of an R18
//! label under the zone's directory, the others outside it ([`place`]), so that the words
//! written for an R18 label never lie where a tool that reads files goes. Nothing here touches
//! a file.
use crate::{job, order};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The most phrases one label keeps.
pub const MOST: usize = 50;
/// The most characters the name of a phrase has.
pub const NAME_MAX: usize = 24;
/// The most characters the words of a phrase have.
pub const TEXT_MAX: usize = 500;
/// The directory, under the state directory and under the zone's, the phrases are kept in.
pub const DIR: &str = "phrases";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phrase {
    pub id: String,
    /// What it is called in a menu; empty for one that goes by the head of its words.
    #[serde(default)]
    pub name: String,
    /// What a row says once it is called up there.
    pub text: String,
}

/// Why the phrases were not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    TextEmpty,
    TextTooLong,
    NameTooLong,
    /// Another phrase of the label has the words.
    Taken,
    /// The label keeps [`MOST`] phrases already.
    Full,
    NoSuchPhrase,
}

/// Words as they are kept: the line breaks a browser sends as the user typed them, without
/// the space around them and without other control characters.
pub fn text(raw: &str) -> Result<String, Refusal> {
    let lines = raw.replace("\r\n", "\n").replace('\r', "\n");
    let kept: String = lines
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    let text = kept.trim();
    if text.is_empty() {
        Err(Refusal::TextEmpty)
    } else if text.chars().count() > TEXT_MAX {
        Err(Refusal::TextTooLong)
    } else {
        Ok(text.to_owned())
    }
}

/// A name as it is kept: on one line, without the space around it. It may be empty.
pub fn name(raw: &str) -> Result<String, Refusal> {
    let shown: String = raw
        .chars()
        .filter(|c| c.is_whitespace() || !c.is_control())
        .collect();
    let name = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > NAME_MAX {
        Err(Refusal::NameTooLong)
    } else {
        Ok(name)
    }
}

/// The file the phrases of label `label` are kept in, under the state directory `state`:
/// within the zone (`zone`, the directory under it that holds what belongs to R18 labels)
/// when the label is R18. `label` is an id ([`job::is_id`]), which is a name of a file.
#[must_use]
pub fn place(state: &Path, zone: &str, label: &str, r18: bool) -> PathBuf {
    let home = if r18 {
        state.join(zone).join(DIR)
    } else {
        state.join(DIR)
    };
    home.join(format!("{label}.json"))
}

/// The file the phrases are kept in.
#[derive(Serialize, Deserialize)]
struct Kept {
    phrases: Vec<Phrase>,
}

/// The phrases of one label, in the order of its menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phrases(Vec<Phrase>);

impl Phrases {
    /// Reads what [`Phrases::json`] wrote.
    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(bad) = kept.phrases.iter().find(|phrase| !job::is_id(&phrase.id)) {
            return Err(format!("{:?} cannot be the id of a phrase", bad.id));
        }
        Ok(Self(kept.phrases))
    }

    #[must_use]
    pub fn json(&self) -> String {
        json!({"phrases": self.0}).to_string()
    }

    #[must_use]
    pub fn all(&self) -> &[Phrase] {
        &self.0
    }

    /// Whether a phrase other than `id` has the words.
    fn taken(&self, text: &str, id: &str) -> bool {
        self.0
            .iter()
            .any(|phrase| phrase.text == text && phrase.id != id)
    }

    /// An id no phrase has, from a timestamp and some noise.
    #[must_use]
    pub fn fresh_id(&self, stamp: &str, noise: u32) -> String {
        let mut noise = noise;
        loop {
            let id = job::id(stamp, noise);
            if self.0.iter().all(|phrase| phrase.id != id) {
                return id;
            }
            noise = noise.wrapping_add(1);
        }
    }

    /// Adds a phrase after the others.
    pub fn add(&mut self, id: String, name: &str, words: &str) -> Result<Phrase, Refusal> {
        let text = text(words)?;
        let name = self::name(name)?;
        if self.taken(&text, &id) {
            return Err(Refusal::Taken);
        }
        if self.0.len() >= MOST {
            return Err(Refusal::Full);
        }
        let phrase = Phrase { id, name, text };
        self.0.push(phrase.clone());
        Ok(phrase)
    }

    /// Gives a phrase another name, or other words: what is `None` stays as it is.
    pub fn change(
        &mut self,
        id: &str,
        name: Option<&str>,
        words: Option<&str>,
    ) -> Result<Phrase, Refusal> {
        let text = words.map(text).transpose()?;
        let name = name.map(self::name).transpose()?;
        if text.as_deref().is_some_and(|text| self.taken(text, id)) {
            return Err(Refusal::Taken);
        }
        let phrase = self
            .0
            .iter_mut()
            .find(|phrase| phrase.id == id)
            .ok_or(Refusal::NoSuchPhrase)?;
        if let Some(name) = name {
            phrase.name = name;
        }
        if let Some(text) = text {
            phrase.text = text;
        }
        Ok(phrase.clone())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), Refusal> {
        let at = self
            .0
            .iter()
            .position(|phrase| phrase.id == id)
            .ok_or(Refusal::NoSuchPhrase)?;
        self.0.remove(at);
        Ok(())
    }

    /// Puts the phrases in the order of `asked`, their ids, as [`order::settled`] reads a list
    /// that may be older than the phrases: an id that is not one of them is passed over, and
    /// the phrases it does not name follow in the order they have.
    pub fn arrange(&mut self, asked: &[String]) {
        let current: Vec<&str> = self.0.iter().map(|phrase| phrase.id.as_str()).collect();
        let settled = order::settled(&current, asked);
        let mut left = std::mem::take(&mut self.0);
        for id in settled {
            if let Some(at) = left.iter().position(|phrase| phrase.id == id) {
                self.0.push(left.remove(at));
            }
        }
        self.0.append(&mut left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrases() -> Phrases {
        let mut phrases = Phrases::default();
        phrases
            .add("a".into(), "白", "背景を白にする")
            .expect("one");
        phrases.add("b".into(), "", "影を消す").expect("another");
        phrases
    }

    fn texts(phrases: &Phrases) -> Vec<&str> {
        phrases.all().iter().map(|one| one.text.as_str()).collect()
    }

    #[test]
    fn words_keep_their_lines_without_the_space_around_them() {
        assert_eq!(text("  背景を白にする \n"), Ok("背景を白にする".into()));
        assert_eq!(
            text("一行目\r\n二行目\r三行目"),
            Ok("一行目\n二行目\n三行目".into())
        );
        assert_eq!(text("a\u{0}b\tc"), Ok("ab\tc".into()));
        assert_eq!(text(" \n\t"), Err(Refusal::TextEmpty));
        assert_eq!(text(&"あ".repeat(TEXT_MAX)), Ok("あ".repeat(TEXT_MAX)));
        assert_eq!(text(&"あ".repeat(TEXT_MAX + 1)), Err(Refusal::TextTooLong));
    }

    #[test]
    fn names_stay_on_one_line_and_may_be_empty() {
        assert_eq!(name("  白い \n 背景 "), Ok("白い 背景".into()));
        assert_eq!(name(" "), Ok(String::new()));
        assert_eq!(name(&"あ".repeat(NAME_MAX)), Ok("あ".repeat(NAME_MAX)));
        assert_eq!(name(&"あ".repeat(NAME_MAX + 1)), Err(Refusal::NameTooLong));
    }

    #[test]
    fn phrases_are_added_after_the_others_and_the_same_words_only_once() {
        let mut phrases = phrases();
        assert_eq!(texts(&phrases), ["背景を白にする", "影を消す"]);
        assert_eq!(phrases.all()[0].name, "白");
        assert_eq!(phrases.all()[1].name, "", "no name");
        assert_eq!(
            phrases.add("c".into(), "別の名前", " 背景を白にする "),
            Err(Refusal::Taken)
        );
        assert_eq!(
            phrases.add("c".into(), "名前", "  "),
            Err(Refusal::TextEmpty)
        );
        assert_eq!(
            phrases.add("c".into(), &"あ".repeat(NAME_MAX + 1), "線を太くする"),
            Err(Refusal::NameTooLong)
        );
        assert_eq!(
            texts(&phrases),
            ["背景を白にする", "影を消す"],
            "nothing was added"
        );
    }

    #[test]
    fn a_label_keeps_so_many_phrases_and_no_more() {
        let mut phrases = Phrases::default();
        for n in 0..MOST {
            phrases
                .add(format!("p{n}"), "", &format!("指示 {n}"))
                .expect("room");
        }
        assert_eq!(
            phrases.add("last".into(), "", "もう一つ"),
            Err(Refusal::Full)
        );
        assert_eq!(phrases.all().len(), MOST);
        phrases.remove("p0").expect("removed");
        phrases
            .add("last".into(), "", "もう一つ")
            .expect("room again");
    }

    #[test]
    fn a_phrase_gets_another_name_or_other_words() {
        let mut phrases = phrases();
        let renamed = phrases.change("b", Some(" 影 "), None).expect("renamed");
        assert_eq!(
            (renamed.name.as_str(), renamed.text.as_str()),
            ("影", "影を消す")
        );
        let reworded = phrases
            .change("b", None, Some("影を薄くする"))
            .expect("reworded");
        assert_eq!(
            (reworded.name.as_str(), reworded.text.as_str()),
            ("影", "影を薄くする")
        );
        phrases
            .change("b", Some(""), Some("影を薄くする"))
            .expect("its own words are not taken, and the name may go");
        assert_eq!(phrases.all()[1].name, "");

        assert_eq!(
            phrases.change("b", Some("x"), Some("背景を白にする")),
            Err(Refusal::Taken)
        );
        assert_eq!(phrases.change("b", None, Some("")), Err(Refusal::TextEmpty));
        assert_eq!(
            phrases.all()[1].text,
            "影を薄くする",
            "a refused change changes nothing"
        );
        assert_eq!(phrases.all()[1].name, "");
        assert_eq!(
            phrases.change("x", Some("x"), None),
            Err(Refusal::NoSuchPhrase)
        );
    }

    #[test]
    fn a_phrase_is_removed() {
        let mut phrases = phrases();
        assert_eq!(phrases.remove("x"), Err(Refusal::NoSuchPhrase));
        assert_eq!(phrases.remove("a"), Ok(()));
        assert_eq!(texts(&phrases), ["影を消す"]);
    }

    #[test]
    fn phrases_are_put_in_an_order_that_may_be_older_than_they_are() {
        let mut phrases = phrases();
        phrases
            .add("c".into(), "", "線を太くする")
            .expect("a third");
        phrases.arrange(&["c".into(), "a".into(), "b".into()]);
        assert_eq!(
            texts(&phrases),
            ["線を太くする", "背景を白にする", "影を消す"]
        );
        // a phrase that is gone is passed over, one that came since follows
        phrases.arrange(&["b".into(), "gone".into(), "b".into(), "c".into()]);
        assert_eq!(
            texts(&phrases),
            ["影を消す", "線を太くする", "背景を白にする"]
        );
        phrases.arrange(&[]);
        assert_eq!(
            texts(&phrases),
            ["影を消す", "線を太くする", "背景を白にする"]
        );
    }

    #[test]
    fn the_phrases_are_written_down_and_read_back() {
        let phrases = phrases();
        let json = phrases.json();
        assert_eq!(Phrases::read(&json), Ok(phrases));
        // a phrase without a name: as the file of one written by hand
        let read =
            Phrases::read(r#"{"phrases": [{"id": "a", "text": "影を消す"}]}"#).expect("readable");
        assert_eq!(read.all()[0].name, "");
        for bad in ["", "[]", r#"{"phrases": [{"id": "a/b", "text": "x"}]}"#] {
            assert!(Phrases::read(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn fresh_ids_are_not_ids_in_use() {
        let mut phrases = Phrases::default();
        let first = phrases.fresh_id("20261127-101500", 0x2abc);
        assert_eq!(first, "20261127-101500-2abc");
        phrases.add(first.clone(), "", "影を消す").expect("added");
        let second = phrases.fresh_id("20261127-101500", 0x2abc);
        assert_ne!(second, first);
        assert!(job::is_id(&second), "{second}");
    }

    #[test]
    fn the_phrases_of_an_r18_label_lie_in_the_zone_and_the_others_outside_it() {
        let state = Path::new("/state");
        assert_eq!(
            place(state, "r18", "20261127-101500-2abc", false),
            Path::new("/state/phrases/20261127-101500-2abc.json")
        );
        assert_eq!(
            place(state, "r18", "20261127-101500-2abc", true),
            Path::new("/state/r18/phrases/20261127-101500-2abc.json")
        );
    }
}
