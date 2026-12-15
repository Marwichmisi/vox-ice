//! The `.vox` DICT primitive: `i32 count`, then `count` ×
//! { `i32 len` + key bytes, `i32 len` + value bytes } — **no NUL terminator**
//! (a classic trap for C-string parsers; observed in `MATL`).

use crate::{MAX_DICT_PAIRS, MAX_DICT_STRING};

#[derive(Debug, thiserror::Error)]
pub enum DictError {
    #[error("dict truncated at offset {0}")]
    Truncated(usize),
    #[error("dict count {0} exceeds cap {MAX_DICT_PAIRS}")]
    TooManyPairs(i32),
    #[error("dict string length {0} exceeds cap {MAX_DICT_STRING} or is negative")]
    StringTooLong(i32),
    #[error("dict is not valid UTF-8")]
    InvalidUtf8,
}

fn read_i32(bytes: &[u8], at: &mut usize) -> Result<i32, DictError> {
    let slice = bytes.get(*at..*at + 4).ok_or(DictError::Truncated(*at))?;
    *at += 4;
    Ok(i32::from_le_bytes(slice.try_into().unwrap()))
}

fn read_string(bytes: &[u8], at: &mut usize) -> Result<String, DictError> {
    let len = read_i32(bytes, at)?;
    if !(0..=MAX_DICT_STRING as i32).contains(&len) {
        return Err(DictError::StringTooLong(len));
    }
    let len = len as usize;
    let slice = bytes.get(*at..*at + len).ok_or(DictError::Truncated(*at))?;
    *at += len;
    String::from_utf8(slice.to_vec()).map_err(|_| DictError::InvalidUtf8)
}

/// Parse a DICT starting at `at`; advances `at` past it.
pub fn parse_dict(bytes: &[u8], at: &mut usize) -> Result<Vec<(String, String)>, DictError> {
    let count = read_i32(bytes, at)?;
    if count < 0 || count as usize > MAX_DICT_PAIRS {
        return Err(DictError::TooManyPairs(count));
    }
    let mut pairs = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let k = read_string(bytes, at)?;
        let v = read_string(bytes, at)?;
        pairs.push((k, v));
    }
    Ok(pairs)
}

pub fn encode_dict(pairs: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(pairs.len() as i32).to_le_bytes());
    for (k, v) in pairs {
        out.extend_from_slice(&(k.len() as i32).to_le_bytes());
        out.extend_from_slice(k.as_bytes());
        out.extend_from_slice(&(v.len() as i32).to_le_bytes());
        out.extend_from_slice(v.as_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let pairs = vec![
            ("_type".to_string(), "_metal".to_string()),
            ("_rough".into(), "0.1".into()),
        ];
        let bytes = encode_dict(&pairs);
        let mut at = 0;
        assert_eq!(parse_dict(&bytes, &mut at).unwrap(), pairs);
        assert_eq!(at, bytes.len());
    }

    #[test]
    fn rejects_truncated_and_huge() {
        assert!(parse_dict(&[1, 0, 0], &mut 0).is_err());
        let huge = (999_999i32).to_le_bytes().to_vec();
        assert!(parse_dict(&huge, &mut 0).is_err());
    }
}
