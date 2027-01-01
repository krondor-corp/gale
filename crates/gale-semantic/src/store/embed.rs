//! Incremental and historical embedding generation for free-text node attributes.

use std::collections::HashSet;

use chrono::Utc;
use gale_store::{format_timestamp, Attr, Revision, RevisionRecord};
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::embedder::Embedder;
use crate::error::SemanticError;
use crate::store::migrate::ensure_vec_table;
use crate::store::SemanticStore;
use crate::vector::{f32_slice_to_bytes, validate_vector};

const EMBED_BATCH_SIZE: usize = 256;

/// Which free-text attributes [`embed_traits`] considers for embedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum EmbedScope {
    /// Currently open (`valid_to IS NULL`) free-text attributes.
    Current,
    /// Every free-text attribute across all revisions (open and historical).
    All,
    /// Free-text attributes created strictly after `revision`.
    Since { revision: Revision },
}

/// Summary returned by [`embed_traits`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedReport {
    pub model: String,
    pub dimensions: usize,
    pub scope: EmbedScope,
    pub latest_revision: Revision,
    pub scanned: usize,
    pub embedded: usize,
    pub skipped: usize,
}

/// Embed unembedded free-text node attributes matching `scope` using `embedder`.
///
/// Each embedding is keyed to the attribute row `(node_id, trait_key, revision,
/// attr_id, model)`. Existing embeddings from prior revisions are never deleted
/// or overwritten so as-of queries continue returning historical vectors.
pub fn embed_traits(
    store: &mut SemanticStore,
    embedder: &dyn Embedder,
    scope: EmbedScope,
) -> Result<EmbedReport, SemanticError> {
    let dims = embedder.dimensions();
    if dims == 0 {
        return Err(SemanticError::InvalidDimensions(0));
    }
    let model = embedder.model_name().to_string();
    let latest_revision = RevisionRecord::latest(store.db())?;

    let attrs = match scope {
        EmbedScope::Current => Attr::list_as_of(None, store.db())?,
        EmbedScope::All => Attr::list_all(store.db())?,
        EmbedScope::Since { revision } => Attr::created_after_revision(revision, store.db())?,
    };

    let text_attrs: Vec<(Attr, String)> = attrs
        .into_iter()
        .filter_map(|attr| {
            let text = attr.value.as_str()?.trim().to_string();
            if text.is_empty() {
                None
            } else {
                Some((attr, text))
            }
        })
        .collect();

    let scanned = text_attrs.len();
    let already_embedded = existing_attr_ids_for_model(store, &model)?;

    let mut pending: Vec<(Attr, String)> = Vec::new();
    let mut skipped = 0usize;
    for item in text_attrs {
        if already_embedded.contains(&item.0.id.as_i64()) {
            skipped += 1;
        } else {
            pending.push(item);
        }
    }

    if pending.is_empty() {
        return Ok(EmbedReport {
            model,
            dimensions: dims,
            scope,
            latest_revision,
            scanned,
            embedded: 0,
            skipped,
        });
    }

    // Compute vectors before opening the SQLite write transaction so slow
    // neural inference never holds a SQLite write lock.
    let mut computed: Vec<(Attr, Vec<f32>)> = Vec::with_capacity(pending.len());
    for chunk in pending.chunks(EMBED_BATCH_SIZE) {
        let texts: Vec<&str> = chunk.iter().map(|(_, t)| t.as_str()).collect();
        let vectors = embedder.embed_batch(&texts)?;
        if vectors.len() != chunk.len() {
            return Err(SemanticError::Embedder {
                message: format!(
                    "embedder returned {} vectors for {} inputs",
                    vectors.len(),
                    chunk.len()
                ),
            });
        }
        for ((attr, _), vec) in chunk.iter().zip(vectors) {
            validate_vector(&vec, dims)?;
            computed.push((attr.clone(), vec));
        }
    }

    let vec_table = ensure_vec_table(store.db().conn(), dims)?;
    let now_str = format_timestamp(Utc::now());
    let insert_vec_sql = format!("INSERT INTO {vec_table} (rowid, embedding) VALUES (?1, ?2)");

    // Take the write lock now, so a concurrent writer waits (busy_timeout)
    // instead of failing when this transaction's first write upgrades it.
    let tx = store
        .db_mut()
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut embedded = 0usize;
    {
        let mut insert_meta = tx.prepare(
            "INSERT INTO embeddings (node_id, trait_key, revision, attr_id, model, dims, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        let mut insert_vec = tx.prepare(&insert_vec_sql)?;

        for (attr, vec) in &computed {
            insert_meta.execute(params![
                attr.node_id.as_i64(),
                attr.key.as_str(),
                attr.created_revision.as_i64(),
                attr.id.as_i64(),
                &model,
                dims as i64,
                &now_str,
            ])?;
            let emb_id = tx.last_insert_rowid();
            let blob = f32_slice_to_bytes(vec);
            insert_vec.execute(params![emb_id, blob])?;
            embedded += 1;
        }
    }
    tx.commit()?;

    Ok(EmbedReport {
        model,
        dimensions: dims,
        scope,
        latest_revision,
        scanned,
        embedded,
        skipped,
    })
}

fn existing_attr_ids_for_model(
    store: &SemanticStore,
    model: &str,
) -> Result<HashSet<i64>, SemanticError> {
    let mut stmt = store
        .db()
        .conn()
        .prepare("SELECT attr_id FROM embeddings WHERE model = ?1")?;
    let rows = stmt.query_map(params![model], |row| row.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}
