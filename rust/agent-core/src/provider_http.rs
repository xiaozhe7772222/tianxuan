//! Provider HTTP errors only, not an HTTP client. Inspect untrusted error detail
//! in memory, then return only typed facts. Do not forward body or header text.
use crate::provider_retry::{image_rejected, Cause, Failure};
use crate::task::{is_blank, jvm_whitespace};
use serde_json::Value;
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Chat,
    Responses,
    Anthropic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    RateLimit { quota_exhausted: bool },
    TransientHttp,
    ContextOverflow,
    InvalidOutputTokens,
    Rejected,
}

/// Non-sensitive presentation category only. A provider's own message may
/// contain a reflected credential, local file path, or arbitrary HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diagnostic {
    WebPage,
    NonJson,
    BodyTooLarge,
    FreeQuota,
    Unauthorized,
    Balance,
    RateOrQuota,
    NotFound,
    Detail,
    NoDetail,
    Responses,
    Anthropic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    pub status: u16,
    pub kind: Kind,
    pub diagnostic: Diagnostic,
    pub retry_after_seconds: Option<i64>,
    image_unsupported: bool,
    stream_options_rejected: bool,
}

impl Classification {
    /// The inner ChatApi compatibility retry comes before the outer runner.
    /// It does not apply to Responses, Anthropic, non-streaming or a repeat.
    pub fn retry_without_stream_options(self, included_usage: bool, active: bool) -> bool {
        active && included_usage && self.stream_options_rejected
    }

    /// For the outer runner, after any inner key rotation/stream-options retry.
    pub fn into_failure(self) -> Failure<'static> {
        match self.kind {
            Kind::RateLimit { quota_exhausted } => Failure::RateLimited {
                quota_exhausted,
                retry_after_seconds: self.retry_after_seconds,
            },
            Kind::TransientHttp => Failure::Io(&[Cause::TransientHttp]),
            Kind::ContextOverflow => Failure::ContextOverflow,
            Kind::InvalidOutputTokens => Failure::InvalidOutputTokens,
            Kind::Rejected => Failure::HttpRejected {
                image_unsupported: self.image_unsupported,
            },
        }
    }
}

/// Input is the HTTP body after the transport's character decoding. For 429
/// HTTP-date headers the host supplies RFC_1123_DATE_TIME -> epoch seconds.
/// Numeric seconds take precedence. 5xx ignores dates.
pub struct ErrorResponse<'a> {
    pub api: Api,
    pub streaming: bool,
    pub status: u16,
    pub body: &'a str,
    pub retry_after: Option<&'a str>,
    pub now_epoch_seconds: i64,
}

impl ErrorResponse<'_> {
    /// Matches v0.46.0, including its formatted-message 429 false positive.
    /// No 2xx body is classified as an HTTP error.
    pub fn classify_v0460(
        &self,
        decode_date: impl FnOnce(&str) -> Option<i64>,
    ) -> Option<Classification> {
        let code = self.status;
        if (200..=299).contains(&code) {
            return None;
        }
        let body = if self.streaming && self.api != Api::Anthropic {
            take_utf16(self.body, 512)
        } else {
            Cow::Borrowed(self.body)
        };
        let (diagnostic, message) =
            if code == 429 || (500..=599).contains(&code) || self.api == Api::Chat {
                common_message(code, &body)
            } else {
                custom_message(self.api, code, &body)
            };
        let kind = if code == 429 {
            Kind::RateLimit {
                quota_exhausted: quota_marker(&message),
            }
        } else if (500..=599).contains(&code) {
            Kind::TransientHttp
        } else if code == 413 || context_overflow(&body) {
            Kind::ContextOverflow
        } else if invalid_output_tokens(&body) {
            Kind::InvalidOutputTokens
        } else {
            Kind::Rejected
        };
        let retry_after_seconds = if matches!(kind, Kind::RateLimit { .. } | Kind::TransientHttp) {
            self.retry_after.and_then(|raw| {
                let s = raw.trim_matches(jvm_whitespace);
                if let Ok(n) = s.parse::<i64>() {
                    return Some(n.clamp(1, 300));
                }
                if code != 429 {
                    return None;
                }
                let remaining = decode_date(s)?.checked_sub(self.now_epoch_seconds)?;
                (remaining > 0).then_some(remaining.min(300))
            })
        } else {
            None
        };
        Some(Classification {
            status: code,
            kind,
            diagnostic,
            retry_after_seconds,
            image_unsupported: kind == Kind::Rejected && image_rejected(&message),
            stream_options_rejected: self.api == Api::Chat
                && self.streaming
                && kind == Kind::Rejected
                && message.to_lowercase().contains("stream_options"),
        })
    }
}

pub fn looks_like_json(body: &str) -> bool {
    strip_bom(body)
        .trim_start_matches(jvm_whitespace)
        .starts_with(['{', '['])
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Kotlin String.take is measured in UTF-16 code units. A cut surrogate
/// becomes U+FFFD at this Rust string boundary, never an invalid UTF-8 slice.
fn take_utf16(text: &str, mut units: usize) -> Cow<'_, str> {
    for (i, ch) in text.char_indices() {
        if units == 0 {
            return Cow::Borrowed(&text[..i]);
        }
        if ch.len_utf16() > units {
            let mut cut = text[..i].to_owned();
            cut.push('\u{fffd}');
            return Cow::Owned(cut);
        }
        units -= ch.len_utf16();
    }
    Cow::Borrowed(text)
}

fn detail(body: &str, nested: bool) -> Option<String> {
    let root: Value = serde_json::from_str(body).ok()?;
    let err = root.get("error").and_then(Value::as_object).or_else(|| {
        if nested {
            root.get("response")?.get("error")?.as_object()
        } else {
            None
        }
    })?;
    match err.get("message")? {
        Value::String(s) => Some(s.clone()),
        v @ (Value::Number(_) | Value::Bool(_)) => Some(v.to_string()),
        _ => None,
    }
}

fn custom_message(api: Api, code: u16, body: &str) -> (Diagnostic, String) {
    let text =
        detail(body, api == Api::Responses).unwrap_or_else(|| take_utf16(body, 512).into_owned());
    match api {
        Api::Responses => (
            Diagnostic::Responses,
            format!("Responses 请求失败 HTTP {code}：{text}"),
        ),
        Api::Anthropic => (
            Diagnostic::Anthropic,
            format!("Claude 请求失败 HTTP {code}：{text}"),
        ),
        Api::Chat => unreachable!("Chat uses common_message"),
    }
}

// These strings are internal behavior inputs, not safe log or UI strings.
fn common_message(code: u16, body: &str) -> (Diagnostic, String) {
    let trimmed = strip_bom(body);
    if code == 413 {
        return (Diagnostic::BodyTooLarge,"请求体过大 (HTTP 413)：反向代理或网关拒绝了本次请求（常见于 Nginx client_max_body_size）。引擎将尝试压缩历史后重试。".to_owned());
    }
    if !looks_like_json(trimmed) {
        let (category, kind) = if trimmed.trim_start_matches(jvm_whitespace).starts_with('<') {
            (Diagnostic::WebPage, "网页")
        } else {
            (Diagnostic::NonJson, "非 JSON 文本")
        };
        return (category, format!("LLM 请求失败 (HTTP {code})：远端返回了{kind}，可能为反向代理登录页、CDN 拦截或 Base URL 路由错误。请检查 Base URL 与网络。"));
    }
    let raw = detail(trimmed, false).unwrap_or_else(|| take_utf16(trimmed, 300).into_owned());
    let error = raw.trim_matches(jvm_whitespace);
    let lower = error.to_lowercase();
    let matching = |terms: &[&str]| terms.iter().any(|term| lower.contains(term));
    if code == 403 && matching(&["free quota", "quota exhausted", "free tier"]) {
        (Diagnostic::FreeQuota,"API 免费额度已耗尽 (HTTP 403)：请前往模型服务商控制台充值、关闭免费层限制，或在天玄中切换其他可用模型。".to_owned())
    } else if code == 401 || matching(&["invalid api key", "unauthorized"]) {
        (
            Diagnostic::Unauthorized,
            "API Key 无效或未授权 (HTTP 401)：请在模型设置中检查并更新该服务商的 API Key。"
                .to_owned(),
        )
    } else if code == 402 || matching(&["insufficient balance", "余额", "额度已用尽"]) {
        (Diagnostic::Balance, format!("API 余额/额度已耗尽 (HTTP {code})：请前往模型服务商控制台充值，或在天玄中切换其他可用模型。{error}"))
    } else if code == 429 || matching(&["rate limit", "insufficient_quota", "quota"]) {
        (
            Diagnostic::RateOrQuota,
            format!("API 额度已用尽或请求频率超限 (HTTP {code})：{error}"),
        )
    } else if code == 404 {
        (
            Diagnostic::NotFound,
            "模型名称或 API 地址不存在 (HTTP 404)：请检查模型名称是否拼写正确。".to_owned(),
        )
    } else if !is_blank(error) {
        (
            Diagnostic::Detail,
            format!("LLM 请求失败 (HTTP {code})：{error}"),
        )
    } else {
        (Diagnostic::NoDetail, format!("LLM 请求失败 (HTTP {code})"))
    }
}

fn contains_marker(lower: &str, markers: &[&str]) -> bool {
    markers.iter().any(|marker| lower.contains(marker))
}

fn quota_marker(message: &str) -> bool {
    contains_marker(
        &message.to_lowercase(),
        &[
            "insufficient_quota",
            "quota exceeded",
            "allocated quota",
            "quota exhausted",
            "resource_exhausted",
            "余额",
            "额度已用尽",
        ],
    )
}

pub fn context_overflow(raw_body: &str) -> bool {
    contains_marker(
        &raw_body.to_lowercase(),
        &[
            "maximum context length",
            "context length",
            "context_length",
            "prompt is too long",
            "exceed context limit",
            "context window",
            "exceeds the maximum number of tokens",
            "input token count",
            "too many input tokens",
            "reduce the length",
            "too many tokens",
            "input is too long",
            "context token limit",
            "request entity too large",
            "payload too large",
            "上下文超限",
            "超出上下文",
            "上下文长度",
        ],
    )
}

pub fn invalid_output_tokens(raw_body: &str) -> bool {
    let lower = raw_body.to_lowercase();
    contains_marker(
        &lower,
        &[
            "max_tokens",
            "max_output_tokens",
            "output tokens",
            "output_token",
        ],
    ) && contains_marker(
        &lower,
        &[
            "invalid",
            "must be",
            "cannot",
            "should be",
            "greater than",
            "positive",
            "at least",
            "too large",
        ],
    ) && !context_overflow(raw_body)
}

/// An optional enhancement, deliberately separate from classify_v0460.
/// Never infer a temporary retry from a localized wrapper or Retry-After alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaEvidence {
    /// An explicit quota/balance marker takes priority over frequency hints.
    Exhaustion,
    TemporaryLimit,
    /// Missing, malformed, truncated, unrecognized or unstructured detail.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaReview {
    pub legacy: Classification,
    pub evidence: QuotaEvidence,
}

impl QuotaReview {
    /// No candidate means the host must not schedule a retry from this review.
    /// Even a known candidate still needs a live host and the R10 budget.
    pub fn candidate(self) -> Option<Classification> {
        let quota_exhausted = match self.evidence {
            QuotaEvidence::Exhaustion => true,
            QuotaEvidence::TemporaryLimit => false,
            QuotaEvidence::Unknown => return None,
        };
        Some(Classification {
            kind: Kind::RateLimit { quota_exhausted },
            ..self.legacy
        })
    }
}

impl ErrorResponse<'_> {
    /// Optional, explicit comparison for 429 only. This does not change the
    /// original decision or initiate an HTTP request / credential rotation.
    pub fn review_rate_limit(
        &self,
        decode_date: impl FnOnce(&str) -> Option<i64>,
    ) -> Option<QuotaReview> {
        if self.status != 429 {
            return None;
        }
        let legacy = self.classify_v0460(decode_date)?;
        let evidence = if self.streaming
            && self.api != Api::Anthropic
            && self.body.encode_utf16().take(513).count() > 512
        {
            QuotaEvidence::Unknown
        } else {
            server_evidence(self.body, self.api)
        };
        Some(QuotaReview { legacy, evidence })
    }
}

fn server_evidence(body: &str, api: Api) -> QuotaEvidence {
    let Ok(root) = serde_json::from_str::<Value>(strip_bom(body)) else {
        return QuotaEvidence::Unknown;
    };
    let error = root.get("error").and_then(Value::as_object).or_else(|| {
        if api == Api::Responses {
            root.get("response")?.get("error")?.as_object()
        } else {
            None
        }
    });
    let Some(error) = error else {
        return QuotaEvidence::Unknown;
    };
    let mut temporary = false;
    for field in ["code", "type", "message"] {
        let Some(value) = error.get(field).and_then(Value::as_str) else {
            continue;
        };
        let lower = value.trim_matches(jvm_whitespace).to_lowercase();
        if quota_marker(&lower)
            || contains_marker(
                &lower,
                &[
                    "insufficient balance",
                    "insufficient_balance",
                    "quota_exceeded",
                    "quota_exhausted",
                    "额度已耗尽",
                ],
            )
        {
            return QuotaEvidence::Exhaustion;
        }
        temporary |= match field {
            "message" => contains_marker(
                &lower,
                &[
                    "rate limit",
                    "too many requests",
                    "请求频率超限",
                    "请求过于频繁",
                ],
            ),
            _ => matches!(
                lower.as_str(),
                "rate_limit_error" | "rate_limit_exceeded" | "too_many_requests"
            ),
        };
    }
    if temporary {
        QuotaEvidence::TemporaryLimit
    } else {
        QuotaEvidence::Unknown
    }
}
