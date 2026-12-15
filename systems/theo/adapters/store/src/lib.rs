//! Keeps what Theo's parts hold, so that Theo can stop and start again with nothing lost.
//!
//! Theo's parts hold their state in memory and cannot read or write anything. This crate is outside
//! Theo's border. After each message the host asks it to `keep` what changed; at a start the host
//! asks it to `load` what was kept into a fresh system. It keeps one row for each part, in one
//! SQLite file: the part's path and its state as the bytes the part's own code makes of it.
//!
//! A part whose state holds tables is kept in pieces: the rest of its state in its one row as
//! before, and each row of its tables as a row of its own, under the part's path, the table's name
//! and the row's key. After a message only the table rows that changed are written or removed. The
//! part does not know: it never names a key here, and no part can reach another's rows.
//!
//! Where a table's rows go is the layout, declared in Theo's `pow.toml` and given here as
//! `system::LAYOUT`: a row at a time in the common table (when nothing is said), a row at a time in
//! a table of its own, or the whole table as one piece. The file records the layout it is in. When
//! the declared layout differs, `open` moves what is kept to the new one, all of it or none, before
//! anything is loaded. No part changes when the layout does.
//!
//! A part's state is kept under its kept name (`system::KEPT`): its path, unless its manifest says
//! another. A part that is renamed or moved keeps that name, and so finds what it held.
//!
//! How the host must use it:
//!
//! 1. At a start: `Store::open`, `System::new`, then `load`. If `load` fails, do not serve: throw the
//!    system away. Some parts may have been given their state and others not.
//! 2. For each message: `deliver`, then `keep`, and only then send out what `deliver` returned.
//!    A reply that has been sent is then never one that a stop can undo.
//! 3. If `keep` fails, stop. Memory is then ahead of the file, and carrying on would let the two
//!    drift apart; a start brings back the last message that was kept whole.
//!
//! `keep` writes everything a message changed in one transaction: after a stop at any moment, the
//! file holds every part as it was after one and the same message, never a mixture.

use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use system::{KEPT, LAYOUT, Layout, PARTS, System};

/// The file where the parts' state is kept.
pub struct Store {
    db: Connection,
    /// Where each table's rows go, by the part's kept name and the table's name. One not here is in the common table.
    places: BTreeMap<(String, String), Place>,
    moved: Vec<String>,
}

/// Where the rows of one table of one part are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// A row at a time, in the table every part shares (`table_rows`), under the part's name and the table's.
    Common,
    /// A row at a time, in a table for these rows alone.
    Own(String),
    /// The whole table as one piece (`whole_tables`).
    Whole,
}

impl Place {
    fn of(layout: &Layout) -> Result<Place, String> {
        match layout.into {
            _ if layout.whole => Ok(Place::Whole),
            None => Ok(Place::Common),
            Some(name) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') => Ok(Place::Own(name.to_string())),
            Some(name) => Err(format!("the layout names a table `{name}`, which is not a plain name")),
        }
    }
    /// As the file records it.
    fn written(&self) -> String {
        match self {
            Place::Common => "rows".into(),
            Place::Own(name) => format!("rows:{name}"),
            Place::Whole => "whole".into(),
        }
    }
    fn read(text: &str) -> Place {
        match text.strip_prefix("rows:") {
            Some(name) => Place::Own(name.to_string()),
            None if text == "whole" => Place::Whole,
            None => Place::Common,
        }
    }
}

type Rows = Vec<(Vec<u8>, Vec<u8>)>;

/// A table's rows as one piece: for each row, the length of its key, its key, the length of its bytes, its bytes.
fn as_one(rows: &Rows) -> Vec<u8> {
    let mut out = Vec::new();
    for (key, bytes) in rows {
        for part in [key, bytes] {
            out.extend_from_slice(&(part.len() as u32).to_le_bytes());
            out.extend_from_slice(part);
        }
    }
    out
}

fn from_one(mut piece: &[u8]) -> Result<Rows, String> {
    let next = |piece: &mut &[u8]| -> Result<Vec<u8>, String> {
        let damaged = || String::from("a table kept as one piece is damaged");
        let (n, rest) = piece.split_first_chunk::<4>().ok_or_else(damaged)?;
        let n = u32::from_le_bytes(*n) as usize;
        if n > rest.len() {
            return Err(damaged());
        }
        let (part, rest) = rest.split_at(n);
        *piece = rest;
        Ok(part.to_vec())
    };
    let mut rows = Vec::new();
    while !piece.is_empty() {
        let key = next(&mut piece)?;
        rows.push((key, next(&mut piece)?));
    }
    Ok(rows)
}

/// Every row kept for one table of one part, wherever the layout puts them.
fn read(db: &Connection, place: &Place, path: &str, name: &str) -> Result<Rows, String> {
    let doing = why("read a table's rows");
    let all = |sql: &str, with: &[&dyn rusqlite::ToSql]| -> Result<Rows, String> {
        let mut rows = db.prepare(sql).map_err(&doing)?;
        let rows = rows.query_map(with, |r| Ok((r.get(0)?, r.get(1)?))).map_err(&doing)?;
        rows.collect::<Result<_, _>>().map_err(&doing)
    };
    match place {
        Place::Common => all("SELECT key, bytes FROM table_rows WHERE path = ?1 AND name = ?2 ORDER BY key", &[&path, &name]),
        Place::Own(table) => all(&format!("SELECT key, bytes FROM t_{table} ORDER BY key"), &[]),
        Place::Whole => {
            let found: Option<Vec<u8>> = db.query_row("SELECT bytes FROM whole_tables WHERE path = ?1 AND name = ?2", params![path, name], |r| r.get(0)).map(Some).or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) }).map_err(&doing)?;
            found.map_or(Ok(Vec::new()), |piece| from_one(&piece))
        }
    }
}

/// Make the place ready to be written to.
fn make(db: &Connection, place: &Place) -> Result<(), String> {
    match place {
        Place::Own(table) => db.execute_batch(&format!("CREATE TABLE IF NOT EXISTS t_{table} (key BLOB PRIMARY KEY, bytes BLOB NOT NULL) WITHOUT ROWID")).map_err(why("make a table")),
        _ => Ok(()),
    }
}

/// Take away everything kept for one table of one part at a place it is leaving.
fn clear(db: &Connection, place: &Place, path: &str, name: &str) -> Result<(), String> {
    match place {
        Place::Common => db.execute("DELETE FROM table_rows WHERE path = ?1 AND name = ?2", params![path, name]).map(drop),
        Place::Own(table) => db.execute_batch(&format!("DROP TABLE IF EXISTS t_{table}")),
        Place::Whole => db.execute("DELETE FROM whole_tables WHERE path = ?1 AND name = ?2", params![path, name]).map(drop),
    }
    .map_err(why("clear a table's old place"))
}

/// Write one row (or with no bytes, remove it) at a place that keeps a row at a time.
fn write_row(db: &Connection, place: &Place, path: &str, name: &str, key: &[u8], bytes: Option<&[u8]>) -> Result<(), String> {
    match (place, bytes) {
        (Place::Common, Some(bytes)) => db
            .prepare_cached("INSERT INTO table_rows (path, name, key, bytes) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (path, name, key) DO UPDATE SET bytes = ?4")
            .and_then(|mut q| q.execute(params![path, name, key, bytes])),
        (Place::Common, None) => db.prepare_cached("DELETE FROM table_rows WHERE path = ?1 AND name = ?2 AND key = ?3").and_then(|mut q| q.execute(params![path, name, key])),
        (Place::Own(table), Some(bytes)) => db.prepare_cached(&format!("INSERT INTO t_{table} (key, bytes) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET bytes = ?2")).and_then(|mut q| q.execute(params![key, bytes])),
        (Place::Own(table), None) => db.prepare_cached(&format!("DELETE FROM t_{table} WHERE key = ?1")).and_then(|mut q| q.execute(params![key])),
        (Place::Whole, _) => return Err("a table kept as one piece is not written a row at a time".into()),
    }
    .map(drop)
    .map_err(why("write a row"))
}

/// Write a whole table at a place, in place of whatever is there. Returns the bytes handed over.
fn write_all(db: &Connection, place: &Place, path: &str, name: &str, rows: &Rows) -> Result<usize, String> {
    match place {
        Place::Whole => {
            let piece = as_one(rows);
            db.execute("INSERT INTO whole_tables (path, name, bytes) VALUES (?1, ?2, ?3) ON CONFLICT (path, name) DO UPDATE SET bytes = ?3", params![path, name, piece]).map_err(why("write a table"))?;
            Ok(piece.len())
        }
        _ => {
            for (key, bytes) in rows {
                write_row(db, place, path, name, key, Some(bytes))?;
            }
            Ok(rows.iter().map(|(key, bytes)| key.len() + bytes.len()).sum())
        }
    }
}

/// What a start found in the file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// Parts that were given back what they held, by path.
    pub restored: Vec<String>,
    /// Names that something is kept under and that no part of this version of Theo has: a part that
    /// was removed, or renamed without keeping its name. What is kept is left alone. The host should
    /// not serve until a person has looked, because what such a part held is not in the running system.
    pub unknown: Vec<String>,
}

/// How much one `keep` wrote.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Wrote {
    /// Parts that ran, each written as its one row.
    pub parts: usize,
    /// Rows of parts' tables written (a table kept as one piece counts as one).
    pub rows: usize,
    /// Rows of parts' tables removed.
    pub removed: usize,
    /// Bytes handed to the file, in all.
    pub bytes: usize,
}

fn why(doing: &str) -> impl Fn(rusqlite::Error) -> String + '_ {
    move |e| format!("the store could not {doing}: {e}")
}

impl Store {
    /// Open the file, making it if it is not there, with the layout Theo declares.
    pub fn open(file: &Path) -> Result<Store, String> {
        Store::open_laid_out(file, &LAYOUT)
    }

    /// Open the file with a layout given here. If the file is in another layout, what it keeps is
    /// moved to this one first: all of it, or on failure none.
    pub fn open_laid_out(file: &Path, layout: &[Layout]) -> Result<Store, String> {
        // The file holds password hashes and sign-in tokens: only its owner may read it. SQLite gives
        // the files it makes beside this one the same permissions.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let made = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(file).map_err(|e| format!("the store could not make its file: {e}"))?;
            made.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| format!("the store could not close its file to others: {e}"))?;
        }
        let mut db = Connection::open(file).map_err(why("open its file"))?;
        // A write is on the disk before `keep` returns, and readers of the file never block it.
        db.pragma_update(None, "journal_mode", "WAL").map_err(why("set its journal"))?;
        db.pragma_update(None, "synchronous", "FULL").map_err(why("set how it writes"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS parts (path TEXT PRIMARY KEY, bytes BLOB NOT NULL, messages INTEGER NOT NULL) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS table_rows (path TEXT NOT NULL, name TEXT NOT NULL, key BLOB NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (path, name, key)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS whole_tables (path TEXT NOT NULL, name TEXT NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (path, name)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS layouts (path TEXT NOT NULL, name TEXT NOT NULL, how TEXT NOT NULL, PRIMARY KEY (path, name)) WITHOUT ROWID;",
        )
        .map_err(why("make its tables"))?;

        let mut places = BTreeMap::new();
        for l in layout {
            let path = KEPT.get(l.part).ok_or_else(|| format!("the layout names part {}, and there is no such part", l.part))?;
            match Place::of(l)? {
                Place::Common => {}
                place => drop(places.insert((path.to_string(), l.table.to_string()), place)),
            }
        }
        // The layout the file is in, and what has to move for it to be in this one.
        let was: BTreeMap<(String, String), Place> = {
            let mut rows = db.prepare("SELECT path, name, how FROM layouts").map_err(why("read its layout"))?;
            let rows = rows.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), Place::read(&r.get::<_, String>(2)?)))).map_err(why("read its layout"))?;
            rows.collect::<Result<_, _>>().map_err(why("read its layout"))?
        };
        let mut moved = Vec::new();
        let tx = db.transaction().map_err(why("begin moving"))?;
        let tables: BTreeSet<&(String, String)> = was.keys().chain(places.keys()).collect();
        // First everything is read from where it was and its old place cleared, then everything is
        // written, so that a table may take a place another has just left.
        let mut moving = Vec::new();
        for table in tables {
            let (old, new) = (was.get(table).unwrap_or(&Place::Common), places.get(table).unwrap_or(&Place::Common));
            if old != new {
                let (path, name) = table;
                let rows = read(&tx, old, path, name)?;
                clear(&tx, old, path, name)?;
                moving.push((path, name, new, rows));
            }
        }
        for (path, name, new, rows) in moving {
            make(&tx, new)?;
            write_all(&tx, new, path, name, &rows)?;
            match new {
                Place::Common => tx.execute("DELETE FROM layouts WHERE path = ?1 AND name = ?2", params![path, name]),
                _ => tx.execute("INSERT INTO layouts (path, name, how) VALUES (?1, ?2, ?3) ON CONFLICT (path, name) DO UPDATE SET how = ?3", params![path, name, new.written()]),
            }
            .map_err(why("record its layout"))?;
            moved.push(format!("{path}: {name} ({} rows) is now kept as {}", rows.len(), new.written()));
        }
        tx.commit().map_err(why("finish moving"))?;
        Ok(Store { db, places, moved })
    }

    /// What `open` moved, because the file was in another layout. For a person to be told.
    pub fn moved(&self) -> &[String] {
        &self.moved
    }

    fn place(&self, path: &str, name: &str) -> &Place {
        self.places.get(&(path.to_string(), name.to_string())).unwrap_or(&Place::Common)
    }

    /// Give every part back what was kept. Call it once, on a fresh system, before the first message.
    /// A part with nothing kept starts empty, as it does in a new Theo.
    pub fn load(&self, sys: &mut System) -> Result<Loaded, String> {
        let mut loaded = Loaded::default();
        let part = |path: &str| KEPT.iter().position(|p| *p == path);
        let mut rows = self.db.prepare("SELECT path, bytes FROM parts ORDER BY path").map_err(why("read its table"))?;
        let rows = rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(why("read its table"))?;
        for row in rows {
            let (path, bytes) = row.map_err(why("read a row"))?;
            match part(&path) {
                Some(part) => {
                    sys.put_back(part, &bytes).map_err(|e| format!("what was kept does not load. {e}"))?;
                    loaded.restored.push(PARTS[part].to_string());
                }
                None => loaded.unknown.push(path),
            }
        }
        // Then the rows of their tables, one at a time, from wherever the layout keeps them.
        // `put_back` left the tables empty.
        let mut tables: BTreeSet<(String, String)> = self.places.keys().cloned().collect();
        {
            let mut rows = self.db.prepare("SELECT DISTINCT path, name FROM table_rows").map_err(why("read its table of rows"))?;
            let rows = rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(why("read its table of rows"))?;
            for row in rows {
                tables.insert(row.map_err(why("read a row"))?);
            }
        }
        for (path, name) in tables {
            let Some(part) = part(&path) else {
                if !loaded.unknown.contains(&path) {
                    loaded.unknown.push(path);
                }
                continue;
            };
            let rows = read(&self.db, self.place(&path, &name), &path, &name)?;
            for (key, bytes) in &rows {
                sys.put_row(part, &name, key, bytes).map_err(|e| format!("what was kept does not load. {e}"))?;
            }
            if !rows.is_empty() && !loaded.restored.iter().any(|p| p == PARTS[part]) {
                loaded.restored.push(PARTS[part].to_string());
            }
        }
        // Being given its state is not a change to keep.
        sys.take_changed();
        Ok(loaded)
    }

    /// Write the state of every part that has run since the last call: all of them, or on failure
    /// none. Returns how many parts were written.
    pub fn keep(&mut self, sys: &mut System) -> Result<usize, String> {
        self.keep_counting(sys).map(|wrote| wrote.parts)
    }

    /// As `keep`, and says how much was written.
    pub fn keep_counting(&mut self, sys: &mut System) -> Result<Wrote, String> {
        let changed = sys.take_changed();
        let mut wrote = Wrote { parts: changed.len(), ..Wrote::default() };
        if changed.is_empty() {
            return Ok(wrote);
        }
        let tx = self.db.transaction().map_err(why("begin writing"))?;
        for part in &changed {
            let path = KEPT[*part];
            let bytes = sys.kept(*part);
            wrote.bytes += bytes.len();
            tx.prepare_cached("INSERT INTO parts (path, bytes, messages) VALUES (?1, ?2, 1) ON CONFLICT (path) DO UPDATE SET bytes = ?2, messages = messages + 1")
                .and_then(|mut q| q.execute(params![path, bytes]))
                .map_err(why("write a part"))?;
            // If the writing fails these rows are not asked for again: the host must stop, as it is told to.
            let mut whole: BTreeSet<&'static str> = BTreeSet::new();
            for row in sys.take_rows(*part) {
                let place = self.places.get(&(path.to_string(), row.table.to_string())).unwrap_or(&Place::Common);
                if *place == Place::Whole {
                    whole.insert(row.table);
                    continue;
                }
                match &row.value {
                    Some(bytes) => {
                        wrote.rows += 1;
                        wrote.bytes += row.key.len() + bytes.len();
                    }
                    None => wrote.removed += 1,
                }
                make(&tx, place)?;
                write_row(&tx, place, path, row.table, &row.key, row.value.as_deref())?;
            }
            // A table kept as one piece is written again whole when any row of it changed.
            for table in whole {
                let rows: Rows = sys.rows(*part).into_iter().filter(|row| row.table == table).filter_map(|row| Some((row.key, row.value?))).collect();
                wrote.rows += 1;
                wrote.bytes += write_all(&tx, &Place::Whole, path, table, &rows)?;
            }
        }
        tx.commit().map_err(why("finish writing"))?;
        Ok(wrote)
    }

    /// How many bytes each part's kept state takes, largest first, by the name it is kept under.
    /// For a person watching growth.
    pub fn sizes(&self) -> Result<Vec<(String, u64)>, String> {
        let mut sizes: BTreeMap<String, u64> = BTreeMap::new();
        {
            let mut rows = self
                .db
                .prepare("SELECT path, sum(n) FROM (SELECT path, length(bytes) AS n FROM parts UNION ALL SELECT path, length(key) + length(bytes) FROM table_rows UNION ALL SELECT path, length(bytes) FROM whole_tables) GROUP BY path")
                .map_err(why("read its table"))?;
            let rows = rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))).map_err(why("read its table"))?;
            for row in rows {
                let (path, n) = row.map_err(why("read a row"))?;
                sizes.insert(path, n);
            }
        }
        for ((path, _), place) in &self.places {
            if let Place::Own(table) = place {
                make(&self.db, place)?;
                let n: i64 = self.db.query_row(&format!("SELECT coalesce(sum(length(key) + length(bytes)), 0) FROM t_{table}"), [], |r| r.get(0)).map_err(why("read a table"))?;
                *sizes.entry(path.clone()).or_default() += n as u64;
            }
        }
        let mut sizes: Vec<(String, u64)> = sizes.into_iter().filter(|(_, n)| *n > 0).collect();
        sizes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        Ok(sizes)
    }
}
