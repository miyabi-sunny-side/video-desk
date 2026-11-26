//! How a prompt names the pictures that come with it.
//!
//! A model sees a picture only under its tag, and the families of models write the tag in
//! two forms: `<Picture 1>` and `<image1>`. Both count the pictures alike, from 1, so a
//! prompt written for a model of the one form says the same to a model of the other once
//! its tags are rewritten ([`Tags::rewritten`]).

/// The form of the tags a model reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tags {
    /// `<Picture 1>`: the video models, and the image models made after them.
    Picture,
    /// `<image1>`.
    Image,
}

const FORMS: [Tags; 2] = [Tags::Picture, Tags::Image];

impl Tags {
    /// What stands before the number of a tag.
    fn opening(self) -> &'static str {
        match self {
            Self::Picture => "<Picture ",
            Self::Image => "<image",
        }
    }

    /// How a tag of this form begins, as far as a text has to say it for the tag to be
    /// meant: what the LLM writes after the name of a picture it repeats the tag for.
    #[must_use]
    pub fn begins(self) -> &'static str {
        self.opening().trim_end()
    }

    /// The tag of picture `n` (from 1).
    #[must_use]
    pub fn tag(self, n: usize) -> String {
        format!("{}{n}>", self.opening())
    }

    /// The tag of this form that `text` begins with, and the digits of its number.
    fn read(self, text: &str) -> Option<(&str, &str)> {
        let digits = text.strip_prefix(self.opening())?;
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        (count > 0 && digits[count..].starts_with('>')).then(|| {
            let length = self.opening().len() + count + 1;
            (&text[..length], &digits[..count])
        })
    }

    /// `text` with every tag of the other form written in this one. Nothing else changes.
    #[must_use]
    pub fn rewritten(self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(letter) = rest.chars().next() {
            let other = FORMS
                .into_iter()
                .filter(|form| *form != self)
                .find_map(|form| form.read(rest));
            if let Some((tag, digits)) = other {
                out.push_str(self.opening());
                out.push_str(digits);
                out.push('>');
                rest = &rest[tag.len()..];
            } else {
                out.push(letter);
                rest = &rest[letter.len_utf8()..];
            }
        }
        out
    }

    /// The form of the first tag in `text`; `None` when it names no picture.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        text.char_indices()
            .filter(|(_, letter)| *letter == '<')
            .find_map(|(at, _)| {
                FORMS
                    .into_iter()
                    .find(|form| form.read(&text[at..]).is_some())
            })
    }
}

/// The tag, of either form, that `text` begins with: `<Picture 12>`, `<image3>`.
#[must_use]
pub fn at(text: &str) -> Option<&str> {
    FORMS
        .into_iter()
        .find_map(|form| form.read(text).map(|(tag, _)| tag))
}

/// The numbers of the pictures `text` names by tags of either form, in the order it names them.
#[must_use]
pub fn numbers(text: &str) -> Vec<usize> {
    text.char_indices()
        .filter(|(_, letter)| *letter == '<')
        .filter_map(|(at, _)| {
            FORMS
                .into_iter()
                .find_map(|form| form.read(&text[at..]))
                .and_then(|(_, digits)| digits.parse().ok())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_form_names_a_picture_by_its_number() {
        assert_eq!(Tags::Picture.tag(2), "<Picture 2>");
        assert_eq!(Tags::Image.tag(2), "<image2>");
        assert_eq!(Tags::Image.tag(12), "<image12>");
    }

    #[test]
    fn a_tag_of_either_form_is_found_where_a_text_begins() {
        assert_eq!(at("<Picture 12> and more"), Some("<Picture 12>"));
        assert_eq!(at("<image3>."), Some("<image3>"));
        for none in [
            "<Picture>",
            "<Picture 1",
            "<Picture1>",
            "<image>",
            "<image 1>",
            "<images1>",
            "image1>",
            "a <image1>",
            "",
        ] {
            assert_eq!(at(none), None, "{none:?} begins with no tag");
        }
    }

    #[test]
    fn tags_of_the_other_form_are_rewritten_and_nothing_else_is() {
        assert_eq!(
            Tags::Image
                .rewritten("Give the cat in <Picture 1> the hat of <Picture 12>. Keep <image3>."),
            "Give the cat in <image1> the hat of <image12>. Keep <image3>."
        );
        assert_eq!(
            Tags::Picture.rewritten("<image1> の猫が「<image>」と言う。<Picture 2><image10>"),
            "<Picture 1> の猫が「<image>」と言う。<Picture 2><Picture 10>",
            "what is no tag stays, and so does a tag of this form"
        );
        let plain = "A cat < a dog > a bird.";
        assert_eq!(Tags::Image.rewritten(plain), plain);
        assert_eq!(Tags::Picture.rewritten(""), "");
    }

    #[test]
    fn the_form_of_a_text_is_the_one_of_its_first_tag() {
        assert_eq!(
            Tags::of("The cat of <image1> and <Picture 2>."),
            Some(Tags::Image)
        );
        assert_eq!(Tags::of("< <Picture 3>"), Some(Tags::Picture));
        assert_eq!(Tags::of("No picture is named: <image>."), None);
    }

    #[test]
    fn the_numbers_of_the_pictures_a_text_names_are_read_from_tags_of_either_form() {
        assert_eq!(
            numbers("Give the cat in <image1> the hat of <Picture 12>, and <image3>."),
            [1, 12, 3]
        );
        assert_eq!(numbers("<image2><image2>"), [2, 2]);
        for none in ["A cat.", "<image>", "<Picture1>", "<image 1>", ""] {
            assert!(numbers(none).is_empty(), "{none:?} names no picture");
        }
    }

    #[test]
    fn a_repeated_tag_is_cut_off_where_it_begins() {
        assert_eq!(Tags::Picture.begins(), "<Picture");
        assert_eq!(Tags::Image.begins(), "<image");
    }
}
