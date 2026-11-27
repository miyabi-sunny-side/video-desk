//! Which model a job is made with, a video model or an image model, and what becomes of the
//! one ComfyUI holds.
//!
//! ComfyUI keeps the model it loaded and does not let go of it when a job asks for another:
//! two of them do not fit into the memory of a machine that holds one. So the desk remembers
//! which one ComfyUI holds, and has it let go before a job with another one is queued. That
//! holds between a video model and an image model as it does between two of a kind.
use crate::{
    comfy::Work,
    config::{Choice, Formerly, ImageChoice},
};

/// A model on offer: one of the video models, or one of the image models.
pub trait Offer {
    /// What the page calls it.
    fn name(&self) -> &str;
    /// The file of the model.
    fn unet(&self) -> &str;
}

impl Offer for Choice {
    fn name(&self) -> &str {
        &self.name
    }

    fn unet(&self) -> &str {
        &self.unet
    }
}

impl Offer for ImageChoice {
    fn name(&self) -> &str {
        &self.name
    }

    fn unet(&self) -> &str {
        &self.unet
    }
}

/// The model the page offers first, and a job that names none is made with: the first of
/// `choices`, whatever ComfyUI was sent last. `None` only for no choices at all.
#[must_use]
pub fn offered<T>(choices: &[T]) -> Option<&T> {
    choices.first()
}

/// The model an order is made with: the one it names, by its name or by a name it had before
/// (`formerly`), or the one offered first when it names none. `None` for a name that is not
/// on offer.
#[must_use]
pub fn asked<'a, T: Offer>(
    choices: &'a [T],
    formerly: &Formerly,
    name: Option<&str>,
) -> Option<&'a T> {
    match name {
        Some(name) => {
            let name = formerly.get(name).map_or(name, String::as_str);
            choices.iter().find(|choice| choice.name() == name)
        }
        None => offered(choices),
    }
}

/// The name a job's record of a model called `name`, of file `unet`, is to have now: that of
/// the model on offer that was called so before (`formerly`), when it is of the same file.
/// `None` when the record stays as it is: a model of another file is another model, and one
/// that is gone stays gone.
#[must_use]
pub fn renamed<'a, T: Offer>(
    choices: &'a [T],
    formerly: &Formerly,
    name: &str,
    unet: &str,
) -> Option<&'a str> {
    let now = formerly.get(name)?;
    let choice = choices.iter().find(|choice| choice.name() == now)?;
    (choice.unet() == unet).then(|| choice.name())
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
    use crate::config::Formerly;

    fn choice(name: &str, unet: &str) -> Choice {
        Choice {
            name: name.into(),
            unet: unet.into(),
            steps: 8,
            sampler: "euler".into(),
            scheduler: "simple".into(),
            volume_db: 0,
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
        assert_eq!(offered(&choices), Some(&choices[0]));
        assert_eq!(asked(&choices, &Formerly::new(), None), Some(&choices[0]));
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("画像 B")),
            Some(&choices[1])
        );
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("本体 A")),
            None,
            "no image model"
        );
        let none: [ImageChoice; 0] = [];
        assert_eq!(offered(&none), None, "no stills on offer");
        assert_eq!(asked(&none, &Formerly::new(), None), None);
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
    fn an_order_is_made_with_the_model_it_names() {
        let choices = two();
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("本体 B")),
            Some(&choices[1])
        );
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("本体 A")),
            Some(&choices[0])
        );
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("本体 C")),
            None,
            "not on offer"
        );
        assert_eq!(
            asked(&choices, &Formerly::new(), Some("model-b.safetensors")),
            None,
            "a model is named by its name"
        );
    }

    #[test]
    fn a_model_is_asked_for_and_called_by_its_name_now_under_a_name_it_had_before() {
        let choices = vec![
            choice("本体 A2", "model-a.safetensors"),
            choice("本体 B", "model-b.safetensors"),
        ];
        let formerly = Formerly::from([("本体 A".to_owned(), "本体 A2".to_owned())]);
        assert_eq!(
            asked(&choices, &formerly, Some("本体 A")),
            Some(&choices[0])
        );
        assert_eq!(
            asked(&choices, &formerly, Some("本体 A2")),
            Some(&choices[0])
        );
        let now = |name: &str, unet: &str| renamed(&choices, &formerly, name, unet);
        assert_eq!(now("本体 A", "model-a.safetensors"), Some("本体 A2"));
        assert_eq!(now("本体 A", "model-x.safetensors"), None, "another file");
        assert_eq!(now("本体 A2", "model-a.safetensors"), None, "its name now");
        assert_eq!(now("本体 B", "model-b.safetensors"), None, "never renamed");
        assert_eq!(now("本体 C", "model-c.safetensors"), None, "gone");
        let images = vec![image("画像 A2", "image-a.safetensors")];
        let formerly = Formerly::from([("画像 A".to_owned(), "画像 A2".to_owned())]);
        assert_eq!(asked(&images, &formerly, Some("画像 A")), Some(&images[0]));
        let now = |name: &str, unet: &str| renamed(&images, &formerly, name, unet);
        assert_eq!(now("画像 A", "image-a.safetensors"), Some("画像 A2"));
        assert_eq!(now("画像 A", "image-b.safetensors"), None, "another file");
        assert_eq!(now("画像 A2", "image-a.safetensors"), None, "its name now");
        assert_eq!(now("画像 C", "image-c.safetensors"), None, "gone");
    }

    #[test]
    fn an_order_that_names_no_model_is_made_with_the_first_on_offer() {
        let choices = two();
        assert_eq!(asked(&choices, &Formerly::new(), None), Some(&choices[0]));
        assert_eq!(
            asked::<Choice>(&[], &Formerly::new(), None),
            None,
            "nothing to offer"
        );
    }
}
