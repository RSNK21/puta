//! Bounds-safe, endian-aware field access. Out-of-range reads yield zero so a
//! short or corrupt record never panics; callers validate array extents first.

/// Byte order of the PageMaker payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    /// Windows files (`FF 99` marker).
    Little,
    /// Macintosh files (`99 FF` marker).
    Big,
}

/// A rectangle in raw file units (twips), already de-swapped for Mac files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TwipRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl TwipRect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[derive(Clone, Copy)]
/// Endian-aware view over one record.
pub struct Rd<'a> {
    pub b: &'a [u8],
    pub bo: ByteOrder,
}

impl<'a> Rd<'a> {
    pub fn new(b: &'a [u8], bo: ByteOrder) -> Self {
        Self { b, bo }
    }

    fn arr<const N: usize>(&self, o: usize) -> Option<[u8; N]> {
        self.b.get(o..o.checked_add(N)?)?.try_into().ok()
    }

    pub fn u8(&self, o: usize) -> u8 {
        self.b.get(o).copied().unwrap_or(0)
    }

    pub fn opt_u16(&self, o: usize) -> Option<u16> {
        let a = self.arr::<2>(o)?;
        Some(match self.bo {
            ByteOrder::Little => u16::from_le_bytes(a),
            ByteOrder::Big => u16::from_be_bytes(a),
        })
    }

    pub fn opt_u32(&self, o: usize) -> Option<u32> {
        let a = self.arr::<4>(o)?;
        Some(match self.bo {
            ByteOrder::Little => u32::from_le_bytes(a),
            ByteOrder::Big => u32::from_be_bytes(a),
        })
    }

    pub fn u16(&self, o: usize) -> u16 {
        self.opt_u16(o).unwrap_or(0)
    }
    pub fn i16(&self, o: usize) -> i16 {
        self.u16(o) as i16
    }
    pub fn u32(&self, o: usize) -> u32 {
        self.opt_u32(o).unwrap_or(0)
    }
    pub fn i32(&self, o: usize) -> i32 {
        self.u32(o) as i32
    }

    /// An `(x, y)` pair; Mac files store pairs as `(y, x)`.
    pub fn point(&self, o: usize) -> (i32, i32) {
        let a = i32::from(self.i16(o));
        let b = i32::from(self.i16(o + 2));
        match self.bo {
            ByteOrder::Little => (a, b),
            ByteOrder::Big => (b, a),
        }
    }

    pub fn rect(&self, o: usize) -> TwipRect {
        let (left, top) = self.point(o);
        let (right, bottom) = self.point(o + 4);
        TwipRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// NUL-terminated byte string of at most `max` bytes.
    pub fn cstr(&self, o: usize, max: usize) -> &'a [u8] {
        let s = self.slice(o, max);
        let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        &s[..end]
    }

    /// Up to `n` bytes from `o`, clipped to the buffer.
    pub fn slice(&self, o: usize, n: usize) -> &'a [u8] {
        let start = o.min(self.b.len());
        let end = o.saturating_add(n).min(self.b.len());
        &self.b[start..end]
    }

    /// The trailing u32 (most PageMaker records end with their id).
    pub fn last_u32(&self) -> u32 {
        self.b.len().checked_sub(4).map_or(0, |o| self.u32(o))
    }
}
