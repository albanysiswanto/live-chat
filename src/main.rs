//! `live-chat` — a TikTok LIVE reader for Linux.
//!
//! Wires the configuration, the TikTok adapter and the egui front-end together.

#![forbid(unsafe_code)]

use std::sync::Arc;

use live_chat_core::ChatSource;
use live_chat_tiktok::TikTokSource;
use live_chat_ui::{DemoSource, LiveChatApp, SourceFactory};
use tracing_subscriber::EnvFilter;

/// Text printed by `--help`.
const USAGE: &str = "\
live-chat \u{2014} a TikTok LIVE reader for Linux

USAGE:
    live-chat [OPTIONS]

OPTIONS:
    -h, --help       Print this help and exit
    -V, --version    Print the version and exit
        --demo       Replay a scripted stream instead of connecting to TikTok

ENVIRONMENT:
    LIVE_CHAT_LOG    tracing filter, e.g. `debug` or `live_chat_tiktok=trace`
    XDG_CONFIG_HOME  overrides the config directory
";

/// What the command line asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cli {
    /// Open the window.
    Run {
        /// Use the scripted demo source instead of TikTok.
        demo: bool,
    },
    /// Print [`USAGE`] and exit.
    Help,
    /// Print the version and exit.
    Version,
}

/// Parse the arguments after the program name.
///
/// Unknown flags are ignored so a desktop launcher that passes something odd
/// still opens the window.
fn parse_args(args: impl IntoIterator<Item = String>) -> Cli {
    let mut demo = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Cli::Help,
            "-V" | "--version" => return Cli::Version,
            "--demo" => demo = true,
            _ => {}
        }
    }
    Cli::Run { demo }
}

fn main() -> eframe::Result<()> {
    let cli = parse_args(std::env::args().skip(1));
    match cli {
        Cli::Help => {
            print!("{USAGE}");
            return Ok(());
        }
        Cli::Version => {
            println!("live-chat {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Cli::Run { .. } => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("LIVE_CHAT_LOG").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = live_chat_config::load_or_default();
    match live_chat_config::default_path() {
        Ok(path) => tracing::info!(path = %path.display(), "using config"),
        Err(err) => tracing::warn!(error = %err, "no config directory"),
    }

    let Cli::Run { demo } = cli else {
        unreachable!("help and version returned above");
    };
    let factory: SourceFactory = if demo {
        tracing::info!("running with the scripted demo source");
        Arc::new(|| Box::new(DemoSource) as Box<dyn ChatSource>)
    } else {
        Arc::new(|| Box::new(TikTokSource::with_defaults()) as Box<dyn ChatSource>)
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([config.window.width, config.window.height])
            // No minimum size: the layout degrades gracefully all the way down
            // to the smallest window the window manager allows.
            .with_title("Live Chat Reader")
            // Start at the right level so an overlay session does not flash
            // behind other windows for one frame.
            .with_window_level(if config.window.overlay {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            })
            .with_transparent(true),
        // The reader draws flat 2D content: no depth, stencil or MSAA buffers
        // are needed, and skipping them keeps the GPU footprint minimal.
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "live-chat",
        options,
        Box::new(move |cc| {
            let app = LiveChatApp::new(cc, config, factory)?;
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        parse_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn no_arguments_opens_the_window() {
        assert_eq!(parse(&[]), Cli::Run { demo: false });
    }

    #[test]
    fn demo_flag_is_recognised() {
        assert_eq!(parse(&["--demo"]), Cli::Run { demo: true });
    }

    #[test]
    fn help_and_version_win_over_demo() {
        assert_eq!(parse(&["--demo", "--help"]), Cli::Help);
        assert_eq!(parse(&["-h"]), Cli::Help);
        assert_eq!(parse(&["--demo", "-V"]), Cli::Version);
        assert_eq!(parse(&["--version"]), Cli::Version);
    }

    #[test]
    fn unknown_flags_are_ignored() {
        assert_eq!(parse(&["--nonsense", "--demo"]), Cli::Run { demo: true });
    }
}
