//! Compare native ACES transforms against OpenFilm's published OCIO reference fixtures.
use qicut_color::qicut_compile_aces_output_20;
use serde_json::Value;

#[test]
fn qicut_aces_output_matches_ocio_reference() {
    let fixtures = [
        include_str!("fixtures/QiCut-sdr-100-rec709.json"),
        include_str!("fixtures/QiCut-sdr-100-p3d65.json"),
        include_str!("fixtures/QiCut-hdr-1000-p3d65.json"),
        include_str!("fixtures/QiCut-hdr-1000-rec2020.json"),
    ];
    for fixture in fixtures {
        let value: Value = serde_json::from_str(fixture).unwrap();
        let params: [f64; 9] = value["params"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        for (direction, tolerance) in [("forward", 1e-4), ("inverse", 5e-4)] {
            let transform = qicut_compile_aces_output_20(&params, direction == "inverse").unwrap();
            let inputs = value[direction]["inputs"].as_array().unwrap();
            let outputs = value[direction]["outputs"].as_array().unwrap();
            assert_eq!(inputs.len(), outputs.len());
            assert_eq!(inputs.len() % 3, 0);
            for (input, expected) in inputs
                .as_chunks::<3>()
                .0
                .iter()
                .zip(outputs.as_chunks::<3>().0.iter())
            {
                let mut rgb = [
                    input[0].as_f64().unwrap(),
                    input[1].as_f64().unwrap(),
                    input[2].as_f64().unwrap(),
                ];
                transform.apply(&mut rgb);
                for (actual, expected) in rgb.iter().zip(expected) {
                    let expected = expected.as_f64().unwrap();
                    let error = (actual - expected).abs() / expected.abs().max(1.0);
                    assert!(
                        error <= tolerance,
                        "{params:?} {direction}: {actual} vs {expected}, error {error}"
                    );
                }
            }
        }
    }
}
