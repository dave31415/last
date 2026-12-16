// Search by meaning, as the original's `st.index.vectors` does it, rule for rule.
//
// Every piece of the library (a chunk of the index) has a vector, made by the original when it
// built the index and kept beside it: `vectors/bge-small-en-v1.5.npz` (which chunk, passage and
// work each row is, and the build of the index they belong to) and `.vecs.npy` (the vectors, half
// precision). A query is embedded by the same model (`embed`), and the pieces nearest it by cosine
// are the passages found, each passage by its best piece, at most so many from one work.
//
// `fuse` joins that list to the search by words as the original's `hybrid_search` does:
// reciprocal rank fusion, each passage scored 1/(60 + its rank within its work) in each list.
//
// When the vectors are missing, or belong to another build of the index, there is no search by
// meaning and every search is by words, as in the original.
//
// The vectors are read once in a process and shared by every library opened on the same folder
// (192 MB as they are kept: half precision, never widened).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::Connection;

use crate::embed::{DIM, Embedder};
use crate::index;

/// The rank fusion's constant (`RRF_K`).
pub const RRF_K: f64 = 60.0;

/// The vectors of one index, and the model that embeds a query.
pub struct Meaning {
    embedder: Embedder,
    /// For each row: its chunk, its passage (by number in `nodes`) and its work (in `works`).
    chunks: Vec<i64>,
    node_of: Vec<u32>,
    work_of: Vec<u32>,
    nodes: Vec<String>,
    works: Vec<String>,
    /// For each passage: whether it is the body of a work (not a study aid or apparatus).
    body: Vec<bool>,
    /// The vectors, half precision, one after the other.
    vecs: Vec<u16>,
    /// Each passage's rows, in order: made the first time a passage's best piece is asked for.
    rows_of: OnceLock<HashMap<String, Vec<u32>>>,
}

/// One passage found by meaning: its best piece and how near it is.
#[derive(Debug, Clone)]
pub struct Near {
    pub node: String,
    pub work: String,
    pub cosine: f32,
    pub chunk: i64,
}

/// Which pieces a search by meaning may find: only these works, only under this place, only
/// passages of a work's body.
#[derive(Default)]
pub struct Only<'a> {
    pub works: Option<&'a [String]>,
    pub within: Option<&'a str>,
    pub body: bool,
}

/// The files beside the index.
pub fn files(data: &Path) -> (PathBuf, PathBuf) {
    let dir = data.join("vectors");
    (dir.join("bge-small-en-v1.5.npz"), dir.join("bge-small-en-v1.5.vecs.npy"))
}

// ------------------------------------------------------------------ reading numpy's files

/// A `.npy` array: its type, its shape and its bytes.
struct Npy<'a> {
    descr: String,
    shape: Vec<usize>,
    data: &'a [u8],
}

fn npy(bytes: &[u8]) -> Result<Npy<'_>, String> {
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err("not a numpy array".into());
    }
    let (len, start) = match bytes[6] {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10),
        _ => (u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize, 12),
    };
    let header = std::str::from_utf8(bytes.get(start..start + len).ok_or("a numpy header is cut short")?).map_err(|e| e.to_string())?;
    let field = |name: &str| header.split(&format!("'{name}':")).nth(1).map(str::trim).ok_or_else(|| format!("a numpy header has no {name}"));
    let descr = field("descr")?.trim_start_matches('\'').split('\'').next().unwrap_or("").to_string();
    if field("fortran_order")?.starts_with("True") {
        return Err("a numpy array in Fortran order".into());
    }
    let shape_text = field("shape")?;
    let shape_text = &shape_text[1..shape_text.find(')').ok_or("a numpy header's shape")?];
    let shape = shape_text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| s.parse::<usize>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    Ok(Npy { descr, shape, data: &bytes[start + len..] })
}

impl Npy<'_> {
    fn count(&self) -> usize {
        self.shape.iter().product()
    }
    /// Fixed-width text (`<U53`): each item that many UTF-32 letters, padded with nothing.
    fn texts(&self) -> Result<Vec<String>, String> {
        let width: usize = self.descr.strip_prefix("<U").and_then(|w| w.parse().ok()).ok_or_else(|| format!("expected text, found {}", self.descr))?;
        let mut out = Vec::with_capacity(self.count());
        for item in self.data.chunks_exact(width * 4).take(self.count()) {
            out.push(item.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).take_while(|c| *c != 0).filter_map(char::from_u32).collect());
        }
        Ok(out)
    }
    fn integers(&self) -> Result<Vec<i64>, String> {
        if self.descr != "<i8" {
            return Err(format!("expected integers, found {}", self.descr));
        }
        Ok(self.data.chunks_exact(8).take(self.count()).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect())
    }
}

/// The vectors of a `.vecs.npy` (`rows` by `DIM`, half precision), read a block at a time, so
/// that the file is never held twice in memory.
fn read_halves(file: &Path, rows: usize) -> Result<Vec<u16>, String> {
    use std::io::Read;
    let fail = |e: std::io::Error| format!("{}: {e}", file.display());
    let mut f = std::fs::File::open(file).map_err(fail)?;
    let mut head = vec![0u8; 12];
    f.read_exact(&mut head).map_err(fail)?;
    let len = if head[6] == 1 { u16::from_le_bytes([head[8], head[9]]) as usize + 10 } else { u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize + 12 };
    head.resize(len, 0);
    f.read_exact(&mut head[12..]).map_err(fail)?;
    let v = npy(&head)?;
    if v.descr != "<f2" || v.shape != [rows, DIM] {
        return Err("the vectors do not match their list of pieces".into());
    }
    let mut out = Vec::with_capacity(rows * DIM);
    let mut block = vec![0u8; 1 << 20];
    while out.len() < rows * DIM {
        let want = block.len().min((rows * DIM - out.len()) * 2);
        f.read_exact(&mut block[..want]).map_err(fail)?;
        out.extend(block[..want].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
    }
    Ok(out)
}

/// The arrays of an `.npz` (a zip file of `.npy`, stored without compression, as `np.savez` writes it).
fn npz(bytes: &[u8]) -> Result<HashMap<String, &[u8]>, String> {
    let u16_at = |at: usize| bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or("a zip file is cut short");
    let u32_at = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or("a zip file is cut short");
    let end = (0..bytes.len().saturating_sub(21)).rev().find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or("not a zip file")?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
    let mut out = HashMap::new();
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4b50 {
            return Err("a zip file's directory is damaged".into());
        }
        let (method, size, name_len, extra_len, comment_len, local) = (u16_at(at + 10)?, u32_at(at + 20)?, u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?, u32_at(at + 42)?);
        let name = String::from_utf8_lossy(&bytes[at + 46..at + 46 + name_len]).to_string();
        if method != 0 {
            return Err(format!("{name} is compressed"));
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        out.insert(name.trim_end_matches(".npy").to_string(), bytes.get(start..start + size).ok_or("a zip file is cut short")?);
        at += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

// ------------------------------------------------------------------ loading

/// The vectors of the index in this data folder, if they are there and belong to its build:
/// read once in a process.
pub fn of(data: &Path, db: &Connection) -> Option<Arc<Meaning>> {
    static LOADED: OnceLock<Mutex<HashMap<PathBuf, Option<Arc<Meaning>>>>> = OnceLock::new();
    let mut loaded = LOADED.get_or_init(Mutex::default).lock().ok()?;
    loaded
        .entry(data.to_path_buf())
        .or_insert_with(|| match Meaning::load(data, db) {
            Ok(m) => Some(Arc::new(m)),
            Err(why) => {
                eprintln!("library: search is by words only: {why}");
                None
            }
        })
        .clone()
}

impl Meaning {
    pub fn load(data: &Path, db: &Connection) -> Result<Meaning, String> {
        let (out, vecs_file) = files(data);
        if !out.exists() || !vecs_file.exists() {
            return Err("no vectors beside the index".into());
        }
        let (chunks, row_nodes, row_works) = {
            let zipped = std::fs::read(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let arrays = npz(&zipped)?;
            let array = |name: &str| arrays.get(name).ok_or_else(|| format!("the vectors have no {name}")).and_then(|b| npy(b));
            let build = array("build_id")?.texts()?.pop().unwrap_or_default();
            let current = index::one(db, "SELECT value FROM meta WHERE key='build_id'", [], |r| index::text(r, "value")).unwrap_or_default();
            if build.is_empty() || build != current {
                return Err("the vectors are out of date with the index".into());
            }
            (array("ids")?.integers()?, array("nodes")?.texts()?, array("works")?.texts()?)
        };
        let vecs = read_halves(&vecs_file, chunks.len())?;
        if row_nodes.len() != chunks.len() || row_works.len() != chunks.len() {
            return Err("the vectors do not match their list of pieces".into());
        }
        let mut numbered: (HashMap<String, u32>, Vec<String>) = Default::default();
        let number = |s: String, table: &mut (HashMap<String, u32>, Vec<String>)| -> u32 {
            if let Some(n) = table.0.get(&s) {
                return *n;
            }
            let n = table.1.len() as u32;
            table.0.insert(s.clone(), n);
            table.1.push(s);
            n
        };
        let node_of: Vec<u32> = row_nodes.into_iter().map(|s| number(s, &mut numbered)).collect();
        let nodes = numbered.1;
        let mut numbered_works: (HashMap<String, u32>, Vec<String>) = Default::default();
        let work_of: Vec<u32> = row_works.into_iter().map(|s| number(s, &mut numbered_works)).collect();
        let works = numbered_works.1;
        let kinds: HashMap<String, bool> = index::all(db, "SELECT id, kind FROM main.nodes", [], |r| Ok((index::text(r, "id")?, index::text(r, "kind")? == "body"))).into_iter().collect();
        let body = nodes.iter().map(|n| kinds.get(n).copied().unwrap_or(false)).collect();
        Ok(Meaning { embedder: Embedder::load(data)?, chunks, node_of, work_of, nodes, works, body, vecs, rows_of: OnceLock::new() })
    }

    /// The bytes the vectors and their lists take.
    pub fn size(&self) -> usize {
        self.vecs.len() * 2 + self.chunks.len() * 16 + self.nodes.iter().chain(&self.works).map(|s| s.len() + 24).sum::<usize>() + self.body.len()
    }

    pub fn embedder(&self) -> &Embedder {
        &self.embedder
    }

    /// The query's cosine with every piece that may be found (None for the others).
    fn similarities(&self, qv: &[f32], only: &Only) -> Vec<Option<f32>> {
        let works: Option<BTreeSet<u32>> = only.works.map(|list| (0..self.works.len() as u32).filter(|w| list.contains(&self.works[*w as usize])).collect());
        let under = only.within.map(|w| format!("{w}."));
        let mut allowed = vec![true; self.nodes.len()];
        if only.within.is_some() || only.body {
            for (n, ok) in allowed.iter_mut().enumerate() {
                let id = &self.nodes[n];
                *ok = (!only.body || self.body[n]) && only.within.is_none_or(|w| id == w || id.starts_with(under.as_deref().unwrap_or("")));
            }
        }
        self.vecs.chunks_exact(DIM).enumerate().map(|(row, v)| {
            if !allowed[self.node_of[row] as usize] || works.as_ref().is_some_and(|w| !w.contains(&self.work_of[row])) {
                return None;
            }
            Some(dot(v, qv))
        }).collect()
    }

    /// The passages nearest the query, each by its best piece, at most `per_work` from a work,
    /// best first (`vectors.search`).
    pub fn nearest(&self, q: &str, only: &Only, per_work: usize) -> Result<Vec<Near>, String> {
        let qv = self.embedder.embed(q)?;
        Ok(self.nearest_to(&qv, only, per_work))
    }

    /// The query embedded, as the search compares it.
    pub fn embed(&self, q: &str) -> Result<Vec<f32>, String> {
        self.embedder.embed(q)
    }

    /// The passage's piece nearest the query, the first of equals (`rerank.best_passage`).
    pub fn best_piece(&self, node: &str, qv: &[f32]) -> Option<i64> {
        let rows_of = self.rows_of.get_or_init(|| {
            let mut m: HashMap<String, Vec<u32>> = HashMap::new();
            for (row, n) in self.node_of.iter().enumerate() {
                m.entry(self.nodes[*n as usize].clone()).or_default().push(row as u32);
            }
            m
        });
        let mut best: Option<(f32, usize)> = None;
        for &row in rows_of.get(node)? {
            let row = row as usize;
            let s = dot(&self.vecs[row * DIM..(row + 1) * DIM], qv);
            if best.is_none_or(|(b, _)| s > b) {
                best = Some((s, row));
            }
        }
        best.map(|(_, row)| self.chunks[row])
    }

    pub fn nearest_to(&self, qv: &[f32], only: &Only, per_work: usize) -> Vec<Near> {
        let sims = self.similarities(qv, only);
        let mut order: Vec<(f32, usize)> = sims.iter().enumerate().filter_map(|(i, s)| s.map(|s| (s, i))).collect();
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        let mut per: BTreeMap<u32, usize> = BTreeMap::new();
        let mut out = Vec::new();
        let wanted = only.works.map(|w| w.len());
        for (cosine, row) in order {
            let (node, work) = (self.node_of[row], self.work_of[row]);
            if seen.contains(&node) || per.get(&work).copied().unwrap_or(0) >= per_work {
                continue;
            }
            seen.insert(node);
            *per.entry(work).or_default() += 1;
            out.push(Near { node: self.nodes[node as usize].clone(), work: self.works[work as usize].clone(), cosine, chunk: self.chunks[row] });
            if let Some(n) = wanted
                && per.len() >= n
                && per.values().all(|c| *c >= per_work)
            {
                break;
            }
        }
        out
    }
}

/// The cosine of a kept vector (half precision, length one) with the query's. Summed nearly as
/// the BLAS under the original's numpy sums it (16 running sums, fused multiply-add): its exact
/// order was not found, so the last bit can differ (measured: 4 in 5 the same, the rest by one
/// unit in the last place), which can swap two pieces that are as near as each other.
fn dot(v: &[u16], q: &[f32]) -> f32 {
    let mut lanes = [0f32; 16];
    for (vs, qs) in v.chunks_exact(16).zip(q.chunks_exact(16)) {
        for i in 0..16 {
            lanes[i] = half(vs[i]).mul_add(qs[i], lanes[i]);
        }
    }
    let r: [f32; 4] = std::array::from_fn(|i| (lanes[i] + lanes[8 + i]) + (lanes[4 + i] + lanes[12 + i]));
    (r[0] + r[2]) + (r[1] + r[3])
}

/// A half-precision number, widened exactly (IEEE 754 binary16; the vectors hold no infinities):
/// its bits moved into place and the exponent set right by a multiplication, so that the loop
/// above is done four at a time.
fn half(h: u16) -> f32 {
    let moved = f32::from_bits(((h & 0x7fff) as u32) << 13) * f32::from_bits(0x7780_0000);
    f32::from_bits(moved.to_bits() | (((h & 0x8000) as u32) << 16))
}

/// Where a passage of a fused list came from: the search by words (its place in that list), or
/// meaning alone (its best piece).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum From {
    Words(usize),
    Meaning(i64),
}

/// The passages of both lists, best first by reciprocal rank fusion, at most `per_work` from a
/// work and from at most `most_works` works (`vectors.hybrid_search`). `words` is the search by
/// words' list (passage, work), best first, already at most so many from a work.
pub fn fuse(words: &[(String, String)], meaning: &[Near], per_work: usize, most_works: Option<usize>) -> Vec<(String, String, From, f64)> {
    fn ranks<'a>(list: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(&'a str, usize)> {
        let mut per: HashMap<&str, usize> = HashMap::new();
        list.map(|(node, work)| {
            let r = per.entry(work).or_default();
            *r += 1;
            (node, *r)
        }).collect()
    }
    // The order passages were first met in (words, then meaning) breaks ties, as Python's
    // dictionary order and stable sort do.
    let mut score: Vec<(String, f64)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for list in [ranks(words.iter().map(|(n, w)| (n.as_str(), w.as_str()))), ranks(meaning.iter().map(|m| (m.node.as_str(), m.work.as_str())))] {
        for (node, rank) in list {
            let i = *at.entry(node.to_string()).or_insert_with(|| {
                score.push((node.to_string(), 0.0));
                score.len() - 1
            });
            score[i].1 += 1.0 / (RRF_K + rank as f64);
        }
    }
    let by_words: HashMap<&str, usize> = words.iter().enumerate().rev().map(|(i, (n, _))| (n.as_str(), i)).collect();
    let mut best_piece: HashMap<&str, i64> = HashMap::new();
    let mut work_of: HashMap<&str, &str> = words.iter().map(|(n, w)| (n.as_str(), w.as_str())).collect();
    for m in meaning {
        best_piece.entry(m.node.as_str()).or_insert(m.chunk);
        work_of.insert(m.node.as_str(), m.work.as_str());
    }
    let mut order: Vec<usize> = (0..score.len()).collect();
    order.sort_by(|a, b| score[*b].1.total_cmp(&score[*a].1));
    let mut per: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::new();
    for i in order {
        let (node, s) = (&score[i].0, score[i].1);
        let work = work_of[node.as_str()];
        if per.get(work).copied().unwrap_or(0) >= per_work {
            continue;
        }
        if most_works.is_some_and(|most| !per.contains_key(work) && per.len() >= most) {
            continue;
        }
        *per.entry(work).or_default() += 1;
        let from = match by_words.get(node.as_str()) {
            Some(i) => From::Words(*i),
            None => From::Meaning(best_piece[node.as_str()]),
        };
        out.push((node.clone(), work.to_string(), from, s));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(node: &str, work: &str, chunk: i64) -> Near {
        Near { node: node.into(), work: work.into(), cosine: 0.5, chunk }
    }

    #[test]
    fn a_passage_found_both_ways_comes_first() {
        let words = vec![("a.1".to_string(), "a".to_string()), ("a.2".to_string(), "a".to_string())];
        let meaning = vec![near("a.2", "a", 7), near("b.1", "b", 9)];
        let fused = fuse(&words, &meaning, 3, None);
        let order: Vec<&str> = fused.iter().map(|f| f.0.as_str()).collect();
        // a.2: 1/62 + 1/61; a.1: 1/61; b.1: 1/61 (met after a.1).
        assert_eq!(order, ["a.2", "a.1", "b.1"]);
        assert_eq!(fused[0].2, From::Words(1));
        assert_eq!(fused[2].2, From::Meaning(9));
    }

    #[test]
    fn the_caps_hold() {
        let words: Vec<(String, String)> = (1..=5).map(|i| (format!("a.{i}"), "a".to_string())).collect();
        let meaning = vec![near("b.1", "b", 1), near("c.1", "c", 2)];
        let fused = fuse(&words, &meaning, 2, Some(2));
        let order: Vec<&str> = fused.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(order, ["a.1", "b.1", "a.2"]);
    }

    #[test]
    fn half_precision_is_read() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0xc000), -2.0);
        assert_eq!(half(0x3555), 0.33325195);
        assert_eq!(half(0x0001), 2f32.powi(-24));
        assert_eq!(half(0x8000).to_bits(), (-0.0f32).to_bits());
        assert_eq!(half(0x7bff), 65504.0);
    }
}
