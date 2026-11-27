//! Templates: what a label keeps of a still that came out well, to make it again from another
//! picture. Each has a name, the prompt its image model was sent as it is (no LLM writes it
//! again), the model, and the reference pictures that went with it.
//!
//! The templates of a label lie in a file of their own, beside the label's zone: those of an
//! R18 label under the zone's directory, the others outside it ([`place`]), so that what was
//! written for an R18 label never lies where a tool that reads files goes. Their pictures lie
//! in a directory beside that file ([`shelf`]), one directory to a template. The file keeps
//! the place and the form of the phrases of the versions before, which are templates without
//! a model or pictures: those versions read the templates as phrases, and these the phrases as
//! templates. Nothing here touches a file.
use crate::{
    job::{self, Job, Kind, Phase, Picture},
    model::{self, Offer},
    order,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The most templates one label keeps.
pub const MOST: usize = 50;
/// The most characters the name of a template has.
pub const NAME_MAX: usize = 24;
/// The most characters its prompt has: more than the paragraph the LLM writes.
pub const PROMPT_MAX: usize = 4000;
/// The directory, under the state directory and under the zone's, the templates are kept in:
/// that of the phrases they took the place of.
pub const DIR: &str = "phrases";

/// The image model a template is made with: by its name, and its file (a model of another
/// file is another model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub name: String,
    pub unet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    /// Never empty: that of a phrase without one is the head of its words ([`head`]).
    #[serde(default)]
    pub name: String,
    /// The prompt, as the image model is sent it; under the key the words of the phrases had.
    pub text: String,
    /// `None` for a phrase of the versions before: made with the model offered first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Model>,
    /// Its reference pictures, as the job it was taken from had them, in their order: kept in
    /// its directory ([`Template::dir`]) with their small copies ([`job::thumb`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<Picture>,
}

impl Template {
    /// The directory its pictures lie in, under the directory of its label's ([`shelf`]).
    #[must_use]
    pub fn dir(&self, under: &Path) -> PathBuf {
        under.join(&self.id)
    }

    /// Whether `file` is one of its pictures or one of their small copies.
    #[must_use]
    pub fn has(&self, file: &str) -> bool {
        let files = self.refs.iter().map(|picture| picture.file.as_str());
        files
            .clone()
            .any(|kept| kept == file || job::thumb(kept) == file)
    }

    /// The model on offer it is made with: its own while the settings offer one of that name
    /// and file, or for one without, the one offered first. `None` when its model is not on
    /// offer now.
    #[must_use]
    pub fn offered<'a, T: Offer>(&self, choices: &'a [T]) -> Option<&'a T> {
        match &self.model {
            Some(own) => choices
                .iter()
                .find(|choice| choice.name() == own.name && choice.unet() == own.unet),
            None => model::offered(choices),
        }
    }
}

/// Why the templates were not changed, or a template was not taken from a still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NameEmpty,
    NameTooLong,
    /// Another template of the label has the name.
    NameTaken,
    PromptEmpty,
    PromptTooLong,
    /// The label keeps [`MOST`] templates already.
    Full,
    NoSuchTemplate,
    /// The job is not one of the label's.
    NoSuchJob,
    /// The job is not a still of one step with a picture to change.
    NotOneStep,
    /// The take is not one of the job's, or it has not made its still.
    NotMade,
    /// The template would have more reference pictures than this, the most a still takes
    /// beside the picture it changes.
    TooManyRefs(usize),
    /// The template has no reference picture of that file.
    NoSuchPicture,
}

/// A prompt as it is kept: the line breaks a browser sends as the user typed them, without the
/// space around them and without other control characters.
pub fn prompt(raw: &str) -> Result<String, Refusal> {
    let lines = raw.replace("\r\n", "\n").replace('\r', "\n");
    let kept: String = lines
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    let text = kept.trim();
    if text.is_empty() {
        Err(Refusal::PromptEmpty)
    } else if text.chars().count() > PROMPT_MAX {
        Err(Refusal::PromptTooLong)
    } else {
        Ok(text.to_owned())
    }
}

/// A name as it is kept: on one line, without the space around it.
pub fn name(raw: &str) -> Result<String, Refusal> {
    let shown = one_line(raw);
    if shown.is_empty() {
        Err(Refusal::NameEmpty)
    } else if shown.chars().count() > NAME_MAX {
        Err(Refusal::NameTooLong)
    } else {
        Ok(shown)
    }
}

fn one_line(raw: &str) -> String {
    let shown: String = raw
        .chars()
        .filter(|c| c.is_whitespace() || !c.is_control())
        .collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name of a template that came without one, a phrase of the versions before: the head of
/// its words, on one line, as long as a name may be.
#[must_use]
pub fn head(text: &str) -> String {
    one_line(text).chars().take(NAME_MAX).collect()
}

/// The file the templates of label `label` are kept in, under the state directory `state`:
/// within the zone (`zone`, the directory under it that holds what belongs to R18 labels)
/// when the label is R18. `label` is an id ([`job::is_id`]), which is a name of a file.
#[must_use]
pub fn place(state: &Path, zone: &str, label: &str, r18: bool) -> PathBuf {
    home(state, zone, r18).join(format!("{label}.json"))
}

/// The directory the pictures of the templates of label `label` lie in, beside [`place`].
#[must_use]
pub fn shelf(state: &Path, zone: &str, label: &str, r18: bool) -> PathBuf {
    home(state, zone, r18).join(label)
}

fn home(state: &Path, zone: &str, r18: bool) -> PathBuf {
    if r18 {
        state.join(zone).join(DIR)
    } else {
        state.join(DIR)
    }
}

/// What a template takes from a still that came out well: the prompt its take was sent, in
/// the tags of the take's model, the model, and the job's reference pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub text: String,
    pub model: Model,
    pub refs: Vec<Picture>,
}

/// What a template takes from take `n` of `job`: a still of one step, with a picture to
/// change, whose take has made its picture.
pub fn drawn(job: &Job, n: u32) -> Result<Drawn, Refusal> {
    let one_step = job.kind == Kind::Still && job.steps.is_empty();
    if !one_step || job.pictures.base.is_none() {
        return Err(Refusal::NotOneStep);
    }
    let take = job.take(n).ok_or(Refusal::NotMade)?;
    if take.phase != Phase::Done || take.video.is_none() {
        return Err(Refusal::NotMade);
    }
    let text = job.sent(take).ok_or(Refusal::NotMade)?;
    let choice = job.made_with(take).1.ok_or(Refusal::NotMade)?;
    Ok(Drawn {
        text,
        model: Model {
            name: choice.name.clone(),
            unet: choice.unet.clone(),
        },
        refs: job.pictures.refs.clone(),
    })
}

/// The name of a reference picture added to template `one`, a file of the kind `ext`: one it
/// does not have, nor the small copy of, from a timestamp and some noise. A name taken from a
/// picture added before and taken out again would have the page show the picture before.
#[must_use]
pub fn picture_file(one: &Template, ext: &str, stamp: &str, noise: u32) -> String {
    let mut noise = noise;
    loop {
        let file = format!("ref-{}.{ext}", job::id(stamp, noise));
        if !one.has(&file) && !one.has(&job::thumb(&file)) {
            return file;
        }
        noise = noise.wrapping_add(1);
    }
}

/// The most takes an order of templates asks for.
pub const TAKES: u32 = 8;

/// The templates a label orders a still in when it is asked for (its workflow): their ids, in
/// the order of the steps, and how many takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    #[serde(default)]
    pub templates: Vec<String>,
    #[serde(default = "one")]
    pub takes: u32,
}

fn one() -> u32 {
    1
}

impl Default for Flow {
    fn default() -> Self {
        Self {
            templates: Vec::new(),
            takes: 1,
        }
    }
}

/// Why templates were not taken for an order, or not kept as a flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Untaken {
    /// None was named.
    None,
    /// One that was named is not one of the label's.
    NoSuchTemplate,
    /// The model of the template of this name is not on offer.
    NotOffered(String),
    /// More were named than a still has steps: this many at most.
    TooMany(usize),
    /// So many takes are not asked for: from 1 to this many.
    Takes(u32),
}

/// The file the templates are kept in, with their flow; a file of the versions before has
/// none, and they do not write one.
#[derive(Serialize, Deserialize)]
struct Kept {
    phrases: Vec<Template>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flow: Option<Flow>,
}

/// The templates of one label, in their order, and the flow it keeps of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Templates(Vec<Template>, Option<Flow>);

impl Templates {
    /// Reads what [`Templates::json`] wrote, or a version before wrote of its phrases.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(bad) = kept.phrases.iter().find(|one| !job::is_id(&one.id)) {
            return Err(format!("{:?} cannot be the id of a template", bad.id));
        }
        for one in &mut kept.phrases {
            if one.name.trim().is_empty() {
                one.name = head(&one.text);
            }
        }
        Ok(Self(kept.phrases, kept.flow))
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string(&Kept {
            phrases: self.0.clone(),
            flow: self.1.clone(),
        })
        .unwrap_or_else(|_| json!({"phrases": self.0}).to_string())
    }

    /// The flow the label keeps, without the templates that were removed since.
    #[must_use]
    pub fn flow(&self) -> Flow {
        let mut flow = self.1.clone().unwrap_or_default();
        flow.templates.retain(|id| self.get(id).is_some());
        flow
    }

    /// Keeps `flow` as the label's, of at most `most` templates: those it names that are not
    /// the label's are passed over. Answers with it as it is kept.
    pub fn set_flow(&mut self, flow: Flow, most: usize) -> Result<Flow, Untaken> {
        if !(1..=TAKES).contains(&flow.takes) {
            return Err(Untaken::Takes(TAKES));
        }
        if flow.templates.len() > most {
            return Err(Untaken::TooMany(most));
        }
        self.1 = Some(flow);
        let kept = self.flow();
        self.1 = Some(kept.clone());
        Ok(kept)
    }

    /// The templates `ids` name, in their order, each with the model on offer among `choices`
    /// it is made with ([`Template::offered`]): what an order of at most `most` of them is
    /// made of.
    pub fn chosen<'a, T: Offer>(
        &'a self,
        ids: &[String],
        choices: &'a [T],
        most: usize,
    ) -> Result<Vec<(&'a Template, &'a T)>, Untaken> {
        if ids.is_empty() {
            return Err(Untaken::None);
        }
        if ids.len() > most {
            return Err(Untaken::TooMany(most));
        }
        ids.iter()
            .map(|id| {
                let one = self.get(id).ok_or(Untaken::NoSuchTemplate)?;
                let model = one
                    .offered(choices)
                    .ok_or_else(|| Untaken::NotOffered(one.name.clone()))?;
                Ok((one, model))
            })
            .collect()
    }

    #[must_use]
    pub fn all(&self) -> &[Template] {
        &self.0
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Template> {
        self.0.iter().find(|one| one.id == id)
    }

    /// Whether a template other than `id` has the name.
    fn taken(&self, name: &str, id: &str) -> bool {
        self.0.iter().any(|one| one.name == name && one.id != id)
    }

    /// An id no template has, from a timestamp and some noise.
    #[must_use]
    pub fn fresh_id(&self, stamp: &str, noise: u32) -> String {
        let mut noise = noise;
        loop {
            let id = job::id(stamp, noise);
            if self.0.iter().all(|one| one.id != id) {
                return id;
            }
            noise = noise.wrapping_add(1);
        }
    }

    /// Adds a template after the others, by the name `name` and with the prompt `text`.
    pub fn add(
        &mut self,
        id: String,
        name: &str,
        text: &str,
        model: Model,
        refs: Vec<Picture>,
    ) -> Result<Template, Refusal> {
        let name = self::name(name)?;
        let text = prompt(text)?;
        if self.taken(&name, &id) {
            return Err(Refusal::NameTaken);
        }
        if self.0.len() >= MOST {
            return Err(Refusal::Full);
        }
        let template = Template {
            id,
            name,
            text,
            model: Some(model),
            refs,
        };
        self.0.push(template.clone());
        Ok(template)
    }

    /// Gives a template another name, prompt or model: what is `None` stays as it is.
    pub fn change(
        &mut self,
        id: &str,
        name: Option<&str>,
        text: Option<&str>,
        model: Option<Model>,
    ) -> Result<Template, Refusal> {
        let name = name.map(self::name).transpose()?;
        let text = text.map(prompt).transpose()?;
        if name.as_deref().is_some_and(|name| self.taken(name, id)) {
            return Err(Refusal::NameTaken);
        }
        let one = self
            .0
            .iter_mut()
            .find(|one| one.id == id)
            .ok_or(Refusal::NoSuchTemplate)?;
        if let Some(name) = name {
            one.name = name;
        }
        if let Some(text) = text {
            one.text = text;
        }
        if model.is_some() {
            one.model = model;
        }
        Ok(one.clone())
    }

    /// Takes a template out, and answers with it.
    pub fn remove(&mut self, id: &str) -> Result<Template, Refusal> {
        let at = self
            .0
            .iter()
            .position(|one| one.id == id)
            .ok_or(Refusal::NoSuchTemplate)?;
        Ok(self.0.remove(at))
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Template, Refusal> {
        let found = self.0.iter_mut().find(|one| one.id == id);
        found.ok_or(Refusal::NoSuchTemplate)
    }

    /// Adds `pictures` after the reference pictures of template `id`, which has at most `most`.
    pub fn add_refs(
        &mut self,
        id: &str,
        pictures: Vec<Picture>,
        most: usize,
    ) -> Result<Template, Refusal> {
        let one = self.get_mut(id)?;
        if one.refs.len() + pictures.len() > most {
            return Err(Refusal::TooManyRefs(most));
        }
        one.refs.extend(pictures);
        Ok(one.clone())
    }

    /// Takes the reference picture of `file` out of template `id`, and answers with it.
    pub fn remove_ref(&mut self, id: &str, file: &str) -> Result<Picture, Refusal> {
        let one = self.get_mut(id)?;
        let at = one.refs.iter().position(|picture| picture.file == file);
        Ok(one.refs.remove(at.ok_or(Refusal::NoSuchPicture)?))
    }

    /// Puts the reference pictures of template `id` in the order of `asked`, their files, as
    /// [`Templates::arrange`] puts the templates.
    pub fn arrange_refs(&mut self, id: &str, asked: &[String]) -> Result<Template, Refusal> {
        let one = self.get_mut(id)?;
        let current: Vec<&str> = one
            .refs
            .iter()
            .map(|picture| picture.file.as_str())
            .collect();
        let settled = order::settled(&current, asked);
        let mut left = std::mem::take(&mut one.refs);
        for file in settled {
            if let Some(at) = left.iter().position(|picture| picture.file == file) {
                one.refs.push(left.remove(at));
            }
        }
        one.refs.append(&mut left);
        Ok(one.clone())
    }

    /// Puts the templates in the order of `asked`, their ids, as [`order::settled`] reads a
    /// list that may be older than the templates: an id that is not one of them is passed
    /// over, and the templates it does not name follow in the order they have.
    pub fn arrange(&mut self, asked: &[String]) {
        let current: Vec<&str> = self.0.iter().map(|one| one.id.as_str()).collect();
        let settled = order::settled(&current, asked);
        let mut left = std::mem::take(&mut self.0);
        for id in settled {
            if let Some(at) = left.iter().position(|one| one.id == id) {
                self.0.push(left.remove(at));
            }
        }
        self.0.append(&mut left);
    }

    /// Calls the models of the templates by the names the settings have for them now, where
    /// they had others before ([`model::renamed`]). Answers with how many were renamed.
    pub fn rename<T: Offer>(&mut self, choices: &[T], formerly: &crate::config::Formerly) -> usize {
        let mut renamed = 0;
        for model in self.0.iter_mut().filter_map(|one| one.model.as_mut()) {
            if let Some(now) = model::renamed(choices, formerly, &model.name, &model.unet) {
                model.name = now.to_owned();
                renamed += 1;
            }
        }
        renamed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model(name: &str) -> Model {
        Model {
            name: name.into(),
            unet: format!("{name}.safetensors"),
        }
    }

    fn templates() -> Templates {
        let mut templates = Templates::default();
        templates
            .add(
                "a".into(),
                " 白 ",
                "Make the background white.",
                model("q"),
                Vec::new(),
            )
            .expect("one");
        templates
            .add(
                "b".into(),
                "影",
                "Remove the shadows.",
                model("h"),
                Vec::new(),
            )
            .expect("another");
        templates
    }

    fn names(templates: &Templates) -> Vec<&str> {
        templates
            .all()
            .iter()
            .map(|one| one.name.as_str())
            .collect()
    }

    #[test]
    fn a_prompt_keeps_its_lines_without_the_space_around_it() {
        assert_eq!(prompt("  Make it white. \n"), Ok("Make it white.".into()));
        assert_eq!(prompt("one\r\ntwo\rthree"), Ok("one\ntwo\nthree".into()));
        assert_eq!(prompt("a\u{0}b\tc"), Ok("ab\tc".into()));
        assert_eq!(prompt(" \n\t"), Err(Refusal::PromptEmpty));
        assert_eq!(prompt(&"a".repeat(PROMPT_MAX)), Ok("a".repeat(PROMPT_MAX)));
        assert_eq!(
            prompt(&"a".repeat(PROMPT_MAX + 1)),
            Err(Refusal::PromptTooLong)
        );
    }

    #[test]
    fn a_name_is_on_one_line_and_never_empty() {
        assert_eq!(name("  白い \n 背景 "), Ok("白い 背景".into()));
        assert_eq!(name(" \n"), Err(Refusal::NameEmpty));
        assert_eq!(name(&"あ".repeat(NAME_MAX)), Ok("あ".repeat(NAME_MAX)));
        assert_eq!(name(&"あ".repeat(NAME_MAX + 1)), Err(Refusal::NameTooLong));
        assert_eq!(head(" 背景を\n白にする "), "背景を 白にする");
        assert_eq!(head(&"あ".repeat(30)), "あ".repeat(NAME_MAX));
    }

    #[test]
    fn templates_are_added_after_the_others_and_a_name_only_once() {
        let mut templates = templates();
        assert_eq!(names(&templates), ["白", "影"]);
        assert_eq!(templates.all()[0].model, Some(model("q")));
        for (name, text, refused) in [
            (" 白", "Another prompt.", Refusal::NameTaken),
            ("", "Another prompt.", Refusal::NameEmpty),
            ("線", " ", Refusal::PromptEmpty),
        ] {
            assert_eq!(
                templates.add("c".into(), name, text, model("q"), Vec::new()),
                Err(refused)
            );
        }
        assert_eq!(names(&templates), ["白", "影"], "nothing was added");
    }

    #[test]
    fn a_label_keeps_so_many_templates_and_no_more() {
        let mut templates = Templates::default();
        for n in 0..MOST {
            let id = format!("t{n}");
            templates
                .add(id, &format!("名前 {n}"), "x", model("q"), Vec::new())
                .expect("room");
        }
        let last = |templates: &mut Templates| {
            templates.add("last".into(), "最後", "x", model("q"), Vec::new())
        };
        assert_eq!(last(&mut templates), Err(Refusal::Full));
        templates.remove("t0").expect("removed");
        last(&mut templates).expect("room again");
    }

    #[test]
    fn a_template_gets_another_name_prompt_or_model() {
        let mut templates = templates();
        let renamed = templates
            .change("b", Some(" 影なし "), None, None)
            .expect("renamed");
        assert_eq!(
            (renamed.name.as_str(), renamed.text.as_str()),
            ("影なし", "Remove the shadows.")
        );
        let changed = templates
            .change("b", None, Some("Soften the shadows."), Some(model("q")))
            .expect("changed");
        assert_eq!(changed.text, "Soften the shadows.");
        assert_eq!(changed.model, Some(model("q")));
        templates
            .change("b", Some("影なし"), None, None)
            .expect("its own name is not taken");

        assert_eq!(
            templates.change("b", Some("白"), Some("x"), None),
            Err(Refusal::NameTaken)
        );
        assert_eq!(
            templates.change("b", None, Some(""), None),
            Err(Refusal::PromptEmpty)
        );
        assert_eq!(templates.all()[1].text, "Soften the shadows.", "unchanged");
        assert_eq!(
            templates.change("x", Some("x"), None, None),
            Err(Refusal::NoSuchTemplate)
        );
    }

    #[test]
    fn a_template_is_removed() {
        let mut templates = templates();
        assert_eq!(templates.remove("x"), Err(Refusal::NoSuchTemplate));
        assert_eq!(templates.remove("a").map(|one| one.name), Ok("白".into()));
        assert_eq!(names(&templates), ["影"]);
    }

    #[test]
    fn templates_are_put_in_an_order_that_may_be_older_than_they_are() {
        let mut templates = templates();
        templates
            .add(
                "c".into(),
                "線",
                "Thicken the lines.",
                model("q"),
                Vec::new(),
            )
            .expect("a third");
        templates.arrange(&["c".into(), "a".into(), "b".into()]);
        assert_eq!(names(&templates), ["線", "白", "影"]);
        templates.arrange(&["b".into(), "gone".into(), "b".into(), "c".into()]);
        assert_eq!(names(&templates), ["影", "線", "白"]);
    }

    #[test]
    fn templates_are_written_down_and_read_back() {
        let mut templates = templates();
        let picture = Picture {
            file: "ref1.png".into(),
            width: 64,
            height: 48,
            name: Some("hat.png".into()),
            depot: None,
        };
        templates
            .add(
                "c".into(),
                "帽子",
                "Put the hat from <image2> on.",
                model("q"),
                vec![picture],
            )
            .expect("with a picture");
        let json = templates.json();
        assert_eq!(Templates::read(&json), Ok(templates));
        for bad in ["", "[]", r#"{"phrases": [{"id": "a/b", "text": "x"}]}"#] {
            assert!(Templates::read(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_phrases_of_the_versions_before_are_read_as_templates_and_these_as_phrases() {
        // the phrases as v0.1.68 has them
        #[derive(Deserialize, PartialEq, Debug)]
        struct Phrase {
            id: String,
            #[serde(default)]
            name: String,
            text: String,
        }
        #[derive(Deserialize)]
        struct Before {
            phrases: Vec<Phrase>,
        }
        // as v0.1.68 wrote them: a name that may be empty, and words
        let before = r#"{"phrases": [
            {"id": "a", "name": "白", "text": "背景を白にする"},
            {"id": "b", "name": "", "text": "影を\n消す"},
            {"id": "c", "text": "線を太くする"}
        ]}"#;
        let read = Templates::read(before).expect("readable");
        assert_eq!(names(&read), ["白", "影を 消す", "線を太くする"]);
        assert!(
            read.all()
                .iter()
                .all(|one| one.model.is_none() && one.refs.is_empty())
        );

        // what v0.1.68 reads of the file of this one: its own fields
        let mut templates = templates();
        templates.change("a", None, None, None).expect("unchanged");
        let then: Before = serde_json::from_str(&templates.json()).expect("read by v0.1.68");
        assert_eq!(
            then.phrases[0],
            Phrase {
                id: "a".into(),
                name: "白".into(),
                text: "Make the background white.".into()
            }
        );
    }

    #[test]
    fn the_model_of_a_template_is_on_offer_by_its_name_and_its_file() {
        use crate::config::Choice;
        let choice = |name: &str, unet: &str| Choice {
            name: name.into(),
            unet: unet.into(),
            steps: 4,
            sampler: "euler".into(),
            scheduler: "simple".into(),
            volume_db: 0,
        };
        let choices = [choice("h", "h.safetensors"), choice("q", "q.safetensors")];
        let mut templates = templates();
        let offered = |templates: &Templates, n: usize| {
            templates.all()[n]
                .offered(&choices)
                .map(|one| one.name.clone())
        };
        assert_eq!(offered(&templates, 0), Some("q".into()));
        templates.0[0].model = Some(Model {
            name: "q".into(),
            unet: "other.safetensors".into(),
        });
        assert_eq!(
            offered(&templates, 0),
            None,
            "another file is another model"
        );
        templates.0[0].model = Some(model("gone"));
        assert_eq!(offered(&templates, 0), None);
        templates.0[0].model = None;
        assert_eq!(
            offered(&templates, 0),
            Some("h".into()),
            "the first offered"
        );

        let mut formerly = crate::config::Formerly::new();
        formerly.insert("old".into(), "q".into());
        templates.0[0].model = Some(Model {
            name: "old".into(),
            unet: "q.safetensors".into(),
        });
        templates.0[1].model = Some(Model {
            name: "old".into(),
            unet: "else.safetensors".into(),
        });
        assert_eq!(templates.rename(&choices, &formerly), 1);
        assert_eq!(templates.all()[0].model, Some(model("q")));
        assert_eq!(
            templates.all()[1]
                .model
                .as_ref()
                .map(|one| one.name.as_str()),
            Some("old")
        );
    }

    fn choices() -> [crate::config::Choice; 2] {
        let choice = |name: &str| crate::config::Choice {
            name: name.into(),
            unet: format!("{name}.safetensors"),
            steps: 4,
            sampler: "euler".into(),
            scheduler: "simple".into(),
            volume_db: 0,
        };
        [choice("h"), choice("q")]
    }

    #[test]
    fn an_order_takes_the_templates_it_names_in_its_order_each_with_its_model_on_offer() {
        let mut templates = templates();
        let ids = |ids: &[&str]| -> Vec<String> { ids.iter().map(|&id| id.into()).collect() };
        let choices = choices();
        let taken = |templates: &Templates, asked: &[&str]| {
            templates.chosen(&ids(asked), &choices, 3).map(|taken| {
                taken
                    .iter()
                    .map(|(one, model)| format!("{}:{}", one.id, model.name))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            taken(&templates, &["b", "a", "b"]),
            Ok(vec!["b:h".into(), "a:q".into(), "b:h".into()]),
            "in the order asked, the same one twice"
        );
        assert_eq!(taken(&templates, &[]), Err(Untaken::None));
        assert_eq!(taken(&templates, &["a", "x"]), Err(Untaken::NoSuchTemplate));
        assert_eq!(
            taken(&templates, &["a", "a", "a", "a"]),
            Err(Untaken::TooMany(3))
        );
        templates.0[1].model = Some(model("gone"));
        assert_eq!(
            taken(&templates, &["a", "b"]),
            Err(Untaken::NotOffered("影".into()))
        );
    }

    #[test]
    fn a_flow_of_templates_is_kept_with_them_and_loses_those_that_are_removed() {
        let mut templates = templates();
        assert_eq!(templates.flow(), Flow::default(), "none kept yet");
        assert_eq!(Flow::default().takes, 1);
        let asked = |ids: &[&str], takes| Flow {
            templates: ids.iter().map(|&id| id.into()).collect(),
            takes,
        };
        assert_eq!(
            templates.set_flow(asked(&["b", "x", "a", "b"], 2), 4),
            Ok(asked(&["b", "a", "b"], 2)),
            "one that is not there is passed over"
        );
        let read = Templates::read(&templates.json()).expect("readable");
        assert_eq!(read.flow(), asked(&["b", "a", "b"], 2));
        templates.remove("b").expect("removed");
        assert_eq!(templates.flow(), asked(&["a"], 2));
        for (flow, refused) in [
            (asked(&["a"; 5], 1), Untaken::TooMany(4)),
            (asked(&["a"], 0), Untaken::Takes(TAKES)),
            (asked(&["a"], TAKES + 1), Untaken::Takes(TAKES)),
        ] {
            assert_eq!(templates.set_flow(flow, 4), Err(refused));
        }
        assert_eq!(templates.flow(), asked(&["a"], 2), "unchanged");
        // a file without a flow, as the versions before wrote it, has none
        let before = r#"{"phrases": [{"id": "a", "name": "白", "text": "背景を白にする"}]}"#;
        assert_eq!(
            Templates::read(before).expect("readable").flow(),
            Flow::default()
        );
    }

    #[test]
    fn the_pictures_of_a_template_are_its_own_and_their_small_copies() {
        let mut templates = templates();
        let picture = Picture {
            file: "ref1.png".into(),
            width: 64,
            height: 48,
            name: None,
            depot: None,
        };
        let one = templates
            .add("c".into(), "帽子", "x", model("q"), vec![picture])
            .expect("added");
        assert!(one.has("ref1.png") && one.has("ref1.thumb.jpg"));
        assert!(!one.has("ref2.png") && !one.has("job.json"));
        assert_eq!(
            one.dir(Path::new("/s/phrases/l")),
            Path::new("/s/phrases/l/c")
        );
    }

    fn picture(file: &str) -> Picture {
        Picture {
            file: file.into(),
            width: 64,
            height: 48,
            name: None,
            depot: None,
        }
    }

    fn files(one: &Template) -> Vec<&str> {
        one.refs
            .iter()
            .map(|picture| picture.file.as_str())
            .collect()
    }

    #[test]
    fn pictures_are_added_to_a_template_removed_and_put_in_order() {
        let mut templates = templates();
        let added = templates
            .add_refs("b", vec![picture("ref1.png"), picture("ref2.png")], 3)
            .expect("room");
        assert_eq!(files(&added), ["ref1.png", "ref2.png"]);
        let added = templates
            .add_refs("b", vec![picture("ref3.png")], 3)
            .expect("room for one more");
        assert_eq!(files(&added), ["ref1.png", "ref2.png", "ref3.png"]);
        assert_eq!(
            templates.add_refs("b", vec![picture("ref4.png")], 3),
            Err(Refusal::TooManyRefs(3)),
            "no more than the most beside the picture to change"
        );
        assert_eq!(
            templates.add_refs("x", vec![picture("ref4.png")], 3),
            Err(Refusal::NoSuchTemplate)
        );

        // an order that may be older than the pictures, as that of the templates
        let arranged = templates
            .arrange_refs(
                "b",
                &["ref3.png".into(), "gone.png".into(), "ref1.png".into()],
            )
            .expect("arranged");
        assert_eq!(files(&arranged), ["ref3.png", "ref1.png", "ref2.png"]);
        assert_eq!(
            templates.arrange_refs("x", &[]),
            Err(Refusal::NoSuchTemplate)
        );

        let removed = templates.remove_ref("b", "ref1.png").expect("removed");
        assert_eq!(removed.file, "ref1.png");
        assert_eq!(files(&templates.all()[1]), ["ref3.png", "ref2.png"]);
        for (id, file) in [
            ("b", "ref1.png"),
            ("b", "ref2.thumb.jpg"),
            ("x", "ref2.png"),
        ] {
            let refused = templates.remove_ref(id, file);
            let why = if id == "x" {
                Refusal::NoSuchTemplate
            } else {
                Refusal::NoSuchPicture
            };
            assert_eq!(refused, Err(why), "{id} {file}");
        }
        assert!(templates.all()[0].refs.is_empty(), "the other is untouched");
    }

    #[test]
    fn a_picture_added_to_a_template_has_a_name_it_never_had() {
        let mut one = templates().all()[0].clone();
        one.refs = vec![picture("ref1.png")];
        let file = picture_file(&one, "png", "20261128-020000", 0x1a2b);
        assert_eq!(file, "ref-20261128-020000-1a2b.png");
        one.refs.push(picture(&file));
        assert_eq!(
            picture_file(&one, "png", "20261128-020000", 0x1a2b),
            "ref-20261128-020000-1a2c.png",
            "one it has is passed over"
        );
        assert_eq!(
            picture_file(&one, "webp", "20261128-020000", 0x1a2b),
            "ref-20261128-020000-1a2c.webp",
            "and one of another kind, whose small copy it has"
        );
    }

    #[test]
    fn the_templates_of_an_r18_label_lie_in_the_zone_and_the_others_outside_it() {
        let state = Path::new("/state");
        let label = "20261127-101500-2abc";
        assert_eq!(
            place(state, "r18", label, false),
            Path::new("/state/phrases/20261127-101500-2abc.json")
        );
        assert_eq!(
            place(state, "r18", label, true),
            Path::new("/state/r18/phrases/20261127-101500-2abc.json")
        );
        assert_eq!(
            shelf(state, "r18", label, false),
            Path::new("/state/phrases/20261127-101500-2abc")
        );
        assert_eq!(
            shelf(state, "r18", label, true),
            Path::new("/state/r18/phrases/20261127-101500-2abc")
        );
    }

    /// A still of one step with a picture to change and a reference picture, made with image
    /// model `q` of the tags `<imageN>`: take 1 made, take 2 failed.
    fn a_still() -> Job {
        let picture = |file: &str| json!({"file": file, "width": 64, "height": 48});
        let image = json!({
            "name": "q", "family": "qwen-image-2.1", "unet": "q.safetensors",
            "text_encoder": "te", "vae": "vae", "sampler": "euler", "steps": 4,
            "scheduler": "simple", "sigmas": null, "megapixels": 1.0
        });
        let take = |n: u32, phase: &str, video: Option<&str>| {
            json!({"n": n, "asked_micros": 0, "seed": 7, "phase": phase,
                   "phase_since_unix": 0, "video": video, "took": {}})
        };
        serde_json::from_value(json!({
            "id": "20261127-101500-2abc", "created_unix": 0, "instruction": "白くする",
            "raw": false, "seconds": 0, "shape": "wide", "kind": "still",
            "pictures": {"first": null, "last": null, "base": picture("base.png"),
                         "refs": [picture("ref1.png")]},
            "prompt": "Make <Picture 1> white like <Picture 2>.", "wording": "written",
            "label": "default", "image_model": image,
            "takes": [take(1, "done", Some("still-1.png")), take(2, "failed", None)],
            "last_take": 2
        }))
        .expect("a job")
    }

    #[test]
    fn a_template_takes_the_prompt_its_take_was_sent_its_model_and_the_jobs_pictures() {
        let job = a_still();
        let drawn = drawn(&job, 1).expect("drawn");
        assert_eq!(drawn.text, "Make <image1> white like <image2>.");
        assert_eq!(drawn.model, model("q"));
        assert_eq!(drawn.refs, job.pictures.refs);
    }

    #[test]
    fn a_template_is_taken_only_from_a_made_still_of_one_step_with_a_picture_to_change() {
        let job = a_still();
        assert_eq!(drawn(&job, 2), Err(Refusal::NotMade), "failed");
        assert_eq!(drawn(&job, 3), Err(Refusal::NotMade), "no such take");
        let mut words = job.clone();
        words.pictures.base = None;
        assert_eq!(drawn(&words, 1), Err(Refusal::NotOneStep), "from words");
        let mut steps: Job = serde_json::from_value({
            let mut kept = serde_json::to_value(&job).expect("json");
            kept["steps"] = json!([{"instruction": "影を消す", "refs": [], "prompt": "x"}]);
            kept
        })
        .expect("a job of two steps");
        assert_eq!(drawn(&steps, 1), Err(Refusal::NotOneStep), "two steps");
        steps.steps.clear();
        steps.kind = Kind::Video;
        assert_eq!(drawn(&steps, 1), Err(Refusal::NotOneStep), "a video");
    }
}
