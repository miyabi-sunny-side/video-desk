//! The phrases of the labels ([`phrase`]): read, added, changed, removed and put in order
//! under the lock of the book, so that a label that is made R18 or ordinary meanwhile takes
//! them along whole.
//!
//! The words and the names never go into the log: what an R18 label keeps is told to a
//! request that names it, and to nothing else.
use super::{Desk, Unchanged, ZONE, carry, keep_file, noise, stamp};
use crate::{
    label::{self, Shelf},
    phrase::{self, Phrase, Phrases},
};
use std::path::PathBuf;
use tracing::warn;

impl Desk {
    /// The file the phrases of `label` are kept in, while it is R18 or not.
    fn phrases_file(&self, label: &str, r18: bool) -> PathBuf {
        phrase::place(&self.state_dir, ZONE, label, r18)
    }

    /// The phrases kept for label `id`, which `labels` has: none while no file is there.
    fn kept_phrases(&self, labels: &Shelf, id: &str) -> Result<Phrases, Unchanged> {
        let label = labels.get(id).ok_or(label::Refusal::NoSuchLabel)?;
        match std::fs::read_to_string(self.phrases_file(id, label.r18)) {
            Ok(text) => Phrases::read(&text).map_err(Unchanged::Storage),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Phrases::default()),
            Err(e) => Err(Unchanged::Storage(e.to_string())),
        }
    }

    /// Changes the phrases of label `id` with `change`, and keeps them. Answers with what
    /// `change` answered, and the phrases as they are then.
    fn change_phrases<T>(
        &self,
        id: &str,
        change: impl FnOnce(&mut Phrases) -> Result<T, phrase::Refusal>,
    ) -> Result<(T, Vec<Phrase>), Unchanged> {
        let book = self.lock();
        let mut phrases = self.kept_phrases(&book.shelf, id)?;
        let answer = change(&mut phrases).map_err(Unchanged::Phrase)?;
        let r18 = book.shelf.r18(id);
        let file = self.phrases_file(id, r18);
        let kept = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| keep_file(&file, phrases.json().as_bytes()));
        kept.map_err(|e| Unchanged::Storage(e.to_string()))?;
        Ok((answer, phrases.all().to_vec()))
    }

    /// The phrases of label `id`, in their order.
    pub fn phrases(&self, id: &str) -> Result<Vec<Phrase>, Unchanged> {
        let book = self.lock();
        let phrases = self.kept_phrases(&book.shelf, id)?;
        Ok(phrases.all().to_vec())
    }

    /// Adds a phrase after the others of label `id`. Answers with it, and all of them.
    pub fn add_phrase(
        &self,
        id: &str,
        name: &str,
        text: &str,
    ) -> Result<(Phrase, Vec<Phrase>), Unchanged> {
        self.change_phrases(id, |phrases| {
            let fresh = phrases.fresh_id(&stamp(), noise());
            phrases.add(fresh, name, text)
        })
    }

    /// Gives phrase `phrase` of label `id` another name, or other words.
    pub fn change_phrase(
        &self,
        id: &str,
        phrase: &str,
        name: Option<&str>,
        text: Option<&str>,
    ) -> Result<Vec<Phrase>, Unchanged> {
        let (_, all) = self.change_phrases(id, |phrases| phrases.change(phrase, name, text))?;
        Ok(all)
    }

    pub fn remove_phrase(&self, id: &str, phrase: &str) -> Result<Vec<Phrase>, Unchanged> {
        let ((), all) = self.change_phrases(id, |phrases| phrases.remove(phrase))?;
        Ok(all)
    }

    /// Puts the phrases of label `id` in the order of `asked`, their ids ([`Phrases::arrange`]).
    pub fn arrange_phrases(&self, id: &str, asked: &[String]) -> Result<Vec<Phrase>, Unchanged> {
        let ((), all) = self.change_phrases(id, |phrases| {
            phrases.arrange(asked);
            Ok(())
        })?;
        Ok(all)
    }

    /// Moves the phrases of label `id` into the zone (`r18`) or out of it. Called under the
    /// lock of the book, in the order [`Desk::change_label`] moves the files of its jobs.
    pub(super) fn lodge_phrases(&self, id: &str, r18: bool) -> std::io::Result<()> {
        let (from, to) = (self.phrases_file(id, !r18), self.phrases_file(id, r18));
        if !from.is_file() {
            return Ok(());
        }
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        carry(&from, &to)
    }

    /// The phrases of an R18 label that a stopped server left outside the zone, in the middle
    /// of a move, go into it.
    pub(super) fn tidy_phrases(&self, labels: &Shelf) {
        for label in labels.all().iter().filter(|label| label.r18) {
            if let Err(e) = self.lodge_phrases(&label.id, true) {
                warn!(label = %label.id, "the phrases of an R18 label are not in its zone: {e}");
            }
        }
    }

    /// The phrases of a label that was removed go with it. Its id is never given again, so
    /// what is left behind when this fails is read by no label.
    pub(super) fn drop_phrases(&self, id: &str) {
        for r18 in [false, true] {
            match std::fs::remove_file(self.phrases_file(id, r18)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    warn!(label = %id, "the phrases of a removed label are left: {e}");
                }
                _ => {}
            }
        }
    }
}
