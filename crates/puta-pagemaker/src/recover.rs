//! Heuristic text recovery for files whose record layout is unknown (PM3,
//! unrecognised versions): scans for runs of plausible story text.

use crate::model::TextEncoding;
use crate::text::{decode, special, Special};

const MIN_LEN: usize = 12;

fn is_texty(b: u8) -> bool {
    b >= 0x20 && b != 0x7F || matches!(special(b), Some(s) if !matches!(s, Special::Unknown(_)))
}

/// Returns `(raw bytes, decoded text)` for each plausible text run.
pub fn recover(data: &[u8], enc: TextEncoding) -> Vec<(Vec<u8>, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if !is_texty(data[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < data.len() && is_texty(data[i]) {
            i += 1;
        }
        let run = &data[start..i];
        if run.len() < MIN_LEN {
            continue;
        }
        let letters = run
            .iter()
            .filter(|b| b.is_ascii_alphabetic() || **b >= 0xC0)
            .count();
        let spaces = run.iter().filter(|&&b| b == b' ').count();
        // Prose: mostly letters, some spaces, not one repeated filler byte.
        let distinct = {
            let mut seen = [false; 256];
            run.iter().for_each(|&b| seen[b as usize] = true);
            seen.iter().filter(|&&x| x).count()
        };
        if letters * 10 >= run.len() * 6 && spaces > 0 && distinct > 4 {
            out.push((run.to_vec(), decode(run, enc)));
        }
    }
    out
}
