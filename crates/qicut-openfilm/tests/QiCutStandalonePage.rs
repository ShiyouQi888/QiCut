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

#[tokio::test]
async fn qicut_imports_deterministic_canvas_particles() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,6\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), r##"<html><head>
    <meta name="viewport" content="width=320,height=180"></head><body><canvas id="c"></canvas><script>
    const c = document.getElementById('c');
    const g = c.getContext('2d');
    let seed = 7;
    const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    const flakes = Array.from({ length: 20 }, () => ({ x: rnd(), y: rnd(), r: 1 + rnd() * 3, v: 0.05 + rnd() * 0.15, w: rnd() * 6.28 }));
    window.film = {duration:6,width:320,height:180,frame(t) {
      const fade = Math.min(1, t / 0.5) * Math.min(1, (6 - t) / 0.5);
      g.fillStyle = `rgba(255,255,255,${0.9 * fade})`;
      for (const f of flakes) {
        const y = ((f.y + f.v * t) % 1) * H;
        const x = (f.x * W + Math.sin(f.w + t * 1.3) * 30 + W) % W;
        g.beginPath(); g.arc(x,y,f.r,0,6.2832); g.fill();
      }
    }};
    </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let field = result.project.compositions[0]
        .layers
        .iter()
        .find_map(|layer| match &layer.content {
            qicut_project::QiCutLayerContent::Particles { field } => Some(field),
            _ => None,
        })
        .expect("particle field");
    assert_eq!(field.particles.len(), 20);
    assert_eq!((field.width, field.height), (320, 180));
    assert!(field.wrap_x);
    assert_eq!(field.opacity_at(0.0, 6.0), 0.0);
    assert_eq!(field.opacity_at(3.0, 6.0), 1.0);
    assert_eq!(field.opacity_at(6.0, 6.0), 0.0);
    assert_ne!(
        field.position(&field.particles[0], 0.0),
        field.position(&field.particles[0], 1.0)
    );
    field.validate().unwrap();
}

#[tokio::test]
async fn qicut_particle_page_round_trips_through_openfilm() {
    use qicut_project::{QiCutLayerContent, QiCutParticle, QiCutParticleField};
    use std::collections::BTreeMap;
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"page.html#t=0,2\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("page.html"), "<html><head><meta name=\"viewport\" content=\"width=320,height=180\"></head><body><div style=\"position:absolute;width:20px;height:20px;background-color:#ffffff\"></div></body></html>").unwrap();
    let mut result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let field = QiCutParticleField {
        width: 320,
        height: 180,
        color: "#abcdef".into(),
        sway_frequency: 1.3,
        vertical_padding_px: 0.0,
        vertical_range_px: None,
        wrap_x: true,
        fade_in_seconds: 0.5,
        fade_out_seconds: 0.5,
        fade_end_seconds: Some(2.0),
        particles: vec![QiCutParticle {
            x: 0.5,
            y: 0.25,
            radius_px: 3.0,
            fall_per_second: 0.1,
            sway_px: 10.0,
            phase: 0.2,
            opacity: 0.9,
            blur_sigma_px: 0.0,
            drift_x_px_per_cycle: 0.0,
            streak: None,
            wander: None,
            pulse: None,
            glow: None,
        }],
    };
    assert!(
        !result.project.compositions.is_empty(),
        "{:?}",
        result.diagnostics
    );
    let composition = &mut result.project.compositions[0];
    composition.width = 320;
    composition.height = 180;
    composition.layers.clear();
    composition.layers.push(qicut_project::QiCutLayer {
        id: "particles".into(),
        name: "Particles".into(),
        content: QiCutLayerContent::Particles {
            field: field.clone(),
        },
        visual: Default::default(),
        animations: Vec::new(),
        text_animation: None,
        render_shadow_only: false,
    });
    composition.layers[0].content = QiCutLayerContent::Particles {
        field: field.clone(),
    };
    composition.layers[0].visual = Default::default();
    composition.layers[0].animations.clear();
    composition.layers[0].text_animation = None;
    let sequence_id = result.project.sequences[0].id.clone();
    let composition_id = composition.id.clone();
    let paths = BTreeMap::from([(composition_id, "page.html".to_owned())]);
    let draft = qicut_openfilm::qicut_export_openfilm_sequence_with_compositions(
        &result.project,
        &sequence_id,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &paths,
    )
    .unwrap();
    assert!(draft.diagnostics.is_empty(), "{:?}", draft.diagnostics);
    let page = draft
        .companion_files
        .iter()
        .find(|f| f.relative_path == "page.html")
        .unwrap();
    std::fs::write(root.path().join("page.html"), &page.contents).unwrap();
    std::fs::write(&film, draft.film_html).unwrap();
    let imported = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "again", "Again")
        .await
        .unwrap();
    let recovered = imported
        .project
        .compositions
        .iter()
        .flat_map(|c| &c.layers)
        .find_map(|l| match &l.content {
            QiCutLayerContent::Particles { field } => Some(field),
            _ => None,
        })
        .unwrap();
    assert_eq!(recovered, &field);
}

#[tokio::test]
async fn qicut_imports_dom_snow_with_blur_and_overrides() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"snow.html#t=0,6\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("snow.html"), r##"<html><head>
    <meta name="viewport" content="width=320,height=180">
    <style>:root {--color:#abcdef;--amount:1;--speed:2}</style></head><body><script>
    const N = 140;
    const hash = (n) => { const x = Math.sin(n * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
    const flakes = Array.from({ length: N }, (_, i) => {
      const el = document.createElement('i');
      const near = hash(i + 0.3);
      const size = 2 + near * near * 9;
      el.style.width = el.style.height = `${size}px`;
      el.style.opacity = String(0.45 + near * 0.55);
      return { el, x: hash(i + 0.7), y: hash(i + 0.9), fall: 0.06 + near * 0.12, sway: 8 + hash(i + 0.5) * 22, phase: hash(i + 0.1) * 6.283, size, order: hash(i + 0.2) };
    });
    window.film = {duration:6,frame(t) {
      for (const f of flakes) {
        if (f.order > amount) { f.el.style.display = 'none'; continue; }
        const y = ((f.y + t * f.fall * speed) % 1) * (h + 40) - 20;
        const x = f.x * w + Math.sin(t * 1.3 + f.phase) * f.sway;
        f.el.style.transform = `translate(${x}px,${y}px)`;
      }
    }};
    </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let field = result.project.compositions[0]
        .layers
        .iter()
        .find_map(|l| match &l.content {
            qicut_project::QiCutLayerContent::Particles { field } => Some(field),
            _ => None,
        })
        .unwrap();
    assert_eq!(field.color, "#abcdef");
    assert_eq!(field.particles.len(), 140);
    assert!(field.particles.iter().any(|p| p.blur_sigma_px > 0.0));
    assert!(field.particles.iter().all(|p| p.fall_per_second >= 0.12));
    field.validate().unwrap();
}

#[tokio::test]
async fn qicut_imports_scattered_rain_streaks() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"rain.html#t=0,4\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("rain.html"), r##"<html><head>
    <meta name="viewport" content="width=320,height=180"><style>
    i {position:fixed;top:-20vh;width:1.5px;height:14vh;background:linear-gradient(transparent,rgba(210,225,255,0.75));transform:rotate(12deg);animation:r linear infinite}
    @keyframes r {to {transform:translate(-22vh,125vh) rotate(12deg)}}
    </style></head><body><script>
    const hash = (n) => { const x = Math.sin(n * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
    function scatter(n, make) { for(let i=0;i<n;i++){const el=document.createElement('i');make(el,(k)=>hash(i*7.31+k));document.body.append(el);} }
    scatter(12, (el,r)=>{el.style.left=`${r(1)*120}%`;el.style.animationDuration=`${0.45+r(2)*0.3}s`;el.style.animationDelay=`${-r(3)*2}s`;el.style.opacity=String(0.3+r(4)*0.7);});
    window.film = {frame() {}};
    </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let field = result.project.compositions[0]
        .layers
        .iter()
        .find_map(|l| match &l.content {
            qicut_project::QiCutLayerContent::Particles { field } => Some(field),
            _ => None,
        })
        .expect("rain field");
    assert_eq!(field.particles.len(), 12);
    assert_eq!(field.color, "#d2e1ff");
    let p = &field.particles[0];
    assert_eq!(p.streak.as_ref().unwrap().rotation_deg, 12.0);
    assert!(p.drift_x_px_per_cycle < 0.0);
    assert_ne!(field.position(p, 0.0), field.position(p, 0.1));
}

#[tokio::test]
async fn qicut_imports_wandering_fireflies() {
    let root = tempfile::tempdir().unwrap();
    let film = root.path().join("film.html");
    std::fs::write(
        &film,
        "<section><iframe src=\"flies.html#t=0,6\"></iframe></section>",
    )
    .unwrap();
    std::fs::write(root.path().join("flies.html"), r##"<html><head>
    <meta name="viewport" content="width=320,height=180"><style>:root{--color:#c8ff5a;--amount:1;--speed:2}</style>
    </head><body><canvas></canvas><script>
    const hash=(n)=>{const x=Math.sin(n*127.1+311.7)*43758.5453;return x-Math.floor(x)};
    const N=8;
    const flies=Array.from({length:N},(_,i)=>{
      const r=(k)=>hash(i*13.37+k);
      return {x:r(2),y:0.25+Math.pow(r(3),0.7)*0.7,
      fx:[0.11+r(5)*0.12,0.23+r(6)*0.2,0.5+r(7)*0.4],
      fy:[0.09+r(8)*0.1,0.27+r(9)*0.2,0.6+r(10)*0.4],
      px:[r(11),r(12),r(13)].map((v)=>v*6.283),
      py:[r(14),r(15),r(16)].map((v)=>v*6.283)};
    });
    const pulse=(p)=>(p<0.12?Math.sin((p/0.12)*Math.PI/2):p<0.55?Math.pow(Math.cos(((p-0.12)/0.43)*Math.PI/2),2):0);
    window.film={frame(t){
    const reach=0.06+f.depth*0.08;
    Math.sin(tt*f.fx[0]+f.px[0]); Math.sin(tt*f.fy[2]+f.py[2]);
    pulse((tt*f.rate+f.beat)%1); ctx.globalCompositeOperation='lighter';
    ctx.drawImage(img,x,y); r.addColorStop(0.18,`rgba(${c},0.85)`);
    r.addColorStop(0.45,`rgba(${c},0.22)`);
    }};
    </script></body></html>"##).unwrap();
    let result = QiCutOpenFilmImporter::from_environment()
        .import_file(&film, "test", "Test")
        .await
        .unwrap();
    let field = result.project.compositions[0]
        .layers
        .iter()
        .find_map(|l| match &l.content {
            qicut_project::QiCutLayerContent::Particles { field } => Some(field),
            _ => None,
        })
        .expect("firefly field");
    assert_eq!(field.particles.len(), 8);
    let p = &field.particles[0];
    assert_eq!(p.wander.as_ref().unwrap().x.len(), 3);
    assert!(p.glow.as_ref().unwrap().additive);
    assert_ne!(field.position(p, 0.0), field.position(p, 0.5));
    assert_ne!(
        p.pulse.as_ref().unwrap().sample(0.0),
        p.pulse.as_ref().unwrap().sample(0.5)
    );
}
