use base64::Engine as _;
use gpui::{Context, EventEmitter};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    OpenRouter,
    Claude,
    OpenAi,
    Gemini,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::OpenRouter,
        Provider::Claude,
        Provider::OpenAi,
        Provider::Gemini,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Provider::OpenRouter => "OpenRouter",
            Provider::Claude => "Claude",
            Provider::OpenAi => "OpenAI",
            Provider::Gemini => "Gemini",
        }
    }

    pub fn key_placeholder(self) -> &'static str {
        match self {
            Provider::OpenRouter => "sk-or-v1-...",
            Provider::Claude => "sk-ant-...",
            Provider::OpenAi => "sk-...",
            Provider::Gemini => "AIza...",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Provider::OpenRouter => "anthropic/claude-sonnet-4",
            Provider::Claude => "claude-sonnet-4-5",
            Provider::OpenAi => "gpt-4.1",
            Provider::Gemini => "gemini-2.5-flash",
        }
    }

    pub fn curated_models(self) -> &'static [ModelOption] {
        match self {
            Provider::OpenRouter => CURATED_OPENROUTER_MODELS,
            Provider::Claude => CURATED_CLAUDE_MODELS,
            Provider::OpenAi => CURATED_OPENAI_MODELS,
            Provider::Gemini => CURATED_GEMINI_MODELS,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModelOption {
    pub id: &'static str,
    pub label: &'static str,
    pub family: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub label: String,
    pub family: String,
}

impl From<&ModelOption> for CatalogModel {
    fn from(m: &ModelOption) -> Self {
        Self {
            id: m.id.to_string(),
            label: m.label.to_string(),
            family: m.family.to_string(),
        }
    }
}

pub const CURATED_CLAUDE_MODELS: &[ModelOption] = &[
    ModelOption { id: "claude-sonnet-4-5", label: "Claude Sonnet 4.5", family: "anthropic" },
    ModelOption { id: "claude-opus-4-1", label: "Claude Opus 4.1", family: "anthropic" },
    ModelOption { id: "claude-sonnet-4-0", label: "Claude Sonnet 4", family: "anthropic" },
    ModelOption { id: "claude-3-7-sonnet-latest", label: "Claude 3.7 Sonnet", family: "anthropic" },
    ModelOption { id: "claude-3-5-haiku-latest", label: "Claude 3.5 Haiku", family: "anthropic" },
];

pub const CURATED_OPENAI_MODELS: &[ModelOption] = &[
    ModelOption { id: "gpt-4.1", label: "GPT-4.1", family: "openai" },
    ModelOption { id: "gpt-4.1-mini", label: "GPT-4.1 Mini", family: "openai" },
    ModelOption { id: "gpt-4o", label: "GPT-4o", family: "openai" },
    ModelOption { id: "gpt-4o-mini", label: "GPT-4o Mini", family: "openai" },
    ModelOption { id: "o3-mini", label: "o3-mini", family: "openai" },
];

pub const CURATED_GEMINI_MODELS: &[ModelOption] = &[
    ModelOption { id: "gemini-2.5-flash", label: "Gemini 2.5 Flash", family: "google" },
    ModelOption { id: "gemini-2.5-pro", label: "Gemini 2.5 Pro", family: "google" },
    ModelOption { id: "gemini-2.0-flash", label: "Gemini 2.0 Flash", family: "google" },
    ModelOption { id: "gemini-1.5-pro", label: "Gemini 1.5 Pro", family: "google" },
];

pub const CURATED_OPENROUTER_MODELS: &[ModelOption] = &[
    ModelOption { id: "anthropic/claude-sonnet-4", label: "Claude Sonnet 4", family: "anthropic" },
    ModelOption { id: "anthropic/claude-3.7-sonnet", label: "Claude 3.7 Sonnet", family: "anthropic" },
    ModelOption { id: "anthropic/claude-3.5-haiku", label: "Claude 3.5 Haiku", family: "anthropic" },
    ModelOption { id: "openai/gpt-4.1", label: "GPT-4.1", family: "openai" },
    ModelOption { id: "openai/gpt-4.1-mini", label: "GPT-4.1 Mini", family: "openai" },
    ModelOption { id: "openai/gpt-4o", label: "GPT-4o", family: "openai" },
    ModelOption { id: "google/gemini-2.5-pro", label: "Gemini 2.5 Pro", family: "google" },
    ModelOption { id: "google/gemini-2.5-flash", label: "Gemini 2.5 Flash", family: "google" },
    ModelOption { id: "deepseek/deepseek-chat-v3-0324", label: "DeepSeek V3", family: "deepseek" },
    ModelOption { id: "deepseek/deepseek-r1", label: "DeepSeek R1", family: "deepseek" },
    ModelOption { id: "meta-llama/llama-3.3-70b-instruct", label: "Llama 3.3 70B Instruct", family: "meta-llama" },
    ModelOption { id: "mistralai/mistral-large-2411", label: "Mistral Large", family: "mistralai" },
    ModelOption { id: "qwen/qwen-2.5-72b-instruct", label: "Qwen 2.5 72B Instruct", family: "qwen" },
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderSettings {
    pub api_key: String,
    pub selected_model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaleFlareRoute {
    Classic,
    Planned,
}

impl Default for TaleFlareRoute {
    fn default() -> Self {
        Self::Classic
    }
}

impl TaleFlareRoute {
    pub fn as_cli_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Planned => "planned",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Planned => "Planned",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaleFlareSettings {
    #[serde(default = "default_tf_exe_path")]
    pub exe_path: String,
    #[serde(default)]
    pub route: TaleFlareRoute,
    #[serde(default)]
    pub writer_model: String,
    #[serde(default)]
    pub planner_model: String,
    #[serde(default)]
    pub brief_audience: String,
    #[serde(default)]
    pub brief_goal: String,
    #[serde(default)]
    pub brief_tone: String,
    #[serde(default)]
    pub brief_facts: String,
}

pub fn default_tf_exe_path() -> String {
    r"C:\storymaker\target\release\tf.exe".to_string()
}

impl Default for TaleFlareSettings {
    fn default() -> Self {
        Self {
            exe_path: default_tf_exe_path(),
            route: TaleFlareRoute::Classic,
            writer_model: String::new(),
            planner_model: String::new(),
            brief_audience: String::new(),
            brief_goal: String::new(),
            brief_tone: String::new(),
            brief_facts: String::new(),
        }
    }
}

impl TaleFlareSettings {
    pub fn exe_exists(&self) -> bool {
        let p = self.exe_path.trim();
        !p.is_empty() && std::path::Path::new(p).is_file()
    }

    pub fn build_brief_markdown(&self) -> Option<String> {
        let mut sections = Vec::new();
        let pairs = [
            ("## Audience", self.brief_audience.trim()),
            ("## Goal and call to action", self.brief_goal.trim()),
            ("## Tone", self.brief_tone.trim()),
            ("## Facts sheet", self.brief_facts.trim()),
        ];
        for (heading, body) in pairs {
            if !body.is_empty() {
                sections.push(format!("{heading}\n\n{body}"));
            }
        }
        if sections.is_empty() {
            None
        } else {
            Some(sections.join("\n\n") + "\n")
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppSettings {
    pub active_provider: Provider,
    pub providers: HashMap<Provider, ProviderSettings>,
    pub openrouter_catalog: Vec<CatalogModel>,
    pub provider_models: HashMap<Provider, Vec<CatalogModel>>,
    pub taleflare: TaleFlareSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut providers = HashMap::new();
        for p in Provider::ALL {
            providers.insert(
                p,
                ProviderSettings {
                    api_key: String::new(),
                    selected_model: p.default_model().to_string(),
                },
            );
        }
        Self {
            active_provider: Provider::OpenRouter,
            providers,
            openrouter_catalog: CURATED_OPENROUTER_MODELS.iter().map(Into::into).collect(),
            provider_models: HashMap::new(),
            taleflare: TaleFlareSettings::default(),
        }
    }
}

impl AppSettings {
    pub fn provider(&self, provider: Provider) -> ProviderSettings {
        self.providers
            .get(&provider)
            .cloned()
            .unwrap_or_else(|| ProviderSettings {
                api_key: String::new(),
                selected_model: provider.default_model().to_string(),
            })
    }

    pub fn has_key(&self, provider: Provider) -> bool {
        self.providers
            .get(&provider)
            .is_some_and(|p| !p.api_key.trim().is_empty())
    }

    pub fn has_any_api_key(&self) -> bool {
        Provider::ALL.iter().any(|&p| self.has_key(p))
    }

    /// Returns the active provider & settings if configured; otherwise falls back to the first
    /// provider with a saved API key.
    pub fn resolved_active(&self) -> Option<(Provider, ProviderSettings)> {
        if self.has_key(self.active_provider) {
            return Some((self.active_provider, self.provider(self.active_provider)));
        }
        for p in Provider::ALL {
            if self.has_key(p) {
                return Some((p, self.provider(p)));
            }
        }
        None
    }

    pub fn models_for_provider(&self, provider: Provider) -> Vec<CatalogModel> {
        if provider == Provider::OpenRouter {
            if self.openrouter_catalog.is_empty() {
                return CURATED_OPENROUTER_MODELS.iter().map(Into::into).collect();
            }
            return self.openrouter_catalog.clone();
        }
        if let Some(cached) = self.provider_models.get(&provider)
            && !cached.is_empty()
        {
            return cached.clone();
        }
        provider.curated_models().iter().map(Into::into).collect()
    }
}

#[derive(Serialize, Deserialize)]
struct DiskProviderSettings {
    #[serde(default)]
    encrypted_key: String,
    #[serde(default)]
    selected_model: String,
}

#[derive(Serialize, Deserialize)]
struct DiskSettings {
    active_provider: Provider,
    #[serde(default)]
    providers: HashMap<Provider, DiskProviderSettings>,
    #[serde(default)]
    openrouter_catalog: Vec<CatalogModel>,
    #[serde(default)]
    taleflare: TaleFlareSettings,
}

pub fn settings_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("SimpleMD")
}

pub fn settings_file_path() -> PathBuf {
    settings_dir().join("settings.json")
}

pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    let Ok(disk) = serde_json::from_str::<DiskSettings>(&raw) else {
        return AppSettings::default();
    };

    let mut settings = AppSettings {
        active_provider: disk.active_provider,
        ..Default::default()
    };

    for p in Provider::ALL {
        if let Some(dp) = disk.providers.get(&p) {
            let api_key = if dp.encrypted_key.is_empty() {
                String::new()
            } else {
                decrypt_secret(&dp.encrypted_key).unwrap_or_default()
            };
            let selected_model = if dp.selected_model.trim().is_empty() {
                p.default_model().to_string()
            } else {
                dp.selected_model.clone()
            };
            settings.providers.insert(
                p,
                ProviderSettings {
                    api_key,
                    selected_model,
                },
            );
        }
    }

    if !disk.openrouter_catalog.is_empty() {
        settings.openrouter_catalog = disk.openrouter_catalog;
    }
    settings.taleflare = disk.taleflare;

    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let dir = settings_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create settings directory: {e}"))?;

    let mut disk_providers = HashMap::new();
    for p in Provider::ALL {
        let ps = settings.provider(p);
        let key_trimmed = ps.api_key.trim();
        let encrypted_key = if key_trimmed.is_empty() {
            String::new()
        } else {
            encrypt_secret(key_trimmed)?
        };
        let selected_model = if ps.selected_model.trim().is_empty() {
            p.default_model().to_string()
        } else {
            ps.selected_model.trim().to_string()
        };
        disk_providers.insert(
            p,
            DiskProviderSettings {
                encrypted_key,
                selected_model,
            },
        );
    }

    let disk = DiskSettings {
        active_provider: settings.active_provider,
        providers: disk_providers,
        openrouter_catalog: settings.openrouter_catalog.clone(),
        taleflare: settings.taleflare.clone(),
    };

    let json = serde_json::to_string_pretty(&disk)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    let path = settings_file_path();
    fs::write(&path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

// --- Windows DPAPI Secret Encryption ---

#[cfg(windows)]
pub fn encrypt_secret(plaintext: &str) -> Result<String, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    use windows::core::PCWSTR;

    let mut input_bytes = plaintext.as_bytes().to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: input_bytes.len() as u32,
        pbData: input_bytes.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptProtectData(
            &in_blob,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("Windows DPAPI encryption failed: {e}"))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let encoded = base64::engine::general_purpose::STANDARD.encode(slice);
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast())));
        Ok(format!("dpapi:{encoded}"))
    }
}

#[cfg(windows)]
pub fn decrypt_secret(encoded: &str) -> Result<String, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let b64 = encoded.strip_prefix("dpapi:").unwrap_or(encoded);
    let mut cipher_bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Invalid encrypted key encoding: {e}"))?;

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher_bytes.len() as u32,
        pbData: cipher_bytes.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("Windows DPAPI decryption failed: {e}"))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let result = String::from_utf8(slice.to_vec())
            .map_err(|e| format!("Decrypted key is not valid UTF-8: {e}"));
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast())));
        result
    }
}

#[cfg(not(windows))]
pub fn encrypt_secret(plaintext: &str) -> Result<String, String> {
    Ok(format!(
        "b64:{}",
        base64::engine::general_purpose::STANDARD.encode(plaintext.as_bytes())
    ))
}

#[cfg(not(windows))]
pub fn decrypt_secret(encoded: &str) -> Result<String, String> {
    let b64 = encoded.strip_prefix("b64:").unwrap_or(encoded);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Invalid key encoding: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8: {e}"))
}

// --- Shared reactive GPUI entity ---

#[derive(Clone, Debug)]
pub struct SettingsChanged;

pub struct SettingsModel {
    pub settings: AppSettings,
}

impl EventEmitter<SettingsChanged> for SettingsModel {}

impl SettingsModel {
    pub fn load() -> Self {
        Self {
            settings: load_settings(),
        }
    }

    pub fn update_and_save(
        &mut self,
        new_settings: AppSettings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        save_settings(&new_settings)?;
        self.settings = new_settings;
        cx.emit(SettingsChanged);
        cx.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_encrypts_and_decrypts() {
        let secret = "sk-test-example-key-12345";
        let encrypted = encrypt_secret(secret).expect("encrypt should succeed");
        assert_ne!(encrypted, secret);
        assert!(!encrypted.contains(secret));
        let decrypted = decrypt_secret(&encrypted).expect("decrypt should succeed");
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn resolved_active_falls_back_to_first_configured_provider() {
        let mut s = AppSettings::default();
        assert!(!s.has_any_api_key());
        assert!(s.resolved_active().is_none());

        s.active_provider = Provider::OpenRouter;
        s.providers.get_mut(&Provider::Gemini).unwrap().api_key = "AIza-fake".into();
        assert!(s.has_any_api_key());
        let (p, cfg) = s.resolved_active().unwrap();
        assert_eq!(p, Provider::Gemini);
        assert_eq!(cfg.api_key, "AIza-fake");
    }

    #[test]
    fn taleflare_brief_builder_includes_non_empty_sections() {
        let mut tf = TaleFlareSettings::default();
        assert!(tf.build_brief_markdown().is_none());

        tf.brief_audience = "Engineering leaders".into();
        tf.brief_tone = "Confident and plain; British spelling".into();
        let brief = tf.build_brief_markdown().unwrap();
        assert!(brief.contains("## Audience\n\nEngineering leaders"));
        assert!(brief.contains("## Tone\n\nConfident and plain; British spelling"));
        assert!(!brief.contains("## Facts sheet"));
    }
}
