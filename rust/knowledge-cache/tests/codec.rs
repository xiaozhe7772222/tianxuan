use sha2::{Digest, Sha256};
use tianxuan_knowledge_cache::{CacheError, Chunk, EmbeddingCache};

fn bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn string(hex: &str) -> String {
    String::from_utf8(bytes(hex)).unwrap()
}

fn payload(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|v| v.to_le_bytes()).collect()
}

struct Fixture {
    case: &'static str,
    hit: bool,
    provider: String,
    profile: Option<String>,
    endpoint: String,
    model: String,
    doc: String,
    id: String,
    index: i32,
    text: String,
    body: Vec<u8>,
    blob: Vec<u8>,
}

impl Fixture {
    fn cache(&self) -> EmbeddingCache {
        EmbeddingCache::from_canonical_endpoint(
            &self.provider,
            self.profile.as_deref(),
            &self.endpoint,
            &self.model,
        )
        .unwrap()
    }

    fn chunk(&self) -> Chunk<'_> {
        Chunk {
            id: &self.id,
            doc_id: &self.doc,
            chunk_index: self.index,
            text: &self.text,
            embedding: Some(&self.blob),
            token_count: 17,
        }
    }

    fn vector(&self) -> Vec<f32> {
        assert_eq!(self.body.len() % 4, 0);
        self.body
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect()
    }
}

fn fixtures() -> impl Iterator<Item = Fixture> {
    include_str!("../evidence/fixtures.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let f: Vec<_> = line.split('\t').collect();
            assert_eq!(f.len(), 12);
            Fixture {
                case: f[0],
                hit: match f[1] {
                    "hit" => true,
                    "miss" => false,
                    _ => panic!("unexpected fixture verdict"),
                },
                provider: string(f[2]),
                profile: (f[3] != "-").then(|| string(f[3])),
                endpoint: string(f[4]),
                model: string(f[5]),
                doc: string(f[6]),
                id: string(f[7]),
                index: f[8].parse().unwrap(),
                text: string(f[9]),
                body: bytes(f[10]),
                blob: bytes(f[11]),
            }
        })
}

#[test]
fn all_original_jvm_oracle_verdicts_and_byte_patterns_match() {
    let (mut hits, mut misses) = (0, 0);
    for f in fixtures() {
        let cache = f.cache();
        let chunk = f.chunk();
        let vector = f.vector();
        let result = cache.encode(&chunk, &vector);
        let decoded = cache.decode(&chunk);
        if f.hit {
            hits += 1;
            assert_eq!(result.unwrap(), f.blob, "{}", f.case);
            assert_eq!(payload(&decoded.unwrap()), f.body, "{}", f.case);
            // V1 does not read a token count or the old BLOB to compute a replacement.
            let different = Chunk {
                token_count: i32::MIN,
                ..chunk
            };
            assert_eq!(payload(&cache.decode(&different).unwrap()), f.body);
            assert_eq!(
                cache
                    .encode(
                        &Chunk {
                            embedding: None,
                            ..different
                        },
                        &vector
                    )
                    .unwrap(),
                f.blob
            );
            // The 0.43 reader sees a NaN, not a usable first coordinate.
            assert!(f32::from_le_bytes(f.blob[..4].try_into().unwrap()).is_nan());
        } else {
            misses += 1;
            // These malformed payloads have *correct* v1 binding digests.
            assert_eq!(result, Err(CacheError::InvalidVector), "{}", f.case);
            assert!(decoded.is_none(), "{}", f.case);
        }
        for embedding in [None, Some(f.body.as_slice())] {
            assert!(cache.decode(&Chunk { embedding, ..chunk }).is_none());
        }
    }
    assert_eq!((hits, misses), (15, 5));
}

#[test]
fn every_single_bit_error_and_every_strict_prefix_is_a_miss() {
    let (mut flipped, mut prefixes) = (0, 0);
    for f in fixtures().filter(|f| f.hit) {
        let cache = f.cache();
        let chunk = f.chunk();
        let mut corrupt = f.blob.clone();
        for i in 0..corrupt.len() {
            for bit in 0..8 {
                corrupt[i] ^= 1 << bit;
                assert!(cache
                    .decode(&Chunk {
                        embedding: Some(&corrupt),
                        ..chunk
                    })
                    .is_none());
                corrupt[i] ^= 1 << bit;
                flipped += 1;
            }
            assert!(cache
                .decode(&Chunk {
                    embedding: Some(&f.blob[..i]),
                    ..chunk
                })
                .is_none());
            prefixes += 1;
        }
    }
    assert_eq!((flipped, prefixes), (6336, 792));
}

#[test]
fn all_space_pairs_and_chunk_pairs_use_only_the_declared_fields() {
    let good: Vec<_> = fixtures().filter(|f| f.hit).collect();
    let mut pairs = 0;
    for a in &good {
        let cache = a.cache();
        assert!(!cache.same_space(None));
        for b in &good {
            let same = a.provider == b.provider
                && a.profile == b.profile
                && a.endpoint == b.endpoint
                && a.model == b.model;
            assert_eq!(cache.same_space(Some(&b.cache())), same);
            let same_chunk =
                a.doc == b.doc && a.id == b.id && a.index == b.index && a.text == b.text;
            let candidate = Chunk {
                embedding: Some(&b.blob),
                ..a.chunk()
            };
            let decoded = cache.decode(&candidate);
            if same && same_chunk {
                assert_eq!(payload(&decoded.unwrap()), b.body);
            } else {
                assert!(decoded.is_none(), "{} against {}", a.case, b.case);
            }
            pairs += 1;
        }
    }
    assert_eq!(pairs, 225);
}

#[test]
fn reject_unsupported_headers_before_trusting_dimensions_or_allocating_vectors() {
    let f = fixtures().next().unwrap();
    let cache = f.cache();
    let chunk = f.chunk();
    for (offset, value) in [
        (0, 0_i32),
        (4, 0),
        (4, 2),
        (8, 0),
        (8, -1),
        (8, i32::MIN),
        (8, i32::MAX),
    ] {
        let mut raw = f.blob.clone();
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert!(cache
            .decode(&Chunk {
                embedding: Some(&raw),
                ..chunk
            })
            .is_none());
    }
    for count in 1..=8 {
        let mut raw = f.blob.clone();
        raw.resize(raw.len() + count, 0);
        assert!(cache
            .decode(&Chunk {
                embedding: Some(&raw),
                ..chunk
            })
            .is_none());
    }
    let legacy = payload(&[1.0; 16]);
    assert!(cache
        .decode(&Chunk {
            embedding: Some(&legacy),
            ..chunk
        })
        .is_none());
    // The original input still decodes after all failed attempts.
    assert_eq!(cache.decode(&chunk).unwrap(), vec![1.0, 0.0]);
}

#[test]
fn independent_field_boundaries_and_verbatim_utf8_are_not_normalized() {
    let f = fixtures().next().unwrap();
    let cache = f.cache();
    let original = Chunk {
        text: "e\u{301}\0🌌",
        doc_id: "a:b",
        id: "c",
        ..f.chunk()
    };
    let raw = cache.encode(&original, &[1.0]).unwrap();
    let bound = Chunk {
        embedding: Some(&raw),
        ..original
    };
    assert_eq!(cache.decode(&bound).unwrap(), vec![1.0]);
    for changed in [
        Chunk {
            text: "é\0🌌",
            ..bound
        },
        Chunk {
            text: "e\u{301}\0🌌 ",
            ..bound
        },
        Chunk {
            text: "e\u{301}🌌",
            ..bound
        },
        Chunk {
            doc_id: "a",
            id: "b:c",
            ..bound
        },
        Chunk {
            doc_id: "c",
            id: "a:b",
            ..bound
        },
    ] {
        assert!(cache.decode(&changed).is_none());
    }
    for label in [
        &f.provider,
        f.profile.as_ref().unwrap(),
        &f.model,
        &f.endpoint,
    ] {
        assert!(!raw
            .windows(label.len())
            .any(|window| window == label.as_bytes()));
    }
}

#[test]
fn configuration_boundary_excludes_userinfo_query_fragment_and_unsupported_transport() {
    let configured = |url, model| EmbeddingCache::from_canonical_endpoint("p", None, url, model);
    for url in [
        "https://user@unit.invalid/v1",
        "https://user:pass@unit.invalid/v1",
        "https://:pass@unit.invalid/v1",
        "https://unit.invalid/v1?version=2",
        "https://unit.invalid/v1?",
        "https://unit.invalid/v1#",
        "https://unit.invalid/v1#part",
        "https://unit.invalid/v1/x y",
        "https://unit.invalid\n/v1",
        "http://unit.invalid/v1",
        "http://localhost.invalid/v1",
        "http://127.0.0.2/v1",
        "http://[::1]/v1",
        "file:///local",
        "not-a-target",
        "https:///v1",
        "https://:123/v1",
        "https://host.invalid:0/",
        "https://unit.invalid:99999/",
        "https://unit.invalid:443/v1",
        "https://UNIT.invalid/v1",
        "https://[invalid]/v1",
        "https://unit.invalid\\@another.invalid/v1",
    ] {
        assert!(
            matches!(configured(url, "m"), Err(CacheError::InvalidConfiguration)),
            "{url}"
        );
    }
    for url in [
        "https://unit.invalid/",
        "https://unit.invalid:8443/v1",
        "https://[::1]:8443/v1",
        "https://unit.invalid/%3F%23/@id",
        "http://localhost/embedding",
        "http://127.0.0.1:8891/embedding",
    ] {
        assert!(configured(url, "m").is_ok(), "{url}");
    }
    let url = "https://unit.invalid/v1/embeddings";
    for model in ["", " \t\u{a0}\r\n", "\u{1c}\u{1d}\u{1e}\u{1f}", "　"] {
        assert!(matches!(
            configured(url, model),
            Err(CacheError::InvalidConfiguration)
        ));
    }
    assert!(configured(url, "\u{85}").is_ok());
    let m = configured(url, "model").unwrap();
    assert!(!m.same_space(Some(&configured(url, " model ").unwrap())));
}

#[test]
fn preserve_signed_zero_subnormal_and_finite_exponent_classes_only() {
    let f = fixtures().next().unwrap();
    let cache = f.cache();
    let chunk = f.chunk();
    let mut checksum = Sha256::new();
    let (mut accepted, mut rejected) = (0, 0);
    // Both signs, every binary32 exponent, and zero/first/quiet-bit/max mantissas.
    for sign in [0_u32, 1 << 31] {
        for exponent in 0..=255_u32 {
            for mantissa in [0, 1, 0x400000, 0x7fffff] {
                let value = f32::from_bits(sign | (exponent << 23) | mantissa);
                let result = cache.encode(&chunk, &[value, 1.0]);
                if exponent == 255 {
                    assert_eq!(result, Err(CacheError::InvalidVector));
                    rejected += 1;
                } else {
                    let raw = result.unwrap();
                    checksum.update(&raw);
                    accepted += 1;
                    let back = cache
                        .decode(&Chunk {
                            embedding: Some(&raw),
                            ..chunk
                        })
                        .unwrap();
                    assert_eq!(back[0].to_bits(), value.to_bits());
                    assert_eq!(back[1], 1.0);
                }
            }
        }
    }
    assert_eq!((accepted, rejected), (2040, 8));
    // SHA-256 of all accepted envelopes in this exact order, independently generated by
    // EmbeddingCache.kt and KnowledgeEntities.kt at v0.46.0 with the reference fixture.
    assert_eq!(
        format!("{:x}", checksum.finalize()),
        "2e92dd31f7b2b19a6030dad338f190d73ed807e0b0154673bcbb63cc335d5c59"
    );
    for vector in [&[][..], &[0.0], &[-0.0], &[-0.0, 0.0]] {
        assert_eq!(cache.encode(&chunk, vector), Err(CacheError::InvalidVector));
    }
}

#[test]
fn every_non_surrogate_single_bmp_model_matches_the_original_jvm() {
    let endpoint = "https://unit.invalid/v1/embeddings";
    let mut excluded = Vec::new();
    let mut tested = 0;
    for code in 0..=0xffff {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        let result = EmbeddingCache::from_canonical_endpoint(
            "fixture-provider",
            None,
            endpoint,
            &c.to_string(),
        );
        if let Err(err) = result {
            assert_eq!(err, CacheError::InvalidConfiguration);
            excluded.push(code);
        }
        tested += 1;
    }
    assert_eq!(tested, 63488);
    // Rejection set from passing the same scalar values to the unmodified JVM constructor.
    assert_eq!(
        excluded,
        [
            9, 10, 11, 12, 13, 28, 29, 30, 31, 32, 160, 5760, 8192, 8193, 8194, 8195, 8196, 8197,
            8198, 8199, 8200, 8201, 8202, 8232, 8233, 8239, 8287, 12288
        ]
    );
}
