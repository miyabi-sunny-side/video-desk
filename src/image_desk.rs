//! The decoupled still desk (`image-desk`): its shelf of finished pictures and its characters,
//! read over HTTP and put in the shape the page uses. The two services share no database: the
//! page asks video-desk, which asks image-desk, and a picture chosen is copied into the local
//! asset library, so a job keeps its own copy whatever image-desk does with it later.
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// How long a list or a small picture may take.
const QUICK: Duration = Duration::from_secs(10);
/// How long a whole PNG may take.
const WHOLE: Duration = Duration::from_mins(1);
/// How many finished pictures a page of the shelf asks for when it is not told, and at most
/// (image-desk answers at most 100).
pub const PAGE: u32 = 30;
pub const PAGE_MOST: u32 = 100;
/// How many pictures one import copies at most: the most a slot of the form takes at once.
pub const IMPORT_MOST: usize = 16;

/// A finished picture of image-desk's shelf, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Final {
    pub id: u64,
    /// What made it: `gacha` (a candidate of a gacha, finished), `edit` or `import` (brought by
    /// the user), or whatever a later image-desk names.
    pub kind: String,
    pub width: u32,
    pub height: u32,
    /// The model it was drawn with; `None` for a picture brought.
    pub model: Option<String>,
    /// The name of the file it was brought as; `None` for one that was drawn.
    pub name: Option<String>,
    pub created_unix: u64,
    /// Where the page fetches it small.
    pub small: String,
}

/// One page of the shelf: its drawn pictures, newest first, and where the next page begins
/// (`before`), or `None` when there is no more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shelf {
    pub finals: Vec<Final>,
    pub next: Option<u64>,
}

/// A character of image-desk: a name and the pictures that show it, in their order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Character {
    pub id: u64,
    pub name: String,
    pub reading: Option<String>,
    pub pictures: Vec<Held>,
    pub updated_unix: u64,
}

/// A picture of the shelf a character holds, with its role (the front, the whole body…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Held {
    pub id: u64,
    pub role: String,
    pub width: u32,
    pub height: u32,
    /// Where the page fetches it small.
    pub small: String,
}

/// Why image-desk gave nothing to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// It could not be reached: stopped, or not where `image_desk.url` says.
    Unreachable(String),
    /// It answered with an error of its own.
    Failed(String),
    /// It has no such picture or character.
    NotFound(String),
    /// It answered in a shape video-desk does not read.
    Odd(String),
    /// It has no such route: an image-desk of a version before it.
    Outdated(String),
}

/// A label of image-desk's album, with how many pictures bear it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Label {
    pub id: u64,
    pub name: String,
    pub reading: Option<String>,
    pub count: u64,
}

/// The labels of the album, and how many pictures it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Labels {
    pub labels: Vec<Label>,
    pub album: u64,
}

/// A label as a picture of the album bears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: u64,
    pub name: String,
}

/// A picture of the album: a finished picture, with its labels and when it was put in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlbumPicture {
    #[serde(flatten)]
    pub picture: Final,
    pub labels: Vec<Named>,
    pub added_unix: u64,
}

/// One page of the album, the last put in first: `total` pictures are of what was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Album {
    pub pictures: Vec<AlbumPicture>,
    pub total: u64,
    pub offset: u64,
    pub limit: u64,
}

/// The whole number `key` of `item`, or why there is none.
fn count(item: &Value, key: &str, what: &str) -> Result<u64, Trouble> {
    item.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| Trouble::Odd(format!("{what} without {key}")))
}

/// Reads a label as `GET /api/labels` and the album tell it: its id and name.
fn named(item: &Value, what: &str) -> Result<Named, Trouble> {
    Ok(Named {
        id: id(item, what)?,
        name: text(item, "name").ok_or_else(|| Trouble::Odd(format!("{what} without a name")))?,
    })
}

/// Reads `GET /api/labels` of image-desk.
pub fn read_labels(body: &Value) -> Result<Labels, Trouble> {
    let labels = body
        .get("labels")
        .and_then(Value::as_array)
        .ok_or_else(|| Trouble::Odd("the answer has no list of labels".into()))?
        .iter()
        .map(|item| {
            let Named { id, name } = named(item, "a label")?;
            Ok(Label {
                id,
                name,
                reading: text(item, "reading"),
                count: count(item, "count", "a label")?,
            })
        })
        .collect::<Result<_, Trouble>>()?;
    Ok(Labels {
        labels,
        album: count(body, "album", "the labels")?,
    })
}

/// Reads `GET /api/album` of image-desk.
pub fn read_album(body: &Value) -> Result<Album, Trouble> {
    let pictures = body
        .get("pictures")
        .and_then(Value::as_array)
        .ok_or_else(|| Trouble::Odd("the album has no list of pictures".into()))?
        .iter()
        .map(|item| {
            let id = id(item, "a picture of the album")?;
            let labels = item
                .get("labels")
                .and_then(Value::as_array)
                .map(|labels| {
                    labels
                        .iter()
                        .map(|label| named(label, "a label of a picture"))
                        .collect::<Result<Vec<_>, Trouble>>()
                })
                .transpose()?
                .unwrap_or_default();
            Ok(AlbumPicture {
                picture: Final {
                    id,
                    kind: text(item, "kind").unwrap_or_default(),
                    width: size(item, "width"),
                    height: size(item, "height"),
                    model: item.get("recipe").and_then(|recipe| text(recipe, "model")),
                    name: text(item, "name"),
                    created_unix: seconds(item, "created"),
                    small: small_of(id),
                },
                labels,
                added_unix: seconds(item, "added"),
            })
        })
        .collect::<Result<_, Trouble>>()?;
    Ok(Album {
        pictures,
        total: count(body, "total", "the album")?,
        offset: count(body, "offset", "the album")?,
        limit: count(body, "limit", "the album")?,
    })
}

/// Why image-desk answered `status` (no success) with `body`: what it said, or for a route it
/// has no answer of its own for, that it is of a version before the route.
#[must_use]
pub fn refusal(status: u16, body: &str) -> Trouble {
    let said = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| text(&body, "error"));
    match (status, said) {
        (404, Some(said)) => Trouble::NotFound(said),
        (404, None) => {
            Trouble::Outdated("image-desk has no such route: it is of a version before it".into())
        }
        (_, Some(said)) => Trouble::Failed(said),
        (_, None) => Trouble::Failed(format!("image-desk answered HTTP {status}")),
    }
}

/// Where the page fetches finished picture `id` small, through video-desk.
#[must_use]
pub fn small_of(id: u64) -> String {
    format!("/api/image-desk/finals/{id}/small")
}

/// The milliseconds image-desk keeps its times in, as seconds; 0 where it says none.
fn seconds(item: &Value, key: &str) -> u64 {
    item.get(key).and_then(Value::as_u64).unwrap_or(0) / 1000
}

fn size(item: &Value, key: &str) -> u32 {
    item.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

fn text(item: &Value, key: &str) -> Option<String> {
    item.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn id(item: &Value, what: &str) -> Result<u64, Trouble> {
    item.get("id")
        .and_then(Value::as_u64)
        .filter(|&id| id > 0)
        .ok_or_else(|| Trouble::Odd(format!("{what} without an id")))
}

/// Reads `GET /api/finals?before=&limit=` of image-desk, which was asked for `limit`: the
/// pictures drawn among them, and where the next page begins while the page was full.
pub fn read_shelf(body: &Value, limit: u32) -> Result<Shelf, Trouble> {
    let list = body
        .get("finals")
        .and_then(Value::as_array)
        .ok_or_else(|| Trouble::Odd("the shelf has no list of finished pictures".into()))?;
    let mut finals = Vec::new();
    let mut lowest = None;
    for item in list {
        let id = id(item, "a finished picture")?;
        lowest = Some(lowest.map_or(id, |low: u64| low.min(id)));
        if item.get("state").and_then(Value::as_str) != Some("done") {
            continue;
        }
        finals.push(Final {
            id,
            kind: text(item, "kind").unwrap_or_default(),
            width: size(item, "width"),
            height: size(item, "height"),
            model: item.get("recipe").and_then(|recipe| text(recipe, "model")),
            name: text(item, "name"),
            created_unix: seconds(item, "created"),
            small: small_of(id),
        });
    }
    let full = u32::try_from(list.len()).unwrap_or(u32::MAX) >= limit;
    Ok(Shelf {
        finals,
        next: if full { lowest } else { None },
    })
}

/// Reads one character of `GET /api/characters` or `GET /api/characters/{id}`.
pub fn read_character(item: &Value) -> Result<Character, Trouble> {
    let id = id(item, "a character")?;
    let name =
        text(item, "name").ok_or_else(|| Trouble::Odd(format!("character {id} has no name")))?;
    let pictures = item
        .get("pictures")
        .and_then(Value::as_array)
        .ok_or_else(|| Trouble::Odd(format!("character {id} has no list of pictures")))?
        .iter()
        .map(|picture| {
            let held = self::id(picture, "a picture of a character")?;
            Ok(Held {
                id: held,
                role: text(picture, "role").unwrap_or_default(),
                width: size(picture, "width"),
                height: size(picture, "height"),
                small: small_of(held),
            })
        })
        .collect::<Result<_, Trouble>>()?;
    Ok(Character {
        id,
        name,
        reading: text(item, "reading"),
        pictures,
        updated_unix: seconds(item, "updated"),
    })
}

/// Reads `GET /api/characters` of image-desk.
pub fn read_characters(body: &Value) -> Result<Vec<Character>, Trouble> {
    body.get("characters")
        .and_then(Value::as_array)
        .ok_or_else(|| Trouble::Odd("the answer has no list of characters".into()))?
        .iter()
        .map(read_character)
        .collect()
}

/// A picture as image-desk answers it: its bytes and their type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub kind: String,
}

/// Asks an image-desk over HTTP.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
}

impl Client {
    #[must_use]
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    /// Answers a GET of `path` that succeeded, or why there is none.
    async fn get(&self, path: &str, wait: Duration) -> Result<reqwest::Response, Trouble> {
        let response = self
            .http
            .get(format!("{}{path}", self.base))
            .timeout(wait)
            .send()
            .await
            .map_err(|e| Trouble::Unreachable(format!("image-desk cannot be reached: {e}")))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let said = response.text().await.unwrap_or_default();
        Err(refusal(status.as_u16(), &said))
    }

    async fn json(&self, path: &str) -> Result<Value, Trouble> {
        self.get(path, QUICK)
            .await?
            .json()
            .await
            .map_err(|e| Trouble::Odd(format!("image-desk answered no JSON: {e}")))
    }

    /// One page of the shelf, newest first: `limit` pictures before `before`, or the newest.
    pub async fn shelf(&self, before: Option<u64>, limit: u32) -> Result<Shelf, Trouble> {
        let mut path = format!("/api/finals?limit={limit}");
        if let Some(before) = before {
            use std::fmt::Write as _;
            let _ = write!(path, "&before={before}");
        }
        read_shelf(&self.json(&path).await?, limit)
    }

    /// The labels of the album, with how many pictures bear each.
    pub async fn labels(&self) -> Result<Labels, Trouble> {
        read_labels(&self.json("/api/labels").await?)
    }

    /// One page of the album, the last put in first: the pictures that bear every label of
    /// `labels`, of one `kind` when it is told, `limit` of them from `offset` on.
    pub async fn album(
        &self,
        labels: &[u64],
        kind: Option<&str>,
        offset: u64,
        limit: u32,
    ) -> Result<Album, Trouble> {
        use std::fmt::Write as _;
        let mut path = format!("/api/album?offset={offset}&limit={limit}");
        if !labels.is_empty() {
            let ids: Vec<String> = labels.iter().map(u64::to_string).collect();
            let _ = write!(path, "&labels={}", ids.join(","));
        }
        if let Some(kind) = kind {
            let _ = write!(path, "&kind={kind}");
        }
        read_album(&self.json(&path).await?)
    }

    /// The characters, the last changed first.
    pub async fn characters(&self) -> Result<Vec<Character>, Trouble> {
        read_characters(&self.json("/api/characters").await?)
    }

    /// Character `id`.
    pub async fn character(&self, id: u64) -> Result<Character, Trouble> {
        read_character(&self.json(&format!("/api/characters/{id}")).await?)
    }

    async fn picture(&self, path: &str, wait: Duration) -> Result<Picture, Trouble> {
        let response = self.get(path, wait).await?;
        let kind = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .unwrap_or("")
            .to_owned();
        if !kind.starts_with("image/") {
            return Err(Trouble::Odd(format!(
                "image-desk answered {kind:?} for a picture"
            )));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| Trouble::Unreachable(format!("reading a picture failed: {e}")))?;
        Ok(Picture {
            bytes: bytes.to_vec(),
            kind,
        })
    }

    /// Finished picture `id` shrunk, as image-desk serves it.
    pub async fn small(&self, id: u64) -> Result<Picture, Trouble> {
        self.picture(&format!("/api/finals/{id}/small"), QUICK)
            .await
    }

    /// Finished picture `id` whole, as PNG.
    pub async fn whole(&self, id: u64) -> Result<Picture, Trouble> {
        self.picture(&format!("/api/finals/{id}/picture"), WHOLE)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn drawn(id: u64, kind: &str) -> Value {
        json!({
            "id": id, "kind": kind, "gacha": 3, "candidate": 9, "seed": 1, "state": "done",
            "error": null, "created": 1_764_800_000_123_u64, "started": null, "finished": null,
            "width": 832, "height": 1216,
            "recipe": {"model": "anima-turbo", "family": "anima", "positive": "a lighthouse"},
        })
    }

    #[test]
    fn the_shelf_keeps_the_drawn_pictures_newest_first_in_the_page_shape() {
        let mut brought = drawn(7, "import");
        brought["recipe"] = Value::Null;
        brought["name"] = json!(" harbor.png ");
        let mut waiting = drawn(6, "gacha");
        waiting["state"] = json!("running");
        let body = json!({"finals": [drawn(8, "edit"), brought, waiting, drawn(5, "gacha")]});
        let shelf = read_shelf(&body, 30).expect("read");
        assert_eq!(
            shelf.finals.iter().map(|f| f.id).collect::<Vec<_>>(),
            [8, 7, 5],
            "a picture not drawn yet is left out"
        );
        assert_eq!(
            shelf.finals[0],
            Final {
                id: 8,
                kind: "edit".into(),
                width: 832,
                height: 1216,
                model: Some("anima-turbo".into()),
                name: None,
                created_unix: 1_764_800_000,
                small: "/api/image-desk/finals/8/small".into(),
            }
        );
        assert_eq!(
            (
                shelf.finals[1].model.as_deref(),
                shelf.finals[1].name.as_deref()
            ),
            (None, Some("harbor.png")),
            "a picture brought has its name and no model"
        );
        assert_eq!(shelf.next, None, "a page that was not full is the last");
    }

    #[test]
    fn a_full_page_tells_where_the_next_begins_even_when_its_last_is_not_drawn() {
        let mut waiting = drawn(4, "gacha");
        waiting["state"] = json!("waiting");
        let body = json!({"finals": [drawn(9, "gacha"), drawn(6, "edit"), waiting]});
        let shelf = read_shelf(&body, 3).expect("read");
        assert_eq!(shelf.finals.len(), 2);
        assert_eq!(shelf.next, Some(4), "the lowest id asked for, drawn or not");
    }

    #[test]
    fn a_shelf_of_another_shape_is_odd() {
        for body in [
            json!({"gachas": []}),
            json!({"finals": {}}),
            json!({"finals": [{"kind": "gacha", "state": "done"}]}),
            json!([]),
        ] {
            assert!(
                matches!(read_shelf(&body, 30), Err(Trouble::Odd(_))),
                "{body}"
            );
        }
        assert_eq!(
            read_shelf(&json!({"finals": []}), 30),
            Ok(Shelf {
                finals: Vec::new(),
                next: None
            }),
            "an empty shelf is no trouble"
        );
    }

    #[test]
    fn a_character_keeps_its_pictures_in_their_order_with_their_roles() {
        let body = json!({"characters": [{
            "id": 2, "name": " Sample One ", "reading": "", "memo": "m", "tags": "t",
            "description": "d", "voice_id": null, "created": 1_000, "updated": 1_764_800_000_999_u64,
            "pictures": [
                {"id": 31, "role": "正面", "width": 768, "height": 1344, "picture": "/api/finals/31/picture", "small": "/api/finals/31/small"},
                {"id": 12, "role": "", "width": 640, "height": 640, "picture": "/api/finals/12/picture", "small": "/api/finals/12/small"},
            ],
        }]});
        let characters = read_characters(&body).expect("read");
        assert_eq!(
            characters,
            [Character {
                id: 2,
                name: "Sample One".into(),
                reading: None,
                pictures: vec![
                    Held {
                        id: 31,
                        role: "正面".into(),
                        width: 768,
                        height: 1344,
                        small: "/api/image-desk/finals/31/small".into(),
                    },
                    Held {
                        id: 12,
                        role: String::new(),
                        width: 640,
                        height: 640,
                        small: "/api/image-desk/finals/12/small".into(),
                    },
                ],
                updated_unix: 1_764_800_000,
            }]
        );
        assert_eq!(
            read_character(&body["characters"][0]),
            Ok(characters[0].clone())
        );
    }

    #[test]
    fn the_labels_are_read_with_how_many_pictures_bear_each() {
        let body = json!({"labels": [
            {"id": 3, "name": " 海 ", "reading": "うみ", "count": 4, "created": 1, "updated": 2},
            {"id": 7, "name": "灯台", "reading": null, "count": 0},
        ], "album": 9});
        assert_eq!(
            read_labels(&body),
            Ok(Labels {
                labels: vec![
                    Label {
                        id: 3,
                        name: "海".into(),
                        reading: Some("うみ".into()),
                        count: 4
                    },
                    Label {
                        id: 7,
                        name: "灯台".into(),
                        reading: None,
                        count: 0
                    },
                ],
                album: 9,
            })
        );
        for odd in [
            json!({"items": []}),
            json!({"labels": [{"id": 1, "count": 2}], "album": 2}),
            json!({"labels": []}),
        ] {
            assert!(matches!(read_labels(&odd), Err(Trouble::Odd(_))), "{odd}");
        }
    }

    #[test]
    fn a_page_of_the_album_keeps_its_pictures_with_their_labels_in_the_page_shape() {
        let mut first = drawn(12, "gacha");
        first["added"] = json!(1_764_800_100_000_u64);
        first["labels"] = json!([{"id": 3, "name": "海"}, {"id": 7, "name": "灯台"}]);
        first["picture"] = json!("/api/finals/12/picture");
        let mut brought = drawn(5, "import");
        brought["recipe"] = Value::Null;
        brought["name"] = json!("harbor.png");
        brought["added"] = json!(1_764_800_050_000_u64);
        brought["labels"] = json!([]);
        let body = json!({"pictures": [first, brought], "total": 7, "offset": 2, "limit": 2});
        let album = read_album(&body).expect("read");
        assert_eq!((album.total, album.offset, album.limit), (7, 2, 2));
        assert_eq!(
            album.pictures[0],
            AlbumPicture {
                picture: Final {
                    id: 12,
                    kind: "gacha".into(),
                    width: 832,
                    height: 1216,
                    model: Some("anima-turbo".into()),
                    name: None,
                    created_unix: 1_764_800_000,
                    small: "/api/image-desk/finals/12/small".into(),
                },
                labels: vec![
                    Named {
                        id: 3,
                        name: "海".into()
                    },
                    Named {
                        id: 7,
                        name: "灯台".into()
                    },
                ],
                added_unix: 1_764_800_100,
            }
        );
        assert_eq!(
            album.pictures[1].picture.name.as_deref(),
            Some("harbor.png")
        );
        for odd in [
            json!({"finals": []}),
            json!({"pictures": [], "offset": 0, "limit": 50}),
            json!({"pictures": [{"kind": "gacha"}], "total": 1, "offset": 0, "limit": 50}),
        ] {
            assert!(matches!(read_album(&odd), Err(Trouble::Odd(_))), "{odd}");
        }
    }

    #[test]
    fn an_answer_that_is_no_success_says_why_and_tells_a_route_image_desk_lacks() {
        assert_eq!(
            refusal(404, r#"{"error": "no finished picture 3"}"#),
            Trouble::NotFound("no finished picture 3".into())
        );
        assert!(
            matches!(refusal(404, "API route not found"), Trouble::Outdated(_)),
            "a route an image-desk of before does not have"
        );
        assert_eq!(
            refusal(409, r#"{"error": "the inbox holds 100 pictures"}"#),
            Trouble::Failed("the inbox holds 100 pictures".into())
        );
        assert_eq!(
            refusal(503, "busy"),
            Trouble::Failed("image-desk answered HTTP 503".into())
        );
    }

    #[test]
    fn characters_of_another_shape_are_odd() {
        for body in [
            json!({"items": []}),
            json!({"characters": [{"id": 1, "pictures": []}]}),
            json!({"characters": [{"id": 1, "name": "A"}]}),
            json!({"characters": [{"id": 1, "name": "A", "pictures": [{"role": "x"}]}]}),
        ] {
            assert!(
                matches!(read_characters(&body), Err(Trouble::Odd(_))),
                "{body}"
            );
        }
    }
}
