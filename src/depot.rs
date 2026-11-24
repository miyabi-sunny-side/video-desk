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

/// Where the file goes under the source: in [`ZONE`] when it comes from an R18 label.
#[must_use]
pub fn item_path(file: &str, r18: bool) -> String {
    if r18 {
        format!("{ZONE}/{file}")
    } else {
        file.to_owned()
    }
}

/// The address that makes sure of a label in the depot (`PUT`, with `{"r18": true}`).
pub fn label_url(depot: &str, name: &str) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "labels", name]);
    Ok(url)
}

/// The address a file is sent to (`PUT`). With `r18` the depot is asked to refuse the file
/// unless `label` is an R18 label there.
pub fn upload_url(depot: &str, path: &str, label: &str, r18: bool) -> Result<Url, String> {
    let mut url = Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
    url.path_segments_mut()
        .map_err(|()| "the depot's address cannot hold a path")?
        .extend(["api", "files", SOURCE])
        .extend(path.split('/'));
    url.query_pairs_mut().append_pair("label", label);
    if r18 {
        url.query_pairs_mut().append_pair("zone", ZONE);
    }
    Ok(url)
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
        let plain = upload_url("http://d:5015", "a b-1.mp4", "a b", false).expect("an address");
        assert_eq!(
            plain.as_str(),
            "http://d:5015/api/files/video-desk/a%20b-1.mp4?label=a+b"
        );
        let zoned = upload_url("http://d:5015", "r18/夜-1.mp4", "夜", true).expect("an address");
        assert_eq!(
            zoned.as_str(),
            "http://d:5015/api/files/video-desk/r18/%E5%A4%9C-1.mp4?label=%E5%A4%9C&zone=r18"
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
}
