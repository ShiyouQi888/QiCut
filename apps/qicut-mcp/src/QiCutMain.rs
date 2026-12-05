//! QiCut MCP stdio process entry point. Protocol output is owned by RMCP on stdout.

#![recursion_limit = "512"]

use std::path::PathBuf;

use crate::qicut_mcp::run_qicut_mcp;
use anyhow::Context;
use clap::Parser;
use qicut_core::QiCutProjectStore;

#[path = "QiCutGuides.rs"]
mod qicut_guides;
#[path = "QiCutMCP.rs"]
mod qicut_mcp;

#[derive(Debug, Parser)]
#[command(
    name = "qicut-mcp",
    version,
    about = "QiCut MCP server for editing and animation"
)]
struct QiCutArgs {
    /// Project manifest named QiCut.project.json. May also be set via QICUT_PROJECT.
    #[arg(long, env = "QICUT_PROJECT")]
    project: PathBuf,
}

#[tokio::main]
async fn main() {
    if let Err(error) = qicut_run().await {
        eprintln!("QiCut MCP startup failed: {error:#}");
        std::process::exit(1);
    }
}

async fn qicut_run() -> anyhow::Result<()> {
    let args = QiCutArgs::parse();
    let store = QiCutProjectStore::open(&args.project).with_context(|| {
        format!(
            "cannot open QiCut project manifest {}",
            args.project.display()
        )
    })?;
    let project = store.snapshot()?;
    run_qicut_mcp(store, &project).await
}
