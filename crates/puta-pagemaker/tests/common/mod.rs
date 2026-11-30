//! Synthetic PageMaker payload builder used by the tests.
#![allow(dead_code)]

/// Record sizes of the version being synthesised.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub ver_byte: u8,
    pub word: u16,
    pub page: usize,
    pub shape: usize,
    pub text_block: usize,
    pub font: usize,
    pub char_run: usize,
    pub para_run: usize,
    pub colour: usize,
    pub style: usize,
    pub style_name_at: usize,
    pub frame_u32: bool,
}

pub const PM65: Sizes = Sizes {
    ver_byte: 0x33,
    word: 0x0632,
    page: 472,
    shape: 258,
    text_block: 36,
    font: 94,
    char_run: 30,
    para_run: 80,
    colour: 210,
    style: 334,
    style_name_at: 276,
    frame_u32: true,
};
pub const PM6: Sizes = Sizes {
    ver_byte: 0x32,
    word: 0x0600,
    shape: 136,
    ..PM65
};
pub const PM5: Sizes = Sizes {
    ver_byte: 0x2F,
    word: 0x0500,
    page: 290,
    shape: 78,
    para_run: 76,
    colour: 86,
    frame_u32: false,
    ..PM65
};
pub const PM4: Sizes = Sizes {
    ver_byte: 0x2A,
    word: 0x0400,
    page: 286,
    shape: 58,
    text_block: 34,
    font: 144,
    char_run: 26,
    para_run: 70,
    colour: 64,
    style: 320,
    style_name_at: 262,
    frame_u32: false,
};

/// One record being filled in, honouring byte order and Mac pair swapping.
pub struct Rec {
    pub b: Vec<u8>,
    be: bool,
}

impl Rec {
    pub fn u8(&mut self, o: usize, v: u8) -> &mut Self {
        self.b[o] = v;
        self
    }
    pub fn u16(&mut self, o: usize, v: u16) -> &mut Self {
        let x = if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        };
        self.b[o..o + 2].copy_from_slice(&x);
        self
    }
    pub fn i16(&mut self, o: usize, v: i16) -> &mut Self {
        self.u16(o, v as u16)
    }
    pub fn u32(&mut self, o: usize, v: u32) -> &mut Self {
        let x = if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        };
        self.b[o..o + 4].copy_from_slice(&x);
        self
    }
    pub fn point(&mut self, o: usize, x: i16, y: i16) -> &mut Self {
        if self.be {
            self.i16(o, y).i16(o + 2, x)
        } else {
            self.i16(o, x).i16(o + 2, y)
        }
    }
    pub fn rect(&mut self, o: usize, l: i16, t: i16, r: i16, b: i16) -> &mut Self {
        self.point(o, l, t).point(o + 4, r, b)
    }
    pub fn str(&mut self, o: usize, s: &[u8]) -> &mut Self {
        self.b[o..o + s.len()].copy_from_slice(s);
        self
    }
    pub fn last_u32(&mut self, v: u32) -> &mut Self {
        let o = self.b.len() - 4;
        self.u32(o, v)
    }
    pub fn done(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.b)
    }
}

pub struct Builder {
    pub be: bool,
    pub data: Vec<u8>,
    pub entries: Vec<[u8; 16]>,
    sizes: Sizes,
}

impl Builder {
    pub fn new(be: bool, sizes: Sizes) -> Self {
        let mut data = vec![0u8; 0x80];
        data[6..8].copy_from_slice(if be { &[0x99, 0xFF] } else { &[0xFF, 0x99] });
        data[0x2A] = sizes.ver_byte;
        data[0x6C..0x6E].copy_from_slice(if be { b"PM" } else { b"MP" });
        let w = if be {
            sizes.word.to_be_bytes()
        } else {
            sizes.word.to_le_bytes()
        };
        data[0x6E..0x70].copy_from_slice(&w);
        Self {
            be,
            data,
            entries: Vec::new(),
            sizes,
        }
    }

    pub fn rec(&self, size: usize) -> Rec {
        Rec {
            b: vec![0; size],
            be: self.be,
        }
    }

    fn w16(&self, v: u16) -> [u8; 2] {
        if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }
    fn w32(&self, v: u32) -> [u8; 4] {
        if self.be {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    pub fn blob(&mut self, bytes: &[u8]) -> u32 {
        while !self.data.len().is_multiple_of(16) {
            self.data.push(0);
        }
        let off = self.data.len() as u32;
        self.data.extend_from_slice(bytes);
        off
    }

    pub fn entry(&self, t: u8, count: u16, off: u32, sub: u8) -> [u8; 16] {
        let mut e = [0u8; 16];
        e[1] = t;
        e[2..4].copy_from_slice(&self.w16(count));
        e[4..8].copy_from_slice(&self.w32(off));
        e[8] = 0xFF;
        e[9] = 0xFF;
        e[10] = 1;
        e[11] = sub;
        e
    }

    pub fn array(&mut self, t: u8, elems: &[Vec<u8>]) {
        let off = self.blob(&elems.concat());
        let e = self.entry(t, elems.len() as u16, off, t);
        self.entries.push(e);
    }

    pub fn bytes(&mut self, t: u8, bytes: &[u8]) {
        let off = self.blob(bytes);
        let e = self.entry(t, bytes.len() as u16, off, t);
        self.entries.push(e);
    }

    pub fn empty(&mut self, t: u8) {
        let e = self.entry(t, 0, 0, t);
        self.entries.push(e);
    }

    pub fn placeholder(&mut self) {
        let e = self.entry(0, 0, 0, 0);
        self.entries.push(e);
    }

    /// A type-1 group whose fragments share one sequence number.
    pub fn group(&mut self, t: u8, frags: &[Vec<Vec<u8>>]) {
        let mut subs = Vec::new();
        for f in frags {
            let off = self.blob(&f.concat());
            let mut s = [0u8; 10];
            s[1] = t;
            s[2..4].copy_from_slice(&self.w16(f.len() as u16));
            s[4..8].copy_from_slice(&self.w32(off));
            subs.extend_from_slice(&s);
        }
        let off = self.blob(&subs);
        let e = self.entry(1, frags.len() as u16, off, t);
        self.entries.push(e);
    }

    fn header(&mut self, count: u16, off: u32) {
        let c = self.w16(count);
        let o = self.w32(off);
        self.data[0x2E..0x30].copy_from_slice(&c);
        self.data[0x30..0x34].copy_from_slice(&o);
    }

    pub fn finish(mut self) -> Vec<u8> {
        let toc: Vec<u8> = self.entries.concat();
        let off = self.blob(&toc);
        let n = self.entries.len() as u16;
        self.header(n, off);
        self.data
    }

    /// Like `finish`, but entries from `split` on live in a continuation table.
    pub fn finish_split(mut self, split: usize) -> Vec<u8> {
        let tail: Vec<u8> = self.entries[split..].concat();
        let tail_off = self.blob(&tail);
        let cont = self.entry(0, (self.entries.len() - split) as u16, tail_off, 0);
        let mut root: Vec<[u8; 16]> = self.entries[..split].to_vec();
        root.push(cont);
        let off = self.blob(&root.concat());
        self.header(root.len() as u16, off);
        self.data
    }

    pub fn sizes(&self) -> Sizes {
        self.sizes
    }
}

pub const TIFF_A: &[u8] = b"II*\0\x08\0\0\0abcd";
pub const TIFF_B: &[u8] = b"efgh";
pub const TEXT: &[u8] = b"Hello\rWorld";

/// Builds a two-page facing Letter document (see `synthetic.rs` for the
/// expected decoded values). Sequence numbers are noted per entry.
pub fn sample(be: bool, sz: Sizes) -> Builder {
    let mut b = Builder::new(be, sz);
    // 0 settings
    let st = b
        .rec(2496)
        .u16(0x30, 2)
        .u16(0x32, 1)
        .rect(0x36, -12240, -7920, 0, 7920)
        .rect(0x3E, 0, -7920, 12240, 7920)
        .u16(0x8AE, 3)
        .rect(0x8BA, -11160, -6840, -1440, 6840)
        .rect(0x8C2, 1440, -6840, 11160, 6840)
        .done();
    b.array(0x18, &[st]);
    // 1 pages: right page (shapes seq 7), left page (shapes seq 8)
    let mut p1 = b.rec(sz.page);
    p1.u16(2, 7);
    let mut p2 = b.rec(sz.page);
    p2.u16(2, 8);
    if sz.page == 472 {
        p1.u16(0x12, 2)
            .i16(0x1E, 240)
            .i16(0x74, 1440)
            .i16(0x76, 6180)
            .i16(0x78, 6420)
            .i16(0x7A, 11160)
            .u8(0x1BC, 2)
            .rect(0x1C8, 1440, -6840, 11160, 6840);
        p2.u8(0x1BC, 1);
    }
    let (p1, p2) = (p1.done(), p2.done());
    b.array(0x05, &[p1, p2]);
    // 2 text block -> frames 9, lines 10, text 11, chars 12, paras 13, tabs 14
    let mut tb = b.rec(sz.text_block);
    for (i, s) in [9u16, 10, 11, 12, 13, 14].iter().enumerate() {
        tb.u16(i * 2, *s);
    }
    let tb = tb.last_u32(9).done();
    b.array(0x1A, &[tb]);
    // 3 fonts: two fragments
    let font = |b: &Builder, n: &[u8]| b.rec(sz.font).str(0, n).done();
    let f = vec![
        vec![font(&b, b"Arial"), font(&b, b"Praja")],
        vec![font(&b, b"Nudi Akshara")],
    ];
    b.group(0x13, &f);
    // 4 colours
    let mut cols = vec![
        b.rec(sz.colour).str(0, b"None").done(),
        b.rec(sz.colour).str(0, b"Black").done(),
        b.rec(sz.colour).str(0, b"Red").done(),
    ];
    if sz.colour == 210 {
        cols[1] = b
            .rec(210)
            .str(0, b"Black")
            .u8(0x21, 1)
            .u8(0x22, 0x08)
            .u16(0x2C, 0xFFFF)
            .done();
        cols[2] = b
            .rec(210)
            .str(0, b"Red")
            .u8(0x22, 0x18)
            .u8(0x26, 0xFF)
            .done();
    }
    b.array(0x15, &cols);
    // 5 styles
    let style = b
        .rec(sz.style)
        .str(sz.style_name_at, b"Body")
        .last_u32(7)
        .done();
    b.array(0x14, &[style]);
    // 6 xform id 5: 90 degrees, 72x36 pt frame centred at (6000, 1000)
    let x = b
        .rec(26)
        .u32(0, 90_000)
        .rect(10, -720, -360, 720, 360)
        .point(18, 5640, 1720)
        .u32(22, 5)
        .done();
    b.array(0x28, &[x]);
    // 7 shapes of page 1
    let s = sz.shape;
    let mut shapes = Vec::new();
    shapes.push(
        b.rec(s)
            .u8(0, 1)
            .rect(6, 1440, -6480, 4320, -5040)
            .u32(0x1C, 0xFFFF_FFFF)
            .u32(0x20, 9)
            .u32(0x24, 1)
            .last_u32(1)
            .done(),
    );
    let mut poly = b.rec(s);
    poly.u8(0, 0x0C)
        .rect(6, 1440, 0, 2880, 1440)
        .u16(0x2E, 15)
        .u8(0x38, 3);
    shapes.push(poly.last_u32(2).done());
    shapes.push(
        b.rec(s)
            .u8(0, 3)
            .rect(6, 0, 0, 1440, 1440)
            .u16(0x26, 1)
            .u16(0x30, 10)
            .last_u32(3)
            .done(),
    );
    shapes.push(b.rec(s).u8(0, 0x0E).u8(0x28, 2).last_u32(4).done());
    let mut rect = b.rec(s);
    rect.u8(0, 4)
        .u8(4, 2)
        .rect(6, 5280, 280, 6720, 1720)
        .u32(0x1C, 5)
        .u32(0x22, 2560)
        .u8(0x26, 2)
        .u8(0x28, 1)
        .u8(0x2C, 100);
    if s == 258 {
        rect.u8(0xE0, 50);
    }
    shapes.push(rect.last_u32(5).done());
    shapes.push(
        b.rec(s)
            .u8(0, 5)
            .rect(6, 0, 2000, 100, 2100)
            .last_u32(6)
            .done(),
    );
    shapes.push(b.rec(s).u8(0, 0x0E).u8(0x28, 1).last_u32(7).done());
    b.array(0x19, &shapes);
    // 8 shapes of page 2
    let mut pic = b.rec(s);
    pic.u8(0, 6).rect(6, -10800, -6480, -7920, -4320);
    if s >= 78 {
        pic.u16(0x20, 0)
            .u16(0x24, 10)
            .u16(0x26, 10)
            .u16(0x2C, 20)
            .u16(0x2E, 20)
            .u16(0x30, 16);
    } else {
        pic.u16(42, 16);
    }
    let pic = pic.last_u32(9).done();
    let tf2 = b
        .rec(s)
        .u8(0, 1)
        .rect(6, -10800, 0, -7920, 1440)
        .u32(0x1C, 0xFFFF_FFFF)
        .u32(0x20, 9)
        .u32(0x24, 2)
        .last_u32(8)
        .done();
    b.array(0x19, &[tf2, pic]);
    // 9 frames: "Hello\r" then "World"
    let frame = |b: &Builder, n: u32, id: u32| {
        let mut r = b.rec(24);
        if sz.frame_u32 {
            r.u32(0, n);
        } else {
            r.u16(0, n as u16);
        }
        r.u16(4, 1).u32(20, id).done()
    };
    let fr = vec![frame(&b, 6, 1), frame(&b, 5, 2)];
    b.array(0x1B, &fr);
    // 10 lines (empty array), 11 text
    b.empty(0x09);
    b.bytes(0x0D, TEXT);
    // 12 char runs
    let mut c1 = b.rec(sz.char_run);
    c1.u16(0, 6)
        .u16(2, 1)
        .u16(4, 120)
        .u16(6, 0xFFFF)
        .u16(8, 1)
        .u16(10, 1);
    let mut c2 = b.rec(sz.char_run);
    c2.u16(0, 5)
        .u16(2, 2)
        .u16(4, 240)
        .u16(6, 280)
        .u16(8, 2)
        .u16(10, 0x200);
    if sz.ver_byte >= 0x32 {
        c1.u16(12, 0xFFFF).u8(14, 0x7F);
        c2.u16(12, 800)
            .u8(14, 1)
            .i16(16, -25)
            .i16(26, 40)
            .u16(28, 50);
    } else {
        c2.u16(14, 800);
    }
    let crs = vec![c1.done(), c2.done()];
    b.array(0x1C, &crs);
    // 13 paragraph runs
    let pr1 = b
        .rec(sz.para_run)
        .u16(0, 6)
        .u8(3, 2)
        .u32(6, 7)
        .i16(0x0A, 360)
        .done();
    let pr2 = b
        .rec(sz.para_run)
        .u16(0, 5)
        .u8(3, 3)
        .u32(6, 0xFFFF_FFFF)
        .done();
    b.array(0x0B, &[pr1, pr2]);
    // 14 tab slot (placeholder), 15 polygon points
    b.placeholder();
    let pts: Vec<Vec<u8>> = [(1440, 0), (2880, 0), (2880, 1440)]
        .iter()
        .map(|&(x, y)| b.rec(4).point(0, x, y).done())
        .collect();
    b.array(0x11, &pts);
    // 16/17 TIFF data split over two sequences
    b.bytes(0x0E, TIFF_A);
    b.bytes(0x0E, TIFF_B);
    // 18 master, 19 its (empty) shape array, 20 layers
    let mut m = b.rec(508);
    m.str(0, b"A-Master").u16(0x26, 19).last_u32(1);
    let m = m.done();
    b.array(0x2F, &[m]);
    b.empty(0x19);
    let layer = b.rec(46).str(0, b"Default").last_u32(1).done();
    b.array(0x31, &[layer]);
    b
}

/// Wraps `stream` in a minimal version-3 compound file as stream `name`.
pub fn wrap_cfb(stream: &[u8], name: &str) -> Vec<u8> {
    const SS: usize = 512;
    let mut stream = stream.to_vec();
    // Pad to the mini-stream cutoff so the stream lives in regular sectors.
    let size = stream.len().max(4096);
    stream.resize(size, 0);
    let n_data = size.div_ceil(SS);
    let mut f = vec![0u8; SS];
    f[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    f[0x18..0x1A].copy_from_slice(&0x3Eu16.to_le_bytes());
    f[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes());
    f[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
    f[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
    f[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
    f[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
    f[0x30..0x34].copy_from_slice(&1u32.to_le_bytes());
    f[0x38..0x3C].copy_from_slice(&4096u32.to_le_bytes());
    f[0x3C..0x40].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    f[0x44..0x48].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    for i in 0..109 {
        let v: u32 = if i == 0 { 0 } else { 0xFFFF_FFFF };
        f[0x4C + i * 4..0x50 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    // Sector 0: FAT. Sector 1: directory. Sectors 2..: stream.
    let mut fat = vec![0xFFFF_FFFFu32; SS / 4];
    fat[0] = 0xFFFF_FFFD;
    fat[1] = 0xFFFF_FFFE;
    for i in 0..n_data {
        fat[2 + i] = if i + 1 == n_data {
            0xFFFF_FFFE
        } else {
            (3 + i) as u32
        };
    }
    for v in fat {
        f.extend_from_slice(&v.to_le_bytes());
    }
    let mut dir = vec![0u8; SS];
    let mut put = |idx: usize, name: &str, kind: u8, start: u32, size: u32, child: u32| {
        let e = &mut dir[idx * 128..(idx + 1) * 128];
        let units: Vec<u16> = name.encode_utf16().chain([0]).collect();
        for (i, u) in units.iter().enumerate() {
            e[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        e[0x40..0x42].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
        e[0x42] = kind;
        e[0x44..0x48].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        e[0x48..0x4C].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        e[0x4C..0x50].copy_from_slice(&child.to_le_bytes());
        e[0x74..0x78].copy_from_slice(&start.to_le_bytes());
        e[0x78..0x7C].copy_from_slice(&size.to_le_bytes());
    };
    put(0, "Root Entry", 5, 0xFFFF_FFFE, 0, 1);
    put(1, name, 2, 2, size as u32, 0xFFFF_FFFF);
    f.extend_from_slice(&dir);
    f.extend_from_slice(&stream);
    f.resize(SS * (3 + n_data), 0);
    f
}
