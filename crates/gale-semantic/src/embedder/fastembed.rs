//! Local ONNX neural embedder backed by `fastembed` (enabled with `--features fastembed`).

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;

use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};

use crate::embedder::Embedder;
use crate::error::SemanticError;
use crate::vector::l2_normalize;

/// Supported local `fastembed` models (no paid APIs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FastEmbedModel {
    /// `BAAI/bge-small-en-v1.5` (384 dimensions) — fast, compact default.
    #[default]
    BgeSmall,
    /// `sentence-transformers/all-MiniLM-L6-v2` (384 dimensions).
    AllMiniLm,
    /// `BAAI/bge-base-en-v1.5` (768 dimensions).
    BgeBase,
}

impl FastEmbedModel {
    /// Short stable identifier used in CLI flags and stored model names.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BgeSmall => "bge-small",
            Self::AllMiniLm => "all-minilm",
            Self::BgeBase => "bge-base",
        }
    }

    fn to_embedding_model(self) -> EmbeddingModel {
        match self {
            Self::BgeSmall => EmbeddingModel::BGESmallENV15,
            Self::AllMiniLm => EmbeddingModel::AllMiniLML6V2,
            Self::BgeBase => EmbeddingModel::BGEBaseENV15,
        }
    }
}

impl fmt::Display for FastEmbedModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FastEmbedModel {
    type Err = SemanticError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bge-small" | "bge-small-en-v1.5" => Ok(Self::BgeSmall),
            "all-minilm" | "all-minilm-l6-v2" => Ok(Self::AllMiniLm),
            "bge-base" | "bge-base-en-v1.5" => Ok(Self::BgeBase),
            other => Err(SemanticError::Embedder {
                message: format!(
                    "unknown fastembed model `{other}`; expected one of: bge-small, all-minilm, bge-base"
                ),
            }),
        }
    }
}

/// Local neural [`Embedder`] running through `fastembed` / ONNX Runtime.
pub struct FastEmbedder {
    model_name: String,
    dimensions: usize,
    inner: Mutex<TextEmbedding>,
}

impl FastEmbedder {
    /// Initialize the default `BAAI/bge-small-en-v1.5` local model.
    pub fn bge_small() -> Result<Self, SemanticError> {
        Self::new(FastEmbedModel::BgeSmall, None)
    }

    /// Initialize a specific [`FastEmbedModel`], optionally overriding the local
    /// model cache directory.
    pub fn new(model: FastEmbedModel, cache_dir: Option<PathBuf>) -> Result<Self, SemanticError> {
        let fe_model = model.to_embedding_model();
        let (model_name, dimensions) = {
            let info =
                TextEmbedding::get_model_info(&fe_model).map_err(|e| SemanticError::Embedder {
                    message: format!("could not inspect fastembed model {model}: {e}"),
                })?;
            (format!("fastembed:{}", info.model_code), info.dim)
        };
        let mut opts = TextInitOptions::new(fe_model).with_show_download_progress(false);
        if let Some(dir) = cache_dir {
            opts = opts.with_cache_dir(dir);
        }
        let embedding = TextEmbedding::try_new(opts).map_err(|e| SemanticError::Embedder {
            message: format!("failed to initialize fastembed model {model}: {e}"),
        })?;

        Ok(Self {
            model_name,
            dimensions,
            inner: Mutex::new(embedding),
        })
    }
}

impl Embedder for FastEmbedder {
    fn model_name(&self) -> &str {
        &self.model_name
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }

    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, SemanticError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let guard = self.inner.lock().map_err(|_| SemanticError::Embedder {
            message: "fastembed model lock poisoned".to_string(),
        })?;
        let mut vectors = guard
            .embed(texts, None)
            .map_err(|e| SemanticError::Embedder {
                message: format!("fastembed inference failed: {e}"),
            })?;
        for v in &mut vectors {
            l2_normalize(v);
        }
        Ok(vectors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fastembed_model_names_parse_cleanly() {
        assert_eq!(
            "bge-small".parse::<FastEmbedModel>().unwrap(),
            FastEmbedModel::BgeSmall
        );
        assert_eq!(
            "all-minilm".parse::<FastEmbedModel>().unwrap(),
            FastEmbedModel::AllMiniLm
        );
        assert_eq!(
            "bge-base".parse::<FastEmbedModel>().unwrap(),
            FastEmbedModel::BgeBase
        );
        assert!("unknown".parse::<FastEmbedModel>().is_err());
    }
}
