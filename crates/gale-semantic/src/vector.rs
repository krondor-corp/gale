//! Safe little-endian `f32` vector encoding and vector math helpers.

use crate::error::SemanticError;

/// Encode a slice of `f32` into little-endian raw bytes for `sqlite-vec`.
pub(crate) fn f32_slice_to_bytes(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(std::mem::size_of_val(vec));
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

/// Decode little-endian raw bytes returned by `sqlite-vec` back into `Vec<f32>`.
pub(crate) fn bytes_to_f32_vec(bytes: &[u8]) -> Result<Vec<f32>, SemanticError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(SemanticError::CorruptVector {
            byte_len: bytes.len(),
        });
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&chunk| f32::from_le_bytes(chunk))
        .collect())
}

/// Verify that `vec` has length `expected_dims` and contains only finite floats.
pub(crate) fn validate_vector(vec: &[f32], expected_dims: usize) -> Result<(), SemanticError> {
    if vec.len() != expected_dims {
        return Err(SemanticError::DimensionMismatch {
            expected: expected_dims,
            actual: vec.len(),
        });
    }
    if vec.iter().any(|v| !v.is_finite()) {
        return Err(SemanticError::NonFiniteVector);
    }
    Ok(())
}

/// L2-normalize `vec` in place. Returns `true` if the vector had positive norm.
pub(crate) fn l2_normalize(vec: &mut [f32]) -> bool {
    let norm_sq: f64 = vec.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    if norm_sq <= 0.0 || !norm_sq.is_finite() {
        return false;
    }
    let inv = (1.0 / norm_sq.sqrt()) as f32;
    for v in vec.iter_mut() {
        *v *= inv;
    }
    true
}

/// Compute the L2-normalized centroid of one or more vectors of equal dimension.
pub(crate) fn normalized_centroid(
    vectors: &[Vec<f32>],
    dims: usize,
) -> Result<Vec<f32>, SemanticError> {
    if vectors.is_empty() {
        return Err(SemanticError::Embedder {
            message: "cannot compute centroid of zero vectors".to_string(),
        });
    }
    if vectors.len() == 1 {
        validate_vector(&vectors[0], dims)?;
        let mut out = vectors[0].clone();
        l2_normalize(&mut out);
        return Ok(out);
    }
    let mut accum = vec![0.0f64; dims];
    for vec in vectors {
        validate_vector(vec, dims)?;
        for (acc, &v) in accum.iter_mut().zip(vec.iter()) {
            *acc += f64::from(v);
        }
    }
    let mut out: Vec<f32> = accum.into_iter().map(|v| v as f32).collect();
    if !l2_normalize(&mut out) {
        // Degenerate cancellation (e.g. opposite vectors); fall back to first vector.
        out = vectors[0].clone();
        l2_normalize(&mut out);
    }
    Ok(out)
}

/// Cosine similarity between two equal-length vectors, clamped to `[-1.0, 1.0]`.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> Result<f64, SemanticError> {
    if a.len() != b.len() {
        return Err(SemanticError::DimensionMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    let mut dot = 0.0f64;
    let mut norm_a = 0.0f64;
    let mut norm_b = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let fx = f64::from(x);
        let fy = f64::from(y);
        dot += fx * fy;
        norm_a += fx * fx;
        norm_b += fy * fy;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        return Ok(0.0);
    }
    Ok((dot / denom).clamp(-1.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_blob_round_trips_losslessly() {
        let original = vec![0.0f32, -1.25, 3.5, f32::MIN_POSITIVE, 0.123_456];
        let bytes = f32_slice_to_bytes(&original);
        let decoded = bytes_to_f32_vec(&bytes).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn corrupt_byte_length_is_rejected() {
        assert!(matches!(
            bytes_to_f32_vec(&[1, 2, 3]),
            Err(SemanticError::CorruptVector { byte_len: 3 })
        ));
    }

    #[test]
    fn centroid_of_unit_vectors_is_unit_length() {
        let a = vec![1.0f32, 0.0, 0.0];
        let b = vec![0.0f32, 1.0, 0.0];
        let c = normalized_centroid(&[a, b], 3).unwrap();
        let norm: f32 = c.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-6);
        assert!((c[0] - c[1]).abs() < 1e-6);
    }
}
