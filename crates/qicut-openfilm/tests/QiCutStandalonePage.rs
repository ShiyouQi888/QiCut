//! Standalone OpenFilm pages become native, editable compositions.
use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::QiCutClipSource;

#[tokio::test]
async fn qicut_converts_animated_letter_spacing_and_fade() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(
        root.path().join("page.html"),
        r##"<html><head><style>
      #sub {position:absolute;left:0;right:0;top:60px;text-align:center;font:500 20px/1 monospace}
      </style></head><body><div id="sub">ABC</div><script>
      const clamp = (x) => Math.max(0, Math.min(1, x));
      const out3 = (x) => 1 - Math.pow(1 - clamp(x), 3);
      window.film = {duration:2,width:640,height:360,frame(t) {
        const sub = document.getElementById('sub');
        sub.style.opacity = String(out3(t / 0.6));
        sub.style.letterSpacing = `${0.1 + 0.2 * t}em`;
      }};
      </script></body></html>"##,
    )
    .unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layers = &result.project.compositions[0].layers;
    assert_eq!(layers.len(), 3);
    let position = |i: usize, t| {
        layers[i]
            .animations
            .iter()
            .find(|a| a.property == qicut_project::QiCutAnimatedProperty::Position)
            .unwrap()
            .sample(t)
            .unwrap()
    };
    let (
        qicut_project::QiCutValue::Vector2 { x: first, .. },
        qicut_project::QiCutValue::Vector2 { x: last, .. },
    ) = (position(0, 0), position(0, 1_000_000))
    else {
        panic!("position");
    };
    assert!(last < first);
    let alpha = layers[0]
        .animations
        .iter()
        .find(|a| a.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    assert_eq!(
        alpha.sample(0),
        Some(qicut_project::QiCutValue::Scalar { value: 0.0 })
    );
}

#[tokio::test]
async fn qicut_converts_staggered_character_transforms() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #line {position:absolute;left:0;right:0;top:40px;text-align:center;font:800 40px/1 sans-serif;letter-spacing:-.03em}
      #line span {display:inline-block}
      </style></head><body><div id="line"></div><script>
      const TEXT = 'AB C';
      const line = document.getElementById('line');
      line.innerHTML = [...TEXT].map((c) => `<span>${c === ' ' ? '&nbsp;' : c}</span>`).join('');
      const letters = [...line.children];
      const clamp = (x) => Math.max(0, Math.min(1, x));
      const out3 = (x) => 1 - Math.pow(1 - clamp(x), 3);
      window.film = {duration:2,width:640,height:360,frame(t) {
        letters.forEach((s, i) => {
          const k = out3((t - 0.2 - i * 0.05) / 0.6), o = 1 - clamp((t - 1.4) / 0.5);
          s.style.transform = `translateY(${(1 - k) * 80}px) rotate(${(1 - k) * -12}deg) scale(${0.8 + 0.2 * k})`;
          s.style.opacity = String(k * o);
        });
      }};
      </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layers = &result.project.compositions[0].layers;
    assert_eq!(layers.len(), 3);
    for layer in layers {
        assert_eq!(layer.animations.len(), 4);
        assert!(layer.visual.x_px > 0.0);
        assert_eq!(
            layer.animations[0].property,
            qicut_project::QiCutAnimatedProperty::Position
        );
    }
    let opacity = |index: usize| {
        layers[index]
            .animations
            .iter()
            .find(|a| a.property == qicut_project::QiCutAnimatedProperty::Opacity)
            .unwrap()
            .sample(300_000)
    };
    let (
        Some(qicut_project::QiCutValue::Scalar { value: a }),
        Some(qicut_project::QiCutValue::Scalar { value: b }),
    ) = (opacity(0), opacity(1))
    else {
        panic!("missing opacity");
    };
    assert!(a > b);
}

#[tokio::test]
async fn qicut_resolves_intrinsic_svg_and_positioned_text() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #card {position:absolute;left:0;top:0;width:600px;height:240px;background:#fff}
      svg {position:absolute;right:36px;top:30px}
      #label {position:absolute;left:44px;bottom:12px;font:500 22px/1 monospace;letter-spacing:.3em;color:#777}
      </style></head><body><div id="card"><div id="label">DISTANCE</div>
      <svg width="200" height="100" viewBox="0 0 200 100"><path d="M0 0 L100 100" stroke="red"/></svg>
      </div></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layers = &result.project.compositions[0].layers;
    let svg = layers
        .iter()
        .find(|layer| matches!(layer.content, qicut_project::QiCutLayerContent::Svg { .. }))
        .unwrap();
    assert_eq!(
        (
            svg.visual.x_px,
            svg.visual.y_px,
            svg.visual.width_px,
            svg.visual.height_px
        ),
        (364.0, 30.0, Some(200), Some(100))
    );
    let label = layers.iter().find(|layer| layer.name == "label").unwrap();
    let qicut_project::QiCutLayerContent::Text {
        font_size_px,
        font_weight,
        letter_spacing_px,
        ..
    } = &label.content
    else {
        panic!("expected text")
    };
    assert_eq!(*font_size_px, 22.0);
    assert_eq!(*font_weight, 500.0);
    assert_eq!(*letter_spacing_px, Some(6.6));
    assert_eq!(label.visual.y_px, 201.0);
}

#[tokio::test]
async fn qicut_follows_curved_svg_with_parent_motion() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(
        root.path().join("page.html"),
        r##"<html><head><style>
      #card {position:absolute;left:0;top:0;width:400px;height:200px}
      svg {position:absolute;left:0;top:0;width:200px;height:100px}
      </style></head><body><div id="card"><svg viewBox="10 20 100 50" width="200" height="100">
      <path id="route" d="M10 20 Q60 70 110 20" fill="none" stroke="white"/>
      <circle id="dot" r="3" fill="red"/></svg></div>
      <script>
      const route = document.getElementById('route'), dot = document.getElementById('dot');
      const len = route.getTotalLength();
      window.film = {duration:2,width:640,height:360,frame(t) {
        const p = t / 2;
        const card = document.getElementById('card');
        card.style.transform = `translateX(${(1 - Math.min(1, t / 2)) * 20}px)`;
        route.style.strokeDashoffset = String(len * (1 - p));
        const at = route.getPointAtLength(len * p);
        dot.setAttribute('cx', at.x); dot.setAttribute('cy', at.y);
      }};
      </script></body></html>"##,
    )
    .unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let dot = result.project.compositions[0]
        .layers
        .iter()
        .find(|layer| layer.name == "dot")
        .unwrap();
    let position = dot
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    let Some(qicut_project::QiCutValue::Vector2 { x, y }) = position.sample(1_000_000) else {
        panic!("missing position")
    };
    assert!((x - (dot.visual.x_px + 10.0)).abs() < 0.1);
    assert!((y - dot.visual.y_px).abs() < 0.1);
}

#[tokio::test]
async fn qicut_imports_svg_path_length_trim() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      svg {position:absolute;left:0;top:0;width:200px;height:100px}
      </style></head><body><svg width="200" height="100" viewBox="0 0 200 100"><path id="route" d="M 0 0 L 100 0" fill="none" stroke="#fff" stroke-width="4"/><circle id="dot" r="3" fill="red"/></svg><script>
      const route = document.getElementById('route');
      const len = route.getTotalLength();
      const dot = document.getElementById('dot');
      const clamp = (x) => Math.max(0, Math.min(1, x));
      const out3 = (x) => 1 - Math.pow(1 - clamp(x), 3);
      window.film = {duration:2,width:640,height:360,frame(t) {
        const p = out3(t / 2);
        route.style.strokeDashoffset = String(len * (1 - p));
        const at = route.getPointAtLength(len * p);
        dot.setAttribute('cx', at.x); dot.setAttribute('cy', at.y);
      }};</script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|l| matches!(&l.content, qicut_project::QiCutLayerContent::Svg { .. }))
        .unwrap();
    let track = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::StrokeTrimPercent)
        .unwrap();
    assert_eq!(
        track.sample(1_000_000),
        Some(qicut_project::QiCutValue::Scalar { value: 87.5 })
    );
    let dot = result.project.compositions[0]
        .layers
        .iter()
        .find(|layer| layer.name == "dot")
        .unwrap();
    let position = dot
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    assert_eq!(
        position.sample(1_000_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: dot.visual.x_px - 12.5,
            y: dot.visual.y_px - 50.0,
        })
    );
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|d| d.code == "page_svg_point_motion_not_imported")
    );
}

#[tokio::test]
async fn qicut_converts_numeric_counter_to_editable_text_keys() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(
        root.path().join("page.html"),
        r##"<html><head><style>
      #km {position:absolute;left:0;top:0;width:300px;height:80px;color:#fff;font-size:32px}
      </style></head><body><div id="km">0.0</div><script>
      const clamp = (x) => Math.max(0, Math.min(1, x));
      const out3 = (x) => 1 - Math.pow(1 - clamp(x), 3);
      window.film = {duration:2,width:640,height:360,frame(t) {
        const p = out3(t / 2);
        document.getElementById('km').textContent = (100 * p).toFixed(1);
      }};</script></body></html>"##,
    )
    .unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|l| matches!(&l.content, qicut_project::QiCutLayerContent::Text { .. }))
        .unwrap();
    let track = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::Text)
        .unwrap();
    for (time, text) in [(0, "0.0"), (1_000_000, "87.5"), (2_000_000, "100.0")] {
        assert_eq!(
            track.sample(time),
            Some(qicut_project::QiCutValue::Text {
                value: text.to_owned()
            })
        );
    }
}

#[tokio::test]
async fn qicut_samples_eased_parent_motion_and_opacity() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #card {position:absolute;left:0;top:0;width:640px;height:360px;background:#222}
      #label {position:absolute;left:100px;top:40px;width:300px;height:80px;color:#fff;font-size:32px}
      </style></head><body><div id="card"><div id="label">Title</div></div><script>
      const clamp = (x) => Math.max(0, Math.min(1, x));
      const out3 = (x) => 1 - Math.pow(1 - clamp(x), 3);
      window.film = {duration:3,width:640,height:360,frame(t) {
        const k = out3(t / 2), o = 1 - clamp((t - 2.5) / 0.5);
        const card = document.getElementById('card');
        card.style.transform = `translateX(${(1 - k) * -120}px)`;
        card.style.opacity = String(k * o);
      }};</script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|l| matches!(&l.content, qicut_project::QiCutLayerContent::Text { .. }))
        .unwrap();
    let position = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    assert_eq!(
        position.sample(1_000_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px - 15.0,
            y: layer.visual.y_px
        })
    );
    let opacity = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    assert_eq!(
        opacity.sample(1_000_000),
        Some(qicut_project::QiCutValue::Scalar { value: 0.875 })
    );
}

#[tokio::test]
async fn qicut_propagates_parent_frame_motion_to_children() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #card {position:absolute;left:0;top:0;width:640px;height:360px;background:#222}
      #label {position:absolute;left:100px;top:40px;width:300px;height:80px;color:#fff;font-size:32px}
      </style></head><body><div id="card"><div id="label">Title</div></div><script>
      window.film = {duration:3,width:640,height:360,frame(t) {
        document.getElementById('card').style.transform = `translateX(${(1 - Math.min(1, t / 2)) * -120}px)`;
        document.getElementById('card').style.opacity = String(Math.min(1, t / 2));
      }};</script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|layer| {
            matches!(
                &layer.content,
                qicut_project::QiCutLayerContent::Text { .. }
            )
        })
        .unwrap();
    let position = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    assert_eq!(
        position.sample(1_000_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px - 60.0,
            y: layer.visual.y_px
        })
    );
    let opacity = layer
        .animations
        .iter()
        .find(|t| t.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    assert_eq!(
        opacity.sample(1_000_000),
        Some(qicut_project::QiCutValue::Scalar { value: 0.5 })
    );
}

#[tokio::test]
async fn qicut_converts_background_translation_to_native_keyframes() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #card { position:absolute; left:100px; top:40px; width:300px; height:80px; background:#ff0000 }
      </style></head><body><div id="card"></div><script>
      window.film = {duration:3, width:640, height:360, frame(t) {
        document.getElementById('card').style.transform = `translateY(${(1 - Math.min(1, t / 2)) * -120}px)`;
      }};</script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|layer| {
            layer
                .animations
                .iter()
                .any(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        })
        .unwrap();
    let track = layer
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    assert_eq!(
        track.sample(1_000_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px,
            y: layer.visual.y_px - 60.0
        })
    );
}

#[tokio::test]
async fn qicut_converts_script_translation_relative_to_page_layout() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #title { position:absolute; left:100px; top:40px; width:300px; height:80px; color:#fff; font-size:32px }
      </style></head><body><div id="title">Title</div><script>
      window.film = {duration:3, width:640, height:360, frame(t) {
        document.getElementById('title').style.transform = `translateX(${(1 - Math.min(1, t / 2)) * -120}px)`;
        document.getElementById('title').style.opacity = String(Math.min(1, t / 2));
      }};
      </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let layer = result.project.compositions[0]
        .layers
        .iter()
        .find(|layer| {
            layer
                .animations
                .iter()
                .any(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        })
        .unwrap();
    let track = layer
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Position)
        .unwrap();
    assert_eq!(
        track.sample(0),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px - 120.0,
            y: layer.visual.y_px
        })
    );
    assert_eq!(
        track.sample(1_000_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px - 60.0,
            y: layer.visual.y_px
        })
    );
    assert_eq!(
        track.sample(2_500_000),
        Some(qicut_project::QiCutValue::Vector2 {
            x: layer.visual.x_px,
            y: layer.visual.y_px
        })
    );
}

#[tokio::test]
async fn qicut_converts_overlapping_opacity_envelopes() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head><style>
      #title { position:absolute; left:0; top:0; width:300px; height:80px; color:#fff; font-size:32px }
      </style></head><body><div id="title">Title</div><script>
      window.film = {duration:3, width:640, height:360, frame(t) {
        document.getElementById('title').style.opacity = String(Math.min(1, t / 2) * Math.min(1, (3 - t) / 2));
      }};
      </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let track = result.project.compositions[0]
        .layers
        .iter()
        .flat_map(|layer| &layer.animations)
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    for (time, expected) in [
        (0, 0.0),
        (1_000_000, 0.5),
        (1_500_000, 0.5625),
        (2_000_000, 0.5),
        (3_000_000, 0.0),
    ] {
        let Some(qicut_project::QiCutValue::Scalar { value }) = track.sample(time) else {
            panic!("expected scalar")
        };
        assert!((value - expected).abs() < 0.0001, "{time}: {value}");
    }
}

#[tokio::test]
async fn qicut_converts_linear_frame_opacity_without_executing_script() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    let page = root.path().join("page.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,3\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(&page, r##"<html><head><style>
        #title { position:absolute; left:10px; top:20px; width:400px; height:80px; color:#fff; font-size:32px }
        </style></head><body><div id="title">QiCut</div><script>
        window.film = { duration:3, width:640, height:360, frame(t) {
            document.getElementById('title').style.opacity = String(Math.min(1, t / 2));
        } };
        </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let track = result.project.compositions[0]
        .layers
        .iter()
        .flat_map(|layer| &layer.animations)
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    assert_eq!(
        track.sample(1_000_000),
        Some(qicut_project::QiCutValue::Scalar { value: 0.5 })
    );
    assert_eq!(
        track.sample(2_500_000),
        Some(qicut_project::QiCutValue::Scalar { value: 1.0 })
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "film_script_not_executed")
    );
}

#[tokio::test]
async fn qicut_converts_fade_out_and_rejects_conditional_scripts() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,1\"></iframe></section>",
    )
    .unwrap();
    let page = root.path().join("page.html");
    let source = r##"<html><head><style>#title { position:absolute; left:0; top:0; width:300px; height:80px; color:#fff; font-size:32px }</style></head>
      <body><div id="title">Title</div><script>window.film = {duration:1, width:640, height:360, frame(t) {
      document.getElementById('title').style.opacity = String(1 - Math.min(1, t / 2));
      }};</script></body></html>"##;
    std::fs::write(&page, source).unwrap();
    let importer = QiCutOpenFilmImporter::from_environment();
    let result = importer.import_file(&film, "test", "Test").await.unwrap();
    let track = result.project.compositions[0]
        .layers
        .iter()
        .flat_map(|layer| &layer.animations)
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity)
        .unwrap();
    assert_eq!(
        track.sample(500_000),
        Some(qicut_project::QiCutValue::Scalar { value: 0.75 })
    );
    std::fs::write(
        &page,
        source.replace(
            "document.getElementById",
            "if (t > 0.5) document.getElementById",
        ),
    )
    .unwrap();
    let result = importer.import_file(&film, "test", "Test").await.unwrap();
    assert!(
        !result.project.compositions[0]
            .layers
            .iter()
            .flat_map(|layer| &layer.animations)
            .any(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity)
    );
}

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
