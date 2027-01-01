//! Byte positions stay 64-bit. A viewport never materializes a complete line.
use memchr::memmem;
use std::{fs::File, io, os::windows::fs::FileExt, sync::Arc};

pub const BLOCK: usize = 256 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Utf8,
    Little,
    Big,
    Hex,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Little => "UTF-16 LE",
            Self::Big => "UTF-16 BE",
            Self::Hex => "HEX",
        }
    }
    fn wide(self) -> bool {
        matches!(self, Self::Little | Self::Big)
    }
    pub fn bytes(self, s: &str) -> Vec<u8> {
        match self {
            Self::Little => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Self::Big => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            _ => s.as_bytes().to_vec(),
        }
    }
}
#[derive(Clone)]
pub struct Source {
    pub file: Arc<File>,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
    pub mode: Mode,
    pub bom: u64,
}
#[derive(Debug)]
pub struct Row {
    pub pos: u64,
    pub text: String,
}
fn hex_stride(cols: usize) -> u64 {
    if cols >= 67 {
        16
    } else if cols >= 34 {
        8
    } else {
        4
    }
}
fn read(file: &File, at: u64, n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0; n];
    let mut done = 0;
    while done < n {
        let got = file.seek_read(&mut b[done..], at + done as u64)?;
        if got == 0 {
            break;
        }
        done += got
    }
    b.truncate(done);
    Ok(b)
}
impl Source {
    pub fn open(file: File) -> io::Result<Self> {
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::other("Choose a regular file"));
        }
        let head = read(&file, 0, 8192)?;
        let (mode, bom) = if head.starts_with(&[255, 254]) {
            (Mode::Little, 2)
        } else if head.starts_with(&[254, 255]) {
            (Mode::Big, 2)
        } else if head.starts_with(&[239, 187, 191]) {
            (Mode::Utf8, 3)
        } else if head.contains(&0)
            || head.iter().filter(|&&b| b < 9 || b > 13 && b < 32).count() > head.len() / 16
        {
            (Mode::Hex, 0)
        } else {
            (Mode::Utf8, 0)
        };
        Ok(Self {
            file: Arc::new(file),
            size: meta.len(),
            modified: meta.modified().ok(),
            mode,
            bom,
        })
    }
    pub fn first(&self) -> u64 {
        if self.mode == Mode::Hex {
            0
        } else {
            self.bom.min(self.size)
        }
    }
    pub fn rows(&self, at: u64, cols: usize, limit: usize) -> io::Result<Vec<Row>> {
        let p = at.clamp(self.first(), self.size);
        if self.mode == Mode::Hex {
            let stride = hex_stride(cols);
            let aligned = p / stride * stride;
            let data = read(&self.file, aligned, limit * stride as usize)?;
            return Ok(data
                .chunks(stride as usize)
                .enumerate()
                .map(|(i, b)| {
                    use std::fmt::Write;
                    let mut text = String::with_capacity(70);
                    for j in 0..stride as usize {
                        if j == 8 {
                            text.push(' ')
                        }
                        if let Some(x) = b.get(j) {
                            let _ = write!(text, "{x:02X} ");
                        } else {
                            text.push_str("   ")
                        }
                    }
                    text.push_str("  ");
                    for c in b {
                        text.push(if c.is_ascii_graphic() {
                            *c as char
                        } else {
                            '.'
                        })
                    }
                    Row {
                        pos: aligned + i as u64 * stride,
                        text,
                    }
                })
                .collect());
        }
        let p = if self.mode.wide() { p & !1 } else { p };
        let want = (cols + 3) * limit * 4 + 8;
        let b = read(&self.file, p, want.min(BLOCK))?;
        Ok(wrap(&b, p, self.mode, cols, limit))
    }
    pub fn before(&self, end: u64, cols: usize, count: usize) -> io::Result<u64> {
        if self.mode == Mode::Hex {
            let stride = hex_stride(cols);
            return Ok(end.div_ceil(stride).saturating_sub(count as u64) * stride);
        }
        if count == 0 {
            return Ok(end.min(self.size));
        }
        let end = end.min(self.size);
        let at = end
            .saturating_sub(((cols + 4) * (count + 2) * 4).min(BLOCK) as u64)
            .max(self.first());
        let at = if self.mode.wide() { at & !1 } else { at };
        let b = read(&self.file, at, end.saturating_sub(at) as usize)?;
        // The file may have shrunk after the last paint with Follow off.
        if b.is_empty() {
            return Ok(self.first());
        }
        // No line break means the first visible segment may be in the middle
        // of a multi-gigabyte line. Fill from the current cursor backwards
        // instead of anchoring the wrap to the size of the lookbehind buffer.
        if at > self.first() && !b.contains(&10) && !b.contains(&13) && !b.contains(&9) {
            let mut offsets = Vec::new();
            let mut i = 0;
            while i < b.len() {
                let (ch, n) = symbol(&b[i..], self.mode);
                offsets.push((i, cells(ch)));
                i += n;
            }
            let mut used = 0;
            let mut rows_left = count;
            let mut pos = end;
            for (i, width) in offsets.into_iter().rev() {
                if used + width > cols {
                    rows_left -= 1;
                    if rows_left == 0 {
                        break;
                    }
                    used = 0;
                }
                pos = at + i as u64;
                used += width;
            }
            return Ok(pos);
        }
        let rows = wrap(&b, at, self.mode, cols, usize::MAX);
        Ok(rows
            .get(rows.len().saturating_sub(count))
            .map_or(self.first(), |r| r.pos))
    }
    // Each block owns matches whose first byte lies in its non-overlapping part.
    pub fn find(
        &self,
        key: &[u8],
        start: u64,
        end: u64,
        reverse: bool,
        cancel: impl Fn() -> bool,
    ) -> io::Result<Option<u64>> {
        if key.is_empty() || key.len() > BLOCK {
            return Ok(None);
        }
        let f = memmem::Finder::new(key);
        let rev = memmem::FinderRev::new(key);
        let mut lo = start;
        let mut hi = end.min(self.size);
        while lo < hi {
            if cancel() {
                return Ok(None);
            }
            let (a, b) = if reverse {
                let b = hi;
                hi = lo.max(hi.saturating_sub(BLOCK as u64));
                (hi, b)
            } else {
                let a = lo;
                lo = hi.min(lo + BLOCK as u64);
                (a, lo)
            };
            let len = ((b - a) as usize + key.len() - 1).min((self.size - a) as usize);
            let data = read(&self.file, a, len)?;
            if data.len() < len {
                return Err(io::Error::other("File changed during search"));
            }
            let aligned = |i: usize| !self.mode.wide() || (a + i as u64).is_multiple_of(2);
            if reverse {
                let mut stop = data.len();
                while let Some(i) = rev.rfind(&data[..stop]) {
                    if aligned(i) {
                        return Ok(Some(a + i as u64));
                    }
                    stop = i + key.len() - 1;
                }
            } else {
                let mut from = 0;
                while let Some(n) = f.find(&data[from..]) {
                    let i = from + n;
                    if aligned(i) {
                        return Ok(Some(a + i as u64));
                    }
                    from = i + 1;
                }
            }
        }
        Ok(None)
    }
}
fn unit(s: &[u8], mode: Mode) -> u16 {
    if mode == Mode::Little {
        u16::from_le_bytes([s[0], s[1]])
    } else {
        u16::from_be_bytes([s[0], s[1]])
    }
}
fn symbol(s: &[u8], mode: Mode) -> (char, usize) {
    let bad = char::REPLACEMENT_CHARACTER;
    if mode.wide() {
        if s.len() < 2 {
            return (bad, 1);
        }
        let v = unit(s, mode);
        if (0xd800..=0xdbff).contains(&v) && s.len() >= 4 {
            let next = unit(&s[2..], mode);
            if (0xdc00..=0xdfff).contains(&next) {
                return (
                    char::from_u32(65536 + ((v as u32 - 0xd800) << 10) + next as u32 - 0xdc00)
                        .unwrap_or(bad),
                    4,
                );
            }
        }
        return (char::from_u32(v as u32).unwrap_or(bad), 2);
    }
    if s[0] < 128 {
        return (s[0] as char, 1);
    }
    let width = s[0].leading_ones() as usize;
    if (2..=4).contains(&width)
        && s.len() >= width
        && let Ok(t) = std::str::from_utf8(&s[..width])
    {
        return (t.chars().next().unwrap_or(bad), width);
    }
    (bad, 1)
}
// Reserve two cells for wide glyphs and font fallback, including surrogate pairs.
fn cells(ch: char) -> usize {
    if (ch as u32) >= 0x1100 { 2 } else { 1 }
}
fn wrap(b: &[u8], base: u64, mode: Mode, cols: usize, limit: usize) -> Vec<Row> {
    let mut i = 0;
    if mode == Mode::Utf8 && base > 0 {
        while i < b.len().min(3) && b[i] & 192 == 128 {
            i += 1
        }
    }
    let mut rows = Vec::new();
    while i < b.len() && rows.len() < limit {
        let pos = base + i as u64;
        let mut text = String::new();
        let mut col = 0;
        while i < b.len() {
            let (ch, n) = symbol(&b[i..], mode);
            if ch == '\r' || ch == '\n' {
                i += n;
                if ch == '\r' && i < b.len() {
                    let (next, w) = symbol(&b[i..], mode);
                    if next == '\n' {
                        i += w
                    }
                }
                break;
            }
            if col > 0 && col + cells(ch) > cols.max(1) {
                break;
            }
            i += n;
            if ch == '\t' {
                let width = (4 - col % 4).min(cols.saturating_sub(col));
                text.push_str(&" ".repeat(width));
                col += width;
            } else {
                text.push(if ch.is_control() { '·' } else { ch });
                col += cells(ch);
            }
        }
        rows.push(Row { pos, text })
    }
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample(data: &[u8]) -> Source {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "skimflare-fixture-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .custom_flags(0x04000000)
            .open(p)
            .unwrap();
        file.write_all(data).unwrap();
        Source::open(file).unwrap()
    }
    #[test]
    fn block_edges() {
        let mut b = vec![b'x'; BLOCK * 2 + 9];
        for p in [BLOCK - 2, BLOCK + 7] {
            b[p..p + 4].copy_from_slice(b"ABCD")
        }
        let f = sample(&b);
        assert_eq!(
            f.find(b"ABCD", 0, f.size, false, || false).unwrap(),
            Some(BLOCK as u64 - 2)
        );
        assert_eq!(
            f.find(b"ABCD", 0, f.size, true, || false).unwrap(),
            Some(BLOCK as u64 + 7)
        );
        assert_eq!(
            f.find(b"ABCD", 0, BLOCK as u64 - 2, true, || false)
                .unwrap(),
            None
        );
        assert_eq!(f.find(b"ABCD", 0, f.size, false, || true).unwrap(), None);
    }
    #[test]
    fn text() {
        for mode in [Mode::Little, Mode::Big, Mode::Utf8] {
            let f = sample(&mode.bytes("\u{feff}Žluť🐈\r\n\nz"));
            let r = f.rows(f.first(), 6, 10).unwrap();
            assert_eq!(
                r.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(),
                ["Žluť🐈", "", "z"]
            );
            assert_eq!(f.before(f.size, 6, 1).unwrap(), r[2].pos);
            assert_eq!(
                f.find(&mode.bytes("🐈"), f.first(), f.size, true, || false)
                    .unwrap(),
                Some(mode.bytes("\u{feff}Žluť").len() as u64)
            );
        }
    }
    #[test]
    fn tail_uses_whole_rows() {
        let source = sample("東".repeat(10_000).as_bytes());
        let start = source.before(source.size, 89, 23).unwrap();
        let rows = source.rows(start, 89, 24).unwrap();
        assert!(rows.len() <= 23);
        let last = rows.last().unwrap();
        assert_eq!(last.pos + last.text.len() as u64, source.size);
    }
    #[test]
    fn scroll_roundtrip() {
        let f = sample(&vec![b'z'; 9999]);
        let prev = f.before(5000, 100, 1).unwrap();
        assert_eq!(prev, 4900);
        assert_eq!(f.rows(prev, 100, 2).unwrap()[1].pos, 5000);
        let jp = sample("東京東京東京".as_bytes());
        let rows = jp.rows(0, 4, 8).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
            ["東京", "東京", "東京"]
        );
    }
    #[test]
    fn empty_and_binary() {
        assert!(sample(b"").rows(0, 40, 1).unwrap().is_empty());
        let f = sample(&[0, 255, 1]);
        assert_eq!(f.mode, Mode::Hex);
        assert!(f.rows(0, 80, 1).unwrap()[0].text.contains("00 FF 01"))
    }
    #[test]
    fn huge_line_and_truncation() {
        let f = sample(&vec![b'z'; BLOCK * 4]);
        let p = f.before(f.size, 100, 10).unwrap();
        assert!(p > f.size - 1100);
        assert_eq!(f.rows(0, 100, 10).unwrap().len(), 10);
        f.file.set_len(12).unwrap();
        assert_eq!(f.before(p, 100, 1).unwrap(), 0);
        f.file.set_len(0).unwrap();
        assert!(f.rows(0, 80, 20).unwrap().is_empty());
        assert!(f.find(b"a", 0, 100, false, || false).is_err());
    }
}
