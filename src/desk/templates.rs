//! The templates of the labels ([`template`]): read, taken from a still, changed, removed and
//! put in order under the lock of the book, so that a label that is made R18 or ordinary
//! meanwhile takes them along whole, with their pictures.
//!
//! The names and the prompts never go into the log: what an R18 label keeps is told to a
//! request that names it, and to nothing else.
use super::{
    Desk, Order, Refusal, Source, Templated, Unchanged, ZONE, carry, fresh_seed, keep_file, noise,
    now, now_micros, stamp,
};
use crate::{
    config::{ImageChoice, STILL_PICTURES, STILL_STEPS},
    job::{self, Job, Kind, Picture, Pictures, Slot, Step, Wording},
    label::{self, Shelf},
    model, picture,
    shot::Shape,
    template::{self, Flow, Template, Templates, Untaken},
};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// The templates an order names, in its order: each as it is when the order is taken, with its
/// model on offer and the directory its pictures lie in.
type Chosen = Vec<(Template, ImageChoice, PathBuf)>;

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

    /// Adds the pictures of `sources` after the reference pictures of template `one` of label
    /// `id`, read as an order reads its own: a picture of the zone is refused under an
    /// ordinary label. With the picture it changes, a still takes [`STILL_PICTURES`].
    pub async fn add_template_pictures(
        &self,
        id: &str,
        one: &str,
        sources: Vec<Source>,
    ) -> Result<Vec<Told>, Unchanged> {
        let most = STILL_PICTURES - 1;
        let (r18, had) = {
            let book = self.lock();
            let templates = self.kept_templates(&book.shelf, id)?;
            let template = templates
                .get(one)
                .ok_or(Unchanged::Template(template::Refusal::NoSuchTemplate))?;
            (book.shelf.r18(id), template.refs.len())
        };
        if had + sources.len() > most {
            return Err(Unchanged::Template(template::Refusal::TooManyRefs(most)));
        }
        let mut read = Vec::with_capacity(sources.len());
        for (n, source) in sources.into_iter().enumerate() {
            let slot = Slot::Reference(had + n + 1).name();
            let (bytes, origin) = self
                .bytes(source, r18)
                .await
                .map_err(|unread| Unchanged::Picture(unread.refusal(slot.clone())))?;
            let seen = tokio::task::spawn_blocking(move || {
                let kind = picture::inspect(&bytes)?;
                let small = picture::jpeg(&bytes, picture::THUMB_EDGE)?;
                Ok::<_, String>((bytes, small, kind))
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|seen| seen)
            .map_err(|message| Unchanged::Picture(Refusal::Picture { slot, message }))?;
            read.push((seen, origin));
        }
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        // read for an R18 label that is ordinary now, they may be of the zone: told so, and
        // added again they are read as the label is
        if r18 && !book.shelf.r18(id) {
            let slot = Slot::Reference(had + 1).name();
            return Err(Unchanged::Picture(Refusal::LabelZoned { slot }));
        }
        let r18 = book.shelf.r18(id);
        // the template as it is now, with the pictures named so far: each is named apart from
        // them
        let mut named = templates
            .get(one)
            .cloned()
            .ok_or(Unchanged::Template(template::Refusal::NoSuchTemplate))?;
        let dir = named.dir(&self.templates_shelf(id, r18));
        let (mut fresh, mut written) = (Vec::new(), Vec::new());
        let wrote = std::fs::create_dir_all(&dir).and_then(|()| {
            for ((bytes, small, kind), origin) in read {
                let file = template::picture_file(&named, kind.ext, &stamp(), noise());
                let thumb = job::thumb(&file);
                written.push(dir.join(&file));
                std::fs::write(dir.join(&file), bytes)?;
                written.push(dir.join(&thumb));
                std::fs::write(dir.join(&thumb), small)?;
                let picture = Picture {
                    file,
                    width: kind.width,
                    height: kind.height,
                    name: origin.name,
                    depot: origin.depot,
                };
                named.refs.push(picture.clone());
                fresh.push(picture);
            }
            Ok(())
        });
        let kept = wrote
            .map_err(|e| Unchanged::Storage(e.to_string()))
            .and_then(|()| {
                templates
                    .add_refs(one, fresh, most)
                    .map_err(Unchanged::Template)
            })
            .and_then(|_| self.keep_templates(id, r18, &templates));
        if let Err(e) = kept {
            for file in written {
                let _ = std::fs::remove_file(file);
            }
            return Err(e);
        }
        Ok(self.told(&templates))
    }

    /// Takes the reference picture `file` out of template `one` of label `id`, and its file
    /// and small copy after it.
    pub fn remove_template_picture(
        &self,
        id: &str,
        one: &str,
        file: &str,
    ) -> Result<Vec<Told>, Unchanged> {
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        let removed = templates
            .remove_ref(one, file)
            .map_err(Unchanged::Template)?;
        let r18 = book.shelf.r18(id);
        self.keep_templates(id, r18, &templates)?;
        let dir = templates
            .get(one)
            .map(|template| template.dir(&self.templates_shelf(id, r18)));
        for file in [removed.file.clone(), job::thumb(&removed.file)] {
            let gone = dir
                .as_ref()
                .map(|dir| std::fs::remove_file(dir.join(&file)));
            if let Some(Err(e)) = gone.map(|gone| gone.or_else(not_there)) {
                warn!(label = %id, "a picture taken out of a template is left: {e}");
            }
        }
        Ok(self.told(&templates))
    }

    /// Puts the reference pictures of template `one` of label `id` in the order of `asked`,
    /// their files ([`Templates::arrange_refs`]).
    pub fn arrange_template_pictures(
        &self,
        id: &str,
        one: &str,
        asked: &[String],
    ) -> Result<Vec<Told>, Unchanged> {
        let ((), all) = self.change_templates(id, |templates| {
            templates.arrange_refs(one, asked).map(|_| ())
        })?;
        Ok(all)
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

    /// The flow label `id` keeps: the templates it orders a still in, without those removed
    /// since, and how many takes.
    pub fn flow(&self, id: &str) -> Result<Flow, Unchanged> {
        let book = self.lock();
        Ok(self.kept_templates(&book.shelf, id)?.flow())
    }

    /// Keeps `flow` as label `id`'s ([`Templates::set_flow`]), and answers with it as it is
    /// kept.
    pub fn set_flow(&self, id: &str, flow: Flow) -> Result<Flow, Unchanged> {
        let book = self.lock();
        let mut templates = self.kept_templates(&book.shelf, id)?;
        let kept = templates
            .set_flow(flow, STILL_STEPS)
            .map_err(Unchanged::Flow)?;
        self.keep_templates(id, book.shelf.r18(id), &templates)?;
        Ok(kept)
    }

    /// The templates order `ids` of `label` names, in their order, as they are now, each with
    /// its model on offer and where its pictures lie; and whether the label is R18.
    fn ordered_templates(&self, label: &str, ids: &[String]) -> Result<(bool, Chosen), Refusal> {
        let image = self.config.image.as_ref();
        let image = image.ok_or(Refusal::StillsNotOffered)?;
        let book = self.lock();
        let zoned = book.shelf.get(label).ok_or(Refusal::NoSuchLabel)?.r18;
        let templates = self
            .kept_templates(&book.shelf, label)
            .map_err(|e| match e {
                Unchanged::Storage(message) => Refusal::Storage(message),
                _ => Refusal::NoSuchLabel,
            })?;
        let kept_in = self.templates_shelf(label, zoned);
        let chosen = templates
            .chosen(ids, &image.choices, STILL_STEPS)
            .map_err(|untaken| match untaken {
                Untaken::NotOffered(name) => Refusal::Templates(Templated::NotOffered(name)),
                Untaken::TooMany(most) => Refusal::TooManySteps(most),
                Untaken::None | Untaken::NoSuchTemplate | Untaken::Takes(_) => {
                    Refusal::Templates(Templated::NoSuchTemplate)
                }
            })?
            .into_iter()
            .map(|(one, model)| (one.clone(), model.clone(), one.dir(&kept_in)))
            .collect();
        Ok((zoned, chosen))
    }

    /// Keeps the picture `base` of an order of the templates `chosen` in `dir`, and copies of
    /// the templates' pictures: answers with the job's pictures, and the steps after the first.
    async fn keep_templated(
        &self,
        dir: &Path,
        base: Source,
        chosen: &Chosen,
        zoned: bool,
    ) -> Result<(Pictures, Vec<Step>), Refusal> {
        let storage = |e: std::io::Error| Refusal::Storage(e.to_string());
        let base = self.keep(dir, Slot::Base, base, zoned).await?;
        let mut pictures = Pictures {
            base: Some(base),
            ..Pictures::default()
        };
        let mut steps = Vec::with_capacity(chosen.len().saturating_sub(1));
        for (k, (one, model, from)) in chosen.iter().enumerate() {
            let slot = |n| {
                if k == 0 {
                    Slot::Reference(n)
                } else {
                    Slot::StepReference(k + 1, n)
                }
            };
            let refs = copied(from, dir, &one.refs, slot).map_err(storage)?;
            if k == 0 {
                pictures.refs = refs;
            } else {
                steps.push(Step {
                    instruction: one.name.clone(),
                    refs,
                    prompt: Some(one.text.clone()),
                    gist: None,
                    model: Some(model.clone()),
                });
            }
        }
        Ok((pictures, steps))
    }

    /// Takes an order of templates: a still of the picture it brings, a step for each template
    /// it names, in their order, with the template's name as its words, its prompt as it is,
    /// copies of its pictures and its model on offer; as many takes as it asks for, the first
    /// with the seed it names. What the templates are then is the job's: they may change or
    /// go afterwards. The LLM writes nothing for it.
    pub(super) async fn order_templates(&self, order: Order) -> Result<Job, Refusal> {
        let alone = order.kind == Kind::Still
            && order.instruction.trim().is_empty()
            && !order.raw
            && order.prompt.is_none()
            && order.clip_prompts.is_empty()
            && order.steps.is_empty()
            && order.refs.is_empty()
            && order.models.is_empty()
            && order.first.is_none()
            && order.last.is_none()
            && order.sample_steps.is_none()
            && order.megapixels.is_none();
        if !alone {
            return Err(Refusal::Templates(Templated::Alone));
        }
        let base = order
            .base
            .ok_or(Refusal::Templates(Templated::BaseMissing))?;
        let takes = order.takes.unwrap_or(1);
        if !(1..=template::TAKES).contains(&takes) {
            return Err(Refusal::Templates(Templated::Takes(template::TAKES)));
        }
        let label = order.label.unwrap_or_else(label::default_id);
        let (zoned, chosen) = self.ordered_templates(&label, &order.templates)?;
        let (id, dir) = self
            .room(zoned)
            .map_err(|e| Refusal::Storage(e.to_string()))?;
        let (pictures, steps) = match self.keep_templated(&dir, base, &chosen, zoned).await {
            Ok(kept) => kept,
            Err(refusal) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(refusal);
            }
        };
        let shape = pictures
            .base
            .as_ref()
            .map_or(Shape::Wide, |base| Shape::of(base.width, base.height));
        let (first, model, _) = &chosen[0];
        let micros = now_micros();
        let mut job = Job {
            id,
            created_unix: now(),
            created_micros: micros,
            instruction: first.name.clone(),
            setting: String::new(),
            raw: false,
            seconds: 0,
            shape,
            background: crate::job::Background::Scene,
            pictures,
            prompt: Some(first.text.clone()),
            clip_prompts: Vec::new(),
            wording: Wording::Given,
            gist: None,
            label,
            place: 0,
            model: None,
            kind: Kind::Still,
            image_model: Some(model.clone()),
            steps,
            takes: Vec::new(),
            chosen: None,
            last_take: 0,
            pictures_left: false,
            // their pictures were left in the depot with the jobs they were taken from
            filing: Vec::new(),
            others: Vec::new(),
            templates: order.templates,
            milestone: false,
            archived: false,
            cut: false,
            between: None,
            source: None,
            zoned,
        };
        let more = vec![(None, None); takes as usize - 1];
        job.add_takes(vec![(None, None)], order.seed, fresh_seed, micros, now());
        job.add_takes(more, None, fresh_seed, micros, now());
        self.admit(&mut job)?;
        self.wake_workers();
        Ok(job)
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

/// Copies the pictures `refs` of a template, and their small copies, from its directory `from`
/// into a job's `to`, each under the name of its slot (`slot` of its number, from 1). Answers
/// with them as the job has them.
fn copied(
    from: &Path,
    to: &Path,
    refs: &[Picture],
    slot: impl Fn(usize) -> Slot,
) -> std::io::Result<Vec<Picture>> {
    let mut copies = Vec::with_capacity(refs.len());
    for (n, picture) in refs.iter().enumerate() {
        let file = slot(n + 1).file(picture::ext(&picture.file));
        std::fs::copy(from.join(&picture.file), to.join(&file))?;
        std::fs::copy(
            from.join(job::thumb(&picture.file)),
            to.join(job::thumb(&file)),
        )?;
        copies.push(Picture {
            file,
            ..picture.clone()
        });
    }
    Ok(copies)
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
