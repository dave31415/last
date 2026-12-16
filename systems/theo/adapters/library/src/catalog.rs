// What the original's catalog says about each work, read from data/catalog.json (written by
// tool/library_data.py). The index itself does not hold licences, citation styles or shelves.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use shared::Marks;

#[derive(Debug, Clone, Default)]
pub struct WorkEntry {
    pub cite_name: String,
    pub cite_abbr: String,
    pub cite_style: String,
    /// printed | pdf | none
    pub pages: String,
    pub serve_to_others: bool,
    pub send_to: Vec<String>,
    pub alternative_to: String,
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub works: BTreeMap<String, WorkEntry>,
    /// (category id, its name, its shelf's id), in display order.
    pub categories: Vec<(String, String, String)>,
    /// category -> its shelf's citation style
    pub shelf_style: BTreeMap<String, String>,
    /// (id, label), in the catalog's order.
    pub bibles: Vec<(String, String)>,
    /// Bible -> the note that says what it is. Empty for a catalog written before notes were.
    pub bible_notes: BTreeMap<String, String>,
    /// (shelf id, how it is put to a reader), in display order. The wording is empty for a
    /// catalog written before it was brought across.
    pub shelves: Vec<(String, String)>,
    /// Bible book -> nodes listed by hand as its introductions.
    pub book_intros: BTreeMap<String, Vec<String>>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn list(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default()
}

impl Catalog {
    pub fn load(file: &Path) -> Result<Catalog, String> {
        let raw = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let doc: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut out = Catalog::default();
        for shelf in doc["shelves"].as_array().into_iter().flatten() {
            out.shelves.push((text(shelf, "id"), text(shelf, "prompt")));
            for c in shelf["categories"].as_array().into_iter().flatten() {
                out.categories.push((text(c, "id"), text(c, "name"), text(shelf, "id")));
                if !text(shelf, "cite").is_empty() {
                    out.shelf_style.insert(text(c, "id"), text(shelf, "cite"));
                }
            }
        }
        for w in doc["works"].as_array().into_iter().flatten() {
            out.works.insert(text(w, "id"), WorkEntry {
                cite_name: text(w, "cite_name"),
                cite_abbr: text(w, "cite_abbr"),
                cite_style: text(w, "cite_style"),
                pages: text(w, "pages"),
                serve_to_others: w["serve_to_others"].as_bool().unwrap_or(true),
                send_to: list(w, "send_to"),
                alternative_to: text(w, "alternative_to"),
            });
        }
        for b in doc["bibles"].as_array().into_iter().flatten() {
            out.bibles.push((text(b, "id"), text(b, "label")));
            if let Some(note) = b.get("note").and_then(Value::as_str) {
                out.bible_notes.insert(text(b, "id"), note.to_string());
            }
        }
        for (book, nodes) in doc["book_intros"].as_object().into_iter().flatten() {
            out.book_intros.insert(book.clone(), nodes.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect());
        }
        Ok(out)
    }

    /// Who a work's text may go to. A work the catalog does not know goes to no one but the
    /// owner and to no model: the original refuses a work with no licence.
    pub fn marks(&self, work: &str) -> Marks {
        match self.works.get(work) {
            Some(e) => Marks {
                owner_only: !e.serve_to_others,
                others_only: !e.alternative_to.is_empty(),
                not_for_models: !e.send_to.iter().any(|d| d == "answering_model"),
            },
            None => Marks { owner_only: true, others_only: false, not_for_models: true },
        }
    }

    pub fn pdf_paged(&self, work: &str) -> bool {
        self.works.get(work).is_some_and(|e| e.pages == "pdf")
    }

    pub fn unpaged(&self, work: &str) -> bool {
        self.works.get(work).is_some_and(|e| e.pages == "none")
    }

    /// A work's citation style: its own, else its shelf's, else "divisions".
    pub fn style(&self, work: &str, category: &str) -> String {
        let own = self.works.get(work).map(|e| e.cite_style.clone()).unwrap_or_default();
        if !own.is_empty() {
            return own;
        }
        self.shelf_style.get(category).cloned().unwrap_or_else(|| "divisions".to_string())
    }

    /// Where a category comes in the display order; unknown ones come last.
    pub fn rank(&self, category: &str) -> usize {
        self.categories.iter().position(|(id, _, _)| id == category).unwrap_or(self.categories.len())
    }

    /// The Bible a reader's setting names, by its id or its label ("kjv", "KJV").
    pub fn bible(&self, named: &str) -> Option<String> {
        let want = named.trim().to_lowercase();
        self.bibles.iter().find(|(id, label)| *id == want || label.to_lowercase() == want).map(|(id, _)| id.clone())
    }
}
