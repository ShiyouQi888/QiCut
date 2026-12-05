//! QiCut project initializer. Creates a portable QiCut.project.json manifest.

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use clap::Parser;
use qicut_core::{QICUT_MANIFEST_NAME, QiCutProjectStore};
use qicut_project::QiCutProject;

#[derive(Debug, Parser)]
#[command(
    name = "qicut-init",
    version,
    about = "Create a new QiCut project manifest"
)]
struct QiCutInitArgs {
    /// Directory in which QiCut.project.json will be created.
    #[arg(long, default_value = ".")]
    project_dir: PathBuf,

    /// Human-readable project name.
    #[arg(long, default_value = "Untitled QiCut Project")]
    name: String,
}

fn main() {
    if let Err(error) = qicut_initialize() {
        eprintln!("QiCut project initialization failed: {error:#}");
        std::process::exit(1);
    }
}

fn qicut_initialize() -> Result<()> {
    let args = QiCutInitArgs::parse();
    let manifest = args.project_dir.join(QICUT_MANIFEST_NAME);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_nanos();
    let project_id = format!("qicut-{}-{timestamp}", std::process::id());
    let project = QiCutProject::empty(project_id, args.name);
    QiCutProjectStore::create(&manifest, project)
        .with_context(|| format!("cannot create QiCut manifest at {}", manifest.display()))?;
    println!("Created QiCut project: {}", manifest.display());
    Ok(())
}
