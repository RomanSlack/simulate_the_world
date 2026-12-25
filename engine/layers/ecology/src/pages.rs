//! Page files written by `tools/build_field.py`.
//!
//! Layout: `b"STWEPG01"`, u32 level, u32 n_pages, u32 page_cells (64), u32 words_per_cell,
//! then n_pages x (u32 face, u32 pi, u32 pj) sorted ascending, then the payload page after
//! page, cells row-major (row = j, column = i), `words_per_cell` u32 per cell. All little
//! endian. A page covers cells (pi * 64 .. pi * 64 + 63, pj * 64 .. pj * 64 + 63).

use std::io::{self, Read, Write};
use std::path::Path;

use crate::PAGE;

const MAGIC: &[u8; 8] = b"STWEPG01";

#[derive(Clone, Debug, Default)]
pub struct PageSet {
    pub level: u8,
    pub words: u32,
    /// Sorted (face, pi, pj).
    pub keys: Vec<(u32, u32, u32)>,
    /// `keys.len() * 64 * 64 * words` words.
    pub data: Vec<u32>,
}

impl PageSet {
    pub fn page_words(&self) -> usize {
        (PAGE * PAGE * self.words) as usize
    }

    /// Words of cell (face, i, j) at this level, if a page holds it.
    pub fn cell(&self, face: u32, i: u32, j: u32) -> Option<&[u32]> {
        let k = self.keys.binary_search(&(face, i / PAGE, j / PAGE)).ok()?;
        let o = k * self.page_words() + (((j % PAGE) * PAGE + (i % PAGE)) * self.words) as usize;
        Some(&self.data[o..o + self.words as usize])
    }

    /// Page index of (face, pi, pj).
    pub fn page_index(&self, face: u32, pi: u32, pj: u32) -> Option<usize> {
        self.keys.binary_search(&(face, pi, pj)).ok()
    }

    /// Adds the pages of `other` (same level and layout) that this set lacks.
    pub fn merge(&mut self, other: &PageSet) {
        assert_eq!((self.level, self.words), (other.level, other.words));
        let n = self.page_words();
        let mut all: Vec<_> = self.keys.iter().enumerate().map(|(k, &key)| (key, &self.data[k * n..(k + 1) * n])).collect();
        all.extend(other.keys.iter().enumerate().filter(|(_, key)| self.keys.binary_search(key).is_err()).map(|(k, &key)| (key, &other.data[k * n..(k + 1) * n])));
        all.sort_unstable_by_key(|p| p.0);
        let keys = all.iter().map(|p| p.0).collect();
        let data = all.iter().flat_map(|p| p.1.iter().copied()).collect();
        (self.keys, self.data) = (keys, data);
    }

    /// Reads a page file. Every error names the path; a file that is not exactly as long as its
    /// header promises (cut short, still being copied) is one.
    pub fn read(path: &Path) -> io::Result<PageSet> {
        Self::read_file(path).map_err(|e| {
            let text = e.to_string();
            let path = path.display().to_string();
            io::Error::new(e.kind(), if text.contains(&path) { text } else { format!("{path}: {text}") })
        })
    }

    fn read_file(path: &Path) -> io::Result<PageSet> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        let mut f = io::BufReader::new(file);
        let mut magic = [0u8; 8];
        f.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: not an STWEPG01 page file", path.display()),
            ));
        }
        let mut hdr = [0u32; 4];
        read_u32s(&mut f, &mut hdr)?;
        let [level, n, page, words] = hdr;
        if page != PAGE || level > 32 || words == 0 || words > 16 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: bad header {hdr:?}", path.display()),
            ));
        }
        let want = 24 + n as u64 * (12 + (PAGE * PAGE * words) as u64 * 4);
        if len != want {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: cut short or damaged, {len} bytes, the header asks for {want}", path.display()),
            ));
        }
        let mut dir = vec![0u32; 3 * n as usize];
        read_u32s(&mut f, &mut dir)?;
        let keys: Vec<(u32, u32, u32)> = dir.chunks_exact(3).map(|c| (c[0], c[1], c[2])).collect();
        if !keys.windows(2).all(|w| w[0] < w[1]) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: directory not sorted", path.display()),
            ));
        }
        let mut data = vec![0u32; n as usize * (PAGE * PAGE * words) as usize];
        read_u32s(&mut f, &mut data)?;
        Ok(PageSet {
            level: level as u8,
            words,
            keys,
            data,
        })
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let mut f = io::BufWriter::new(std::fs::File::create(path)?);
        f.write_all(MAGIC)?;
        for v in [self.level as u32, self.keys.len() as u32, PAGE, self.words] {
            f.write_all(&v.to_le_bytes())?;
        }
        for &(a, b, c) in &self.keys {
            for v in [a, b, c] {
                f.write_all(&v.to_le_bytes())?;
            }
        }
        for v in &self.data {
            f.write_all(&v.to_le_bytes())?;
        }
        f.flush()
    }
}

fn read_u32s(f: &mut impl Read, out: &mut [u32]) -> io::Result<()> {
    let mut buf = vec![0u8; out.len() * 4];
    f.read_exact(&mut buf)?;
    for (o, c) in out.iter_mut().zip(buf.chunks_exact(4)) {
        *o = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    }
    Ok(())
}
