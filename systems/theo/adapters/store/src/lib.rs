//! Keeps what Theo's parts hold, so that Theo can stop and start again with nothing lost.
//!
//! Theo's parts hold their state in memory and cannot read or write anything. This crate is outside
//! Theo's border. After each message the host asks it to `keep` what changed; at a start the host
//! asks it to `load` what was kept into a fresh system. It keeps one row for each part, in one
//! SQLite file: the part's path and its state as the bytes the part's own code makes of it.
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
use std::path::Path;
use system::{PARTS, System};

/// The file where the parts' state is kept.
pub struct Store {
    db: Connection,
}

/// What a start found in the file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// Parts that were given back what they held.
    pub restored: Vec<String>,
    /// Rows for parts this version of Theo does not have: a part that was renamed or removed.
    /// The rows are left alone. The host should not serve until a person has looked, because what
    /// such a part held is not in the running system.
    pub unknown: Vec<String>,
}

fn why(doing: &str) -> impl Fn(rusqlite::Error) -> String + '_ {
    move |e| format!("the store could not {doing}: {e}")
}

impl Store {
    /// Open the file, making it if it is not there.
    pub fn open(file: &Path) -> Result<Store, String> {
        // The file holds password hashes and sign-in tokens: only its owner may read it. SQLite gives
        // the files it makes beside this one the same permissions.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let made = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(file).map_err(|e| format!("the store could not make its file: {e}"))?;
            made.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| format!("the store could not close its file to others: {e}"))?;
        }
        let db = Connection::open(file).map_err(why("open its file"))?;
        // A write is on the disk before `keep` returns, and readers of the file never block it.
        db.pragma_update(None, "journal_mode", "WAL").map_err(why("set its journal"))?;
        db.pragma_update(None, "synchronous", "FULL").map_err(why("set how it writes"))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS parts (path TEXT PRIMARY KEY, bytes BLOB NOT NULL, messages INTEGER NOT NULL) WITHOUT ROWID")
            .map_err(why("make its table"))?;
        Ok(Store { db })
    }

    /// Give every part back what was kept. Call it once, on a fresh system, before the first message.
    /// A part with no row starts empty, as it does in a new Theo.
    pub fn load(&self, sys: &mut System) -> Result<Loaded, String> {
        let mut rows = self.db.prepare("SELECT path, bytes FROM parts ORDER BY path").map_err(why("read its table"))?;
        let rows = rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(why("read its table"))?;
        let mut loaded = Loaded::default();
        for row in rows {
            let (path, bytes) = row.map_err(why("read a row"))?;
            match PARTS.iter().position(|p| *p == path) {
                Some(part) => {
                    sys.put_back(part, &bytes).map_err(|e| format!("what was kept does not load. {e}"))?;
                    loaded.restored.push(path);
                }
                None => loaded.unknown.push(path),
            }
        }
        // Being given its state is not a change to keep.
        sys.take_changed();
        Ok(loaded)
    }

    /// Write the state of every part that has run since the last call: all of them, or on failure
    /// none. Returns how many parts were written.
    pub fn keep(&mut self, sys: &mut System) -> Result<usize, String> {
        let changed = sys.take_changed();
        if changed.is_empty() {
            return Ok(0);
        }
        let tx = self.db.transaction().map_err(why("begin writing"))?;
        {
            let mut write = tx
                .prepare_cached("INSERT INTO parts (path, bytes, messages) VALUES (?1, ?2, 1) ON CONFLICT (path) DO UPDATE SET bytes = ?2, messages = messages + 1")
                .map_err(why("write a part"))?;
            for part in &changed {
                write.execute(params![PARTS[*part], sys.kept(*part)]).map_err(why("write a part"))?;
            }
        }
        tx.commit().map_err(why("finish writing"))?;
        Ok(changed.len())
    }

    /// How many bytes each part's kept state takes, largest first. For a person watching growth.
    pub fn sizes(&self) -> Result<Vec<(String, u64)>, String> {
        let mut rows = self.db.prepare("SELECT path, length(bytes) FROM parts ORDER BY length(bytes) DESC, path").map_err(why("read its table"))?;
        let rows = rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))).map_err(why("read its table"))?;
        rows.collect::<Result<_, _>>().map_err(why("read a row"))
    }
}
