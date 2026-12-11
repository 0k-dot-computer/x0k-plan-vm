
# Cell data: JSON across a fold's boundary

```turtle folio:document
implementation:plan-vm\/cell-data a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The one JSON vocabulary a fold's input and output cross into PLAN and back, without silent truncation; every host that runs a fold calls it instead of keeping a copy." ;
    x0k:concerns "plan", "cells", "codec", "dispatch", "fold", "data", "bounds" ;
    x0k:cites implementation:malleable-runtime\/cell-dispatch,
        implementation:thoughthook-cell\/record,
        implementation:gallowglass\/corpus-prelude-values,
        implementation:plan-vm\/codec ;
    x0k:constrainedBy architecture:cell-substrate ;
    x0k:motivatedBy intent:3b1a99a7-6486-485c-bcff-2ab13668e49f,
        intent:8a8007f2-ac39-4f3f-afb9-ec4e78aaef0b ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/data.rs" .
```

A cell's fold is a PLAN function from one value to a step. Everything it knows
arrives in that value — the verb's body, and inside the body the rows its
declared read bound — and everything it says leaves as data inside `Done` or
inside an effect request. Hosts speak JSON on both sides of that, so each host
needs the same small vocabulary to carry a JSON value into PLAN and back. This
module is that vocabulary, and it is the only copy of it: the dispatch host
(`x0k:implementation/malleable-runtime/cell-dispatch`) and every crate that
runs a cell's seed in its own process (`x0k:implementation/thoughthook-cell/record`)
call these functions rather than transcribing them.

The single copy matters because the defect this module exists to prevent came
from a copy. The encoder used to keep at most 1024 items of every array, and
it did so silently. `triage.record` folds one claims read, ordered by entity,
and `x0k:settlement/…` sorts after every claim, declaration and entry in it, so
on a store of a few hundred entries the owner's settlements were exactly the
rows the routing cell never saw; it answered `pending` where the owner's word
makes an entry `settled`. Thoughthook's listing arrives oldest first, so the
same cut dropped exactly the newest thoughts, and `recent` stopped showing a
catch that had landed. When the dispatch host was repaired, the copy in the
thoughthook crate kept cutting. One codec cannot fall behind itself.

## The contract

- **Whole or not at all.** `json_to_plan` carries every item of every array
  and every entry of every object. There is no breadth bound on the way in:
  a fold's answer is a function of the whole read, so a read cut short is not
  a smaller answer but a different one.
- **Bounds refuse, typed.** Two bounds remain. `MAX_DATA_DEPTH` limits
  nesting, because encoding and decoding each spend one native frame per
  level. `MAX_SEQ_ITEMS` limits one decoded sequence, which stops a runaway
  spine from being unwound forever. Both are guards, sized far past any read.
  Crossing either is `DataError::Bound`, which names the bound, its limit and
  what crossed it. Nothing here truncates, and nothing turns data into a null.
- **Text the encoding cannot carry refuses, named.** A string is a bare Nat
  with no length beside it, so a string or object key that ends in NUL would
  cross as the string without that byte, a different value. The host's door
  refuses it by name instead (`DataError::Malformed`). A NUL anywhere else in
  the text is ordinary content and crosses unchanged.
- **Strict on the way out.** `plan_to_json` reads only the data constructors.
  Anything else is `DataError::Malformed`, never a silent null.
- **Shared where it repeats.** One conversion builds each tag once and each
  distinct text once, and the value it builds is the value the tree would
  be, node for node ("Into PLAN").
- **Pure.** Nothing here touches a store, a journal or a clock. `force` is
  the only evaluation, and it runs only to read a value a fold already built.

The vocabulary is the one the folds themselves transcribe (the Gallowglass
`Json` type, `x0k:implementation/gallowglass/corpus-prelude-values`): null is
`0`, `(1 b)` a bool, `(2 n)` a u64, `(3 strNat)` a string, `(4 seq)` an array,
`(5 entries)` an object of `(8 key value)` pairs, and a sequence is `(7 head
tail)` cons cells ending in `6`. Every number a host hands a fold crosses
exactly: `(9 magnitude)` is a negative integer and `(10 token)` any other
number past u64, its JSON text, the constructors the strict program
boundary uses, added without moving any existing tag. A fold that passes
such a value through hands back the number it was given; one that matches
it sees neither a u64 nor a string. Only the total fixture encoder still
writes a number past u64 as its JSON text under tag 3.

<a name="chunk-module"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#module`</sub>

```rust {#module}
//! Cell data: the JSON ↔ PLAN codec every host that runs a cell's fold uses
//! (`corpora/x0k/implementation/plan-vm/cell-data.md`). Tags 0..8 are the
//! folds' own `Json` constructors; 9 and 10 extend the strict program
//! boundary. Reads cross whole; the two bounds refuse with a typed error and
//! never truncate.

use crate::codec::decode_ctor;
use crate::eval::force;
use crate::value::{app, as_nat, nat_big, nat_str, nat_u, str_nat, V};
use num_bigint::BigUint;
use serde_json::{json, Map, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::convert::Infallible;
```

## Two bounds, one error

The depth bound protects the host's own stack, and the breadth guard protects
it from a spine that never ends. Neither is a page size. We raised the breadth
guard from 1024 to a million when reads stopped being cut, because at 1024 it
was a real limit on what a fold could say: a thoughthook listing of more than
1024 rows would refuse on the way out.

A third bound came with the sharing rule (`x0k:implementation/plan-vm/machine`,
"Every walk is sharing-aware"). JSON is a tree and PLAN data is a graph, so a
decoded value is the tree its data spells, and the first two bounds do not
bound that: an array holding the same array twice, sixty levels down, is
within both and spells 2^60 values. The decoder cannot share what JSON cannot
say, so it counts what it writes, `MAX_DATA_NODES` in all, and refuses past
it with the same error. Four million is past anything the depth and breadth
bounds admit from a value that does not share, short of a sequence of a
million objects each holding three fields.

<a name="chunk-limits"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#limits`</sub>

```rust {#limits}
/// Nesting admitted across the boundary, both ways: the encoder and the
/// decoder each spend one native frame per level.
pub const MAX_DATA_DEPTH: usize = 64;

/// Items one decoded sequence, or one level of a strict program input, may
/// hold. A guard against a runaway spine, not a page size: inbound cell data
/// is encoded whole, and no read a host binds comes near it.
pub const MAX_SEQ_ITEMS: usize = 1 << 20;

/// JSON values one decode may write in all: what a shared value spells as
/// a tree, bounded.
pub const MAX_DATA_NODES: usize = 1 << 22;
```

The error separates *too large to carry* from *not data at all*, because the
callers treat them differently. A fold that reduces to a bare nat has no
answer, and that is a shape, not a fault. A fold whose answer is too large
to carry has an answer that was lost, and that has to fail.

<a name="chunk-errors"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#errors`</sub>

```rust {#errors}
/// A value past one of the two bounds, naming which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataBoundExceeded {
    /// `MAX_DATA_DEPTH`, `MAX_SEQ_ITEMS` or `MAX_DATA_NODES`.
    pub bound: &'static str,
    pub limit: usize,
    /// What crossed it, in the caller's own words.
    pub what: &'static str,
}

impl DataBoundExceeded {
    pub fn depth(what: &'static str) -> Self {
        Self { bound: "MAX_DATA_DEPTH", limit: MAX_DATA_DEPTH, what }
    }

    pub fn items(what: &'static str) -> Self {
        Self { bound: "MAX_SEQ_ITEMS", limit: MAX_SEQ_ITEMS, what }
    }

    pub fn nodes(what: &'static str) -> Self {
        Self { bound: "MAX_DATA_NODES", limit: MAX_DATA_NODES, what }
    }
}

impl std::fmt::Display for DataBoundExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} exceeds {} ({})", self.what, self.bound, self.limit)
    }
}

impl std::error::Error for DataBoundExceeded {}

/// Why a value did not cross.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataError {
    /// Past a bound: the value was data, and too large to carry.
    Bound(DataBoundExceeded),
    /// Not data: an unknown constructor, a non-nat where a nat belongs, text
    /// that is not UTF-8 or that ends in NUL, a number that does not fit.
    Malformed(String),
}

impl From<DataBoundExceeded> for DataError {
    fn from(bound: DataBoundExceeded) -> Self {
        Self::Bound(bound)
    }
}

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bound(bound) => bound.fmt(f),
            Self::Malformed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for DataError {}

fn malformed(why: impl Into<String>) -> DataError {
    DataError::Malformed(why.into())
}
```

## Into PLAN

The encoder is total. It walks items in a loop rather than by recursion, so
breadth costs memory linear in the value and nothing else. It still recurses
on depth, and past the depth bound it writes a null. Being total, it also
writes a string that ends in NUL as the Nat of the string without it, the
only Nat there is for those bytes. Both are kept for the fixtures that build
folds out of this codec, where a total function is the convenient one. A host
never reaches either: `plan_input` checks first and refuses by name.

JSON is a tree and PLAN data is a graph, so the encoder need not spell every
repeat as a new node. A read set of rows repeats the same few constructor
tags at every value, item and field, and the same keys in every row: in the
tree it spells, the tags are about a third of the nodes and the repeated keys
about a tenth of the bytes. So one conversion builds each nat it would build
again only once, and every place the value holds it holds that node:

- each of the nats 0 through 10, which are the vocabulary's eleven tags and
  also a bool's 0 or 1 and any number that small;
- each text, one node per distinct text, whether an object key, a string or
  the text a number past u64 is written as.

The value is the same value. PLAN equality is structural (`val_eq` compares
nodes pair by pair and takes no shortcut on an address) and a node never
changes, so nothing can tell a shared nat from an equal one built apart.
What could tell is a table keyed by address, and none of those answers
differently:

- The machine's memo, its record of long spines and the jets' cache of weak
  heads key applications only. A nat is its own normal form and is never
  remembered, and a conversion still builds one application per
  occurrence, so they meet the applications they met before.
- The seed writer interns nat atoms by value, the canonical writer interns
  by content, and the full dump hashes structure and writes a nat inline,
  so a shared nat writes the same bytes under the same pin id.
- No jet compares addresses to decide an answer.
- A trace numbers nodes by address, so it numbers a shared nat once: it
  shows the heap as it is.

The nats a conversion has built are kept for that conversion only. A node is
an `Rc`, so a table that outlived one conversion would be its thread's, and a
worker thread lives long: it would keep alive every key and string of every
read it ever converted. Kept for one conversion, the table holds nothing the
converted value does not. It fills as the walk meets each nat, so a
conversion never builds a node the tree it spells would not have built, and a
small value costs what its tree does.

<a name="chunk-into-plan"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#into-plan`</sub>

```rust {#into-plan}
/// JSON → PLAN data, every item of every array and object carried. Nesting
/// past [`MAX_DATA_DEPTH`] becomes null and a trailing NUL drops, which keeps
/// this total for fixtures; a host crosses through [`plan_input`], which
/// refuses such a value first.
pub fn json_to_plan(v: &Value, depth: usize) -> V {
    json_into_plan(v, depth, Numbers::AsText, &mut Nats::default())
}

/// The nats one conversion has built, kept so it builds each once: the
/// nats 0 through 10, and each text by its bytes. It lives as long as the
/// conversion, so it keeps alive nothing the converted value does not hold.
#[derive(Default)]
struct Nats<'a> {
    /// The vocabulary's tags, `small[t]` the nat `t`.
    small: [Option<V>; 11],
    /// Each text, borrowed from the value where the value holds it: a key
    /// or a string; a number's text is the conversion's own.
    texts: HashMap<Cow<'a, str>, V>,
}

impl<'a> Nats<'a> {
    /// The nat `n`; one node for each of the vocabulary's tags.
    fn nat(&mut self, n: u64) -> V {
        match usize::try_from(n).ok().and_then(|at| self.small.get_mut(at)) {
            Some(kept) => kept.get_or_insert_with(|| nat_u(n)).clone(),
            None => nat_u(n),
        }
    }

    /// `text` as a nat; one node for each distinct text.
    fn text(&mut self, text: impl Into<Cow<'a, str>>) -> V {
        self.text_with(text, |text| Ok::<_, Infallible>(nat_big(str_nat(text)))).unwrap_or_else(|never| match never {})
    }

    /// [`Nats::text`], built by `build` the first time, which may refuse it.
    fn text_with<E>(&mut self, text: impl Into<Cow<'a, str>>, build: impl FnOnce(&str) -> Result<V, E>) -> Result<V, E> {
        let text = text.into();
        if let Some(kept) = self.texts.get(text.as_ref()) {
            return Ok(kept.clone());
        }
        let built = build(&text)?;
        self.texts.insert(text, built.clone());
        Ok(built)
    }
}

/// How an encoding writes a number past u64.
#[derive(Clone, Copy)]
enum Numbers {
    /// As its JSON text, a string: the fixtures' encoding.
    AsText,
    /// Exactly: a negative integer as `(9 magnitude)`, any other as
    /// `(10 token)`: the host's door.
    Exact,
}

/// `v` as PLAN data, `depth` levels down, its numbers past u64 written as
/// `numbers` says, its nats built once in `nats`.
fn json_into_plan<'a>(v: &'a Value, depth: usize, numbers: Numbers, nats: &mut Nats<'a>) -> V {
    if depth >= MAX_DATA_DEPTH {
        return nats.nat(0);
    }
    match v {
        Value::Null => nats.nat(0),
        Value::Bool(b) => app(nats.nat(1), nats.nat(*b as u64)),
        Value::Number(n) => match (n.as_u64(), n.as_i64(), numbers) {
            (Some(u), _, _) => app(nats.nat(2), nats.nat(u)),
            (None, _, Numbers::AsText) => app(nats.nat(3), nats.text(n.to_string())),
            (None, Some(negative), Numbers::Exact) => app(nats.nat(9), nats.nat(negative.unsigned_abs())),
            (None, None, Numbers::Exact) => app(nats.nat(10), nats.text(n.to_string())),
        },
        Value::String(s) => app(nats.nat(3), nats.text(s.as_str())),
        Value::Array(items) => {
            let mut acc = nats.nat(6);
            for item in items.iter().rev() {
                let item = json_into_plan(item, depth + 1, numbers, nats);
                acc = app(app(nats.nat(7), item), acc);
            }
            app(nats.nat(4), acc)
        }
        Value::Object(map) => {
            let mut acc = nats.nat(6);
            for (key, val) in map.iter().rev() {
                let val = json_into_plan(val, depth + 1, numbers, nats);
                let pair = app(app(nats.nat(8), nats.text(key.as_str())), val);
                acc = app(app(nats.nat(7), pair), acc);
            }
            app(nats.nat(5), acc)
        }
    }
}
```

The host's door checks the two things the encoder would lose, before encoding
any of it: nesting past the bound, and a string or object key that ends in
NUL. The check stops at the bound, so rejecting a pathological value costs at
most that many frames.

The NUL refusal came after the door had dropped that byte without a word
(intent `906c3d7c`). `Core.Json` had just learned to refuse it
(`x0k:implementation/plan-vm/datum`, "Text"), and a fold handed the shorter
string is judging a value nobody wrote, so this door refuses it too. Before the
change a read-only scan of arca's main profile on 2026-10-05 found no stored
value a fold could be handed that ends in NUL: none among the entry store's
392,933 fact payloads (every string, every key of a record or of a text that
parses as JSON) and none in any cell journal. So no fold result moved. The
refusal shows the last 64 characters of the string, because a stored text can
be long and the end is where the fault is.

<a name="chunk-plan-input"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#plan-input`</sub>

```rust {#plan-input}
/// Refuse, before encoding, what [`json_to_plan`] would not carry exactly:
/// nesting past [`MAX_DATA_DEPTH`], and a string or object key ending in NUL.
fn admit_input(v: &Value, depth: usize, what: &'static str) -> Result<(), DataError> {
    if depth >= MAX_DATA_DEPTH {
        return Err(DataBoundExceeded::depth(what).into());
    }
    match v {
        Value::String(text) => admit_text(text, "string", what),
        Value::Array(items) => items.iter().try_for_each(|item| admit_input(item, depth + 1, what)),
        Value::Object(map) => map.iter().try_for_each(|(key, item)| {
            admit_text(key, "object key", what)?;
            admit_input(item, depth + 1, what)
        }),
        _ => Ok(()),
    }
}

/// A string's Nat has no length, so a final NUL would cross as the shorter
/// string: refused by name, showing at most the string's last 64 characters.
fn admit_text(text: &str, kind: &str, what: &'static str) -> Result<(), DataError> {
    if text.as_bytes().last() != Some(&0) {
        return Ok(());
    }
    let count = text.chars().count();
    let tail: String = text.chars().skip(count.saturating_sub(64)).collect();
    let elided = if count > 64 { "…" } else { "" };
    Err(malformed(format!(
        "{what}: {kind} {elided}{tail:?} ends in a NUL byte, which a bare Nat cannot carry"
    )))
}

/// A host's encoder for what it hands a fold: a value too deep to carry, or
/// holding text that ends in NUL, is refused by name, and everything else is
/// carried whole, every number exactly.
pub fn plan_input(v: &Value, what: &'static str) -> Result<V, DataError> {
    admit_input(v, 0, what)?;
    Ok(json_into_plan(v, 0, Numbers::Exact, &mut Nats::default()))
}

/// [`plan_input`] of `v` where it sits `depth` levels down a larger input,
/// admitted as the larger input would admit it: what a host converts a part
/// with when it puts an input together from parts.
pub fn plan_input_at(v: &Value, depth: usize, what: &'static str) -> Result<V, DataError> {
    admit_input(v, depth, what)?;
    Ok(json_into_plan(v, depth, Numbers::Exact, &mut Nats::default()))
}

/// What [`json_to_plan`] makes of an object whose fields, in order, are
/// `fields`, each already in PLAN form; each key is admitted as
/// [`plan_input`] admits one.
pub fn object_of_plans<K: AsRef<str>>(fields: Vec<(K, V)>, what: &'static str) -> Result<V, DataError> {
    let mut nats = Nats::default();
    let mut acc = nats.nat(6);
    for (key, value) in fields.into_iter().rev() {
        admit_text(key.as_ref(), "object key", what)?;
        let pair = app(app(nats.nat(8), nat_big(str_nat(key.as_ref()))), value);
        acc = app(app(nats.nat(7), pair), acc);
    }
    Ok(app(nats.nat(5), acc))
}
```

A host that hands a fold the same large part on many calls, such as a read
set that has not moved, converts that part once and puts each call's input
together from parts: `plan_input_at` converts a part as it sits in the whole,
and `object_of_plans` joins converted fields into the object `json_to_plan`
would have made, so the fold is handed exactly the value converting the
whole would have given it.

Shared pure programs take a stricter door. Admission code has to see the whole
captured reply, because a dropped duplicate would turn a refusal into
permission. It also has to see every value exactly, so this door refuses text
the content-nat ABI cannot round-trip (a trailing NUL), and it carries negative
integers and floats under their own tags instead of as text. It refuses past
either bound.

<a name="chunk-into-plan-strict"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#into-plan-strict`</sub>

```rust {#into-plan-strict}
/// Lossless admitted subset of JSON for shared pure programs.
pub fn json_to_plan_strict(v: &Value, depth: usize) -> Result<V, DataError> {
    strict_into_plan(v, depth, &mut Nats::default())
}

/// `value` as a content nat, refused when the ABI would not give it back.
fn content_nat(value: &str) -> Result<V, DataError> {
    let encoded = str_nat(value);
    if nat_str(&encoded).as_deref() != Some(value) {
        return Err(malformed("program input string cannot round-trip through the content-nat ABI"));
    }
    Ok(nat_big(encoded))
}

/// [`json_to_plan_strict`] of `v`, its nats built once in `nats`.
fn strict_into_plan<'a>(v: &'a Value, depth: usize, nats: &mut Nats<'a>) -> Result<V, DataError> {
    if depth >= MAX_DATA_DEPTH {
        return Err(DataBoundExceeded::depth("program input nesting").into());
    }
    Ok(match v {
        Value::Null => nats.nat(0),
        Value::Bool(value) => app(nats.nat(1), nats.nat(*value as u64)),
        Value::Number(value) => {
            if let Some(number) = value.as_u64() {
                app(nats.nat(2), nats.nat(number))
            } else if let Some(number) = value.as_i64() {
                app(nats.nat(9), nats.nat(number.unsigned_abs()))
            } else {
                app(nats.nat(10), nats.text_with(value.to_string(), content_nat)?)
            }
        }
        Value::String(value) => app(nats.nat(3), nats.text_with(value.as_str(), content_nat)?),
        Value::Array(items) => {
            if items.len() > MAX_SEQ_ITEMS {
                return Err(DataBoundExceeded::items("a program input sequence").into());
            }
            let mut sequence = nats.nat(6);
            for item in items.iter().rev() {
                let item = strict_into_plan(item, depth + 1, nats)?;
                sequence = app(app(nats.nat(7), item), sequence);
            }
            app(nats.nat(4), sequence)
        }
        Value::Object(entries) => {
            if entries.len() > MAX_SEQ_ITEMS {
                return Err(DataBoundExceeded::items("a program input object").into());
            }
            let mut sequence = nats.nat(6);
            for (key, value) in entries.iter().rev() {
                let key = nats.text_with(key.as_str(), content_nat)?;
                let value = strict_into_plan(value, depth + 1, nats)?;
                let pair = app(app(nats.nat(8), key), value);
                sequence = app(app(nats.nat(7), pair), sequence);
            }
            app(nats.nat(5), sequence)
        }
    })
}
```

## Out of PLAN

The decoder walks the same tags in reverse. `decode_ctor` does the forcing and
spine-splitting, so each arm reads as the inverse of an encoder line. It reads
the strict tags too, so any host decodes any fold's answer the same way.

PLAN reduces lazily, so decoding an answer does two kinds of work: it forces
the parts the fold left unreduced, which is the fold's own deferred work, and
it writes JSON. Every force a decode makes goes through `forcing`, which adds
its time to the costed decode under way on the thread, if one is
(`answer_of_costed`), and is a flag read otherwise. A value that is already
reduced (a nat, or a nat applied to its fields, which PLAN leaves as it is)
has nothing to force (`is_weak_head_data`, the test the jets' seam reads
data by), so `forcing` reads no clock for it: a decode of an
answer whose fields were reduced reads the clock only where a field was
left lazy.

<a name="chunk-out-of-plan"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#out-of-plan`</sub>

```rust {#out-of-plan}
/// PLAN data → JSON, strict: anything outside the vocabulary is an error,
/// never a silent null.
pub fn plan_to_json(v: &V, depth: usize) -> Result<Value, DataError> {
    decode_counted(v, depth, &mut 0)
}

/// `plan_to_json`, counting every value it writes against `MAX_DATA_NODES`.
fn decode_counted(v: &V, depth: usize, written: &mut usize) -> Result<Value, DataError> {
    if depth >= MAX_DATA_DEPTH {
        return Err(DataBoundExceeded::depth("a decoded value's nesting").into());
    }
    *written += 1;
    if *written > MAX_DATA_NODES {
        return Err(DataBoundExceeded::nodes("a decoded value").into());
    }
    let (tag, args) = forcing(v, || decode_ctor(v)).map_err(|e| malformed(format!("a value is not data: {e}")))?;
    match (u64::try_from(&tag).ok(), args.as_slice()) {
        (Some(0), []) => Ok(Value::Null),
        (Some(1), [b]) => Ok(Value::Bool(nat_of(b, "bool")? != BigUint::ZERO)),
        (Some(2), [n]) => Ok(json!(u64::try_from(&nat_of(n, "number")?)
            .map_err(|_| malformed("number does not fit u64"))?)),
        (Some(9), [magnitude]) => {
            let magnitude = u64::try_from(&nat_of(magnitude, "signed magnitude")?)
                .map_err(|_| malformed("signed magnitude does not fit u64"))?;
            let limit = i64::MAX as u64 + 1;
            if magnitude == 0 || magnitude > limit {
                return Err(malformed("signed magnitude is outside the negative i64 range"));
            }
            Ok(json!(if magnitude == limit { i64::MIN } else { -(magnitude as i64) }))
        }
        (Some(10), [token]) => {
            let token = nat_str(&nat_of(token, "floating token")?)
                .ok_or_else(|| malformed("floating token is not UTF-8"))?;
            let number: serde_json::Number = serde_json::from_str(&token)
                .map_err(|e| malformed(format!("invalid floating token: {e}")))?;
            if !number.is_f64() {
                return Err(malformed("floating constructor requires a floating JSON number"));
            }
            Ok(Value::Number(number))
        }
        (Some(3), [s]) => Ok(Value::String(
            nat_str(&nat_of(s, "string")?).ok_or_else(|| malformed("string is not UTF-8"))?,
        )),
        (Some(4), [seq]) => Ok(Value::Array(
            plan_seq(seq)?.iter().map(|item| decode_counted(item, depth + 1, written)).collect::<Result<_, _>>()?,
        )),
        (Some(5), [entries]) => plan_object(entries, depth, written),
        _ => Err(malformed(format!("unknown data constructor (tag {tag}, arity {})", args.len()))),
    }
}
```

The helpers are public where a host needs them on its own. The dispatch
host reads an effect's tag with `nat_of` before it reads the argument.

<a name="chunk-out-of-plan-helpers"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#out-of-plan-helpers`</sub>

```rust {#out-of-plan-helpers}
/// Force `v` to a nat, naming what it was supposed to be.
pub fn nat_of(v: &V, wanted: &str) -> Result<BigUint, DataError> {
    let forced = forcing(v, || force(v.clone())).map_err(|e| malformed(format!("{wanted} did not evaluate: {e}")))?;
    as_nat(&forced).cloned().ok_or_else(|| malformed(format!("{wanted} is not a nat")))
}

/// Unwind one `(7 head tail)` / `6` spine into its items.
fn plan_seq(v: &V) -> Result<Vec<V>, DataError> {
    let mut out = Vec::new();
    let mut cur = v.clone();
    loop {
        let (tag, args) = forcing(&cur, || decode_ctor(&cur)).map_err(|e| malformed(format!("bad sequence: {e}")))?;
        match (u64::try_from(&tag).ok(), args.as_slice()) {
            (Some(6), []) => return Ok(out),
            (Some(7), [head, tail]) => {
                if out.len() >= MAX_SEQ_ITEMS {
                    return Err(DataBoundExceeded::items("a decoded sequence").into());
                }
                out.push(head.clone());
                cur = tail.clone();
            }
            _ => return Err(malformed(format!("unknown sequence constructor (tag {tag})"))),
        }
    }
}

/// Decode an object's `(8 key value)` entries.
fn plan_object(entries: &V, depth: usize, written: &mut usize) -> Result<Value, DataError> {
    let mut map = Map::new();
    for entry in plan_seq(entries)? {
        let (tag, args) = forcing(&entry, || decode_ctor(&entry)).map_err(|e| malformed(format!("bad object entry: {e}")))?;
        let (Some(8), [key, value]) = (u64::try_from(&tag).ok(), args.as_slice()) else {
            return Err(malformed("object entry is not an (8 key value) pair"));
        };
        let key = nat_str(&nat_of(key, "object key")?)
            .ok_or_else(|| malformed("object key is not UTF-8"))?;
        map.insert(key, decode_counted(value, depth + 1, written)?);
    }
    Ok(Value::Object(map))
}
```

A fold's `Done` answer takes one more distinction. A bare nat is no answer.
An answer past a bound is a lost answer, and it refuses.

<a name="chunk-answer"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#answer`</sub>

```rust {#answer}
/// What a fold's `Done` carries, as data: `None` for a value that is not
/// data (a bare nat), an error only for an answer past a bound.
pub fn answer_of(value: &V) -> Result<Option<Value>, DataError> {
    match plan_to_json(value, 0) {
        Ok(answer) => Ok(Some(answer)),
        Err(DataError::Bound(bound)) => Err(DataError::Bound(bound)),
        Err(DataError::Malformed(_)) => Ok(None),
    }
}

thread_local! {
    /// The time this thread's costed decode has spent forcing so far; none
    /// while no costed decode runs.
    static FORCING: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

/// `run`, the force of `v` a decode makes, its time added to the costed
/// decode under way on this thread, if one is and `v` has anything to
/// force.
fn forcing<T>(v: &V, run: impl FnOnce() -> T) -> T {
    if crate::eval::is_weak_head_data(v) || FORCING.with(|spent| spent.get().is_none()) {
        return run();
    }
    let began = std::time::Instant::now();
    let ran = run();
    let took = began.elapsed();
    FORCING.with(|spent| spent.set(spent.get().map(|so_far| so_far + took)));
    ran
}

/// `run` as a costed decode: what it gives, and the time its forces took.
/// The costed decode it ran inside, if any, is put back however it ends.
fn costed<T>(run: impl FnOnce() -> T) -> (T, std::time::Duration) {
    /// The costed decode to put back.
    struct Outer(Option<std::time::Duration>);
    impl Drop for Outer {
        fn drop(&mut self) {
            FORCING.with(|spent| spent.set(self.0));
        }
    }
    let _outer = Outer(FORCING.with(|spent| spent.replace(Some(std::time::Duration::ZERO))));
    let ran = run();
    (ran, FORCING.with(std::cell::Cell::get).unwrap_or_default())
}

/// [`answer_of`], with the part of its time spent forcing the answer's
/// lazy parts; the rest was spent writing JSON. A costed decode inside
/// another's force is counted in that force.
pub fn answer_of_costed(value: &V) -> (Result<Option<Value>, DataError>, std::time::Duration) {
    costed(|| answer_of(value))
}
```

## What the tests pin

The dispatch host's end-to-end proof, fifteen hundred rows through a real
captured read, lives in its own chapter
(`a_read_past_a_thousand_rows_reaches_the_fold_whole`). So does thoughthook's,
the newest thought past row 1024 answering `recent`. These unit tests pin the
codec itself:

- breadth crosses whole in both directions, thousands of items deep;
- depth past the bound refuses by name at the host's door;
- so does a string or object key ending in NUL, at any depth, while a NUL
  anywhere else crosses unchanged;
- the strict door keeps every number exact and refuses what it cannot carry
  exactly, and the host's door hands a fold a float and a negative integer
  as the numbers they are, never as text;
- `answer_of` keeps "no answer" and "a lost answer" apart;
- `answer_of_costed` answers what `answer_of` answers, and counts as forcing
  the time spent reducing an answer's lazy part, a part forced before it is
  decoded costing none of it, and a costed decode that panics leaves none
  behind;
- a value that shares its parts is decoded within `MAX_DATA_NODES` or refused
  by name, never written out as the tree it spells;
- one conversion, through every door, builds one node per tag and one per
  distinct key or string, however many rows repeat them;
- what it builds is the value the vocabulary's table spells, node for node,
  across nested and empty containers, every kind of number, unicode text, a
  NUL inside a string, a key equal to a string and texts sharing a prefix;
- rows shaped like a cell's read set build at most 55% of the bytes the tree
  they spell would, counted by the constructors' own byte counter.

<a name="chunk-tests"></a><sub>[`src/data.rs`](../../crates/x0k-plan/src/data.rs) · `#tests`</sub>

```rust {#tests}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadth_crosses_whole_and_depth_refuses_by_name() {
        let rows: Vec<Value> = (0..3000).map(|n| json!({ "id": format!("row-{n:04}") })).collect();
        let index: Map<String, Value> =
            (0..2000).map(|n| (format!("key-{n:04}"), json!(n))).collect();
        let wide = json!({ "rows": rows, "index": index });
        let encoded = plan_input(&wide, "the fixture").unwrap();
        assert_eq!(plan_to_json(&encoded, 0).unwrap(), wide);
        assert_eq!(answer_of(&encoded).unwrap(), Some(wide));

        let mut too_deep = json!("leaf");
        for _ in 0..MAX_DATA_DEPTH { too_deep = json!([too_deep]); }
        assert_eq!(plan_input(&too_deep, "the fixture").unwrap_err(),
            DataError::Bound(DataBoundExceeded {
                bound: "MAX_DATA_DEPTH", limit: MAX_DATA_DEPTH, what: "the fixture",
            }));
        assert_eq!(answer_of(&nat_u(7)).unwrap(), None, "a bare nat is no answer, not a fault");
    }

    #[test]
    fn the_host_door_hands_a_fold_a_float_and_a_negative_integer_as_numbers() {
        let readings = json!({"cpu_pct": 41.7, "delta": -3, "floor": i64::MIN, "count": 64, "said": "41.7"});
        let encoded = plan_input(&readings, "the fixture").unwrap();
        assert_eq!(plan_to_json(&encoded, 0).unwrap(), readings, "every number comes back the number it was");
        let field = |name: &str| {
            let at = plan_input_at(&readings[name], 1, "the fixture").unwrap();
            u64::try_from(&decode_ctor(&at).unwrap().0).unwrap()
        };
        assert_eq!([field("cpu_pct"), field("delta"), field("floor"), field("count"), field("said")], [10, 9, 9, 2, 3],
            "a float and a negative integer cross under their own constructors, never as a string");
        assert_eq!(plan_to_json(&json_to_plan(&json!(41.7), 0), 0).unwrap(), json!("41.7"), "the fixture encoder keeps its text");
    }

    #[test]
    fn the_host_door_refuses_a_trailing_nul_by_name() {
        let key = |name: &str| Value::Object([(name.to_string(), json!(1))].into_iter().collect());
        let long = format!("{}\u{0}", "x".repeat(200));
        for (value, shown) in [
            (json!("tail\u{0}"), "string \"tail\\0\" ends in a NUL byte"),
            (json!("\u{0}"), "string \"\\0\" ends in a NUL byte"),
            (key("k\u{0}"), "object key \"k\\0\" ends in a NUL byte"),
            (json!({ "rows": [{ "id": "row", "note": ["ok", "deep\u{0}"] }] }), "string \"deep\\0\""),
            (json!([long]), "string …\"xxx"),
        ] {
            match plan_input(&value, "the fixture") {
                Err(DataError::Malformed(why)) => {
                    assert!(why.starts_with("the fixture: ") && why.contains(shown), "{why}");
                    assert!(why.chars().count() < 160, "the refusal elides a long string: {why}");
                }
                other => panic!("{value} crossed the host door: {other:?}"),
            }
        }

        let carried = json!({ "a\u{0}b": "\u{0}lead", "mid": "a\u{0}b", "empty": "" });
        assert_eq!(plan_to_json(&plan_input(&carried, "the fixture").unwrap(), 0).unwrap(), carried);
    }

    /// Sixty arrays deep, each holding the one below twice: inside the depth
    /// and breadth bounds, and 2^60 values as a tree. Refused by count, on a
    /// 1 MiB stack (the decoder spends a native frame per level, which is
    /// what `MAX_DATA_DEPTH` bounds), once four million are written.
    /// A costed decode that panics puts back what the thread had: none, so
    /// a decode after it reads no clock.
    #[test]
    fn a_costed_decode_that_panics_leaves_no_costed_decode_behind() {
        let panicked = std::panic::catch_unwind(|| costed(|| panic!("mid-decode")));
        assert!(panicked.is_err());
        assert_eq!(FORCING.with(std::cell::Cell::get), None, "the costed decode ended with the panic");
    }

    /// A string whose text is five thousand identity laws deep is decoded
    /// costed as `answer_of` decodes it, and its forcing is counted: more
    /// than the same string's forced before, and never more than the whole.
    #[test]
    fn a_costed_answer_counts_the_time_its_lazy_parts_took_to_force() {
        use crate::value::{law, str_nat};
        let identity = law(BigUint::from(1u8), nat_u(0), nat_u(1));
        let text = (0..5000).fold(nat_big(str_nat("deferred")), |inner, _| app(identity.clone(), inner));
        let lazy = app(nat_u(3), text);
        let forced = app(nat_u(3), nat_big(str_nat("deferred")));
        let began = std::time::Instant::now();
        let (answer, lazy_forcing) = answer_of_costed(&lazy);
        let whole = began.elapsed();
        assert_eq!(answer.unwrap(), Some(json!("deferred")));
        assert_eq!(answer_of(&lazy).unwrap(), Some(json!("deferred")));
        let (answer, forced_forcing) = answer_of_costed(&forced);
        assert_eq!(answer.unwrap(), Some(json!("deferred")));
        assert!(lazy_forcing > forced_forcing, "{lazy_forcing:?} forcing the lazy text, {forced_forcing:?} the forced");
        assert!(lazy_forcing <= whole, "{lazy_forcing:?} of {whole:?}");
    }

    #[test]
    fn a_shared_value_is_refused_by_count_not_written_out() {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                let doubled = (0..60).fold(nat_u(0), |inner, _| {
                    let items = app(app(nat_u(7), inner.clone()), app(app(nat_u(7), inner), nat_u(6)));
                    app(nat_u(4), items)
                });
                assert_eq!(
                    answer_of(&doubled).unwrap_err(),
                    DataError::Bound(DataBoundExceeded::nodes("a decoded value"))
                );
            })
            .expect("spawn")
            .join()
            .expect("the decode is bounded");
    }

    #[test]
    fn strict_program_data_preserves_numbers_and_rejects_lossy_inputs() {
        let value: Value = serde_json::from_str(
            r#"[-9223372036854775808,-7,0,18446744073709551615,1.0,-0.0,1.25e-50,"-7","1.0",{"nested":[true,null,""]}]"#,
        ).unwrap();
        let encoded = json_to_plan_strict(&value, 0).unwrap();
        let decoded = plan_to_json(&encoded, 0).unwrap();
        assert_eq!(decoded, value);
        assert!(decoded[0].as_i64().is_some());
        assert!(decoded[4].is_f64());
        assert!(decoded[7].is_string());
        assert_eq!(decoded[5].as_f64().unwrap().to_bits(), (-0.0_f64).to_bits());

        let too_wide = json!(vec![0; MAX_SEQ_ITEMS + 1]);
        assert!(matches!(json_to_plan_strict(&too_wide, 0),
            Err(DataError::Bound(DataBoundExceeded { bound: "MAX_SEQ_ITEMS", .. }))));
        let mut too_deep = Value::Null;
        for _ in 0..MAX_DATA_DEPTH { too_deep = json!([too_deep]); }
        assert!(json_to_plan_strict(&too_deep, 0).is_err());
        assert!(json_to_plan_strict(&json!("tail\u{0}"), 0).is_err());
        let bad_key = Value::Object([(String::from("key\u{0}"), Value::Null)].into_iter().collect());
        assert!(json_to_plan_strict(&bad_key, 0).is_err());

        assert!(plan_to_json(&app(nat_u(9), nat_u(0)), 0).is_err());
        assert!(plan_to_json(&app(nat_u(9), nat_u(u64::MAX)), 0).is_err());
        assert!(plan_to_json(&app(nat_u(10), nat_big(str_nat("1"))), 0).is_err());
        assert!(plan_to_json(&app(nat_u(10), nat_big(str_nat("1e400"))), 0).is_err());
    }

    #[test]
    fn data_round_trips() {
        let value = json!({
            "entity": "job-glinecki",
            "note": ["deck rail", 42, true, null],
            "nested": { "depth": 2 },
        });
        assert_eq!(plan_to_json(&json_to_plan(&value, 0), 0).unwrap(), value);
    }

    use crate::value::{val_eq, Val};
    use std::collections::HashSet;
    use std::rc::Rc;

    /// The vocabulary's table read straight, one node per occurrence: the
    /// tree a JSON value spells, numbers past u64 as text when `as_text`.
    fn spelled(v: &Value, as_text: bool) -> V {
        match v {
            Value::Null => nat_u(0),
            Value::Bool(b) => app(nat_u(1), nat_u(*b as u64)),
            Value::Number(n) => match (n.as_u64(), n.as_i64()) {
                (Some(u), _) => app(nat_u(2), nat_u(u)),
                _ if as_text => app(nat_u(3), nat_big(str_nat(&n.to_string()))),
                (None, Some(negative)) => app(nat_u(9), nat_u(negative.unsigned_abs())),
                (None, None) => app(nat_u(10), nat_big(str_nat(&n.to_string()))),
            },
            Value::String(s) => app(nat_u(3), nat_big(str_nat(s))),
            Value::Array(items) => app(nat_u(4), items.iter().rev()
                .fold(nat_u(6), |tail, item| app(app(nat_u(7), spelled(item, as_text)), tail))),
            Value::Object(map) => app(nat_u(5), map.iter().rev().fold(nat_u(6), |tail, (key, item)| {
                app(app(nat_u(7), app(app(nat_u(8), nat_big(str_nat(key))), spelled(item, as_text))), tail)
            })),
        }
    }

    /// Rows as a cell's read set holds them: every row the same keys, most
    /// values one of a few short words, an id of each row's own, and every
    /// tag of the vocabulary somewhere.
    fn rows(count: usize) -> Value {
        let statuses = ["ready", "in_progress", "done"];
        Value::Array((0..count).map(|n| json!({
            "id": format!("row-{n:05}"),
            "status": statuses[n % 3],
            "kind": "feature",
            "parent": "8577c8ac-9b63-4f27-972b-d1654de558b3",
            "priority": n % 5,
            "blocked": n % 7 == 0,
            "closed_at": null,
            "tags": ["deliver", "part"],
            "delta": -3,
            "share": 0.25,
        })).collect())
    }

    /// The nodes a value holds where a tag stands and where a text stands
    /// (an object key or a string), by identity, beside the distinct tags
    /// and texts they spell.
    #[derive(Default)]
    struct Census {
        tag_nodes: HashSet<*const Val>,
        tags: HashSet<u64>,
        text_nodes: HashSet<*const Val>,
        texts: HashSet<BigUint>,
    }

    fn census(value: &V) -> Census {
        let mut census = Census::default();
        let mut todo = vec![value.clone()];
        while let Some(mut head) = todo.pop() {
            let mut args = Vec::new();
            loop {
                let next = match &*head {
                    Val::App(f, x) => {
                        args.push(x.clone());
                        f.clone()
                    }
                    _ => break,
                };
                head = next;
            }
            args.reverse();
            let tag = as_nat(&head).and_then(|tag| u64::try_from(tag).ok()).expect("a tag heads data");
            census.tag_nodes.insert(Rc::as_ptr(&head));
            census.tags.insert(tag);
            let mut text = |at: &V| {
                census.text_nodes.insert(Rc::as_ptr(at));
                census.texts.insert(as_nat(at).expect("a text is a nat").clone());
            };
            match (tag, args.as_slice()) {
                (3, [s]) => text(s),
                (8, [key, item]) => {
                    text(key);
                    todo.push(item.clone());
                }
                (4 | 5, [seq]) => todo.push(seq.clone()),
                (7, [item, tail]) => todo.extend([item.clone(), tail.clone()]),
                _ => {}
            }
        }
        census
    }

    #[test]
    fn one_conversion_builds_each_tag_and_each_text_once() {
        let fixture = rows(2000);
        for (door, converted, tags) in [
            ("plan_input", plan_input(&fixture, "the fixture").unwrap(), 11),
            ("json_to_plan_strict", json_to_plan_strict(&fixture, 0).unwrap(), 11),
            ("json_to_plan", json_to_plan(&fixture, 0), 9),
        ] {
            let census = census(&converted);
            assert_eq!(census.tags.len(), tags, "{door}: the fixture writes every tag the door has");
            assert_eq!(census.tag_nodes.len(), census.tags.len(), "{door}: one node per tag");
            assert_eq!(census.text_nodes.len(), census.texts.len(), "{door}: one node per distinct key or string");
        }
    }

    #[test]
    fn a_shared_conversion_is_the_value_the_vocabulary_spells() {
        let corpus = [
            json!(null), json!(true), json!(false), json!(0), json!(10), json!(11), json!(u64::MAX),
            json!(-1), json!(i64::MIN), json!(1.5), json!(-0.0), json!(1e300),
            json!(""), json!("a"), json!("ünï ✓ 日本"), json!("exactly8"), json!("mid\u{0}nul"), json!("x".repeat(300)),
            json!([]), json!({}), json!([[], {}, [[]], { "": {} }]),
            json!({ "a": "a", "": "", "same": ["same", { "same": "same" }] }),
            json!({ "exactly8": "exactly8x", "exactly8x": ["exactly8", "exactly8y"] }),
            json!([1, [2, [3, [4, []]]], "x", null, true, -7, 2.5, { "n": 11, "m": 11 }]),
            rows(50),
        ];
        for value in &corpus {
            let exact = spelled(value, false);
            assert!(val_eq(&plan_input(value, "the corpus").unwrap(), &exact), "plan_input of {value}");
            assert!(val_eq(&json_to_plan_strict(value, 0).unwrap(), &exact), "json_to_plan_strict of {value}");
            assert!(val_eq(&json_to_plan(value, 0), &spelled(value, true)), "json_to_plan of {value}");
            let joined = object_of_plans(vec![("whole", plan_input_at(value, 1, "the corpus").unwrap())], "the corpus");
            assert!(val_eq(&joined.unwrap(), &spelled(&json!({ "whole": value }), false)), "object_of_plans of {value}");
        }
    }

    #[test]
    fn one_conversion_builds_about_half_the_bytes_of_the_tree_it_spells() {
        let fixture = rows(2000);
        let built = |convert: &dyn Fn() -> V| {
            let before = crate::value::allocated();
            let _converted = convert();
            crate::value::allocated() - before
        };
        let tree = built(&|| spelled(&fixture, false));
        let shared = built(&|| plan_input(&fixture, "the fixture").unwrap());
        assert!(shared * 100 <= tree * 55, "{shared} bytes built where the tree it spells is {tree}");
    }
}
```

## Where the copies still are

Three hosts run a cell's fold through this module: the dispatch host, the
thoughthook record, and the shell's doc-author host edge
(`x0k:implementation/servitor-ui/doc-author-host-edge`). The last of these
used to write any number that was not a u64 as `0`. Two other places carry
JSON into PLAN with their own encoder, and neither is a fold's input. They are
named here so a reader who finds one knows how it differs:

- `x0k-cell-replay` renders a surface seed's rows for display, with
  `plan-surface`'s own bounds. That is a view, not a fold's input.
- Servitor's claim-inference method runs inside the servitor host. It refuses
  past 1024 items loudly and never truncates.

A fold boundary that runs a cell's own seed belongs here. A host that writes
the tags out again has made the copy this chapter exists to remove.
