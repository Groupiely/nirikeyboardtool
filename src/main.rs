#![forbid(unsafe_code)]

mod core;
mod env;
mod i18n;
mod ui;

use std::path::PathBuf;

use adw::prelude::*;
use adw::Application;
use clap::Parser;

use crate::core::discovery::{create_backup, NiriPaths};
use crate::core::include_graph::stage_workspace;
use crate::core::organizer::{extract_keybinds, write_wip_outputs};
use crate::core::validator::validate_config;

#[derive(Debug, Parser)]
#[command(name = "nirikeyboardtool", version, about = "Failsafe Niri keybind organizer & editor")]
struct Cli {
    /// Organize keybinds into WIP-KB.kdl & COMMENT-RESULT.MD in headless mode and validate
    #[arg(long)]
    organize_only: bool,

    /// Optional explicit path to a niri config directory
    #[arg(long)]
    config_dir: Option<PathBuf>,

    /// Uninstall user-local nirikeyboardtool files (never touches other tools)
    #[arg(long)]
    uninstall: bool,
}

fn main() {
    let cli = Cli::parse();

    if cli.uninstall {
        run_cli_uninstall();
        return;
    }

    if cli.organize_only {
        if let Err(e) = run_headless(cli.config_dir) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }

    // Default to GTK's GL renderer if unset to avoid Vulkan swapchain
    // VK_ERROR_OUT_OF_DATE_KHR warnings during Niri tiling resize.
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "gl");
    }

    let app = Application::builder()
        .application_id("dev.groupie.nirikeyboardtool")
        .build();

    app.connect_startup(|_| {
        ui::load_css();
    });
    app.connect_activate(|app| {
        ui::window::build_ui(app);
    });

    app.run_with_args::<&str>(&[]);
}

fn run_headless(explicit_dir: Option<PathBuf>) -> Result<(), crate::core::CoreError> {
    let paths = match explicit_dir {
        Some(dir) => NiriPaths::from_dir(dir)?,
        None => NiriPaths::discover()?,
    };
    let (backup, verified_files) = create_backup(&paths.config_dir)?;
    let staged = stage_workspace(&paths.config_dir)?;
    let entries = extract_keybinds(&staged.files)?;
    validate_config(&staged.niri_copy_kdl)?;
    let wip_staged = staged.staging_dir.join("WIP-KB.kdl");
    std::fs::write(&wip_staged, crate::core::organizer::render_keybinds_kdl(&entries))?;
    validate_config(&wip_staged)?;
    write_wip_outputs(&paths.config_dir, &entries)?;
    println!(
        "Backup verified ({verified_files} files): {} | Extracted {} binds -> WIP-KB.kdl & KEYBIND-GUIDE.md",
        backup.display(),
        entries.len()
    );
    Ok(())
}

pub fn uninstall_tool_files(restore_latest_backup: bool) -> Vec<String> {
    let mut removed = Vec::new();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));

    let file_targets = [
        home.join(".local/bin/nirikeyboardtool"),
        home.join(".local/share/applications/nirikeyboardtool.desktop"),
        home.join(".local/share/man/man1/nirikeyboardtool.1"),
    ];
    for p in file_targets {
        if p.exists() && std::fs::remove_file(&p).is_ok() {
            removed.push(p.display().to_string());
        }
    }

    let dir_targets = [
        home.join(".local/share/nirikeyboardtool"),
        home.join(".config/nirikeyboardtool"),
    ];
    for d in dir_targets {
        if d.exists() && std::fs::remove_dir_all(&d).is_ok() {
            removed.push(d.display().to_string());
        }
    }

    if restore_latest_backup {
        if let Ok(paths) = NiriPaths::discover() {
            let backup_root = paths.config_dir.join("niri-backup");
            if let Ok(entries) = std::fs::read_dir(&backup_root) {
                let mut stamps: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                stamps.sort();
                if let Some(latest) = stamps.last() {
                    let _ = crate::core::discovery::copy_dir_skipping_backup(latest, &paths.config_dir);
                    let _ = std::fs::remove_file(paths.config_dir.join("WIP-KB.kdl"));
                    let _ = std::fs::remove_file(paths.config_dir.join("KEYBIND-GUIDE.md"));
                    removed.push(format!("Restored Niri config from {}", latest.display()));
                }
            }
        }
    }

    removed
}

fn run_cli_uninstall() {
    use std::io::{self, Write};
    print!("Restore your Niri config from the latest niri-backup/ before uninstalling? [y/N] ");
    let _ = io::stdout().flush();
    let mut ans = String::new();
    let _ = io::stdin().read_line(&mut ans);
    let restore = matches!(ans.trim().to_lowercase().as_str(), "y" | "yes");

    let removed = uninstall_tool_files(restore);
    if removed.is_empty() {
        println!("No user-local nirikeyboardtool files found to remove.");
    } else {
        for item in removed {
            println!("Removed/Updated: {item}");
        }
    }
    println!(
        "\nReminder: Your Niri config lives in ~/.config/niri/ (backups in ~/.config/niri/niri-backup/).\n\
         Strongly consider backing them up with chezmoi, Pika Backup, or Déjà Dup."
    );
}
