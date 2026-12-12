//! OpenFilm's named camera and HDR input transforms, bundled for offline project use.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QiCutBuiltinInputTransform {
    /// Stable profile key used by MCP and desktop selection.
    pub id: &'static str,
    /// Human-readable label shown in the native editor and AI catalog.
    pub title: &'static str,
    /// Color-space and camera description from the upstream transform.
    pub description: &'static str,
    /// Original OpenFilm Common Transform Format data.
    pub ctf: &'static str,
}

const QICUT_BUILTIN_INPUT_TRANSFORMS: &[QiCutBuiltinInputTransform] = &[
    QiCutBuiltinInputTransform {
        id: "rec709",
        title: "SDR Rec.709",
        description: "SDR Rec.709 footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-rec709.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "hlg",
        title: "HLG",
        description: "Rec.2100 HLG HDR, 1000 nit into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-hlg.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "pq",
        title: "PQ",
        description: "Rec.2100 ST 2084 HDR into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-pq.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "apple-log",
        title: "Apple Log",
        description: "Apple Log footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-apple-log.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "apple-log-2",
        title: "Apple Log 2",
        description: "Apple Log 2 and Apple Wide Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-apple-log-2.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "sony-slog3",
        title: "Sony S-Log3 / S-Gamut3.Cine",
        description: "Video-range Sony S-Log3 and S-Gamut3.Cine footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-sony-slog3.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "sony-slog3-sgamut3",
        title: "Sony S-Log3 / S-Gamut3",
        description: "Video-range Sony S-Log3 and S-Gamut3 footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-sony-slog3-sgamut3.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "arri-logc3",
        title: "ARRI LogC3",
        description: "ARRI LogC3 at EI 800 and ALEXA Wide Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-arri-logc3.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "arri-logc4",
        title: "ARRI LogC4",
        description: "ARRI LogC4 and ARRI Wide Gamut 4 footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-arri-logc4.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "canon-clog3",
        title: "Canon Log 3",
        description: "Canon Log 3 and Cinema Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-canon-clog3.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "panasonic-vlog",
        title: "Panasonic V-Log",
        description: "Panasonic V-Log and V-Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-panasonic-vlog.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "fujifilm-flog",
        title: "Fujifilm F-Log",
        description: "Video-range Fujifilm F-Log footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-fujifilm-flog.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "fujifilm-flog2",
        title: "Fujifilm F-Log2",
        description: "Video-range Fujifilm F-Log2 footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-fujifilm-flog2.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "nikon-nlog",
        title: "Nikon N-Log",
        description: "Video-range Nikon N-Log footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-nikon-nlog.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "dji-dlog",
        title: "DJI D-Log",
        description: "Video-range DJI D-Log and D-Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-dji-dlog.ctf"),
    },
    QiCutBuiltinInputTransform {
        id: "bmd-film5",
        title: "Blackmagic Film Gen 5",
        description: "Blackmagic Film Gen 5 and Wide Gamut footage into ACEScct",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-in-bmd-film5.ctf"),
    },
];

/// OpenFilm's 16 named camera/HDR profiles in the same order as its ColorDesk selector.
pub fn qicut_builtin_input_transform_catalog() -> &'static [QiCutBuiltinInputTransform] {
    QICUT_BUILTIN_INPUT_TRANSFORMS
}

/// Find an OpenFilm camera/HDR input transform by its stable profile ID.
pub fn qicut_builtin_input_transform(id: &str) -> Option<&'static QiCutBuiltinInputTransform> {
    QICUT_BUILTIN_INPUT_TRANSFORMS
        .iter()
        .find(|profile| profile.id == id)
}
