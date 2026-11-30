//! Minimal, lenient OLE2 / Compound File Binary reader: just enough to pull
//! the `PageMaker` stream out of a PM 6.x / 7.0 publication.

use crate::error::{PmError, Result};

pub const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

const FREESECT: u32 = 0xFFFF_FFFF;
const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
const MAXREGSECT: u32 = 0xFFFF_FFFA;

pub fn is_cfb(data: &[u8]) -> bool {
    data.starts_with(&SIGNATURE)
}

fn le16(d: &[u8], o: usize) -> Result<u16> {
    d.get(o..o + 2)
        .and_then(|s| s.try_into().ok())
        .map(u16::from_le_bytes)
        .ok_or(PmError::Truncated {
            what: "compound file",
            offset: o,
        })
}

fn le32(d: &[u8], o: usize) -> Result<u32> {
    d.get(o..o + 4)
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or(PmError::Truncated {
            what: "compound file",
            offset: o,
        })
}

/// A stream directory entry.
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub kind: u8,
    pub start: u32,
    pub size: u64,
}

pub struct CompoundFile<'a> {
    data: &'a [u8],
    shift: u32,
    mini_shift: u32,
    mini_cutoff: u64,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    pub entries: Vec<DirEntry>,
}

impl<'a> CompoundFile<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self> {
        if !is_cfb(data) || data.len() < 512 {
            return Err(PmError::Cfb("missing OLE2 signature or header".into()));
        }
        let shift = u32::from(le16(data, 0x1E)?);
        let mini_shift = u32::from(le16(data, 0x20)?);
        if !(7..=16).contains(&shift) || mini_shift > shift {
            return Err(PmError::Cfb(format!(
                "bad sector shift {shift}/{mini_shift}"
            )));
        }
        let mut cf = CompoundFile {
            data,
            shift,
            mini_shift,
            mini_cutoff: u64::from(le32(data, 0x38)?),
            fat: Vec::new(),
            minifat: Vec::new(),
            entries: Vec::new(),
        };
        let n_fat = le32(data, 0x2C)? as usize;
        let first_dir = le32(data, 0x30)?;
        let first_minifat = le32(data, 0x3C)?;
        let mut difat_sector = le32(data, 0x44)?;

        // Collect FAT sector ids from the header DIFAT and the DIFAT chain.
        let mut fat_sectors = Vec::new();
        for i in 0..109 {
            let s = le32(data, 0x4C + i * 4)?;
            if s <= MAXREGSECT {
                fat_sectors.push(s);
            }
        }
        let per = cf.sector_size() / 4;
        let mut guard = 0;
        while difat_sector <= MAXREGSECT && guard < cf.sector_count() {
            guard += 1;
            let Some(sec) = cf.sector(difat_sector) else {
                break;
            };
            for i in 0..per - 1 {
                let s = le32(sec, i * 4)?;
                if s <= MAXREGSECT {
                    fat_sectors.push(s);
                }
            }
            difat_sector = le32(sec, (per - 1) * 4)?;
        }
        fat_sectors.truncate(n_fat.max(1).min(fat_sectors.len()));
        for s in fat_sectors {
            if let Some(sec) = cf.sector(s) {
                for i in 0..per {
                    cf.fat.push(le32(sec, i * 4)?);
                }
            }
        }

        let dir = cf.read_chain(first_dir, None)?;
        for chunk in dir.as_chunks::<128>().0 {
            let chunk = &chunk[..];
            let kind = chunk[0x42];
            if kind == 0 {
                continue;
            }
            let name_len = (le16(chunk, 0x40)? as usize).min(64);
            let units: Vec<u16> = chunk[..name_len]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&u| u != 0)
                .collect();
            let lo = u64::from(le32(chunk, 0x78)?);
            let hi = u64::from(le32(chunk, 0x7C)?);
            // Version-3 files may leave garbage in the high size word.
            let size = if shift == 9 { lo } else { lo | (hi << 32) };
            cf.entries.push(DirEntry {
                name: String::from_utf16_lossy(&units),
                kind,
                start: le32(chunk, 0x74)?,
                size,
            });
        }
        if first_minifat <= MAXREGSECT {
            let mf = cf.read_chain(first_minifat, None)?;
            cf.minifat = mf
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect();
        }
        Ok(cf)
    }

    fn sector_size(&self) -> usize {
        1usize << self.shift
    }

    fn sector_count(&self) -> usize {
        self.data.len() >> self.shift
    }

    fn sector(&self, id: u32) -> Option<&'a [u8]> {
        let size = self.sector_size();
        let start = (id as usize).checked_add(1)?.checked_mul(size)?;
        // The last sector of a file is sometimes short; accept it.
        let end = start.checked_add(size)?.min(self.data.len());
        if start >= end {
            return None;
        }
        self.data.get(start..end)
    }

    fn read_chain(&self, start: u32, limit: Option<u64>) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut cur = start;
        let mut steps = 0usize;
        while cur != ENDOFCHAIN && cur != FREESECT {
            if cur > MAXREGSECT {
                break;
            }
            steps += 1;
            if steps > self.fat.len().max(1) + 1 {
                return Err(PmError::Cfb("FAT chain loop".into()));
            }
            let sec = self
                .sector(cur)
                .ok_or_else(|| PmError::Cfb(format!("sector {cur} beyond end of file")))?;
            out.extend_from_slice(sec);
            if limit.is_some_and(|l| out.len() as u64 >= l) {
                break;
            }
            cur = *self.fat.get(cur as usize).unwrap_or(&ENDOFCHAIN);
        }
        if let Some(l) = limit {
            if (out.len() as u64) < l {
                return Err(PmError::Cfb(
                    "stream shorter than its directory size".into(),
                ));
            }
            out.truncate(l as usize);
        }
        Ok(out)
    }

    fn read_mini(&self, start: u32, size: u64) -> Result<Vec<u8>> {
        let root = self
            .entries
            .iter()
            .find(|e| e.kind == 5)
            .ok_or_else(|| PmError::Cfb("no root entry".into()))?;
        let mini = self.read_chain(root.start, Some(root.size))?;
        let msz = 1usize << self.mini_shift;
        let mut out = Vec::new();
        let mut cur = start;
        let mut steps = 0usize;
        while cur <= MAXREGSECT && (out.len() as u64) < size {
            steps += 1;
            if steps > self.minifat.len() + 1 {
                return Err(PmError::Cfb("mini FAT chain loop".into()));
            }
            let o = cur as usize * msz;
            let chunk = mini
                .get(o..o + msz)
                .ok_or_else(|| PmError::Cfb("mini sector out of range".into()))?;
            out.extend_from_slice(chunk);
            cur = *self.minifat.get(cur as usize).unwrap_or(&ENDOFCHAIN);
        }
        if (out.len() as u64) < size {
            return Err(PmError::Cfb("mini stream shorter than its size".into()));
        }
        out.truncate(size as usize);
        Ok(out)
    }

    pub fn read_entry(&self, e: &DirEntry) -> Result<Vec<u8>> {
        if e.size < self.mini_cutoff {
            self.read_mini(e.start, e.size)
        } else {
            self.read_chain(e.start, Some(e.size))
        }
    }

    /// Finds a stream by name, ignoring leading control characters and case.
    pub fn find_stream(&self, name: &str) -> Option<&DirEntry> {
        self.entries.iter().find(|e| {
            e.kind == 2
                && e.name
                    .trim_start_matches(|c: char| (c as u32) < 0x20)
                    .eq_ignore_ascii_case(name)
        })
    }
}
