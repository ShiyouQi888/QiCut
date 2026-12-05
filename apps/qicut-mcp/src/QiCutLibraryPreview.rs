//! Bounded, read-only MCP previews for the QiCut and OpenFilm media libraries.

use qicut_media::{qicut_builtin_sound, qicut_openfilm_library_item};
use qicut_render::qicut_render_openfilm_animated_sticker_frame;
use qicut_services::qicut_fetch_openfilm_library_file;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::json;

pub(super) async fn qicut_openfilm_library_preview(
    project_id: String,
    library_asset_id: String,
) -> CallToolResult {
    if let Some(sound) = qicut_builtin_sound(&library_asset_id).copied() {
        let mut response = CallToolResult::success(vec![
            ContentBlock::audio(
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, sound.data),
                "audio/mp4",
            ),
            ContentBlock::text(format!(
                "QiCut CC0 sound preview: {} ({} us). The project was not changed.",
                sound.title, sound.duration_us
            )),
        ]);
        response.structured_content = Some(json!({
            "project_id": project_id,
            "library_asset_id": sound.id,
            "title": sound.title,
            "category": "sound",
            "duration_us": sound.duration_us,
            "license": sound.license,
            "content_type": "audio/mp4",
            "project_mutated": false
        }));
        return response;
    }

    let Some(library_item) = qicut_openfilm_library_item(&library_asset_id) else {
        return CallToolResult::structured_error(json!({
            "code": "LIBRARY_ASSET_NOT_FOUND",
            "message": "library_asset_id was not found"
        }));
    };
    let title = library_item
        .names
        .get("en")
        .or_else(|| library_item.names.values().next())
        .cloned()
        .unwrap_or_else(|| library_item.id.clone());

    if library_item.animated {
        let sticker_id = library_item.id.clone();
        let rendered = match tokio::task::spawn_blocking(move || {
            qicut_render_openfilm_animated_sticker_frame(&sticker_id, 500_000)
                .map_err(|error| error.to_string())
        })
        .await
        {
            Ok(Ok(frame)) => frame,
            Ok(Err(error)) => {
                return CallToolResult::structured_error(json!({
                    "code": "LIBRARY_PREVIEW_FAILED",
                    "message": error
                }));
            }
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": "LIBRARY_PREVIEW_FAILED",
                    "message": format!("animated sticker preview task failed: {error}")
                }));
            }
        };
        let mut response = CallToolResult::success(vec![
            ContentBlock::image(
                base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    rendered.png_bytes,
                ),
                "image/png",
            ),
            ContentBlock::text(format!(
                "OpenFilm animated sticker preview frame at 500 ms of 3 s: {title}. The project was not changed."
            )),
        ]);
        response.structured_content = Some(json!({
            "project_id": project_id,
            "library_asset_id": library_item.id,
            "category": library_item.category,
            "title": title,
            "license": library_item.license,
            "content_type": "image/png",
            "animated": true,
            "sample_time_us": 500_000,
            "duration_us": library_item.duration_us,
            "width": rendered.width,
            "height": rendered.height,
            "project_mutated": false
        }));
        return response;
    }

    if library_item.category == "sticker" {
        let Some(preview_path) = library_item.preview_path.clone() else {
            return CallToolResult::structured_error(json!({
                "code": "LIBRARY_PREVIEW_UNAVAILABLE",
                "message": "this OpenFilm sticker has no supported static poster"
            }));
        };
        let downloaded = match tokio::task::spawn_blocking(move || {
            qicut_fetch_openfilm_library_file(&preview_path, 8 << 20)
        })
        .await
        {
            Ok(Ok(file)) => file,
            Ok(Err(error)) => {
                return CallToolResult::structured_error(json!({
                    "code": "LIBRARY_PREVIEW_FAILED",
                    "message": error.to_string()
                }));
            }
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": "LIBRARY_PREVIEW_FAILED",
                    "message": format!("OpenFilm sticker preview task failed: {error}")
                }));
            }
        };
        let mut response = CallToolResult::success(vec![
            ContentBlock::image(
                base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    downloaded.bytes,
                ),
                downloaded.content_type.clone(),
            ),
            ContentBlock::text(format!(
                "OpenFilm sticker poster preview: {title}. The project was not changed."
            )),
        ]);
        response.structured_content = Some(json!({
            "project_id": project_id,
            "library_asset_id": library_item.id,
            "category": library_item.category,
            "title": title,
            "license": library_item.license,
            "content_type": downloaded.content_type,
            "project_mutated": false
        }));
        return response;
    }

    let Some(audio_path) = library_item.take_path.clone() else {
        return CallToolResult::structured_error(json!({
            "code": "LIBRARY_PREVIEW_UNAVAILABLE",
            "message": "this OpenFilm catalog item has no previewable audio"
        }));
    };
    let cover_path = library_item.cover_path.clone();
    let downloaded = match tokio::task::spawn_blocking(move || {
        let audio = qicut_fetch_openfilm_library_file(&audio_path, 16 << 20)
            .map_err(|error| error.to_string())?;
        let cover = cover_path.map(|path| {
            qicut_fetch_openfilm_library_file(&path, 8 << 20).map_err(|error| error.to_string())
        });
        Ok::<_, String>((audio, cover))
    })
    .await
    {
        Ok(Ok(files)) => files,
        Ok(Err(error)) => {
            return CallToolResult::structured_error(json!({
                "code": "LIBRARY_PREVIEW_FAILED",
                "message": error
            }));
        }
        Err(error) => {
            return CallToolResult::structured_error(json!({
                "code": "LIBRARY_PREVIEW_FAILED",
                "message": format!("OpenFilm audio preview task failed: {error}")
            }));
        }
    };
    let (audio, cover) = downloaded;
    let cover_available = matches!(cover.as_ref(), Some(Ok(_)));
    let cover_error = cover
        .as_ref()
        .and_then(|result| result.as_ref().err())
        .cloned();
    let mut contents = Vec::with_capacity(3);
    if let Some(Ok(cover)) = cover {
        contents.push(ContentBlock::image(
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, cover.bytes),
            cover.content_type,
        ));
    }
    contents.push(ContentBlock::audio(
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &audio.bytes),
        audio.content_type.clone(),
    ));
    contents.push(ContentBlock::text(format!(
        "OpenFilm audio preview: {title}. The project was not changed.{}",
        cover_error
            .as_deref()
            .map_or_else(String::new, |error| format!(" Cover unavailable: {error}"))
    )));
    let mut response = CallToolResult::success(contents);
    response.structured_content = Some(json!({
        "project_id": project_id,
        "library_asset_id": library_item.id,
        "category": library_item.category,
        "kind": library_item.kind,
        "title": title,
        "duration_us": library_item.duration_us,
        "license": library_item.license,
        "content_type": audio.content_type,
        "cover_available": cover_available,
        "cover_error": cover_error,
        "project_mutated": false
    }));
    response
}
