//! Command line of the server binary.
use std::path::PathBuf;

pub const USAGE: &str = "usage: video-desk <DESK.yaml> [--state DIR]
       video-desk --check <DESK.yaml>
       video-desk --fill-loras <DESK.yaml> [--loras FILE.yaml] [--loras-dir DIR] [--force] [--dry-run]

  <DESK.yaml>     where ComfyUI, the LLM and the models are (see the README)
  --state DIR     where the jobs, their pictures and the labels are kept (default:
                  $XDG_STATE_HOME/video-desk, or ~/.local/state/video-desk)
  --check         read the file, report mistakes and exit
  --fill-loras    fill missing video LoRA descriptions via Hugging Face / Civitai /
                  safetensors metadata and the configured local LLM
  --loras FILE    update a standalone video LoRA list YAML (e.g. DESK_VIDEO_LORAS_FILE)
  --loras-dir DIR ComfyUI models/loras directory (default: sibling loras/ of refmods_dir)
  --force         regenerate descriptions even when already set
  --dry-run       print planned updates without writing the YAML file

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
    FillLoras {
        config: PathBuf,
        loras: Option<PathBuf>,
        loras_dir: Option<PathBuf>,
        force: bool,
        dry_run: bool,
    },
    Version,
    Help,
}

pub fn parse(args: &[String]) -> Result<Cli, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.first() == Some(&"--fill-loras") {
        return parse_fill_loras(&args[1..]);
    }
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

fn parse_fill_loras(args: &[&str]) -> Result<Cli, String> {
    let mut config: Option<PathBuf> = None;
    let mut loras: Option<PathBuf> = None;
    let mut loras_dir: Option<PathBuf> = None;
    let mut force = false;
    let mut dry_run = false;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--loras" => {
                let value = args
                    .get(i + 1)
                    .filter(|v| !v.starts_with('-'))
                    .ok_or_else(|| "missing value after --loras".to_owned())?;
                if loras.is_some() {
                    return Err("duplicate --loras".into());
                }
                loras = Some(PathBuf::from(value));
                i += 2;
            }
            "--loras-dir" => {
                let value = args
                    .get(i + 1)
                    .filter(|v| !v.starts_with('-'))
                    .ok_or_else(|| "missing value after --loras-dir".to_owned())?;
                if loras_dir.is_some() {
                    return Err("duplicate --loras-dir".into());
                }
                loras_dir = Some(PathBuf::from(value));
                i += 2;
            }
            "--force" => {
                force = true;
                i += 1;
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unexpected option for --fill-loras: {flag}"));
            }
            value => {
                if config.is_some() {
                    return Err(format!("unexpected extra argument: {value}"));
                }
                config = Some(PathBuf::from(value));
                i += 1;
            }
        }
    }
    let config = config.ok_or_else(|| "missing DESK.yaml after --fill-loras".to_owned())?;
    Ok(Cli::FillLoras {
        config,
        loras,
        loras_dir,
        force,
        dry_run,
    })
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
    fn fill_loras_parses_config_and_optional_flags() {
        assert_eq!(
            parse(&args(&["--fill-loras", "d.yaml"])),
            Ok(Cli::FillLoras {
                config: "d.yaml".into(),
                loras: None,
                loras_dir: None,
                force: false,
                dry_run: false,
            })
        );
        assert_eq!(
            parse(&args(&[
                "--fill-loras",
                "d.yaml",
                "--loras",
                "extra.yaml",
                "--loras-dir",
                "/models/loras",
                "--force",
                "--dry-run",
            ])),
            Ok(Cli::FillLoras {
                config: "d.yaml".into(),
                loras: Some("extra.yaml".into()),
                loras_dir: Some("/models/loras".into()),
                force: true,
                dry_run: true,
            })
        );
        for bad in [
            &["--fill-loras"][..],
            &["--fill-loras", "d.yaml", "--loras"][..],
            &["--fill-loras", "d.yaml", "--loras-dir"][..],
            &["--fill-loras", "d.yaml", "--bogus"][..],
            &["--fill-loras", "a.yaml", "b.yaml"][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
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
