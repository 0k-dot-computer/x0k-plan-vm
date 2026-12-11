
# Codecs and seeds: how values cross the evaluator's boundaries

```turtle folio:document
implementation:plan-vm\/codec a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The codecs at the evaluator's boundaries: the value dump, canonical bytes, and the seed format whose BLAKE3 hash is a pin's permanent name, with the refusals that keep every decode canonical." ;
    x0k:concerns "plan", "gallowglass", "codec", "seed-format", "journal", "content-addressing", "differential" ;
    x0k:cites architecture:protocol-core-as-value,
        implementation:gallowglass\/fold,
        implementation:plan-vm\/datum ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:8deafb84-7b06-4c72-a140-705422432e19,
        intent:6acf2228-48a2-48e6-a598-56219863ec30,
        intent:617bb61f-0b32-43ab-a85c-ad6535654a33 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/codec.rs" .
```

The Rust PLAN evaluator never runs alone. A program reaches it from the
vendored Python compiler; effect arguments and results leave it for
servitor's journal; a value's permanent name is the hash of its seed
serialization. Every one of those boundaries has a reference
implementation on the other side, and the substrate decision
(`gallowglass-substrate`) makes byte compatibility the tier's invariant —
so the correctness criterion for everything in this chapter is not
"reasonable encoding" but **byte identity with the Python reference as it
actually runs**, accidents included. The differential harness
(`src/bin/differ.rs`) holds that line: every vector and fuzz case asserts
these codecs' bytes against the genuine `dump_value`, `canonical_bytes`,
and `save_seed`.

Carry one example through: the fold chapter's `sum`
(`x0k:implementation/gallowglass/fold`). The compiled `sum` program — a
law graph with internal sharing — crosses **in** through a program
transport; it reduces against `[1, 2, 3]`; the resulting nat `6` crosses
**out** through the data codec as the nine ASCII bytes `["n","6"]`, which
is exactly the preimage a journal hash of that result commits to; and the
program itself is nameable forever by the BLAKE3 hash of its seed bytes.
In, out, and named — three boundaries, three codecs, one file each for
the first two (`src/codec.rs`) and the third (`src/seed.rs`).

Immutable data that a host already observed uses `x0k_plan::datum`
(`x0k:implementation/plan-vm/datum`) for Nat/App trees, data-only tables
and canonical SHA-256 identity. That module does no evaluation. This
chapter owns graph loading and forcing: dumping an evaluator handle first
reduces it to data. Both use the same existing Nat/App wire vocabulary.

## The codec file

Everything that crosses as JSON lives in one module. The contract, up
front: `load_*` functions build values and never evaluate, and never build
a pin whose interior is a redex (D-034, below); `dump_data`
and its byte form force first (a dump of an unreduced value is
meaningless); nothing here touches a hash — hashing is the journal's and
the seed's business, per the sealed-edge rule.

<a name="chunk-codec-module"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#codec-module` · assembles [hex-convention](#chunk-hex-convention) · [load-full](#chunk-load-full) · [dump-full](#chunk-dump-full) · [split-bundle](#chunk-split-bundle) · [load-table](#chunk-load-table) · [data-codec](#chunk-data-codec) · [canonical-bytes](#chunk-canonical-bytes) · [journal-hash](#chunk-journal-hash) · [decode-ctor](#chunk-decode-ctor) · [structural-hash](#chunk-structural-hash) · [structural-hash-walk](#chunk-structural-hash-walk) · [cache-format-epoch](#chunk-cache-format-epoch) · [full-dump-tests](#chunk-full-dump-tests)</sub>

```rust {#codec-module}
//! Value codecs shared with the Python oracle.
//!
//! Two codecs cross the differential harness's seams:
//!
//! * **Data dump** (`["n",hex]` / `["a",h,t]`) — the canonical codec of
//!   `host.substrate.dump_value`, the exact bytes the journal hashes. Only
//!   nats and constructor spines; laws/pins are rejected loudly.
//! * **Full dump** — a harness-only superset that also carries laws and
//!   pins so a *compiled program* can cross from the Python compiler into
//!   this evaluator. Tree form for hand-written vectors
//!   (`["p",v]` / `["l",arity_hex,name,body]`), or DAG form with explicit
//!   node ids (`["a!",id,f,x]`, `["p!",id,v]`, `["l!",id,...]`, `["r",id]`)
//!   so the compiler's shared-law object graph keeps its sharing.

use crate::eval::{bevaluate, decoded_pin, EvalError, PtrHash};
use crate::value::*;
use num_bigint::BigUint;
use serde_json::{json, Value as J};
use std::collections::HashMap;

<<hex-convention>>

<<load-full>>

<<dump-full>>

<<split-bundle>>

<<load-table>>

<<data-codec>>

<<canonical-bytes>>

<<journal-hash>>

<<decode-ctor>>

<<structural-hash>>

<<structural-hash-walk>>

<<cache-format-epoch>>

<<full-dump-tests>>
```

The shared boundary permits 1 MiB per packed natural or semantic Text,
16 MiB of aggregate string storage per value and one million JSON nodes.
Wire frames are limited to 32 MiB before parsing or writing. Text decoding
also charges declared lengths before zero padding, so a short packed natural
cannot request an arbitrarily large string. These are materialization limits;
they do not replace evaluation fuel, cancellation or process memory budgets.
The value representation and canonical bytes remain unchanged.

Naturals cross as hex strings, and the spelling matters: Python renders
them with `format(n, 'x')` — lowercase, no leading zeros, a bare `0` for
zero — and `BigUint::to_str_radix` happens to agree exactly. The inverse
accepts the empty string as zero because hand-written vectors do:

<a name="chunk-hex-convention"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#hex-convention`</sub>

```rust {#hex-convention}
fn err<T>(msg: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::InvalidInput {
        context: "value codec",
        detail: msg.into(),
    })
}

pub const MAX_CODEC_DEPTH: usize = 1024;
/// The full dump's own nesting bound (see "The full dump nests along pins").
pub const MAX_FULL_DUMP_DEPTH: usize = 4096;
const MAX_NAT_HEX_DIGITS: usize = MAX_TEXT_BYTES * 2;
const MAX_TABLE_ROWS: usize = 1_000_000;

/// Boundary limits are shared by evaluator clients and servers. They bound
/// transport and materialization, not all allocations made during evaluation.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub const MAX_WIRE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_VALUE_NODES: usize = 1_000_000;
pub const MAX_VALUE_STRING_BYTES: usize = 16 * 1024 * 1024;

fn resource(resource: &'static str, limit: usize) -> EvalError {
    EvalError::ResourceLimit { resource, limit: limit as u64 }
}

/// Check structure and aggregate string storage before allocating PLAN nodes.
/// The JSON has already been parsed; wire readers separately bound that input.
pub fn check_value_budget(value: &J) -> Result<(), EvalError> {
    check_budget_within(value, MAX_CODEC_DEPTH + 3)
}

/// `check_value_budget` with the nesting bound named: the full dump nests
/// to its own bound, `MAX_FULL_DUMP_DEPTH`, and is checked against that.
fn check_budget_within(value: &J, max_depth: usize) -> Result<(), EvalError> {
    let mut pending = vec![(value, 0usize)];
    let (mut nodes, mut strings) = (0usize, 0usize);
    while let Some((value, depth)) = pending.pop() {
        nodes += 1;
        if nodes > MAX_VALUE_NODES {
            return Err(resource("value JSON nodes", MAX_VALUE_NODES));
        }
        if depth > max_depth {
            return Err(resource("value JSON nesting depth", max_depth));
        }
        match value {
            J::String(text) => {
                strings = strings.checked_add(text.len())
                    .ok_or_else(|| resource("value string bytes", MAX_VALUE_STRING_BYTES))?;
                if strings > MAX_VALUE_STRING_BYTES {
                    return Err(resource("value string bytes", MAX_VALUE_STRING_BYTES));
                }
            }
            J::Array(items) => {
                if items.len() > MAX_VALUE_NODES.saturating_sub(nodes + pending.len()) {
                    return Err(resource("value JSON nodes", MAX_VALUE_NODES));
                }
                pending.extend(items.iter().map(|item| (item, depth + 1)));
            }
            J::Object(fields) => {
                if fields.len() > MAX_VALUE_NODES.saturating_sub(nodes + pending.len()) {
                    return Err(resource("value JSON nodes", MAX_VALUE_NODES));
                }
                for (key, item) in fields {
                    strings = strings.checked_add(key.len())
                        .ok_or_else(|| resource("value string bytes", MAX_VALUE_STRING_BYTES))?;
                    if strings > MAX_VALUE_STRING_BYTES {
                        return Err(resource("value string bytes", MAX_VALUE_STRING_BYTES));
                    }
                    pending.push((item, depth + 1));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Read one complete frame with a bounded allocation. An oversized frame
/// ends this connection: its unread suffix cannot become another request.
pub fn read_wire_line(reader: &mut impl std::io::BufRead) -> std::io::Result<Option<String>> {
    read_line_with_limit(reader, MAX_WIRE_BYTES)
}

fn read_line_with_limit(reader: &mut impl std::io::BufRead, limit: usize)
    -> std::io::Result<Option<String>>
{
    use std::io::{BufRead, Read};
    let mut bytes = Vec::new();
    (&mut *reader).take(limit as u64 + 2).read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() { return Ok(None); }
    if bytes.last() == Some(&b'\n') { bytes.pop(); }
    if bytes.len() > limit {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,
            format!("wire frame bytes exceeded (limit={limit})")));
    }
    String::from_utf8(bytes).map(Some)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

/// Serialize completely before writing: refusal never leaves a partial JSON
/// response on the connection.
pub fn encode_wire_value(value: &J) -> Result<Vec<u8>, EvalError> {
    encode_with_limit(value, MAX_WIRE_BYTES)
}

fn encode_with_limit(value: &J, limit: usize) -> Result<Vec<u8>, EvalError> {
    struct Output { bytes: Vec<u8>, limit: usize }
    impl std::io::Write for Output {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "wire frame bytes"));
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    let mut output = Output { bytes: Vec::new(), limit };
    serde_json::to_writer(&mut output, value)
        .map_err(|_| resource("wire frame bytes", limit))?;
    Ok(output.bytes)
}

fn hex_to_nat(hex: &str) -> Result<BigUint, EvalError> {
    if hex.len() > MAX_NAT_HEX_DIGITS {
        return Err(EvalError::ResourceLimit {
            resource: "nat hexadecimal width",
            limit: MAX_NAT_HEX_DIGITS as u64,
        });
    }
    let canonical = hex == "0"
        || (!hex.is_empty()
            && !hex.starts_with('0')
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    if !canonical {
        return err(format!("non-canonical nat hex {hex:?}"));
    }
    BigUint::parse_bytes(hex.as_bytes(), 16).ok_or_else(|| EvalError::InvalidInput {
        context: "value codec nat",
        detail: format!("bad hex {hex:?}"),
    })
}

/// Python's `format(n, 'x')`: lowercase, no leading zeros, `0` for zero.
pub fn nat_to_hex(n: &BigUint) -> String {
    n.to_str_radix(16)
}
```

`MAX_CODEC_DEPTH` bounds the recursion of every codec walk, so it is the
one number that decides which of our own values are representable at all.
It was 512 while the pinned cogs were written by the Python bootstrap from
an in-memory graph, whose deepest pin — `Servitor.Expression`'s
`build_then_express` — reached 491. Compiling the same source natively goes
source → Plan Assembler *text* → parse, and the reader spells a constructor
application one level deeper than the in-memory graph did, so the same cog
reaches **517**: the guard refused the value the native compiler was
supposed to produce. 1024 is twice the measured worst case, which keeps the
guard doing what it is for — a hostile dump cannot walk us off the stack —
while admitting our own output with the same headroom the old ceiling gave
the old lineage.

## Program transport, first form: the full dump

A compiled cog crosses into the corpus as JSON: its frozen record holds the
bundle the compiler produced. The records frozen on 2026-09-26 were compiled
by the Python bootstrap compiler behind a sidecar the harness has since
retired; `differ --freeze-bundles` now compiles a new one with the
self-hosted compiler, natively. Data alone won't do — a compiled program is mostly laws
and pins — and structure alone won't do either: the compiler's output is
a *graph*, with one shared law object referenced from many call sites.
Flatten that sharing into a tree and the seed serialization downstream
(which dedups by object identity) would see a different value.

So the full dump carries two node forms. Hand-written vectors use plain
tree nodes; a compiled bundle is dumped as DAG nodes that mint an id at a node's first
occurrence and refer back to it afterwards. `sum` crossing in is a
handful of `l!` nodes and many `r` references to them:

<a name="chunk-load-full"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#load-full` · assembles [full-dump-tree-arms](#chunk-full-dump-tree-arms) · [full-dump-dag-arms](#chunk-full-dump-dag-arms)</sub>

```rust {#load-full}
/// Load a full-dump JSON node (tree or DAG form) into a value.
///
/// Iterative: a dump nests as deep as the value's longest path, and a
/// compiled program's runs through every pin it calls (see "The full dump
/// nests along pins"), so the walk keeps its place on a heap stack and the
/// nesting is bounded by `MAX_FULL_DUMP_DEPTH`, not by this thread's stack.
pub fn load_full(node: &J) -> Result<V, EvalError> {
    check_budget_within(node, MAX_FULL_DUMP_DEPTH + 3)?;
    let mut defs: HashMap<u64, V> = HashMap::new();
    let mut work = vec![Load::Visit(node, 0)];
    let mut built: Vec<V> = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            Load::Visit(node, depth) => visit_full(node, depth, &defs, &mut work, &mut built)?,
            Load::Build(shape) => {
                let value = build_full(shape, &mut built, &mut defs)?;
                built.push(value);
            }
        }
    }
    built.pop().ok_or(EvalError::InternalInvariant("full-dump load produced no value"))
}

/// One step of the load: a node still to read, or a constructor whose
/// children are loaded and waiting on `built`.
enum Load<'j> {
    Visit(&'j J, usize),
    Build(Shape),
}

/// What a compound node builds once its children are loaded: the
/// constructor, and the id a DAG node registers under.
enum Shape {
    App(Option<u64>),
    Pin(Option<u64>),
    Law(BigUint, Option<u64>),
}

/// Read one node. A nat or a reference is a value at once; a compound
/// node schedules its build, then its children, first child on top, so the
/// first child's whole subtree loads before the second is read — the order
/// the recursive loader had, which is what lets an `r` name a node a
/// sibling defined.
fn visit_full<'j>(
    node: &'j J,
    depth: usize,
    defs: &HashMap<u64, V>,
    work: &mut Vec<Load<'j>>,
    built: &mut Vec<V>,
) -> Result<(), EvalError> {
    if depth > MAX_FULL_DUMP_DEPTH {
        return Err(EvalError::ResourceLimit {
            resource: "full-dump nesting depth",
            limit: MAX_FULL_DUMP_DEPTH as u64,
        });
    }
    let arr = match node.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return err(format!("bad full-dump node: {node}")),
    };
    let tag = arr.first().and_then(J::as_str).unwrap_or("");
    let get_id = |v: &J| -> Result<u64, EvalError> {
        v.as_u64().ok_or_else(|| EvalError::InvalidInput {
            context: "full-dump node id",
            detail: format!("bad node id in {node}"),
        })
    };
    let child = |index: usize| -> Result<&J, EvalError> {
        arr.get(index).ok_or(EvalError::MissingValue {
            context: "full-dump node",
            index,
            available: arr.len(),
        })
    };
    let next_depth = depth.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
        context: "full-dump nesting depth",
        value: depth.to_string(),
    })?;
    let (shape, children): (Shape, &'j [J]) = match (tag, arr.len()) {
        ("n", 2) => {
            built.push(nat_big(hex_to_nat(child(1)?.as_str().unwrap_or_default())?));
            return Ok(());
        }
        <<full-dump-tree-arms>>
        <<full-dump-dag-arms>>
        _ => return err(format!("unknown full-dump node: {node}")),
    };
    work.push(Load::Build(shape));
    for child in children.iter().rev() {
        work.push(Load::Visit(child, next_depth));
    }
    Ok(())
}

/// Build a compound node from its loaded children, registering a DAG
/// node's id.
fn build_full(shape: Shape, built: &mut Vec<V>, defs: &mut HashMap<u64, V>) -> Result<V, EvalError> {
    let mut take = || built.pop().ok_or(EvalError::InternalInvariant("full-dump load stack underflow"));
    let (value, id) = match shape {
        Shape::App(id) => {
            let x = take()?;
            let f = take()?;
            (app(f, x), id)
        }
        Shape::Pin(id) => (decoded_pin(take()?)?, id),
        Shape::Law(arity, id) => {
            let body = take()?;
            let name = take()?;
            (law(arity, name, body), id)
        }
    };
    if let Some(id) = id {
        defs.insert(id, value.clone());
    }
    Ok(value)
}
```

The tree arms are the four constructors plus the back-reference. A
dangling `r` is reported as a possible cycle because that is the only way
to produce one — the dumper defines every id before referencing it, so a
forward reference means the input was not produced by a dumper at all:

<a name="chunk-full-dump-tree-arms"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#full-dump-tree-arms`</sub>

```rust {#full-dump-tree-arms}
("r", 2) => {
    let id = get_id(child(1)?)?;
    let value = defs.get(&id).cloned().ok_or_else(|| EvalError::InvalidInput {
        context: "full-dump reference",
        detail: format!("undefined/incomplete node {id} (cycle?)"),
    })?;
    built.push(value);
    return Ok(());
}
("a", 3) => (Shape::App(None), &arr[1..3]),
("p", 2) => (Shape::Pin(None), &arr[1..2]),
("l", 4) => (
    Shape::Law(hex_to_nat(child(1)?.as_str().unwrap_or_default())?, None),
    &arr[2..4],
),
```

The DAG arms are the same three compound constructors with an id slot;
each registers itself after building (`build_full`), so later `r` nodes
resolve to the same `Rc` — sharing survives the transport bit-for-bit:

<a name="chunk-full-dump-dag-arms"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#full-dump-dag-arms`</sub>

```rust {#full-dump-dag-arms}
("a!", 4) => (Shape::App(Some(get_id(child(1)?)?)), &arr[2..4]),
("p!", 3) => (Shape::Pin(Some(get_id(child(1)?)?)), &arr[2..3]),
("l!", 5) => {
    let id = get_id(child(1)?)?;
    (
        Shape::Law(hex_to_nat(child(2)?.as_str().unwrap_or_default())?, Some(id)),
        &arr[3..5],
    )
}
```

Loading is only half of a transport. Native compilation produces the same
graph directly, so it needs the inverse without routing through the legacy
oracle. The dumper follows the oracle's pre-order identity assignment exactly:
naturals stay inline, while the first compound occurrence mints an id before
its children are visited and every later occurrence becomes an `r`.

What counts as "the same node" is **content, not address**. The oracle wrote
its pins from an in-memory graph in which one Python object stood at every use
of `cps_pure_law`, so those pins share it. Native compilation goes source →
Plan Assembler *text* → parse, and every occurrence in the text parses to a
fresh `Rc`: keyed by address the dumper sees no sharing at all, and the tree it
writes is uniformly deeper than the pin it is supposed to reproduce —
`build_then_express` reached depth 525 against a ceiling its own pin cleared at
493. Content keying is strictly coarser than address keying, because two values
at one address always have one content, so nothing that was shared stops being
shared; what changes is that a subtree the text spelled twice is written once.

The content hash is its own pass, not a value threaded through the dump's
recursion. The dumper has to know whether a node is a repeat *before* it mints
an id for it, and a node's hash is known only after its children's are, so the
two orders cannot share one traversal. That pass is iterative because it walks
the **unshared** address graph — exactly the structure whose depth the sharing
exists to reduce. A recursive walk bounded by `MAX_CODEC_DEPTH` would refuse
the very values this makes representable.

<a name="chunk-structural-hash"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#structural-hash`</sub>

```rust {#structural-hash}
/// A node's content hash: BLAKE3 over its constructor tag, its nat payload
/// if it has one, and its children's hashes. Equal hashes mean equal values,
/// so the dumper may write one occurrence and reference it from the rest.
type NodeHash = [u8; 32];

fn hash_node(tag: u8, nat: Option<&BigUint>, parts: &[NodeHash]) -> NodeHash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[tag]);
    if let Some(n) = nat {
        // Length-prefixed: without it `hash_node(3, arity, [name, body])`
        // could collide with a different arity that borrows a byte.
        let bytes = n.to_bytes_le();
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

fn hash_of(memo: &HashMap<usize, NodeHash, PtrHash>, value: &V) -> NodeHash {
    memo[&(std::rc::Rc::as_ptr(value) as usize)]
}
```

The walk is the standard two-visit post-order: a node is pushed once to
expand its children and once more to combine them. Addresses key the memo, so
a subgraph that *is* shared is hashed once; they are only a memo, and they are
sound as one because `root` keeps every node it reaches alive for the walk.

<a name="chunk-structural-hash-walk"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#structural-hash-walk`</sub>

```rust {#structural-hash-walk}
/// Content hashes for every node reachable from `root`, keyed by address.
fn structural_hashes(root: &V) -> HashMap<usize, NodeHash, PtrHash> {
    let mut memo: HashMap<usize, NodeHash, PtrHash> = HashMap::default();
    let mut work: Vec<(V, bool)> = vec![(root.clone(), false)];
    while let Some((value, children_done)) = work.pop() {
        let key = std::rc::Rc::as_ptr(&value) as usize;
        if memo.contains_key(&key) {
            continue;
        }
        match &*value {
            Val::Nat(n) => {
                memo.insert(key, hash_node(0, Some(n), &[]));
            }
            Val::Hol => {
                memo.insert(key, hash_node(4, None, &[]));
            }
            Val::Pin { inner, .. } => {
                if children_done {
                    let h = hash_node(1, None, &[hash_of(&memo, inner)]);
                    memo.insert(key, h);
                } else {
                    work.push((value.clone(), true));
                    work.push((inner.clone(), false));
                }
            }
            Val::App(fun, arg) => {
                if children_done {
                    let h = hash_node(2, None, &[hash_of(&memo, fun), hash_of(&memo, arg)]);
                    memo.insert(key, h);
                } else {
                    work.push((value.clone(), true));
                    work.push((fun.clone(), false));
                    work.push((arg.clone(), false));
                }
            }
            Val::Law { arity, name, body } => {
                if children_done {
                    let h = hash_node(3, Some(arity), &[hash_of(&memo, name), hash_of(&memo, body)]);
                    memo.insert(key, h);
                } else {
                    work.push((value.clone(), true));
                    work.push((name.clone(), false));
                    work.push((body.clone(), false));
                }
            }
        }
    }
    memo
}
```

### The full dump nests along pins

The full dump writes a node's definition inside the first node that refers to
it, so it nests as deep as the path the walk takes, and a compiled program's
longest path does not stay inside one law: it runs from the entry's body into
a pinned law it calls, through that law's body into the next, and on down the
call chain. Measured on the two Servitor bodies the native compiler could not
dump (`Servitor.Body` `goal_gate` and `checked_retry_append`, 2026-10-04):

| bundle | unique nodes | longest path | pins on it | longest path inside one pin |
|---|---|---|---|---|
| `goal_gate` | 36,079 | 1,478 | 93 | 34 |
| `checked_retry_append` | 30,495 | 1,647 | 85 | 34 |

So the depth was real nesting, not a walk that expanded shared structure into
a tree: the dumper was already memoised by content (one definition per
distinct node, every repeat an `r`), as the sharing rule asks
(`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware"), and
its recursion depth is a real path through the value — about ninety pinned calls deep, each a few dozen nodes.
`MAX_CODEC_DEPTH`, the data codec's bound, refused it at 1,024, so these two
programs came back from the compiler live and undumpable: no cache entry, a
recompile on every ask, and a program id named by recipe rather than bytes.

Both full-dump walks are therefore iterative, and the full dump has its own
bound, `MAX_FULL_DUMP_DEPTH` = 4,096: two and a half times the measured worst
case, the headroom policy `MAX_CODEC_DEPTH` was set by. The number is held
below what the dump's *bytes* can survive, not what these walks can: a stored
dump is written and read by `serde_json`, whose serializer, parser and drop
recurse once per level. Measured in this workspace's `dev` profile, a
4,096-deep dump round-trips through `serde_json` on a 2 MiB thread (a test
thread's default) and an 8,192-deep one does not; a `vm_server` main thread's
8 MiB holds 16,384. Raising the bound past what the default stack holds would
trade a typed refusal for a stack overflow.

The order is the recursive dumper's, exactly, so every dump the recursive
dumper could write is the same bytes now; the only values whose dump changes
are the ones it refused, which had none.


<a name="chunk-dump-full"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#dump-full`</sub>

```rust {#dump-full}
/// Dump a PLAN value with the oracle's identity-preserving DAG codec.
///
/// Iterative, in the recursive dumper's exact order — pre-order, a node's
/// id minted before its children are visited, function before argument —
/// so every value the recursive dumper wrote is written byte for byte as
/// it was, and the nesting is bounded by `MAX_FULL_DUMP_DEPTH` rather than
/// by this thread's stack.
pub fn dump_full(value: &V) -> Result<J, EvalError> {
    let hashes = structural_hashes(value);
    let mut seen: HashMap<NodeHash, u64> = HashMap::new();
    let mut work = vec![Dump::Visit(value, 0)];
    let mut written: Vec<J> = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            Dump::Visit(value, depth) => {
                visit_dump(value, depth, &hashes, &mut seen, &mut work, &mut written)?
            }
            Dump::Write(shape) => {
                let mut take = || written.pop()
                    .ok_or(EvalError::InternalInvariant("full-dump write stack underflow"));
                let node = match shape {
                    Written::App(id) => {
                        let arg = take()?;
                        let fun = take()?;
                        J::Array(vec![J::from("a!"), J::from(id), fun, arg])
                    }
                    Written::Pin(id) => J::Array(vec![J::from("p!"), J::from(id), take()?]),
                    Written::Law(id, arity) => {
                        let body = take()?;
                        let name = take()?;
                        J::Array(vec![J::from("l!"), J::from(id), J::from(arity), name, body])
                    }
                };
                written.push(node);
            }
        }
    }
    written.pop().ok_or(EvalError::InternalInvariant("full-dump produced no node"))
}

/// One step of the dump: a node still to visit, or a node whose children
/// are written and waiting on the output stack.
enum Dump<'v> {
    Visit(&'v V, usize),
    Write(Written),
}

/// A compound node, with the id it minted: a law carries its arity's hex.
enum Written {
    App(u64),
    Pin(u64),
    Law(u64, String),
}

fn visit_dump<'v>(
    value: &'v V,
    depth: usize,
    hashes: &HashMap<usize, NodeHash, PtrHash>,
    seen: &mut HashMap<NodeHash, u64>,
    work: &mut Vec<Dump<'v>>,
    written: &mut Vec<J>,
) -> Result<(), EvalError> {
    if depth > MAX_FULL_DUMP_DEPTH {
        return Err(EvalError::ResourceLimit {
            resource: "full-dump nesting depth",
            limit: MAX_FULL_DUMP_DEPTH as u64,
        });
    }
    match &**value {
        Val::Nat(n) => {
            written.push(json!(["n", nat_to_hex(n)]));
            return Ok(());
        }
        Val::Hol => return err("cannot full-dump an unfilled hole"),
        Val::Pin { .. } | Val::Law { .. } | Val::App(_, _) => {}
    }
    let identity = *hashes
        .get(&(std::rc::Rc::as_ptr(value) as usize))
        .ok_or(EvalError::InternalInvariant(
            "full-dump reached a node the hash pass did not",
        ))?;
    if let Some(id) = seen.get(&identity) {
        written.push(json!(["r", id]));
        return Ok(());
    }
    let id = u64::try_from(seen.len()).map_err(|_| EvalError::IntegerOutOfRange {
        context: "full-dump node id",
        value: seen.len().to_string(),
    })?;
    seen.insert(identity, id);
    let next_depth = depth.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
        context: "full-dump nesting depth",
        value: depth.to_string(),
    })?;
    // The write is scheduled first and the children above it, last child
    // lowest, so the first child's whole subtree is dumped — and mints its
    // ids — before the second child is visited.
    match &**value {
        Val::App(fun, arg) => {
            work.push(Dump::Write(Written::App(id)));
            work.push(Dump::Visit(arg, next_depth));
            work.push(Dump::Visit(fun, next_depth));
        }
        Val::Pin { inner, .. } => {
            work.push(Dump::Write(Written::Pin(id)));
            work.push(Dump::Visit(inner, next_depth));
        }
        Val::Law { arity, name, body } => {
            work.push(Dump::Write(Written::Law(id, nat_to_hex(arity))));
            work.push(Dump::Visit(body, next_depth));
            work.push(Dump::Visit(name, next_depth));
        }
        Val::Nat(_) | Val::Hol => {
            return Err(EvalError::InternalInvariant("full-dump scalar escaped the scalar arm"))
        }
    }
    Ok(())
}
```

The full dump's tests hold it and its loader to each other at the boundary
sizes and the nesting bound. They close `codec.rs`, after every item they
test:

<a name="chunk-full-dump-tests"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#full-dump-tests`</sub>

```rust {#full-dump-tests}
#[cfg(test)]
mod full_dump_tests {
    use super::*;

    #[test]
    fn boundary_values_preserve_large_naturals_across_all_loaders() {
        for bytes in [2048, 2049, 64 * 1024, MAX_TEXT_BYTES] {
            let hex = "61".repeat(bytes);
            let encoded = json!(["n", hex]);
            for value in [
                load_data(&encoded).unwrap(),
                load_full(&encoded).unwrap(),
                load_table(&json!({"table":[encoded.clone()],"root":0})).unwrap(),
            ] {
                assert_eq!(dump_data(&value).unwrap(), encoded);
            }
        }
        let oversized = json!(["n", "61".repeat(MAX_TEXT_BYTES + 1)]);
        assert!(load_data(&oversized).unwrap_err().to_string().contains("nat hexadecimal width"));
        assert!(load_full(&oversized).is_err());
        assert!(load_table(&json!({"table":[oversized],"root":0})).is_err());
        let oversized = nat_big(BigUint::from(1u32) << (MAX_TEXT_BYTES * 8));
        assert!(dump_data(&oversized).unwrap_err().to_string().contains("nat hexadecimal width"));
    }

    #[test]
    fn boundary_values_bound_aggregate_materialization() {
        let nat = json!(["n", "61".repeat(MAX_TEXT_BYTES)]);
        let table = json!({"table":vec![nat; 9],"root":0});
        assert!(load_table(&table).unwrap_err().to_string().contains("value string bytes"));
        let broad = J::Array(vec![J::Null; MAX_VALUE_NODES]);
        assert!(check_value_budget(&broad).unwrap_err().to_string().contains("value JSON nodes"));
        // Each leaf fits; the complete emitted value does not.
        let leaf = nat_big(BigUint::from(1u32) << (MAX_TEXT_BYTES * 8 - 1));
        let pair = app(leaf.clone(), leaf);
        let four = app(pair.clone(), pair);
        let eight = app(four.clone(), four);
        let sixteen = app(eight.clone(), eight);
        assert!(dump_data(&sixteen).unwrap_err().to_string().contains("value string bytes"));
        // Eight nat tags and seven application tags share the loader's budget.
        for slack in [15, 8] {
            let mut leaves: Vec<_> = (0..8).map(|i| {
                let digits = MAX_NAT_HEX_DIGITS - if i == 7 { slack } else { 0 };
                nat_big(BigUint::from(1u32) << (digits * 4 - 1))
            }).collect();
            while leaves.len() > 1 {
                leaves = leaves.chunks_exact(2)
                    .map(|pair| app(pair[0].clone(), pair[1].clone())).collect();
            }
            let dumped = dump_data(&leaves[0]);
            if slack == 15 {
                let dumped = dumped.unwrap();
                check_value_budget(&dumped).unwrap();
                assert_eq!(dump_data(&load_data(&dumped).unwrap()).unwrap(), dumped);
            } else {
                assert!(dumped.unwrap_err().to_string().contains("value string bytes"));
            }
        }
    }

    #[test]
    fn boundary_wire_frames_refuse_whole_values_without_truncation() {
        use std::io::Cursor;
        let mut input = Cursor::new(b"12345678\nnext\n");
        assert_eq!(read_line_with_limit(&mut input, 8).unwrap().as_deref(), Some("12345678"));
        assert_eq!(read_line_with_limit(&mut input, 8).unwrap().as_deref(), Some("next"));
        assert_eq!(read_line_with_limit(&mut input, 8).unwrap(), None);
        assert!(read_line_with_limit(&mut Cursor::new(b"123456789\nnext\n"), 8).is_err());
        assert_eq!(read_line_with_limit(&mut Cursor::new(b"12345678"), 8).unwrap().as_deref(), Some("12345678"));
        assert!(read_line_with_limit(&mut Cursor::new([0xff, b'\n']), 8).is_err());
        let value = json!({"exact":"λ\n\u{0}\""});
        let expected = serde_json::to_vec(&value).unwrap();
        assert_eq!(encode_with_limit(&value, expected.len()).unwrap(), expected);
        assert!(encode_with_limit(&value, expected.len()-1).unwrap_err().to_string().contains("wire frame bytes"));
    }


    #[test]
    fn shared_law_round_trips_as_one_identity() {
        let shared = law(BigUint::from(1u32), nat_big(BigUint::from(7u32)), nat_big(BigUint::from(1u32)));
        let value = app(shared.clone(), shared);
        let dump = dump_full(&value).expect("dump");
        assert_eq!(
            dump,
            json!(["a!", 0, ["l!", 1, "1", ["n", "7"], ["n", "1"]], ["r", 1]])
        );
        let loaded = load_full(&dump).expect("load");
        let Val::App(left, right) = &*loaded else { panic!("expected app") };
        assert!(std::rc::Rc::ptr_eq(left, right));
    }

    /// The pins were dumped from an in-memory graph; the native path dumps a
    /// graph parsed from text, where the same subterm spelled twice is two
    /// nodes. Content keying is what makes those two dumps one dump.
    #[test]
    fn codec_dump_shares_structurally_equal_subtrees() {
        let a_law = || law(BigUint::from(1u32), nat_big(BigUint::from(7u32)), nat_big(BigUint::from(1u32)));
        let (parsed_left, parsed_right) = (a_law(), a_law());
        assert!(
            !std::rc::Rc::ptr_eq(&parsed_left, &parsed_right),
            "the two halves must really be distinct nodes, or the test proves nothing"
        );
        let parsed = app(parsed_left, parsed_right);

        let shared_law = a_law();
        let shared = app(shared_law.clone(), shared_law);

        let dumped = dump_full(&parsed).expect("dump the text-parsed term");
        assert_eq!(dumped, dump_full(&shared).expect("dump the shared term"));
        assert_eq!(
            dumped,
            json!(["a!", 0, ["l!", 1, "1", ["n", "7"], ["n", "1"]], ["r", 1]])
        );
    }

    /// A chain of `levels` pinned laws, each body applying the previous pin
    /// to itself: three dump levels per link, and the second use of each
    /// pin an `r`. The shape of a compiled call chain, small.
    fn pinned_chain(levels: u64) -> V {
        (0..levels).fold(nat_u(0), |previous, i| {
            pin(law(BigUint::from(2u32), nat_u(i), app(previous.clone(), previous)))
        })
    }

    /// The nesting `goal_gate` reached (see "The full dump nests along
    /// pins") is past the data codec's bound and within the full dump's: it
    /// dumps, loads back with its sharing, and dumps to the same JSON. One
    /// link further than the full dump's bound is refused by name. On an
    /// 8 MiB thread because `serde_json`'s own comparison and drop recurse
    /// per level; the codec's walks do not.
    #[test]
    fn a_dump_nested_past_the_data_bound_round_trips() {
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(|| {
                let deep = pinned_chain(1000);
                let dumped = dump_full(&deep).expect("3,000 levels dump");
                let loaded = load_full(&dumped).expect("and load");
                let Val::Pin { inner, .. } = &*loaded else { panic!("a pin") };
                let Val::Law { body, .. } = &**inner else { panic!("a law") };
                let Val::App(left, right) = &**body else { panic!("an app") };
                assert!(std::rc::Rc::ptr_eq(left, right), "the reference loads as the definition");
                assert!(val_eq(&loaded, &deep));
                assert_eq!(dump_full(&loaded).expect("re-dump"), dumped);
                crate::datum::dismantle_dump_value(dumped);

                let refused = dump_full(&pinned_chain(MAX_FULL_DUMP_DEPTH as u64 / 3 + 1));
                assert!(
                    matches!(refused, Err(EvalError::ResourceLimit { resource: "full-dump nesting depth", .. })),
                    "{refused:?}"
                );
            })
            .expect("spawn")
            .join()
            .expect("the round trip finishes");
    }
}
```

Compiled programs cross as a three-value *bundle* — entry, reify
dispatch, and root continuation — packed as two application layers so all
three keep their cross-value sharing through one dump. Unpacking it is
the first thing every consumer does:

<a name="chunk-split-bundle"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#split-bundle`</sub>

```rust {#split-bundle}
/// Destructure the compile transport bundle `A(A(entry, reify), kroot)` —
/// the shape a compiled cog is frozen in, so the three compiled values keep
/// their cross-value sharing through a single dump.
///
/// The bundle is a saturated application (`entry` has arity one), so it
/// survives a seed round-trip only under `SeedLoadMode::Preserving`; the
/// normalizing load reduces it, and the reduced value either refuses here or —
/// more often — destructures into three members that are not the three.
pub fn split_bundle(bundle: &V) -> Result<(V, V, V), EvalError> {
    match &**bundle {
        Val::App(f, kroot) => match &**f {
            Val::App(entry, reify) => Ok((entry.clone(), reify.clone(), kroot.clone())),
            _ => err("bundle inner not an App"),
        },
        _ => err("bundle not an App"),
    }
}
```

## What a stored dump is stored *by*

A compile cache (`x0k:implementation/plan-vm/self-host`) remembers a compile
by hashing what it was asked: the compiler seed, the source, the module and
entry names. That is the whole of the *question* and none of the *answerer*.
The bytes it stores are this file's `dump_full` of a value the evaluator
produced with the jets of `jets.rs` substituted, read back by `load_full` —
none of which appears anywhere in the question, so none of which a key built
from the question can cover. A number stands in for all of it, and the only
thing that keeps the number honest is a person bumping it.

<a name="chunk-cache-format-epoch"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#cache-format-epoch`</sub>

```rust {#cache-format-epoch}

/// The format-and-behaviour epoch of everything a compile cache stores.
///
/// A cached compile is `dump_full`'s bytes of a value `eval.rs` produced
/// with `jets.rs` substituted, laid out in the files `CogCache` writes and
/// read back by `load_full`. None of that is an *input* to the compile, so
/// none of it can be hashed into a cache key from the caller's side; this
/// number is what stands for it. **Bump it whenever a stored entry compiled
/// by the old code could be wrong for the new: the dump codec's output
/// changes, the cache's own file layout changes, a jet's semantics change,
/// or the evaluator's result for an unchanged source changes.** A bump is
/// not a migration — old entries keep their old keys, are never asked for
/// again, and are swept with the directory.
pub const CACHE_FORMAT_EPOCH: u32 = 1;
```

## Program transport, second form: the flat table

The full dump has a structural weakness: it nests. A real compiled body —
the protocol-core conformance domains, not toy vectors — nests deep
enough that `serde_json` refuses to *parse* the dump (its recursion limit
is 128 levels), and a recursive loader would be one giant input away from
a native stack overflow even if the parse succeeded. `tools/gls` therefore
ships programs to the `gls_backend` binary in a second form: a post-order
node table, one row per distinct object, operands referring only to
earlier rows. The JSON never nests past a single row, and the loader is a
loop over a `Vec` — depth stops being a resource at both layers.

<a name="chunk-load-table"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#load-table` · assembles [decode-table-row](#chunk-decode-table-row)</sub>

```rust {#load-table}
/// Flat post-order node table (`tools/gls dump_table`): `{"table": [row…],
/// "root": idx}` where a row is `["n",hex]` | `["a",f_idx,x_idx]` |
/// `["p",v_idx]` | `["l",arity_hex,name_idx,body_idx]` and operands
/// reference earlier rows only. Loads iteratively — no recursion in the
/// JSON (rows never nest) and none here, so depth is unbounded. Sharing is
/// exact: one row per distinct object in the dumper's graph.
pub fn load_table(node: &J) -> Result<V, EvalError> {
    check_value_budget(node)?;
    let table = node
        .get("table")
        .and_then(J::as_array)
        .ok_or_else(|| EvalError::InvalidInput {
            context: "table dump",
            detail: "no \"table\" array".into(),
        })?;
    if table.len() > MAX_TABLE_ROWS {
        return Err(EvalError::ResourceLimit {
            resource: "table dump rows",
            limit: MAX_TABLE_ROWS as u64,
        });
    }
    let root = node
        .get("root")
        .and_then(J::as_u64)
        .ok_or_else(|| EvalError::InvalidInput {
            context: "table dump",
            detail: "no \"root\" index".into(),
        })?;
    let root = usize::try_from(root).map_err(|_| EvalError::IntegerOutOfRange {
        context: "table dump root",
        value: root.to_string(),
    })?;
    let mut vals: Vec<V> = Vec::with_capacity(table.len());
    for (i, row) in table.iter().enumerate() {
        let arr = row.as_array().ok_or_else(|| EvalError::InvalidInput {
            context: "table dump row",
            detail: format!("row {i} is not an array"),
        })?;
        <<decode-table-row>>
    }
    vals.get(root)
        .cloned()
        .ok_or_else(|| EvalError::InvalidInput {
            context: "table dump root",
            detail: format!("root {root} out of range"),
        })
}
```

A row decodes against the values already built; an operand index at or
past the current row is rejected rather than deferred, which is what
makes the single pass sufficient:

<a name="chunk-decode-table-row"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#decode-table-row`</sub>

```rust {#decode-table-row}
let tag = arr.first().and_then(J::as_str).unwrap_or("");
let field = |index: usize| -> Result<&J, EvalError> {
    arr.get(index).ok_or(EvalError::MissingValue {
        context: "table dump row",
        index,
        available: arr.len(),
    })
};
let get = |j: &J| -> Result<V, EvalError> {
    let k_u64 = j.as_u64().ok_or_else(|| EvalError::InvalidInput {
        context: "table dump operand",
        detail: format!("row {i}: bad operand index"),
    })?;
    let k = usize::try_from(k_u64).map_err(|_| EvalError::IntegerOutOfRange {
        context: "table dump operand index",
        value: k_u64.to_string(),
    })?;
    vals.get(k).cloned().ok_or_else(|| EvalError::InvalidInput {
        context: "table dump operand",
        detail: format!("row {i}: forward/self reference {k}"),
    })
};
let v = match (tag, arr.len()) {
    ("n", 2) => nat_big(hex_to_nat(field(1)?.as_str().unwrap_or_default())?),
    ("a", 3) => app(get(field(1)?)?, get(field(2)?)?),
    ("p", 2) => decoded_pin(get(field(1)?)?)?,
    ("l", 4) => law(
        hex_to_nat(field(1)?.as_str().unwrap_or_default())?,
        get(field(2)?)?,
        get(field(3)?)?,
    ),
    _ => return err(format!("unknown table row: {row}")),
};
vals.push(v);
```

Two program transports is one more than elegant, and worth being honest
about: `load_full` is the differential harness's wire (hand-written
vectors want the readable nested form; the oracle already speaks it), and
`load_table` is the production `tools/gls` wire (real compiled bodies
outgrow nesting). Collapsing them onto the table form is possible the day
the vector corpus is migrated; until then both are load-bearing and both
are exercised by their harnesses.

## No decoder builds a pinned redex

> **Adjudication D-034: ruled, accepted by the operator on 2026-10-03.**

Every arm above that builds a pin — the tree `p`, the DAG `p!`, the table
row `p`, and the seed's pin constructor below — builds it with
`decoded_pin`, not `pin`. `decoded_pin` refuses an interior that is a
redex, a spine whose head `h` has `n` arguments and `1 ≤ A(h) ≤ n`, with
`EvalError::RedexPin` (`machine.md`, "A pin's interior is never a redex").
Evaluation never builds such a pin, because `S0(0 i)` evaluates `i` before
it wraps it, and `SPEC.txt`'s `X` has no rule for executing one. So bytes
that hold one describe a value no program produced, and the decoder
refuses them the way it refuses a forward reference. The refusal used to
come at execution, after the value had been stored. `vm_server`'s
`restore` accepts a client's inline seed bytes and keeps them in its
snapshot store, and a pin like this got stored and hashed before anything
ran it.

Nothing is reduced to make the bytes admissible. A pin's id is the hash of
its constructed form (D-022), and reducing on load would give the decoded
pin a different id from the one its bytes were saved under. An interior in
weak head normal form is admitted, whether it is a partial application or
a stuck head, and so is a redex nested in its arguments. Evaluation builds
those, and the corpus holds them (v41 to v44). The data codec needs no
check: it carries nats and applications, never a pin.

The ruling changes what loads, and only on bytes no stored value holds. A
scan on 2026-10-03 of more than fifty million stored pins found none: every
committed seed, `Compiler.plan`, the cog caches, 18,314 vm snapshots and
the seeds under `~/.0k`. The only hits were two hand-written vectors, v27
and v45, which the frozen corpus now records as decode refusals.

## The data codec: what the journal hashes

Effect arguments and results — the values that cross a cog's boundary at
runtime — are *data*: naturals and constructor spines, nothing else. A
law or pin reaching this boundary is a program bug, and the reference
implementation (`host.substrate.dump_value`) throws rather than encode
one. The dump side forces first, because the journal commits to the
normal form, and walks with an explicit post-order stack — data spines
(long lists) get deep, and this codec must not be the depth-limited piece
of an otherwise depth-unbounded evaluator. The dump is a tree by format —
the journal hashes `["a",h,t]` nested as the value reads — so it cannot
share; under the sharing rule (`x0k:implementation/plan-vm/machine`, "Every
walk is sharing-aware") it is a bounded walk, refusing past
`MAX_VALUE_NODES / 3` nodes. The table form could name a shared node once,
but its rows are what the wire already carries, so it keeps the tree's rows
and the same bound:

<a name="chunk-data-codec"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#data-codec`</sub>

```rust {#data-codec}
/// `host.substrate.load_value` — the data codec, nats + apps only.
pub fn load_data(node: &J) -> Result<V, EvalError> {
    check_value_budget(node)?;
    load_data_inner(node, 0)
}

fn load_data_inner(node: &J, depth: usize) -> Result<V, EvalError> {
    if depth > MAX_CODEC_DEPTH {
        return Err(EvalError::ResourceLimit {
            resource: "data-dump nesting depth",
            limit: MAX_CODEC_DEPTH as u64,
        });
    }
    let arr = match node.as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return err(format!("bad dump node: {node}")),
    };
    let tag = arr.first().and_then(J::as_str).unwrap_or("");
    let next_depth = depth.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
        context: "data-dump nesting depth",
        value: depth.to_string(),
    })?;
    match (tag, arr.len()) {
        ("n", 2) => Ok(nat_big(hex_to_nat(
            arr.get(1).and_then(J::as_str).unwrap_or_default(),
        )?)),
        ("a", 3) => Ok(app(
            load_data_inner(
                arr.get(1)
                    .ok_or(EvalError::InternalInvariant("data App missing head"))?,
                next_depth,
            )?,
            load_data_inner(
                arr.get(2)
                    .ok_or(EvalError::InternalInvariant("data App missing tail"))?,
                next_depth,
            )?,
        )),
        _ => err(format!("bad dump node: {node}")),
    }
}

/// `host.substrate.dump_value` — force, then emit `["n",hex]`/`["a",h,t]`;
/// any law or pin in the result is a marshalling error, exactly as in
/// Python. Iterative post-order, because data spines can be deep.
///
/// **Forces at every node**, which is what the Python reference does —
/// `dump_value` calls `force(value)` and then recurses through `dump_value`,
/// forcing again at each child. This used to force only at the root and
/// walk the rest bare, on the note that "the forced result is a full normal
/// form, so its subterms need no re-forcing". That was true of an evaluator
/// that normalized everything it touched, and it made the codec's depth a
/// silent consequence of the evaluator's. Now that `E` follows the spec and
/// stops at weak head normal form (adjudication D-007), the deep walk is
/// the codec's own business and says so.
pub fn dump_data(v: &V) -> Result<J, EvalError> {
    // Each node takes its operands by value: `json!` would serialize them
    // by reference, copying every subtree once per node above it.
    walk_data(v, Some(MAX_CODEC_DEPTH), |node| match node {
        DataNode::Nat(hex) => J::Array(vec![J::from("n"), J::from(hex)]),
        DataNode::App(h, t) => J::Array(vec![J::from("a"), h, t]),
    })
}

/// `dump_data` as `load_table`'s flat post-order table: `{"table": [row…],
/// "root": idx}` with `["n",hex]` and `["a",f_idx,x_idx]` rows only. Rows
/// never nest, so a list of any length the node budget admits is two JSON
/// levels deep, where the tree nests one level per element. Same forcing,
/// same refusals, same budgets, without the depth bound the tree needs.
pub fn dump_data_table(v: &V) -> Result<J, EvalError> {
    let mut rows: Vec<J> = Vec::new();
    let root = walk_data(v, None, |node| {
        rows.push(match node {
            DataNode::Nat(hex) => json!(["n", hex]),
            DataNode::App(h, t) => json!(["a", h, t]),
        });
        rows.len() - 1
    })?;
    Ok(J::Object([("table".to_string(), J::Array(rows)), ("root".to_string(), J::from(root))].into_iter().collect()))
}

/// One node as a dump folds it: a nat's hex, or an app's two folded operands.
enum DataNode<T> {
    Nat(String),
    App(T, T),
}

/// The walk both dumps share: force at every node, refuse a law or pin,
/// charge the node and string budgets, and fold post-order through `emit`.
/// `depth_limit` bounds nesting where the output nests with the value.
fn walk_data<T>(
    v: &V,
    depth_limit: Option<usize>,
    mut emit: impl FnMut(DataNode<T>) -> T,
) -> Result<T, EvalError> {
    enum S {
        Enter(V, usize),
        Combine,
    }
    let mut stack = vec![S::Enter(bevaluate(v.clone(), 0)?, 0)];
    let mut out: Vec<T> = Vec::new();
    let (mut nodes, mut strings) = (0usize, 0usize);
    while let Some(s) = stack.pop() {
        match s {
            S::Enter(v, depth) => {
                if let Some(limit) = depth_limit.filter(|limit| depth > *limit) {
                    return Err(resource("data-dump nesting depth", limit));
                }
                nodes += 1;
                if nodes > MAX_VALUE_NODES / 3 {
                    return Err(resource("data dump nodes", MAX_VALUE_NODES / 3));
                }
                match &*bevaluate(v.clone(), 0)? {
                Val::Nat(n) => {
                    let digits = n.bits().div_ceil(4).max(1);
                    if digits > MAX_NAT_HEX_DIGITS as u64 {
                        return Err(resource("nat hexadecimal width", MAX_NAT_HEX_DIGITS));
                    }
                    strings += digits as usize + 1;
                    if strings > MAX_VALUE_STRING_BYTES {
                        return Err(resource("value string bytes", MAX_VALUE_STRING_BYTES));
                    }
                    out.push(emit(DataNode::Nat(nat_to_hex(n))));
                },
                Val::App(f, x) => {
                    strings += 1;
                    if strings > MAX_VALUE_STRING_BYTES {
                        return Err(resource("value string bytes", MAX_VALUE_STRING_BYTES));
                    }
                    stack.push(S::Combine);
                    stack.push(S::Enter(x.clone(), depth + 1));
                    stack.push(S::Enter(f.clone(), depth + 1));
                }
                other => return err(format!("non-data value in dump: {other:?}")),
                }
            },
            S::Combine => {
                let t = out
                    .pop()
                    .ok_or(EvalError::InternalInvariant("dump combine tail underflow"))?;
                let h = out
                    .pop()
                    .ok_or(EvalError::InternalInvariant("dump combine head underflow"))?;
                out.push(emit(DataNode::App(h, t)));
            }
        }
    }
    out.pop()
        .ok_or(EvalError::InternalInvariant("dump produced no result"))
}
```

Forcing at every node also decides which form the journal names. The bytes
are those of the normal form, so a journal hash is taken over the
**reduced** form. It cannot see whether a shared redex inside the value was
reduced by this walk, by an earlier one, or through some other reference,
and no update anywhere can move it. The seed codec is ruled the other way
(D-022, ruled 2026-09-26), for reasons the contract chapter gives, so the two codecs
name different things. For a value already in normal form the two agree,
because its constructed form is its normal form.

The byte form is where parity gets sharp. Servitor's journal does not
hash a value; it hashes `json.dumps(dump_value(v),
separators=(",",":")).encode()` — a specific ASCII byte string. When
`sum`'s result crosses out, the preimage is precisely `["n","6"]`. The
obvious trap is to re-serialize "equivalent" JSON and hash that;
whitespace or key-order drift would silently fork every journal hash on
the fleet. It happens that `serde_json`'s compact writer emits the
identical byte sequence for this shape — pure ASCII arrays and strings,
hex from `nat_to_hex` — and the differential harness asserts that byte
identity on every effect boundary of every vector and fuzz case, which is
the only reason "it happens that" is an acceptable foundation:

<a name="chunk-canonical-bytes"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#canonical-bytes`</sub>

```rust {#canonical-bytes}
/// `host.substrate.canonical_bytes` — the exact bytes servitor's journal
/// hashes commit to: the data dump serialized as compact JSON
/// (`json.dumps(dump_value(v), separators=(",",":")).encode()`). serde_json's
/// compact writer emits the identical byte sequence for this shape (ASCII
/// array/string literals, lowercase minimal hex from `nat_to_hex`).
pub fn canonical_data_bytes(v: &V) -> Result<Vec<u8>, EvalError> {
    let dump = dump_data(v)?;
    serde_json::to_vec(&dump).map_err(|e| EvalError::InvalidInput {
        context: "canonical bytes",
        detail: e.to_string(),
    })
}
```

One step further sits the hash itself. Hashing is not the evaluator's
business at runtime — the sealed-edge rule keeps it in native edges — but
the *parity claim* is stronger when the harness computes the journal hash
natively on this side too, rather than arguing "byte-identical preimage,
therefore identical hash." The algorithm is a parameter, not a constant,
because it is a property of the deployment: servitor's edge registry
resolves blake3 when importable and records sha256 as the genesis
fallback, and the differential harness asserts against whichever the
oracle's checkout actually runs:

<a name="chunk-journal-hash"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#journal-hash`</sub>

```rust {#journal-hash}
/// Hash pre-computed canonical bytes — hex digest, alg per servitor's
/// edge-registry resolution ("blake3" preferred, "sha256" the recorded
/// fallback).
pub fn journal_hash_bytes(bytes: &[u8], alg: &str) -> Result<String, EvalError> {
    match alg {
        "blake3" => Ok(blake3::hash(bytes).to_hex().to_string()),
        "sha256" => {
            use sha2::{Digest, Sha256};
            Ok(format!("{:x}", Sha256::digest(bytes)))
        }
        other => err(format!("unknown journal hash alg {other:?}")),
    }
}

/// `host.journal.hash_bytes(canonical_bytes(v))` — the journal hash of a
/// data value, computed natively.
pub fn journal_hash(v: &V, alg: &str) -> Result<String, EvalError> {
    let bytes = canonical_data_bytes(v)?;
    journal_hash_bytes(&bytes, alg)
}
```

The effect drive loop needs one more view of a value: a constructor spine
split into its tag and argument list, arguments left unforced because the
protocol decides what to force next. This is how the driver tells a
`Pending` from a `Done` without paying for either's payload:

<a name="chunk-decode-ctor"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#decode-ctor`</sub>

```rust {#decode-ctor}
/// `host.substrate.decode_ctor` — force and split a constructor spine into
/// (tag, unforced args).
pub fn decode_ctor(v: &V) -> Result<(BigUint, Vec<V>), EvalError> {
    let mut cur = bevaluate(v.clone(), 0)?;
    if let Val::Nat(n) = &*cur {
        return Ok((n.to_biguint(), vec![]));
    }
    let mut args = Vec::new();
    loop {
        match &*cur {
            Val::App(f, x) => {
                args.push(x.clone());
                cur = bevaluate(f.clone(), 0)?;
            }
            Val::Nat(n) => {
                args.reverse();
                return Ok((n.to_biguint(), args));
            }
            other => return err(format!("constructor spine head is not a nat: {other:?}")),
        }
    }
}
```

## The seed: a value's permanent name

The third boundary is identity. A pin's id — the name by which `sum`
could be fetched from any node, forever — is BLAKE3-256 over its **seed
serialization** (spec/07-seed-format.md §10): a 40-byte header, a
machine-native atom table, and a bit-packed fragment stream. The port
lives in its own file because it answers to a different reference —
gallowglass's `dev/harness/seed.py` and `bootstrap/pin.py` — and because
its parity story deserves its own telling.

The file holds **two writers over one format**, because a seed answers two
different questions.

- **Preserving** (`save_seed`) answers *what is this heap*. It is the port of
  `seed.py`, and its table dedups cells by *object identity* — Python
  `id()`, here `Rc` pointer identity — so its bytes record the value's
  sharing and reduction state exactly. Lineage-bound state is saved with it:
  a suspension, a snapshot, a memo entry, a cog artifact, a resave. Its
  bytes are frozen (`vectors/frozen/`), and the parity story below is its.
- **Structural-canonical** (`save_canonical_seed`) answers *what is this
  value*. Its table holds one row per distinct row content, so equal values
  serialize alike however each was built: parsed from text, assembled by
  constructors, edited on a canvas, or loaded from a dump. Pin identity —
  the identity of code, rites and pure data — is BLAKE3 over these bytes.
  The spec asks for exactly this ("the same PLAN value always produces the
  same seed bytes", §1.1; identical pins share one fragment, §7.1), and the
  reference VM's own writer keys each cell by its children's keys
  (`sire/boot.sire`, `intern`).

Both write the same format, so the one loader reads either, and so does the
reference VM. The canonical writer is told after Preserving's interning,
under "The canonical writer: identity by content".

Preserving's parity story is the hard part of this chapter, so it goes
first. Two structurally equal values with different internal sharing
serialize to different Preserving bytes. The spec calls the serialization
"deterministic by construction"; for `seed.py` that holds per heap, not
per value, and it is why the differential harness only compares
Preserving seeds of values loaded from the same dump (identical sharing by
construction), never of evaluator-produced normal forms, whose sharing is
an implementation artifact either evaluator is free to vary.

Sharper still: `seed.py` creates a *fresh* `P(1)` cell per law and dedups
it by `id()`, but the `_live` keepalive list meant to hold those objects
is never appended to. Each sibling law's `P(1)` is freed before the next
is made, CPython's allocator hands back the same address, and the "new"
object dedups onto the previous law's table row — while properly *nested*
laws, whose lifetimes overlap, each get a genuine row. The de-facto
canonical encoding is therefore **one `(MkPin 1)` row per law-nesting
depth**: a memory-allocator behavior fossilized into every PinId on the
network. We reproduce it deliberately (`p1_rows` below), because the
parity target is the reference as it runs, not as one wishes it ran; the
fuzz lane caught the two vectors where getting this wrong changes the
bytes (`vectors/v22_seed_law_dedup.json` pins the rule). Both artifacts
are filed upstream-issue candidates — the honest fix is upstream repairing
`_live`. The canonical writer has neither: its one `(MkPin 1)` row is
content like any other.

<a name="chunk-seed-module"></a><sub>[`src/seed.rs`](../../crates/x0k-plan/src/seed.rs) · `#seed-module` · assembles [seed-load-mode](#chunk-seed-load-mode) · [seed-table-entry](#chunk-seed-table-entry) · [bit-writer](#chunk-bit-writer) · [frag-size](#chunk-frag-size) · [intern-nat](#chunk-intern-nat) · [intern](#chunk-intern) · [pin-one-spine](#chunk-pin-one-spine) · [seed-cost-counter](#chunk-seed-cost-counter) · [seed-file](#chunk-seed-file) · [save-seed](#chunk-save-seed) · [content-ids](#chunk-content-ids) · [intern-canonical](#chunk-intern-canonical) · [save-canonical-seed](#chunk-save-canonical-seed) · [pin-id](#chunk-pin-id) · [pin-id-cached](#chunk-pin-id-cached) · [bit-reader](#chunk-bit-reader) · [frag-size-decode](#chunk-frag-size-decode) · [preserve-scope-rows](#chunk-preserve-scope-rows) · [load-seed](#chunk-load-seed)</sub>

```rust {#seed-module file="src/seed.rs"}
//! Seed-format serializer + pin content-addressing.
//!
//! A faithful port of gallowglass's `dev/harness/seed.py` (`save_seed`) and
//! `bootstrap/pin.py` (`compute_pin_id`): serialize a PLAN value to the
//! xocore-tech/PLAN seed format (40-byte header, machine-native atom table,
//! bit-packed fragment stream), then PinId = BLAKE3-256 over those bytes
//! (spec/07-seed-format.md §10).
//!
//! Two writers over the one format. `save_seed` (Preserving) records a
//! heap: its table dedups by OBJECT IDENTITY, so its bytes are
//! sharing-sensitive, and laws share one `(MkPin 1)` row per law-nesting
//! depth — a CPython address-reuse artifact of seed.py's unfilled `_live`
//! list that is now de-facto canonical. Lineage-bound state is saved with
//! it. `save_canonical_seed` (structural-canonical) records a value: one
//! row per distinct row content, so equal values have equal bytes; pin
//! ids are taken over it. Derivation and full story:
//! corpora/x0k/implementation/plan-vm/codec.md.

use crate::eval::{decoded_pin, force, EvalError, PtrHash};
use crate::value::{Val, V};
use num_bigint::BigUint;
use std::collections::HashMap;
use std::rc::Rc;

fn err<T>(msg: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::InvalidInput {
        context: "seed codec",
        detail: msg.into(),
    })
}

/// The most items (holes, atoms and fragments) a seed may hold: the loader
/// refuses a header claiming more.
const MAX_SEED_ITEMS: usize = 1_000_000;

/// A writer's refusal: the value's seed would hold more than
/// `MAX_SEED_ITEMS` items.
fn too_many_items() -> EvalError {
    EvalError::ResourceLimit {
        resource: "seed serialization items",
        limit: MAX_SEED_ITEMS as u64,
    }
}

<<seed-load-mode>>

<<seed-table-entry>>

<<bit-writer>>

<<frag-size>>

<<intern-nat>>

<<intern>>

<<pin-one-spine>>

<<seed-cost-counter>>

<<seed-file>>

<<save-seed>>

<<content-ids>>

<<intern-canonical>>

<<save-canonical-seed>>

<<pin-id>>

<<pin-id-cached>>

<<bit-reader>>

<<frag-size-decode>>

<<preserve-scope-rows>>

<<load-seed>>
```

Seed loading has two purposes with incompatible identity contracts. The
reference-facing path denotes the seed and normalizes the result; the durable
value path reconstructs the graph the seed describes without doing unrelated
evaluation. The public mode makes that choice visible while keeping
normalization as the default.

Preserving's identity promise is deliberately *serializer-relative*:
encode → decode → encode is a byte fixpoint for values **this serializer
emits**, which is exactly what a lineage — save, load, rewind, resume — needs,
and all it claims. Identity across independently built values is the
structural-canonical writer's: equal values have equal canonical bytes, so a
program built along two paths has one pin. What neither writer recovers is
*semantic* equivalence. A hand-assembled constructor redex and the `Pin` or
`Law` it denotes are different values that share bytes in this format, and no
load mode can recover a distinction the format never encoded; deciding that
two programs denote one thing is undecidable in general and meaningless for
suspensions (a pause is bound to one session's history by construction). So
a suspension is saved Preserving, never canonically: canonical bytes merge
equal thunks, and a resumed run would share work its original did not
(`gallowglass-substrate`, Open Questions, "Canonical identity across
independently constructed values").

<a name="chunk-seed-load-mode"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-load-mode`</sub>

```rust {#seed-load-mode}
/// Whether seed loading denotes and normalizes a value or reconstructs its
/// serialized graph. Normalizing remains the reference-compatible default.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SeedLoadMode {
    #[default]
    Normalizing,
    Preserving,
}
```

The table's three row kinds mirror `seed.py`'s `_intern` tuples. A law
never appears as a row itself — it is encoded, at intern time, as the
three-application spine `(((MkPin 1) name) arity) body`, which is why
there is a dedicated one-argument pin-application row but no law row:

<a name="chunk-seed-table-entry"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-table-entry`</sub>

```rust {#seed-table-entry}
/// Table rows mirroring seed.py's `_intern` tuples.
enum Entry {
    Atom(BigUint),
    /// `(MkPin inner)` — 1-arg app with hole 0 as head.
    PinApp(usize),
    App(usize, usize),
}
```

The fragment stream is bit-packed LSB-first. The writer collects bits and
renders bytes at the end; nothing subtle, shown once and moved past:

<a name="chunk-bit-writer"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#bit-writer`</sub>

```rust {#bit-writer}
/// LSB-first bit writer (seed.py `BitWriter`).
struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter { bits: Vec::new() }
    }
    fn write_bit(&mut self, b: bool) {
        self.bits.push(b);
    }
    fn write_bits(&mut self, val: u64, n: u32) {
        for i in 0..n {
            self.write_bit((val >> i) & 1 == 1);
        }
    }
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.bits.len().div_ceil(8)];
        for (i, b) in self.bits.iter().enumerate() {
            if *b {
                let byte_index = i / 8;
                if let Some(byte) = out.get_mut(byte_index) {
                    *byte |= 1 << (i % 8);
                }
            }
        }
        out
    }
}
```

A fragment's argument count is written as a unary size-of-size followed
by the low bits of the size with its high bit implicit — the spec's §4.1
scheme, where zero is the single bit `1`:

<a name="chunk-frag-size"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#frag-size`</sub>

```rust {#frag-size}
/// Fragment size (arg count) per spec/07-seed-format.md §4.1: size-of-size
/// in unary, then the low bits with the high bit implicit.
fn write_frag_size(w: &mut BitWriter, n: u64) {
    if n == 0 {
        w.write_bit(true);
        return;
    }
    let k = 64 - n.leading_zeros(); // bit_length
    for _ in 0..k {
        w.write_bit(false);
    }
    w.write_bit(true);
    for i in 0..k - 1 {
        w.write_bit((n >> i) & 1 == 1);
    }
}
```

### Interning: the traversal that decides the bytes

Both writers intern nat atoms by value, first occurrence wins:

<a name="chunk-intern-nat"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#intern-nat`</sub>

```rust {#intern-nat}
/// A nat's atom row: the existing row for an equal nat, or a new one.
fn intern_nat(n: &BigUint, table: &mut Vec<Entry>, atom_ix: &mut HashMap<BigUint, usize>) -> usize {
    if let Some(i) = atom_ix.get(n) {
        return *i;
    }
    let idx = table.len();
    table.push(Entry::Atom(n.clone()));
    atom_ix.insert(n.clone(), idx);
    idx
}
```

The Preserving writer's interning follows.

Interning walks the value graph and assigns every distinct object a table
row — post-order, children before the cells that reference them. The
reference does this recursively; a seed of a real program is deep, so
this port runs the same traversal on an explicit work stack, with a
combine frame per compound value. The delicate state is exactly the
parity story told above: `refs` dedups by `Rc` pointer, `atom_ix` dedups
nat atoms by value, and `p1_rows` hands each law-nesting depth its one
shared `(MkPin 1)` row. The `refs` memo is also what keeps interning inside
the sharing rule (`x0k:implementation/plan-vm/machine`, "Every walk is
sharing-aware"): each node is interned once however many paths reach it, and
D-035's guard reads three nodes at each node interned:

<a name="chunk-intern"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#intern` · assembles [intern-enter](#chunk-intern-enter) · [intern-combine](#chunk-intern-combine)</sub>

```rust {#intern}
/// Iterative `_intern`: DAG traversal building the deduplicated table.
/// Cells dedup by Rc identity, nat atoms by value (first occurrence wins) —
/// both exactly as in seed.py.
fn intern(root: &V, table: &mut Vec<Entry>) -> Result<(), EvalError> {
    enum W {
        Enter(V),
        /// Intern a bare nat (a law's arity, which is not a child value).
        NatAtom(BigUint),
        MkPin(*const Val),
        MkApp(*const Val),
        /// p1_idx carried from the eagerly-interned fresh `P(1)`.
        MkLaw {
            ptr: *const Val,
            p1_idx: usize,
        },
    }
    let mut refs: HashMap<*const Val, usize, PtrHash> = HashMap::default();
    let mut atom_ix: HashMap<BigUint, usize> = HashMap::new();
    let mut out: Vec<usize> = Vec::new();
    let mut work: Vec<W> = vec![W::Enter(root.clone())];
    // One `(MkPin 1)` row per law-nesting depth — see the module docs: this
    // reproduces the reference implementation's CPython address-reuse
    // artifact (sibling laws' fresh P(1) objects dedup by reused id();
    // nested laws' lifetimes overlap, so each depth gets its own row).
    let mut p1_rows: Vec<usize> = Vec::new();
    let mut law_depth: usize = 0;

    while let Some(w) = work.pop() {
        if work.len() > MAX_SEED_ITEMS || table.len() > MAX_SEED_ITEMS {
            return Err(EvalError::ResourceLimit {
                resource: "seed serialization items",
                limit: MAX_SEED_ITEMS as u64,
            });
        }
        match w {
            <<intern-enter>>
            <<intern-combine>>
        }
    }
    if out.len() != 1 {
        return err(format!("intern: expected 1 root, got {}", out.len()));
    }
    Ok(())
}
```

Entering a value either resolves it (seen before, or an atom) or
schedules a combine frame behind its children. The law branch is the one
that earns its keep: it claims the depth's `(MkPin 1)` row *before*
descending — matching the reference, which allocates the fresh `P(1)`
eagerly — and bumps `law_depth` so laws nested inside the body draw from
the next row down:

<a name="chunk-intern-enter"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#intern-enter`</sub>

```rust {#intern-enter}
W::Enter(v) => {
    let ptr = Rc::as_ptr(&v);
    if let Some(i) = refs.get(&ptr) {
        out.push(*i);
        continue;
    }
    match &*v {
        Val::Nat(n) => {
            let idx = intern_nat(n, table, &mut atom_ix);
            refs.insert(ptr, idx);
            out.push(idx);
        }
        Val::Pin { inner, .. } => {
            work.push(W::MkPin(ptr));
            work.push(W::Enter(inner.clone()));
        }
        Val::App(f, x) => {
            // D-035: the one shape this format cannot write faithfully. See
            // "One shape has no seed" below.
            if is_pin_one_spine(&v) {
                return Err(EvalError::PinOneSpine);
            }
            work.push(W::MkApp(ptr));
            work.push(W::Enter(x.clone()));
            work.push(W::Enter(f.clone())); // fun interned first
        }
        // A hole is machinery, never data: it lives only in a law's
        // environment while `L` fills the slots `B` allocated, and the seed
        // format has no row for it. Refusing explicitly is the contract —
        // the alternative is a catch-all that silently encodes it as
        // something it is not (D-014).
        Val::Hol => {
            return Err(EvalError::InvalidInput {
                context: "seed dump",
                detail: "a hole is not data and cannot be serialized".into(),
            })
        }
        Val::Law { arity, name, body } => {
            // Laws encode as A(A(A(P(1), name), arity), body),
            // with the P(1) row shared per nesting depth (see
            // p1_rows above).
            let p1_idx = if law_depth < p1_rows.len() {
                *p1_rows
                    .get(law_depth)
                    .ok_or(EvalError::InternalInvariant("law-depth row disappeared"))?
            } else {
                let one_idx = intern_nat(&BigUint::from(1u32), table, &mut atom_ix);
                let idx = table.len();
                table.push(Entry::PinApp(one_idx));
                p1_rows.push(idx);
                idx
            };
            law_depth += 1; // children intern inside the law branch
            work.push(W::MkLaw { ptr, p1_idx });
            work.push(W::Enter(body.clone()));
            work.push(W::NatAtom(arity.clone()));
            work.push(W::Enter(name.clone())); // name, arity, body order
        }
    }
}
```

Combine frames pop their children's row indexes off `out` and push the
finished cell. A law's combine emits the three applications of its
encoding in one go and restores `law_depth` on the way out:

<a name="chunk-intern-combine"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#intern-combine`</sub>

```rust {#intern-combine}
W::NatAtom(n) => {
    let idx = intern_nat(&n, table, &mut atom_ix);
    out.push(idx);
}
W::MkPin(ptr) => {
    let inner_idx = out
        .pop()
        .ok_or(EvalError::InternalInvariant("intern Pin underflow"))?;
    let idx = table.len();
    table.push(Entry::PinApp(inner_idx));
    refs.insert(ptr, idx);
    out.push(idx);
}
W::MkApp(ptr) => {
    let arg_idx = out.pop().ok_or(EvalError::InternalInvariant(
        "intern App argument underflow",
    ))?;
    let fun_idx = out.pop().ok_or(EvalError::InternalInvariant(
        "intern App function underflow",
    ))?;
    let idx = table.len();
    table.push(Entry::App(fun_idx, arg_idx));
    refs.insert(ptr, idx);
    out.push(idx);
}
W::MkLaw { ptr, p1_idx } => {
    law_depth = law_depth
        .checked_sub(1)
        .ok_or(EvalError::InternalInvariant("intern law-depth underflow"))?; // the law's children are fully interned
    let body_idx = out
        .pop()
        .ok_or(EvalError::InternalInvariant("intern Law body underflow"))?;
    let arity_idx = out
        .pop()
        .ok_or(EvalError::InternalInvariant("intern Law arity underflow"))?;
    let name_idx = out
        .pop()
        .ok_or(EvalError::InternalInvariant("intern Law name underflow"))?;
    let a1 = table.len();
    table.push(Entry::App(p1_idx, name_idx));
    let a2 = table.len();
    table.push(Entry::App(a1, arity_idx));
    let a3 = table.len();
    table.push(Entry::App(a2, body_idx));
    refs.insert(ptr, a3);
    out.push(a3);
}
```

### One shape has no seed: a `<1>` spine of three arguments

> **Adjudication D-035: ruled, accepted by the operator on 2026-10-03.**

The law's encoding above is a fossil of upstream's reading of `<1>`. There,
the pin `<1>` applied to a name, an arity and a body *builds* a law, so
writing the law `{a n b}` as the spine `(((<1> n) a) b)` is writing the
recipe for it. Under D-001 `<1>` is not an opcode: `(<1> n a b)` refuses
when forced, and laws are built by `<0>(1 a m b)`. The spine and the law are
two different values, and the format writes both as the same bytes. A
program can build the spine (`<1>` is `(<0> 1)`) and hold it unforced, as an
argument, inside a pin, or inside a suspended continuation. Saving
`(0 (<1> 2 3 0))` used to write the bytes of `(0 {3 2 0})`. Those bytes then
loaded as the law, and so did the pin id. The loader cannot tell the two
apart, and it must not try: its law row is the reference's, and every pin id
on the network is taken over it.

So the writer refuses. Interning meets every application node it writes,
and an application whose spine is `<1>` with exactly three arguments is
refused with `EvalError::PinOneSpine`. A spine with more arguments holds
that node as its function, so it is refused when the walk reaches it, and
refused before a byte is written. Sharing does not hide one: a node seen
before was checked the first time. The test is three pointer steps, so the
walk stays linear. `compute_pin_id` and every caller that writes a seed,
including `vm_server`'s `snapshot` and a cell checkpoint, go through
one of the two writers, and both refuse it. A law value is untouched,
because it is a `Val::Law`, not an application. Its bytes, and every pin id
taken over them, do not move. No stored seed needed a scan: a spine saved
before this ruling already became law bytes, which mean the law, so there
is nothing to recover, and the rule only stops new ones.

A spine with one or two arguments is not refused. `(<1> a)` and
`(<1> a b)` have bytes of their own, which no law shares. Preserving load
gives back the value itself as a byte fixpoint, and normalizing load
refuses exactly as `force` does (D-027). The cog cache stores bundles as
full dumps, which write a law and an application as different nodes, so it
needs no rule.

<a name="chunk-pin-one-spine"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#pin-one-spine`</sub>

```rust {#pin-one-spine}
/// D-035: is `v` the application `(((<1> a) b) c)`, a spine headed by the
/// pin `<1>` with exactly three arguments? The seed format writes the law
/// `{b a c}` as exactly these bytes, so this value has no seed of its own.
/// A longer spine holds such a node as its function.
fn is_pin_one_spine(v: &Val) -> bool {
    let Val::App(f, _) = v else { return false };
    let Val::App(g, _) = &**f else { return false };
    let Val::App(h, _) = &**g else { return false };
    matches!(&**h, Val::Pin { inner, .. } if matches!(&**inner, Val::Nat(n) if n.small() == Some(1)))
}
```

### The canonical writer: identity by content

The canonical writer interns in two walks. The first gives every node a
**content id**: bottom-up, a node's id is the id of its *shape* — a nat's
value, or the constructor over its children's ids — so two nodes have
equal ids exactly when they are equal values. Shapes are compared exactly,
through a hash map over the shapes themselves, not through a digest, so no
collision can merge two values. Each node is visited once, keyed by its
address, which keeps the walk inside the sharing rule
(`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware") and
its cost linear in the nodes of the graph:

<a name="chunk-content-ids"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#content-ids`</sub>

```rust {#content-ids}
/// A subtree's content: a nat, or a constructor over its children's
/// content ids. Two nodes have equal shapes exactly when they are equal
/// values.
#[derive(PartialEq, Eq, Hash)]
enum Shape {
    /// A nat that fits a word; a wider one is `Big`.
    Word(u64),
    Big(BigUint),
    Pin(usize),
    App(usize, usize),
    Law(usize, BigUint, usize),
    /// Every hole is one shape; interning refuses it where it meets it.
    Hol,
}

/// Content ids for every node under `root`, keyed by address, and how many
/// distinct ids there are. Equal subtrees get equal ids however the heap
/// shares them. Each node is visited once.
fn content_ids(root: &V) -> Result<(HashMap<*const Val, usize, PtrHash>, usize), EvalError> {
    enum C<'a> {
        Enter(&'a Val),
        Done(&'a Val),
    }
    let mut ids: HashMap<*const Val, usize, PtrHash> = HashMap::default();
    let mut shapes: HashMap<Shape, usize> = HashMap::new();
    let mut work: Vec<C> = vec![C::Enter(root)];
    while let Some(step) = work.pop() {
        match step {
            C::Enter(v) => {
                if ids.contains_key(&std::ptr::from_ref(v)) {
                    continue;
                }
                work.push(C::Done(v));
                match v {
                    Val::Pin { inner, .. } => work.push(C::Enter(inner)),
                    Val::App(f, x) => {
                        work.push(C::Enter(x));
                        work.push(C::Enter(f));
                    }
                    Val::Law { name, body, .. } => {
                        work.push(C::Enter(body));
                        work.push(C::Enter(name));
                    }
                    Val::Nat(_) | Val::Hol => {}
                }
            }
            C::Done(v) => {
                let id_of = |child: &V| {
                    ids.get(&Rc::as_ptr(child))
                        .copied()
                        .ok_or(EvalError::InternalInvariant("content id of an unvisited child"))
                };
                let shape = match v {
                    Val::Nat(n) => match n.small() {
                        Some(word) => Shape::Word(word),
                        None => Shape::Big(n.to_biguint()),
                    },
                    Val::Pin { inner, .. } => Shape::Pin(id_of(inner)?),
                    Val::App(f, x) => Shape::App(id_of(f)?, id_of(x)?),
                    Val::Law { arity, name, body } => {
                        Shape::Law(id_of(name)?, arity.clone(), id_of(body)?)
                    }
                    Val::Hol => Shape::Hol,
                };
                let fresh = shapes.len();
                let id = *shapes.entry(shape).or_insert(fresh);
                // Each distinct shape takes at least one row of the seed.
                if shapes.len() > MAX_SEED_ITEMS {
                    return Err(too_many_items());
                }
                ids.insert(std::ptr::from_ref(v), id);
            }
        }
    }
    Ok((ids, shapes.len()))
}
```

The second walk writes the table in the Preserving writer's order —
post-order, function before argument, a law's `(MkPin 1)` row claimed
before its name, arity and body — with two memos in place of the address
memo. `rows`, from content id to row, lets a node whose content was
interned before reuse its row without descending, so the walk expands each
distinct subtree once. `cells`, from a row's content to the row, makes the
rows themselves unique: a law's `(MkPin 1)` and a value's own pin `<1>` are
one row, and so are equal prefixes of a law's encoding and of an
application. The order is a function of the value alone, because skipping
a subtree whose rows all exist creates no row a full walk would have:

<a name="chunk-intern-canonical"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#intern-canonical`</sub>

```rust {#intern-canonical}
/// A cell row's content: two rows with equal content are one row.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Cell {
    Pin(usize),
    App(usize, usize),
}

/// The canonical `_intern`: one row per distinct row content, in
/// first-visit post-order.
fn intern_canonical(root: &V, table: &mut Vec<Entry>) -> Result<(), EvalError> {
    enum W {
        Enter(V),
        /// Intern a bare nat (a law's arity, which is not a child value).
        NatAtom(BigUint),
        MkPin(usize),
        MkApp(usize),
        MkLaw { id: usize, p1: usize },
    }
    fn cell(key: Cell, table: &mut Vec<Entry>, cells: &mut HashMap<Cell, usize>) -> usize {
        if let Some(row) = cells.get(&key) {
            return *row;
        }
        let row = table.len();
        table.push(match key {
            Cell::Pin(inner) => Entry::PinApp(inner),
            Cell::App(f, x) => Entry::App(f, x),
        });
        cells.insert(key, row);
        row
    }
    fn remember(rows: &mut [Option<usize>], id: usize, row: usize) -> Result<(), EvalError> {
        let slot = rows
            .get_mut(id)
            .ok_or(EvalError::InternalInvariant("canonical intern: content id out of range"))?;
        *slot = Some(row);
        Ok(())
    }
    let (ids, distinct) = content_ids(root)?;
    let id_of = |v: &V| {
        ids.get(&Rc::as_ptr(v))
            .copied()
            .ok_or(EvalError::InternalInvariant("canonical intern: a node without a content id"))
    };
    let pop = |out: &mut Vec<usize>, what: &'static str| out.pop().ok_or(EvalError::InternalInvariant(what));
    let mut rows: Vec<Option<usize>> = vec![None; distinct];
    let mut cells: HashMap<Cell, usize> = HashMap::new();
    let mut atom_ix: HashMap<BigUint, usize> = HashMap::new();
    let mut out: Vec<usize> = Vec::new();
    let mut work: Vec<W> = vec![W::Enter(root.clone())];
    while let Some(w) = work.pop() {
        if table.len() > MAX_SEED_ITEMS {
            return Err(too_many_items());
        }
        match w {
            W::Enter(v) => {
                let id = id_of(&v)?;
                if let Some(row) = rows.get(id).copied().flatten() {
                    out.push(row);
                    continue;
                }
                match &*v {
                    Val::Nat(n) => {
                        let row = intern_nat(n, table, &mut atom_ix);
                        remember(&mut rows, id, row)?;
                        out.push(row);
                    }
                    Val::Pin { inner, .. } => {
                        work.push(W::MkPin(id));
                        work.push(W::Enter(inner.clone()));
                    }
                    Val::App(f, x) => {
                        if is_pin_one_spine(&v) {
                            return Err(EvalError::PinOneSpine);
                        }
                        work.push(W::MkApp(id));
                        work.push(W::Enter(x.clone()));
                        work.push(W::Enter(f.clone()));
                    }
                    // A hole is reduction machinery, never a value (D-014).
                    Val::Hol => {
                        return Err(EvalError::InvalidInput {
                            context: "canonical seed",
                            detail: "a hole is not a value and has no canonical bytes".into(),
                        })
                    }
                    Val::Law { arity, name, body } => {
                        let one = intern_nat(&BigUint::from(1u32), table, &mut atom_ix);
                        let p1 = cell(Cell::Pin(one), table, &mut cells);
                        work.push(W::MkLaw { id, p1 });
                        work.push(W::Enter(body.clone()));
                        work.push(W::NatAtom(arity.clone()));
                        work.push(W::Enter(name.clone()));
                    }
                }
            }
            W::NatAtom(n) => {
                let row = intern_nat(&n, table, &mut atom_ix);
                out.push(row);
            }
            W::MkPin(id) => {
                let inner = pop(&mut out, "canonical intern Pin underflow")?;
                let row = cell(Cell::Pin(inner), table, &mut cells);
                remember(&mut rows, id, row)?;
                out.push(row);
            }
            W::MkApp(id) => {
                let arg = pop(&mut out, "canonical intern App argument underflow")?;
                let fun = pop(&mut out, "canonical intern App function underflow")?;
                let row = cell(Cell::App(fun, arg), table, &mut cells);
                remember(&mut rows, id, row)?;
                out.push(row);
            }
            W::MkLaw { id, p1 } => {
                let body = pop(&mut out, "canonical intern Law body underflow")?;
                let arity = pop(&mut out, "canonical intern Law arity underflow")?;
                let name = pop(&mut out, "canonical intern Law name underflow")?;
                let a1 = cell(Cell::App(p1, name), table, &mut cells);
                let a2 = cell(Cell::App(a1, arity), table, &mut cells);
                let a3 = cell(Cell::App(a2, body), table, &mut cells);
                remember(&mut rows, id, a3)?;
                out.push(a3);
            }
        }
    }
    if out.len() != 1 {
        return err(format!("canonical intern: expected 1 root, got {}", out.len()));
    }
    Ok(())
}
```

The canonical writer lays its table out exactly as the Preserving writer
does (the next section). It refuses a value whose seed would hold more
than `MAX_SEED_ITEMS` items, holes, atoms and fragments together, which is
the loader's bound exactly, so every canonical seed loads here. The bound
counts distinct subtrees, so spelling a subtree twice costs nothing
against it:

<a name="chunk-save-canonical-seed"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#save-canonical-seed`</sub>

```rust {#save-canonical-seed}
/// The structural-canonical writer: seed bytes that depend only on the
/// value, however it shares. Pin ids are taken over these bytes; a
/// suspension is saved with `save_seed`, never here.
pub fn save_canonical_seed(val: &V) -> Result<Vec<u8>, EvalError> {
    SAVE_SEED_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    let mut table: Vec<Entry> = Vec::new();
    intern_canonical(val, &mut table)?;
    let has_pins = table.iter().any(|e| matches!(e, Entry::PinApp(_)));
    if table.len().saturating_add(usize::from(has_pins)) > MAX_SEED_ITEMS {
        return Err(too_many_items());
    }
    write_table(&table)
}
```

### Serialization: from table to bytes

With the table built, serialization is layout. Atoms are classified by
size — byte-sized, word-sized, bignat — each class keeping its
first-interned order, because the scope indexes that the fragment stream
writes are assigned per class in a fixed order (holes, bignats, words,
bytes, then cells) and any reordering moves every downstream reference:

Serializing is also the whole cost of naming a pin, and the jet seam
consults a pin by name. So the walk is counted: the count is what lets a
test state the acceleration contract as a fact about work done — a kernel
compile serializes each pin *once*, not once per application — instead of
as a wall-clock number that a loaded box can talk out of.

<a name="chunk-seed-cost-counter"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-cost-counter`</sub>

```rust {#seed-cost-counter}
thread_local! {
    static SAVE_SEED_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times a seed writer has run on this thread.
pub fn save_seed_calls() -> u64 {
    SAVE_SEED_CALLS.with(|c| c.get())
}

/// Zero the counter, so a measurement can name its own window.
pub fn reset_save_seed_calls() {
    SAVE_SEED_CALLS.with(|c| c.set(0));
}
```

<a name="chunk-save-seed"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#save-seed` · assembles [classify-atoms](#chunk-classify-atoms) · [scope-remap](#chunk-scope-remap) · [seed-header-and-atoms](#chunk-seed-header-and-atoms) · [seed-fragments](#chunk-seed-fragments)</sub>

```rust {#save-seed}
/// `seed.py save_seed`: serialize a PLAN value to seed bytes — the
/// Preserving writer, its rows deduplicated by object identity.
pub fn save_seed(val: &V) -> Result<Vec<u8>, EvalError> {
    SAVE_SEED_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    let mut table: Vec<Entry> = Vec::new();
    intern(val, &mut table)?;
    write_table(&table)
}

/// Lay an interned table out as seed bytes; both writers end here.
fn write_table(table: &[Entry]) -> Result<Vec<u8>, EvalError> {
    let has_pins = table.iter().any(|e| matches!(e, Entry::PinApp(_)));
    let n_holes: u64 = if has_pins { 1 } else { 0 };

    <<classify-atoms>>

    <<scope-remap>>

    <<seed-header-and-atoms>>

    <<seed-fragments>>

    // Pad to an 8-byte boundary.
    while !outb.len().is_multiple_of(8) {
        outb.push(0);
    }
    Ok(outb)
}
```

<a name="chunk-classify-atoms"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#classify-atoms`</sub>

```rust {#classify-atoms}
// Classify atoms by size, preserving first-interned order per class.
let mut byte_atoms: Vec<(usize, &BigUint)> = Vec::new();
let mut word_atoms: Vec<(usize, &BigUint)> = Vec::new();
let mut big_atoms: Vec<(usize, &BigUint)> = Vec::new();
let mut cells: Vec<(usize, &Entry)> = Vec::new();
let word_max = BigUint::from(1u32) << 64u32;
for (i, e) in table.iter().enumerate() {
    match e {
        Entry::Atom(v) => {
            if v <= &BigUint::from(255u32) {
                byte_atoms.push((i, v));
            } else if v < &word_max {
                word_atoms.push((i, v));
            } else {
                big_atoms.push((i, v));
            }
        }
        other => cells.push((i, other)),
    }
}
```

<a name="chunk-scope-remap"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#scope-remap`</sub>

```rust {#scope-remap}
// Old table index → scope index: holes, bignats, words, bytes, cells.
let mut remap: HashMap<usize, u64, PtrHash> = HashMap::default();
let mut scope_idx: u64 = n_holes;
for (old, _) in &big_atoms {
    remap.insert(*old, scope_idx);
    scope_idx = scope_idx
        .checked_add(1)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed scope size",
            value: scope_idx.to_string(),
        })?;
}
for (old, _) in &word_atoms {
    remap.insert(*old, scope_idx);
    scope_idx = scope_idx
        .checked_add(1)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed scope size",
            value: scope_idx.to_string(),
        })?;
}
for (old, _) in &byte_atoms {
    remap.insert(*old, scope_idx);
    scope_idx = scope_idx
        .checked_add(1)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed scope size",
            value: scope_idx.to_string(),
        })?;
}
for (old, _) in &cells {
    remap.insert(*old, scope_idx);
    scope_idx = scope_idx
        .checked_add(1)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed scope size",
            value: scope_idx.to_string(),
        })?;
}
```

The byte layout proper: five little-endian u64 counts, bignat word counts
then 64-bit-limb data, word atoms, byte atoms. Grungy but fixed:

<a name="chunk-seed-header-and-atoms"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-header-and-atoms`</sub>

```rust {#seed-header-and-atoms}
// 40-byte header: 5 x u64 LE.
let mut outb: Vec<u8> = Vec::new();
for count in [
    n_holes,
    u64::try_from(big_atoms.len()).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed bignat count",
        value: big_atoms.len().to_string(),
    })?,
    u64::try_from(word_atoms.len()).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed word count",
        value: word_atoms.len().to_string(),
    })?,
    u64::try_from(byte_atoms.len()).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed byte count",
        value: byte_atoms.len().to_string(),
    })?,
    u64::try_from(cells.len()).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed fragment count",
        value: cells.len().to_string(),
    })?,
] {
    outb.extend_from_slice(&count.to_le_bytes());
}

// Bignat word counts, then bignat data (64-bit LE limbs).
for (_, v) in &big_atoms {
    let word_count = v.bits().div_ceil(64);
    outb.extend_from_slice(&word_count.to_le_bytes());
}
for (_, v) in &big_atoms {
    let bytes = v.to_bytes_le();
    let word_count_u64 = v.bits().div_ceil(64);
    let word_count =
        usize::try_from(word_count_u64).map_err(|_| EvalError::IntegerOutOfRange {
            context: "seed bignat word count",
            value: word_count_u64.to_string(),
        })?;
    let mut padded = bytes;
    let padded_len = word_count
        .checked_mul(8)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed bignat byte count",
            value: word_count.to_string(),
        })?;
    padded.resize(padded_len, 0);
    outb.extend_from_slice(&padded);
}

// Word atoms (u64 LE), then byte atoms.
for (_, v) in &word_atoms {
    let w = u64::try_from(*v)
        .map_err(|_| EvalError::InternalInvariant("word atom classification exceeds u64"))?;
    outb.extend_from_slice(&w.to_le_bytes());
}
for (_, v) in &byte_atoms {
    let word = u64::try_from(*v)
        .map_err(|_| EvalError::InternalInvariant("byte atom classification exceeds u64"))?;
    let b = u8::try_from(word)
        .map_err(|_| EvalError::InternalInvariant("byte atom classification exceeds u8"))?;
    outb.push(b);
}
```

Every cell the interner produced is a one-argument application, so each
fragment is size `1`, a flat head reference, and the argument as a
one-leaf tree. The reference width grows as cells enter scope, and the
reference computes it with floating-point `log2` — so this port does too,
rather than risk a rounding disagreement at the exact widths where
`ceil(log2(n))` sits on an integer:

<a name="chunk-seed-fragments"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-fragments`</sub>

```rust {#seed-fragments}
// Fragment bitstream. All cells are 1-arg apps: size=1, flat head ref,
// then the arg as a leaf tree (1-bit size-0 prefix + ref).
let mut writer = BitWriter::new();
let atom_count = big_atoms
    .len()
    .checked_add(word_atoms.len())
    .and_then(|n| n.checked_add(byte_atoms.len()))
    .ok_or_else(|| EvalError::IntegerOutOfRange {
        context: "seed atom count",
        value: "usize addition overflow".into(),
    })?;
let atom_count = u64::try_from(atom_count).map_err(|_| EvalError::IntegerOutOfRange {
    context: "seed atom count",
    value: atom_count.to_string(),
})?;
let mut current_scope_size =
    n_holes
        .checked_add(atom_count)
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed initial scope size",
            value: atom_count.to_string(),
        })?;
for (_, entry) in &cells {
    // seed.py: max(1, ceil(log2(size))) when size > 1, else 0 — computed
    // in f64 exactly as Python does.
    let ref_width: u32 = if current_scope_size > 1 {
        ((current_scope_size as f64).log2().ceil() as u32).max(1)
    } else {
        0
    };
    let (head_scope, arg_scope) = match entry {
        Entry::App(f, x) => (
            *remap
                .get(f)
                .ok_or(EvalError::InternalInvariant("App head not remapped"))?,
            *remap
                .get(x)
                .ok_or(EvalError::InternalInvariant("App argument not remapped"))?,
        ),
        Entry::PinApp(inner) => (
            0,
            *remap
                .get(inner)
                .ok_or(EvalError::InternalInvariant("Pin argument not remapped"))?,
        ), // head = hole 0 (MkPin)
        Entry::Atom(_) => return Err(EvalError::InternalInvariant("atom classified as cell")),
    };
    write_frag_size(&mut writer, 1);
    writer.write_bits(head_scope, ref_width);
    writer.write_bit(true); // leaf size prefix for the arg
    writer.write_bits(arg_scope, ref_width);
    current_scope_size =
        current_scope_size
            .checked_add(1)
            .ok_or_else(|| EvalError::IntegerOutOfRange {
                context: "seed fragment scope size",
                value: current_scope_size.to_string(),
            })?;
}
outb.extend_from_slice(&writer.to_bytes());
```

The name itself is one hash away, over the canonical writer's bytes, so a
value has one name however it was built. The Python reference hashes
`seed.py`'s identity bytes and falls back to SHA-256 when the `blake3`
package is missing; this port names values by content and has no fallback
to fall into:

<a name="chunk-pin-id"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#pin-id`</sub>

```rust {#pin-id}
/// PinId = BLAKE3-256 hex digest of the value's structural-canonical seed
/// (spec/07-seed-format.md §10). Equal values have equal ids.
pub fn compute_pin_id(val: &V) -> Result<String, EvalError> {
    Ok(seed_pin_id(&save_canonical_seed(val)?))
}

/// The pin id that structural-canonical seed `bytes` name: what
/// `compute_pin_id` returns for the value `save_canonical_seed` wrote them
/// from.
pub fn seed_pin_id(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
```

A caller that keeps a value's canonical seed as well as its name, as a
REPL form's message does, writes the seed once and names it with
`seed_pin_id`; writing it a second time through `compute_pin_id` would
walk the whole value again for bytes it already holds.

`compute_pin_id` derives; `pin_id` *remembers*. The jet seam asks a pin
for its name on every saturated application, and the derivation above is
a whole-subgraph walk, so asking it twice of the same node is pure loss —
the graph is immutable, and the second answer is the first. The memo
lives in the pin node itself (`x0k:implementation/plan-vm/machine`), which
is why this takes a `&V` and hands back a borrow of the cell rather than
a fresh `String`: on the hot path the caller wants to compare, not to own.

"Immutable" is a contract as well as a fact about today's engine. The
substrate decision has reduction update nodes in place, and a pin's
interior can share nodes with the rest of the heap: `S0` wraps a weak-head
value whose arguments may be referenced elsewhere. So the claim has to hold
against an engine that writes results into shared nodes. Adjudication
D-022, which the operator accepted on 2026-09-26, is how it holds (the
contract chapter's "Identity under update"). The seed codec takes identity
over the **constructed** form. An update records a node's result beside its
constructor fields rather than over them. Every reader in this file reads
the constructor fields alone: `intern`, `content_ids`, both writers,
`compute_pin_id`, and this memo. Under an engine that passes the identity vectors `i01`–`i03`,
the memo is sound for the life of the node.

<a name="chunk-pin-id-cached"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#pin-id-cached`</sub>

```rust {#pin-id-cached}
/// The pin's content identity, derived once and kept on the node.
/// Errors only where `compute_pin_id` does, and only on the first ask.
pub fn pin_id(val: &V) -> Result<&str, EvalError> {
    let Val::Pin { id, .. } = &**val else {
        return err("pin_id: not a pin");
    };
    if let Some(known) = id.get() {
        return Ok(known);
    }
    let derived = compute_pin_id(val)?;
    Ok(id.get_or_init(|| derived))
}
```

### Loading: two meanings at one byte boundary

Loading inverts the layout, but the layout alone does not choose whether to
evaluate. The fragment stream does not encode pins and laws as themselves — it
encodes *applications of their constructors*:
hole 0 is `P(0)`, the pin constructor, so a pin crosses as `(P(0) inner)`;
a law crosses as `(((MkPin 1) name) arity) body`, an application of
`P(1)`, the law constructor. What the scope walk reconstructs is a
constructor template. Normalizing mode evaluates that template, and when the
evaluation fails the load fails with it: the caller gets the evaluation's own
typed error, never a value. The reference's `seed.py` falls back to the raw
template instead, and this tier did the same until 2026-09-26. That fallback
handed back a value no evaluation produced, whose shape was the loader's
choice rather than the seed's meaning: legacy kept its templates' pins as
`(P(0) x)` applications while this loader kept built `Pin` nodes, so the two
loaders disagreed on exactly the seeds that meant nothing. Adjudication D-027,
accepted by the operator on 2026-09-26, rules that such a load is an error, and
the contract chapter's clause S6 holds it. Preserving mode
instead recognizes only the saver-planted constructor rows while it replays the
scope. It allocates the semantic `Pin` or `Law` at that row and leaves every
other application unreduced. In both modes the `Pin` is built with
`decoded_pin`, so a pin constructor applied to a redex refuses the load
(D-034) before any evaluation runs.

Which evaluator finishes the load is not a free choice. Legacy upstream was
inconsistent about it: `seed.py` reached for `plan.evaluate`, but on
`(P(66) ("Law" a n b))` — a BPLAN dispatch redex a fuzzer will happily
put at a seed's root — `plan.evaluate` took the `_b_law` path (arity
+1) while the legacy `bevaluate` applied a no-+1 intercept, and the two
produced different laws. This tier has exactly one evaluator by decision,
so `load_seed` here finishes with `force`, and what loading a seed means is
what `force` means. On that redex `force` now agrees with `plan.evaluate`,
`Plan.hs` and reaver: adjudication D-028 removed the intercept this
evaluator had ported from `bevaluate`, so the law carries the `+1`.

Preservation cannot be a second evaluator. Evaluation recursively rebuilds
normal children and thereby changes the `Rc` graph whose identities determine
future seed rows. We instead remember what each scope row encoded. A reference
always clones the value already stored at that row; a pin constructor is
recognized only when its head is hole zero; and a law is recognized only at
the final row of the serialized three-application constructor spine:

<a name="chunk-preserve-scope-rows"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#preserve-scope-rows`</sub>

```rust {#preserve-scope-rows}
#[derive(Clone, Copy, Debug)]
enum ScopeRow {
    PinConstructor,
    Atom,
    Pin { inner: usize },
    App { fun: usize, arg: usize },
    Opaque,
}

fn preserving_law(scope: &[V], rows: &[ScopeRow], head: usize, body: usize) -> Option<V> {
    let ScopeRow::App {
        fun: name_app,
        arg: arity,
    } = *rows.get(head)?
    else {
        return None;
    };
    let ScopeRow::App {
        fun: pin_one,
        arg: name,
    } = *rows.get(name_app)?
    else {
        return None;
    };
    let ScopeRow::Pin { inner: one } = *rows.get(pin_one)? else {
        return None;
    };
    if !matches!(scope.get(one).map(|v| &**v), Some(Val::Nat(n)) if n == &BigUint::from(1u32)) {
        return None;
    }
    let Val::Nat(arity) = &**scope.get(arity)? else {
        return None;
    };
    Some(crate::value::law(
        arity.to_biguint(),
        scope.get(name)?.clone(),
        scope.get(body)?.clone(),
    ))
}
```

The same bytes represent a hand-built constructor redex and its semantic
constructor value, so the codec cannot recover that pre-serialization
distinction. This mode preserves every distinction the format does carry:
scope-row sharing, constructor state, and all unrelated redexes.

That last clause is what makes the mode load-bearing rather than a nicety,
and the compile bundle is the case that shows it. `split_bundle` above
unpacks `A(A(entry, reify), kroot)`, where `entry` is a law of arity one —
so the bundle *is* a saturated application, a redex by construction.
Normalizing mode cannot reduce only the constructor spines the saver
planted; evaluation is not selective, so it fires the bundle too and hands
back what the program computed instead of the program. Nothing in the bytes
is wrong when this happens: the seed carries every arity exactly, and the
preserving load of the same bytes returns the bundle structurally unchanged.

Long enough to matter, that reduction was read as corruption. The 2026-07-19
report against `Servitor.Methodology/build_then_express` named it law-arity
mangling, because the only symptom in reach was `split_bundle` refusing an
inner node that had ceased to be an `App`. Across the eight pinned cog
artifacts the normalizing load changes the value in all eight, and exactly
that one refuses; the other seven still destructure as a bundle, with an
`entry` that is no longer the entry. The loud failure was the lucky one, and
mistaking it for the whole defect is what let a byte-level theory stand for
three weeks over a mode-level cause. The regression vector is
`vectors/ours/seed_arity_bundle.json`, pinned by the contract chapter's
clause S5.

Reading bits is the writer run backwards:

<a name="chunk-bit-reader"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#bit-reader`</sub>

```rust {#bit-reader}
/// LSB-first bit reader (seed.py `BitReader`).
struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, bit_pos: 0 }
    }
    fn read_bit(&mut self) -> Result<u64, EvalError> {
        let byte_idx = self.bit_pos / 8;
        if byte_idx >= self.data.len() {
            return err("BitReader: past end of data");
        }
        let byte = self.data.get(byte_idx).ok_or_else(|| EvalError::InvalidInput {
            context: "seed bitstream",
            detail: "byte index out of range".into(),
        })?;
        let bit = (byte >> (self.bit_pos % 8)) & 1;
        self.bit_pos = self
            .bit_pos
            .checked_add(1)
            .ok_or_else(|| EvalError::IntegerOutOfRange {
                context: "seed bit position",
                value: self.bit_pos.to_string(),
            })?;
        Ok(u64::from(bit))
    }
    fn read_bits(&mut self, n: u32) -> Result<u64, EvalError> {
        if n > 64 {
            return Err(EvalError::ResourceLimit {
                resource: "seed reference bit width",
                limit: 64,
            });
        }
        let mut result = 0u64;
        for i in 0..n {
            result |= self.read_bit()? << i;
        }
        Ok(result)
    }

    fn unread_bits_are_zero(&self) -> bool {
        let total_bits = match self.data.len().checked_mul(8) {
            Some(bits) => bits,
            None => return false,
        };
        (self.bit_pos..total_bits).all(|bit_pos| {
            self.data
                .get(bit_pos / 8)
                .map(|byte| (byte >> (bit_pos % 8)) & 1 == 0)
                .unwrap_or(false)
        })
    }
}
```

<a name="chunk-frag-size-decode"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#frag-size-decode`</sub>

```rust {#frag-size-decode}
/// Inverse of `write_frag_size`: unary size-of-size, then the low bits
/// with the high bit implicit. A size-of-size past 63 cannot come from
/// the writer (sizes are u64) — hostile bytes, refused before the shift
/// they would overflow.
fn decode_frag_size(reader: &mut BitReader) -> Result<u64, EvalError> {
    let mut k = 0u32;
    while reader.read_bit()? == 0 {
        k += 1;
        if k > 63 {
            return err("seed fragment size-of-size exceeds u64");
        }
    }
    if k == 0 {
        return Ok(0);
    }
    if k == 1 {
        return Ok(1);
    }
    let low_bits = reader.read_bits(k - 1)?;
    Ok((1 << (k - 1)) | low_bits)
}
```

The loader itself walks the five scope sections in order and then replays
the fragment stream, growing the scope one value per fragment. The
reference width is recomputed per fragment from the scope size with the
same floating-point `log2` the saver uses — the two must agree bit-for-bit
at every scope size or the stream desynchronizes silently:

<a name="chunk-load-seed"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#load-seed` · assembles [load-scope-sections](#chunk-load-scope-sections) · [load-fragments](#chunk-load-fragments)</sub>

```rust {#load-seed}
/// Reference-compatible seed load: normalize the decoded constructor template.
///
/// Normalization is evaluation, so this is identity only on values that are
/// already normal forms. A saved value containing a live redex — a compile
/// bundle, whose head law is saturated by construction — loads back as that
/// redex's *result*, with no error to mark the substitution. Durable-value
/// callers want [`SeedLoadMode::Preserving`].
///
/// A template whose evaluation fails does not load: the answer is the
/// evaluation's own [`EvalError`], never the raw template (adjudication
/// D-027).
pub fn load_seed(data: &[u8]) -> Result<V, EvalError> {
    load_seed_with_mode(data, SeedLoadMode::default())
}

/// Deserialize seed bytes under an explicit identity contract.
pub fn load_seed_with_mode(data: &[u8], mode: SeedLoadMode) -> Result<V, EvalError> {
    use crate::value::{app, nat_big, nat_u, pin};
    if data.len() < 40 {
        return err(format!(
            "seed too short: {} bytes (need at least 40)",
            data.len()
        ));
    }
    if !data.len().is_multiple_of(8) {
        return err("seed length is not padded to an 8-byte boundary");
    }
    let mut counts = [0u64; 5];
    for (i, c) in counts.iter_mut().enumerate() {
        let start = i.checked_mul(8).ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed header offset",
            value: i.to_string(),
        })?;
        let end = start.checked_add(8).ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed header offset",
            value: start.to_string(),
        })?;
        let bytes = data.get(start..end).ok_or_else(|| EvalError::InvalidInput {
            context: "seed header",
            detail: format!("field {i} truncated"),
        })?;
        let array: [u8; 8] = bytes.try_into().map_err(|_| {
            EvalError::InternalInvariant("eight-byte seed header slice changed length")
        })?;
        *c = u64::from_le_bytes(array);
    }
    let [n_holes, n_bigs, n_words, n_bytes, n_frags] = counts;
    let count_values = [n_holes, n_bigs, n_words, n_bytes, n_frags];
    let mut total_items = 0usize;
    for (index, count) in count_values.into_iter().enumerate() {
        let count = usize::try_from(count).map_err(|_| EvalError::IntegerOutOfRange {
            context: "seed item count",
            value: count.to_string(),
        })?;
        total_items = total_items
            .checked_add(count)
            .ok_or_else(|| EvalError::IntegerOutOfRange {
                context: "seed total item count",
                value: format!("overflow at header field {index}"),
            })?;
    }
    if total_items > MAX_SEED_ITEMS {
        return Err(EvalError::ResourceLimit {
            resource: "seed items",
            limit: MAX_SEED_ITEMS as u64,
        });
    }
    let n_holes = usize::try_from(n_holes).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed hole count",
        value: n_holes.to_string(),
    })?;
    let n_bigs = usize::try_from(n_bigs).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed bignat count",
        value: n_bigs.to_string(),
    })?;
    let n_words = usize::try_from(n_words).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed word count",
        value: n_words.to_string(),
    })?;
    let n_bytes = usize::try_from(n_bytes).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed byte count",
        value: n_bytes.to_string(),
    })?;
    let n_frags = usize::try_from(n_frags).map_err(|_| EvalError::IntegerOutOfRange {
        context: "seed fragment count",
        value: n_frags.to_string(),
    })?;
    let mut offset = 40usize;
    let take = |offset: &mut usize, n: usize| -> Result<&[u8], EvalError> {
        let end = offset.checked_add(n).ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed byte offset",
            value: format!("{offset} + {n}"),
        })?;
        let s = data
            .get(*offset..end)
            .ok_or_else(|| EvalError::InvalidInput {
                context: "seed codec",
                detail: format!("truncated while taking {n} bytes at {offset}"),
            })?;
        *offset = end;
        Ok(s)
    };
    let mut scope: Vec<V> = Vec::with_capacity(total_items);
    let mut scope_rows: Vec<ScopeRow> = Vec::with_capacity(total_items);
    <<load-scope-sections>>
    <<load-fragments>>
    let template = scope
        .last()
        .cloned()
        .ok_or_else(|| EvalError::InvalidInput {
            context: "seed codec",
            detail: "empty seed: no values".into(),
        })?;
    match mode {
        // D-027: a load whose evaluation fails IS that failure, typed.
        SeedLoadMode::Normalizing => force(template),
        SeedLoadMode::Preserving => Ok(template),
    }
}
```

<a name="chunk-load-scope-sections"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#load-scope-sections`</sub>

```rust {#load-scope-sections}
for index in 0..n_holes {
    scope.push(pin(nat_u(0)));
    scope_rows.push(if index == 0 {
        ScopeRow::PinConstructor
    } else {
        ScopeRow::Opaque
    });
}
let size_table_len = n_bigs.checked_mul(8).ok_or_else(|| EvalError::IntegerOutOfRange {
    context: "seed bignat-size table",
    value: n_bigs.to_string(),
})?;
if data.len().saturating_sub(offset) < size_table_len {
    return err("seed truncated in bignat-size table");
}
let mut big_sizes = Vec::with_capacity(n_bigs);
for _ in 0..n_bigs {
    let bytes: [u8; 8] = take(&mut offset, 8)?.try_into().map_err(|_| {
        EvalError::InternalInvariant("eight-byte bignat-size slice changed length")
    })?;
    let sz = u64::from_le_bytes(bytes);
    big_sizes.push(sz);
}
for sz in big_sizes {
    // A hostile word count can overflow the byte multiply; refuse
    // rather than wrap (the take below would then lie about bounds).
    let nbytes = usize::try_from(sz)
        .ok()
        .and_then(|s| s.checked_mul(8))
        .ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "seed bignat word count",
            value: sz.to_string(),
        })?;
    let limbs = take(&mut offset, nbytes)?;
    scope.push(nat_big(BigUint::from_bytes_le(limbs)));
    scope_rows.push(ScopeRow::Atom);
}
for _ in 0..n_words {
    let bytes: [u8; 8] = take(&mut offset, 8)?
        .try_into()
        .map_err(|_| EvalError::InternalInvariant("eight-byte word slice changed length"))?;
    let w = u64::from_le_bytes(bytes);
    scope.push(nat_big(BigUint::from(w)));
    scope_rows.push(ScopeRow::Atom);
}
for _ in 0..n_bytes {
    let byte = take(&mut offset, 1)?
        .first()
        .copied()
        .ok_or(EvalError::InternalInvariant("one-byte atom slice is empty"))?;
    scope.push(nat_u(u64::from(byte)));
    scope_rows.push(ScopeRow::Atom);
}
let fragment_bytes = data.get(offset..).ok_or_else(|| EvalError::InvalidInput {
    context: "seed fragment stream",
    detail: "offset exceeds input".into(),
})?;
let mut reader = BitReader::new(fragment_bytes);
```

A size-0 fragment is a reference copy; anything larger is a head
reference followed by that many leaf-tree arguments, each prefixed by the
one-bit leaf marker its writer emitted:

<a name="chunk-load-fragments"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#load-fragments`</sub>

```rust {#load-fragments}
for _ in 0..n_frags {
    let size = decode_frag_size(&mut reader)?;
    if size > MAX_SEED_ITEMS as u64 {
        return Err(EvalError::ResourceLimit {
            resource: "seed fragment arguments",
            limit: MAX_SEED_ITEMS as u64,
        });
    }
    let scope_len = scope.len();
    let ref_width: u32 = if scope_len <= 1 {
        0
    } else {
        usize::BITS - (scope_len - 1).leading_zeros()
    };
    let read_ref = |reader: &mut BitReader| -> Result<usize, EvalError> {
        let r = if ref_width == 0 {
            0
        } else {
            reader.read_bits(ref_width)?
        };
        usize::try_from(r).map_err(|_| EvalError::IntegerOutOfRange {
            context: "seed scope reference",
            value: r.to_string(),
        })
    };
    if size == 0 {
        let r = read_ref(&mut reader)?;
        let v = scope
            .get(r)
            .cloned()
            .ok_or_else(|| EvalError::InvalidInput {
                context: "seed scope reference",
                detail: format!("ref {r} out of scope"),
            })?;
        scope.push(v);
        let row = scope_rows
            .get(r)
            .copied()
            .ok_or(EvalError::InternalInvariant(
                "seed scope provenance missing",
            ))?;
        scope_rows.push(row);
    } else {
        let h = read_ref(&mut reader)?;
        let head = scope
            .get(h)
            .cloned()
            .ok_or_else(|| EvalError::InvalidInput {
                context: "seed head reference",
                detail: format!("ref {h} out of scope"),
            })?;
        let mut result = head;
        let mut result_row = ScopeRow::Opaque;
        for position in 0..size {
            let leaf_prefix = reader.read_bit()?;
            if leaf_prefix != 1 {
                return err("non-canonical nested fragment argument");
            }
            let a = read_ref(&mut reader)?;
            let arg = scope
                .get(a)
                .cloned()
                .ok_or_else(|| EvalError::InvalidInput {
                    context: "seed argument reference",
                    detail: format!("ref {a} out of scope"),
                })?;
            // Constructor rows are recognized STRUCTURALLY in both modes.
            //
            // They used to be recognized only under `Preserving`, leaving
            // `Normalizing` to get its pins and laws by *evaluating*
            // `(P(0) inner)` and `(P(1) name arity body)` templates. That
            // delegated the seed format's meaning to the evaluator's reading
            // of `<0>` and `<1>` — the legacy calling convention — so a
            // spec-conformant evaluator could no longer load a legacy seed.
            // The bytes are untouched, and must be: pin ids are BLAKE3 over
            // exactly these bytes, and servitor's journals commit to them.
            // The law row is the spine `(<1> name arity body)`, which under
            // D-001 is a different value, so the writer refuses that spine
            // and this row means the law alone (adjudication D-035).
            if size == 1 {
                if h == 0 && matches!(scope_rows.get(h), Some(ScopeRow::PinConstructor)) {
                    result = decoded_pin(arg)?;
                    result_row = ScopeRow::Pin { inner: a };
                } else if let Some(value) = preserving_law(&scope, &scope_rows, h, a) {
                    result = value;
                    result_row = ScopeRow::Opaque;
                } else {
                    result = app(result, arg);
                    result_row = ScopeRow::App { fun: h, arg: a };
                }
            } else {
                result = app(result, arg);
                if size == 1 && position == 0 {
                    result_row = ScopeRow::App { fun: h, arg: a };
                }
            }
        }
        scope.push(result);
        scope_rows.push(result_row);
    }
}
if !reader.unread_bits_are_zero() {
    return err("non-zero trailing seed padding");
}
```

Mode makes the two valid claims explicit. A normalizing self round-trip is not
a byte invariant: evaluation rebuilds the graph with its own sharing. Its
claim remains cross-lane agreement, and every existing differential vector
continues through that default. A preserving self round-trip is a byte
fixpoint for seeds emitted by this serializer. That stronger ours-only claim
is what detects a copied shared subtree or a wrongly fresh per-law pin row.

### A seed file: one file, or its parts in order

A seed a cell ships is committed to git, and git keeps no blob over 1 MB
(the guard's `blob-size`). So a seed past `SEED_PART_BYTES` is written as
parts: the file under its own name holds the first part, and `<name>.1`,
`<name>.2`, … hold the rest, in order, each no larger. The parts joined are
the seed's bytes, so its pin, its hash and what loads from it are unchanged.
`read_seed_file` is the one reader every host loads a seed file through, and
`tools/cell-seed` is the one writer: it writes the parts and removes any that
a shorter seed no longer has. A seed under the limit is one file, as before.
Beside every seed it writes, the writer also writes `<name>.parts`: the
number of parts, a decimal and a newline, "1" included. It is the one file
that changes whenever the number of parts does, also when a seed at exactly
`SEED_PART_BYTES` gains a part and its first part stays as it was, so a
build that embeds a seed reads it to know how many parts to take
(`x0k:implementation/platform/seed-embed`, `include_seed!`), and rebuilds
when it changes.

Anything that moves a seed takes every part. `seed_files` names a seed's
files, and `copy_seed_file` is the one copier: a copy reads back as its
source, with any part an earlier copy left at the destination removed, and
its count beside it, `<to>.parts`, written from the parts it copied, so a
copy is laid out as its writer would lay it out.
Parts lie beside the file a seed path names. Through a link (a cell's
per-file link to a shared program), they lie beside the link's target, where
the writer put them.

<a name="chunk-seed-file"></a><sub>[`src/codec.rs`](../../crates/x0k-plan/src/codec.rs) · `#seed-file`</sub>

```rust {#seed-file}
/// The most bytes one file of a seed holds: past it, a seed is written as
/// parts. It leaves room under the guard's 90% warning on a 1 MB blob.
pub const SEED_PART_BYTES: usize = 900 * 1024;

/// The files the seed at `path` is kept in: the file, then each part
/// `<path>.1`, `<path>.2`, … in order, up to the first number with no
/// part. A part lies beside the file the path names: through a link, beside
/// the link's target, where the seed's writer put it.
pub fn seed_files(path: &std::path::Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let real = std::fs::canonicalize(path)?;
    let mut files = vec![path.to_path_buf()];
    for part in 1.. {
        let named = seed_part_path(&real, part);
        match std::fs::metadata(&named) {
            Ok(_) => files.push(named),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        }
    }
    Ok(files)
}

/// The bytes of the seed file at `path`: its files ([`seed_files`]),
/// joined in order.
pub fn read_seed_file(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for file in seed_files(path)? {
        bytes.extend(std::fs::read(file)?);
    }
    Ok(bytes)
}

/// Copy the seed at `from` to `to`: its file and each of its parts, as
/// `<to>.1`, `<to>.2`, …, with any part an earlier copy left at `to` beyond
/// them removed, so `to` reads back as the seed at `from`, and its count,
/// `<to>.parts` ([`seed_count_path`]), the number of parts copied.
pub fn copy_seed_file(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    let files = seed_files(from)?;
    for (part, file) in files.iter().enumerate() {
        std::fs::copy(file, seed_part_path(to, part))?;
    }
    for part in files.len().. {
        match std::fs::remove_file(seed_part_path(to, part)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        }
    }
    std::fs::write(seed_count_path(to), format!("{}\n", files.len()))
}

/// The file beside the seed at `path` that holds its number of parts, a
/// decimal and a newline: `<path>.parts`.
pub fn seed_count_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".parts");
    std::path::PathBuf::from(name)
}

/// The file part `part` of the seed at `path` is kept in: the path itself
/// for part 0, else `<path>.<part>`.
pub fn seed_part_path(path: &std::path::Path, part: usize) -> std::path::PathBuf {
    if part == 0 {
        return path.to_path_buf();
    }
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{part}"));
    std::path::PathBuf::from(name)
}

#[cfg(test)]
mod seed_file_tests {
    use super::*;

    #[test]
    fn a_seed_file_is_its_file_and_its_parts_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cell.seed");
        std::fs::write(&path, b"one").unwrap();
        assert_eq!(read_seed_file(&path).unwrap(), b"one", "a seed under the limit is one file");
        std::fs::write(dir.path().join("cell.seed.1"), b"two").unwrap();
        std::fs::write(dir.path().join("cell.seed.2"), b"three").unwrap();
        std::fs::write(dir.path().join("cell.seed.4"), b"stray").unwrap();
        assert_eq!(read_seed_file(&path).unwrap(), b"onetwothree", "parts follow in order, up to the first missing number");
        assert!(read_seed_file(&dir.path().join("absent.seed")).is_err());
    }

    #[test]
    fn a_seed_reached_through_a_link_reads_its_parts_beside_the_links_target() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("shared.seed"), b"one").unwrap();
        std::fs::write(home.join("shared.seed.1"), b"two").unwrap();
        let link = dir.path().join("shared.seed");
        std::os::unix::fs::symlink(home.join("shared.seed"), &link).unwrap();
        assert_eq!(read_seed_file(&link).unwrap(), b"onetwo", "parts beside the link's target, as its writer put them");
    }

    #[test]
    fn a_copied_seed_reads_back_as_its_source_with_every_part_and_no_stale_one() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("cell.seed");
        std::fs::write(&from, b"one").unwrap();
        std::fs::write(dir.path().join("cell.seed.1"), b"two").unwrap();
        let to = dir.path().join("copied.seed");
        std::fs::write(&to, b"old").unwrap();
        for stale in 1..=3 {
            std::fs::write(dir.path().join(format!("copied.seed.{stale}")), b"stale").unwrap();
        }
        copy_seed_file(&from, &to).unwrap();
        assert_eq!(read_seed_file(&to).unwrap(), b"onetwo", "every part copied, no earlier copy's part left");
        assert!(!dir.path().join("copied.seed.2").exists() && !dir.path().join("copied.seed.3").exists());
    }

    #[test]
    fn a_copied_seed_carries_its_count_of_parts() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("cell.seed");
        std::fs::write(&from, b"one").unwrap();
        std::fs::write(dir.path().join("cell.seed.1"), b"two").unwrap();
        std::fs::write(dir.path().join("cell.seed.parts"), b"2\n").unwrap();
        let to = dir.path().join("copied.seed");
        copy_seed_file(&from, &to).unwrap();
        assert_eq!(std::fs::read(dir.path().join("copied.seed.parts")).unwrap(), b"2\n", "the count beside the copy");

        std::fs::remove_file(dir.path().join("cell.seed.1")).unwrap();
        std::fs::write(dir.path().join("cell.seed.parts"), b"1\n").unwrap();
        copy_seed_file(&from, &to).unwrap();
        assert_eq!(std::fs::read(dir.path().join("copied.seed.parts")).unwrap(), b"1\n", "a copy of fewer parts counts them");
        assert_eq!(seed_count_path(&to), dir.path().join("copied.seed.parts"));
    }
}
```

## What holds this chapter to the truth

Nothing here is trusted on inspection. The differential harness drives
every vector and every seeded fuzz case through both lanes and asserts,
per effect boundary and per normal form, that `canonical_data_bytes`
matches servitor's real `canonical_bytes` byte-for-byte and that the
natively-computed journal hash equals the oracle's `hash_bytes` under
the alg its checkout resolves, and that
`save_seed` + `compute_pin_id` match the real `save_seed` + `seed.py`
pin hashing on values reconstructed from the same dump. The two rules a
reader is most likely to disbelieve — sharing-sensitivity and the
per-depth `(MkPin 1)` row — are each pinned by a regression vector that
fails loudly if the port drifts toward the "obviously correct" behavior.
The preserving corpus is deliberately ours-only: the reference evaluator has
no preserving mode, so those vectors assert the Rust codec's byte-fixpoint
contract without weakening or extending the parity lane.

One question stays open. Which parts of the journal encoding are
*specification* and which are implementation accident is exactly the
`gallowglass-substrate` open question about what byte-compatibility
vectors may pin; the `_live` dedup artifact is the sharpest known case,
and its upstream resolution will decide whether these bytes are frozen
history or a migration.
