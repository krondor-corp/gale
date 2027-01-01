//! Deterministic feature-hashed bag-of-words embedder (zero network, zero ML runtime).
//!
//! Uses Weinberger et al. signed feature hashing with fixed FNV-1a 64-bit hashes
//! over lowercase alphanumeric unigrams and word bigrams, sublinear term-frequency
//! scaling (`1 + ln(tf)`), and L2 normalization. Output is bit-for-bit identical
//! across runs, platforms, and Rust versions.

use std::collections::BTreeMap;

use crate::embedder::Embedder;
use crate::error::SemanticError;
use crate::vector::l2_normalize;

/// Default vector dimensionality for [`HashEmbedder`] (matches `bge-small-en-v1.5`).
pub const DEFAULT_HASH_DIMENSIONS: usize = 384;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const SIGN_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const BIGRAM_WEIGHT: f32 = 0.5;

/// Deterministic feature-hashed bag-of-words [`Embedder`].
///
/// Requires no model downloads or network access and is the default embedder
/// used by the CLI and test suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashEmbedder {
    dims: usize,
    model_name: String,
}

impl HashEmbedder {
    /// Create a hash embedder producing `dims`-dimensional L2-normalized vectors.
    pub fn new(dims: usize) -> Result<Self, SemanticError> {
        if dims == 0 {
            return Err(SemanticError::InvalidDimensions(0));
        }
        Ok(Self {
            dims,
            model_name: format!("hash-bow-v1:{dims}"),
        })
    }

    fn embed_text(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0f32; self.dims];
        let tokens = tokenize(text);

        if tokens.is_empty() {
            // Deterministic non-zero fallback for punctuation-only or empty text.
            let raw = text.trim();
            accumulate_feature(&mut vec, raw.as_bytes(), 1.0);
        } else {
            let mut unigram_counts: BTreeMap<&str, usize> = BTreeMap::new();
            for tok in &tokens {
                *unigram_counts.entry(tok.as_str()).or_insert(0) += 1;
            }
            for (tok, count) in unigram_counts {
                let tf = 1.0 + (count as f32).ln();
                accumulate_feature(&mut vec, tok.as_bytes(), tf);
            }

            if tokens.len() >= 2 {
                let mut bigram_counts: BTreeMap<String, usize> = BTreeMap::new();
                for pair in tokens.windows(2) {
                    let mut bigram = String::with_capacity(pair[0].len() + pair[1].len() + 1);
                    bigram.push_str(&pair[0]);
                    bigram.push('\0');
                    bigram.push_str(&pair[1]);
                    *bigram_counts.entry(bigram).or_insert(0) += 1;
                }
                for (bigram, count) in bigram_counts {
                    let tf = BIGRAM_WEIGHT * (1.0 + (count as f32).ln());
                    accumulate_feature(&mut vec, bigram.as_bytes(), tf);
                }
            }
        }

        if !l2_normalize(&mut vec) {
            // Extremely unlikely exact bucket cancellation; fall back to hashing full text.
            accumulate_feature(&mut vec, text.as_bytes(), 1.0);
            l2_normalize(&mut vec);
        }

        vec
    }
}

impl Default for HashEmbedder {
    fn default() -> Self {
        Self::new(DEFAULT_HASH_DIMENSIONS).expect("DEFAULT_HASH_DIMENSIONS is non-zero")
    }
}

impl Embedder for HashEmbedder {
    fn model_name(&self) -> &str {
        &self.model_name
    }

    fn dimensions(&self) -> usize {
        self.dims
    }

    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, SemanticError> {
        Ok(texts.iter().map(|t| self.embed_text(t)).collect())
    }
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn fnv1a_64(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = FNV_OFFSET_BASIS ^ seed;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn accumulate_feature(vec: &mut [f32], feature: &[u8], weight: f32) {
    let bucket = (fnv1a_64(feature, 0) as usize) % vec.len();
    let sign = if fnv1a_64(feature, SIGN_SEED) & 1 == 0 {
        1.0
    } else {
        -1.0
    };
    vec[bucket] += sign * weight;
}

#[cfg(test)]
mod tests {
    use crate::vector::cosine_similarity;

    use super::*;

    #[test]
    fn hash_embedder_is_strictly_deterministic_and_unit_normalized() {
        let e1 = HashEmbedder::default();
        let e2 = HashEmbedder::default();

        let text = "Bilingual mathematics educator with 8 years in Bronx high schools";
        let v1 = e1.embed_one(text).unwrap();
        let v2 = e2.embed_one(text).unwrap();

        assert_eq!(v1.len(), DEFAULT_HASH_DIMENSIONS);
        assert_eq!(v1, v2);

        let norm: f32 = v1.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5, "expected unit norm, got {norm}");
    }

    #[test]
    fn overlapping_domain_texts_score_much_higher_than_unrelated_texts() {
        let embedder = HashEmbedder::default();
        let alice = embedder
            .embed_one("Bilingual algebra and geometry teacher for Bronx high schools")
            .unwrap();
        let math_vacancy = embedder
            .embed_one("Seeking bilingual high school mathematics teacher for algebra and geometry")
            .unwrap();
        let art_vacancy = embedder
            .embed_one("Elementary ceramics studio and watercolor painting instructor")
            .unwrap();

        let sim_math = cosine_similarity(&alice, &math_vacancy).unwrap();
        let sim_art = cosine_similarity(&alice, &art_vacancy).unwrap();

        assert!(
            sim_math > sim_art + 0.3,
            "expected math vacancy ({sim_math:.3}) to rank well above art vacancy ({sim_art:.3})"
        );
    }

    #[test]
    fn zero_dimensions_are_rejected_and_punctuation_only_text_is_finite() {
        assert!(matches!(
            HashEmbedder::new(0),
            Err(SemanticError::InvalidDimensions(0))
        ));

        let embedder = HashEmbedder::new(64).unwrap();
        let vec = embedder.embed_one("!!! --- ???").unwrap();
        assert_eq!(vec.len(), 64);
        assert!(vec.iter().all(|v| v.is_finite()));
        let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5);
    }
}
