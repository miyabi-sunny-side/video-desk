//! Which model a job is made with, a video model or an image model, and what becomes of the
//! one ComfyUI holds.
//!
//! ComfyUI keeps the model it loaded and does not let go of it when a job asks for another:
//! two of them do not fit into the memory of a machine that holds one. So the desk remembers
//! which one ComfyUI holds, and has it let go before a job with another one is queued. That
//! holds between a video model and an image model as it does between two of a kind.
use crate::{
    comfy::Work,
    config::{Choice, ImageChoice},
    job::Job,
};

/// A model on offer: one of the video models, or one of the image models.
pub trait Offer {
    /// What the page calls it.
    fn name(&self) -> &str;
    /// The file of the model itself: what tells one model from another.
    fn file(&self) -> &str;
    /// Whether it samples its file as `other` does.
    fn sampled_like(&self, other: &Self) -> bool;
}

impl Offer for Choice {
    fn name(&self) -> &str {
        &self.name
    }

    fn file(&self) -> &str {
        &self.unet
    }

    fn sampled_like(&self, other: &Self) -> bool {
        (self.steps, &self.sampler, &self.scheduler)
            == (other.steps, &other.sampler, &other.scheduler)
    }
}

impl Offer for ImageChoice {
    fn name(&self) -> &str {
        &self.name
    }

    fn file(&self) -> &str {
        &self.unet
    }

    fn sampled_like(&self, other: &Self) -> bool {
        (self.steps, &self.sampler, &self.scheduler, &self.sigmas)
            == (other.steps, &other.sampler, &other.scheduler, &other.sigmas)
            && (self.cfg, &self.pixel_head, &self.loras)
                == (other.cfg, &other.pixel_head, &other.loras)
    }
}

/// The choice on offer that `last`, the model of an earlier job, is now. A model is its
/// file: the one of the same name and file, else the one that samples the file in the same
/// way, else the first that loads the file. A name alone, on another file, is another model.
fn still<'a, T: Offer>(choices: &'a [T], last: &T) -> Option<&'a T> {
    let same_file = || choices.iter().filter(|choice| choice.file() == last.file());
    same_file()
        .find(|choice| choice.name() == last.name())
        .or_else(|| same_file().find(|choice| choice.sampled_like(last)))
        .or_else(|| same_file().next())
}

/// The model the page offers first, and a job that names none is made with: the one ComfyUI
/// was sent last, while it is on offer, else the first of `choices`. `None` only for no
/// choices at all.
#[must_use]
pub fn offered<'a, T: Offer>(choices: &'a [T], last: Option<&T>) -> Option<&'a T> {
    last.and_then(|last| still(choices, last))
        .or_else(|| choices.first())
}

/// The model an order is made with: the one it names, or the one offered first when it
/// names none. `None` for a name that is not on offer.
#[must_use]
pub fn asked<'a, T: Offer>(
    choices: &'a [T],
    name: Option<&str>,
    last: Option<&T>,
) -> Option<&'a T> {
    match name {
        Some(name) => choices.iter().find(|choice| choice.name() == name),
        None => offered(choices, last),
    }
}

/// The video model of the video that was sent to ComfyUI last: of the jobs whose takes
/// reached it, the one whose take was asked for last.
#[must_use]
pub fn last_sent(jobs: &[Job]) -> Option<&Choice> {
    sent_last(jobs, |job| job.model.as_ref())
}

/// The image model of the still that was sent to ComfyUI last.
#[must_use]
pub fn last_still(jobs: &[Job]) -> Option<&ImageChoice> {
    sent_last(jobs, |job| job.image_model.as_ref())
}

/// What `of` tells of the job whose take reached ComfyUI last, among those it tells of.
fn sent_last<'a, T>(jobs: &'a [Job], of: impl Fn(&'a Job) -> Option<&'a T>) -> Option<&'a T> {
    let sent = jobs.iter().enumerate().flat_map(|(at, job)| {
        let takes = job.takes.iter().filter(|take| take.prompt_id.is_some());
        takes.map(move |take| ((take.asked_micros, at), job))
    });
    let told = sent.filter_map(|(when, job)| Some((when, of(job)?)));
    told.max_by_key(|(when, _)| *when).map(|(_, told)| told)
}

/// What the desk knows about the model in ComfyUI's memory, a video model or an image model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// Nothing is known: the desk has just started, or others may have used ComfyUI.
    Unknown,
    /// None: ComfyUI was started, or made to let go, when the GPU was handed over.
    Nothing,
    /// The model of this file: the desk sent a job with it last.
    Unet(String),
}

/// What is done about the model ComfyUI holds before a job is queued. ComfyUI lets go of a
/// model only before a job with another one, and of what is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    /// ComfyUI holds this model, or none: the job is queued as things are.
    AsItIs,
    /// What ComfyUI holds is not known: it lets go of it, in case it is another model.
    MakeSure,
    /// ComfyUI holds another model: it lets go of it, and the job loads its own.
    Swap,
}

/// What is to be done before a job with the model of file `unet` is queued.
#[must_use]
pub fn before(held: &Held, unet: &str) -> Before {
    match held {
        Held::Unknown => Before::MakeSure,
        Held::Nothing => Before::AsItIs,
        Held::Unet(held) if held == unet => Before::AsItIs,
        Held::Unet(_) => Before::Swap,
    }
}

/// What the desk saw of ComfyUI's work ([`Work`]) when it last looked, before it queued a
/// job: whatever others have ComfyUI make afterwards ends up on top of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// The desk has not looked since it started, or ComfyUI did not show its work: others
    /// may have used it.
    Blind,
    /// gpu-switch has just started ComfyUI, or had it let go of what it held: what it shows
    /// of its work came before.
    Emptied,
    /// The newest prompt of ComfyUI's history (`None`: an empty history), and the prompt the
    /// desk queued after it looked.
    Seen {
        newest: Option<String>,
        queued: Option<String>,
    },
}

/// Who has used ComfyUI since the desk last looked at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since {
    /// Nobody else: ComfyUI holds what the desk knows it holds.
    Nobody,
    /// Others may have: ComfyUI may hold a model of theirs.
    Others,
    /// Prompts of others are queued: each will be made with its own model before a prompt
    /// that is queued now.
    Queued,
}

/// What the desk saw, once it has taken prompt `id` out of ComfyUI's history, as it does for
/// an R18 label: when that is the prompt it queued after it looked, what it saw is on top
/// again.
#[must_use]
pub fn took_out(mark: Mark, id: &str) -> Mark {
    match mark {
        Mark::Seen {
            newest,
            queued: Some(queued),
        } if queued == id => Mark::Seen {
            newest,
            queued: None,
        },
        mark => mark,
    }
}

/// Who has used ComfyUI since the desk saw `mark`, from the work it shows now. Prompts are
/// told apart by their ids: `own` tells those of the desk's takes, and the one it queued
/// after it looked is its own as well. When nobody else used ComfyUI, the newest entry of its
/// history is one of the desk's own; or the one the desk saw, while the prompt it queued
/// since is still in the queue, or once the desk took that out of the history again
/// ([`took_out`]). Any other is the sign of others: a prompt of theirs, or entries they took
/// out of the history or cleared it of.
#[must_use]
pub fn since(mark: &Mark, work: &Work, own: impl Fn(&str) -> bool) -> Since {
    let ours = |id: &str| {
        own(id) || matches!(mark, Mark::Seen { queued: Some(queued), .. } if queued == id)
    };
    if !work.queue.iter().all(|id| ours(id)) {
        return Since::Queued;
    }
    let untouched = match mark {
        Mark::Blind => false,
        Mark::Emptied => true,
        Mark::Seen { newest, queued } => {
            let below = queued
                .as_ref()
                .is_none_or(|queued| work.queue.contains(queued));
            work.newest.as_deref().is_some_and(ours) || below && work.newest == *newest
        }
    };
    if untouched {
        Since::Nobody
    } else {
        Since::Others
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Phase, sample};

    fn choice(name: &str, unet: &str) -> Choice {
        Choice {
            name: name.into(),
            unet: unet.into(),
            steps: 8,
            sampler: "euler".into(),
            scheduler: "simple".into(),
        }
    }

    fn image(name: &str, unet: &str) -> ImageChoice {
        ImageChoice {
            name: name.into(),
            family: crate::config::Family::PH3Image,
            unet: unet.into(),
            text_encoder: "te.safetensors".into(),
            vae: "vae.safetensors".into(),
            sampler: "euler".into(),
            steps: None,
            scheduler: None,
            sigmas: Some(vec![1.0, 0.5, 0.0]),
            megapixels: 2.0,
            cfg: None,
            pixel_head: None,
            loras: Vec::new(),
        }
    }

    #[test]
    fn an_image_model_is_offered_and_asked_for_like_a_video_model() {
        let choices = vec![
            image("画像 A", "image-a.safetensors"),
            image("画像 B", "image-b.safetensors"),
        ];
        assert_eq!(offered(&choices, None), Some(&choices[0]));
        assert_eq!(offered(&choices, Some(&choices[1])), Some(&choices[1]));
        let renamed = image("旧い名前", "image-b.safetensors");
        assert_eq!(
            offered(&choices, Some(&renamed)),
            Some(&choices[1]),
            "found again by its file"
        );
        assert_eq!(asked(&choices, Some("画像 B"), None), Some(&choices[1]));
        assert_eq!(
            asked(&choices, Some("本体 A"), None),
            None,
            "no image model"
        );
        assert_eq!(asked(&choices, None, Some(&choices[1])), Some(&choices[1]));
        let none: [ImageChoice; 0] = [];
        assert_eq!(offered(&none, None), None, "no stills on offer");
        // one file, sampled along other sigmas, under another name
        let mut slower = image("丁寧", "image-b.safetensors");
        slower.sigmas = Some(vec![1.0, 0.8, 0.6, 0.3, 0.0]);
        let twice = vec![choices[1].clone(), slower.clone()];
        slower.name = "旧い名前".into();
        assert_eq!(offered(&twice, Some(&slower)), Some(&twice[1]));
    }

    #[test]
    fn the_last_still_and_the_last_video_tell_their_models_apart() {
        let choices = two();
        let stills = [image("画像 A", "image-a.safetensors")];
        let mut video = sample("a", Phase::Done);
        video.model = Some(choices[1].clone());
        video.takes[0].prompt_id = Some("p1".into());
        let mut still = sample("b", Phase::Done);
        still.kind = crate::job::Kind::Still;
        still.image_model = Some(stills[0].clone());
        still.takes[0].prompt_id = Some("p2".into());
        let mut unsent = sample("c", Phase::Failed);
        unsent.image_model = Some(image("画像 B", "image-b.safetensors"));
        let jobs = [video, still, unsent];
        assert_eq!(last_sent(&jobs), Some(&choices[1]), "the last video");
        assert_eq!(
            last_still(&jobs),
            Some(&stills[0]),
            "the last still that was sent"
        );
        assert_eq!(last_still(&jobs[..1]), None);
    }

    #[test]
    fn two_image_models_of_one_file_are_told_apart_by_what_they_are_loaded_and_led_with() {
        let plain = image("画像 B", "image-b.safetensors");
        let with_lora = ImageChoice {
            name: "画像 B 速い".into(),
            loras: vec![crate::config::Lora {
                file: "fast.safetensors".into(),
                strength: 1.0,
            }],
            ..plain.clone()
        };
        let led = ImageChoice {
            name: "画像 B 丁寧".into(),
            cfg: Some(5.0),
            ..plain.clone()
        };
        let headed = ImageChoice {
            name: "画像 B 頭".into(),
            pixel_head: Some("head.safetensors".into()),
            ..plain.clone()
        };
        let offered = [
            plain.clone(),
            with_lora.clone(),
            led.clone(),
            headed.clone(),
        ];
        // a record whose name is gone from the settings is the one that is sampled alike
        for made in [&with_lora, &led, &headed] {
            let renamed = ImageChoice {
                name: "旧い名前".into(),
                ..made.clone()
            };
            assert_eq!(
                asked(&offered, None, Some(&renamed)).map(|choice| choice.name.as_str()),
                Some(made.name.as_str())
            );
        }
    }

    #[test]
    fn a_video_model_makes_way_for_an_image_model_and_back() {
        let held = Held::Unet("model-a.safetensors".into());
        assert_eq!(before(&held, "image-a.safetensors"), Before::Swap);
        let held = Held::Unet("image-a.safetensors".into());
        assert_eq!(before(&held, "model-a.safetensors"), Before::Swap);
        assert_eq!(before(&held, "image-b.safetensors"), Before::Swap);
        assert_eq!(before(&held, "image-a.safetensors"), Before::AsItIs);
        assert_eq!(
            before(&Held::Unknown, "image-a.safetensors"),
            Before::MakeSure
        );
        assert_eq!(
            before(&Held::Nothing, "image-a.safetensors"),
            Before::AsItIs
        );
    }

    fn work(newest: Option<&str>, queue: &[&str]) -> Work {
        Work {
            newest: newest.map(str::to_owned),
            queue: queue.iter().map(|&id| id.to_owned()).collect(),
        }
    }

    fn seen(newest: Option<&str>, queued: Option<&str>) -> Mark {
        Mark::Seen {
            newest: newest.map(str::to_owned),
            queued: queued.map(str::to_owned),
        }
    }

    /// The desk's own prompts, as the records of its takes name them.
    fn own(id: &str) -> bool {
        ["d1", "d2"].contains(&id)
    }

    #[test]
    fn what_the_desk_queued_after_it_looked_is_its_own() {
        let mark = seen(Some("x0"), Some("d3"));
        // made, on top of the history; or not yet
        assert_eq!(since(&mark, &work(Some("d3"), &[]), own), Since::Nobody);
        assert_eq!(since(&mark, &work(Some("x0"), &["d3"]), own), Since::Nobody);
        // a take whose record is gone since is still the desk's own
        assert_eq!(
            since(&mark, &work(Some("d3"), &[]), |_| false),
            Since::Nobody
        );
        // as are the other takes the desk queued, a stopped one that still leaves the queue
        assert_eq!(since(&mark, &work(Some("d1"), &["d2"]), own), Since::Nobody);
    }

    #[test]
    fn a_prompt_of_others_on_top_of_the_history_may_have_loaded_another_model() {
        let mark = seen(Some("x0"), Some("d3"));
        assert_eq!(since(&mark, &work(Some("x1"), &[]), own), Since::Others);
        // the history was cleared, or ComfyUI started anew: what it ran is not known
        assert_eq!(since(&mark, &work(None, &[]), own), Since::Others);
        let mark = seen(None, Some("d3"));
        assert_eq!(
            since(&mark, &work(None, &[]), own),
            Since::Others,
            "cleared after the desk's prompt ended"
        );
        // the desk's prompt neither runs nor is on top: others took entries out after theirs
        let mark = seen(Some("x0"), Some("d3"));
        assert_eq!(since(&mark, &work(Some("x0"), &[]), own), Since::Others);
    }

    #[test]
    fn an_entry_the_desk_took_out_of_the_history_leaves_the_one_it_saw_on_top() {
        // an R18 take: its entry is taken out, and the one below is on top again
        let mark = seen(Some("x0"), Some("d3"));
        let mark = took_out(mark, "d3");
        assert_eq!(since(&mark, &work(Some("x0"), &[]), own), Since::Nobody);
        let mark = took_out(seen(None, Some("d3")), "d3");
        assert_eq!(
            since(&mark, &work(None, &[]), own),
            Since::Nobody,
            "none below"
        );
        // the entry of another take leaves what the desk queued last on top
        let mark = took_out(seen(Some("x0"), Some("d3")), "d1");
        assert_eq!(since(&mark, &work(Some("d3"), &[]), own), Since::Nobody);
        assert_eq!(since(&mark, &work(Some("x0"), &[]), own), Since::Others);
    }

    #[test]
    fn prompts_of_others_in_the_queue_are_to_be_waited_for() {
        let mark = seen(Some("x0"), Some("d3"));
        assert_eq!(since(&mark, &work(Some("x0"), &["x1"]), own), Since::Queued);
        assert_eq!(
            since(&mark, &work(Some("d3"), &["d2", "x1"]), own),
            Since::Queued,
            "beside a prompt of the desk's"
        );
        for mark in [Mark::Blind, Mark::Emptied] {
            assert_eq!(since(&mark, &work(None, &["x1"]), own), Since::Queued);
        }
    }

    #[test]
    fn a_desk_that_has_not_looked_cannot_tell() {
        assert_eq!(
            since(&Mark::Blind, &work(Some("d1"), &[]), own),
            Since::Others
        );
        assert_eq!(since(&Mark::Blind, &work(None, &[]), own), Since::Others);
    }

    #[test]
    fn what_comfyui_shows_right_after_the_switch_emptied_it_came_before() {
        assert_eq!(
            since(&Mark::Emptied, &work(Some("x0"), &[]), own),
            Since::Nobody
        );
        assert_eq!(since(&Mark::Emptied, &work(None, &[]), own), Since::Nobody);
    }

    fn two() -> Vec<Choice> {
        vec![
            choice("本体 A", "model-a.safetensors"),
            choice("本体 B", "model-b.safetensors"),
        ]
    }

    #[test]
    fn the_first_model_is_offered_until_a_job_was_sent() {
        let choices = two();
        assert_eq!(offered(&choices, None), Some(&choices[0]));
        assert_eq!(offered::<Choice>(&[], None), None, "nothing to offer");
    }

    #[test]
    fn the_model_that_was_sent_last_is_offered_first() {
        let choices = two();
        assert_eq!(offered(&choices, Some(&choices[1])), Some(&choices[1]));
        // the settings were changed since: the job's record still says what it was made with
        let renamed = choice("旧い名前", "model-b.safetensors");
        assert_eq!(
            offered(&choices, Some(&renamed)),
            Some(&choices[1]),
            "found again by its file"
        );
        let mut slower = choices[1].clone();
        slower.steps = 30;
        assert_eq!(
            offered(&choices, Some(&slower)),
            Some(&choices[1]),
            "as the settings have it now"
        );
        let gone = choice("本体 C", "model-c.safetensors");
        assert_eq!(
            offered(&choices, Some(&gone)),
            Some(&choices[0]),
            "no longer on offer"
        );
    }

    #[test]
    fn a_model_is_its_file_and_the_name_tells_two_of_one_file_apart() {
        // one file is offered twice, sampled in two ways
        let mut careful = choice("丁寧", "model-a.safetensors");
        careful.steps = 20;
        let choices = vec![choice("速い", "model-a.safetensors"), careful.clone()];
        assert_eq!(offered(&choices, Some(&careful)), Some(&choices[1]));
        // renamed since: the one that is sampled the same way
        let mut renamed = careful.clone();
        renamed.name = "旧い名前".into();
        assert_eq!(offered(&choices, Some(&renamed)), Some(&choices[1]));
        // the names were given to other files since: the file is what was made with
        let swapped = vec![
            choice("本体 A", "model-b.safetensors"),
            choice("本体 B", "model-a.safetensors"),
        ];
        let made = choice("本体 A", "model-a.safetensors");
        assert_eq!(offered(&swapped, Some(&made)), Some(&swapped[1]));
        // a name alone, on another file, is another model
        let other = vec![
            choice("本体 X", "model-x.safetensors"),
            choice("本体 A", "model-c.safetensors"),
        ];
        assert_eq!(offered(&other, Some(&made)), Some(&other[0]));
    }

    #[test]
    fn an_order_is_made_with_the_model_it_names() {
        let choices = two();
        assert_eq!(asked(&choices, Some("本体 B"), None), Some(&choices[1]));
        assert_eq!(
            asked(&choices, Some("本体 A"), Some(&choices[1])),
            Some(&choices[0]),
            "whatever was sent last"
        );
        assert_eq!(asked(&choices, Some("本体 C"), None), None, "not on offer");
        assert_eq!(
            asked(&choices, Some("model-b.safetensors"), None),
            None,
            "a model is named by its name"
        );
    }

    #[test]
    fn an_order_that_names_no_model_is_made_with_the_one_offered_first() {
        let choices = two();
        assert_eq!(asked(&choices, None, None), Some(&choices[0]));
        assert_eq!(asked(&choices, None, Some(&choices[1])), Some(&choices[1]));
    }

    #[test]
    fn the_last_job_that_reached_comfyui_tells_what_was_sent_last() {
        let choices = two();
        let job = |id: &str, model: Option<&Choice>, prompt: Option<&str>| {
            let mut job = sample(id, Phase::Done);
            job.model = model.cloned();
            job.takes[0].prompt_id = prompt.map(str::to_owned);
            job
        };
        let jobs = [
            job("a", Some(&choices[0]), Some("p1")),
            job("b", Some(&choices[1]), Some("p2")),
            // it never got as far as ComfyUI
            job("c", Some(&choices[0]), None),
            // from before there was a choice
            job("d", None, Some("p4")),
        ];
        assert_eq!(last_sent(&jobs), Some(&choices[1]));
        assert_eq!(last_sent(&jobs[..1]), Some(&choices[0]));
        // a take added to the first job later on reached ComfyUI after the second job's
        let mut later = jobs.clone();
        let n = later[0].add_take(9, 200_000_000, 200);
        later[0].take_mut(n).expect("added").prompt_id = Some("p5".into());
        assert_eq!(last_sent(&later), Some(&choices[0]));
        assert_eq!(last_sent(&jobs[2..]), None, "no record");
        assert_eq!(last_sent(&[]), None);
    }
}
