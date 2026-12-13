//! v0.46.0 local context metadata. This is the historical fallback table,
//! not a claim about live providers or an instruction to fetch a catalog.
pub mod api_limit;
pub mod boundary;
pub mod bytes;
pub mod compact;
pub mod dynamic;
pub mod folding;
pub mod giant;
mod jvm_letters;
mod jvm_nonspacing;
pub mod limit;
pub mod pre_fold;
pub mod prompt;
pub mod schema;
pub mod signals;
pub mod stale;
pub mod summary;
pub mod tokens;
pub mod usage;
use crate::task::jvm_whitespace;

pub const MAX_CONTEXT_BUDGET: i32 = 2_000_000;
pub const DEFAULT_FALLBACK_TOKENS: i32 = 128_000;

#[derive(Clone, Copy)]
enum Pattern {
    Prefix(&'static str),
    Alternatives(&'static str, &'static [&'static str]),
    Contains(&'static str, &'static str),
}

impl Pattern {
    fn matches(self, model: &str) -> bool {
        match self {
            Self::Prefix(head) => model.starts_with(head),
            Self::Alternatives(head, options) => model
                .strip_prefix(head)
                .is_some_and(|rest| options.iter().any(|s| rest.starts_with(s))),
            Self::Contains(head, suffix) => model.strip_prefix(head).is_some_and(|rest| {
                // Kotlin/JVM Regex "^prefix.*suffix" without DOT_MATCHES_ALL.
                let line = rest
                    .split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
                    .next()
                    .unwrap_or_default();
                line.contains(suffix)
            }),
        }
    }
}

use Pattern::{Alternatives, Contains, Prefix};

// Preserve order, including branches that share a token value.
const MODEL_RULES: [(&str, Pattern, i32); 34] = [
    ("DeepSeek V4", Prefix("deepseek-v4"), 1_000_000),
    (
        "DeepSeek V3/R1",
        Alternatives("deepseek-", &["v3", "r1", "chat", "reasoner"]),
        128_000,
    ),
    ("DeepSeek", Prefix("deepseek"), 128_000),
    ("GPT-4.1", Prefix("gpt-4.1"), 1_047_576),
    ("GPT-4o", Prefix("gpt-4o"), 128_000),
    ("GPT-5", Prefix("gpt-5"), 400_000),
    ("o-series", Alternatives("", &["o1", "o3", "o4"]), 200_000),
    ("gpt-oss", Prefix("gpt-oss"), 131_072),
    ("GPT legacy", Prefix("gpt-4"), 128_000),
    ("GPT", Prefix("gpt"), 128_000),
    ("Claude", Prefix("claude"), 200_000),
    ("Gemini", Prefix("gemini"), 1_048_576),
    ("GLM-5/4.6", Alternatives("glm-", &["5", "4.6"]), 200_000),
    ("GLM", Prefix("glm"), 128_000),
    ("Doubao 32k", Contains("doubao", "32k"), 32_768),
    ("Doubao Seed", Prefix("doubao-seed"), 262_144),
    ("Doubao", Prefix("doubao"), 128_000),
    ("Qwen3 Coder", Prefix("qwen3-coder"), 1_000_000),
    ("Qwen3 Max", Contains("qwen3", "max"), 1_000_000),
    ("Qwen3", Prefix("qwen3"), 262_144),
    ("Qwen2.5", Prefix("qwen2.5"), 32_768),
    ("Qwen", Prefix("qwen"), 131_072),
    ("Kimi K3", Prefix("kimi-k3"), 262_144),
    ("Kimi K2", Prefix("kimi-k2"), 262_144),
    ("Moonshot", Prefix("moonshot"), 128_000),
    ("MiniMax M3", Prefix("minimax-m3"), 1_000_000),
    ("MiniMax M2", Prefix("minimax-m2"), 204_800),
    ("MiniMax", Prefix("minimax"), 204_800),
    ("Grok", Prefix("grok"), 256_000),
    ("Llama 4", Prefix("llama-4"), 1_000_000),
    ("Llama 3", Prefix("llama-3"), 131_072),
    ("Mistral Large", Prefix("mistral-large"), 131_072),
    ("Mistral Medium", Prefix("mistral-medium"), 131_072),
    (
        "Mistral/Mixtral",
        Alternatives("", &["mistral", "mixtral"]),
        32_768,
    ),
];

const PROVIDERS: [(&[&str], i32); 13] = [
    (&["anthropic", "claude"], 200_000),
    (&["gemini", "google"], 1_048_576),
    (&["deepseek"], 128_000),
    (&["zhipu", "glm"], 128_000),
    (&["doubao", "volc"], 128_000),
    (&["qwen", "dashscope", "aliyun"], 128_000),
    (&["moonshot", "kimi"], 128_000),
    (&["minimax"], 204_800),
    (&["xai", "grok"], 256_000),
    (&["mistral"], 32_768),
    (&["groq"], 131_072),
    (&["openai"], 128_000),
    (
        &[
            "openrouter",
            "together",
            "nvidia",
            "siliconflow",
            "modelscope",
        ],
        128_000,
    ),
];

/// Do not reorder these operations: e.g. the final slash precedes the first
/// colon rule, and a second comma-separated selection is never consulted.
pub fn normalize_model(raw: Option<&str>) -> Option<String> {
    let first = raw?.split(',').next()?;
    let lower = first.trim_matches(jvm_whitespace).to_lowercase();
    let model = lower
        .rsplit('/')
        .next()?
        .split(':')
        .next()?
        .trim_matches(jvm_whitespace);
    if model.is_empty() {
        None
    } else {
        Some(model.to_owned())
    }
}

/// Only static labels and zero-based rule positions. No caller-provided ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Profile,
    Model { index: usize, label: &'static str },
    Provider { index: usize },
    Fallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    pub tokens: i32,
    pub source: Source,
}

#[derive(Clone, Copy, Default)]
pub struct ModelWindow<'a> {
    pub model_id: Option<&'a str>,
    pub provider_id: Option<&'a str>,
}

impl ModelWindow<'_> {
    /// ModelContextWindows.resolve. A miss is distinct from a fallback.
    pub fn resolve(self) -> Option<Resolution> {
        if let Some(model) = normalize_model(self.model_id) {
            for (index, &(label, pattern, tokens)) in MODEL_RULES.iter().enumerate() {
                if pattern.matches(&model) {
                    return Some(Resolution {
                        tokens,
                        source: Source::Model { index, label },
                    });
                }
            }
        }
        let provider = self
            .provider_id?
            .trim_matches(jvm_whitespace)
            .to_lowercase();
        for (index, &(names, tokens)) in PROVIDERS.iter().enumerate() {
            if names.iter().any(|name| provider.contains(name)) {
                return Some(Resolution {
                    tokens,
                    source: Source::Provider { index },
                });
            }
        }
        None
    }

    /// ModelContextWindows.resolveOrDefault does not clamp the chosen default.
    pub fn resolve_or_default(self, default: i32) -> Resolution {
        self.resolve().unwrap_or(Resolution {
            tokens: default,
            source: Source::Fallback,
        })
    }

    /// Explicit declarations win even if they are non-positive. Consumers
    /// apply their own lower bound or choose a provider-specific output limit.
    pub fn resolve_context_window(self, declared: Option<i32>) -> Option<Resolution> {
        match declared {
            Some(tokens) => Some(Resolution {
                tokens,
                source: Source::Profile,
            }),
            None => self.resolve(),
        }
    }

    pub fn resolve_budget(self, declared: Option<i32>, default_budget: i32) -> Resolution {
        let mut window = self.resolve_context_window(declared).unwrap_or(Resolution {
            tokens: default_budget,
            source: Source::Fallback,
        });
        window.tokens = window.tokens.max(1);
        window
    }

    pub fn clamped_budget(self, declared: Option<i32>, default_budget: i32) -> Resolution {
        let mut window = self.resolve_budget(declared, default_budget);
        window.tokens = window.tokens.min(MAX_CONTEXT_BUDGET);
        window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ordered_pattern_label_and_token_count_matches_the_jvm_registry() {
        let src = include_str!("../tests/fixtures/model-window.tsv");
        let rows: Vec<_> = src
            .lines()
            .filter_map(|line| line.strip_prefix("rule\t"))
            .collect();
        assert_eq!(rows.len(), MODEL_RULES.len());
        let literal = |s: &str| s.replace('.', r"\.");
        for (i, (label, rule, tokens)) in MODEL_RULES.into_iter().enumerate() {
            let pattern = match rule {
                Prefix(head) => literal(head),
                Alternatives(head, parts) => {
                    let parts: Vec<_> = parts.iter().map(|s| literal(s)).collect();
                    format!("{}({})", literal(head), parts.join("|"))
                }
                Contains(head, tail) => format!("{}.*{}", literal(head), literal(tail)),
            };
            assert_eq!(rows[i], format!("{i}\t{label}\t^{pattern}\t{tokens}"));
        }
        assert_eq!(
            PROVIDERS
                .iter()
                .map(|(names, _)| names.len())
                .sum::<usize>(),
            25
        );
    }
}
