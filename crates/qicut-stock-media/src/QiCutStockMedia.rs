//! Shared QiCut adapters for fixed-origin stock media providers.
//!
//! MCP and CLI provider routes use the same bounded search, selection
//! revalidation, download, and attribution behavior. The native desktop client
//! can consume this API when its remote-provider panel is connected.

#[path = "QiCutOpenverseMedia.rs"]
pub(crate) mod qicut_openverse_media;
#[path = "QiCutPexelsMedia.rs"]
pub mod qicut_pexels_media;
#[path = "QiCutPixabayMedia.rs"]
pub mod qicut_pixabay_media;
#[path = "QiCutRemoteMedia.rs"]
mod qicut_remote_media;

pub use qicut_remote_media::*;
