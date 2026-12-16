// A query's meaning as a vector, as the original's `st.index.vectors.embed_query` makes it:
// fastembed's `BAAI/bge-small-en-v1.5` (the ONNX copy `Qdrant/bge-small-en-v1.5-onnx-Q`), run
// by ONNX Runtime on one thread, the vector of the first token, scaled to length one. No prefix
// is put before the query.
//
// The tokenizer is the model's own (`tokenizer.json`: BERT's, lower-cased, accents stripped,
// WordPiece), written out here rule for rule after Hugging Face's `tokenizers`, so that the same
// words make the same tokens. ONNX Runtime itself is the library the original's Python loads,
// loaded from the data folder when the first query is embedded.
//
// The files, in the library's data folder:
//   models/bge-small-en-v1.5/{model_optimized.onnx, tokenizer.json}
//   models/libonnxruntime.so.1.32.0

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use unicode_categories::UnicodeCategories;
use unicode_normalization::UnicodeNormalization;

pub const DIM: usize = 384;
/// The model's longest input, its two marks included.
const MOST_TOKENS: usize = 512;
/// A longer word is not split: it is unknown.
const LONGEST_WORD: usize = 100;
const SPECIAL: [&str; 5] = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", "[MASK]"];

/// Where the model and the runtime are kept in a data folder.
pub fn model_folder(data: &Path) -> PathBuf {
    data.join("models").join("bge-small-en-v1.5")
}
pub fn runtime_file(data: &Path) -> PathBuf {
    data.join("models").join("libonnxruntime.so.1.32.0")
}

/// The model's tokenizer: its vocabulary, read from `tokenizer.json`.
pub struct Tokenizer {
    vocab: HashMap<String, i64>,
    unknown: i64,
    first: i64,
    last: i64,
}

fn is_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || c.is_whitespace()
}
fn is_control(c: char) -> bool {
    !matches!(c, '\t' | '\n' | '\r') && c.is_other()
}
fn is_chinese(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x20000..=0x2A6DF | 0x2A700..=0x2B73F | 0x2B740..=0x2B81F | 0x2B920..=0x2CEAF | 0xF900..=0xFAFF | 0x2F800..=0x2FA1F)
}
fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || c.is_punctuation()
}

impl Tokenizer {
    pub fn load(file: &Path) -> Result<Tokenizer, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let vocab: HashMap<String, i64> = doc["model"]["vocab"].as_object().ok_or("tokenizer.json has no vocabulary")?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_i64()?))).collect();
        let id = |t: &str| vocab.get(t).copied().ok_or_else(|| format!("tokenizer.json has no {t}"));
        Ok(Tokenizer { unknown: id("[UNK]")?, first: id("[CLS]")?, last: id("[SEP]")?, vocab })
    }

    /// BERT's normalizer: control characters dropped, every space a plain one, Chinese
    /// characters set apart, accents stripped, lower case.
    fn normalise(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            if c == '\0' || c == '\u{fffd}' || is_control(c) {
                continue;
            }
            let c = if is_whitespace(c) { ' ' } else { c };
            if is_chinese(c) {
                out.extend([' ', c, ' ']);
            } else {
                out.push(c);
            }
        }
        out.nfd().filter(|c| !c.is_mark_nonspacing()).collect::<String>().to_lowercase()
    }

    /// BERT's pre-tokenizer: words split at spaces, and every punctuation mark a word of its own.
    fn words(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut word = String::new();
        for c in s.chars() {
            if c.is_whitespace() || is_punctuation(c) {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                if !c.is_whitespace() {
                    out.push(c.to_string());
                }
            } else {
                word.push(c);
            }
        }
        if !word.is_empty() {
            out.push(word);
        }
        out
    }

    /// WordPiece: the longest piece of the vocabulary first; a word that cannot be made of pieces is unknown.
    fn pieces(&self, word: &str, out: &mut Vec<i64>) {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() > LONGEST_WORD {
            out.push(self.unknown);
            return;
        }
        let mut found = Vec::new();
        let mut start = 0;
        while start < chars.len() {
            let mut end = chars.len();
            let mut piece = None;
            while start < end {
                let mut s: String = chars[start..end].iter().collect();
                if start > 0 {
                    s.insert_str(0, "##");
                }
                if let Some(id) = self.vocab.get(&s) {
                    piece = Some(*id);
                    break;
                }
                end -= 1;
            }
            let Some(id) = piece else {
                out.push(self.unknown);
                return;
            };
            found.push(id);
            start = end;
        }
        out.extend(found);
    }

    /// The tokens of a query, between the model's opening and closing marks. The special tokens
    /// written as they are ("[SEP]") are taken as themselves, as the original's tokenizer does.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let mut ids = Vec::new();
        let mut rest = text;
        loop {
            let next = SPECIAL.iter().filter_map(|t| rest.find(t).map(|at| (at, *t))).min();
            let (before, special) = match next {
                Some((at, t)) => (&rest[..at], Some(t)),
                None => (rest, None),
            };
            for word in Self::words(&Self::normalise(before)) {
                self.pieces(&word, &mut ids);
            }
            match special {
                Some(t) => {
                    ids.push(self.vocab[t]);
                    rest = &rest[before.len() + t.len()..];
                }
                None => break,
            }
        }
        ids.truncate(MOST_TOKENS - 2);
        let mut all = vec![self.first];
        all.extend(ids);
        all.push(self.last);
        all
    }
}

/// ONNX Runtime, loaded once in a process: it allows one environment only.
fn environment(runtime: &Path) -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| {
        if !runtime.exists() {
            return Err(format!("ONNX Runtime is not in the library's folder ({})", runtime.display()));
        }
        ort::init_from(runtime).map_err(|e| format!("could not load ONNX Runtime: {e}"))?.with_name("theo").build().map_err(|e| format!("could not start ONNX Runtime: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The model, ready to embed queries.
pub struct Embedder {
    tokenizer: Tokenizer,
    session: Mutex<Session>,
}

impl Embedder {
    pub fn load(data: &Path) -> Result<Embedder, String> {
        let folder = model_folder(data);
        let tokenizer = Tokenizer::load(&folder.join("tokenizer.json"))?;
        let env = environment(&runtime_file(data))?;
        let model = folder.join("model_optimized.onnx");
        // As fastembed makes it for the original: every graph optimisation, one thread.
        let session = Session::builder(env)
            .and_then(|b| Ok(b.with_optimization_level(GraphOptimizationLevel::All)?))
            .and_then(|b| Ok(b.with_intra_threads(1)?))
            .and_then(|b| Ok(b.with_inter_threads(1)?))
            .and_then(|mut b| b.commit_from_file(&model))
            .map_err(|e| format!("could not load the search model ({}): {e}", model.display()))?;
        Ok(Embedder { tokenizer, session: Mutex::new(session) })
    }

    pub fn tokens(&self, q: &str) -> Vec<i64> {
        self.tokenizer.encode(q)
    }

    /// The query's vector, of length one.
    pub fn embed(&self, q: &str) -> Result<Vec<f32>, String> {
        let ids = self.tokens(q);
        let n = ids.len();
        let tensor = |v: Vec<i64>| Tensor::from_array(([1usize, n], v)).map_err(|e| e.to_string());
        let inputs = ort::inputs![
            "input_ids" => tensor(ids)?,
            "attention_mask" => tensor(vec![1; n])?,
            "token_type_ids" => tensor(vec![0; n])?,
        ];
        let mut session = self.session.lock().map_err(|_| "the search model failed earlier".to_string())?;
        let out = session.run(inputs).map_err(|e| format!("the search model failed: {e}"))?;
        let (_, all) = out["last_hidden_state"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let first: Vec<f32> = all.get(..DIM).ok_or("the search model gave too little")?.to_vec();
        // fastembed scales it to length one, and the original once more. Each length is summed
        // in the order the original's numpy sums it, so that the vector is the same to the last bit.
        let once: Vec<f32> = first.iter().map(|x| x / numpy_sum(&first.iter().map(|x| x * x).collect::<Vec<_>>()).sqrt().max(1e-12)).collect();
        let length = blas_dot(&once).sqrt();
        Ok(once.iter().map(|x| x / length).collect())
    }
}

/// A sum as numpy's `add.reduce` makes it (pairwise, eight at a time), which fastembed's
/// `np.linalg.norm(.., axis=1)` uses.
fn numpy_sum(x: &[f32]) -> f32 {
    let n = x.len();
    if n < 8 {
        return x.iter().fold(0.0, |a, b| a + b);
    }
    if n <= 128 {
        let mut r: [f32; 8] = x[..8].try_into().unwrap();
        let whole = n - n % 8;
        for i in (8..whole).step_by(8) {
            for j in 0..8 {
                r[j] += x[i + j];
            }
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for v in &x[whole..] {
            res += v;
        }
        return res;
    }
    let half = n / 2 - (n / 2) % 8;
    numpy_sum(&x[..half]) + numpy_sum(&x[half..])
}

/// A vector's dot product with itself as the BLAS under the original's numpy makes it on this
/// machine (`np.linalg.norm` of one vector): 32 running sums, fused multiply-add, combined pairwise.
/// Found by trying the likely orders against the original's own vectors (383 queries, all the same).
fn blas_dot(x: &[f32]) -> f32 {
    let mut lanes = [0f32; 32];
    for block in x.chunks(32) {
        for (lane, v) in lanes.iter_mut().zip(block) {
            *lane = v.mul_add(*v, *lane);
        }
    }
    let mut regs: Vec<[f32; 4]> = lanes.chunks(4).map(|c| c.try_into().unwrap()).collect();
    while regs.len() > 1 {
        regs = regs.chunks(2).map(|p| std::array::from_fn(|i| p[0][i] + p[1][i])).collect();
    }
    let r = regs[0];
    (r[0] + r[1]) + (r[2] + r[3])
}
