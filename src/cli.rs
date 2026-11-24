//! Command line of the server binary.
use std::path::PathBuf;

pub const USAGE: &str = "usage: video-desk <DESK.yaml> [--state DIR]
       video-desk --check <DESK.yaml>

  <DESK.yaml>     where ComfyUI, the LLM and the models are (see the README)
  --state DIR     where the jobs, their pictures and the labels are kept (default:
                  $XDG_STATE_HOME/video-desk, or ~/.local/state/video-desk)
  --check         read the file, report mistakes and exit

Environment:
  PORT       HTTP port (default 5018)
  LOG_LEVEL  off, error, warn, info, debug or trace (default info)";

#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    Serve {
        config: PathBuf,
        state: Option<PathBuf>,
    },
    Check(PathBuf),
    Version,
    Help,
}

pub fn parse(args: &[String]) -> Result<Cli, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version" | "-V"] => Ok(Cli::Version),
        ["--help" | "-h"] => Ok(Cli::Help),
        ["--check", config] if !config.starts_with('-') => Ok(Cli::Check(PathBuf::from(config))),
        [config] if !config.starts_with('-') => Ok(Cli::Serve {
            config: PathBuf::from(config),
            state: None,
        }),
        [config, "--state", dir] | ["--state", dir, config]
            if !config.starts_with('-') && !dir.starts_with('-') =>
        {
            Ok(Cli::Serve {
                config: PathBuf::from(config),
                state: Some(PathBuf::from(dir)),
            })
        }
        [] => Err("missing DESK.yaml".into()),
        _ => Err(format!("unexpected arguments: {}", args.join(" "))),
    }
}

/// Where the jobs are kept when `--state` is not given.
#[must_use]
pub fn default_state(xdg_state_home: Option<&str>, home: Option<&str>) -> PathBuf {
    match (xdg_state_home.filter(|v| !v.is_empty()), home) {
        (Some(state), _) => PathBuf::from(state).join("video-desk"),
        (None, Some(home)) => PathBuf::from(home).join(".local/state/video-desk"),
        (None, None) => PathBuf::from("video-desk-state"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_settings_file_is_served_with_an_optional_state_directory() {
        assert_eq!(
            parse(&args(&["d.yaml"])),
            Ok(Cli::Serve {
                config: "d.yaml".into(),
                state: None
            })
        );
        for order in [["d.yaml", "--state", "/s"], ["--state", "/s", "d.yaml"]] {
            assert_eq!(
                parse(&args(&order)),
                Ok(Cli::Serve {
                    config: "d.yaml".into(),
                    state: Some("/s".into())
                })
            );
        }
    }

    #[test]
    fn check_version_and_help_are_their_own_commands() {
        assert_eq!(
            parse(&args(&["--check", "d.yaml"])),
            Ok(Cli::Check("d.yaml".into()))
        );
        assert_eq!(parse(&args(&["--version"])), Ok(Cli::Version));
        assert_eq!(parse(&args(&["-h"])), Ok(Cli::Help));
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in [
            &[][..],
            &["--state", "/s"],
            &["a", "b"],
            &["--check"],
            &["d.yaml", "--state"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_state_directory_follows_xdg() {
        assert_eq!(
            default_state(Some("/x"), Some("/h")),
            PathBuf::from("/x/video-desk")
        );
        assert_eq!(
            default_state(None, Some("/h")),
            PathBuf::from("/h/.local/state/video-desk")
        );
        assert_eq!(
            default_state(Some(""), Some("/h")),
            PathBuf::from("/h/.local/state/video-desk")
        );
    }
}
