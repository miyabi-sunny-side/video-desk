//! The templates of the labels ([`template`]): read, taken from a still, changed, removed and
//! put in order under the lock of the book, so that a label that is made R18 or ordinary
//! meanwhile takes them along whole, with their pictures.
//!
//! The names and the prompts never go into the log: what an R18 label keeps is told to a
//! request that names it, and to nothing else.
use super::{Desk, Unchanged, ZONE, carry, keep_file, noise, stamp};
use crate::{
    job,
    label::{self, Shelf},
    model,
    template::{self, Template, Templates},
};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// A template as the desk tells it: with the name of its model, and whether that is on offer.
pub struct Told {
    pub template: Template,
    /// The name of the model it is made with: its own, or for one without, the one offered
    /// first. `None` for one without while no image model is on offer.
    pub model: Option<String>,
    /// Its model is on offer now: it can be made.
    pub offered: bool,
}

/// What a new template is taken from, and what it is given in the place of what it takes.
pub struct Taking<'a> {
    pub job: &'a str,
    pub take: u32,
    pub name: &'a str,
    /// The prompt to keep in the place of the one the take was sent.
    pub prompt: Option<&'a str>,
    /// The image model to keep in the place of the take's, by a name the settings have for it.
    pub model: Option<&'a str>,
}

impl Desk {
    /// The file the templates of `label` are kept in, while it is R18 or not.
    fn templates_file(&self, label: &str, r18: bool) -> PathBuf {
        template::place(&self.state_dir, ZONE, label, r18)
    }

    /// The directory the pictures of the templates of `label` lie in, while it is R18 or not.
    fn templates_shelf(&self, label: &str, r18: bool) -> PathBuf {
        template::shelf(&self.state_dir, ZONE, label, r18)
    }

    /// The templates kept for label `id`, which `labels` has: none while no file is there.
    fn kept_templates(&self, labels: &Shelf, id: &str) -> Result<Templates, Unchanged> {
        let label = labels.get(id).ok_or(label::Refusal::NoSuchLabel)?;
        read_templates(&self.templates_file(id, label.r18))
    }

    fn keep_templates(&self, id: &str, r18: bool, templates: &Templates) -> Result<(), Unchanged> {
        let file = self.templates_file(id, r18);
        let kept = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| keep_file(&file, templates.json().as_bytes()));
        kept.map_err(|e| Unchanged::Storage(e.to_string()))
    }

    /// The image model `name` names, as a template keeps it: the settings' name for it now.
    fn template_model(&self, name: &str) -> Result<template::Model, Unchanged> {
        let image = self.config.image.as_ref();
        let asked =
            image.and_then(|image| model::asked(&image.choices, &image.formerly, Some(name)));
        let choice = asked.ok_or(Unchanged::NoSuchModel)?;
        Ok(template::Model {
            name: choice.name.clone(),
            unet: choice.unet.clone(),
        })
    }

    /// The templates as the desk tells them ([`Told`]).
    fn told(&self, templates: &Templates) -> Vec<Told> {
        let choices = self
            .config
            .image
            .as_ref()
            .map_or(&[][..], |image| &image.choices[..]);
        let told = templates.all().iter().map(|one| {
            let on_offer = one.offered(choices);
            let model = match &one.model {
                Some(own) => Some(own.name.clone()),
                None => on_offer.map(|choice| choice.name.clone()),
            };
            Told {
                template: one.clone(),
                model,
                offered: on_offer.is_some(),
            }
        });
        told.collect()
    }

    /// Changes the templates of label `id` with `change`, and keeps them. Answers with what
    /// `change` answered, and the templates as they are then.
    fn change_templates<T>(
        &self,
        id: &str,
        change: impl FnOnce(&mut Templates) -> Result<T, template::Refusal>,
    ) -> Result<(T, Vec<Told>), Unchanged> {
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        let answer = change(&mut templates).map_err(Unchanged::Template)?;
        self.keep_templates(id, book.shelf.r18(id), &templates)?;
        Ok((answer, self.told(&templates)))
    }

    /// The templates of label `id`, in their order.
    pub fn templates(&self, id: &str) -> Result<Vec<Told>, Unchanged> {
        let book = self.lock();
        let templates = self.kept_templates(&book.shelf, id)?;
        Ok(self.told(&templates))
    }

    /// Adds a template after the others of label `id`, taken from a take of one of its jobs
    /// ([`template::drawn`]), with copies of the job's reference pictures. Answers with its id,
    /// and all of them.
    pub fn add_template(
        &self,
        id: &str,
        taking: &Taking,
    ) -> Result<(String, Vec<Told>), Unchanged> {
        let model = taking
            .model
            .map(|name| self.template_model(name))
            .transpose()?;
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        let job = book
            .jobs
            .iter()
            .find(|job| job.id == taking.job && job.label == id)
            .ok_or(Unchanged::Template(template::Refusal::NoSuchJob))?;
        let drawn = template::drawn(job, taking.take).map_err(Unchanged::Template)?;
        let fresh = templates.fresh_id(&stamp(), noise());
        let text = taking.prompt.unwrap_or(&drawn.text);
        let model = model.unwrap_or(drawn.model);
        let added = templates
            .add(fresh, taking.name, text, model, drawn.refs)
            .map_err(Unchanged::Template)?;
        let r18 = book.shelf.r18(id);
        let dir = added.dir(&self.templates_shelf(id, r18));
        let copied = copy_pictures(&self.dir(job), &dir, &added)
            .map_err(|e| Unchanged::Storage(e.to_string()))
            .and_then(|()| self.keep_templates(id, r18, &templates));
        if let Err(e) = copied {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        Ok((added.id, self.told(&templates)))
    }

    /// Gives template `one` of label `id` another name, prompt or model (by a name the settings
    /// have for an image model).
    pub fn change_template(
        &self,
        id: &str,
        one: &str,
        name: Option<&str>,
        prompt: Option<&str>,
        model: Option<&str>,
    ) -> Result<Vec<Told>, Unchanged> {
        let model = model.map(|name| self.template_model(name)).transpose()?;
        let ((), all) = self.change_templates(id, |templates| {
            templates.change(one, name, prompt, model).map(|_| ())
        })?;
        Ok(all)
    }

    /// Removes template `one` of label `id`, and its pictures after it.
    pub fn remove_template(&self, id: &str, one: &str) -> Result<Vec<Told>, Unchanged> {
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        let removed = templates.remove(one).map_err(Unchanged::Template)?;
        let r18 = book.shelf.r18(id);
        self.keep_templates(id, r18, &templates)?;
        let dir = removed.dir(&self.templates_shelf(id, r18));
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                warn!(label = %id, "the pictures of a removed template are left: {e}");
            }
            _ => {}
        }
        Ok(self.told(&templates))
    }

    /// Puts the templates of label `id` in the order of `asked`, their ids
    /// ([`Templates::arrange`]).
    pub fn arrange_templates(&self, id: &str, asked: &[String]) -> Result<Vec<Told>, Unchanged> {
        let ((), all) = self.change_templates(id, |templates| {
            templates.arrange(asked);
            Ok(())
        })?;
        Ok(all)
    }

    /// The file of one of the pictures of template `one` of label `id`, or of its small copy.
    #[must_use]
    pub fn template_picture(&self, id: &str, one: &str, file: &str) -> Option<PathBuf> {
        let book = self.lock();
        let templates = self.kept_templates(&book.shelf, id).ok()?;
        let template = templates.get(one).filter(|template| template.has(file))?;
        let kept_in = self.templates_shelf(id, book.shelf.r18(id));
        Some(template.dir(&kept_in).join(file))
    }

    /// Moves the templates of label `id`, and their pictures, into the zone (`r18`) or out of
    /// it. Called under the lock of the book, in the order [`Desk::change_label`] moves the
    /// files of its jobs.
    pub(super) fn lodge_templates(&self, id: &str, r18: bool) -> std::io::Result<()> {
        let (from, to) = (self.templates_file(id, !r18), self.templates_file(id, r18));
        if from.is_file() {
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir)?;
            }
            carry(&from, &to)?;
        }
        let (from, to) = (
            self.templates_shelf(id, !r18),
            self.templates_shelf(id, r18),
        );
        if from.is_dir() {
            std::fs::rename(&from, &to)?;
        }
        Ok(())
    }

    /// What a stopped server left: the templates of an R18 label outside the zone, in the
    /// middle of a move, go into it, and the models the settings call by another name now are
    /// called so in the templates.
    pub(super) fn tidy_templates(&self, labels: &Shelf) {
        for label in labels.all().iter().filter(|label| label.r18) {
            if let Err(e) = self.lodge_templates(&label.id, true) {
                warn!(label = %label.id, "the templates of an R18 label are not in its zone: {e}");
            }
        }
        let Some(image) = self.config.image.as_ref() else {
            return;
        };
        let mut renamed = 0;
        for label in labels.all() {
            let file = self.templates_file(&label.id, label.r18);
            let Ok(mut templates) = read_templates(&file) else {
                warn!(label = %label.id, "the templates of the label cannot be read");
                continue;
            };
            let these = templates.rename(&image.choices, &image.formerly);
            if these > 0
                && self
                    .keep_templates(&label.id, label.r18, &templates)
                    .is_ok()
            {
                renamed += these;
            }
        }
        if renamed > 0 {
            info!(
                templates = renamed,
                "a model is called by its new name in the templates"
            );
        }
    }

    /// The templates of a label that was removed go with it, and their pictures. Its id is
    /// never given again, so what is left behind when this fails is read by no label.
    pub(super) fn drop_templates(&self, id: &str) {
        for r18 in [false, true] {
            let gone = std::fs::remove_file(self.templates_file(id, r18))
                .or_else(not_there)
                .and_then(|()| std::fs::remove_dir_all(self.templates_shelf(id, r18)))
                .or_else(not_there);
            if let Err(e) = gone {
                warn!(label = %id, "the templates of a removed label are left: {e}");
            }
        }
    }
}

fn not_there(e: std::io::Error) -> std::io::Result<()> {
    if e.kind() == std::io::ErrorKind::NotFound {
        Ok(())
    } else {
        Err(e)
    }
}

/// The templates in `file`: none while it is not there.
fn read_templates(file: &Path) -> Result<Templates, Unchanged> {
    match std::fs::read_to_string(file) {
        Ok(text) => Templates::read(&text).map_err(Unchanged::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Templates::default()),
        Err(e) => Err(Unchanged::Storage(e.to_string())),
    }
}

/// Copies the reference pictures of `template`, and their small copies, from the directory of
/// the job they were taken from into the template's own.
fn copy_pictures(job: &Path, dir: &Path, template: &Template) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for picture in &template.refs {
        for file in [picture.file.clone(), job::thumb(&picture.file)] {
            std::fs::copy(job.join(&file), dir.join(&file))?;
        }
    }
    Ok(())
}
