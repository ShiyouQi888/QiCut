//! Standalone OpenFilm pages become native, editable compositions.
use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::QiCutClipSource;

#[tokio::test]
async fn qicut_recovers_literal_page_text_without_evaluating_expressions() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    let page = root.path().join("page.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(&page, r##"<html><head><style>#title { position:absolute; left:10px; top:20px; width:400px; height:80px; color:#fff; font-size:32px }</style></head><body>
        <div id="title"></div><script>document.getElementById('title').textContent = 'Hello QiCut';</script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    assert!(
        serde_json::to_string(&result.project.compositions)
            .unwrap()
            .contains("Hello QiCut")
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "film_script_not_executed")
    );
}

#[tokio::test]
async fn qicut_keeps_an_editable_track_when_sources_are_missing() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<html><body><section><video src=\"missing.mp4#t=0,2\"></video></section></body></html>",
    )
    .unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    assert_eq!(result.imported_clip_count, 0);
    assert_eq!(result.project.sequences[0].tracks.len(), 1);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "no_native_media_clips")
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code.contains("source") || d.code.contains("media"))
    );
}

#[tokio::test]
async fn qicut_imports_standalone_page_without_executing_scripts() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(&film, r##"<!doctype html><html><head>
        <meta name="viewport" content="width=640, height=360">
        <style>body { margin:0; background:#112233 } #title { position:absolute; left:20px; top:30px; width:400px; height:80px; color:#ffffff; font-size:40px }</style>
        </head><body><div id="title">QiCut</div>
        <script>window.film = { duration: 3, width: 640, height: 360, frame(t) {} };</script>
        </body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    assert_eq!(result.imported_clip_count, 1);
    assert_eq!(result.project.compositions.len(), 1);
    let composition = &result.project.compositions[0];
    assert_eq!(composition.duration_us, 3_000_000);
    assert!(!composition.layers.is_empty());
    let clip = &result.project.sequences[0].tracks[0].clips[0];
    assert!(
        matches!(&clip.source, QiCutClipSource::Composition { composition_id } if composition_id == &composition.id)
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "film_script_not_executed")
    );
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|d| d.code == "no_native_media_clips")
    );
}
