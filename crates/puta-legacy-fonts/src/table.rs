//! Shared reader for the TSV glyph tables in `tables/` (format in `tables/README.md`).

use thiserror::Error;

/// One table row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    /// Legacy byte sequence.
    pub bytes: Vec<u8>,
    /// Glyph class (`consonant`, `vowel`, `sign-pre`, …; kannadi kinds for Kannada).
    pub kind: &'static str,
    /// Unicode value; may be empty.
    pub value: &'static str,
    /// Preference / note column; may be empty.
    pub pref: &'static str,
    /// 1-based line number, for error messages.
    pub line: usize,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum TableError {
    #[error("line {line}: bad hex byte {token:?}")]
    BadHex { line: usize, token: String },
    #[error("line {line}: expected at least 2 tab-separated columns")]
    Columns { line: usize },
}

/// Parses a table. Blank lines and lines starting with `#` are skipped.
pub(crate) fn parse(src: &'static str) -> Result<Vec<Row>, TableError> {
    let mut rows = Vec::new();
    for (i, line) in src.lines().enumerate() {
        let line_no = i + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let codes = cols.next().unwrap_or("");
        let kind = cols.next().ok_or(TableError::Columns { line: line_no })?;
        let value = cols.next().unwrap_or("");
        let pref = cols.next().unwrap_or("");
        let mut bytes = Vec::new();
        for tok in codes.split_whitespace() {
            let b = u8::from_str_radix(tok, 16).map_err(|_| TableError::BadHex {
                line: line_no,
                token: tok.to_string(),
            })?;
            bytes.push(b);
        }
        if bytes.is_empty() {
            return Err(TableError::BadHex {
                line: line_no,
                token: codes.to_string(),
            });
        }
        rows.push(Row {
            bytes,
            kind: kind.trim(),
            value,
            pref: pref.trim(),
            line: line_no,
        });
    }
    Ok(rows)
}

/// Parses a table that ships with the crate; a malformed built-in table is a bug
/// caught by the crate's tests.
pub(crate) fn builtin(src: &'static str) -> Vec<Row> {
    match parse(src) {
        Ok(rows) => rows,
        Err(e) => panic!("built-in glyph table is malformed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows() {
        let rows = parse("# c\n50\tconsonant\tक\n4A 4B\tsign-post\t\u{093E}\tread\n").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].bytes, vec![0x4A, 0x4B]);
        assert_eq!(rows[1].pref, "read");
        assert!(parse("ZZ\tconsonant\tक").is_err());
    }
}
