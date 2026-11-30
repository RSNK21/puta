//! The record table ("TOC"): 16-byte entries, 10-byte grouped sub-entries,
//! continuation blocks and sequence numbers.

use crate::bytes::{ByteOrder, Rd};
use std::collections::HashSet;

const TOP_ENTRY: usize = 16;
const SUB_ENTRY: usize = 10;
/// Hard cap on walked entries so hostile tables cannot run away.
const MAX_ENTRIES: usize = 1 << 20;

/// One entry exactly as it appears on disk (for dumps).
#[derive(Debug, Clone)]
pub struct TableEntry {
    /// Nesting depth: 0 for the root table, +1 per continuation/group.
    pub depth: usize,
    /// Payload offset of the entry itself.
    pub at: usize,
    /// A 10-byte sub-entry of a type-1 group.
    pub grouped: bool,
    pub flag: u8,
    pub rtype: u8,
    pub count: u16,
    pub offset: u32,
    /// Byte +11 for top-level entries; the effective element type for sub-entries.
    pub subtype: u8,
    /// Sequence number this entry belongs to (continuation pointers: none).
    pub seq: Option<u32>,
}

/// One stored fragment of a logical record array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordArray {
    pub rtype: u8,
    pub seq: u32,
    pub offset: usize,
    /// Element count as stored (byte length for byte arrays).
    pub count: usize,
}

/// The walked table.
#[derive(Debug, Clone, Default)]
pub struct RecordTable {
    pub entries: Vec<TableEntry>,
    /// Non-empty fragments in table order.
    pub arrays: Vec<RecordArray>,
    /// Record type of every sequence slot, including empty ones (`None` for
    /// type-0 placeholders).
    pub seq_types: Vec<Option<u8>>,
    pub warnings: Vec<String>,
}

struct Frame {
    off: usize,
    n: usize,
    i: usize,
    sub: bool,
    subtype: u8,
    depth: usize,
}

struct Walker<'a> {
    p: &'a [u8],
    seen: HashSet<usize>,
    stack: Vec<Frame>,
    warnings: Vec<String>,
}

impl Walker<'_> {
    /// Queues a nested table; returns false if it was empty or rejected.
    fn push(&mut self, off: usize, n: usize, sub: bool, subtype: u8, depth: usize) -> bool {
        if off == 0 || n == 0 {
            return false;
        }
        if !self.seen.insert(off) {
            self.warnings.push(format!(
                "record table at {off:#x} referenced twice; skipped"
            ));
            return false;
        }
        let size = if sub { SUB_ENTRY } else { TOP_ENTRY };
        let avail = self.p.len().saturating_sub(off) / size;
        if avail < n {
            self.warnings.push(format!(
                "record table at {off:#x} claims {n} entries but only {avail} fit"
            ));
        }
        if avail == 0 {
            return false;
        }
        self.stack.push(Frame {
            off,
            n: n.min(avail),
            i: 0,
            sub,
            subtype,
            depth,
        });
        true
    }
}

impl RecordTable {
    pub fn walk(p: &[u8], bo: ByteOrder, toc_offset: usize, toc_count: usize) -> Self {
        let r = Rd::new(p, bo);
        let mut t = RecordTable::default();
        let mut w = Walker {
            p,
            seen: HashSet::new(),
            stack: Vec::new(),
            warnings: Vec::new(),
        };
        let mut seq: u32 = 0;
        w.push(toc_offset, toc_count, false, 0, 0);

        while let Some(f) = w.stack.last_mut() {
            if f.i >= f.n || t.entries.len() >= MAX_ENTRIES {
                let done = w.stack.pop();
                // Finishing a group closes its sequence slot.
                if matches!(done, Some(Frame { sub: true, .. })) {
                    seq += 1;
                }
                continue;
            }
            let size = if f.sub { SUB_ENTRY } else { TOP_ENTRY };
            let at = f.off + f.i * size;
            f.i += 1;
            let (sub, subtype, depth) = (f.sub, f.subtype, f.depth);
            let flag = r.u8(at);
            let rtype = r.u8(at + 1);
            let count = r.u16(at + 2);
            let offset = r.u32(at + 4);
            if sub {
                // Fragments share the group's sequence number and element type.
                let ty = if subtype != 0 { subtype } else { rtype };
                t.entries.push(TableEntry {
                    depth,
                    at,
                    grouped: true,
                    flag,
                    rtype,
                    count,
                    offset,
                    subtype: ty,
                    seq: Some(seq),
                });
                if count > 0 && offset != 0 {
                    t.arrays.push(RecordArray {
                        rtype: ty,
                        seq,
                        offset: offset as usize,
                        count: count as usize,
                    });
                }
                continue;
            }
            let entry_subtype = r.u8(at + 11);
            let mut e = TableEntry {
                depth,
                at,
                grouped: false,
                flag,
                rtype,
                count,
                offset,
                subtype: entry_subtype,
                seq: None,
            };
            match rtype {
                0 if count == 0 => {
                    e.seq = Some(seq);
                    t.set_seq_type(seq, None);
                    seq += 1;
                    t.entries.push(e);
                }
                0 => {
                    t.entries.push(e);
                    w.push(offset as usize, count as usize, false, 0, depth + 1);
                }
                1 => {
                    e.seq = Some(seq);
                    t.set_seq_type(seq, Some(entry_subtype));
                    t.entries.push(e);
                    if !w.push(
                        offset as usize,
                        count as usize,
                        true,
                        entry_subtype,
                        depth + 1,
                    ) {
                        // An empty or rejected group still uses its slot.
                        seq += 1;
                    }
                }
                _ => {
                    e.seq = Some(seq);
                    t.set_seq_type(seq, Some(rtype));
                    if count > 0 && offset != 0 {
                        t.arrays.push(RecordArray {
                            rtype,
                            seq,
                            offset: offset as usize,
                            count: count as usize,
                        });
                    }
                    seq += 1;
                    t.entries.push(e);
                }
            }
        }
        t.warnings = w.warnings;
        t
    }

    fn set_seq_type(&mut self, seq: u32, ty: Option<u8>) {
        let i = seq as usize;
        if self.seq_types.len() <= i {
            self.seq_types.resize(i + 1, None);
        }
        self.seq_types[i] = ty;
    }

    /// Number of entries in the root table.
    pub fn root_len(&self) -> usize {
        self.entries.iter().filter(|e| e.depth == 0).count()
    }

    pub fn of_type(&self, rtype: u8) -> impl Iterator<Item = &RecordArray> {
        self.arrays.iter().filter(move |a| a.rtype == rtype)
    }

    pub fn of_seq(&self, seq: u32) -> impl Iterator<Item = &RecordArray> {
        self.arrays.iter().filter(move |a| a.seq == seq)
    }

    /// Sequence numbers holding arrays of `rtype`, in first-seen order.
    pub fn seqs_of_type(&self, rtype: u8) -> Vec<u32> {
        let mut v: Vec<u32> = Vec::new();
        for a in self.of_type(rtype) {
            if !v.contains(&a.seq) {
                v.push(a.seq);
            }
        }
        v
    }

    /// Type of a sequence slot, whether or not it holds any data.
    pub fn seq_type(&self, seq: u32) -> Option<u8> {
        self.seq_types.get(seq as usize).copied().flatten()
    }
}

/// Splits all fragments of `seq` with element type `rtype` into `size`-byte
/// elements, concatenated in table order. Fragments are clipped to the
/// payload; a trailing short element is kept only if `allow_short`.
pub fn elements<'a>(
    p: &'a [u8],
    t: &RecordTable,
    seq: u32,
    rtype: u8,
    size: usize,
    allow_short: bool,
) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    if size == 0 {
        return out;
    }
    for a in t.of_seq(seq).filter(|a| a.rtype == rtype) {
        for i in 0..a.count {
            let Some(start) = i.checked_mul(size).and_then(|x| x.checked_add(a.offset)) else {
                break;
            };
            if start >= p.len() {
                break;
            }
            let end = start.saturating_add(size);
            if end <= p.len() {
                out.push(&p[start..end]);
            } else {
                if allow_short {
                    out.push(&p[start..]);
                }
                break;
            }
        }
    }
    out
}

/// All elements of every array of `rtype`, in table order.
pub fn all_elements<'a>(p: &'a [u8], t: &RecordTable, rtype: u8, size: usize) -> Vec<&'a [u8]> {
    t.seqs_of_type(rtype)
        .into_iter()
        .flat_map(|s| elements(p, t, s, rtype, size, false))
        .collect()
}

/// Concatenates every byte-array fragment (element size 1) of `seq` whose
/// type is in `types`.
pub fn bytes_of(p: &[u8], t: &RecordTable, seq: u32, types: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for a in t.of_seq(seq).filter(|a| types.contains(&a.rtype)) {
        let start = a.offset.min(p.len());
        let end = a.offset.saturating_add(a.count).min(p.len());
        out.extend_from_slice(&p[start..end]);
    }
    out
}
