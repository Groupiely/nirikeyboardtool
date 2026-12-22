#![forbid(unsafe_code)]

mod core;
mod env;
mod i18n;
mod ui;

use std::path::PathBuf;

use adw::prelude::*;
use adw::Application;
use clap::Parser;

use crate::core::discovery::{copy_dir_skipping_backup, create_backup, NiriPaths};
use crate::core::include_graph::stage_workspace;
use crate::core::organizer::{extract_keybinds, render_keybinds_kdl, write_wip_outputs};
use crate::core::{validate_config, CoreError};

#[derive(Debug, Parser)]
#[command(name = "nirikeyboardtool", version, about = "Failsafe Niri keybind organizer & editor")]
struct Cli {
    /// Organize keybinds into WIP-KB.kdl & KEYBIND-GUIDE.md in headless mode and validate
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

    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "gl");
    }

    let app = Application::builder()
        .application_id("dev.groupie.nirikeyboardtool")
        .build();
    app.connect_startup(|_| ui::load_css());
    app.connect_activate(ui::window::build_ui);
    app.run_with_args::<&str>(&[]);
}

fn run_headless(explicit_dir: Option<PathBuf>) -> Result<(), CoreError> {
    let paths = match explicit_dir {
        Some(dir) => NiriPaths::from_dir(dir)?,
        None => NiriPaths::discover()?,
    };
    let (backup, verified) = create_backup(&paths.config_dir)?;
    let staged = stage_workspace(&paths.config_dir)?;
    let entries = extract_keybinds(&staged.files)?;
    validate_config(&staged.niri_copy_kdl)?;
    let wip_staged = staged.staging_dir.join("WIP-KB.kdl");
    std::fs::write(&wip_staged, render_keybinds_kdl(&entries))?;
    validate_config(&wip_staged)?;
    write_wip_outputs(&paths.config_dir, &entries)?;
    println!(
        "Backup verified ({verified} files): {} | Extracted {} binds -> WIP-KB.kdl & KEYBIND-GUIDE.md",
        backup.display(),
        entries.len()
    );
    Ok(())
}

pub fn uninstall_tool_files(restore_latest_backup: bool) -> Result<Vec<String>, CoreError> {
    let home = dirs::home_dir().ok_or(CoreError::ConfigDirNotFound)?;
    let mut removed = Vec::new();

    for rel in [
        ".local/bin/nirikeyboardtool",
        ".local/share/applications/nirikeyboardtool.desktop",
        ".local/share/man/man1/nirikeyboardtool.1",
    ] {
        let p = home.join(rel);
        if p.exists() && std::fs::remove_file(&p).is_ok() {
            removed.push(p.display().to_string());
        }
    }
    for rel in [".local/share/nirikeyboardtool", ".config/nirikeyboardtool"] {
        let d = home.join(rel);
        if d.exists() && std::fs::remove_dir_all(&d).is_ok() {
            removed.push(d.display().to_string());
        }
    }

    if restore_latest_backup {
        if let Ok(paths) = NiriPaths::discover() {
            if let Ok(entries) = std::fs::read_dir(paths.config_dir.join("niri-backup")) {
                let mut stamps: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                stamps.sort();
                if let Some(latest) = stamps.last() {
                    copy_dir_skipping_backup(latest, &paths.config_dir)?;
                    let _ = std::fs::remove_file(paths.config_dir.join("WIP-KB.kdl"));
                    let _ = std::fs::remove_file(paths.config_dir.join("KEYBIND-GUIDE.md"));
                    removed.push(format!("Restored Niri config from {}", latest.display()));
                }
            }
        }
    }
    Ok(removed)
}

fn run_cli_uninstall() {
    use std::io::{self, Write};
    print!("Restore your Niri config from the latest niri-backup/ before uninstalling? [y/N] ");
    let _ = io::stdout().flush();
    let mut ans = String::new();
    let _ = io::stdin().read_line(&mut ans);
    let restore = matches!(ans.trim().to_lowercase().as_str(), "y" | "yes");

    match uninstall_tool_files(restore) {
        Ok(removed) if removed.is_empty() => println!("No user-local nirikeyboardtool files found."),
        Ok(removed) => {
            for item in removed {
                println!("Removed/Updated: {item}");
            }
        }
        Err(e) => {
            eprintln!("uninstall error: {e}");
            std::process::exit(1);
        }
    }
    println!(
        "\nReminder: Your Niri config lives in ~/.config/niri/ (backups in ~/.config/niri/niri-backup/).\n\
         Strongly consider backing them up with chezmoi, Pika Backup, or Déjà Dup."
    );
}
