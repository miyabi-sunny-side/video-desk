//! A real browser for the page tests: chrome-headless-shell of Chrome for Testing, driven
//! through the chromedriver of the same version over HTTP, by the commands of W3C
//! `WebDriver`, and by the commands of the Chrome `DevTools` Protocol chromedriver passes on
//! (`goog/cdp/execute`) for what `WebDriver` has no command for: the width and the theme of
//! the window, the mouse and the keys as a person works them, and scripts every document of
//! the page runs first.
//! `bin/browser` fetches both programs, of the version it pins, into the cache.
use base64::Engine;
use serde_json::{Value, json};
use std::{
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use crate::rig::{TRIES, free_port};

/// How long [`Page::until`] waits for what it waits for.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often it looks again.
const AGAIN: Duration = Duration::from_millis(10);

/// One browser with one page, for every test of a run, one test after another.
pub struct Page {
    driver: Child,
    /// The URL of the session, which the commands are sent under.
    session: String,
    http: reqwest::Client,
    /// Where pictures for a person to look at are saved: SHOTS, when it is set.
    shots: Option<PathBuf>,
    /// Whether chromedriver and what it started have ended.
    ended: bool,
    /// The temporary directory chromedriver and the browser are started with (`TMPDIR`): the
    /// profile of the session lies in it, and goes with it once they have ended (a field is
    /// dropped after `drop`).
    _scratch: tempfile::TempDir,
}

/// Where `bin/browser` keeps the programs, which it fetches when they are not there yet.
fn fetched() -> PathBuf {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/bin/browser");
    let ran = Command::new("python3")
        .arg("-B")
        .arg(script)
        .stderr(Stdio::inherit())
        .output()
        .unwrap_or_else(|error| panic!("{script} could not be run: {error}"));
    assert!(
        ran.status.success(),
        "{script} did not fetch the browser ({})",
        ran.status
    );
    PathBuf::from(String::from_utf8(ran.stdout).unwrap().trim())
}

/// Whether a JSON value is one JavaScript takes for true.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(yes) => *yes,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

impl Page {
    /// Starts chromedriver, and a session with a browser that runs `scripts` first in every
    /// document it opens.
    pub async fn start(scripts: &[&str]) -> Self {
        let place = fetched();
        let scratch = tempfile::tempdir().unwrap();
        let http = reqwest::Client::new();
        let mut tries = 0..TRIES;
        // a port that was free may be taken by the time chromedriver binds it
        let (driver, base) = loop {
            assert!(tries.next().is_some(), "chromedriver did not start");
            let port = free_port();
            let mut driver = Command::new(place.join("chromedriver-linux64/chromedriver"))
                .arg(format!("--port={port}"))
                .env("TMPDIR", scratch.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // its own group, so that what it started ends with it
                .process_group(0)
                .spawn()
                .unwrap();
            let base = format!("http://127.0.0.1:{port}");
            if Self::answers(&http, &base, &mut driver).await {
                break (driver, base);
            }
            let _ = driver.wait();
        };
        let mut page = Self {
            driver,
            session: String::new(),
            http,
            shots: std::env::var_os("SHOTS").map(PathBuf::from),
            ended: false,
            _scratch: scratch,
        };
        let binary = place.join("chrome-headless-shell-linux64/chrome-headless-shell");
        let started = page
            .send(
                reqwest::Method::POST,
                &format!("{base}/session"),
                &json!({"capabilities": {"alwaysMatch": {
                    "browserName": "chrome",
                    "goog:chromeOptions": {
                        "binary": binary,
                        // without the scroll bars hidden a narrow window loses 15px to one
                        "args": ["--window-size=1280,800", "--hide-scrollbars"],
                    },
                }}}),
            )
            .await;
        let id = started["sessionId"].as_str().unwrap();
        page.session = format!("{base}/session/{id}");
        for script in scripts {
            page.cdp(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": script}),
            )
            .await;
        }
        page
    }

    /// Waits until chromedriver answers. `false` when it ended instead.
    async fn answers(http: &reqwest::Client, base: &str, driver: &mut Child) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(answer) = http.get(format!("{base}/status")).send().await {
                return answer.status().is_success();
            }
            if driver.try_wait().unwrap().is_some() {
                return false;
            }
            assert!(Instant::now() < deadline, "chromedriver did not answer");
            tokio::time::sleep(AGAIN).await;
        }
    }

    /// Ends the session and chromedriver, and waits until they are gone.
    pub async fn close(mut self) {
        let _ = self
            .http
            .delete(&self.session)
            .timeout(Duration::from_secs(10))
            .send()
            .await;
        self.end();
    }

    /// Ends chromedriver and what it started, and waits until it is gone.
    fn end(&mut self) {
        let group = format!("-{}", self.driver.id());
        let _ = Command::new("kill")
            .args(["-TERM", "--", &group])
            .stderr(Stdio::null())
            .status();
        let _ = self.driver.wait();
        // a browser that outlives chromedriver for a moment is in the same group
        let deadline = Instant::now() + Duration::from_secs(5);
        while Command::new("kill")
            .args(["-0", "--", &group])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
            && Instant::now() < deadline
        {
            std::thread::sleep(AGAIN);
        }
        let _ = Command::new("kill")
            .args(["-KILL", "--", &group])
            .stderr(Stdio::null())
            .status();
        self.ended = true;
    }

    /// Sends a command of `WebDriver` and answers with its value. A command that fails fails
    /// the test, with what the browser said.
    async fn send(&self, method: reqwest::Method, url: &str, body: &Value) -> Value {
        let mut request = self.http.request(method, url);
        if !body.is_null() {
            request = request.json(body);
        }
        let answer = request
            .send()
            .await
            .unwrap_or_else(|error| panic!("{url}: {error}"));
        let status = answer.status();
        let said: Value = answer.json().await.unwrap_or(Value::Null);
        assert!(status.is_success(), "{url}: {status} {said}");
        said["value"].clone()
    }

    /// Sends a command of the Chrome `DevTools` Protocol to the page.
    async fn cdp(&self, command: &str, params: Value) -> Value {
        let url = format!("{}/goog/cdp/execute", self.session);
        self.send(
            reqwest::Method::POST,
            &url,
            &json!({"cmd": command, "params": params}),
        )
        .await
    }

    /// Opens `url`, and returns once the browser has loaded it.
    pub async fn open(&self, url: &str) {
        let at = format!("{}/url", self.session);
        self.send(reqwest::Method::POST, &at, &json!({"url": url}))
            .await;
    }

    /// Runs `script` as the body of a function on the page, which is given `args` as
    /// `arguments`, and answers with what it returns (a promise is waited for).
    pub async fn js(&self, script: &str, args: Value) -> Value {
        let url = format!("{}/execute/sync", self.session);
        let args = match args {
            Value::Array(_) => args,
            Value::Null => json!([]),
            one => json!([one]),
        };
        let asked = json!({"script": script, "args": args});
        let answer = self
            .http
            .post(&url)
            .json(&asked)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{url}: {error}"));
        let status = answer.status();
        let said: Value = answer.json().await.unwrap_or(Value::Null);
        assert!(
            status.is_success(),
            "the page could not run `{script}`: {}",
            said["value"]["message"]
                .as_str()
                .unwrap_or(&said.to_string())
        );
        said["value"].clone()
    }

    /// Runs `script` (as [`Page::js`] does) every 10ms until it returns what JavaScript takes
    /// for true, and answers with that. After 5 seconds the test fails, saying `what` was
    /// waited for and what came back last.
    pub async fn until(&self, what: &str, script: &str, args: Value) -> Value {
        self.until_within(what, script, args, PATIENCE).await
    }

    /// As [`Page::until`], for what may take `patience`: work of the desk's, such as joining
    /// videos with ffmpeg, that the machine it runs on can slow down.
    pub async fn until_within(
        &self,
        what: &str,
        script: &str,
        args: Value,
        patience: Duration,
    ) -> Value {
        self.waits(what, script, None, args, patience).await
    }

    /// As [`Page::until`], and when the wait runs out, says what `tell` (a script as
    /// `script` is) answers then: how the page stood, for a wait that fails seldom.
    pub async fn until_telling(&self, what: &str, script: &str, tell: &str, args: Value) -> Value {
        self.waits(what, script, Some(tell), args, PATIENCE).await
    }

    async fn waits(
        &self,
        what: &str,
        script: &str,
        tell: Option<&str>,
        args: Value,
        patience: Duration,
    ) -> Value {
        let deadline = Instant::now() + patience;
        loop {
            let value = self.js(script, args.clone()).await;
            if truthy(&value) {
                return value;
            }
            if Instant::now() >= deadline {
                let told = match tell {
                    Some(tell) => format!("; {}", self.js(tell, args.clone()).await),
                    None => String::new(),
                };
                panic!("{what}: not so after {patience:?} (last: {value}{told})");
            }
            tokio::time::sleep(AGAIN).await;
        }
    }

    /// Has the page shown in `theme` ("dark" or "light", as the system would prefer it) in a
    /// window `width` by `height`, and waits until the page has taken the size.
    pub async fn look(&self, theme: &str, width: u32, height: u32) {
        self.cdp(
            "Emulation.setEmulatedMedia",
            json!({"features": [{"name": "prefers-color-scheme", "value": theme}]}),
        )
        .await;
        self.cdp(
            "Emulation.setDeviceMetricsOverride",
            json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
        )
        .await;
        self.until(
            &format!("the window is {width} by {height} in the {theme}"),
            "const [width, height, theme] = arguments; \
             return innerWidth === width && innerHeight === height \
                 && matchMedia(`(prefers-color-scheme: ${theme})`).matches;",
            json!([width, height, theme]),
        )
        .await;
    }

    /// The mouse, as a person works it: `kind` is "pressed", "moved" or "released", at `x`,
    /// `y` of the window, with `button` ("left", "right", or "none" for a move with no button
    /// held down).
    pub async fn mouse(&self, kind: &str, x: f64, y: f64, button: &str) {
        let (kind, clicks) = match kind {
            "pressed" => ("mousePressed", 1),
            "moved" => ("mouseMoved", 0),
            "released" => ("mouseReleased", 1),
            other => panic!("the mouse is not {other}"),
        };
        // the buttons held down after the event
        let held = match (kind, button) {
            ("mouseReleased", _) | (_, "none") => 0,
            (_, "right") => 2,
            (_, "middle") => 4,
            _ => 1,
        };
        self.cdp(
            "Input.dispatchMouseEvent",
            json!({"type": kind, "x": x, "y": y, "button": button, "buttons": held, "clickCount": clicks}),
        )
        .await;
    }

    /// The wheel of the mouse turned at `x`, `y` of the window, by `dy` pixels down.
    pub async fn wheel(&self, x: f64, y: f64, dy: f64) {
        self.cdp(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": dy}),
        )
        .await;
    }

    /// A key pressed and let go, as a person presses it: `Escape`, `Tab`, `Home`, `End`,
    /// `ArrowLeft`, `ArrowUp`, `ArrowRight`, `ArrowDown`, `Shift`, a letter from `a` to `z`,
    /// or one of these after `Control+`, `Shift+` or both. The browser does what the key does
    /// there: it moves the focus or the caret, and undoes an edit.
    pub async fn key(&self, key: &str) {
        let mut modifiers = 0;
        let mut name = key;
        for (prefix, bit) in [("Control+", 2), ("Shift+", 8)] {
            if let Some(rest) = name.strip_prefix(prefix) {
                modifiers |= bit;
                name = rest;
            }
        }
        let (code, place) = match name {
            "Escape" => (27, name.to_owned()),
            "Delete" => (46, name.to_owned()),
            "?" => {
                modifiers |= 8;
                (191, "Slash".to_owned())
            }
            "Tab" => (9, name.to_owned()),
            "Home" => (36, name.to_owned()),
            "End" => (35, name.to_owned()),
            "ArrowLeft" => (37, name.to_owned()),
            "ArrowUp" => (38, name.to_owned()),
            "ArrowRight" => (39, name.to_owned()),
            "ArrowDown" => (40, name.to_owned()),
            "Shift" => (16, "ShiftLeft".to_owned()),
            letter if letter.len() == 1 && letter.as_bytes()[0].is_ascii_lowercase() => (
                u32::from(letter.as_bytes()[0].to_ascii_uppercase()),
                format!("Key{}", letter.to_ascii_uppercase()),
            ),
            other => panic!("the key {other} is not known here"),
        };
        for kind in ["rawKeyDown", "keyUp"] {
            self.cdp(
                "Input.dispatchKeyEvent",
                json!({"type": kind, "key": name, "code": place, "windowsVirtualKeyCode": code, "modifiers": modifiers}),
            )
            .await;
        }
    }

    /// The left button pressed twice at `x`, `y` of the window, as a double click.
    pub async fn double(&self, x: f64, y: f64) {
        self.mouse("moved", x, y, "none").await;
        for clicks in [1, 2] {
            for (kind, held) in [("mousePressed", 1), ("mouseReleased", 0)] {
                self.cdp(
                    "Input.dispatchMouseEvent",
                    json!({"type": kind, "x": x, "y": y, "button": "left", "buttons": held, "clickCount": clicks}),
                )
                .await;
            }
        }
    }

    /// Has the page take touches, as a phone's does (`true`), or not.
    pub async fn touches(&self, on: bool) {
        self.cdp(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled": on, "maxTouchPoints": 1}),
        )
        .await;
    }

    /// A finger: `kind` is "touchStart", "touchMove" or "touchEnd", at `x`, `y` of the
    /// window.
    pub async fn touch(&self, kind: &str, x: f64, y: f64) {
        let points = if kind == "touchEnd" {
            json!([])
        } else {
            json!([{"x": x, "y": y}])
        };
        self.cdp(
            "Input.dispatchTouchEvent",
            json!({"type": kind, "touchPoints": points}),
        )
        .await;
    }

    /// Has the browser fail every request whose URL matches one of `patterns` (`*` stands for
    /// anything), as a network that drops them does; none, when `patterns` is empty.
    pub async fn block(&self, patterns: &[&str]) {
        self.cdp("Network.enable", json!({})).await;
        // what the browser keeps of an answer would be read without a request
        self.cdp(
            "Network.setCacheDisabled",
            json!({"cacheDisabled": !patterns.is_empty()}),
        )
        .await;
        self.cdp("Network.setBlockedURLs", json!({"urls": patterns}))
            .await;
    }

    /// Saves a picture for a person to look at as `<name>.png` in the directory SHOTS names,
    /// when it names one: the whole page, or what the window shows.
    pub async fn shot(&self, name: &str, whole: bool) {
        let Some(shots) = &self.shots else {
            return;
        };
        let data = if whole {
            let size = self
                .js(
                    "const page = document.documentElement; \
                     return [page.scrollWidth, page.scrollHeight];",
                    Value::Null,
                )
                .await;
            let taken = self
                .cdp(
                    "Page.captureScreenshot",
                    json!({"format": "png", "captureBeyondViewport": true,
                        "clip": {"x": 0, "y": 0, "width": size[0], "height": size[1], "scale": 1}}),
                )
                .await;
            taken["data"].clone()
        } else {
            let url = format!("{}/screenshot", self.session);
            self.send(reqwest::Method::GET, &url, &Value::Null).await
        };
        let png = base64::engine::general_purpose::STANDARD
            .decode(data.as_str().unwrap())
            .unwrap();
        std::fs::create_dir_all(shots).unwrap();
        std::fs::write(Path::new(shots).join(format!("{name}.png")), png).unwrap();
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if !self.ended {
            self.end();
        }
    }
}
