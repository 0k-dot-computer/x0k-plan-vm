
# PLAN data: the bytes a journal remembers

```turtle folio:document
implementation:plan-vm\/datum a x0k:Implementation ;
    x0k:status "stable" ;
    x0k:summary "Immutable PLAN data, its canonical bytes and its SHA-256 name: the identity every host must agree on for a recorded answer to replay." ;
    x0k:concerns "plan", "data", "codec", "identity", "journal" ;
    x0k:cites implementation:plan-vm\/codec,
        implementation:plan-vm\/cell-data,
        implementation:servitor\/rust-host,
        implementation:malleable-runtime\/drive-journal ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:implements architecture:core-and-edges ;
    x0k:motivatedBy intent:72cd7eaa-9ee5-40ee-9a03-6d984ed9d51e ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/datum.rs" .
```

A completed effect can be replayed only if every host agrees on the identity
of its answer. The shared machine owns that identity: immutable PLAN data,
its canonical bytes and SHA-256 name. Servitor calls this module; it has no
separate parser or hashing implementation.

Alice's session answers an effect with `(22 1 10)`. Its wire table and tree
dump describe the same value. Its permanent preimage is exactly
`["a",["a",["n","16"],["n","1"]],["n","a"]]`. Moving it between hosts
must preserve those bytes and its digest, including when the answer is read
from an older journal.

## The contract

This codec performs no IO, evaluation or authorization. It carries data only;
the evaluator's graph codec owns laws, pins and forcing
(`x0k:implementation/plan-vm/codec`). No new serialization vocabulary is
introduced: Nat/App trees and flat tables retain the machine's existing wire
form. Canonical bytes are compact JSON with exact lowercase natural spelling.
The canonical journal-envelope serializer remains the journal's own codec.
The core library's own data types (`Text`, lists, `NfDatum`, `Core.Json`) are
read and written here as well, as values of that same Nat/App form ("Gallowglass's
own data, read and written without evaluation").

## Immutable data, separate from evaluation

`PlanData` has only Nat and App. It carries no law, pin, continuation or
resource. A natural holds its hex spelling, and constructors normalize
numbers without evaluating an application. Owned Apps free their branches
through a heap worklist; consuming an App transfers both branches without
cloning them. Cloning and equality walk on the heap too: copies preserve literal
bytes, and equality compares both App orientation and exact natural spelling.
Borrowed matches retain the same Nat/App vocabulary. Malformed data returns one
`DatumError`; host adapters may preserve their own error variant.

<a name="chunk-datum-types"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-types`</sub>

```rust {#datum-types}
use serde_json::{Map, Value};

/// Malformed data or a non-canonical identity preimage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatumError(pub String);

impl std::fmt::Display for DatumError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DatumError {}

pub type Result<T> = std::result::Result<T, DatumError>;


pub const HASH_ALG: &str = "sha256";

#[derive(Eq)]
pub enum PlanData {
    Nat(String),
    App(Box<PlanData>, Box<PlanData>),
}

impl Clone for PlanData {
    fn clone(&self) -> Self {
        if let PlanData::Nat(hex) = self { return PlanData::Nat(hex.clone()); }
        enum Visit<'a> { Enter(&'a PlanData), Combine }
        let mut pending = vec![Visit::Enter(self)];
        let mut operands = Vec::new();
        while let Some(visit) = pending.pop() {
            let value = match visit {
                Visit::Enter(PlanData::Nat(hex)) => PlanData::Nat(hex.clone()),
                Visit::Enter(PlanData::App(head, tail)) => {
                    pending.extend([Visit::Combine, Visit::Enter(tail), Visit::Enter(head)]);
                    continue;
                }
                Visit::Combine => {
                    let (Some(tail), Some(head)) = (operands.pop(), operands.pop()) else {
                        unreachable!("a combine follows its two operands");
                    };
                    PlanData::App(Box::new(head), Box::new(tail))
                }
            };
            operands.push(value);
        }
        operands.pop().expect("a datum has a root")
    }
}

impl PartialEq for PlanData {
    fn eq(&self, other: &Self) -> bool {
        if let (PlanData::Nat(left), PlanData::Nat(right)) = (self, other) {
            return left == right;
        }
        let mut pending = vec![(self, other)];
        while let Some((left, right)) = pending.pop() {
            match (left, right) {
                (PlanData::Nat(left), PlanData::Nat(right)) if left == right => {},
                (PlanData::App(lh, lt), PlanData::App(rh, rt)) => {
                    pending.extend([(lt.as_ref(), rt.as_ref()), (lh.as_ref(), rh.as_ref())]);
                }
                _ => return false,
            }
        }
        true
    }
}

/// The derived form, `App(Nat("1"), Nat("2"))`, written from a heap work
/// stack: a derived `Debug` takes one native frame per level.
impl std::fmt::Debug for PlanData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        enum Visit<'a> { Value(&'a PlanData), Text(&'static str) }
        let mut pending = vec![Visit::Value(self)];
        while let Some(visit) = pending.pop() {
            match visit {
                Visit::Value(PlanData::Nat(hex)) => write!(f, "Nat({hex:?})")?,
                Visit::Value(PlanData::App(head, tail)) => {
                    f.write_str("App(")?;
                    pending.extend([Visit::Text(")"), Visit::Value(tail),
                        Visit::Text(", "), Visit::Value(head)]);
                }
                Visit::Text(text) => f.write_str(text)?,
            }
        }
        Ok(())
    }
}

impl PlanData {
    /// Consume an App without cloning either of its owned branches.
    pub fn into_app(self) -> Option<(PlanData, PlanData)> {
        if !matches!(&self, PlanData::App(_, _)) { return None; }
        let node = std::mem::ManuallyDrop::new(self);
        // The checked variant is App; its two Box fields are read once and
        // moved into the returned owners, each move freeing that allocation.
        // SAFETY: `node` is never accessed again and its destructor does not
        // run, so no datum has two owners.
        unsafe {
            let PlanData::App(head, tail) = &*node else { unreachable!("checked App"); };
            Some((*std::ptr::read(head), *std::ptr::read(tail)))
        }
    }
}

impl Drop for PlanData {
    fn drop(&mut self) {
        let PlanData::App(head, tail) = self else { return; };
        if matches!(head.as_ref(), PlanData::Nat(_))
            && matches!(tail.as_ref(), PlanData::Nat(_)) { return; }
        let mut pending = vec![std::mem::replace(self, PlanData::Nat(String::new()))];
        while let Some(value) = pending.pop() {
            if let Some((head, tail)) = value.into_app() {
                pending.extend([head, tail]);
            }
        }
    }
}

pub fn nat(n: u128) -> PlanData {
    PlanData::Nat(format!("{n:x}"))
}

pub fn nat_from_hex(hex: &str) -> PlanData {
    let trimmed = hex.trim_start_matches('0');
    PlanData::Nat(if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_ascii_lowercase()
    })
}

pub fn ctor(tag: u128, args: impl IntoIterator<Item = PlanData>) -> PlanData {
    let mut value = nat(tag);
    for arg in args {
        value = PlanData::App(Box::new(value), Box::new(arg));
    }
    value
}

pub fn nat_value(data: &PlanData) -> Result<u128> {
    match data {
        PlanData::Nat(hex) => u128::from_str_radix(hex, 16)
            .map_err(|err| DatumError(format!("bad Nat hex {hex:?}: {err}"))),
        PlanData::App(_, _) => Err(DatumError("expected Nat datum".to_string())),
    }
}
```

## Resident data without evaluation

A datum built by the current process becomes a resident machine value directly.
This walk preserves the App orientation and arbitrary-width naturals without
forcing anything or applying the wire decoder's input limits. Its post-order
work lives on the heap, so a long journal does not consume one native frame per
App. Host adapters retain their own malformed-natural error variant.

<a name="chunk-datum-resident"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-resident`</sub>

```rust {#datum-resident}
pub fn plan_data_to_value(data: &PlanData) -> Result<crate::value::V> {
    enum Visit<'a> {
        Enter(&'a PlanData),
        Combine,
    }
    let mut operands = Vec::new();
    let mut pending = vec![Visit::Enter(data)];
    while let Some(visit) = pending.pop() {
        let value = match visit {
            Visit::Enter(PlanData::Nat(hex)) => {
                let natural = num_bigint::BigUint::parse_bytes(hex.as_bytes(), 16)
                    .ok_or_else(|| DatumError(format!("bad nat hex {hex:?}")))?;
                crate::value::nat_big(natural)
            }
            Visit::Enter(PlanData::App(head, tail)) => {
                pending.extend([Visit::Combine, Visit::Enter(tail), Visit::Enter(head)]);
                continue;
            }
            Visit::Combine => {
                let (Some(tail), Some(head)) = (operands.pop(), operands.pop()) else {
                    unreachable!("a combine follows its two operands");
                };
                crate::value::app(head, tail)
            }
        };
        operands.push(value);
    }
    Ok(operands.pop().expect("a datum has a root"))
}
```

## A flat wire table

Alice's effect argument crosses as post-order rows. Each App refers only
to earlier rows. Both walks use explicit stacks; loading moves the last
use of a row and clones a shared row only while another use remains.

A table can share and `PlanData` cannot: a row named twice is cloned for its
first use. So loading is the one walk in this file that can spell a graph as
a tree, and sixty-four rows that each name the row before twice spell 2^64
nodes. Under the sharing rule (`x0k:implementation/plan-vm/machine`, "Every
walk is sharing-aware") such a walk must be bounded, and it is bounded before
it builds anything: one pass over the rows already counts each row's uses,
and it also sizes each row as the tree it spells, so the nodes the load will
allocate — every row once, and each shared row again for every use past its
last — are known up front, and a table past `MAX_TABLE_DATA_NODES` is refused
by name. A table a server wrote from a tree never shares a row, so for it the
count is its row count.

<a name="chunk-datum-table"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-table`</sub>

```rust {#datum-table}
pub fn plan_data_to_table(data: &PlanData) -> Value {
    enum Visit<'a> {
        Enter(&'a PlanData),
        Combine,
    }
    let mut rows: Vec<Value> = Vec::new();
    let mut operands: Vec<usize> = Vec::new();
    let mut pending = vec![Visit::Enter(data)];
    while let Some(visit) = pending.pop() {
        let row = match visit {
            Visit::Enter(PlanData::Nat(hex)) => Value::Array(vec!["n".into(), hex.as_str().into()]),
            Visit::Enter(PlanData::App(head, tail)) => {
                pending.extend([Visit::Combine, Visit::Enter(tail), Visit::Enter(head)]);
                continue;
            }
            Visit::Combine => {
                let (Some(tail), Some(head)) = (operands.pop(), operands.pop()) else {
                    unreachable!("a combine follows its two operands");
                };
                Value::Array(vec!["a".into(), head.into(), tail.into()])
            }
        };
        operands.push(rows.len());
        rows.push(row);
    }
    let root = rows.len() - 1;
    let mut table = Map::new();
    table.insert("table".to_string(), Value::Array(rows));
    table.insert("root".to_string(), root.into());
    Value::Object(table)
}

/// The most `PlanData` nodes one table load may allocate.
pub const MAX_TABLE_DATA_NODES: usize = 1 << 22;

pub fn plan_data_from_table(value: &Value) -> Result<PlanData> {
    let bad = |what: String| DatumError(format!("value table: {what}"));
    let rows = value.get("table").and_then(Value::as_array)
        .ok_or_else(|| bad("no table array".into()))?;
    let root = value.get("root").and_then(Value::as_u64).and_then(|r| usize::try_from(r).ok())
        .filter(|root| *root < rows.len())
        .ok_or_else(|| bad("no root row".into()))?;
    let operand = |row: &Value, at: usize, before: usize| -> Result<usize> {
        row.get(at).and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok())
            .filter(|i| *i < before)
            .ok_or_else(|| bad(format!("{row}: operand {at} is not an earlier row")))
    };
    let mut uses = vec![0usize; rows.len()];
    let mut size = vec![1usize; rows.len()];
    uses[root] = 1;
    for (i, row) in rows.iter().enumerate() {
        if row.get(0).and_then(Value::as_str) == Some("a") {
            let (head, tail) = (operand(row, 1, i)?, operand(row, 2, i)?);
            uses[head] += 1;
            uses[tail] += 1;
            size[i] = size[head].saturating_add(size[tail]).saturating_add(1);
        }
    }
    let allocated = uses.iter().zip(&size).fold(rows.len(), |total, (uses, size)| {
        total.saturating_add(uses.saturating_sub(1).saturating_mul(*size))
    });
    if allocated > MAX_TABLE_DATA_NODES {
        return Err(bad(format!(
            "spells {allocated} nodes as a tree, past MAX_TABLE_DATA_NODES ({MAX_TABLE_DATA_NODES})"
        )));
    }
    fn take(built: &mut [Option<PlanData>], uses: &mut [usize], i: usize) -> Option<PlanData> {
        uses[i] -= 1;
        if uses[i] == 0 { built[i].take() } else { built[i].clone() }
    }
    let mut built: Vec<Option<PlanData>> = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let arity = row.as_array().map_or(0, Vec::len);
        let data = match (row.get(0).and_then(Value::as_str), arity) {
            (Some("n"), 2) => PlanData::Nat(row[1].as_str()
                .ok_or_else(|| bad(format!("{row}: no hex")))?.to_string()),
            (Some("a"), 3) => {
                let (head, tail) = (operand(row, 1, i)?, operand(row, 2, i)?);
                let head = take(&mut built, &mut uses, head);
                let tail = take(&mut built, &mut uses, tail);
                let (Some(head), Some(tail)) = (head, tail) else {
                    return Err(bad(format!("{row}: operand already consumed")));
                };
                PlanData::App(Box::new(head), Box::new(tail))
            }
            _ => return Err(bad(format!("{row} is not a data row"))),
        };
        built.push(Some(data));
    }
    take(&mut built, &mut uses, root).ok_or_else(|| bad("root already consumed".into()))
}
```

## Tree projections

Fixtures and journal observations also use the tree form `["n", hex]`
or `["a", head, tail]`. These conversions have no resource budget of their
own. An ingress remains responsible for its materialization bounds; this
module is not an admission policy. They do keep native stack bounded: both
directions walk a heap work stack, as the canonical writer does, so a
million-App spine or cons list converts on a small stack. The JSON tree
they produce or read is `serde_json`'s, and its derived drop and its
serializer both recurse, one frame per level. A deep tree is therefore
taken apart with `dismantle_dump_value`, and written as the flat table
(`plan_data_to_table`) when it has to cross a wire.

<a name="chunk-datum-dump"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-dump`</sub>

```rust {#datum-dump}
pub fn plan_data_to_dump_value(data: &PlanData) -> Value {
    enum Visit<'a> {
        Enter(&'a PlanData),
        Combine,
    }
    let mut pending = vec![Visit::Enter(data)];
    let mut operands: Vec<Value> = Vec::new();
    while let Some(visit) = pending.pop() {
        let node = match visit {
            Visit::Enter(PlanData::Nat(hex)) => Value::Array(vec![
                Value::String("n".to_string()),
                Value::String(hex.clone()),
            ]),
            Visit::Enter(PlanData::App(head, tail)) => {
                pending.extend([Visit::Combine, Visit::Enter(tail), Visit::Enter(head)]);
                continue;
            }
            Visit::Combine => {
                let (Some(tail), Some(head)) = (operands.pop(), operands.pop()) else {
                    unreachable!("a combine follows its two operands");
                };
                Value::Array(vec![Value::String("a".to_string()), head, tail])
            }
        };
        operands.push(node);
    }
    operands.pop().expect("a datum has a root")
}

pub fn plan_data_from_dump_value(value: &Value) -> Result<PlanData> {
    enum Visit<'a> {
        Enter(&'a Value),
        Combine,
    }
    let mut pending = vec![Visit::Enter(value)];
    let mut operands: Vec<PlanData> = Vec::new();
    while let Some(visit) = pending.pop() {
        let node = match visit {
            Visit::Enter(value) => {
                let items = value.as_array().ok_or_else(|| {
                    DatumError("dump_value node must be a JSON array".to_string())
                })?;
                let kind = items
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| DatumError("dump_value node missing tag".to_string()))?;
                match kind {
                    "n" => {
                        if items.len() != 2 {
                            return Err(DatumError(format!(
                                "Nat dump_value arity {} != 2",
                                items.len()
                            )));
                        }
                        let hex = items[1].as_str().ok_or_else(|| {
                            DatumError("Nat dump_value payload must be a string".to_string())
                        })?;
                        PlanData::Nat(hex.to_string())
                    }
                    "a" => {
                        if items.len() != 3 {
                            return Err(DatumError(format!(
                                "App dump_value arity {} != 3",
                                items.len()
                            )));
                        }
                        pending.extend([Visit::Combine, Visit::Enter(&items[2]),
                            Visit::Enter(&items[1])]);
                        continue;
                    }
                    other => {
                        return Err(DatumError(format!(
                            "unknown dump_value node tag {other:?}"
                        )))
                    }
                }
            }
            Visit::Combine => {
                let (Some(tail), Some(head)) = (operands.pop(), operands.pop()) else {
                    unreachable!("a combine follows its two operands");
                };
                PlanData::App(Box::new(head), Box::new(tail))
            }
        };
        operands.push(node);
    }
    Ok(operands.pop().expect("a dump has a root"))
}

/// Free a JSON tree without one native frame per level: `serde_json`'s
/// derived drop recurses, so a deep tree from `plan_data_to_dump_value`
/// is taken apart here, its arrays and objects emptied onto a heap stack.
pub fn dismantle_dump_value(value: Value) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            Value::Array(items) => pending.extend(items),
            Value::Object(map) => pending.extend(map.into_iter().map(|(_, v)| v)),
            _ => {}
        }
    }
}
```

## Canonical bytes and identity

The writer emits the final canonical preimage directly: framing fragments
and borrowed natural bytes, in tree order, using a heap work stack. Byte
materialization collects those fragments; hashing feeds them directly into
SHA-256 without allocating either a prefix token stream or the full preimage.
A malformed natural refuses before either caller can return a result.

Decoding uses the scanner's prefix form, `N<hex>;` for a natural and
`A<head><tail>` for an application. Both spelling validation and tree
assembly use heap work stacks. A combine follows its two values; if input
refuses, the partial trees are dismantled iteratively too. SHA-256 names
the canonical bytes, not an evaluator handle or a table's incidental row order.

<a name="chunk-datum-edge-call"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-edge-call`</sub>

```rust {#datum-edge-call}
/// Emit only canonical Nat/App bytes; a malformed natural refuses the whole value.
fn write_canonical(data: &PlanData, mut emit: impl FnMut(&[u8])) -> Result<()> {
    enum Visit<'a> {
        Value(&'a PlanData),
        Bytes(&'static [u8]),
    }
    let mut pending = vec![Visit::Value(data)];
    while let Some(visit) = pending.pop() {
        match visit {
            Visit::Value(PlanData::Nat(hex)) => {
                if !valid_canonical_nat_hex(hex.as_bytes()) {
                    return Err(not_canonical("value"));
                }
                emit(b"[\"n\",\"");
                emit(hex.as_bytes());
                emit(b"\"]");
            }
            Visit::Value(PlanData::App(head, tail)) => {
                emit(b"[\"a\",");
                pending.extend([Visit::Bytes(b"]"), Visit::Value(tail),
                    Visit::Bytes(b","), Visit::Value(head)]);
            }
            Visit::Bytes(bytes) => emit(bytes),
        }
    }
    Ok(())
}

fn parse_plan_tokens(tokens: &[u8]) -> Result<PlanData> {
    enum Visit { Value, Combine }
    struct Built(Vec<PlanData>);

    let truncated = || DatumError("truncated value token stream".into());
    let mut pending = vec![Visit::Value];
    let mut built = Built(Vec::new());
    let mut pos = 0;
    while let Some(visit) = pending.pop() {
        match visit {
            Visit::Combine => {
                let tail = built.0.pop().ok_or_else(truncated)?;
                let head = built.0.pop().ok_or_else(truncated)?;
                built.0.push(PlanData::App(Box::new(head), Box::new(tail)));
            }
            Visit::Value => match tokens.get(pos).copied().ok_or_else(truncated)? {
                b'N' => {
                    pos += 1;
                    let start = pos;
                    while pos < tokens.len() && tokens[pos] != b';' { pos += 1; }
                    if pos == tokens.len() {
                        return Err(DatumError("unterminated Nat token".into()));
                    }
                    let hex = std::str::from_utf8(&tokens[start..pos])
                        .map_err(|error| DatumError(format!("Nat token is not UTF-8: {error}")))?;
                    pos += 1;
                    built.0.push(PlanData::Nat(hex.into()));
                }
                b'A' => {
                    pos += 1;
                    pending.extend([Visit::Combine, Visit::Value, Visit::Value]);
                }
                other => return Err(DatumError(format!("bad value token byte 0x{other:02x}"))),
            },
        }
    }
    if pos != tokens.len() { return Err(DatumError("trailing value tokens".into())); }
    built.0.pop().ok_or_else(truncated)
}

fn not_canonical(what: &str) -> DatumError {
    DatumError(format!("not a canonical PLAN {what}"))
}

pub fn canonical_nat_bytes(n: u128) -> Result<Vec<u8>> {
    Ok(format!("[\"n\",\"{n:x}\"]").into_bytes())
}

pub fn decode_nat_bytes(data: &[u8]) -> Result<u128> {
    let hex = parse_canonical_nat_bytes(data).ok_or_else(|| not_canonical("Nat"))?;
    let hex = std::str::from_utf8(hex).expect("a checked Nat is ASCII hex");
    u128::from_str_radix(hex, 16)
        .map_err(|err| DatumError(format!("bad decoded Nat hex {hex:?}: {err}")))
}

pub fn canonical_value_bytes(data: &PlanData) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    write_canonical(data, |part| bytes.extend_from_slice(part))?;
    Ok(bytes)
}

pub fn decode_value_bytes(data: &[u8]) -> Result<PlanData> {
    let tokens = tokens_from_canonical_value(data).ok_or_else(|| not_canonical("value"))?;
    parse_plan_tokens(&tokens)
}

pub fn canonical_bytes(data: &PlanData) -> Result<Vec<u8>> {
    canonical_value_bytes(data)
}

pub fn plan_data_hash(data: &PlanData) -> Result<String> {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    write_canonical(data, |part| hash.update(part))?;
    Ok(format!("{:x}", hash.finalize()))
}

pub fn sha256_hex(data: &[u8]) -> Result<String> {
    use sha2::Digest;
    Ok(format!("{:x}", sha2::Sha256::digest(data)))
}
```

## Accept exactly the identity preimage

Full-value identity permits lowercase hex with no leading zero and no
incidental whitespace. The standalone bounded-natural reader also accepts
uppercase and leading zeros, as its existing callers require. These are
different contracts: that convenience reader does not admit an identity
preimage. The work stack records whether a value, comma or closing bracket
is due, and rejects incomplete or trailing input.

<a name="chunk-datum-codec"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-codec`</sub>

```rust {#datum-codec}
fn is_hex_digit(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

fn valid_canonical_nat_hex(hex: &[u8]) -> bool {
    if hex.is_empty() {
        return false;
    }
    if hex == b"0" {
        return true;
    }
    hex[0] != b'0' && hex.iter().all(|b| matches!(*b, b'0'..=b'9' | b'a'..=b'f'))
}

enum ValueState {
    Value,
    Comma,
    CloseApp,
}

fn parse_canonical_nat_at(data: &[u8], pos: &mut usize) -> bool {
    if data.len().saturating_sub(*pos) < 9 || &data[*pos..*pos + 6] != b"[\"n\",\"" {
        return false;
    }
    let hex_start = *pos + 6;
    let mut hex_end = hex_start;
    while hex_end < data.len() && data[hex_end] != b'"' {
        hex_end += 1;
    }
    if !valid_canonical_nat_hex(&data[hex_start..hex_end]) {
        return false;
    }
    if data.len().saturating_sub(hex_end) < 2 || &data[hex_end..hex_end + 2] != b"\"]" {
        return false;
    }
    *pos = hex_end + 2;
    true
}

fn tokens_from_canonical_value(data: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    let mut stack = vec![ValueState::Value];
    while let Some(state) = stack.pop() {
        match state {
            ValueState::Value => {
                if data.len().saturating_sub(pos) >= 6 && &data[pos..pos + 6] == b"[\"n\",\"" {
                    let hex_start = pos + 6;
                    if !parse_canonical_nat_at(data, &mut pos) {
                        return None;
                    }
                    let hex_end = pos - 2;
                    out.push(b'N');
                    out.extend_from_slice(&data[hex_start..hex_end]);
                    out.push(b';');
                } else if data.len().saturating_sub(pos) >= 5 && &data[pos..pos + 5] == b"[\"a\"," {
                    pos += 5;
                    out.push(b'A');
                    stack.push(ValueState::CloseApp);
                    stack.push(ValueState::Value);
                    stack.push(ValueState::Comma);
                    stack.push(ValueState::Value);
                } else {
                    return None;
                }
            }
            ValueState::Comma => {
                if pos >= data.len() || data[pos] != b',' {
                    return None;
                }
                pos += 1;
            }
            ValueState::CloseApp => {
                if pos >= data.len() || data[pos] != b']' {
                    return None;
                }
                pos += 1;
            }
        }
    }
    if pos == data.len() {
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
fn canonical_value_from_tokens(tokens: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    let mut stack = vec![ValueState::Value];
    while let Some(state) = stack.pop() {
        match state {
            ValueState::Value => {
                if pos >= tokens.len() {
                    return None;
                }
                match tokens[pos] {
                    b'N' => {
                        pos += 1;
                        let hex_start = pos;
                        while pos < tokens.len() && tokens[pos] != b';' {
                            pos += 1;
                        }
                        if pos >= tokens.len() || !valid_canonical_nat_hex(&tokens[hex_start..pos]) {
                            return None;
                        }
                        out.extend_from_slice(b"[\"n\",\"");
                        out.extend_from_slice(&tokens[hex_start..pos]);
                        out.extend_from_slice(b"\"]");
                        pos += 1;
                    }
                    b'A' => {
                        pos += 1;
                        out.extend_from_slice(b"[\"a\",");
                        stack.push(ValueState::CloseApp);
                        stack.push(ValueState::Value);
                        stack.push(ValueState::Comma);
                        stack.push(ValueState::Value);
                    }
                    _ => return None,
                }
            }
            ValueState::Comma => out.push(b','),
            ValueState::CloseApp => out.push(b']'),
        }
    }
    if pos == tokens.len() {
        Some(out)
    } else {
        None
    }
}

fn parse_canonical_nat_bytes(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 9 {
        return None;
    }
    if &data[..6] != b"[\"n\",\"" || &data[data.len() - 2..] != b"\"]" {
        return None;
    }
    let hex = &data[6..data.len() - 2];
    if hex.is_empty() || !hex.iter().all(|b| is_hex_digit(*b)) {
        return None;
    }
    Some(hex)
}
```

## What the scanners prove

The grammar fixtures distinguish valid numbers from canonical spelling,
pin the decoder's prefix/JSON correspondence and scan a ten-thousand-node spine
without recursive parsing. Host integration fixtures separately pin actual
digests, evaluator-table interoperability and retained host error variants.

<a name="chunk-datum-codec-tests"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-codec-tests`</sub>

```rust {#datum-codec-tests}
#[cfg(test)]
mod codec_tests {
    use super::{
        canonical_value_from_tokens, parse_canonical_nat_bytes, tokens_from_canonical_value,
        valid_canonical_nat_hex,
    };

    fn validate_canonical_value_bytes(data: &[u8]) -> bool {
        tokens_from_canonical_value(data).is_some()
    }

    #[test]
    fn validates_canonical_hex() {
        assert!(valid_canonical_nat_hex(b"0"));
        assert!(valid_canonical_nat_hex(b"10"));
        assert!(valid_canonical_nat_hex(b"abcdef"));
        assert!(!valid_canonical_nat_hex(b""));
        assert!(!valid_canonical_nat_hex(b"00"));
        assert!(!valid_canonical_nat_hex(b"A"));
    }

    #[test]
    fn parses_nat_bytes() {
        assert_eq!(parse_canonical_nat_bytes(b"[\"n\",\"0\"]"), Some(&b"0"[..]));
        assert_eq!(
            parse_canonical_nat_bytes(b"[\"n\",\"deadBEEF\"]"),
            Some(&b"deadBEEF"[..])
        );
        assert_eq!(parse_canonical_nat_bytes(b"[\"a\",\"0\"]"), None);
        assert_eq!(parse_canonical_nat_bytes(b"[\"n\",\"\"]"), None);
    }

    #[test]
    fn validates_full_value_bytes() {
        assert!(validate_canonical_value_bytes(b"[\"n\",\"0\"]"));
        assert!(validate_canonical_value_bytes(
            b"[\"a\",[\"n\",\"1\"],[\"a\",[\"n\",\"2\"],[\"n\",\"3\"]]]"
        ));
        assert!(!validate_canonical_value_bytes(b"[\"n\",\"00\"]"));
        assert!(!validate_canonical_value_bytes(b"[\"n\",\"A\"]"));
        assert!(!validate_canonical_value_bytes(
            b"[\"a\",[\"n\",\"1\"],[\"n\",\"2\"]"
        ));
        assert!(!validate_canonical_value_bytes(
            b"[\"a\", [\"n\",\"1\"],[\"n\",\"2\"]]"
        ));
    }

    #[test]
    fn converts_between_tokens_and_canonical_bytes() {
        let canonical = b"[\"a\",[\"n\",\"1\"],[\"a\",[\"n\",\"2\"],[\"n\",\"3\"]]]";
        let tokens = b"AN1;AN2;N3;";
        assert_eq!(
            canonical_value_from_tokens(tokens),
            Some(canonical.to_vec())
        );
        assert_eq!(
            tokens_from_canonical_value(canonical),
            Some(tokens.to_vec())
        );
        assert_eq!(canonical_value_from_tokens(b"AN01;N2;"), None);
        assert_eq!(canonical_value_from_tokens(b"AN1;"), None);
    }

    #[test]
    fn validates_deep_spines_without_recursion() {
        let mut data = b"[\"n\",\"0\"]".to_vec();
        for _ in 0..10_000 {
            let mut next = b"[\"a\",".to_vec();
            next.extend_from_slice(&data);
            next.extend_from_slice(b",[\"n\",\"1\"]]");
            data = next;
        }
        assert!(validate_canonical_value_bytes(&data));
    }
}
```


## Encode an admitted deep spine without native stack growth

Flat transport does not impose a tree-depth bound. The encoding and decoding fixtures use
a twelve-thousand-App value and a 96 KiB worker stack, compare the exact
independent JSON preimage and its fixed SHA-256 digest, and dismantle the
owned test trees through the ordinary destructor. Destruction itself has a
separate small-stack proof, so encoding does not hide a recursive free. Cloning,
replacement and equality use both spine orientations under the same stack bound;
a flat table that names one deep row twice exercises the decoder's actual copy
path. Equality distinguishes a different terminal natural and a reversed App
orientation. Debug formatting and the JSON tree projections have their own
proof: on a 256 KiB stack, a million-App spine and a million-element cons
list format, project to a tree, read back equal, and the tree is taken
apart.

<a name="chunk-datum-packing-tests"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-packing-tests`</sub>

```rust {#datum-packing-tests}
#[cfg(test)]
mod packing_tests {
    use super::*;


    #[test]
    fn consuming_an_app_transfers_its_branches_without_copying_text() {
        let head = PlanData::Nat("a".repeat(8_193));
        let PlanData::Nat(hex) = &head else { unreachable!(); };
        let address = hex.as_ptr();
        let tail = ctor(7, [nat(8), nat(9)]);
        let value = PlanData::App(Box::new(head), Box::new(tail));
        let (head, tail) = value.into_app().unwrap();
        let PlanData::Nat(hex) = &head else { panic!("natural branch"); };
        assert_eq!(hex.len(), 8_193);
        assert_eq!(hex.as_ptr(), address, "the natural's buffer transfers without a clone");
        assert_eq!(canonical_value_bytes(&tail).unwrap(), br#"["a",["a",["n","7"],["n","8"]],["n","9"]]"#);
        assert!(nat(3).into_app().is_none());
    }

    #[test]
    fn owned_deep_datum_drops_on_a_small_stack() {
        for left in [false, true] {
            let mut value = nat(7);
            for _ in 0..12_000 {
                value = if left {
                    PlanData::App(Box::new(value), Box::new(nat(3)))
                } else {
                    PlanData::App(Box::new(nat(3)), Box::new(value))
                };
            }
            std::thread::Builder::new().name("datum-owned-drop".into())
                .stack_size(96 * 1024).spawn(move || drop(value)).unwrap().join().unwrap();
        }
    }

    fn deep_spine(left: bool, end: u128) -> PlanData {
        let mut value = nat(end);
        for _ in 0..12_000 {
            value = if left {
                PlanData::App(Box::new(value), Box::new(nat(3)))
            } else {
                PlanData::App(Box::new(nat(3)), Box::new(value))
            };
        }
        value
    }

    #[test]
    fn cloning_deep_datum_preserves_identity_on_a_small_stack() {
        for left in [false, true] {
            let value = deep_spine(left, 7);
            std::thread::scope(|scope| {
                std::thread::Builder::new().name("datum-clone".into())
                    .stack_size(96 * 1024).spawn_scoped(scope, || {
                        let mut copied = value.clone();
                        assert_eq!(canonical_value_bytes(&copied).unwrap(),
                            canonical_value_bytes(&value).unwrap());
                        let replacement = deep_spine(!left, 9);
                        copied.clone_from(&replacement);
                        assert_eq!(plan_data_hash(&copied).unwrap(),
                            plan_data_hash(&replacement).unwrap());
                    }).unwrap().join().unwrap();
            });
        }
    }

    #[test]
    fn comparing_deep_datum_preserves_shape_and_bytes_on_a_small_stack() {
        for left in [false, true] {
            let value = deep_spine(left, 7);
            let equal = deep_spine(left, 7);
            let different_end = deep_spine(left, 8);
            let different_shape = deep_spine(!left, 7);
            std::thread::scope(|scope| {
                std::thread::Builder::new().name("datum-equality".into())
                    .stack_size(96 * 1024).spawn_scoped(scope, || {
                        assert!(value == equal);
                        assert!(value != different_end);
                        assert!(value != different_shape);
                    }).unwrap().join().unwrap();
            });
        }
    }

    #[test]
    fn datum_copy_and_equality_preserve_literal_spelling_and_independent_buffers() {
        let wide = PlanData::Nat("a".repeat(8_193));
        let copied = wide.clone();
        let (PlanData::Nat(original), PlanData::Nat(copy)) = (&wide, &copied) else {
            panic!("copy preserves a natural");
        };
        assert_eq!(original, copy);
        assert_ne!(original.as_ptr(), copy.as_ptr());
        for spelling in ["", "00", "A", "1z", "1\0"] {
            let value = ctor(3, [PlanData::Nat(spelling.into()), nat(4)]);
            assert!(value == value.clone(), "cloning does not normalize even malformed data");
        }
        assert!(PlanData::Nat("01".into()) != PlanData::Nat("1".into()));
        assert!(PlanData::Nat("A".into()) != PlanData::Nat("a".into()));
        assert!(nat(3) != ctor(3, [nat(4)]));
        assert!(ctor(1, [ctor(2, [nat(3)]), nat(4)])
            != ctor(1, [nat(3), ctor(2, [nat(4)])]));
    }

    #[test]
    fn flat_table_shared_deep_row_is_copied_on_a_small_stack() {
        for left in [false, true] {
            let value = deep_spine(left, 7);
            let mut table = plan_data_to_table(&value);
            let root = table["root"].as_u64().unwrap();
            let rows = table["table"].as_array_mut().unwrap();
            let next = rows.len();
            rows.push(serde_json::json!(["a", root, root]));
            table["root"] = next.into();
            let branch = canonical_value_bytes(&value).unwrap();
            let mut expected = br#"["a","#.to_vec();
            expected.extend_from_slice(&branch);
            expected.push(b',');
            expected.extend_from_slice(&branch);
            expected.push(b']');
            std::thread::scope(|scope| {
                std::thread::Builder::new().name("datum-shared-row".into())
                    .stack_size(96 * 1024).spawn_scoped(scope, || {
                        let decoded = plan_data_from_table(&table).unwrap();
                        assert_eq!(canonical_value_bytes(&decoded).unwrap(), expected);
                    }).unwrap().join().unwrap();
            });
        }
    }

    /// Sixty-four rows, each naming the row before it twice: a table of 65
    /// rows that spells 2^64 nodes. Refused before anything is built, on a
    /// small stack; one doubling short of the bound still loads.
    #[test]
    fn a_doubling_table_is_refused_before_it_is_built() {
        let doubling = |levels: usize| {
            let mut rows = vec![serde_json::json!(["n", "1"])];
            for i in 0..levels {
                rows.push(serde_json::json!(["a", i, i]));
            }
            serde_json::json!({"table": rows, "root": levels})
        };
        std::thread::scope(|scope| {
            std::thread::Builder::new().name("datum-doubling".into())
                .stack_size(96 * 1024).spawn_scoped(scope, || {
                    let refused = plan_data_from_table(&doubling(64)).unwrap_err();
                    assert!(refused.0.contains("MAX_TABLE_DATA_NODES"), "{refused}");
                    assert!(plan_data_from_table(&doubling(20)).is_ok());
                }).unwrap().join().unwrap();
        });
    }

    #[test]
    fn resident_conversion_preserves_both_deep_app_orientations_on_a_small_stack() {
        use crate::value::Val;
        for left in [false, true] {
            let mut value = nat(7);
            for _ in 0..12_000 {
                value = if left {
                    PlanData::App(Box::new(value), Box::new(nat(3)))
                } else {
                    PlanData::App(Box::new(nat(3)), Box::new(value))
                };
            }
            std::thread::scope(|scope| {
                std::thread::Builder::new().name("datum-resident".into())
                    .stack_size(96 * 1024).spawn_scoped(scope, || {
                        let resident = plan_data_to_value(&value).unwrap();
                        let mut cursor = &resident;
                        for _ in 0..12_000 {
                            let Val::App(head, tail) = cursor.as_ref() else {
                                panic!("a resident App must remain an App");
                            };
                            let (next, leaf) = if left { (head, tail) } else { (tail, head) };
                            let Val::Nat(natural) = leaf.as_ref() else {
                                panic!("a natural must remain literal");
                            };
                            assert_eq!(natural.small(), Some(3));
                            cursor = next;
                        }
                        let Val::Nat(natural) = cursor.as_ref() else {
                            panic!("the spine must end at its original natural");
                        };
                        assert_eq!(natural.small(), Some(7));
                    }).unwrap().join().unwrap();
            });
            drop(value);
        }
    }

    #[test]
    fn resident_conversion_preserves_wide_naturals_and_refuses_malformed_data() {
        use crate::value::Val;
        let hex = "a".repeat(8_193);
        let value = plan_data_to_value(&PlanData::Nat(hex.clone())).unwrap();
        let Val::Nat(natural) = value.as_ref() else { panic!("literal natural"); };
        assert_eq!(natural.to_biguint().to_str_radix(16), hex);
        for hex in ["", "1z", "1\0"] {
            let data = ctor(1, [nat(2), PlanData::Nat(hex.into())]);
            assert_eq!(plan_data_to_value(&data).unwrap_err(),
                DatumError(format!("bad nat hex {hex:?}")));
        }
        let data = ctor(1, [ctor(2, [nat(3)]), ctor(4, [nat(5), nat(6)])]);
        let resident = plan_data_to_value(&data).unwrap();
        assert_eq!(crate::codec::dump_data(&resident).unwrap(), plan_data_to_dump_value(&data));
    }

    #[test]
    fn deep_identity_encoding_uses_heap_work_not_native_frames() {
        let mut value = nat(0);
        for _ in 0..12_000 {
            value = PlanData::App(Box::new(value), Box::new(nat(1)));
        }
        let mut expected = br#"["a","#.repeat(12_000);
        expected.extend_from_slice(br#"["n","0"]"#);
        expected.extend_from_slice(&br#",["n","1"]]"#.repeat(12_000));
        std::thread::scope(|scope| {
            std::thread::Builder::new().name("datum-identity".into())
                .stack_size(96 * 1024).spawn_scoped(scope, || {
                    assert_eq!(canonical_value_bytes(&value).unwrap(), expected);
                    assert_eq!(plan_data_hash(&value).unwrap(), "670f3f83ee706b20c1bd36670af860cd07129616d17019f01e813bd62e36ece9");
                }).unwrap().join().unwrap();
        });
        drop(value);
    }


    #[test]
    fn deep_identity_decoding_uses_heap_work_not_native_frames() {
        let mut bytes = br#"["a","#.repeat(12_000);
        bytes.extend_from_slice(br#"["n","0"]"#);
        bytes.extend_from_slice(&br#",["n","1"]]"#.repeat(12_000));
        std::thread::scope(|scope| {
            std::thread::Builder::new().name("datum-decoding".into())
                .stack_size(96 * 1024).spawn_scoped(scope, || {
                    let value = decode_value_bytes(&bytes).unwrap();
                    assert_eq!(canonical_value_bytes(&value).unwrap(), bytes);
                    assert_eq!(plan_data_hash(&value).unwrap(),
                        "670f3f83ee706b20c1bd36670af860cd07129616d17019f01e813bd62e36ece9");
                    drop(value);
                }).unwrap().join().unwrap();
        });
    }


    #[test]
    fn refusal_cleanup_dismantles_already_built_deep_values() {
        let mut tokens = b"A".to_vec();
        tokens.extend(std::iter::repeat_n(b'A', 12_000));
        tokens.extend_from_slice(b"N0;");
        tokens.extend_from_slice(&b"N1;".repeat(12_000));
        tokens.extend_from_slice(b"N\xff;");
        std::thread::Builder::new().name("datum-refusal".into()).stack_size(96 * 1024)
            .spawn(move || {
                let error = parse_plan_tokens(&tokens).unwrap_err();
                assert!(error.0.starts_with("Nat token is not UTF-8:"), "{error}");
            }).unwrap().join().unwrap();
    }

    const PROJECTION_DEPTH: u128 = 1_000_000;

    /// Debug, both tree projections and the tree's dismantling, on a
    /// 256 KiB stack: none of them recurses once per level.
    fn projects_on_a_small_stack(build: fn() -> PlanData, debug_prefix: &'static str, apps: u128) {
        std::thread::Builder::new().name("datum-projection".into())
            .stack_size(256 << 10)
            .spawn(move || {
                let value = build();
                let text = format!("{value:?}");
                assert!(text.starts_with(debug_prefix), "{}", &text[..64]);
                assert_eq!(text.matches("App(").count() as u128, apps);
                let tree = plan_data_to_dump_value(&value);
                let back = plan_data_from_dump_value(&tree).unwrap();
                assert_eq!(back, value);
                dismantle_dump_value(tree);
            })
            .unwrap().join().expect("projecting a deep datum takes bounded stack");
    }

    #[test]
    fn a_deep_spine_projects_on_a_small_stack() {
        projects_on_a_small_stack(
            || (0..PROJECTION_DEPTH).fold(nat(0), |spine, i| PlanData::App(Box::new(spine), Box::new(nat(i)))),
            "App(App(App(",
            PROJECTION_DEPTH,
        );
    }

    #[test]
    fn a_long_cons_list_projects_on_a_small_stack() {
        projects_on_a_small_stack(
            || (0..PROJECTION_DEPTH).fold(nat(0), |tail, i| PlanData::App(Box::new(ctor(1, [nat(i)])), Box::new(tail))),
            "App(App(Nat(\"1\"), Nat(",
            2 * PROJECTION_DEPTH,
        );
    }

    #[test]
    fn debug_keeps_the_derived_form() {
        assert_eq!(format!("{:?}", ctor(22, [nat(1), nat(10)])),
            r#"App(App(Nat("16"), Nat("1")), Nat("a"))"#);
        let bad = serde_json::json!(["a", ["n", "1"], ["x", "2"]]);
        assert_eq!(plan_data_from_dump_value(&bad).unwrap_err(),
            DatumError("unknown dump_value node tag \"x\"".into()));
    }

    #[test]
    fn malformed_naturals_have_no_canonical_preimage_or_hash() {
        for hex in ["", "00", "A", "1z", "1\0"] {
            let value = ctor(22, [nat(3), PlanData::Nat(hex.into())]);
            assert_eq!(canonical_value_bytes(&value).unwrap_err(),
                DatumError("not a canonical PLAN value".into()));
            assert_eq!(plan_data_hash(&value).unwrap_err(),
                DatumError("not a canonical PLAN value".into()));
        }
    }
}
```

The boundary is deliberately smaller than a runtime: it names data already
observed. Authority decides which programs run, and evaluation decides what
they answer; neither can change the bytes a recorded answer names.

## Gallowglass's own data, read and written without evaluation

Gallowglass's core library declares a few data types every host meets when
it hands a cog an argument or reads its answer: `Text`, the `nil | cons`
list, `Core.Nf`'s `NfDatum` and `Core.Json`'s `Json`. A host builds them and
reads them without evaluating anything, so their codecs live beside
`PlanData` rather than in any one host. They moved here from Servitor's
crate unchanged (intent `1303314f`): the same arms, bounds and refusal text,
and the bytes the goldens at the end of this section pin. Since then
`Core.Json` has had its rules for text, integral floats and depth settled
(intent `99c25436`, under "`Core.Json` as JSON"); no byte it writes moved.
A host names them through its own adapters, which may keep its own error
variant.

Nothing here encodes a host's vocabulary. A host's own constructors, such as
an oracle's response kinds or a method's records, stay in that host and are
built out of these.

### Constructors and lists

Reading any constructed value starts the same way: peel the applications off
a left-associated spine, and the head is the tag. It is the one shape-level
operation the decoders below share, and it is why they can be written as a
match on `(tag, arity)`. Both list shapes in the core vocabulary (`NfItems`
and `NfFields`) are this one: the empty arm is tag 0 with no arguments, the
cons arm is tag 1 with the head and the tail.

<a name="chunk-datum-constructors"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-constructors`</sub>

```rust {#datum-constructors}
/// A constructed value split into its tag and its arguments, in written order.
pub fn ctor_parts(data: &PlanData) -> Result<(u128, Vec<&PlanData>)> {
    let mut args = Vec::new();
    let mut head = data;
    while let PlanData::App(function, argument) = head {
        args.push(argument.as_ref());
        head = function.as_ref();
    }
    args.reverse();
    Ok((nat_value(head)?, args))
}

/// The elements of a `nil | cons` list, in order: tag 0 with no arguments
/// ends it, tag 1 holds the head and the tail.
pub fn list_items(data: &PlanData) -> Result<Vec<&PlanData>> {
    let mut items = Vec::new();
    let mut cell = data;
    loop {
        match ctor_parts(cell)? {
            (0, args) if args.is_empty() => return Ok(items),
            (1, args) if args.len() == 2 => {
                items.push(args[0]);
                cell = args[1];
            }
            (tag, args) => {
                return Err(DatumError(format!(
                    "NF list cell has tag {tag} of arity {}", args.len()
                )))
            }
        }
    }
}

/// `items` as a `nil | cons` list.
pub fn list(items: impl IntoIterator<Item = PlanData>) -> PlanData {
    let mut tail = ctor(0, []);
    let mut items = items.into_iter().collect::<Vec<_>>();
    while let Some(item) = items.pop() {
        tail = ctor(1, [item, tail]);
    }
    tail
}
```

### `Text`

Gallowglass emits a `Text` literal as `A(byte_length, content)`: a raw
application of two Nats, the content packed little-endian. A bare string Nat
(`value::str_nat`) is a different value with no length beside it. The length
is what makes decoding total: a content Nat has no way to carry its own
trailing zero bytes, so the pair says how many bytes to expect and the hex is
padded back out to that width.

<a name="chunk-datum-text"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-text`</sub>

```rust {#datum-text}
/// Gallowglass `Text` as the compiler emits it: `A(byte_length, content)`,
/// content packed little-endian. Not a bare string Nat.
pub fn text(value: &str) -> PlanData {
    let hex: String = value.as_bytes().iter().rev().map(|b| format!("{b:02x}")).collect();
    PlanData::App(
        Box::new(nat(value.len() as u128)),
        Box::new(if hex.is_empty() { nat(0) } else { nat_from_hex(&hex) }),
    )
}

/// The inverse. The declared length is authoritative: the content is padded
/// back out to it, so a string whose last byte is zero survives the round trip.
pub fn text_value(data: &PlanData) -> Result<String> {
    let PlanData::App(length, content) = data else {
        return Err(DatumError(
            "expected a Gallowglass Text — an App of two Nats".to_string(),
        ));
    };
    let length = usize::try_from(nat_value(length)?)
        .map_err(|err| DatumError(format!("Text length is not a usize: {err}")))?;
    if length > crate::codec::MAX_TEXT_BYTES {
        return Err(DatumError(format!(
            "Text byte length exceeded (limit={})", crate::codec::MAX_TEXT_BYTES)));
    }
    let PlanData::Nat(hex) = content.as_ref() else {
        return Err(DatumError("Text content is not a Nat".to_string()));
    };
    let trimmed = hex.trim_start_matches('0');
    if trimmed.len() > length * 2 {
        return Err(DatumError(format!(
            "Text content {hex:?} is wider than its declared length {length}"
        )));
    }
    // Padded by hand: a format width is a u16, and a parameter face can be
    // longer than 32,767 bytes.
    let padded = "0".repeat(length * 2 - trimmed.len()) + trimmed;
    let mut bytes = (0..length)
        .map(|index| u8::from_str_radix(&padded[index * 2..index * 2 + 2], 16))
        .collect::<std::result::Result<Vec<u8>, _>>()
        .map_err(|err| DatumError(format!("Text content is not hex: {err}")))?;
    bytes.reverse();
    String::from_utf8(bytes)
        .map_err(|err| DatumError(format!("Text is not UTF-8: {err}")))
}
```

### `Core.Nf`'s `NfDatum` as JSON

`NfDatum` is the core library's self-describing value layer: null, `Text`,
natural, list, object of `Text`-keyed pairs, boolean, negative magnitude and
`NfNumber`, a number with a fraction or an exponent held as its source text.
One total function reads it as JSON, so a host that wants a new record shape
deserializes that JSON into its own type and adds nothing here. Integers keep
their tags both ways; a fractional number crosses as the JSON number its text
writes, never coerced to an integer.

Both directions are bounded before they allocate: the JSON side by the
codec's value budget and text width, the datum side by declared `Text`
lengths (packed content width alone cannot bound them), node count and depth.

<a name="chunk-datum-nf"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-nf`</sub>

```rust {#datum-nf}
/// Validate semantic Text sizes before expanding zero padding or allocating
/// JSON strings. Packed content width alone cannot bound declared lengths.
fn check_nf_datum_budget(data: &PlanData) -> Result<()> {
    let mut pending = vec![(data, 0usize)];
    let (mut nodes, mut bytes) = (0usize, 0usize);
    let charge = |text: &PlanData, bytes: &mut usize| -> Result<()> {
        let PlanData::App(length, _) = text else {
            return Err(DatumError("Text is not a pair".into()));
        };
        let length = usize::try_from(nat_value(length)?)
            .map_err(|_| DatumError("Text length does not fit usize".into()))?;
        if length > crate::codec::MAX_TEXT_BYTES {
            return Err(DatumError("Text byte length exceeded".into()));
        }
        *bytes = bytes.checked_add(length)
            .filter(|total| *total <= crate::codec::MAX_VALUE_STRING_BYTES)
            .ok_or_else(|| DatumError("NfDatum total text bytes exceeded".into()))?;
        Ok(())
    };
    while let Some((value, depth)) = pending.pop() {
        nodes += 1;
        if nodes > crate::codec::MAX_VALUE_NODES
            || depth > crate::codec::MAX_CODEC_DEPTH {
            return Err(DatumError("NfDatum structure budget exceeded".into()));
        }
        let (tag, fields) = ctor_parts(value)?;
        match (tag, fields.as_slice()) {
            (1, [text]) | (7, [text]) => charge(text, &mut bytes)?,
            (3, [list]) | (4, [list]) => {
                let items = list_items(list)?;
                if items.len() > crate::codec::MAX_VALUE_NODES.saturating_sub(nodes + pending.len()) {
                    return Err(DatumError("NfDatum structure budget exceeded".into()));
                }
                for item in items {
                    if tag == 4 {
                        let (pair_tag, pair) = ctor_parts(item)?;
                        if pair_tag != 0 || pair.len() != 2 {
                            return Err(DatumError("NfObject field is not a pair".into()));
                        }
                        charge(pair[0], &mut bytes)?;
                        pending.push((pair[1], depth + 1));
                    } else {
                        pending.push((item, depth + 1));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A constructed `NfDatum` as JSON, with checked integer ranges.
pub fn nf_datum_to_json(data: &PlanData) -> Result<Value> {
    check_nf_datum_budget(data)?;
    nf_datum_to_json_inner(data)
}

fn nf_datum_to_json_inner(data: &PlanData) -> Result<Value> {
    let (tag, args) = ctor_parts(data)?;
    match (tag, args.len()) {
        (0, 0) => Ok(Value::Null),
        (1, 1) => Ok(Value::String(text_value(args[0])?)),
        (2, 1) => Ok(Value::from(u64::try_from(nat_value(args[0])?).map_err(|err| {
            DatumError(format!("NfNat does not fit a JSON number: {err}"))
        })?)),
        (3, 1) => Ok(Value::Array(
            list_items(args[0])?.into_iter().map(nf_datum_to_json_inner).collect::<Result<_>>()?,
        )),
        (4, 1) => {
            let mut object = Map::new();
            for field in list_items(args[0])? {
                let (pair_tag, pair) = ctor_parts(field)?;
                if pair_tag != 0 || pair.len() != 2 {
                    return Err(DatumError(format!(
                        "NfObject field has tag {pair_tag} of arity {}", pair.len()
                    )));
                }
                object.insert(text_value(pair[0])?, nf_datum_to_json_inner(pair[1])?);
            }
            Ok(Value::Object(object))
        }
        (5, 1) => Ok(Value::Bool(nat_value(args[0])? != 0)),
        (6, 1) => {
            let magnitude = nat_value(args[0])?;
            if magnitude == 0 || magnitude > (1_u128 << 63) {
                return Err(DatumError(format!(
                    "NfNegative magnitude {magnitude} is outside 1..=2^63"
                )));
            }
            let signed = i64::try_from(-(magnitude as i128)).map_err(|err| {
                DatumError(format!("NfNegative does not fit a JSON number: {err}"))
            })?;
            Ok(Value::from(signed))
        }
        // `NfNumber`: a number with a fraction or an exponent, as Core.Read
        // kept its source text; it leaves as the JSON number that text writes.
        (7, 1) => text_value(args[0])?.parse::<serde_json::Number>().map(Value::Number)
            .map_err(|err| DatumError(format!("NfNumber is not a JSON number: {err}"))),
        (tag, arity) => Err(DatumError(format!(
            "NfDatum has tag {tag} of arity {arity}"
        ))),
    }
}

/// JSON as an `NfDatum`. Integers retain their tags; other numbers use
/// the existing NfNumber text arm without integer coercion.
pub fn nf_datum_from_json(value: &Value) -> Result<PlanData> {
    crate::codec::check_value_budget(value)
        .map_err(|error| DatumError(error.to_string()))?;
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            Value::String(text) if text.len() > crate::codec::MAX_TEXT_BYTES =>
                return Err(DatumError("Text byte length exceeded".into())),
            Value::Array(items) => pending.extend(items),
            Value::Object(fields) => {
                if fields.keys().any(|key| key.len() > crate::codec::MAX_TEXT_BYTES) {
                    return Err(DatumError("Text key byte length exceeded".into()));
                }
                pending.extend(fields.values());
            }
            _ => {}
        }
    }
    let encoded = nf_datum_from_json_inner(value)?;
    check_nf_datum_budget(&encoded)?;
    Ok(encoded)
}

fn nf_datum_from_json_inner(value: &Value) -> Result<PlanData> {
    Ok(match value {
        Value::Null => ctor(0, []),
        Value::String(value) => ctor(1, [text(value)]),
        Value::Number(number) => {
            if let Some(unsigned) = number.as_u64() {
                ctor(2, [nat(u128::from(unsigned))])
            } else if let Some(signed) = number.as_i64() {
                ctor(6, [nat(u128::from(signed.unsigned_abs()))])
            } else {
                ctor(7, [text(&number.to_string())])
            }
        },
        Value::Bool(flag) => ctor(5, [nat(u128::from(*flag))]),
        Value::Array(items) => ctor(3, [list(
            items.iter().map(nf_datum_from_json_inner).collect::<Result<Vec<_>>>()?,
        )]),
        Value::Object(fields) => ctor(4, [list(
            fields
                .iter()
                .map(|(name, value)| Ok(ctor(0, [text(name), nf_datum_from_json_inner(value)?])))
                .collect::<Result<Vec<_>>>()?,
        )]),
    })
}
```

### `Core.Json` as JSON

`Core.Json` is the older JSON-shaped vocabulary: tags 0 to 8 for null,
boolean, natural, string, array, object and the sequence and pair cells
between them, with strings as bare little-endian Nats, plus two append-only
arms, `JSigned` (9) for a negative integer's magnitude and `JFloat` (10) for
any other number as its JSON text, so no number reads as a string.

The cell-data codec (`x0k:implementation/plan-vm/cell-data`) speaks the same
constructors over resident values, and both stay. They write the same bytes
for every value both admit (the test below compares them over cell-data's
own fixtures). Where they part, each rule follows either from what the
encoding can carry or from what the codec is for.

**Text.** A `Core.Json` string is a bare Nat: its UTF-8 bytes read
little-endian, with no length beside it (unlike `Text`, above). A Nat has no
leading zero digits, so the encoding carries exactly the byte strings whose
last byte is not zero, and every Nat reads back as exactly one of them. The
empty string is the zero Nat. A NUL at the start of a string or inside it is
ordinary content. A NUL at its end is the encoding's real limit: `"tail\0"`
and `"tail"` are one Nat, and `"\0"` and `""` are one Nat. So both codecs'
strict writers refuse a string or object key that ends in NUL, by name,
rather than write the shorter one. No decoder can meet such a string, since
any loss has already happened in whatever built the Nat. The decoder's
part is to read every Nat as its one string, and until intent `99c25436`
this one did not: it read the zero Nat as one zero byte
(`BigUint::to_bytes_le` of zero is `[0]`), so `""` came back as `"\0"`, and
its encoder dropped a trailing NUL without a word. Both were bugs, not
limits. Zero now reads as the empty string, as cell-data always read it.
cell-data's host door (`plan_input`, over the total `json_to_plan`) dropped a
trailing NUL without a word too; under intent `906c3d7c` it refuses one by
name, as its chapter tells.

**Numbers.** A natural is `JNum`, a negative integer `JSigned`, and any
other number `JFloat` over the JSON text `serde_json` writes for it. That
text keeps an integral float's fraction (`1.0`), so the encoder never writes
a `JFloat` whose token is an integer. A decoder that read such a token as an
integer would hand back a value that writes as `JNum`, a different datum
(Gallowglass code compares `JFloat` tokens as text), so both decoders refuse
it by name. Any other JSON number with a fraction or an exponent reads as
that number.

**Depth.** The encoding itself has no depth limit. Each codec bounds depth
only because it spends a native frame per level. cell-data's
`MAX_DATA_DEPTH` (64) is a fold's guard. This codec takes the codec-wide
`MAX_CODEC_DEPTH` (1024), the bound `NfDatum` keeps beside it, and refuses
deeper nesting by name in both directions. It used to have no bound at all,
so a deep enough value overflowed the stack instead of being refused.

None of this moves a byte. Every value the codec still admits is written as
before, and the one it now refuses, a string ending in NUL, was written as the
string without it (the goldens below pin both).

<a name="chunk-datum-core-json"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-core-json`</sub>

```rust {#datum-core-json}
/// A bare-Nat string's text: zero is the empty string, and every other Nat
/// is bytes whose last one is not zero.
fn core_json_text(value: &PlanData) -> Result<String> {
    let PlanData::Nat(hex) = value else {
        return Err(DatumError("JSON text payload is not a Nat".to_string()));
    };
    let number = num_bigint::BigUint::parse_bytes(hex.as_bytes(), 16).ok_or_else(|| {
        DatumError(format!("JSON text Nat is not hexadecimal: {hex:?}"))
    })?;
    // `to_bytes_le` spells zero as `[0]`, one byte too many.
    let bytes = if number.bits() == 0 { Vec::new() } else { number.to_bytes_le() };
    String::from_utf8(bytes).map_err(|error| {
        DatumError(format!("JSON text Nat is not UTF-8: {error}"))
    })
}

/// `value` as a bare Nat, refused by name when it ends in a NUL byte: the Nat
/// would be the one for the string without it.
fn text_core_json(value: &str, what: &str) -> Result<PlanData> {
    if value.as_bytes().last() == Some(&0) {
        return Err(DatumError(format!(
            "Core.Json {what} {value:?} ends in a NUL byte, which a bare Nat cannot carry"
        )));
    }
    let number = num_bigint::BigUint::from_bytes_le(value.as_bytes());
    Ok(nat_from_hex(&number.to_str_radix(16)))
}

/// Refuses nesting past `MAX_CODEC_DEPTH`, the bound that keeps both
/// directions' native recursion off the end of the stack.
fn core_json_within_depth(depth: usize) -> Result<()> {
    if depth > crate::codec::MAX_CODEC_DEPTH {
        return Err(DatumError(format!(
            "Core.Json nesting exceeds MAX_CODEC_DEPTH ({})",
            crate::codec::MAX_CODEC_DEPTH
        )));
    }
    Ok(())
}

fn core_json_sequence(value: &PlanData, depth: usize) -> Result<Vec<Value>> {
    let mut values = Vec::new();
    let mut cursor = value;
    loop {
        let (tag, args) = ctor_parts(cursor)?;
        match (tag, args.as_slice()) {
            (6, []) => return Ok(values),
            (7, [head, tail]) => {
                values.push(core_json_read(head, depth)?);
                cursor = tail;
            }
            _ => {
                return Err(DatumError(
                    "JSON sequence is not JSeqNil/JSeqCons".to_string(),
                ));
            }
        }
    }
}

/// A constructed `Core.Json` value as JSON. Refuses a `JFloat` whose token
/// is an integer and nesting past `MAX_CODEC_DEPTH`.
pub fn core_json_to_json(value: &PlanData) -> Result<Value> {
    core_json_read(value, 0)
}

fn core_json_read(value: &PlanData, depth: usize) -> Result<Value> {
    core_json_within_depth(depth)?;
    let (tag, args) = ctor_parts(value)?;
    match (tag, args.as_slice()) {
        (0, []) => Ok(Value::Null),
        (1, [flag]) => Ok(Value::Bool(nat_value(flag)? != 0)),
        (2, [number]) => {
            let PlanData::Nat(hex) = number else {
                return Err(DatumError("JNum payload is not a Nat".to_string()));
            };
            let number = num_bigint::BigUint::parse_bytes(hex.as_bytes(), 16).ok_or_else(|| {
                DatumError(format!("JNum payload is not hexadecimal: {hex:?}"))
            })?;
            let bytes = number.to_bytes_le();
            if bytes.len() > 8 {
                return Err(DatumError(
                    "JNum payload exceeds serde_json's u64 range".to_string(),
                ));
            }
            let mut padded = [0u8; 8];
            padded[..bytes.len()].copy_from_slice(&bytes);
            Ok(Value::Number(serde_json::Number::from(u64::from_le_bytes(padded))))
        }
        (3, [text]) => Ok(Value::String(core_json_text(text)?)),
        (9, [magnitude]) => {
            let magnitude = nat_value(magnitude)?;
            if magnitude == 0 || magnitude > 1 << 63 {
                return Err(DatumError(format!(
                    "JSigned magnitude {magnitude} is outside 1..=2^63"
                )));
            }
            Ok(Value::from((-(magnitude as i128)) as i64))
        }
        (10, [text]) => {
            let token = core_json_text(text)?;
            let number = token.parse::<serde_json::Number>().map_err(|error| {
                DatumError(format!("JFloat is not a JSON number: {error}"))
            })?;
            if !number.is_f64() {
                return Err(DatumError(format!(
                    "JFloat token {token:?} is an integer, which Core.Json writes as JNum or JSigned"
                )));
            }
            Ok(Value::Number(number))
        }
        (4, [items]) => Ok(Value::Array(core_json_sequence(items, depth + 1)?)),
        (5, [items]) => {
            let mut object = Map::new();
            let mut cursor = *items;
            loop {
                let (seq_tag, seq_args) = ctor_parts(cursor)?;
                match (seq_tag, seq_args.as_slice()) {
                    (6, []) => return Ok(Value::Object(object)),
                    (7, [pair, tail]) => {
                        let (pair_tag, pair_args) = ctor_parts(pair)?;
                        let [key, field_value] = pair_args.as_slice() else {
                            return Err(DatumError(
                                "JPair does not have two fields".to_string(),
                            ));
                        };
                        if pair_tag != 8 {
                            return Err(DatumError(
                                "JSON object item is not JPair".to_string(),
                            ));
                        }
                        object.insert(core_json_text(key)?, core_json_read(field_value, depth + 1)?);
                        cursor = tail;
                    }
                    _ => {
                        return Err(DatumError(
                            "JSON object spine is not JSeqNil/JSeqCons".to_string(),
                        ));
                    }
                }
            }
        }
        _ => Err(DatumError(format!(
            "value is not a generated Json constructor (tag {tag}, arity {})",
            args.len()
        ))),
    }
}

/// JSON as a `Core.Json` value. Refuses a string or key ending in a NUL byte
/// and nesting past `MAX_CODEC_DEPTH`.
pub fn core_json_from_json(value: &Value) -> Result<PlanData> {
    core_json_write(value, 0)
}

fn core_json_write(value: &Value, depth: usize) -> Result<PlanData> {
    core_json_within_depth(depth)?;
    match value {
        Value::Null => Ok(ctor(0, [])),
        Value::Bool(flag) => Ok(ctor(1, [nat(u128::from(*flag))])),
        // A natural is JNum; Core.Json's append-only arms carry the rest:
        // JSigned (tag 9) a negative integer's magnitude, JFloat (tag 10) any
        // other number as its JSON text, so no number reads as a string.
        Value::Number(number) => Ok(match (number.as_u64(), number.as_i64()) {
            (Some(natural), _) => ctor(2, [nat(u128::from(natural))]),
            (None, Some(negative)) => ctor(9, [nat(u128::from(negative.unsigned_abs()))]),
            (None, None) => ctor(10, [text_core_json(&number.to_string(), "JFloat token")?]),
        }),
        Value::String(text) => Ok(ctor(3, [text_core_json(text, "string")?])),
        Value::Array(values) => {
            let mut items = ctor(6, []);
            for value in values.iter().rev() {
                items = ctor(7, [core_json_write(value, depth + 1)?, items]);
            }
            Ok(ctor(4, [items]))
        }
        Value::Object(values) => {
            let mut items = ctor(6, []);
            for (key, value) in values.iter().rev() {
                let pair = ctor(8, [text_core_json(key, "object key")?, core_json_write(value, depth + 1)?]);
                items = ctor(7, [pair, items]);
            }
            Ok(ctor(5, [items]))
        }
    }
}
```

### A content reference carried as a Nat

A host that keeps bytes by SHA-256 name hands a cog the name as a Nat, and
a Nat drops its leading zeros. Reading it back restores them: at most 64 hex
digits, padded to 64.

<a name="chunk-datum-nat-ref"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-nat-ref`</sub>

```rust {#datum-nat-ref}
/// The 64-hex-digit content reference a Nat carries, its leading zeros
/// restored.
pub fn nat_ref(value: &PlanData) -> Result<String> {
    match value {
        PlanData::Nat(hex) => {
            if hex.len() > 64 {
                return Err(DatumError(format!(
                    "Nat ref has {} hex digits, expected <= 64",
                    hex.len()
                )));
            }
            if u128::from_str_radix(
                if hex.len() > 32 {
                    &hex[hex.len() - 32..]
                } else {
                    hex
                },
                16,
            )
            .is_err()
            {
                return Err(DatumError(format!("bad Nat ref hex {hex:?}")));
            }
            Ok(format!("{hex:0>64}"))
        }
        PlanData::App(_, _) => Err(DatumError(
            "expected Nat datum carrying a blob ref".to_string(),
        )),
    }
}
```

### What pins their bytes

The goldens were written by Servitor's own copies of these codecs before they
moved, over one fixture that reaches every arm: a trailing zero byte, the
largest natural and the smallest negative, a fraction, negative zero, an
exponent, an empty list and a non-ASCII key. The digests are each encoding's
canonical SHA-256 name, so a changed byte anywhere fails them. `Core.Json`
now refuses the fixture's trailing zero byte. Servitor had written that
string as the Nat for the string without it, so the same digest over the
fixture with the byte removed shows the encoder still writes Servitor's
bytes, and that fixture now round-trips whole, its empty string included.
Servitor's `nfcog_*` tests separately check the `NfDatum` encoding against
what the compiler emits for the same values.

Two tests came with the `Core.Json` codec from Servitor's drive tests: numbers
keep their tags, and a supported value round-trips. The next two are why
`Core.Json` has two codecs: over cell-data's own fixtures they write identical
canonical bytes, and a table pins where the two admit or read differently,
through each encoder and each decoder alone: the empty string, a trailing,
lone or interior NUL in a string or a key, an integral float, and nesting at
each bound. The last test holds this codec to its rules: each refusal names
its reason, and every string Nat it reads writes back as the same Nat.

<a name="chunk-datum-gallowglass-tests"></a><sub>[`src/datum.rs`](../../crates/x0k-plan/src/datum.rs) · `#datum-gallowglass-tests`</sub>

```rust {#datum-gallowglass-tests}
#[cfg(test)]
mod gallowglass_data_tests {
    use super::*;
    use serde_json::json;

    /// Keys in sorted order, so the fixture spells one map whatever order a
    /// `serde_json` build keeps.
    const FIXTURE: &str = r#"{"bool":true,"frac":-0.0,"list":[1,"",-7,0.5,[]],"nat":18446744073709551615,"neg":-9223372036854775808,"nested":{"a":[{}],"é":"héllo"},"no":false,"null":null,"num":1.25e-50,"small_neg":-7,"text":"tail\u0000"}"#;

    #[test]
    fn moved_codecs_write_the_bytes_servitor_wrote() {
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let nf = nf_datum_from_json(&fixture).unwrap();
        assert_eq!(plan_data_hash(&nf).unwrap(), "cc811635f2fa9de4e61c80b048906fc6b280509f093f4353b31cc88f42a35463");
        assert_eq!(nf_datum_to_json(&nf).unwrap(), fixture);

        // Servitor wrote `"tail\0"` as the Nat for `"tail"`. Core.Json now
        // refuses the zero byte by name, and without it writes that Nat still.
        assert!(core_json_from_json(&fixture).unwrap_err().0.contains("ends in a NUL byte"));
        let mut carried = fixture.clone();
        carried["text"] = json!("tail");
        let core = core_json_from_json(&carried).unwrap();
        assert_eq!(plan_data_hash(&core).unwrap(), "738a7787a3ee4c5dbb863fc6b7ea0014f7e4aad9ae193f2d6eeb113f248da1e7");
        assert_eq!(core_json_to_json(&core).unwrap(), carried);

        for (value, bytes) in [
            ("", r#"["a",["n","0"],["n","0"]]"#),
            ("tail\u{0}", r#"["a",["n","5"],["n","6c696174"]]"#),
            ("h\u{e9}llo", r#"["a",["n","6"],["n","6f6c6ca9c368"]]"#),
        ] {
            assert_eq!(canonical_value_bytes(&text(value)).unwrap(), bytes.as_bytes());
            assert_eq!(text_value(&text(value)).unwrap(), value);
        }
        assert_eq!(nat_ref(&nat_from_hex("00ab")).unwrap(), "00000000000000000000000000000000000000000000000000000000000000ab");
    }

    /// A journal row's numbers reach a program as numbers: a natural as JNum,
    /// a negative integer as JSigned, any other number as JFloat over its JSON
    /// text, never as a string; each comes back as the number it was.
    #[test]
    fn a_rows_numbers_cross_tagged_and_come_back() {
        for (value, tag) in [(json!(7), 2u128), (json!(-3), 9), (json!(0.25), 10),
            (json!(-1.5e-3), 10), (json!("0.25"), 3)]
        {
            let plan = core_json_from_json(&value).unwrap();
            assert_eq!(ctor_parts(&plan).unwrap().0, tag, "{value}");
            assert_eq!(core_json_to_json(&plan).unwrap(), value, "{value}");
        }
    }

    #[test]
    fn generated_json_adt_round_trips_supported_json() {
        let value = json!({"flag": true, "items": [null, 7, "text"]});
        let plan = core_json_from_json(&value).unwrap();
        assert_eq!(core_json_to_json(&plan).unwrap(), value);
    }

    #[test]
    fn core_json_writes_what_cell_data_writes_where_both_admit() {
        let fixtures = [
            json!({ "entity": "job-glinecki", "note": ["deck rail", 42, true, null], "nested": { "depth": 2 } }),
            serde_json::from_str::<Value>(
                r#"[-9223372036854775808,-7,0,18446744073709551615,1.0,-0.0,1.25e-50,"-7","1.0",{"nested":[true,null,""]}]"#,
            ).unwrap(),
            json!({ "rows": (0..30).map(|n| json!({ "id": format!("row-{n:04}") })).collect::<Vec<_>>() }),
        ];
        for fixture in fixtures {
            let ours = canonical_value_bytes(&core_json_from_json(&fixture).unwrap()).unwrap();
            let resident = crate::data::json_to_plan_strict(&fixture, 0).unwrap();
            assert_eq!(ours, crate::codec::canonical_data_bytes(&resident).unwrap());
        }
    }

    /// A string as a bare little-endian Nat, the spelling both codecs share.
    fn bare(text: &str) -> PlanData {
        nat_from_hex(&num_bigint::BigUint::from_bytes_le(text.as_bytes()).to_str_radix(16))
    }

    /// `levels` one-item arrays around a leaf, as JSON and as `Core.Json`
    /// built by hand, so a value past either codec's bound can still be
    /// offered to its decoder.
    fn nested_json(levels: usize) -> Value {
        (0..levels).fold(json!("leaf"), |inner, _| json!([inner]))
    }
    fn nested_core(levels: usize) -> PlanData {
        (0..levels).fold(ctor(3, [bare("leaf")]), |inner, _| ctor(4, [ctor(7, [inner, ctor(6, [])])]))
    }

    /// A value carried out and back: `None` is a refusal on either leg.
    fn through_core(value: &Value) -> Option<Value> {
        core_json_from_json(value).and_then(|plan| core_json_to_json(&plan)).ok()
    }
    fn through_strict(value: &Value) -> Option<Value> {
        crate::data::plan_to_json(&crate::data::json_to_plan_strict(value, 0).ok()?, 0).ok()
    }
    fn through_host_door(value: &Value) -> Option<Value> {
        crate::data::plan_to_json(&crate::data::plan_input(value, "a pinned case").ok()?, 0).ok()
    }
    /// Each decoder alone, over one `Core.Json` value.
    fn read_core(plan: &PlanData) -> Option<Value> {
        core_json_to_json(plan).ok()
    }
    fn read_cell(plan: &PlanData) -> Option<Value> {
        crate::data::plan_to_json(&plan_data_to_value(plan).ok()?, 0).ok()
    }

    /// Where the two codecs part: text at the edges of a bare Nat, floats
    /// whose value is integral, and nesting. Each row is the value, then what
    /// comes back through `Core.Json`, cell-data's strict door and its host
    /// door (`plan_input`).
    #[test]
    fn the_two_codecs_on_text_floats_and_depth() {
        let key = |name: &str| Value::Object([(name.to_string(), Value::Null)].into_iter().collect());
        let same = |value: &Value| Some(value.clone());
        let (fold_depth, codec_depth) = (crate::data::MAX_DATA_DEPTH, crate::codec::MAX_CODEC_DEPTH);
        let cases = [
            (json!(""), Some(json!("")), Some(json!("")), Some(json!(""))),
            (json!("tail\u{0}"), None, None, None),
            (json!("\u{0}"), None, None, None),
            (json!("a\u{0}b"), same(&json!("a\u{0}b")), same(&json!("a\u{0}b")), same(&json!("a\u{0}b"))),
            (json!("\u{0}a"), same(&json!("\u{0}a")), same(&json!("\u{0}a")), same(&json!("\u{0}a"))),
            (key(""), Some(key("")), Some(key("")), Some(key(""))),
            (key("k\u{0}"), None, None, None),
            (json!(1.0), Some(json!(1.0)), Some(json!(1.0)), Some(json!(1.0))),
            (nested_json(fold_depth - 1), same(&nested_json(fold_depth - 1)),
                same(&nested_json(fold_depth - 1)), same(&nested_json(fold_depth - 1))),
            (nested_json(fold_depth), same(&nested_json(fold_depth)), None, None),
            (nested_json(codec_depth), same(&nested_json(codec_depth)), None, None),
            (nested_json(codec_depth + 1), None, None, None),
        ];
        for (value, core, strict, host) in cases {
            assert_eq!(through_core(&value), core, "Core.Json: {value}");
            assert_eq!(through_strict(&value), strict, "strict door: {value}");
            assert_eq!(through_host_door(&value), host, "host door: {value}");
        }

        // The decoders alone: (value, Core.Json reads, cell-data reads).
        let reads = [
            (ctor(3, [nat(0)]), Some(json!("")), Some(json!(""))),
            (ctor(10, [bare("1")]), None, None),
            (ctor(10, [bare("-3")]), None, None),
            (ctor(10, [bare("1.0")]), Some(json!(1.0)), Some(json!(1.0))),
            (nested_core(codec_depth), Some(nested_json(codec_depth)), None),
            (nested_core(codec_depth + 1), None, None),
        ];
        for (plan, core, cell) in reads {
            assert_eq!(read_core(&plan), core, "Core.Json reads {plan:?}");
            assert_eq!(read_cell(&plan), cell, "cell-data reads {plan:?}");
        }
    }

    /// Core.Json's rules: what the encoding cannot carry is refused by name,
    /// both ways, and the text arm is a bijection: every string Nat the
    /// decoder reads, the encoder writes back as that same Nat.
    #[test]
    fn core_json_refuses_by_name_and_reads_every_text_nat_back() {
        let key = |name: &str| Value::Object([(name.to_string(), Value::Null)].into_iter().collect());
        let codec_depth = crate::codec::MAX_CODEC_DEPTH;
        for (refused, reason) in [
            (core_json_from_json(&json!("tail\u{0}")).map(|_| ()), "string \"tail\\0\" ends in a NUL byte"),
            (core_json_from_json(&json!("\u{0}")).map(|_| ()), "ends in a NUL byte"),
            (core_json_from_json(&key("k\u{0}")).map(|_| ()), "object key \"k\\0\" ends in a NUL byte"),
            (core_json_from_json(&nested_json(codec_depth + 1)).map(|_| ()), "MAX_CODEC_DEPTH"),
            (core_json_to_json(&ctor(10, [bare("1")])).map(|_| ()), "JFloat token \"1\" is an integer"),
            (core_json_to_json(&ctor(10, [bare("-3")])).map(|_| ()), "is an integer"),
            (core_json_to_json(&nested_core(codec_depth + 1)).map(|_| ()), "MAX_CODEC_DEPTH"),
        ] {
            let error = refused.unwrap_err().0;
            assert!(error.contains(reason), "{error}");
        }

        for text in ["", "a", "\u{0}a", "a\u{0}b", "h\u{e9}llo", "tail"] {
            let plan = ctor(3, [bare(text)]);
            assert_eq!(core_json_to_json(&plan).unwrap(), json!(text));
            assert_eq!(core_json_from_json(&json!(text)).unwrap(), plan);
        }
        for value in [json!(1.0), json!(-0.0), json!(1e20), json!(0.5)] {
            let plan = core_json_from_json(&value).unwrap();
            assert_eq!(ctor_parts(&plan).unwrap().0, 10, "{value}");
            assert_eq!(core_json_to_json(&plan).unwrap(), value);
        }
    }
}
```
