// Reading rows from the index. Nothing here writes: the database is opened read-only and
// immutable, so not even a lock file appears beside it.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, Params, Row};

pub fn open(file: &Path) -> Result<Connection, String> {
    if !file.exists() {
        return Err(format!("{} is not there", file.display()));
    }
    let uri = format!("file:{}?immutable=1", file.display());
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Connection::open_with_flags(uri, flags).map_err(|e| format!("{}: {e}", file.display()))
}

/// Every row of a query. A query that fails finds nothing, and says so on standard error: a
/// lookup has no way to refuse, and the fault is in this adapter or the index, not the asker.
pub fn all<T, P: Params>(db: &Connection, sql: &str, params: P, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Vec<T> {
    let found = db.prepare_cached(sql).and_then(|mut q| q.query_map(params, read)?.collect::<rusqlite::Result<Vec<T>>>());
    found.unwrap_or_else(|e| {
        eprintln!("library: {e}\n  in: {sql}");
        Vec::new()
    })
}

pub fn one<T, P: Params>(db: &Connection, sql: &str, params: P, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Option<T> {
    all(db, sql, params, read).into_iter().next()
}

/// A text column that may be empty.
pub fn text(row: &Row, column: &str) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(column)?.unwrap_or_default())
}

pub fn number(row: &Row, column: &str) -> rusqlite::Result<i64> {
    Ok(row.get::<_, Option<i64>>(column)?.unwrap_or_default())
}

/// One division of a work: a part, chapter, section, question, sermon.
#[derive(Debug, Clone)]
pub struct Node {
    pub id: String,
    pub work: String,
    pub parent: String,
    pub depth: i64,
    pub level: String,
    pub number: String,
    pub title: String,
    pub heading: String,
    pub text: String,
    pub words: i64,
    pub page_start: String,
    pub page_end: String,
}

impl Node {
    pub(crate) fn read(row: &Row) -> rusqlite::Result<Node> {
        Ok(Node {
            id: text(row, "id")?,
            work: text(row, "work_id")?,
            parent: text(row, "parent_id")?,
            depth: number(row, "depth")?,
            level: text(row, "level")?,
            number: text(row, "number")?,
            title: text(row, "title")?,
            heading: text(row, "heading")?,
            text: text(row, "text")?,
            words: number(row, "total_words")?,
            page_start: text(row, "page_start")?,
            page_end: text(row, "page_end")?,
        })
    }
}

pub fn node(db: &Connection, id: &str) -> Option<Node> {
    one(db, "SELECT * FROM nodes WHERE id=?", [id], Node::read)
}

pub fn children(db: &Connection, id: &str) -> Vec<Node> {
    all(db, "SELECT * FROM nodes WHERE parent_id=? ORDER BY ord", [id], Node::read)
}

/// The node and every node above it, from the top of the work down.
pub fn ancestors(db: &Connection, id: &str) -> Vec<Node> {
    let mut out = Vec::new();
    let mut at = node(db, id);
    while let Some(n) = at {
        at = node(db, &n.parent);
        out.push(n);
    }
    out.reverse();
    out
}

#[derive(Debug, Clone)]
pub struct WorkRow {
    pub id: String,
    pub author: String,
    pub title: String,
    pub year: i64,
    /// The year, or None where the index gives none.
    pub year_known: Option<i32>,
    pub tradition: String,
    pub category: String,
    pub short: String,
}

impl WorkRow {
    fn read(row: &Row) -> rusqlite::Result<WorkRow> {
        Ok(WorkRow {
            id: text(row, "id")?,
            author: text(row, "author")?,
            title: text(row, "title")?,
            year: number(row, "year")?,
            year_known: row.get::<_, Option<i64>>("year")?.map(|y| y as i32),
            tradition: text(row, "tradition")?,
            category: text(row, "category")?,
            short: text(row, "short")?,
        })
    }
}

pub fn work(db: &Connection, id: &str) -> Option<WorkRow> {
    one(db, "SELECT * FROM works WHERE id=?", [id], WorkRow::read)
}

pub fn works(db: &Connection) -> Vec<WorkRow> {
    all(db, "SELECT * FROM works ORDER BY year, id", [], WorkRow::read)
}

/// The page markers the importers leave in a text: `<!-- p.118 -->`.
pub fn strip_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<!-- p.") {
        out.push_str(&rest[..at]);
        match rest[at..].find("-->") {
            Some(end) => rest = &rest[at + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}
