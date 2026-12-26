//! Reconhecimento do provedor a partir da API key.
//!
//! 1. Limpa a chave (espaços, aspas, caracteres invisíveis).
//! 2. Casa prefixos exclusivos (`sk-ant-`, `gsk_`, `AIza`…).
//! 3. Quando o formato é ambíguo (`sk-` puro, chave sem prefixo), devolve
//!    uma lista de candidatos para o probe HTTP desempatar.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefixGuess {
    pub provider: Option<String>,
    pub candidates: Vec<String>,
    pub exclusive: bool,
    pub note: String,
}

/// Remove sujeira comum de copiar/colar, sem alterar o miolo da chave.
pub fn sanitize_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_whitespace() || c == '\u{00a0}' || c == '\u{200b}' || c == '\u{200c}' || c == '\u{200d}' || c == '\u{feff}' {
            continue;
        }
        out.push(c);
    }
    let trimmed = out.trim_matches(|c| matches!(c, '"' | '\'' | '`' | '“' | '”' | '‘' | '’'));
    trimmed.to_string()
}

pub fn mask(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() <= 10 {
        return "•".repeat(chars.len().max(4));
    }
    let start: String = chars[..4].iter().collect();
    let end: String = chars[chars.len() - 4..].iter().collect();
    format!("{start}…{end}")
}

fn urlencoding_lite(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn secret_patterns() -> &'static [regex::Regex] {
    static PATTERNS: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"sk-ant-[A-Za-z0-9_\-]{6,}",
            r"sk-or-[A-Za-z0-9_\-]{6,}",
            r"sk-proj-[A-Za-z0-9_\-*]{6,}",
            r"sk-svcacct-[A-Za-z0-9_\-]{6,}",
            r"sk-[A-Za-z0-9_\-*]{12,}",
            r"AIza[A-Za-z0-9_\-]{10,}",
            r"AQ\.[A-Za-z0-9_\-]{10,}",
            r"gsk_[A-Za-z0-9_\-]{8,}",
            r"xai-[A-Za-z0-9_\-]{8,}",
            r"pplx-[A-Za-z0-9_\-]{8,}",
            r"csk-[A-Za-z0-9_\-]{8,}",
            r"fw_[A-Za-z0-9_\-]{8,}",
            r"nvapi-[A-Za-z0-9_\-]{8,}",
            r"hf_[A-Za-z0-9_\-]{8,}",
            r"tgp_v1_[A-Za-z0-9_\-]{8,}",
            r"tgo_v1_[A-Za-z0-9_\-]{8,}",
            r"(?i)bearer\s+[A-Za-z0-9_\-\.]{8,}",
            r"(?i)(?:api[_-]?key|x-api-key|key)=([^&\s]+)",
        ]
        .into_iter()
        .map(|p| regex::Regex::new(p).expect("padrão de chave"))
        .collect()
    })
}

/// Remove formatos conhecidos de API key, mesmo sem conhecer a chave atual.
pub fn scrub(text: &str) -> String {
    let mut out = text.to_string();
    for re in secret_patterns() {
        out = re.replace_all(&out, "[chave]").into_owned();
    }
    out
}

/// Tira a chave (e prefixos/sufixos longos dela) de qualquer texto mostrado ou gravado.
pub fn redact(text: &str, key: &str) -> String {
    let mut out = text.to_string();
    let key = key.trim();
    if !key.is_empty() {
        out = out.replace(key, "[chave]");
        let encoded = urlencoding_lite(key);
        if encoded != key {
            out = out.replace(&encoded, "[chave]");
        }
        let chars: Vec<char> = key.chars().collect();
        if chars.len() >= 8 {
            for n in (8..=chars.len()).rev() {
                let prefix: String = chars[..n].iter().collect();
                let suffix: String = chars[chars.len() - n..].iter().collect();
                out = out.replace(&prefix, "[chave]");
                if suffix != prefix {
                    out = out.replace(&suffix, "[chave]");
                }
            }
        }
    }
    scrub(&out)
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_alnum(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Palpite só pelo formato. `exclusive = true` quando o prefixo é de um provedor só.
pub fn guess_from_key(raw: &str) -> PrefixGuess {
    let key = sanitize_key(raw);
    let exclusive = |provider: &str, note: &str| PrefixGuess {
        provider: Some(provider.into()),
        candidates: vec![provider.into()],
        exclusive: true,
        note: note.into(),
    };
    let ambiguous = |candidates: &[&str], note: &str| PrefixGuess {
        provider: candidates.first().map(|s| (*s).to_string()),
        candidates: candidates.iter().map(|s| (*s).to_string()).collect(),
        exclusive: false,
        note: note.into(),
    };

    // Prefixos mais específicos primeiro.
    let rules: &[(&str, &str, &str)] = &[
        ("sk-ant-", "anthropic", "Prefixo exclusivo da Anthropic."),
        ("sk-or-", "openrouter", "Prefixo exclusivo do OpenRouter."),
        ("sk-proj-", "openai", "Prefixo de chave de projeto da OpenAI."),
        ("sk-svcacct-", "openai", "Prefixo de conta de serviço da OpenAI."),
        ("xai-", "xai", "Prefixo exclusivo da xAI."),
        ("gsk_", "groq", "Prefixo exclusivo da Groq."),
        ("pplx-", "perplexity", "Prefixo exclusivo da Perplexity."),
        ("csk-", "cerebras", "Prefixo exclusivo da Cerebras."),
        ("fw_", "fireworks", "Prefixo exclusivo da Fireworks."),
        ("nvapi-", "nvidia", "Prefixo exclusivo da NVIDIA."),
        ("hf_", "huggingface", "Prefixo exclusivo da Hugging Face."),
        ("tgp_v1_", "together", "Prefixo de chave de projeto da Together."),
        ("tgo_v1_", "together", "Prefixo de chave de organização da Together."),
        ("together-", "together", "Prefixo legado da Together."),
        ("tgr_", "together", "Prefixo legado da Together."),
        ("sk-cohere-", "cohere", "Prefixo da Cohere."),
        ("co_", "cohere", "Prefixo da Cohere."),
        ("AIza", "google", "Prefixo de chave de API do Google."),
        ("AQ.", "google", "Prefixo novo de chave do Gemini."),
    ];
    for (prefix, provider, note) in rules {
        if key.starts_with(prefix) {
            return exclusive(provider, note);
        }
    }

    if key.starts_with("sk-") {
        let rest = &key[3..];
        if rest.len() == 32 && is_hex(rest) {
            return ambiguous(
                &["deepseek", "openai", "moonshot", "siliconflow", "qwen"],
                "Formato sk- com 32 hex: comum na DeepSeek. O probe confirma o provedor.",
            );
        }
        return ambiguous(
            &["openai", "deepseek", "moonshot", "siliconflow", "qwen"],
            "Vários provedores usam sk-. O probe testa cada candidato até um aceitar a chave.",
        );
    }

    if key.len() == 64 && is_hex(&key) {
        return ambiguous(
            &["together", "deepseek"],
            "64 caracteres hexadecimais: Together legado ou formato parecido. O probe confirma.",
        );
    }

    if key.len() == 40 && is_alnum(&key) {
        return ambiguous(
            &["cohere", "mistral"],
            "40 caracteres sem prefixo: comum na Cohere. O probe confirma.",
        );
    }

    if key.len() == 32 && is_alnum(&key) {
        return ambiguous(
            &["mistral", "deepseek", "sambanova"],
            "32 caracteres sem prefixo: comum na Mistral. O probe confirma.",
        );
    }

    PrefixGuess {
        provider: None,
        candidates: vec![
            "openai".into(),
            "anthropic".into(),
            "google".into(),
            "mistral".into(),
            "deepseek".into(),
            "groq".into(),
            "xai".into(),
            "openrouter".into(),
            "together".into(),
            "cohere".into(),
            "perplexity".into(),
            "cerebras".into(),
            "fireworks".into(),
            "nvidia".into(),
            "huggingface".into(),
            "moonshot".into(),
            "siliconflow".into(),
            "sambanova".into(),
            "qwen".into(),
        ],
        exclusive: false,
        note: "Formato não reconhecido. O probe tenta os provedores suportados.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_prefixos_exclusivos() {
        assert_eq!(guess_from_key("sk-ant-api03-abc").provider.as_deref(), Some("anthropic"));
        assert_eq!(guess_from_key("sk-or-v1-abc").provider.as_deref(), Some("openrouter"));
        assert_eq!(guess_from_key("sk-proj-abc").provider.as_deref(), Some("openai"));
        assert_eq!(guess_from_key("AIzaSyAbc").provider.as_deref(), Some("google"));
        assert_eq!(guess_from_key("AQ.abc").provider.as_deref(), Some("google"));
        assert_eq!(guess_from_key("xai-abc").provider.as_deref(), Some("xai"));
        assert_eq!(guess_from_key("gsk_abc").provider.as_deref(), Some("groq"));
        assert_eq!(guess_from_key("pplx-abc").provider.as_deref(), Some("perplexity"));
        assert_eq!(guess_from_key("csk-abc").provider.as_deref(), Some("cerebras"));
        assert_eq!(guess_from_key("fw_abc").provider.as_deref(), Some("fireworks"));
        assert_eq!(guess_from_key("nvapi-abc").provider.as_deref(), Some("nvidia"));
        assert_eq!(guess_from_key("hf_abc").provider.as_deref(), Some("huggingface"));
        assert_eq!(guess_from_key("tgp_v1_abc").provider.as_deref(), Some("together"));
        assert!(guess_from_key("sk-ant-api03-abc").exclusive);
    }

    #[test]
    fn sk_puro_e_ambiguo() {
        let g = guess_from_key("sk-abcdefghijklmnopqrstuvwxyz123456");
        assert!(!g.exclusive);
        assert!(g.candidates.contains(&"openai".into()));
        assert!(g.candidates.contains(&"deepseek".into()));
    }

    #[test]
    fn deepseek_hex_prioriza_deepseek() {
        let g = guess_from_key("sk-0123456789abcdef0123456789abcdef");
        assert_eq!(g.candidates[0], "deepseek");
        assert!(!g.exclusive);
    }

    #[test]
    fn limpa_sujeira_de_colar() {
        let dirty = "  \"sk-ant-api03-xyz\" \n";
        assert_eq!(sanitize_key(dirty), "sk-ant-api03-xyz");
        let zw = "sk-ant-\u{200b}abc";
        assert_eq!(sanitize_key(zw), "sk-ant-abc");
    }

    #[test]
    fn mascara_nao_vaza_a_chave() {
        let m = mask("sk-ant-api03-SEGREDO-9xYz");
        assert_eq!(m, "sk-a…9xYz");
        assert!(!m.contains("SEGREDO"));
        assert_eq!(mask("curta"), "•••••");
    }

    #[test]
    fn redact_tira_a_chave_do_texto() {
        let key = "sk-ant-SECRETVALUE";
        let text = format!("falhou com {key} no header");
        let clean = redact(&text, key);
        assert!(!clean.contains(key));
        assert!(clean.contains("[chave]"));
    }

    #[test]
    fn redact_tira_chave_ecoada_pelo_provedor() {
        let key = "sk-proj-FULLSECRETKEYVALUE1234567890";
        let upstream = format!(
            r#"{{"error":{{"message":"Incorrect API key provided: {key}. You can find your API key at https://platform.openai.com/account/api-keys."}}}}"#
        );
        let clean = redact(&upstream, key);
        assert!(!clean.contains(key), "{clean}");
        assert!(!clean.contains("FULLSECRETKEYVALUE"), "{clean}");
        assert!(clean.contains("[chave]"));
    }

    #[test]
    fn scrub_tira_chave_mesmo_sem_conhecer_o_valor() {
        let leaked = "falhou com sk-ant-api03-VAZOUACHAVEINTEIRA123 e AIzaSyVAZOUOUTRA1234567890";
        let clean = scrub(leaked);
        assert!(!clean.contains("VAZOUACHAVEINTEIRA"));
        assert!(!clean.contains("AIzaSyVAZOUOUTRA"));
    }
}
