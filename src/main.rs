mod logging;
mod port;

use std::{error::Error, future::IntoFuture, net::SocketAddr, time::Duration};
use tokio::net::TcpListener;
use tracing::info;
use video_desk::{cli, config, desk::Desk, lora_fill, pace};

/// How long requests in flight get to finish after a stop signal.
const STOP_GRACE: Duration = Duration::from_secs(2);

fn read(path: &std::path::Path) -> Result<config::Config, String> {
    let yaml = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut cfg = config::parse(&yaml).map_err(|e| format!("{}: {e}", path.display()))?;
    config::apply_env(&mut cfg, |key| std::env::var(key).ok())?;
    Ok(cfg)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (config, state) = match cli::parse(&args) {
        Ok(cli::Cli::Serve { config, state }) => (config, state),
        Ok(cli::Cli::Check(path)) => match read(&path) {
            Ok(_) => {
                println!("{}: ok", path.display());
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Ok(cli::Cli::FillLoras {
            config,
            loras,
            loras_dir,
            force,
            dry_run,
        }) => {
            let options = lora_fill::Options {
                config_path: config,
                loras_path: loras,
                loras_dir,
                force,
                dry_run,
            };
            run_fill_loras(&options).await;
            return Ok(());
        }
        Ok(cli::Cli::Version) => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Ok(cli::Cli::Help) => {
            println!("{}", cli::USAGE);
            return Ok(());
        }
        Err(e) => {
            eprintln!("{e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    logging::init();
    pace::set(pace::parse(std::env::var("DESK_TEMPO").ok().as_deref())?);
    let port = port::from_env()?;
    let state = state.unwrap_or_else(|| {
        cli::default_state(
            std::env::var("XDG_STATE_HOME").ok().as_deref(),
            std::env::var("HOME").ok().as_deref(),
        )
    });
    let desk = Desk::open(read(&config)?, &state)?;
    info!(jobs = desk.count(), state = %state.display(), "the desk is open");
    tokio::spawn(desk.clone().run());

    let bind_addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = TcpListener::bind(bind_addr).await?;
    info!(%bind_addr, "server listening");

    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, video_desk::app(desk))
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result?,
        () = shutdown_signal() => {
            let _ = stop.send(());
            // A page that is playing a video keeps its connection open.
            if tokio::time::timeout(STOP_GRACE, &mut server).await.is_err() {
                info!("closing the connections that stayed open");
            }
        }
    }

    info!("server stopped");
    Ok(())
}

async fn run_fill_loras(options: &lora_fill::Options) {
    match lora_fill::fill_loras(options).await {
        Ok(report) => {
            let mut had_failure = false;
            for item in &report.items {
                match &item.status {
                    lora_fill::ItemStatus::Skipped => println!("skip   {}", item.name),
                    lora_fill::ItemStatus::Updated {
                        description,
                        source,
                        origin,
                    } => {
                        let src_note = source
                            .as_deref()
                            .map(|s| format!(" [{s}]"))
                            .unwrap_or_default();
                        println!(
                            "update {} ({}{src_note}): {description}",
                            item.name,
                            origin.label()
                        );
                    }
                    lora_fill::ItemStatus::NoMetadata => {
                        println!("miss   {} (no metadata found)", item.name);
                    }
                    lora_fill::ItemStatus::Failed(err) => {
                        had_failure = true;
                        eprintln!("error  {}: {err}", item.name);
                    }
                }
            }
            if report.wrote {
                println!("wrote {}", report.target_path.display());
            } else if options.dry_run {
                println!("dry-run: {} not modified", report.target_path.display());
            }
            if had_failure {
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl-C handler");
    };
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    info!("shutdown signal received");
}
