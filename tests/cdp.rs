use serde_json::json;
use std::path::Path;

#[path = "support/cdp.rs"]
mod cdp;

#[test]
fn chrome_args_include_required_headless_flags_and_exclude_single_process() {
    let args = cdp::chrome_args(Path::new("/tmp/test-profile"));

    for required in [
        "--remote-debugging-port=0",
        "--user-data-dir=/tmp/test-profile",
        "--window-size=1280,800",
        "--hide-scrollbars",
        "--no-first-run",
        "--no-default-browser-check",
        "--no-proxy-server",
        "--password-store=basic",
        "--use-mock-keychain",
        "--disable-gpu",
        "--disable-dev-shm-usage",
    ] {
        assert!(
            args.iter().any(|arg| arg == required),
            "missing required chrome flag {required}: {args:?}"
        );
    }
    assert!(
        !args.iter().any(|arg| arg.starts_with("--single-process")),
        "must not pass --single-process: {args:?}"
    );
}

#[test]
fn parse_ws_url_extracts_devtools_endpoint_from_stderr_log() {
    let log =
        "\nDevTools listening on ws://127.0.0.1:40359/devtools/browser/97ace592\n[WARNING] noise\n";
    assert_eq!(
        cdp::parse_ws_url(log).as_deref(),
        Some("ws://127.0.0.1:40359/devtools/browser/97ace592"),
        "should extract the DevTools WebSocket URL from stderr log"
    );
    assert_eq!(
        cdp::parse_ws_url("[WARNING] no endpoint yet\n"),
        None,
        "should return None until DevTools prints its listening URL"
    );
}

#[test]
fn normalize_cdp_url_handles_empty_valid_and_invalid_values() {
    assert_eq!(
        cdp::normalize_cdp_url(None),
        Ok(None),
        "unset CHROME_CDP_URL should launch a managed browser"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some("   ")),
        Ok(None),
        "blank CHROME_CDP_URL should launch a managed browser"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some(" ws://127.0.0.1:9222/devtools/browser/abc \n")),
        Ok(Some("ws://127.0.0.1:9222/devtools/browser/abc".to_owned())),
        "ws:// URL should be trimmed and accepted"
    );
    assert_eq!(
        cdp::normalize_cdp_url(Some("wss://example.test/devtools/browser/abc")),
        Ok(Some("wss://example.test/devtools/browser/abc".to_owned())),
        "wss:// URL should be accepted"
    );
    assert!(
        cdp::normalize_cdp_url(Some("http://127.0.0.1:9222")).is_err(),
        "non-WebSocket URL should be rejected"
    );
}

#[test]
fn truthy_follows_javascript_semantics() {
    for falsy in [json!(null), json!(false), json!(0), json!(0.0), json!("")] {
        assert!(!cdp::truthy(&falsy), "{falsy} should be falsy");
    }
    for truthy in [
        json!(true),
        json!(1),
        json!(-1),
        json!("ok"),
        json!([]),
        json!({}),
    ] {
        assert!(cdp::truthy(&truthy), "{truthy} should be truthy");
    }
}

#[test]
fn wrap_js_normalizes_args_and_guards_trailing_line_comments() {
    let no_args = cdp::wrap_js("return 1; // comment", &json!(null));
    assert!(
        no_args.contains("return 1; // comment\n}).apply(null, [])"),
        "null args should become [] and trailing comment must not swallow closing brace: {no_args}"
    );

    let single = cdp::wrap_js("return arguments[0];", &json!("card"));
    assert!(
        single.ends_with(".apply(null, [\"card\"])"),
        "scalar arg should be wrapped in a 1-element array: {single}"
    );

    let many = cdp::wrap_js("return arguments.length;", &json!([1, "two"]));
    assert!(
        many.ends_with(".apply(null, [1,\"two\"])"),
        "array args should be forwarded as-is: {many}"
    );
}

#[test]
fn parse_key_maps_supported_keys_and_modifiers() {
    assert_eq!(
        cdp::parse_key("Tab"),
        Some(cdp::KeySpec {
            key: "Tab".to_owned(),
            code: "Tab".to_owned(),
            virtual_key_code: 9,
            modifiers: 0,
        }),
        "Tab should map to VK 9 with no modifiers"
    );
    assert_eq!(
        cdp::parse_key("Shift+Tab"),
        Some(cdp::KeySpec {
            key: "Tab".to_owned(),
            code: "Tab".to_owned(),
            virtual_key_code: 9,
            modifiers: 8,
        }),
        "Shift+Tab should set Shift modifier bit 8"
    );
    assert_eq!(
        cdp::parse_key("Control+z"),
        Some(cdp::KeySpec {
            key: "z".to_owned(),
            code: "KeyZ".to_owned(),
            virtual_key_code: u32::from(b'Z'),
            modifiers: 2,
        }),
        "Control+z should set Ctrl modifier bit 2 and KeyZ"
    );
    assert_eq!(
        cdp::parse_key("Control+Shift+z"),
        Some(cdp::KeySpec {
            key: "z".to_owned(),
            code: "KeyZ".to_owned(),
            virtual_key_code: u32::from(b'Z'),
            modifiers: 10,
        }),
        "Control+Shift+z should combine Ctrl and Shift bits"
    );
    assert_eq!(
        cdp::parse_key("?"),
        Some(cdp::KeySpec {
            key: "?".to_owned(),
            code: "Slash".to_owned(),
            virtual_key_code: 191,
            modifiers: 8,
        }),
        "? should map to Slash with Shift modifier bit 8"
    );
    assert_eq!(
        cdp::parse_key("Shift"),
        Some(cdp::KeySpec {
            key: "Shift".to_owned(),
            code: "ShiftLeft".to_owned(),
            virtual_key_code: 16,
            modifiers: 0,
        }),
        "Shift should map to ShiftLeft"
    );
    for (name, expected_vk) in [
        ("Escape", 27),
        ("Delete", 46),
        ("Home", 36),
        ("End", 35),
        ("ArrowLeft", 37),
        ("ArrowUp", 38),
        ("ArrowRight", 39),
        ("ArrowDown", 40),
    ] {
        assert_eq!(
            cdp::parse_key(name).map(|spec| spec.virtual_key_code),
            Some(expected_vk),
            "{name} should map to VK {expected_vk}"
        );
    }
    assert_eq!(
        cdp::parse_key("UnknownKey"),
        None,
        "unknown key should return None"
    );
}
