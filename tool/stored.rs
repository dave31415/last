// Keeping state: how a value is turned into bytes to be kept, and brought back from them.
//
// The parts hold their state in memory. Something outside the system keeps it (a file, a database),
// so that the system can stop and start again with nothing lost. It can only keep bytes, so every
// state says here how it becomes bytes and comes back. Nothing in this file reads or writes anything:
// like `step`, it is all pure.
//
// The bytes are meant to outlive the code that wrote them:
// - A struct is kept as its fields by name. Bytes written before a field existed still load when the
//   new field can start empty (a number, a text, a list, a map, an `Option`). Bytes that hold a field
//   the struct no longer has still load; that field is dropped.
// - An enum is kept as the name of its variant, so variants may be added or put in another order.
// - Anything else (a field renamed, a variant removed, a type changed) fails to load, with a reason
//   that names the type and the field. It never loads as something else.
//
// Say how a type is kept by naming its fields, next to its definition:
//
//     shared::stored!(struct Record { username, name, hash });
//     shared::stored!(struct ChatId(a));
//     shared::stored!(struct State;);
//     shared::stored!(enum Waiting { Create { asker, now }, Outside(a), Nobody });
//
// Leave a field out and it does not compile.
//
// A state is kept whole: one change, and all its bytes are written again. A state that grows large
// may instead hold some of its data in tables, whose rows are kept one at a time:
//
//     pub struct State { last_id: u64, answers: Table<ChatId, Answer>, pieces: Table<(ChatId, u32), Piece> }
//     shared::stored!(struct State { last_id } tables { answers, pieces });
//
// A table is a map that remembers which of its rows were put in, changed or taken out. Whatever
// keeps the bytes asks for those rows after each message and writes only them. The part still
// reads and writes nothing: a table is a value like any other. Only a state may hold tables, and
// only as its own fields: a table cannot be kept inside anything else, and that does not compile.

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::boxed::Box;
use alloc::format;
pub use alloc::string::String;
pub use alloc::vec::Vec;

/// A value that can be kept as bytes and brought back.
pub trait Stored: Sized {
    /// Add this value's bytes to `out`.
    fn put(&self, out: &mut Vec<u8>);
    /// Read one value from the front of `from`.
    fn take(from: &mut Bytes) -> Result<Self, Lost>;
    /// What a field of this type starts as when the kept bytes were written before the field existed.
    /// `None`: there is no safe start, so loading fails.
    fn absent() -> Option<Self> {
        None
    }
    /// For a state with tables: the rows that were put in, changed or taken out since this was last
    /// asked. `put` leaves the tables out.
    fn take_rows(&mut self) -> Vec<Row> {
        Vec::new()
    }
    /// For a state with tables: every row it holds now.
    fn rows(&self) -> Vec<Row> {
        Vec::new()
    }
    /// For a state with tables: give back one row that was kept. `take` brings a state back with its
    /// tables empty; its rows are then given back one at a time.
    fn put_row(&mut self, table: &str, _key: &[u8], _value: &[u8]) -> Result<(), Lost> {
        Err(no_table("this state", table))
    }
}

/// One row of a table, as bytes to keep: the table's name, the row's key, and what the row holds.
/// `value` is `None` when the row was taken out, and whatever is kept under that key should go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub table: &'static str,
    pub key: Vec<u8>,
    pub value: Option<Vec<u8>>,
}

/// A map whose rows are kept one at a time. It remembers which rows have changed since they were
/// last asked for, so that only those are written. Only a part's state may hold one; see the top
/// of this file.
#[derive(Debug, Clone)]
pub struct Table<K, V> {
    rows: BTreeMap<K, V>,
    changed: BTreeSet<K>,
}

impl<K, V> Default for Table<K, V> {
    fn default() -> Self {
        Table { rows: BTreeMap::new(), changed: BTreeSet::new() }
    }
}

impl<K: Ord + Clone, V> Table<K, V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.rows.get(key)
    }
    pub fn contains_key(&self, key: &K) -> bool {
        self.rows.contains_key(key)
    }
    /// The row, to be changed. It counts as changed from here on, whatever is then done with it.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let row = self.rows.get_mut(key)?;
        self.changed.insert(key.clone());
        Some(row)
    }
    /// Put a row in, in place of any row with that key. Gives back the row it replaced.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.changed.insert(key.clone());
        self.rows.insert(key, value)
    }
    /// Take a row out, and give it back if it was there.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let row = self.rows.remove(key)?;
        self.changed.insert(key.clone());
        Some(row)
    }
    /// Take out every row for which `keep` says no.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        let changed = &mut self.changed;
        self.rows.retain(|key, value| {
            let stays = keep(key, value);
            if !stays {
                changed.insert(key.clone());
            }
            stays
        });
    }
    /// Every row, in the order of their keys.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.rows.iter()
    }
    /// The rows whose keys lie in `keys`, in the order of their keys.
    pub fn range(&self, keys: impl core::ops::RangeBounds<K>) -> impl Iterator<Item = (&K, &V)> {
        self.rows.range(keys)
    }
}

impl<K: Stored + Ord + Clone, V: Stored> Table<K, V> {
    /// Used by `stored!`: the rows that changed since this was last asked, under the table's name.
    #[doc(hidden)]
    pub fn take_changed(&mut self, table: &'static str) -> Vec<Row> {
        let changed = core::mem::take(&mut self.changed);
        changed.iter().map(|key| Row { table, key: keep(key), value: self.rows.get(key).map(keep) }).collect()
    }
    /// Used by `stored!`: every row, under the table's name.
    #[doc(hidden)]
    pub fn all(&self, table: &'static str) -> Vec<Row> {
        self.rows.iter().map(|(key, value)| Row { table, key: keep(key), value: Some(keep(value)) }).collect()
    }
    /// Used by `stored!`: give back a row that was kept. That is not a change to keep.
    #[doc(hidden)]
    pub fn put_row(&mut self, key: &[u8], value: &[u8]) -> Result<(), Lost> {
        let key = bring_back(key).map_err(|e| e.inside("a row's key"))?;
        self.rows.insert(key, bring_back(value).map_err(|e| e.inside("a row"))?);
        Ok(())
    }
}

/// Used by `stored!`: a row was kept for a table the state does not have.
#[doc(hidden)]
pub fn no_table(of: &str, table: &str) -> Lost {
    Lost(format!("{of}: a row was kept for a table `{table}`, and there is no such table"))
}

/// Used by `stored!`: the bytes hold, kept whole, what is now a table.
#[doc(hidden)]
pub fn now_a_table(of: &str, name: &str) -> Lost {
    Lost(format!("{of}: `{name}` was kept whole and is now a table"))
}

/// Why kept bytes could not be brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost(pub String);

impl Lost {
    pub fn new(why: &str) -> Lost {
        Lost(String::from(why))
    }
    /// The same reason, with where it happened put in front.
    pub fn inside(self, place: &str) -> Lost {
        Lost(format!("{place}: {}", self.0))
    }
}

/// All of a value's bytes.
pub fn keep<T: Stored>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    value.put(&mut out);
    out
}

/// The value these bytes were made from. Fails if they are not exactly one value.
pub fn bring_back<T: Stored>(bytes: &[u8]) -> Result<T, Lost> {
    let mut from = Bytes::new(bytes);
    let value = T::take(&mut from)?;
    if from.is_empty() { Ok(value) } else { Err(Lost::new("there are bytes left over")) }
}

/// Bytes being read, from the front.
pub struct Bytes<'a> {
    rest: &'a [u8],
}

impl<'a> Bytes<'a> {
    pub fn new(bytes: &'a [u8]) -> Bytes<'a> {
        Bytes { rest: bytes }
    }
    pub fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }
    pub fn byte(&mut self) -> Result<u8, Lost> {
        let (first, rest) = self.rest.split_first().ok_or_else(|| Lost::new("the bytes end too soon"))?;
        self.rest = rest;
        Ok(*first)
    }
    /// A whole number, written seven bits at a time, smallest first.
    pub fn number(&mut self) -> Result<u64, Lost> {
        let mut n: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let bits = (b & 0x7f) as u64;
            if shift == 63 && bits > 1 {
                break;
            }
            n |= bits << shift;
            if b & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(Lost::new("a number is too long"))
    }
    /// How many of something follow. Each takes at least one byte, so more than are left is a mistake.
    pub fn count(&mut self) -> Result<usize, Lost> {
        let n = self.number()?;
        if n > self.rest.len() as u64 { Err(Lost::new("a count is larger than what is left")) } else { Ok(n as usize) }
    }
    /// The next `n` bytes, as their own piece.
    pub fn piece(&mut self) -> Result<Bytes<'a>, Lost> {
        let n = self.count()?;
        let (piece, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(Bytes { rest: piece })
    }
    pub fn text(&mut self) -> Result<&'a str, Lost> {
        core::str::from_utf8(self.piece()?.rest).map_err(|_| Lost::new("a text is not valid UTF-8"))
    }
}

pub fn put_number(mut n: u64, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub fn put_text(text: &str, out: &mut Vec<u8>) {
    put_number(text.len() as u64, out);
    out.extend_from_slice(text.as_bytes());
}

/// One named field: its name, then its bytes as a piece that can be stepped over.
pub fn put_field<T: Stored>(name: &str, value: &T, out: &mut Vec<u8>) {
    put_text(name, out);
    let bytes = keep(value);
    put_number(bytes.len() as u64, out);
    out.extend_from_slice(&bytes);
}

/// A named field that was found, or what it starts as if it was not.
pub fn field<T: Stored>(found: Option<T>, of: &str, name: &str) -> Result<T, Lost> {
    match found.or_else(T::absent) {
        Some(value) => Ok(value),
        None => Err(Lost(format!("{of}: the kept bytes have no `{name}`, and it cannot start empty"))),
    }
}

macro_rules! unsigned {
    ($($t:ty),*) => {$(
        impl Stored for $t {
            fn put(&self, out: &mut Vec<u8>) {
                put_number(*self as u64, out);
            }
            fn take(from: &mut Bytes) -> Result<Self, Lost> {
                <$t>::try_from(from.number()?).map_err(|_| Lost::new("a number is too large for its type"))
            }
            fn absent() -> Option<Self> {
                Some(0)
            }
        }
    )*};
}
unsigned!(u8, u16, u32, u64, usize);

macro_rules! signed {
    ($($t:ty),*) => {$(
        impl Stored for $t {
            fn put(&self, out: &mut Vec<u8>) {
                let n = *self as i64;
                put_number(((n << 1) ^ (n >> 63)) as u64, out);
            }
            fn take(from: &mut Bytes) -> Result<Self, Lost> {
                let z = from.number()?;
                let n = ((z >> 1) as i64) ^ -((z & 1) as i64);
                <$t>::try_from(n).map_err(|_| Lost::new("a number is too large for its type"))
            }
            fn absent() -> Option<Self> {
                Some(0)
            }
        }
    )*};
}
signed!(i8, i16, i32, i64, isize);

impl Stored for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        match from.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Lost::new("a yes-or-no is neither")),
        }
    }
    fn absent() -> Option<Self> {
        Some(false)
    }
}

impl Stored for char {
    fn put(&self, out: &mut Vec<u8>) {
        put_number(*self as u64, out);
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        u32::try_from(from.number()?).ok().and_then(char::from_u32).ok_or_else(|| Lost::new("a character is not one"))
    }
}

impl Stored for () {
    fn put(&self, _out: &mut Vec<u8>) {}
    fn take(_from: &mut Bytes) -> Result<Self, Lost> {
        Ok(())
    }
    fn absent() -> Option<Self> {
        Some(())
    }
}

impl Stored for String {
    fn put(&self, out: &mut Vec<u8>) {
        put_text(self, out);
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        from.text().map(String::from)
    }
    fn absent() -> Option<Self> {
        Some(String::new())
    }
}

impl<T: Stored> Stored for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                value.put(out);
            }
        }
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        match from.byte()? {
            0 => Ok(None),
            1 => T::take(from).map(Some),
            _ => Err(Lost::new("a maybe is neither there nor not")),
        }
    }
    fn absent() -> Option<Self> {
        Some(None)
    }
}

impl<T: Stored> Stored for Box<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (**self).put(out);
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        T::take(from).map(Box::new)
    }
}

macro_rules! many {
    ($($kind:ident $(: $bound:ident)?),*) => {$(
        impl<T: Stored $(+ $bound)?> Stored for $kind<T> {
            fn put(&self, out: &mut Vec<u8>) {
                put_number(self.len() as u64, out);
                for item in self {
                    item.put(out);
                }
            }
            fn take(from: &mut Bytes) -> Result<Self, Lost> {
                let n = from.count()?;
                let mut all = $kind::new();
                for _ in 0..n {
                    all.extend(Some(T::take(from)?));
                }
                Ok(all)
            }
            fn absent() -> Option<Self> {
                Some($kind::new())
            }
        }
    )*};
}
many!(Vec, VecDeque, BTreeSet: Ord);

impl<K: Stored + Ord, V: Stored> Stored for BTreeMap<K, V> {
    fn put(&self, out: &mut Vec<u8>) {
        put_number(self.len() as u64, out);
        for (key, value) in self {
            key.put(out);
            value.put(out);
        }
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        let n = from.count()?;
        let mut all = BTreeMap::new();
        for _ in 0..n {
            let key = K::take(from)?;
            all.insert(key, V::take(from)?);
        }
        Ok(all)
    }
    fn absent() -> Option<Self> {
        Some(BTreeMap::new())
    }
}

macro_rules! together {
    ($(($($t:ident $i:tt),+)),*) => {$(
        impl<$($t: Stored),+> Stored for ($($t,)+) {
            fn put(&self, out: &mut Vec<u8>) {
                $(self.$i.put(out);)+
            }
            fn take(from: &mut Bytes) -> Result<Self, Lost> {
                Ok(($($t::take(from)?,)+))
            }
        }
    )*};
}
together!((A 0), (A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3));

impl<T: Stored, const N: usize> Stored for [T; N] {
    fn put(&self, out: &mut Vec<u8>) {
        for item in self {
            item.put(out);
        }
    }
    fn take(from: &mut Bytes) -> Result<Self, Lost> {
        let mut all = Vec::with_capacity(N);
        for _ in 0..N {
            all.push(T::take(from)?);
        }
        all.try_into().map_err(|_| Lost::new("a fixed list has the wrong length"))
    }
}

/// Say how a struct or an enum is kept, by naming its fields. See the top of this file.
#[macro_export]
macro_rules! stored {
    (struct $name:ident;) => {
        impl $crate::Stored for $name {
            fn put(&self, _out: &mut $crate::stored::Vec<u8>) {}
            fn take(_from: &mut $crate::stored::Bytes) -> Result<Self, $crate::stored::Lost> {
                Ok($name)
            }
        }
    };
    (struct $name:ident ( $($f:ident),* $(,)? )) => {
        impl $crate::Stored for $name {
            fn put(&self, out: &mut $crate::stored::Vec<u8>) {
                let Self($($f),*) = self;
                $($crate::Stored::put($f, out);)*
            }
            fn take(from: &mut $crate::stored::Bytes) -> Result<Self, $crate::stored::Lost> {
                $(let $f = $crate::Stored::take(from).map_err(|e| e.inside(stringify!($name)))?;)*
                Ok(Self($($f),*))
            }
        }
    };
    (struct $name:ident { $($f:ident),* $(,)? }) => {
        impl $crate::Stored for $name {
            fn put(&self, out: &mut $crate::stored::Vec<u8>) {
                let Self { $($f),* } = self;
                $crate::stored_fields!(@put out; $($f),*);
            }
            fn take(from: &mut $crate::stored::Bytes) -> Result<Self, $crate::stored::Lost> {
                $crate::stored_fields!(@take from, stringify!($name); $($f),*);
                Ok(Self { $($f),* })
            }
        }
    };
    (struct $name:ident { $($f:ident),* $(,)? } tables { $($t:ident),* $(,)? }) => {
        impl $crate::Stored for $name {
            fn put(&self, out: &mut $crate::stored::Vec<u8>) {
                let Self { $($f,)* $($t: _,)* } = self;
                $crate::stored_fields!(@put out; $($f),*);
            }
            fn take(from: &mut $crate::stored::Bytes) -> Result<Self, $crate::stored::Lost> {
                $crate::stored_fields!(@take from, stringify!($name); $($f),*; tables $($t),*);
                Ok(Self { $($f,)* $($t: $crate::stored::Table::new(),)* })
            }
            fn take_rows(&mut self) -> $crate::stored::Vec<$crate::stored::Row> {
                let mut rows = $crate::stored::Vec::new();
                $(rows.extend(self.$t.take_changed(stringify!($t)));)*
                rows
            }
            fn rows(&self) -> $crate::stored::Vec<$crate::stored::Row> {
                let mut rows = $crate::stored::Vec::new();
                $(rows.extend(self.$t.all(stringify!($t)));)*
                rows
            }
            fn put_row(&mut self, table: &str, key: &[u8], value: &[u8]) -> Result<(), $crate::stored::Lost> {
                $(if table == stringify!($t) {
                    return self.$t.put_row(key, value).map_err(|e| e.inside(stringify!($t)).inside(stringify!($name)));
                })*
                let _ = (key, value);
                Err($crate::stored::no_table(stringify!($name), table))
            }
        }
    };
    (enum $name:ident { $($variants:tt)* }) => {
        impl $crate::Stored for $name {
            #[allow(irrefutable_let_patterns)]
            fn put(&self, out: &mut $crate::stored::Vec<u8>) {
                $crate::stored_variants!(@put self, out; $($variants)*);
            }
            fn take(from: &mut $crate::stored::Bytes) -> Result<Self, $crate::stored::Lost> {
                let variant = from.text()?;
                $crate::stored_variants!(@take from, variant, stringify!($name); $($variants)*);
                Err($crate::stored::Lost::new(stringify!($name)).inside("no such variant").inside(variant))
            }
        }
    };
}

/// Used by `stored!`: named fields, written and read.
#[doc(hidden)]
#[macro_export]
macro_rules! stored_fields {
    (@put $out:ident; $($f:ident),*) => {
        $crate::stored::put_number(0 $(+ { let _ = stringify!($f); 1 })*, $out);
        $($crate::stored::put_field(stringify!($f), $f, $out);)*
    };
    (@take $from:ident, $of:expr; $($f:ident),* $(; tables $($t:ident),*)?) => {
        $(let mut $f = None;)*
        for _ in 0..$from.count()? {
            let name = $from.text()?;
            #[allow(unused_mut, unused_variables)]
            let mut piece = $from.piece()?;
            // What was kept whole does not load as a table: its rows would be quietly lost.
            $($(if name == stringify!($t) {
                return Err($crate::stored::now_a_table($of, stringify!($t)));
            })*)?
            $(if name == stringify!($f) {
                $f = Some($crate::Stored::take(&mut piece).map_err(|e| e.inside(stringify!($f)).inside($of))?);
                continue;
            })*
        }
        $(let $f = $crate::stored::field($f, $of, stringify!($f))?;)*
    };
}

/// Used by `stored!`: the variants of an enum, one at a time.
#[doc(hidden)]
#[macro_export]
macro_rules! stored_variants {
    (@put $s:ident, $out:ident;) => {};
    (@put $s:ident, $out:ident; $v:ident ( $($f:ident),* ) $(, $($rest:tt)*)?) => {
        if let Self::$v($($f),*) = $s {
            $crate::stored::put_text(stringify!($v), $out);
            $($crate::Stored::put($f, $out);)*
            return;
        }
        $crate::stored_variants!(@put $s, $out; $($($rest)*)?);
    };
    (@put $s:ident, $out:ident; $v:ident { $($f:ident),* } $(, $($rest:tt)*)?) => {
        if let Self::$v { $($f),* } = $s {
            $crate::stored::put_text(stringify!($v), $out);
            $crate::stored_fields!(@put $out; $($f),*);
            return;
        }
        $crate::stored_variants!(@put $s, $out; $($($rest)*)?);
    };
    (@put $s:ident, $out:ident; $v:ident $(, $($rest:tt)*)?) => {
        if let Self::$v = $s {
            $crate::stored::put_text(stringify!($v), $out);
            return;
        }
        $crate::stored_variants!(@put $s, $out; $($($rest)*)?);
    };
    (@take $from:ident, $variant:ident, $of:expr;) => {};
    (@take $from:ident, $variant:ident, $of:expr; $v:ident ( $($f:ident),* ) $(, $($rest:tt)*)?) => {
        if $variant == stringify!($v) {
            $(let $f = $crate::Stored::take($from).map_err(|e| e.inside(stringify!($v)).inside($of))?;)*
            return Ok(Self::$v($($f),*));
        }
        $crate::stored_variants!(@take $from, $variant, $of; $($($rest)*)?);
    };
    (@take $from:ident, $variant:ident, $of:expr; $v:ident { $($f:ident),* } $(, $($rest:tt)*)?) => {
        if $variant == stringify!($v) {
            $crate::stored_fields!(@take $from, concat!($of, "::", stringify!($v)); $($f),*);
            return Ok(Self::$v { $($f),* });
        }
        $crate::stored_variants!(@take $from, $variant, $of; $($($rest)*)?);
    };
    (@take $from:ident, $variant:ident, $of:expr; $v:ident $(, $($rest:tt)*)?) => {
        if $variant == stringify!($v) {
            return Ok(Self::$v);
        }
        $crate::stored_variants!(@take $from, $variant, $of; $($($rest)*)?);
    };
}
