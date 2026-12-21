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
}

fn main() {
    let cli = Cli::parse();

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
