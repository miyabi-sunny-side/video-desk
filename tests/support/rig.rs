//! The real binary of the desk, against stand-ins for the services it talks to (`fakes.py`), each rig
//! in a directory of its own, on ports nothing else held.
use std::{
    ffi::OsString,
    io::Cursor,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub const SUPPORT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support");

/// How many times as often the desk and the stand-ins look again at what they wait for: 10,
/// unless `DESK_TEMPO` names another (1 runs them as the desk runs at home).
pub fn tempo() -> u32 {
    std::env::var("DESK_TEMPO")
        .ok()
        .and_then(|tempo| tempo.parse().ok())
        .unwrap_or(10)
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A PNG of one colour, `width` by `height`.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::from_pixel(width, height, image::Rgb([30, 120, 200]))
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

/// A photo 40 by 20 in its file, its left half red, that says in its EXIF data it is to be
/// turned by a quarter, clockwise: it is seen 20 wide and 40 high, red at the top.
pub fn photo_on_its_side() -> Vec<u8> {
    let picture = image::RgbImage::from_fn(40, 20, |x, _| {
        image::Rgb(if x < 20 { [255, 0, 0] } else { [0, 0, 255] })
    });
    let mut plain = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut plain), image::ImageFormat::Jpeg)
        .unwrap();
    // an APP1 segment with one tag, Orientation (6), right after the start of the image
    let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend([6, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = plain[..2].to_vec();
    out.extend([0xff, 0xe1]);
    out.extend(u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
    out.extend(exif);
    out.extend(&plain[2..]);
    out
}

/// How often a process that ended at once is started again, on other ports.
pub const TRIES: usize = 5;
/// How systemd stops a service.
pub const TERM: &str = "TERM";

/// Waits until the stand-ins say that their ports are theirs. `false` when the process ended
/// instead: a port it wanted was taken. That a port answers is no sign, for another test may
/// have got the same one.
fn stood_in(fakes: &mut Child) -> bool {
    use std::io::BufRead;
    let mut said = String::new();
    let out = fakes.stdout.take().unwrap();
    std::io::BufReader::new(out).read_line(&mut said).unwrap();
    said.trim() == "ready"
}

pub struct Rig {
    dir: tempfile::TempDir,
    fakes: Child,
    server: Option<Child>,
    pub port: u16,
    /// The ports of the stand-ins for ComfyUI, the LLM, the voice studio (`irodori-server`), and
    /// the still desk (`image-desk`).
    pub comfy: u16,
    pub llm: u16,
    pub voice: u16,
    pub image_desk: u16,
    /// The `PATH` the desk is started with, when it is not the one of the tests.
    pub tools: Option<OsString>,
    /// More environment variables the desk is started with, as one instance of several is.
    pub env: Vec<(String, String)>,
    pub http: reqwest::Client,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop_server();
        let _ = self.fakes.kill();
        let _ = self.fakes.wait();
    }
}

impl Rig {
    /// Starts the stand-ins in a new directory. The desk is started with [`Rig::start`].
    pub fn stand_ins() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // a port that was free may be taken by the time it is bound: then others are tried
        let mut tries = 0..TRIES;
        let (ports, fakes) = loop {
            assert!(tries.next().is_some(), "the stand-ins did not start");
            let ports: Vec<u16> = (0..4).map(|_| free_port()).collect();
            let mut fakes = Command::new("python3")
                .arg(format!("{SUPPORT}/fakes.py"))
                .arg(dir.path())
                .args(ports.iter().map(u16::to_string))
                .env("DESK_TEMPO", tempo().to_string())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            if stood_in(&mut fakes) {
                break (ports, fakes);
            }
            let _ = fakes.wait();
        };
        Self {
            dir,
            fakes,
            server: None,
            port: free_port(),
            comfy: ports[0],
            llm: ports[1],
            voice: ports[2],
            image_desk: ports[3],
            tools: None,
            env: Vec::new(),
            http: reqwest::Client::new(),
        }
    }

    /// Writes the desk's settings and starts it.
    pub async fn start(&mut self, settings: &str) {
        std::fs::write(self.path("desk.yaml"), settings).unwrap();
        self.start_server().await;
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn set(&self, flag: &str, content: &str) {
        std::fs::write(self.path(flag), content).unwrap();
    }

    pub fn clear(&self, flag: &str) {
        std::fs::remove_file(self.path(flag)).unwrap();
    }

    /// How often the desk has said in its log that it listens.
    fn listened(&self) -> usize {
        std::fs::read_to_string(self.path("server.log"))
            .unwrap_or_default()
            .matches("server listening")
            .count()
    }

    pub async fn start_server(&mut self) {
        for _ in 0..TRIES {
            let mut command = Command::new(env!("CARGO_BIN_EXE_video-desk"));
            command
                .arg(self.path("desk.yaml"))
                .arg("--state")
                .arg(self.path("state"))
                .env("PORT", self.port.to_string())
                .env("LOG_LEVEL", "info")
                .env("DESK_TEMPO", tempo().to_string());
            if let Some(tools) = &self.tools {
                command.env("PATH", tools);
            }
            command.envs(self.env.iter().map(|(key, value)| (key, value)));
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.path("server.log"))
                .unwrap();
            let before = self.listened();
            let mut server = command.stdout(log).spawn().unwrap();
            // the desk says so once the port is its own; that the port answers is no sign,
            // for another test may have got the same one
            let deadline = Instant::now() + Duration::from_secs(20);
            let ended = loop {
                if self.listened() > before {
                    break false;
                }
                if server.try_wait().unwrap().is_some() {
                    break true;
                }
                assert!(Instant::now() < deadline, "the server did not come up");
                tokio::time::sleep(Duration::from_millis(20)).await;
            };
            if !ended {
                self.server = Some(server);
                return;
            }
            self.port = free_port();
        }
        panic!("the server did not start");
    }

    pub fn stop_server(&mut self) {
        self.kill_server(TERM);
    }

    /// Ends the server with `signal`, as `kill` names it, and waits until it is gone. The
    /// connections the client keeps open to it go too: one the client has not yet seen closed
    /// would carry the next request, to the port a new server listens on, and fail it.
    pub fn kill_server(&mut self, signal: &str) {
        if let Some(mut server) = self.server.take() {
            let _ = Command::new("kill")
                .arg(format!("-{signal}"))
                .arg(server.id().to_string())
                .status();
            let _ = server.wait();
            self.http = reqwest::Client::new();
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}
