//! Typed v0.46.0 compatibility for model profiles, blobs, session rows and legacy message links.
//! No JSON parser, file access, FFI, network, decryption, key generation, or database writes.
//! Input/output may include private URLs and headers. These types intentionally lack Debug.
#![forbid(unsafe_code)]

pub mod blob;
pub mod entry_tree;
pub mod legacy_chain;
pub mod session;

use std::collections::{HashMap, HashSet};

/// Opaque, operation-local identity allocated by the host. Never serialize this as an API key.
/// Equal normalized input lines must resolve to the same handle within one import.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyHandle(pub u64);

/// The 19 shared fields remain flat in the original storage and JSON schemas.
#[derive(Clone, PartialEq)]
pub struct SharedFields {
    pub name: String,
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub requests_per_minute_per_key: i32,
    pub temperature: Option<f32>,
    pub max_tokens: Option<i32>,
    pub top_p: Option<f32>,
    pub reasoning_mode: Option<String>,
    pub reasoning_effort: Option<String>,
    pub tool_call_mode: Option<String>,
    pub context_tokens: Option<i32>,
    pub custom_headers: String,
    pub pure_chat_mode: bool,
    pub vision_enabled: bool,
    pub image_generation_enabled: bool,
    pub response_api_enabled: bool,
    pub prompt_caching_enabled: bool,
    pub prompt_cache_ttl_1h: bool,
}

impl Default for SharedFields {
    fn default() -> Self {
        Self {
            name: String::new(),
            provider: String::new(),
            model: String::new(),
            base_url: String::new(),
            requests_per_minute_per_key: 0,
            temperature: None,
            max_tokens: None,
            top_p: None,
            reasoning_mode: None,
            reasoning_effort: None,
            tool_call_mode: None,
            context_tokens: None,
            custom_headers: String::new(),
            pure_chat_mode: false,
            vision_enabled: true,
            image_generation_enabled: false,
            response_api_enabled: false,
            prompt_caching_enabled: true,
            prompt_cache_ttl_1h: false,
        }
    }
}

/// All 26 harness_models columns. Do not use the legacy transfer format to migrate rows.
#[derive(Clone, PartialEq)]
pub struct StoredModel {
    pub id: String,
    pub fields: SharedFields,
    pub secret_ref: String,
    pub is_active: bool,
    pub created_at: i64,
    pub api_key_count: i32,
    pub compaction_keep_recent_tokens: Option<i32>,
    pub compaction_reserve_tokens: Option<i32>,
}

/// Projection of AiModelProfileExport after the host tokenizes key text. Not a full backup.
#[derive(Clone, Default, PartialEq)]
pub struct LegacyProfile {
    pub id: Option<String>,
    pub fields: SharedFields,
    pub api_key: Option<KeyHandle>,
    pub api_keys: Vec<KeyHandle>,
}

#[derive(Clone, PartialEq)]
pub struct LegacyBundle {
    pub schema_version: i32,
    pub exported_at: i64,
    pub source: String,
    pub profiles: Vec<LegacyProfile>,
}

impl Default for LegacyBundle {
    fn default() -> Self {
        Self {
            schema_version: 1,
            exported_at: 0,
            source: "TianXuan".into(),
            profiles: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ExportKeys {
    #[default]
    Omit,
    Include,
}

// Kotlin/JVM Char.isWhitespace is isWhitespace OR isSpaceChar. NEL is not one of them.
fn kotlin_trim(s: &str) -> &str {
    s.trim_matches(|c: char| {
        (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
    })
}

fn blank(s: &str) -> bool {
    kotlin_trim(s).is_empty()
}

/// Tokenize on CR, LF or CRLF, strip Kotlin whitespace, ignore empty lines, dedupe in order.
/// Run only within the host credential boundary. No text is retained in the returned handles.
pub fn normalize_key_lines<'a>(
    parts: impl IntoIterator<Item = &'a str>,
    mut intern: impl FnMut(&str) -> KeyHandle,
) -> Vec<KeyHandle> {
    let mut seen = HashSet::new();
    parts
        .into_iter()
        .flat_map(|s| s.split(['\r', '\n']))
        .map(kotlin_trim)
        .filter(|s| !s.is_empty() && seen.insert(*s))
        .map(&mut intern)
        .collect()
}

impl LegacyProfile {
    /// Host-only normalizer for the decoded apiKeys array followed by the optional apiKey
    /// string. Either may contain multiple lines. The resulting plan carries handles only.
    pub fn with_key_lines<'a>(
        mut self,
        list: impl IntoIterator<Item = &'a str>,
        scalar: Option<&'a str>,
        intern: impl FnMut(&str) -> KeyHandle,
    ) -> Self {
        self.api_keys = normalize_key_lines(list.into_iter().chain(scalar), intern);
        self.api_key = None;
        self
    }

    /// Typed export only. Omit does NOT remove custom headers or URL parameters.
    pub fn project(
        row: &StoredModel,
        mode: ExportKeys,
        resolve: impl FnOnce(&str) -> Vec<KeyHandle>,
    ) -> Self {
        let api_keys = if mode == ExportKeys::Include && !blank(&row.secret_ref) {
            resolve(&row.secret_ref)
        } else {
            Vec::new()
        };
        Self {
            id: Some(row.id.clone()),
            fields: row.fields.clone(),
            api_key: api_keys.first().copied(),
            api_keys,
        }
    }

    /// The legacy list precedes the optional scalar; duplicates keep their first position.
    fn keys(&self) -> Vec<KeyHandle> {
        let mut seen = HashSet::new();
        self.api_keys
            .iter()
            .copied()
            .chain(self.api_key)
            .filter(|h| seen.insert(*h))
            .collect()
    }
}

impl LegacyBundle {
    /// Keep the order supplied by the host DAO (active first, then creation time).
    pub fn project<'a>(
        rows: impl IntoIterator<Item = &'a StoredModel>,
        at_ms: i64,
        mode: ExportKeys,
        mut resolve: impl FnMut(&str) -> Vec<KeyHandle>,
    ) -> Self {
        Self {
            exported_at: at_ms,
            profiles: rows
                .into_iter()
                .map(|r| LegacyProfile::project(r, mode, &mut resolve))
                .collect(),
            ..Self::default()
        }
    }

    /// For JSON objects the old decoder tries a nonempty bundle, then falls back to a
    /// single profile decoded from the SAME object. Arrays are passed to plan_import directly.
    pub fn object_profiles<E>(
        decoded: Option<Self>,
        decode_single: impl FnOnce() -> Result<LegacyProfile, E>,
    ) -> Result<Vec<LegacyProfile>, E> {
        if let Some(bundle) = decoded.filter(|b| !b.profiles.is_empty()) {
            return Ok(bundle.profiles);
        }
        decode_single().map(|single| vec![single])
    }
}

pub struct PlannedWrite {
    pub row: StoredModel,
    pub clear_active_before: bool,
    /// None means keep the old pool; an omitted key is never a command to erase one.
    pub replace_keys: Option<Vec<KeyHandle>>,
    /// Additional warning, not a change to the legacy value projection.
    pub loses_compaction_override: bool,
    /// A fresh confirmation is recommended before retaining keys across a destination change.
    pub retains_keys_across_destination_change: bool,
    /// Existing or generated reference collides with another profile. Review the whole batch.
    pub shared_secret_slot: bool,
    /// SettingsDataStore validates references when replacing a key pool, not on every read.
    pub invalid_secret_slot_for_write: bool,
}

pub struct ImportPlan {
    /// Source order, including repeated IDs. This count is not a distinct row count.
    pub writes: Vec<PlannedWrite>,
    /// Applied after the last upsert only if nothing was active at import start.
    pub activate_last_step: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    EmptyInput,
    NoValidProfile,
    KeyCountOverflow,
    MissingGeneratedId,
}

fn normalize_fields(mut f: SharedFields) -> Option<SharedFields> {
    f.model = kotlin_trim(&f.model).into();
    f.name = kotlin_trim(&f.name).into();
    if f.model.is_empty() && f.name.is_empty() {
        return None;
    }
    f.provider = kotlin_trim(&f.provider).into();
    if f.provider.is_empty() {
        f.provider = "Custom".into();
    }
    if f.name.is_empty() {
        // The old code uses the *first* segment, not the first nonempty segment.
        let first = kotlin_trim(f.model.split(',').next().unwrap_or_default());
        f.name = if first.is_empty() {
            f.provider.clone()
        } else {
            first.into()
        };
    }
    if f.model.is_empty() {
        f.model.clone_from(&f.name);
    }
    f.base_url = kotlin_trim(&f.base_url).into();
    f.custom_headers = kotlin_trim(&f.custom_headers).into();
    f.requests_per_minute_per_key = f.requests_per_minute_per_key.max(0);
    f.reasoning_mode = f.reasoning_mode.filter(|s| !blank(s));
    f.reasoning_effort = f.reasoning_effort.filter(|s| !blank(s));
    f.tool_call_mode = f.tool_call_mode.filter(|s| !blank(s));
    Some(f)
}

/// Reproduce the successful settings writer sequence as data, without executing it.
/// Existing pool counts come from the host, not the possibly stale apiKeyCount column.
/// The host must reject unavailable vaults, untrusted endpoint changes and slot collisions
/// before execution. This plan does not imply atomicity between Room and DataStore.
pub fn plan_import(
    existing: &[StoredModel],
    profiles: Vec<LegacyProfile>,
    mut new_id: impl FnMut() -> String,
    mut now_ms: impl FnMut() -> i64,
    mut previous_pool_count: impl FnMut(&str) -> usize,
) -> Result<ImportPlan, PlanError> {
    if profiles.is_empty() {
        return Err(PlanError::EmptyInput);
    }
    let mut rows: HashMap<_, _> = existing.iter().map(|r| (r.id.clone(), r.clone())).collect();
    let mut active: HashSet<_> = rows
        .values()
        .filter(|r| r.is_active)
        .map(|r| r.id.clone())
        .collect();
    let had_active = !active.is_empty();
    let mut owners: HashMap<String, usize> = HashMap::new();
    for row in rows.values().filter(|r| !blank(&r.secret_ref)) {
        *owners.entry(row.secret_ref.clone()).or_default() += 1;
    }
    let mut current_pools = HashMap::new();
    let mut writes = Vec::new();

    for profile in profiles {
        let submitted = profile.keys();
        let Some(fields) = normalize_fields(profile.fields) else {
            continue;
        };
        let id = profile
            .id
            .filter(|id| !blank(id))
            .unwrap_or_else(&mut new_id);
        if blank(&id) {
            return Err(PlanError::MissingGeneratedId);
        }
        let old = rows.get(&id);
        let secret_ref = old
            .map(|r| r.secret_ref.clone())
            .filter(|s| !blank(s))
            .unwrap_or_else(|| format!("model_{}", id.replace('-', "")));
        let active_missing = active.is_empty();
        let was_active = active.contains(&id);
        let clear_active_before = active_missing || was_active;
        let owner_count = owners.entry(secret_ref.clone()).or_default();
        if old.is_none_or(|r| blank(&r.secret_ref)) {
            *owner_count += 1;
        }
        let shared_secret_slot = *owner_count > 1;
        let invalid_secret_slot_for_write = !submitted.is_empty()
            && (!(8..=80).contains(&secret_ref.len())
                || !secret_ref
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')));
        let loses_compaction_override = old.is_some_and(|r| {
            r.compaction_keep_recent_tokens.is_some() || r.compaction_reserve_tokens.is_some()
        });
        let count = if !submitted.is_empty() {
            current_pools.insert(secret_ref.clone(), submitted.len());
            submitted.len()
        } else if old.is_some() {
            *current_pools
                .entry(secret_ref.clone())
                .or_insert_with(|| previous_pool_count(&secret_ref))
        } else {
            0
        };
        let retains_keys_across_destination_change = submitted.is_empty()
            && count > 0
            && old.is_some_and(|r| {
                r.fields.provider != fields.provider || r.fields.base_url != fields.base_url
            });
        let row = StoredModel {
            id: id.clone(),
            fields,
            secret_ref,
            is_active: if old.is_some() {
                was_active
            } else {
                active_missing
            },
            created_at: old.map(|r| r.created_at).unwrap_or_else(&mut now_ms),
            api_key_count: i32::try_from(count).map_err(|_| PlanError::KeyCountOverflow)?,
            compaction_keep_recent_tokens: None,
            compaction_reserve_tokens: None,
        };
        if clear_active_before {
            active.clear();
        }
        if row.is_active {
            active.insert(id.clone());
        }
        rows.insert(id, row.clone());
        writes.push(PlannedWrite {
            row,
            clear_active_before,
            replace_keys: (!submitted.is_empty()).then_some(submitted),
            loses_compaction_override,
            retains_keys_across_destination_change,
            shared_secret_slot,
            invalid_secret_slot_for_write,
        });
    }
    if writes.is_empty() {
        return Err(PlanError::NoValidProfile);
    }
    let activate_last_step = (!had_active).then(|| writes[0].row.id.clone());
    Ok(ImportPlan {
        writes,
        activate_last_step,
    })
}
