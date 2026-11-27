//! What the desk writes to depot-server: how its labels and files are named there, and the
//! addresses the requests go to.
//!
//! depot-server keeps the items of an R18 label apart when the label is marked R18 there
//! before the file is sent, and refuses a file sent with `zone=r18` under a label that is
//! not: both are what [`upload_url`] and [`label_url`] are for.
use reqwest::Url;

/// The source the desk's files are listed under in the depot.
pub const SOURCE: &str = "video-desk";
/// The directory, under the source, that holds what was written from R18 labels. The depot
/// leaves files where they are put: the name lets a tool that reads files leave them alone.
pub const ZONE: &str = "r18";

/// The name a label of the desk has in the depot. The depot takes no comma in a name, and
/// no name that is `.` or `..`: those are written with their full-width forms.
#[must_use]
pub fn label_name(name: &str) -> String {
    match name {
        "." => "．".to_owned(),
        ".." => "．．".to_owned(),
        name => name.replace(',', "，"),
    }
}

/// The name of the file a label's videos are joined into: the label's name and the time.
/// What the depot would read as a directory or as a hidden file (`/`, `\\`, a `.` at the
/// start) is written with its full-width form, as in [`label_name`].
#[must_use]
pub fn file_name(label: &str, stamp: &str) -> String {
    let mut name: String = label
        .chars()
        .map(|c| match c {
            '/' => '／',
            '\\' => '＼',
            c => c,
        })
        .collect();
    if name.starts_with('.') {
        name.replace_range(..1, "．");
    }
    format!("{name}-{stamp}.mp4")
}

/// The moment a label's file is named after, `now` to the second: when the label's last file
/// was named after the same second (`last`), with the next number (`-2`, `-3`, …), so that
/// the second file does not take the place of the first in the depot.
#[must_use]
pub fn stamp_after(now: &str, last: Option<&str>) -> String {
    let Some(last) = last else {
        return now.to_owned();
    };
    let number = match last.strip_prefix(now) {
        Some("") => 1,
        Some(rest) => match rest.strip_prefix('-').map(str::parse::<u32>) {
            Some(Ok(n)) => n,
            _ => return now.to_owned(),
        },
        None => return now.to_owned(),
    };
    format!("{now}-{}", number + 1)
}

/// Whether the depot's item `source`/`path` is one the desk put into its zone: a file under
/// [`ZONE`] of [`SOURCE`].
#[must_use]
pub fn in_zone(source: &str, path: &str) -> bool {
    source == SOURCE && path.starts_with(&format!("{ZONE}/"))
}

/// Where the file goes under the source: in [`ZONE`] when it comes from an R18 label.
#[must_use]
pub fn item_path(file: &str, r18: bool) -> String {
    if r18 {
        format!("{ZONE}/{file}")
    } else {
        file.to_owned()
    }
}

/// The address of the list of the depot's labels (`GET`).
pub fn labels_url(depot: &str) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "labels"]);
    Ok(url)
}

/// The address that makes sure of a label in the depot (`PUT`, with `{"r18": true}`).
pub fn label_url(depot: &str, name: &str) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "labels", name]);
    Ok(url)
}

/// The address a file is sent to (`PUT`), with its `title` when it has one. With `r18` the
/// depot is asked to refuse the file unless `label` is an R18 label there.
pub fn upload_url(
    depot: &str,
    path: &str,
    label: &str,
    r18: bool,
    title: Option<&str>,
) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "files", SOURCE])
        .extend(path.split('/'));
    url.query_pairs_mut().append_pair("label", label);
    if let Some(title) = title {
        url.query_pairs_mut().append_pair("title", title);
    }
    if r18 {
        url.query_pairs_mut().append_pair("zone", ZONE);
    }
    Ok(url)
}

/// The directory, under the source, that holds the reference pictures orders were given.
pub const REFS: &str = "refs";

/// What leaving a reference picture in the depot comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filing {
    /// The label is put on the item the picture came from.
    Label { source: String, path: String },
    /// The picture is sent to `path` under [`SOURCE`], titled `title`, unless it is there.
    Upload { path: String, title: String },
}

/// Where a reference picture of `bytes`, handed in as the file `name`, lies under the
/// source: in [`REFS`], named after the file and the first eight hex digits of the SHA-256
/// of the picture, with `ext`, what the picture is. In [`ZONE`] when it comes from an R18
/// label.
#[must_use]
pub fn ref_path(name: &str, bytes: &[u8], ext: &str, r18: bool) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    let content = format!(
        "{:08x}",
        u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
    );
    // the part before the extension; a name that is all extension (".png") has none
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    };
    // a picture that comes back under the name it was given here keeps it
    let stem = stem
        .strip_suffix(content.as_str())
        .and_then(|stem| stem.strip_suffix('-'))
        .unwrap_or(stem);
    let mut kept = String::new();
    for c in stem.chars().filter(|c| !c.is_control()) {
        let c = match c {
            '/' => '／',
            '\\' => '＼',
            '.' if kept.is_empty() => '．',
            c => c,
        };
        if kept.len() + c.len_utf8() > STEM {
            break;
        }
        kept.push(c);
    }
    if kept.is_empty() || kept == "．" {
        kept.clear();
        kept.push_str("ref");
    }
    item_path(&format!("{REFS}/{kept}-{content}.{ext}"), r18)
}

/// The most bytes of a file's name, before the extension, that the name of its reference
/// picture keeps: with the rest, it stays within the 255 a file name has.
const STEM: usize = 200;
/// The most characters of a title the depot takes.
const TITLE: usize = 200;

/// The title of a reference picture in the depot: the name of the file it was handed in as.
#[must_use]
pub fn ref_title(name: &str) -> String {
    name.trim().chars().take(TITLE).collect()
}

/// What is done to leave a reference picture in the depot under a label. `from`: the item of
/// the depot it was chosen from, as its source and path. An item gets the label of an
/// ordinary label where it is. One that gets an R18 label would be in the zone from then on,
/// and gone from every other list: a copy of it is sent into the zone instead, unless it is
/// one of those copies already.
#[must_use]
pub fn filing(
    from: Option<(&str, &str)>,
    name: &str,
    bytes: &[u8],
    ext: &str,
    r18: bool,
) -> Filing {
    match from {
        Some((source, path)) if !r18 || in_zone(source, path) => Filing::Label {
            source: source.to_owned(),
            path: path.to_owned(),
        },
        _ => Filing::Upload {
            path: ref_path(name, bytes, ext, r18),
            title: ref_title(name),
        },
    }
}

/// The address of one item (`GET`, `PATCH`).
pub fn item_url(depot: &str, source: &str, path: &str) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "items", source])
        .extend(path.split('/'));
    Ok(url)
}

/// The address of the list of the items under a label.
pub fn items_url(depot: &str, label: &str) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "items"]);
    url.query_pairs_mut().append_pair("label", label);
    Ok(url)
}

/// Whether the depot's label `name` is R18, as `GET /api/labels` answered; `None` when the
/// depot has no such label.
#[must_use]
pub fn zoned(labels: &serde_json::Value, name: &str) -> Option<bool> {
    let labels = labels["labels"].as_array()?;
    let label = labels.iter().find(|label| label["name"] == name)?;
    Some(label["r18"].as_bool().unwrap_or(false))
}

/// What renaming the depot's label after a label was renamed from `from` to `to` comes to, as
/// `GET /api/labels` answered (`labels`): the depot's name of the label to rename, and the body
/// of the `PATCH`; `None` when the depot has no label of the old name, or the two names are
/// one there. The renamed label is R18 when the label is (`r18`), or either label of the depot
/// is: what was in the zone stays there.
#[must_use]
pub fn relabel(
    labels: &serde_json::Value,
    from: &str,
    to: &str,
    r18: bool,
) -> Option<(String, serde_json::Value)> {
    let (from, to) = (label_name(from), label_name(to));
    if from == to {
        return None;
    }
    let r18 = r18 || zoned(labels, &from)? || zoned(labels, &to) == Some(true);
    let mut body = serde_json::json!({ "name": to });
    if r18 {
        body["r18"] = true.into();
    }
    Some((from, body))
}

/// Whether the depot's item, as `GET /api/items/{source}/{path}` answered it (`item`), carries
/// one of the labels that `GET /api/labels` answered (`labels`) are R18: then it is in the
/// depot's zone wherever its file lies.
#[must_use]
pub fn under_r18_label(item: &serde_json::Value, labels: &serde_json::Value) -> bool {
    item["labels"].as_array().is_some_and(|names| {
        names
            .iter()
            .filter_map(serde_json::Value::as_str)
            .any(|name| zoned(labels, name) == Some(true))
    })
}

/// An address of the depot as the browser that asked can open it. The depot answers with
/// the host the desk reached it by; when that is this machine itself, the name the browser
/// reached the desk by stands in for it.
#[must_use]
pub fn reachable(page: &str, asked: Option<&str>) -> String {
    let here = |url: &Url| {
        url.host_str().is_some_and(|host| {
            let ip = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>();
            host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback())
        })
    };
    // the name the browser came by, without the desk's port
    let name = asked.and_then(|asked| {
        let asked = Url::parse(&format!("http://{asked}/")).ok()?;
        asked.host_str().map(str::to_owned)
    });
    let (Ok(mut url), Some(name)) = (Url::parse(page), name) else {
        return page.to_owned();
    };
    if here(&url) && url.set_host(Some(&name)).is_ok() {
        url.into()
    } else {
        page.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_keeps_its_name_in_the_depot() {
        for name in ["解説", "night shift", "a.b", "..."] {
            assert_eq!(label_name(name), name);
        }
    }

    #[test]
    fn names_the_depot_refuses_are_written_another_way() {
        assert_eq!(label_name("a, b,c"), "a， b，c", "no comma");
        assert_eq!(label_name("."), "．");
        assert_eq!(label_name(".."), "．．");
    }

    #[test]
    fn the_file_is_named_after_the_label_and_the_time() {
        assert_eq!(
            file_name("解説", "20261125-101500"),
            "解説-20261125-101500.mp4"
        );
        assert_eq!(
            file_name("a/b\\c", "20261125-101500"),
            "a／b＼c-20261125-101500.mp4",
            "one file, in no directory of its own"
        );
        assert_eq!(
            file_name("..", "20261125-101500"),
            "．.-20261125-101500.mp4",
            "the depot takes no hidden file"
        );
        assert_ne!(
            file_name("p/q", "20261125-101500"),
            file_name("p_q", "20261125-101500"),
            "two labels do not write over each other's file"
        );
    }

    #[test]
    fn a_file_named_in_the_same_second_as_the_last_one_is_numbered() {
        let now = "20261125-101500";
        assert_eq!(stamp_after(now, None), now, "the first");
        assert_eq!(
            stamp_after(now, Some("20261125-101459")),
            now,
            "a second later"
        );
        assert_eq!(stamp_after(now, Some(now)), "20261125-101500-2");
        assert_eq!(
            stamp_after(now, Some("20261125-101500-2")),
            "20261125-101500-3"
        );
        assert_eq!(
            stamp_after(now, Some("20261125-101459-2")),
            now,
            "the number goes with its second"
        );
    }

    #[test]
    fn what_comes_from_an_r18_label_lies_apart() {
        assert_eq!(item_path("a.mp4", false), "a.mp4");
        assert_eq!(item_path("a.mp4", true), "r18/a.mp4");
    }

    #[test]
    fn a_label_is_one_segment_of_its_address() {
        let url = label_url("http://127.0.0.1:5015", "夜 a/b").expect("an address");
        assert_eq!(
            url.as_str(),
            "http://127.0.0.1:5015/api/labels/%E5%A4%9C%20a%2Fb"
        );
        assert!(label_url("not an address", "a").is_err(), "a bad setting");
    }

    #[test]
    fn a_file_is_sent_with_its_label_and_asks_for_the_zone_only_from_an_r18_label() {
        let plain =
            upload_url("http://d:5015", "a b-1.mp4", "a b", false, None).expect("an address");
        assert_eq!(
            plain.as_str(),
            "http://d:5015/api/files/video-desk/a%20b-1.mp4?label=a+b"
        );
        let zoned =
            upload_url("http://d:5015", "r18/夜-1.mp4", "夜", true, None).expect("an address");
        assert_eq!(
            zoned.as_str(),
            "http://d:5015/api/files/video-desk/r18/%E5%A4%9C-1.mp4?label=%E5%A4%9C&zone=r18"
        );
    }

    // the SHA-256 of "abc" begins with ba7816bf
    const ABC: &[u8] = b"abc";

    #[test]
    fn a_reference_picture_is_named_after_its_file_and_its_content() {
        assert_eq!(
            ref_path("猫.png", ABC, "png", false),
            "refs/猫-ba7816bf.png"
        );
        assert_eq!(
            ref_path("cat.final.JPEG", ABC, "jpg", false),
            "refs/cat.final-ba7816bf.jpg",
            "the extension is that of what the picture is"
        );
        assert_eq!(
            ref_path("cat", ABC, "webp", false),
            "refs/cat-ba7816bf.webp"
        );
        assert_eq!(
            ref_path("猫.png", ABC, "png", true),
            "r18/refs/猫-ba7816bf.png",
            "apart, under an R18 label"
        );
        assert_ne!(
            ref_path("猫.png", ABC, "png", false),
            ref_path("猫.png", b"abd", "png", false),
            "another picture of the same name"
        );
    }

    #[test]
    fn a_reference_picture_is_one_file_in_no_directory_of_its_own() {
        assert_eq!(
            ref_path("a/b\\c.png", ABC, "png", false),
            "refs/a／b＼c-ba7816bf.png"
        );
        assert_eq!(
            ref_path(".hidden.png", ABC, "png", false),
            "refs/．hidden-ba7816bf.png",
            "the depot takes no hidden file"
        );
        assert_eq!(
            ref_path(".png", ABC, "png", false),
            "refs/．png-ba7816bf.png"
        );
        assert_eq!(
            ref_path("a\u{7}b\n.png", ABC, "png", false),
            "refs/ab-ba7816bf.png",
            "no control character"
        );
        for nameless in ["", ".", "\u{7}.png"] {
            assert_eq!(
                ref_path(nameless, ABC, "png", false),
                "refs/ref-ba7816bf.png",
                "{nameless:?}"
            );
        }
    }

    #[test]
    fn a_long_name_is_cut_to_what_a_file_name_holds() {
        let long = format!("{}.png", "猫".repeat(200));
        let path = ref_path(&long, ABC, "png", false);
        let file = path.strip_prefix("refs/").expect("under refs");
        assert!(file.len() <= 255, "{} bytes", file.len());
        assert!(
            file.starts_with("猫猫猫") && file.ends_with("猫-ba7816bf.png"),
            "{file}"
        );
    }

    #[test]
    fn a_picture_named_after_its_content_already_is_not_named_twice() {
        assert_eq!(
            ref_path("猫-ba7816bf.png", ABC, "png", true),
            "r18/refs/猫-ba7816bf.png"
        );
        assert_eq!(
            ref_path("猫-00000000.png", ABC, "png", false),
            "refs/猫-00000000-ba7816bf.png",
            "a number that is not its content's stays"
        );
    }

    #[test]
    fn the_title_of_a_reference_picture_is_its_file_name() {
        assert_eq!(ref_title(" 猫.png "), "猫.png");
        assert_eq!(ref_title(&"a".repeat(250)).chars().count(), 200);
        assert_eq!(ref_title(&"猫".repeat(250)), "猫".repeat(200));
    }

    #[test]
    fn a_picture_from_the_depot_is_labelled_where_it_is_and_copied_into_the_zone() {
        assert_eq!(
            filing(Some(("threejs", "a/猫.png")), "猫.png", ABC, "png", false),
            Filing::Label {
                source: "threejs".into(),
                path: "a/猫.png".into(),
            },
            "an ordinary label is put on the picture itself"
        );
        assert_eq!(
            filing(Some(("threejs", "a/猫.png")), "猫.png", ABC, "png", true),
            Filing::Upload {
                path: "r18/refs/猫-ba7816bf.png".into(),
                title: "猫.png".into(),
            },
            "an R18 label would take the picture away from every other list"
        );
        assert_eq!(
            filing(
                Some((SOURCE, "r18/refs/猫-ba7816bf.png")),
                "猫-ba7816bf.png",
                ABC,
                "png",
                true
            ),
            Filing::Label {
                source: SOURCE.into(),
                path: "r18/refs/猫-ba7816bf.png".into(),
            },
            "one of the copies in the zone is in it already"
        );
        assert_eq!(
            filing(
                Some((SOURCE, "refs/猫-ba7816bf.png")),
                "猫-ba7816bf.png",
                ABC,
                "png",
                true
            ),
            Filing::Upload {
                path: "r18/refs/猫-ba7816bf.png".into(),
                title: "猫-ba7816bf.png".into(),
            },
            "an ordinary one is not"
        );
    }

    #[test]
    fn the_desks_zone_in_the_depot_is_told_by_the_path() {
        assert!(in_zone(SOURCE, "r18/refs/猫-ba7816bf.png"));
        assert!(in_zone(SOURCE, "r18/解説-20261125-101500.mp4"), "an export");
        assert!(!in_zone(SOURCE, "refs/猫-ba7816bf.png"));
        assert!(
            !in_zone("threejs", "r18/猫.png"),
            "what another source keeps there is its own"
        );
        assert!(!in_zone(SOURCE, "r18"), "no file of the zone");
        assert!(!in_zone(SOURCE, "r18x/猫.png"));
        assert!(!in_zone(SOURCE, "refs/r18/猫.png"));
    }

    #[test]
    fn a_picture_from_elsewhere_is_sent() {
        for r18 in [false, true] {
            assert_eq!(
                filing(None, "猫.png", ABC, "png", r18),
                Filing::Upload {
                    path: item_path("refs/猫-ba7816bf.png", r18),
                    title: "猫.png".into(),
                }
            );
        }
    }

    #[test]
    fn an_item_is_named_by_its_source_and_its_path() {
        let url = item_url("http://d:5015", "video-desk", "r18/refs/夜 a.png").expect("an address");
        assert_eq!(
            url.as_str(),
            "http://d:5015/api/items/video-desk/r18/refs/%E5%A4%9C%20a.png"
        );
        assert!(
            item_url("not an address", "a", "b").is_err(),
            "a bad setting"
        );
    }

    #[test]
    fn the_list_of_a_label_names_it() {
        let url = items_url("http://d:5015", "a b,c").expect("an address");
        assert_eq!(url.as_str(), "http://d:5015/api/items?label=a+b%2Cc");
    }

    #[test]
    fn a_reference_picture_is_sent_with_its_title() {
        let url = upload_url(
            "http://d:5015",
            "refs/猫-1.png",
            "解説",
            false,
            Some("猫 & 犬.png"),
        )
        .expect("an address");
        assert_eq!(
            url.as_str(),
            "http://d:5015/api/files/video-desk/refs/%E7%8C%AB-1.png?label=%E8%A7%A3%E8%AA%AC&title=%E7%8C%AB+%26+%E7%8A%AC.png"
        );
    }

    #[test]
    fn the_depot_says_which_of_its_labels_are_r18() {
        let labels = serde_json::json!({"labels": [
            {"name": "解説", "r18": false, "items": 3},
            {"name": "夜", "r18": true, "items": 1},
        ]});
        assert_eq!(zoned(&labels, "解説"), Some(false));
        assert_eq!(zoned(&labels, "夜"), Some(true));
        assert_eq!(
            zoned(&labels, "朝"),
            None,
            "a label the depot does not have"
        );
        assert_eq!(
            zoned(&serde_json::json!({}), "解説"),
            None,
            "an answer without labels"
        );
    }

    #[test]
    fn an_address_on_this_machine_is_given_the_name_the_browser_used() {
        let page = "http://127.0.0.1:5015/view/video-desk/a%20b.mp4";
        for (asked, host) in [
            ("agent-hub:5018", "agent-hub"),
            ("192.168.1.20:5018", "192.168.1.20"),
            ("agent-hub", "agent-hub"),
            ("[fe80::1]:5018", "[fe80::1]"),
        ] {
            assert_eq!(
                reachable(page, Some(asked)),
                format!("http://{host}:5015/view/video-desk/a%20b.mp4"),
                "{asked}"
            );
        }
        assert_eq!(
            reachable("http://localhost:5015/view/x", Some("desk.lan:5018")),
            "http://desk.lan:5015/view/x"
        );
        assert_eq!(
            reachable("http://[::1]:5015/view/x", Some("desk.lan")),
            "http://desk.lan:5015/view/x"
        );
    }

    #[test]
    fn other_addresses_stay_as_the_depot_gave_them() {
        let elsewhere = "http://depot.lan:5015/view/video-desk/a.mp4";
        assert_eq!(reachable(elsewhere, Some("agent-hub:5018")), elsewhere);
        let here = "http://127.0.0.1:5015/view/x";
        assert_eq!(reachable(here, None), here, "nobody said how they came");
        assert_eq!(reachable(here, Some("")), here);
        assert_eq!(reachable(here, Some("a b:1")), here, "no host name");
        assert_eq!(reachable("no address", Some("agent-hub")), "no address");
    }

    #[test]
    fn an_item_under_an_r18_label_of_the_depot_is_in_its_zone() {
        let labels = depot_with(&[("猫", false), ("夜", true)]);
        let item = |labels: &[&str]| serde_json::json!({"source": "threejs", "path": "a.png", "labels": labels});
        assert!(under_r18_label(&item(&["猫", "夜"]), &labels));
        assert!(!under_r18_label(&item(&["猫"]), &labels));
        assert!(!under_r18_label(&item(&[]), &labels));
        assert!(
            !under_r18_label(&item(&["知らない"]), &labels),
            "a label it does not list"
        );
        assert!(
            !under_r18_label(&serde_json::json!({}), &labels),
            "no labels"
        );
    }

    fn depot_with(labels: &[(&str, bool)]) -> serde_json::Value {
        let labels: Vec<_> = labels
            .iter()
            .map(|(name, r18)| serde_json::json!({"name": name, "r18": r18, "items": 1}))
            .collect();
        serde_json::json!({ "labels": labels })
    }

    #[test]
    fn the_depot_renames_the_label_of_the_old_name_to_the_new_one() {
        let asked =
            |labels: &[(&str, bool)], from, to, r18| relabel(&depot_with(labels), from, to, r18);
        let plain = Some(("猫".to_owned(), serde_json::json!({"name": "犬"})));
        let zoned = Some((
            "猫".to_owned(),
            serde_json::json!({"name": "犬", "r18": true}),
        ));
        assert_eq!(asked(&[("猫", false)], "猫", "犬", false), plain);
        assert_eq!(asked(&[], "猫", "犬", false), None, "the depot has no 猫");
        assert_eq!(asked(&[("犬", false)], "猫", "犬", false), None);
        assert_eq!(
            asked(&[("猫", false), ("犬", false)], "猫", "犬", false),
            plain,
            "two ordinary labels are merged"
        );
        // into the zone whenever one of the three is R18; never out of it
        assert_eq!(asked(&[("猫", false)], "猫", "犬", true), zoned);
        assert_eq!(asked(&[("猫", true)], "猫", "犬", false), zoned);
        assert_eq!(
            asked(&[("猫", false), ("犬", true)], "猫", "犬", false),
            zoned
        );
        // under the names the depot takes
        assert_eq!(
            asked(&[("a，b", false)], "a,b", ".", false),
            Some(("a，b".to_owned(), serde_json::json!({"name": "．"})))
        );
        assert_eq!(
            asked(&[("a，b", false)], "a,b", "a，b", false),
            None,
            "the same name there"
        );
    }
}
