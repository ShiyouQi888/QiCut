use std::{env, fs, path::PathBuf};

use sha2::{Digest, Sha256};

const QICUT_ORT_DLL_HASH: &str = "9a57bad0bf1c141d64f2cf735c7fbf2adac2d0e6567b5d5e3bdd8917e8e720c4";
const QICUT_ORT_SHARED_DLL_HASH: &str =
    "5839c4718a980f20d44c38df2c3e2338639126613a80190e4ef692a60719addb";
const QICUT_MODNET_MODEL_HASH: &str =
    "25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6";
const QICUT_MODNET_MODEL_BYTES: u64 = 12_984_781;
const QICUT_MODNET_MODEL_FILE: &str = "QiCut-MODNet.onnx";
const QICUT_FACE_LANDMARKER_MODEL_HASH: &str =
    "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff";
const QICUT_FACE_LANDMARKER_MODEL_BYTES: u64 = 3_758_596;
const QICUT_FACE_LANDMARKER_MODEL_FILE: &str = "QiCut-FaceLandmarker.task";
const QICUT_PERSON_SEGMENTER_MODEL_HASH: &str =
    "490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e";
const QICUT_PERSON_SEGMENTER_MODEL_BYTES: u64 = 250_177;
const QICUT_PERSON_SEGMENTER_MODEL_FILE: &str = "QiCut-Person-Segmenter.tflite";

fn main() {
    println!("cargo:rerun-if-changed=runtime/onnxruntime.dll");
    println!("cargo:rerun-if-changed=runtime/onnxruntime_providers_shared.dll");
    println!("cargo:rerun-if-changed=models/{QICUT_MODNET_MODEL_FILE}");
    println!("cargo:rerun-if-changed=models/{QICUT_FACE_LANDMARKER_MODEL_FILE}");
    println!("cargo:rerun-if-changed=models/{QICUT_PERSON_SEGMENTER_MODEL_FILE}");

    let Some(profile_directory) = env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .and_then(|path| path.ancestors().nth(3).map(PathBuf::from))
    else {
        panic!("QiCut could not resolve the Cargo profile output directory");
    };
    let crate_directory = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("QiCut could not resolve its ONNX Runtime crate directory"));
    qicut_copy_pinned_file(
        &crate_directory.join("models").join(QICUT_MODNET_MODEL_FILE),
        &profile_directory.join(QICUT_MODNET_MODEL_FILE),
        QICUT_MODNET_MODEL_HASH,
        QICUT_MODNET_MODEL_BYTES,
    );
    qicut_copy_pinned_file(
        &crate_directory
            .join("models")
            .join(QICUT_FACE_LANDMARKER_MODEL_FILE),
        &profile_directory.join(QICUT_FACE_LANDMARKER_MODEL_FILE),
        QICUT_FACE_LANDMARKER_MODEL_HASH,
        QICUT_FACE_LANDMARKER_MODEL_BYTES,
    );
    qicut_copy_pinned_file(
        &crate_directory
            .join("models")
            .join(QICUT_PERSON_SEGMENTER_MODEL_FILE),
        &profile_directory.join(QICUT_PERSON_SEGMENTER_MODEL_FILE),
        QICUT_PERSON_SEGMENTER_MODEL_HASH,
        QICUT_PERSON_SEGMENTER_MODEL_BYTES,
    );
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    for (name, expected_hash) in [
        ("onnxruntime.dll", QICUT_ORT_DLL_HASH),
        (
            "onnxruntime_providers_shared.dll",
            QICUT_ORT_SHARED_DLL_HASH,
        ),
    ] {
        let source = crate_directory.join("runtime").join(name);
        let destination = profile_directory.join(name);
        qicut_copy_pinned_file(&source, &destination, expected_hash, 0);
    }
}

fn qicut_copy_pinned_file(
    source: &PathBuf,
    destination: &PathBuf,
    expected_hash: &str,
    expected_bytes: u64,
) {
    let bytes = fs::read(source)
        .unwrap_or_else(|error| panic!("QiCut could not read {}: {error}", source.display()));
    if expected_bytes > 0 && bytes.len() as u64 != expected_bytes {
        panic!(
            "QiCut bundled {} has an unexpected byte length",
            source.display()
        );
    }
    let actual_hash = format!("{:x}", Sha256::digest(&bytes));
    if actual_hash != expected_hash {
        panic!(
            "QiCut bundled {} failed its pinned SHA-256 check",
            source.display()
        );
    }
    fs::copy(source, destination).unwrap_or_else(|error| {
        panic!(
            "QiCut could not stage {} beside the native app: {error}",
            source.display()
        )
    });
}
