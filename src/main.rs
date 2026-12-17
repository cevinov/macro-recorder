mod config;
mod engine;
mod model;
mod platform;
mod ui;

use crate::config::{AppConfig, LoopMode};
use crate::engine::controller::MacroController;
use crate::engine::player::{run_playback, PlaybackControl, PlaybackOutcome};
use crate::engine::PlaybackOptions;
use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MacroFile};
use crate::platform::create_platform_backend;
use crate::ui::MacroRecorderApp;
use clap::{Parser, Subcommand};
use eframe::egui;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "macro-recorder",
    version,
    about = "Cross-platform minimal mouse and keyboard macro recorder"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Play a saved macro JSON file headlessly (Esc or Ctrl+C aborts safely)
    Play {
        /// Path to the saved macro JSON file
        file: PathBuf,
        /// Playback speed multiplier (e.g. 0.5, 1.0, 2.0)
        #[arg(long, default_value_t = 1.0)]
        speed: f64,
        /// Number of loops (positive integer or "inf")
        #[arg(long, default_value = "1")]
        loops: String,
        /// Delay in milliseconds between loops
        #[arg(long, default_value_t = 0)]
        loop_delay_ms: u64,
        /// Optional countdown in seconds before playback starts
        #[arg(long, default_value_t = 0)]
        countdown: u64,
    },
    /// Inspect metadata and summary of a saved macro JSON file
    Info {
        /// Path to the saved macro JSON file
        file: PathBuf,
    },
    /// Check OS backend and input capture/playback permissions
    CheckPermissions,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        None => run_gui(),
        Some(Commands::Play {
            file,
            speed,
            loops,
            loop_delay_ms,
            countdown,
        }) => run_cli_play(file, speed, &loops, loop_delay_ms, countdown),
        Some(Commands::Info { file }) => run_cli_info(file),
        Some(Commands::CheckPermissions) => run_cli_check_permissions(),
    }
}

fn run_gui() -> ExitCode {
    let config = AppConfig::load();
    let backend = create_platform_backend();
    let controller = MacroController::new(backend, &config);

    let initial_height = if config.show_event_list { 520.0 } else { 220.0 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Macro Recorder")
            .with_inner_size([540.0, initial_height])
            .with_min_inner_size([500.0, 200.0]),
        ..Default::default()
    };

    let res = eframe::run_native(
        "Macro Recorder",
        options,
        Box::new(move |cc| Ok(Box::new(MacroRecorderApp::new(cc, controller, config)))),
    );

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("GUI error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_play(
    file: PathBuf,
    speed: f64,
    loops_str: &str,
    loop_delay_ms: u64,
    countdown: u64,
) -> ExitCode {
    let loop_mode =
        if loops_str.eq_ignore_ascii_case("inf") || loops_str.eq_ignore_ascii_case("infinite") {
            LoopMode::Infinite
        } else {
            match loops_str.parse::<u32>() {
                Ok(n) if n >= 1 => LoopMode::Count(n),
                _ => {
                    eprintln!(
                        "Invalid --loops value '{loops_str}': expected a positive integer or 'inf'"
                    );
                    return ExitCode::FAILURE;
                }
            }
        };

    let macro_file = match MacroFile::load_from_path(&file) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("Failed to load {}: {err}", file.display());
            return ExitCode::FAILURE;
        }
    };

    let backend = create_platform_backend();
    let mut player = match backend.create_player() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Cannot start playback on {}: {err}", backend.name());
            return ExitCode::FAILURE;
        }
    };

    let control = Arc::new(PlaybackControl::new(macro_file.events.len(), loop_mode));

    // Ctrl+C emergency abort handler
    let ctrl_for_sig = Arc::clone(&control);
    let _ = ctrlc::set_handler(move || {
        ctrl_for_sig.stop();
    });

    // Global Esc emergency abort listener (best-effort if capture permission granted)
    let ctrl_for_esc = Arc::clone(&control);
    let listener = backend
        .start_listener(Box::new(move |raw| {
            if matches!(
                raw.kind,
                EventKind::KeyDown {
                    key: KeyCode::Escape
                }
            ) {
                ctrl_for_esc.stop();
            }
        }))
        .ok();

    if countdown > 0 {
        for rem in (1..=countdown).rev() {
            println!("Starting playback in {rem}s... (Esc or Ctrl+C to abort)");
            if !control.wait_interruptible(Duration::from_secs(1)) {
                println!("Aborted.");
                if let Some(h) = listener {
                    h.stop();
                }
                return ExitCode::SUCCESS;
            }
        }
    }

    println!(
        "Playing {} ({} events, speed={speed:.2}x, loops={loops_str}) — press Esc or Ctrl+C to stop.",
        file.display(),
        macro_file.events.len()
    );

    let opts = PlaybackOptions {
        speed,
        loop_mode,
        loop_delay_ms,
    };
    let result = run_playback(&macro_file, opts, player.as_mut(), &control, || {});

    if let Some(h) = listener {
        h.stop();
    }

    match result {
        Ok(PlaybackOutcome::Completed) => {
            println!("Playback completed.");
            ExitCode::SUCCESS
        }
        Ok(PlaybackOutcome::Stopped) => {
            println!("Playback aborted safely (all held keys/buttons released).");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Playback error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli_info(file: PathBuf) -> ExitCode {
    match MacroFile::load_from_path(&file) {
        Ok(m) => {
            println!("File:       {}", file.display());
            println!("Version:    {}", m.version);
            println!("Created:    {}", m.metadata.created_at);
            println!("Source OS:  {}", m.metadata.source_os);
            println!(
                "Screen:     {}x{} at ({}, {})",
                m.metadata.screen_bounds.width,
                m.metadata.screen_bounds.height,
                m.metadata.screen_bounds.x,
                m.metadata.screen_bounds.y
            );
            println!("Events:     {}", m.events.len());
            println!(
                "Duration:   {:.2}s ({} ms)",
                m.total_duration_ms() as f64 / 1000.0,
                m.total_duration_ms()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Failed to read {}: {err}", file.display());
            ExitCode::FAILURE
        }
    }
}

fn run_cli_check_permissions() -> ExitCode {
    let backend = create_platform_backend();
    let status = backend.check_permissions();
    println!("Backend:  {}", status.backend_name);
    println!(
        "Capture:  {}",
        if status.can_record {
            "OK"
        } else {
            "MISSING PERMISSION"
        }
    );
    println!(
        "Playback: {}",
        if status.can_play {
            "OK"
        } else {
            "MISSING PERMISSION"
        }
    );
    if !status.guidance.is_empty() {
        println!("\nGuidance:");
        for hint in &status.guidance {
            println!("  - {}: {}", hint.title, hint.detail);
            if let Some(cmd) = &hint.command {
                println!("    Command: {cmd}");
            }
        }
    }
    if status.all_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
