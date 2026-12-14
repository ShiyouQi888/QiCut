use qicut_services::QiCutServiceStore;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutLiveVoiceProvider {
    ElevenLabs,
    Cartesia,
    Inworld,
}

impl QiCutLiveVoiceProvider {
    pub(super) fn from_provider(provider: &str) -> Option<Self> {
        if provider.eq_ignore_ascii_case("elevenlabs") {
            Some(Self::ElevenLabs)
        } else if provider.eq_ignore_ascii_case("cartesia") {
            Some(Self::Cartesia)
        } else if provider.eq_ignore_ascii_case("inworld") {
            Some(Self::Inworld)
        } else {
            None
        }
    }

    pub(super) fn error_code(self) -> &'static str {
        match self {
            Self::ElevenLabs => "ELEVENLABS_VOICE_CATALOG_FAILED",
            Self::Cartesia => "CARTESIA_VOICE_CATALOG_FAILED",
            Self::Inworld => "INWORLD_VOICE_CATALOG_FAILED",
        }
    }

    pub(super) fn display_name(self) -> &'static str {
        match self {
            Self::ElevenLabs => "ElevenLabs",
            Self::Cartesia => "Cartesia",
            Self::Inworld => "Inworld",
        }
    }
}

pub(super) struct QiCutLiveVoiceCatalogQuery {
    pub provider: QiCutLiveVoiceProvider,
    pub service_id: String,
    pub model: Option<String>,
    pub language: Option<String>,
    pub gender: Option<String>,
    pub tag: Option<String>,
    pub search: Option<String>,
    pub offset: usize,
    pub limit: usize,
}

pub(super) fn qicut_call_live_voice_catalog(
    services: &QiCutServiceStore,
    query: QiCutLiveVoiceCatalogQuery,
) -> Result<Value, String> {
    match query.provider {
        QiCutLiveVoiceProvider::ElevenLabs => {
            super::qicut_elevenlabs_voice_catalog::qicut_elevenlabs_live_voice_catalog(
                services,
                &query.service_id,
                query.model.as_deref(),
                query.language.as_deref(),
                query.gender.as_deref(),
                query.tag.as_deref(),
                query.search.as_deref(),
                query.offset,
                query.limit,
            )
        }
        QiCutLiveVoiceProvider::Cartesia => {
            super::qicut_cartesia_voice_catalog::qicut_cartesia_live_voice_catalog(
                services,
                &query.service_id,
                query.model.as_deref(),
                query.language.as_deref(),
                query.gender.as_deref(),
                query.tag.as_deref(),
                query.search.as_deref(),
                query.offset,
                query.limit,
            )
        }
        QiCutLiveVoiceProvider::Inworld => {
            super::qicut_inworld_voice_catalog::qicut_inworld_live_voice_catalog(
                services,
                &query.service_id,
                query.model.as_deref(),
                query.language.as_deref(),
                query.gender.as_deref(),
                query.tag.as_deref(),
                query.search.as_deref(),
                query.offset,
                query.limit,
            )
        }
    }
}
