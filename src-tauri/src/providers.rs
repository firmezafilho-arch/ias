//! Catálogo dos provedores suportados: URL, formato da API e modelo de reserva.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKind {
    OpenAiCompat,
    Anthropic,
    Gemini,
    Cohere,
}

#[derive(Debug, Clone, Copy)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ApiKind,
    pub base_url: &'static str,
    pub fallback_model: &'static str,
}

pub const PROVIDERS: &[Provider] = &[
    Provider { id: "openai", name: "OpenAI (ChatGPT)", kind: ApiKind::OpenAiCompat, base_url: "https://api.openai.com/v1", fallback_model: "gpt-4o-mini" },
    Provider { id: "anthropic", name: "Anthropic (Claude)", kind: ApiKind::Anthropic, base_url: "https://api.anthropic.com", fallback_model: "claude-3-5-haiku-latest" },
    Provider { id: "google", name: "Google (Gemini)", kind: ApiKind::Gemini, base_url: "https://generativelanguage.googleapis.com/v1beta", fallback_model: "gemini-2.0-flash" },
    Provider { id: "xai", name: "xAI (Grok)", kind: ApiKind::OpenAiCompat, base_url: "https://api.x.ai/v1", fallback_model: "grok-2-latest" },
    Provider { id: "mistral", name: "Mistral", kind: ApiKind::OpenAiCompat, base_url: "https://api.mistral.ai/v1", fallback_model: "mistral-small-latest" },
    Provider { id: "groq", name: "Groq", kind: ApiKind::OpenAiCompat, base_url: "https://api.groq.com/openai/v1", fallback_model: "llama-3.1-8b-instant" },
    Provider { id: "deepseek", name: "DeepSeek", kind: ApiKind::OpenAiCompat, base_url: "https://api.deepseek.com/v1", fallback_model: "deepseek-chat" },
    Provider { id: "openrouter", name: "OpenRouter", kind: ApiKind::OpenAiCompat, base_url: "https://openrouter.ai/api/v1", fallback_model: "openai/gpt-4o-mini" },
    Provider { id: "together", name: "Together AI", kind: ApiKind::OpenAiCompat, base_url: "https://api.together.ai/v1", fallback_model: "meta-llama/Meta-Llama-3.1-8B-Instruct-Turbo" },
    Provider { id: "cohere", name: "Cohere", kind: ApiKind::Cohere, base_url: "https://api.cohere.com", fallback_model: "command-r7b-12-2024" },
    Provider { id: "perplexity", name: "Perplexity", kind: ApiKind::OpenAiCompat, base_url: "https://api.perplexity.ai", fallback_model: "sonar" },
    Provider { id: "cerebras", name: "Cerebras", kind: ApiKind::OpenAiCompat, base_url: "https://api.cerebras.ai/v1", fallback_model: "llama3.1-8b" },
    Provider { id: "fireworks", name: "Fireworks AI", kind: ApiKind::OpenAiCompat, base_url: "https://api.fireworks.ai/inference/v1", fallback_model: "accounts/fireworks/models/llama-v3p1-8b-instruct" },
    Provider { id: "nvidia", name: "NVIDIA NIM", kind: ApiKind::OpenAiCompat, base_url: "https://integrate.api.nvidia.com/v1", fallback_model: "meta/llama-3.1-8b-instruct" },
    Provider { id: "huggingface", name: "Hugging Face", kind: ApiKind::OpenAiCompat, base_url: "https://router.huggingface.co/v1", fallback_model: "meta-llama/Llama-3.1-8B-Instruct" },
    Provider { id: "moonshot", name: "Moonshot (Kimi)", kind: ApiKind::OpenAiCompat, base_url: "https://api.moonshot.ai/v1", fallback_model: "moonshot-v1-8k" },
    Provider { id: "siliconflow", name: "SiliconFlow", kind: ApiKind::OpenAiCompat, base_url: "https://api.siliconflow.com/v1", fallback_model: "Qwen/Qwen2.5-7B-Instruct" },
    Provider { id: "sambanova", name: "SambaNova", kind: ApiKind::OpenAiCompat, base_url: "https://api.sambanova.ai/v1", fallback_model: "Meta-Llama-3.1-8B-Instruct" },
    Provider { id: "qwen", name: "Qwen (DashScope)", kind: ApiKind::OpenAiCompat, base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", fallback_model: "qwen-turbo" },
];

pub fn by_id(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

pub fn display_name(id: &str) -> &'static str {
    by_id(id).map(|p| p.name).unwrap_or("Desconhecido")
}

/// Escolhe um modelo de conversa barato/rápido a partir da lista da API.
pub fn pick_model(ids: &[String], fallback: &str) -> String {
    let skip = |id: &str| {
        let l = id.to_lowercase();
        [
            "embed", "whisper", "tts", "dall-e", "moderation", "realtime", "audio",
            "transcribe", "image", "vision-preview", "sora", "imagen",
        ]
        .iter()
        .any(|s| l.contains(s))
    };
    let chat: Vec<&String> = ids.iter().filter(|id| !skip(id)).collect();
    let prefer = ["flash", "mini", "haiku", "small", "fast", "lite", "nano", "instant", "turbo", "8b"];
    for needle in prefer {
        if let Some(m) = chat.iter().find(|id| id.to_lowercase().contains(needle)) {
            return (*m).clone();
        }
    }
    chat.first().map(|s| (*s).clone()).unwrap_or_else(|| fallback.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_modelo_rapido() {
        let ids = vec![
            "text-embedding-3-small".into(),
            "gpt-4o".into(),
            "gpt-4o-mini".into(),
        ];
        assert_eq!(pick_model(&ids, "fallback"), "gpt-4o-mini");
    }

    #[test]
    fn catalogo_tem_os_principais() {
        for id in ["openai", "anthropic", "google", "xai", "mistral", "groq", "deepseek", "openrouter", "together", "cohere"] {
            assert!(by_id(id).is_some(), "{id}");
        }
    }
}
