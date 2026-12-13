//! Pure codec for the existing optional kb_chunks.embedding BLOB.
//! It never requests credentials, opens files, connects to a service, or mutates rows.
//! A miss is not an instruction to delete source text, rebuild, or send a query.
#![forbid(unsafe_code)]

use sha2::{Digest, Sha256};
use std::net::Ipv6Addr;

const DOMAIN: &str = "knowledge-vector-v1";
const MAGIC: i32 = 0x7fc05458;
const VERSION: i32 = 1;
const BINDING_OFFSET: usize = 12;
const HEADER: usize = BINDING_OFFSET + 32;
const JVM_MAX: usize = i32::MAX as usize;

/// Borrow the six KbChunkEntity fields unchanged. Avoid deriving Debug for private text.
#[derive(Clone, Copy)]
pub struct Chunk<'a> {
    pub id: &'a str,
    pub doc_id: &'a str,
    pub chunk_index: i32,
    pub text: &'a str,
    pub embedding: Option<&'a [u8]>,
    /// Retained for the host. Not part of the cache checksum.
    pub token_count: i32,
}

/// No error variant includes a document, URL, provider, model or vector.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheError {
    InvalidConfiguration,
    InvalidVector,
    TooLarge,
    AllocationFailed,
}

/// Only the digest survives construction. There is no key or credential parameter.
pub struct EmbeddingCache {
    identity: [u8; 32],
}

impl EmbeddingCache {
    /// Supply the exact canonical target string used for transport (OkHttp HttpUrl.toString()),
    /// not the base URL, a suffix, or a newly normalized alias. Check scheme/host/port agreement
    /// with the base URL in the host. This codec neither normalizes URLs nor authorizes requests.
    pub fn from_canonical_endpoint(
        provider: &str,
        profile_id: Option<&str>,
        endpoint: &str,
        model: &str,
    ) -> Result<Self, CacheError> {
        if model.chars().all(kotlin_whitespace) || !eligible_target(endpoint) {
            return Err(CacheError::InvalidConfiguration);
        }
        let scope = if profile_id.is_some() {
            "profile"
        } else {
            "global"
        };
        let identity = framed(&[
            DOMAIN,
            scope,
            profile_id.unwrap_or_default(),
            provider,
            endpoint,
            model,
        ])?
        .finalize()
        .into();
        Ok(Self { identity })
    }

    /// Compare before each rebuild batch, before publishing and across an in-flight query.
    pub fn same_space(&self, other: Option<&Self>) -> bool {
        other.is_some_and(|other| self.identity == other.identity)
    }

    fn binding(&self, chunk: &Chunk<'_>, payload: &[u8]) -> Result<[u8; 32], CacheError> {
        let index = chunk.chunk_index.to_string();
        let mut digest = framed(&[chunk.doc_id, chunk.id, &index, chunk.text])?;
        digest.update(self.identity);
        digest.update(payload);
        Ok(digest.finalize().into())
    }

    /// Return a replacement value, leaving the original row untouched even on failure.
    /// The host must validate all rows and re-check the active space before publishing.
    pub fn encode(&self, chunk: &Chunk<'_>, vector: &[f32]) -> Result<Vec<u8>, CacheError> {
        let size = encoded_len(vector.len())?;
        if !vector.iter().all(|x| x.is_finite()) || !vector.iter().any(|&x| x != 0.0) {
            return Err(CacheError::InvalidVector);
        }
        let dimension = i32::try_from(vector.len()).map_err(|_| CacheError::TooLarge)?;
        let mut raw = Vec::new();
        raw.try_reserve_exact(size)
            .map_err(|_| CacheError::AllocationFailed)?;
        for word in [MAGIC, VERSION, dimension] {
            raw.extend_from_slice(&word.to_le_bytes());
        }
        raw.resize(HEADER, 0);
        for value in vector {
            raw.extend_from_slice(&value.to_le_bytes());
        }
        let digest = self.binding(chunk, &raw[HEADER..])?;
        raw[BINDING_OFFSET..HEADER].copy_from_slice(&digest);
        Ok(raw)
    }

    /// A missing, legacy, damaged, mismatched or unusable cache is just a miss.
    /// Never size an allocation from a value read from the untrusted header.
    #[must_use]
    pub fn decode(&self, chunk: &Chunk<'_>) -> Option<Vec<f32>> {
        let raw = chunk.embedding?;
        if raw.len() <= HEADER || raw.len() > JVM_MAX || (raw.len() - HEADER) % 4 != 0 {
            return None;
        }
        let (header, payload) = raw.split_at(HEADER);
        let dimension = payload.len() / 4;
        if header[..4] != MAGIC.to_le_bytes()
            || header[4..8] != VERSION.to_le_bytes()
            || header[8..12] != i32::try_from(dimension).ok()?.to_le_bytes()
        {
            return None;
        }
        let actual = self.binding(chunk, payload).ok()?;
        // Visit the full fixed-width checksum. As in v1, this is NOT authentication.
        let diff = header[BINDING_OFFSET..]
            .iter()
            .zip(actual)
            .fold(0_u8, |acc, (&stored, computed)| acc | (stored ^ computed));
        if diff != 0 {
            return None;
        }
        let mut vector = Vec::new();
        vector.try_reserve_exact(dimension).ok()?;
        let mut nonzero = false;
        for bytes in payload.chunks_exact(4) {
            let value = f32::from_le_bytes(bytes.try_into().ok()?);
            if !value.is_finite() {
                return None;
            }
            nonzero |= value != 0.0;
            vector.push(value);
        }
        nonzero.then_some(vector)
    }
}

fn encoded_len(count: usize) -> Result<usize, CacheError> {
    count
        .checked_mul(4)
        .and_then(|n| n.checked_add(HEADER))
        .filter(|&n| n <= JVM_MAX)
        .ok_or(CacheError::TooLarge)
}

fn framed(fields: &[&str]) -> Result<Sha256, CacheError> {
    let mut digest = Sha256::new();
    for field in fields {
        let len = i32::try_from(field.len()).map_err(|_| CacheError::TooLarge)?;
        // Java ByteBuffer's default for the frame length is big-endian, unlike the BLOB.
        digest.update(len.to_be_bytes());
        digest.update(field.as_bytes());
    }
    Ok(digest)
}

// JVM Char.isWhitespace() includes U+001C..1F but not U+0085.
fn kotlin_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
}

// Guard the canonical input boundary, not a replacement for the host's URL parser.
// In particular, reject userinfo in the authority but allow '@' in an encoded path.
fn eligible_target(endpoint: &str) -> bool {
    if endpoint.contains(['?', '#', '\\']) || endpoint.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    let Some((scheme, rest)) = endpoint.split_once("://") else {
        return false;
    };
    let Some((authority, _)) = rest.split_once('/') else {
        return false;
    };
    if authority.is_empty()
        || authority.contains('@')
        || authority.bytes().any(|b| b.is_ascii_uppercase())
    {
        return false;
    }
    let (host, port) = if let Some(ip) = authority.strip_prefix('[') {
        let Some((literal, tail)) = ip.split_once(']') else {
            return false;
        };
        if literal.parse::<Ipv6Addr>().is_err() {
            return false;
        }
        (literal, tail)
    } else {
        let parts = authority.split_at(authority.find(':').unwrap_or(authority.len()));
        if parts.0.is_empty() || parts.0.contains(['[', ']']) {
            return false;
        }
        parts
    };
    let default_port = match scheme {
        "https" => 443,
        "http" if matches!(host, "127.0.0.1" | "localhost") => 80,
        _ => return false,
    };
    if port.is_empty() {
        return true;
    }
    let Some(digits) = port.strip_prefix(':') else {
        return false;
    };
    !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.parse::<u16>().is_ok_and(|p| p != default_port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respect_signed_jvm_array_limit_without_allocating() {
        let last = (JVM_MAX - HEADER) / 4;
        assert_eq!(encoded_len(last), Ok(JVM_MAX - 3));
        assert_eq!(encoded_len(last + 1), Err(CacheError::TooLarge));
        assert_eq!(encoded_len(usize::MAX), Err(CacheError::TooLarge));
    }
}
