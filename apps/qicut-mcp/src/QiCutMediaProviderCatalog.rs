//! Read-only catalog of the media provider workflows exposed by QiCut MCP.

use qicut_services::QiCutServiceSummary;
use serde_json::{Value, json};
use url::Url;

pub(super) fn qicut_media_provider_catalog(services: &[QiCutServiceSummary]) -> Value {
    let provider_service = |host: &str| {
        services
            .iter()
            .filter(|service| qicut_service_matches_https_origin(service, host))
            .map(|service| {
                json!({
                    "service_id": service.id,
                    "name": service.name,
                    "has_key": service.has_key
                })
            })
            .collect::<Vec<_>>()
    };
    let compatible_service_candidates = services
        .iter()
        .map(|service| {
            json!({
                "service_id": service.id,
                "name": service.name,
                "has_key": service.has_key
            })
        })
        .collect::<Vec<_>>();

    let providers = vec![
        json!({
            "id": "openfilm_library",
            "name": "OpenFilm built-in library",
            "media_kinds": ["audio", "image", "animated_sticker"],
            "actions": ["search", "browse", "preview", "take"],
            "tools": ["media.library_search", "media.library_browse", "media.library_preview", "media.library_take"],
            "configuration": {"required": false, "type": "built_in"},
            "may_contact_network": true,
            "may_incur_provider_costs": false,
            "notes": "Search and browse are local catalog reads. Taking a catalog item can download from OpenFilm's fixed HTTPS media origin."
        }),
        json!({
            "id": "qicut_cc0_sounds",
            "name": "QiCut CC0 sound effects",
            "media_kinds": ["audio"],
            "actions": ["search", "browse", "preview", "take"],
            "tools": ["media.library_search", "media.library_browse", "media.library_preview", "media.library_take"],
            "configuration": {"required": false, "type": "built_in"},
            "may_contact_network": false,
            "may_incur_provider_costs": false,
            "notes": "The CC0 sound set is packaged with QiCut and does not require a provider account."
        }),
        json!({
            "id": "local_media",
            "name": "Authorized local media",
            "media_kinds": ["audio", "image", "video"],
            "actions": ["search", "index", "probe", "preview"],
            "tools": ["media.search_local", "media.index_build", "media.index_search", "media.index_probe", "media.index_preview", "media.index_waveform"],
            "configuration": {"required": true, "type": "caller_supplied_local_directory"},
            "may_contact_network": false,
            "may_incur_provider_costs": false,
            "notes": "Search and index operations are local. The caller must explicitly select the search directory; linked-media reads require a previously authorized location."
        }),
        json!({
            "id": "brave_web_search",
            "name": "Brave Search",
            "media_kinds": ["web_page"],
            "actions": ["search"],
            "tools": ["media.brave_web_search"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.search.brave.com", "credential_header": "X-Subscription-Token", "matching_services": provider_service("api.search.brave.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_retries": false,
            "notes": "Searches at most three queries and returns up to eight bounded results per query. The provider does not fetch result pages; agent calls require explicit desktop approval."
        }),
        json!({
            "id": "keenable_web_search",
            "name": "Keenable web search and page extraction",
            "media_kinds": ["web_page"],
            "actions": ["search", "extract"],
            "tools": ["media.keenable_web_search", "media.keenable_web_extract"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.keenable.ai", "credential_header": "X-API-Key: {key}", "key_optional": true, "keyless_endpoint_suffix": "/public", "matching_services": provider_service("api.keenable.ai")},
            "may_contact_network": true,
            "may_incur_provider_costs": services.iter().any(|service| service.has_key && qicut_service_matches_https_origin(service, "api.keenable.ai")),
            "automatic_retries": false,
            "notes": "Uses only Keenable's fixed-origin API, never a browser. Keyless search/extract calls the public endpoint (1,000 requests/hour/address); a protected API key uses the keyed endpoint and may be billed. Search sends at most three queries and returns up to eight excerpts each. Extract asks Keenable to fetch up to three public HTTP/HTTPS pages; each result is limited to 20,000 characters and is returned in MCP content without changing project files."
        }),
        json!({
            "id": "tavily_web_search",
            "name": "Tavily",
            "media_kinds": ["web_page"],
            "actions": ["search", "extract"],
            "tools": ["media.tavily_web_search", "media.tavily_web_extract"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.tavily.com", "credential_header": "Authorization: Bearer {key}", "matching_services": provider_service("api.tavily.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_retries": false,
            "notes": "Search supports basic and advanced depth; extract returns bounded Markdown from up to three URLs. Calls do not fetch pages locally, change project files, or follow redirects; AI agent calls require explicit desktop approval."
        }),
        json!({
            "id": "public_web_fetch",
            "name": "Public web page reader",
            "media_kinds": ["web_page"],
            "actions": ["fetch", "save_project_copy"],
            "tools": ["media.web_fetch"],
            "configuration": {"required": false, "type": "no_credentials"},
            "may_contact_network": true,
            "may_incur_provider_costs": false,
            "automatic_retries": false,
            "ai_agent_approval_required": true,
            "notes": "Fetches at most three public HTTP/HTTPS pages directly, rejects private/reserved DNS targets, pins the validated public DNS answers, follows at most five revalidated redirects, and saves bounded script-free Markdown under assets/fetch."
        }),
        json!({
            "id": "pexels",
            "name": "Pexels",
            "media_kinds": ["image", "video"],
            "actions": ["search", "take"],
            "tools": ["media.search_remote", "media.take_remote", "media.pexels_photo_search", "media.pexels_photo_take", "media.pexels_video_search", "media.pexels_video_take"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.pexels.com", "matching_services": provider_service("api.pexels.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": false,
            "notes": "Search is read-only. The provider-neutral media.search_remote/media.take_remote tools are preferred; legacy provider-specific tools remain available. Taking a result re-queries its ID and downloads from a fixed Pexels CDN origin; attribution, license, and source page are recorded."
        }),
        json!({
            "id": "pixabay",
            "name": "Pixabay",
            "media_kinds": ["image", "video"],
            "actions": ["search", "take"],
            "tools": ["media.search_remote", "media.take_remote", "media.pixabay_photo_search", "media.pixabay_photo_take", "media.pixabay_video_search", "media.pixabay_video_take"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://pixabay.com", "matching_services": provider_service("pixabay.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": false,
            "notes": "Search is read-only and uses safe search. The provider-neutral media.search_remote/media.take_remote tools are preferred; take repeats the selected search and records the source page, license, and contributor attribution."
        }),
        json!({
            "id": "openverse",
            "name": "Openverse",
            "media_kinds": ["image"],
            "actions": ["search", "take"],
            "tools": ["media.search_remote", "media.take_remote"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.openverse.org", "credentials_required": false, "matching_services": provider_service("api.openverse.org")},
            "may_contact_network": true,
            "may_incur_provider_costs": false,
            "automatic_retries": false,
            "notes": "Anonymous image search is limited to 20 results per page. Taking a result repeats the same search, validates its UUID, downloads through the fixed Openverse image proxy without redirects, and records the source page, license URL, and supplied attribution."
        }),
        json!({
            "id": "volcengine_seedream_image",
            "name": "Volcengine Seedream image generation",
            "media_kinds": ["image"],
            "actions": ["list_models", "generate"],
            "tools": ["media.volcengine_image_models", "media.volcengine_image_generate", "canvas.generate_image"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://ark.cn-beijing.volces.com", "matching_services": provider_service("ark.cn-beijing.volces.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "ai_agent_approval_required": true,
            "notes": "Seedream 5.5 supports PNG at eight ratios and 1K/2K, transparent backgrounds, and up to ten registered image references within an 8 MiB combined inline limit. The synchronous one-shot tool requires explicit QiCut desktop approval for AI-agent calls; after an ambiguous failure, inspect provider usage before retrying."
        }),
        json!({
            "id": "volcengine_seedance_video",
            "name": "Volcengine Seedance video generation",
            "media_kinds": ["video"],
            "actions": ["list_models", "submit", "check_status", "take"],
            "tools": ["media.volcengine_video_models", "media.volcengine_video_submit", "media.volcengine_video_jobs", "media.volcengine_video_status", "media.volcengine_video_take"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://ark.cn-beijing.volces.com", "matching_services": provider_service("ark.cn-beijing.volces.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "ai_agent_approval_required": true,
            "notes": "Seedance 2.0/Fast/Mini and 2.5/2.5 Flash support registered image frames/references under model-specific duration, count, ratio, and resolution limits. Reference audio/video is unavailable without a public relay. The project journal persists a reservation before submission; matching operation IDs never submit again, and signed MP4 files are downloaded without forwarding credentials from HTTPS Volcengine storage hosts."
        }),
        json!({
            "id": "openai_image",
            "name": "OpenAI GPT Image generation and editing",
            "media_kinds": ["image"],
            "actions": ["list_models", "generate", "edit"],
            "tools": ["media.openai_image_models", "media.openai_image_generate", "canvas.generate_image"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.openai.com", "matching_services": provider_service("api.openai.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "The offline model catalog lists four OpenFilm-aligned GPT Image 2.5/2.6 models and their output formats. PNG generation supports registered image references, one PNG mask or markup guide, eight aspect ratios, 1K/2K/4K sizing, quality, and transparency. GPT Image 2.6 supports bounded 2-16-frame GIF output at 20-2000 ms per frame and prompt-only SVG output using a sanitized static vector subset; a 2.5 selection falls back to 2.6 Flare with a provider note, and GIF masks are unsupported. Durable recovery of ambiguous one-shot calls is not included."
        }),
        json!({
            "id": "openai_speech",
            "name": "OpenAI Whisper transcription",
            "media_kinds": ["audio"],
            "actions": ["transcribe"],
            "tools": ["media.openai_asr_models", "audio.transcribe"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.openai.com", "matching_services": provider_service("api.openai.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses the fixed whisper-1 model and /v1/audio/transcriptions endpoint, verbose_json response, and provider word timestamps. Prepared mono 16 kHz MP3 uploads are limited to 25 MiB. Optional language and prompt hints are supported; endpoint overrides and automatic retries are disabled."
        }),
        json!({
            "id": "openai_caption_translation",
            "name": "OpenAI subtitle translation",
            "media_kinds": ["captions"],
            "actions": ["translate"],
            "tools": ["caption.translate_models", "caption.translate"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.openai.com", "matching_services": provider_service("api.openai.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses one of three pinned OpenAI Responses models at fixed /v1/responses with strict JSON-schema output; translated cue IDs and inline WebVTT tags are revalidated before the new track is committed."
        }),
        json!({
            "id": "google_gemini_image",
            "name": "Google Gemini image generation",
            "media_kinds": ["image"],
            "actions": ["list_models", "generate"],
            "tools": ["media.google_image_models", "media.google_image_generate", "canvas.generate_image"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://generativelanguage.googleapis.com", "matching_services": provider_service("generativelanguage.googleapis.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Generation is a synchronous provider request. Inspect the model catalog and confirm the user's provider cost policy before submitting."
        }),
        json!({
            "id": "google_gemini_video",
            "name": "Google Gemini video generation",
            "media_kinds": ["video"],
            "actions": ["list_models", "generate", "import"],
            "tools": ["media.google_video_models", "media.google_video_generate", "canvas.generate_video"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://generativelanguage.googleapis.com", "matching_services": provider_service("generativelanguage.googleapis.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Generation is a synchronous one-shot request. Registered media references and model constraints are reported by the model catalog. Canvas video briefs can use this provider through canvas.generate_video."
        }),
        json!({
            "id": "elevenlabs",
            "name": "ElevenLabs speech, music, and sound effects",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "list_voice_clones", "create_voice_clone", "delete_voice_clone", "synthesize_speech", "generate_music", "generate_sound_effect"],
            "tools": ["audio.voice_catalog", "audio.voice_clone_list", "audio.voice_clone_create", "audio.voice_clone_delete", "audio.synthesize", "audio.generate", "canvas.generate_speech", "canvas.generate_audio"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.elevenlabs.io", "matching_services": provider_service("api.elevenlabs.io")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Live voices and owned cloned voices are discoverable through audio.voice_catalog and audio.voice_clone_list. Clone creation requires consent_confirmed=true after explicit user confirmation of permission to clone and use the voice, then uploads a registered audio sample (5-180 seconds, mono 24 kHz PCM WAV) to the exact-origin service; it may require an eligible paid plan and stores an external account voice. Delete verifies ownership. audio.generate creates music or sound effects with music_v2_5/music_v2/eleven_text_to_sound_v3 through a durable project reservation, exact-origin xi-api-key request, bounded MP3 validation, and provenance import; ambiguous one-shot requests are never resubmitted."
        }),
        json!({
            "id": "inworld",
            "name": "Inworld speech synthesis",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "list_voice_clones", "create_voice_clone", "delete_voice_clone", "synthesize_speech"],
            "tools": ["audio.voice_catalog", "audio.voice_clone_list", "audio.voice_clone_create", "audio.voice_clone_delete", "audio.synthesize", "canvas.generate_speech"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.inworld.ai", "matching_services": provider_service("api.inworld.ai")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Live voices and owned IVC clones are discoverable through audio.voice_catalog and audio.voice_clone_list. audio.voice_clone_create requires consent_confirmed=true after explicit user confirmation of permission to clone and use the voice, then uploads a registered audio sample (first 30 seconds maximum after mono 24 kHz conversion) and creates an external clone; audio.voice_clone_delete verifies clone ownership and permanently deletes it. Clone operations use protected Basic credentials, the exact Inworld origin, and no automatic retry."
        }),
        json!({
            "id": "cartesia",
            "name": "Cartesia speech synthesis",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "synthesize_speech"],
            "tools": ["audio.voice_catalog", "audio.synthesize"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.cartesia.ai", "matching_services": provider_service("api.cartesia.ai")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Live voices are discoverable through audio.voice_catalog with this exact-origin service. The sonic-3.6 adapter returns bounded PCM audio and may include word timings."
        }),
        json!({
            "id": "doubao",
            "name": "Doubao speech, music, and sound effects",
            "media_kinds": ["audio"],
            "actions": ["synthesize_speech", "generate_music", "generate_sound_effect"],
            "tools": ["audio.synthesize", "audio.generate", "canvas.generate_audio"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://openspeech.bytedance.com", "matching_services": provider_service("openspeech.bytedance.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Speech uses seed-tts-2.0; the seed-podcast model creates two-speaker dialogue from bounded line-by-line scripts and the bundled catalog's two Doubao Podcast voice pairs. Dialogue returns WAV with per-turn speaker and timing metadata. Standalone audio.generate and Canvas music/sound effects use seed-audio-1.0; request IDs are stable per operation, X-Api-Key stays on the exact origin, decoded MP3 output is size-limited and probed, and ambiguous synchronous requests are never resubmitted."
        }),
        json!({
            "id": "fal",
            "name": "Fal image, video, music, and sound-effect generation",
            "media_kinds": ["image", "audio", "video"],
            "actions": ["list_models", "generate_image", "generate_video", "check_status", "take", "generate_music", "generate_sound_effect"],
            "tools": ["media.fal_image_models", "media.fal_image_submit", "media.fal_image_jobs", "media.fal_image_status", "media.fal_image_take", "media.fal_video_models", "media.fal_video_submit", "media.fal_video_jobs", "media.fal_video_status", "media.fal_video_take", "audio.generate", "canvas.generate_image", "canvas.generate_video", "canvas.generate_audio"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://queue.fal.run", "matching_services": provider_service("queue.fal.run")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Images use FLUX.2 Pro and Max for prompt-only PNG output at 1K/2K in eight aspect ratios; no references, masks, or transparency. Image and video queue submissions are checkpointed before dispatch and resume without duplicate paid submissions. Video supports the pinned Seedance 2.0/Fast and Kling 3.0 Pro/Standard generation models, Seedance voice references, Kling O3/Luma/MiniMax clip-to-clip editing, OmniHuman/Kling Avatar talking-picture, and Sync-3 lip-sync. Source video/audio/picture inputs must be registered project assets and are read through bounded inline data URIs; model-specific duration/image rules appear in media.fal_video_models. Canvas video briefs currently expose the Seedance/Kling generation models only. Audio uses Stable Audio 2.5 for 1-190 second music/effects or Lyria 2 for fixed 30 second music through both standalone audio.generate and Canvas briefs; Fal audio jobs are checkpointed and resumed without duplicate paid submissions. Results download from allowlisted Fal storage without forwarding the API key."
        }),
        json!({
            "id": "azure_speech",
            "name": "Microsoft Azure Speech synthesis",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "synthesize_speech"],
            "tools": ["audio.voice_catalog", "audio.synthesize", "canvas.generate_speech"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin_pattern": "https://<region>.tts.speech.microsoft.com", "credential_header": "ocp-apim-subscription-key: {key}", "matching_services": services.iter().filter(|service| qicut_service_matches_azure_origin(service)).map(|service| json!({"service_id": service.id, "name": service.name, "has_key": service.has_key})).collect::<Vec<_>>()},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Voice discovery queries the configured regional Azure account live. Synthesis selects a voice directly, returns bounded 24 kHz mono PCM WAV, has no word timings, and does not use a model ID."
        }),
        json!({
            "id": "google_gemini_asr",
            "name": "Google Gemini transcription",
            "media_kinds": ["audio"],
            "actions": ["list_models", "transcribe"],
            "tools": ["media.google_asr_models", "audio.transcribe"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://generativelanguage.googleapis.com", "matching_services": provider_service("generativelanguage.googleapis.com"), "credential_header": "x-goog-api-key: {key}"},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uploads the normalized audio as a temporary Google Files API object, calls the fixed Gemini Interactions endpoint once for verbatim word timings, and best-effort deletes the temporary file after parsing."
        }),
        json!({
            "id": "google_gemini_speech",
            "name": "Google Gemini speech synthesis",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "synthesize_speech"],
            "tools": ["audio.voice_catalog", "audio.synthesize"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://generativelanguage.googleapis.com", "matching_services": provider_service("generativelanguage.googleapis.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses the pinned Gemini TTS model and 30-voice snapshot; the catalog does not check account access."
        }),
        json!({
            "id": "google_gemini_translation",
            "name": "Google Gemini subtitle translation",
            "media_kinds": ["captions"],
            "actions": ["translate"],
            "tools": ["caption.translate_models", "caption.translate"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://generativelanguage.googleapis.com", "matching_services": provider_service("generativelanguage.googleapis.com"), "credential_header": "x-goog-api-key: {key}"},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses one of three pinned Gemini models at the fixed generateContent endpoint with JSON response mode; QiCut validates cue IDs and preserves inline WebVTT tags before committing the translated track."
        }),
        json!({
            "id": "groq_speech",
            "name": "Groq Whisper and Orpheus speech",
            "media_kinds": ["audio"],
            "actions": ["transcribe", "synthesize_speech", "list_voices"],
            "tools": ["audio.transcribe", "audio.synthesize", "audio.voice_catalog", "canvas.generate_speech"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://api.groq.com", "credential_header": "Authorization: Bearer {key}", "matching_services": provider_service("api.groq.com")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Whisper uses whisper-large-v3-turbo or whisper-large-v3 with verbose word timestamps and a 100 MiB normalized audio limit. Orpheus uses English or Saudi Arabic models, twelve bundled voices, WAV output, and a 200-character text limit; Canvas speech briefs use the same fixed-origin adapter."
        }),
        json!({
            "id": "mimo_tts",
            "name": "Xiaomi MiMo speech synthesis",
            "media_kinds": ["audio"],
            "actions": ["list_voices", "synthesize_speech"],
            "tools": ["audio.voice_catalog", "audio.synthesize"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origins": ["https://api.xiaomimimo.com", "https://token-plan-cn.xiaomimimo.com"], "matching_services": services.iter().filter(|service| qicut_service_matches_https_origin(service, "api.xiaomimimo.com") || qicut_service_matches_https_origin(service, "token-plan-cn.xiaomimimo.com")).map(|service| json!({"service_id": service.id, "name": service.name, "has_key": service.has_key})).collect::<Vec<_>>()},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses the fixed mimo-v2.5-tts model, a bundled nine-voice snapshot, and a single WAV request to the configured official HTTPS origin. No live account discovery or word timings are available."
        }),
        json!({
            "id": "mimo_asr",
            "name": "Xiaomi MiMo speech recognition",
            "media_kinds": ["audio"],
            "actions": ["transcribe"],
            "tools": ["audio.transcribe"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origins": ["https://api.xiaomimimo.com", "https://token-plan-cn.xiaomimimo.com"], "matching_services": services.iter().filter(|service| qicut_service_matches_https_origin(service, "api.xiaomimimo.com") || qicut_service_matches_https_origin(service, "token-plan-cn.xiaomimimo.com")).map(|service| json!({"service_id": service.id, "name": service.name, "has_key": service.has_key})).collect::<Vec<_>>()},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses mimo-v2.5-asr, sequential silence-bounded audio/mpeg chunks up to 30 seconds when FFmpeg can split the prepared file, and approximate character-spread word timings. If pause-based splitting is unavailable or chunk extraction fails, one bounded full-file request is used and reported. Language and prompt hints are ignored; a later-chunk failure may follow billable completed chunks."
        }),
        json!({
            "id": "openrouter_image",
            "name": "OpenRouter image generation",
            "media_kinds": ["image"],
            "actions": ["list_models", "generate"],
            "tools": ["media.openrouter_image_models", "media.openrouter_image_generate", "canvas.generate_image"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://openrouter.ai", "matching_services": provider_service("openrouter.ai")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Uses a pinned OpenFilm-aligned image model snapshot and registered project image references. Generation is a synchronous one-shot request; outputs are verified before import and no automatic retry occurs. Masks and markup are unsupported."
        }),
        json!({
            "id": "openrouter_video",
            "name": "OpenRouter video generation",
            "media_kinds": ["video"],
            "actions": ["list_models", "submit", "check_status", "take"],
            "tools": ["media.openrouter_video_models", "media.openrouter_video_submit", "media.openrouter_video_jobs", "media.openrouter_video_status", "media.openrouter_video_take", "canvas.generate_video"],
            "configuration": {"required": true, "type": "configured_qicut_service", "https_origin": "https://openrouter.ai", "matching_services": provider_service("openrouter.ai")},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Submit may incur provider cost. The task journal supports status checks and recovery; inspect the existing job before considering another submission. Canvas video briefs can use this provider through canvas.generate_video."
        }),
        json!({
            "id": "openai_compatible_services",
            "name": "Configured OpenAI-compatible services",
            "media_kinds": ["image", "audio", "video", "text"],
            "actions": ["list_models", "generate", "transcribe", "translate", "call"],
            "tools": ["service.models", "service.call", "image.generate", "canvas.generate_image", "canvas.generate_speech", "audio.synthesize", "audio.transcribe", "caption.translate"],
            "configuration": {"required": true, "type": "user_configured_service", "service_candidates": compatible_service_candidates},
            "may_contact_network": true,
            "may_incur_provider_costs": true,
            "automatic_submit_retry": false,
            "notes": "Service candidates are not assumed to be OpenAI-compatible: use service.models to verify support. service.call may import media returned by a configured endpoint."
        }),
    ];

    json!({
        "schema_version": "qicut.media-provider-catalog.v1",
        "provider_count": providers.len(),
        "configured_service_count": services.len(),
        "credential_values_included": false,
        "network_requests_made": false,
        "generation_cost_approval": {
            "required_input": "cost_approved_by_user",
            "live_price_estimate": false,
            "exact_user_approval_required": true,
            "false_blocks_new_submission": true,
            "completed_canvas_output_retrieval_requires_approval": false,
            "canvas_tools": ["canvas.generate_image", "canvas.generate_speech", "canvas.generate_audio"],
            "standalone_tools": ["image.generate", "audio.synthesize", "media.openai_image_generate", "media.google_image_generate", "media.volcengine_image_generate", "media.openrouter_image_generate", "media.fal_image_submit"],
            "matching_fal_image_audio_jobs_resume_without_resubmission": true
        },
        "providers": providers,
        "limitations": [
            "This catalog describes QiCut's implemented MCP workflows; it is not the full OpenFilm provider registry.",
            "Other provider-specific media search, model families, public reference-media relay, and durable submit-resume or cross-provider cost-estimate workflows remain unavailable."
        ]
    })
}

fn qicut_service_matches_azure_origin(service: &QiCutServiceSummary) -> bool {
    let Ok(url) = Url::parse(&service.base_url) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let region = host.strip_suffix(".tts.speech.microsoft.com");
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && region.is_some_and(|region| {
            !region.is_empty()
                && region.len() <= 32
                && region
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}
fn qicut_service_matches_https_origin(service: &QiCutServiceSummary, expected_host: &str) -> bool {
    let Ok(url) = Url::parse(&service.base_url) else {
        return false;
    };
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case(expected_host))
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}
