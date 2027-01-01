//! Pluggable text embedding backends behind the [`Embedder`] trait.

#[cfg(feature = "fastembed")]
mod fastembed;
mod hash;

#[cfg(feature = "fastembed")]
pub use fastembed::{FastEmbedModel, FastEmbedder};
pub use hash::{HashEmbedder, DEFAULT_HASH_DIMENSIONS};

use crate::error::SemanticError;

/// Produces dense fixed-dimension `f32` embeddings for free-text traits.
pub trait Embedder: Send + Sync {
    /// Stable model identifier persisted alongside vectors so embeddings from
    /// different models or dimensions never collide.
    fn model_name(&self) -> &str;

    /// Vector dimensionality returned by [`Self::embed_batch`].
    fn dimensions(&self) -> usize;

    /// Embed a batch of texts, returning one L2-normalized vector of length
    /// [`Self::dimensions`] per input in the same order.
    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, SemanticError>;

    /// Embed a single text.
    fn embed_one(&self, text: &str) -> Result<Vec<f32>, SemanticError> {
        let mut out = self.embed_batch(&[text])?;
        out.pop().ok_or_else(|| SemanticError::Embedder {
            message: "embedder returned no vector for single input".to_string(),
        })
    }
}
