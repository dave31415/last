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
    (@take $from:ident, $of:expr; $($f:ident),*) => {
        $(let mut $f = None;)*
        for _ in 0..$from.count()? {
            let name = $from.text()?;
            #[allow(unused_mut, unused_variables)]
            let mut piece = $from.piece()?;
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
