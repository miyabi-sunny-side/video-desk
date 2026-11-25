//! Which video model a job is made with, and what becomes of the one ComfyUI holds.
//!
//! ComfyUI keeps the model it loaded and does not let go of it when a job asks for another:
//! two of them do not fit into the memory of a machine that holds one. So the desk remembers
//! which one ComfyUI holds, and has it let go before a job with another one is queued.
use crate::{config::Choice, job::Job};

/// The choice on offer that `last`, the model of an earlier job, is now. A model is its
/// file: the one of the same name and file, else the one that samples the file in the same
/// way, else the first that loads the file. A name alone, on another file, is another model.
fn still<'a>(choices: &'a [Choice], last: &Choice) -> Option<&'a Choice> {
    let same_file = || choices.iter().filter(|choice| choice.unet == last.unet);
    let sampled = |choice: &&Choice| {
        (choice.steps, &choice.sampler, &choice.scheduler)
            == (last.steps, &last.sampler, &last.scheduler)
    };
    same_file()
        .find(|choice| choice.name == last.name)
        .or_else(|| same_file().find(sampled))
        .or_else(|| same_file().next())
}

/// The model the page offers first, and a job that names none is made with: the one ComfyUI
/// was sent last, while it is on offer, else the first of `choices`. `None` only for no
/// choices at all.
#[must_use]
pub fn offered<'a>(choices: &'a [Choice], last: Option<&Choice>) -> Option<&'a Choice> {
    last.and_then(|last| still(choices, last))
        .or_else(|| choices.first())
}

/// The model an order is made with: the one it names, or the one offered first when it
/// names none. `None` for a name that is not on offer.
#[must_use]
pub fn asked<'a>(
    choices: &'a [Choice],
    name: Option<&str>,
    last: Option<&Choice>,
) -> Option<&'a Choice> {
    match name {
        Some(name) => choices.iter().find(|choice| choice.name == name),
        None => offered(choices, last),
    }
}

/// The model of the job that was sent to ComfyUI last. `jobs` is oldest first, the order
/// they are made in.
#[must_use]
pub fn last_sent(jobs: &[Job]) -> Option<&Choice> {
    let mut sent = jobs.iter().rev().filter(|job| job.prompt_id.is_some());
    sent.find_map(|job| job.model.as_ref())
}

/// What the desk knows about the video model in ComfyUI's memory.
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
        assert_eq!(offered(&[], None), None, "nothing to offer");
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
            job.prompt_id = prompt.map(str::to_owned);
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
        assert_eq!(last_sent(&jobs[2..]), None, "no record");
        assert_eq!(last_sent(&[]), None);
    }
}
