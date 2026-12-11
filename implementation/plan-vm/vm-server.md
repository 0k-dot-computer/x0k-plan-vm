# vm_server: the protocol a host drives the VM by

```turtle folio:document
implementation:plan-vm\/vm-server a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The vm_server line protocol a host in any language drives the VM by: its verbs, the versioned handshake, typed failures, and the memo of pure reductions." ;
    x0k:concerns "plan", "protocol", "versioning", "evaluator", "interfaces" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/codec,
        implementation:plan-vm\/contract,
        implementation:plan-vm\/vm-host ;
    x0k:constrainedBy architecture:plan-vm-public-surface,
        architecture:graded-introspection ;
    x0k:motivatedBy intent:c1b825ba-a68f-42cf-b1a9-19acea01741e,
        intent:40d08caf-b49f-44aa-b438-5b78bf7fe820,
        intent:7c11a4f1-6ce0-43d4-a22f-3539ed61d590 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/protocol.rs" .
```

`vm_server` is the VM as a process. A host in any language starts it,
writes one request per line to its standard input, and reads one answer
per line from its standard output. `x0k:architecture/plan-vm-public-surface`
makes this line protocol one of the two interfaces the runtime promises,
versioned, and says two things it must carry: a **handshake** that tells a
client what it is talking to, so a stale binary cannot silently answer for
a fresh one, and **typed failures**, so a client reads why a verb failed
from a field rather than from an error message.

This chapter writes the protocol down. The server itself
(`src/bin/vm_server.rs`) is not tangled from it; what both sides of the
line must agree on is, as the library module `x0k_plan::protocol`,
which the server and every Rust client in the tree link. A client in
another language reads the same rules from this page.

## The line

Each request is one JSON object on one line, and each answer is one JSON
object on one line, in the codec's wire form (`read_wire_line`,
`encode_wire_value`: at most `MAX_WIRE_BYTES` a line, nesting held to
eight levels). Requests are answered in order, one answer each. Every
answer has a boolean `ok`. An `ok: true` answer carries the verb's result;
an `ok: false` answer carries `error`, a sentence for a person, and
`failure`, the typed reason for a program (§ "Failures").

Values cross as the data codec's flat table, `{"table": [rows], "root":
n}`, whose rows are `["n", hex]` and `["a", f, x]`, each child before its
parent. A request's value is data: a row that is a law or a pin is
refused.

## The verbs

| verb | request fields | `ok` answer |
|---|---|---|
| `hello` | `protocol`, `version` (both optional) | the server's identity (§ "The handshake") |
| `compile` | `source`, `module`, `entry`, optional `recipe`, `pin`, `limits` | `program` (the installed program's identity), `op_tags`, `spent` (`{"memory": m}`), `recipe` when the source was compiled here, and `pin` when it was held to one |
| `start` | optional `program`, `budget`, `arg`, `execution`, `limits`, `memo` | a boundary |
| `resume` | `k`, `result`, optional `execution`, `limits` | a boundary |
| `snapshot` | `k`, optional `inline`, `execution` | `snapshot` (`blake3:<hex>`), `bytes`, `stored`, and `seed` (hex) when `inline` |
| `restore` | `snapshot`, optional `seed` (hex), `execution`, `limits` | a boundary |
| `release` | `k`, or `execution` alone | `{}`, or `released` (a count) |
| `shutdown` | | `status: "bye"`, and the server exits |

A **boundary** is where an execution stopped: `{"status": "pending",
"tag": t, "arg": table, "k": handle}`, an effect the program asks its
host to perform, or `{"status": "done", "value": table}`. Each carries
`execution` when the run has one, `spent`, the machine steps the request
took and the bytes its runs built, and, when the execution has a budget,
`remaining` (§ "Budgets"). `start`'s `budget` is an argument the program receives,
applied before `arg`; it is the program's own convention, and the budget
the server enforces is `limits`. `start`'s `memo: true` asks the server to
answer a pure reduction from what it remembers, or remember it
(§ "Remembering a pure reduction"); the answer is the same either way.

A compiled **program's identity**, the `program` a `compile` answers
and a `start` names, takes one of two forms that cannot be mistaken for
each other. A bundle the codec dumps is named by its dump's bytes,
`blake3:<hex>`, as a pinned cog is named by its seed's. A bundle the codec
cannot dump (a value nested past `MAX_FULL_DUMP_DEPTH`) has no
bytes to name it by, so it is named by the compile that made it,
`recipe:blake3:<recipe digest>`. Naming those by their empty dump gave
every one of them `blake3:af1349b9…` (`blake3` of no bytes): in Servitor's
tree that was the stock gate program and the retry history's append, so
whichever was compiled last ran for both, and a recipe answered from
memory once ran the append on the gate's ask. Those two were refused by
the data codec's bound, which the full dump then shared; with a bound of
its own and an iterative walk (`x0k:implementation/plan-vm/codec`, "The
full dump nests along pins") both dump, and are named by their bytes. A host that resumes an
execution whose rows name that old id refuses it by name
(`x0k:implementation/plan-vm/vm-host`, `UndumpableProgram`), since the
row never said which program recorded it.

A server answers a recipe it already compiled, while the program it
installed is still held, from memory: the parts that compile installed are
installed again and the first answer is given again, so a repeat compile
costs no cog-cache read and runs exactly the program its recipe names.

A compile with `pin: true` is **held to its pin**: the row the server's
root records for its `(module, entry)` (§ "Pins"). The server answers the
pinned program, or refuses by name with a `pin_mismatch` failure; it never
compiles the source instead. A compile without `pin` is served as it
always was: a source whose bytes match the row loads the pinned program,
and any other source is compiled here.

A handle `k` belongs to the server, not to a program: a compile never
invalidates another program's suspensions. It is one-shot, so a
successful `resume` consumes it. An `execution` is an opaque id the
caller assigns (at most 256 bytes, no control characters); every
suspension of that run carries it, and a verb that names another
execution than its handle's is refused. A snapshot is the held suspension
as a seed-encoded value, named by the BLAKE3 of its bytes; a server that
never compiled the program restores it.

## The handshake

A client opens with `hello`:

```json
{"op": "hello", "protocol": "x0k-plan-vm/vm_server", "version": 1}
```

and the server answers who it is:

```json
{"ok": true, "protocol": "x0k-plan-vm/vm_server", "version": 1,
 "package": "0.1.0", "server_build": "<hex>",
 "machine": {"build": "<hex>", "jet_registry": "<hex>", "jets": 12, "jet_mode": "on"},
 "limits": {"request_steps": 17179869184, "request_memory": 68719476736,
            "execution": ["steps", "memory"], "compile": ["steps", "memory"],
            "nat_bits": 4294967296},
 "capabilities": ["reduction_memo", "pin_check"],
 "grades": ["emitted", "retained", "captured", "re_executable"]}
```

- `version` is the protocol version this server speaks.
- `package` is the crate version it was built from.
- `machine` is its machine configuration (`graded-introspection` §4): the
  evaluator build, the jet registry and how many jets it holds, and the
  jet mode. A step count means something only under one configuration,
  so a client that records counts records them with this.
- `server_build` is a digest of everything that decides the server's
  answers: the evaluator build, this module and the server's own source.
  Two servers with one `server_build` answer every request alike.
- `limits.request_steps` is the server's per-request step bound
  (`X0K_VM_REQUEST_STEPS`), `null` when it has none;
  `limits.request_memory` its per-request memory bound in bytes built
  (`X0K_VM_REQUEST_MEMORY`, § "The request memory bound"), `null` when it
  has none, and absent from a server from before it had one;
  `limits.execution` names the limits an execution verb may carry and
  `limits.compile` those a compile may (§ "Budgets"); and
  `limits.nat_bits` is the widest natural the
  machine builds (`X0K_VM_NAT_BITS`; `x0k:implementation/plan-vm/machine`,
  "The named primitives").
- `capabilities` lists what this server does beyond the version's verbs,
  each a flag a client reads before it relies on it. `reduction_memo`
  says a `start` with `memo: true` is answered from the reduction memo
  (§ "Remembering a pure reduction"); a server whose memo is off (`X0K_VM_MEMO=off`) does not
  name it. `pin_check` says a compile with `pin: true` is held to its pin
  and refused by name when it does not match (§ "Pins"). A server from
  before capabilities sends none, which reads as an empty list.

- `grades` lists the introspection grades this server supplies
  (§ "Grades"). A server from before it named them sends none, which reads
  as a claim of none.

A hello that names another protocol or a version this server does not
speak is refused with a `protocol_mismatch` failure carrying the version
the server does speak. A hello is optional: a client that never sends one
is served exactly as before the handshake existed, so clients written
against the unversioned protocol keep working.

### Grades

`x0k:architecture/graded-introspection` §1 grades a runtime by what it
supplies about a unit it runs, and §2 has each unit say which grades
those are, so that a question a unit cannot answer is refused by the
grade it lacks and never answered with an empty result that reads as
"nothing happened". The server says its own in `grades`:

| grade | this server supplies it | by |
|---|---|---|
| `emitted` | when built with `observability` | `Trace` output and a `vm_segment` event per segment, to the timeline |
| `recorded` | no: the journal is its host's | (`vm_host` records every boundary, and names this grade itself) |
| `retained` | yes | `retained`: the ring of the server's recent requests, and the last a failure surfaced (`x0k:implementation/plan-vm/recorder`) |
| `captured` | yes | `snapshot` and `restore`: a suspension as a value, named by its content |
| `re_executable` | yes | `evaluate`: a fork of a held suspension, run to its next boundary (below) |

A grade is named only where a test holds the server to it. A verb a
grade reserves (`retained`, `evaluate`) is refused, by a server that does
not supply the grade, with `grade_unavailable`: the grade asked for, the
grades supplied, and the deepest of them, which is the most the server
can say about the question. From a server built before it had a ring:

```json
{"ok": false, "error": "retained needs the retained grade, and this server supplies emitted, captured, re_executable",
 "failure": {"kind": "grade_unavailable", "grade": "retained",
             "supplies": ["emitted", "captured", "re_executable"], "deepest": "re_executable"}}
```

### Evaluating at a cut

`evaluate` answers what an execution would do from a held boundary if its
effect there were answered `result`, without the execution finding out:

```json
{"op": "evaluate", "snapshot": "blake3:<hex>", "result": {"root": 0, "table": [["n", "b"]]}}
{"op": "evaluate", "k": 4, "result": {"root": 0, "table": [["n", "b"]]}, "limits": {"steps": 5000}}
```

The cut is a snapshot by name (with its bytes inline as `seed`, as
`restore` takes them) or a suspension the client holds as `k`. The server
resumes a fork of it with `result` and answers where the fork stops, as a
`resume` would, with `fork: true` and no `k`:

```json
{"ok": true, "status": "pending", "tag": 1, "arg": {...}, "fork": true, "spent": {...}}
{"ok": true, "status": "done", "value": {...}, "fork": true, "spent": {...}}
```

Nothing is kept. A value is never changed in place, so the suspension
named by `k` stays held and resumes afterwards exactly as it would have,
a snapshot's bytes are neither rewritten nor newly stored, and the fork's
own next suspension is dropped rather than held, which is why the answer
carries no handle. A fork performs no effect, because no execution in
this server ever does: it stops at its next boundary and says what it
would ask. `limits` bounds the fork as it bounds a resume, and a fork
that spends them is a `budget_exhausted` that is not resumable: asked
again with more, it runs the same segment from the same cut at the same
cost. So every point of a segment is reachable from the cut before it, by
the step count it is asked to stop at, and a variant is the same question
with another `result`.

A client holds the same refusal without asking: `ServerIdentity::require`
answers it from the hello. A unit above the server adds what it supplies
on top: `vm_host` records, so a run under it is also `recorded`
(`x0k:implementation/plan-vm/vm-host`, `host::grades`). Any other
runtime behind the shared host advertises through the same names, which
is where a capability table comparing runtimes reads its rows.

### How a client refuses a server

The handshake is the client's to judge. A Rust client in this tree links
the same library the server does, so it knows the `server_build` it
expects: its own. `check_hello` refuses, by name and before any program
runs, a server that

- has no `hello` verb (it predates the handshake: protocol 0),
- speaks another protocol version, or
- was built from other source than the client: a stale binary left in a
  target directory, or one built on another branch.

The refusal names the binary and the two builds, and the command that
rebuilds the binary where the client found it (`refusal_message`): a
server in a cargo target directory is rebuilt there
(`cargo_rebuild`); one a launcher, a frozen set or a workspace
provisioner named through `SERVITOR_VM_SERVER` is rebuilt by that tool;
one beside a `vm_host` is rebuilt with it.
A client outside the tree has no build to compare and checks the version
alone (`Expectation::version_only`).

<a name="chunk-protocol-head"></a><sub>[`src/protocol.rs`](../../crates/x0k-plan/src/protocol.rs) · `#protocol-head`</sub>

```rust {#protocol-head}
//! The `vm_server` line protocol's versioned surface: the version, the
//! handshake both sides read, and the typed failures
//! (`x0k:implementation/plan-vm/vm-server`). The server and every Rust
//! client link it, so the two sides of the line agree by construction.

use serde_json::{json, Value as J};
use std::fmt;

use crate::eval::{machine_configuration, EvalError};

/// The protocol's name, carried beside its version.
pub const PROTOCOL: &str = "x0k-plan-vm/vm_server";

/// The protocol version this build speaks. It moves when a change is one an
/// existing client cannot ignore (§ "Versions"); 0 is the unversioned
/// protocol that had no handshake.
pub const PROTOCOL_VERSION: u64 = 1;

/// A digest of what decides this server's answers: the evaluator build,
/// this module, the reduction memo, the pin check and the server's source,
/// each length-prefixed. A server and a client built from one tree compute
/// the same one.
pub fn server_build() -> &'static str {
    static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BUILD.get_or_init(|| {
        let mut hasher = blake3::Hasher::new();
        for part in [
            crate::selfhost::evaluator_build(),
            include_str!("protocol.rs"),
            include_str!("memo.rs"),
            include_str!("pin.rs"),
            include_str!("bin/vm_server.rs"),
        ] {
            hasher.update(&(part.len() as u64).to_le_bytes());
            hasher.update(part.as_bytes());
        }
        hasher.finalize().to_hex().to_string()
    })
}

/// The handshake a client opens with.
pub fn hello() -> J {
    json!({"op": "hello", "protocol": PROTOCOL, "version": PROTOCOL_VERSION})
}

/// The server's answer to an admitted `hello`, for a server whose only
/// per-request bound is `request_steps` (`None` for none).
pub fn hello_answer(request_steps: Option<u64>) -> J {
    hello_answer_bounded(request_steps, None)
}

/// The server's answer to an admitted `hello`: `request_steps` and
/// `request_memory` are its per-request step and memory bounds, `None` for
/// none, and it names no capabilities.
pub fn hello_answer_bounded(request_steps: Option<u64>, request_memory: Option<u64>) -> J {
    hello_answer_serving(request_steps, request_memory, &[])
}

/// The capability a server names when a `start` with `memo: true` is
/// answered from its reduction memo (§ "Remembering a pure reduction").
pub const REDUCTION_MEMO: &str = "reduction_memo";

/// The capability a server names when a compile with `pin: true` is held to
/// its pin and refused by name when it does not match (§ "Pins").
pub const PIN_CHECK: &str = "pin_check";

/// An introspection grade (`graded-introspection` §1): what a runtime
/// supplies about a unit it runs, the shallowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    /// Structured events: what happened, when, where.
    Emitted,
    /// A journal of the unit's boundary inputs and effects.
    Recorded,
    /// A bounded ring of interior events, surfaced on a trigger.
    Retained,
    /// Live state as a value that can be held and restored.
    Captured,
    /// The interior from a capture, evaluated at any point.
    ReExecutable,
}

impl Grade {
    pub const ALL: [Grade; 5] = [Grade::Emitted, Grade::Recorded, Grade::Retained, Grade::Captured, Grade::ReExecutable];

    pub fn as_str(self) -> &'static str {
        match self {
            Grade::Emitted => "emitted",
            Grade::Recorded => "recorded",
            Grade::Retained => "retained",
            Grade::Captured => "captured",
            Grade::ReExecutable => "re_executable",
        }
    }

    pub fn named(name: &str) -> Option<Grade> {
        Grade::ALL.into_iter().find(|grade| grade.as_str() == name)
    }
}

/// The grades this server supplies by itself: its events, when it was
/// built to emit them; a ring of its recent requests; a suspension as a
/// snapshot it restores; and a fork of one evaluated to its next boundary.
/// The journal is its host's to keep, and so is that grade to name.
pub fn server_grades() -> Vec<Grade> {
    let mut grades = Vec::new();
    if cfg!(feature = "observability") {
        grades.push(Grade::Emitted);
    }
    grades.extend([Grade::Retained, Grade::Captured, Grade::ReExecutable]);
    grades
}

/// The grade a verb belongs to when it is one this version reserves for a
/// grade: a server that does not supply the grade refuses the verb by it.
pub fn verb_grade(op: &str) -> Option<Grade> {
    match op {
        "retained" => Some(Grade::Retained),
        "evaluate" => Some(Grade::ReExecutable),
        _ => None,
    }
}

/// The refusal of a question that needs `grade` by a unit that supplies
/// only `supplies`.
pub fn grade_unavailable(grade: Grade, supplies: &[Grade]) -> Failure {
    Failure::GradeUnavailable { grade, supplies: supplies.to_vec() }
}

/// The server's answer to an admitted `hello`, naming its per-request
/// bounds and the `capabilities` it serves.
pub fn hello_answer_serving(request_steps: Option<u64>, request_memory: Option<u64>, capabilities: &[&str]) -> J {
    let machine = machine_configuration();
    json!({
        "ok": true,
        "protocol": PROTOCOL,
        "version": PROTOCOL_VERSION,
        "package": env!("CARGO_PKG_VERSION"),
        "server_build": server_build(),
        "machine": {
            "build": machine.build,
            "jet_registry": machine.jet_registry,
            "jets": machine.jets,
            "jet_mode": machine.jet_mode.as_str(),
        },
        "limits": {
            "request_steps": request_steps,
            "request_memory": request_memory,
            "execution": [Resource::Steps.as_str(), Resource::Memory.as_str()],
            "compile": [Resource::Steps.as_str(), Resource::Memory.as_str()],
            "nat_bits": crate::eval::nat_width_limit(),
        },
        "capabilities": capabilities,
        "grades": server_grades().into_iter().map(Grade::as_str).collect::<Vec<_>>(),
    })
}

/// Whether a `start` asks to be remembered: `memo` absent, `null` or
/// `false` asks nothing. A remembered start's input is its `arg` alone, so
/// one that names none, or carries a `budget` (an argument applied before
/// it, which the key would not cover), is refused rather than run
/// unremembered or remembered under a key that does not name its input.
pub fn request_memo(request: &J) -> Result<bool, Failure> {
    match request.get("memo") {
        None | Some(J::Null) | Some(J::Bool(false)) => Ok(false),
        Some(J::Bool(true)) => {
            if request.get("budget").is_some_and(|budget| !budget.is_null()) {
                return Err(Failure::invalid("memo", "a remembered start takes its input in `arg` alone, not `budget`"));
            }
            if request.get("arg").is_none_or(J::is_null) {
                return Err(Failure::invalid("memo", "a remembered start names its input in `arg`"));
            }
            Ok(true)
        }
        Some(other) => Err(Failure::invalid("memo", format!("{other} is not true or false"))),
    }
}

/// Whether a `compile` asks to be held to its pin: `pin` absent, `null` or
/// `false` asks nothing. A pinned compile is answered by the program its pin
/// names, not by a compile, so one that also names a `recipe` (the identity
/// of a compile) is refused rather than half honoured.
pub fn request_pin(request: &J) -> Result<bool, Failure> {
    match request.get("pin") {
        None | Some(J::Null) | Some(J::Bool(false)) => Ok(false),
        Some(J::Bool(true)) => {
            if request.get("recipe").is_some_and(|recipe| !recipe.is_null()) {
                return Err(Failure::invalid("pin", "a pinned compile is answered by its pin and names no recipe"));
            }
            Ok(true)
        }
        Some(other) => Err(Failure::invalid("pin", format!("{other} is not true or false"))),
    }
}

/// The server's side of the handshake: refuse a hello for another protocol
/// or a version this server does not speak. Either field may be absent.
pub fn admit(request: &J) -> Result<(), Failure> {
    let protocol = request.get("protocol").filter(|value| !value.is_null());
    let version = request.get("version").filter(|value| !value.is_null());
    let protocol_ok = protocol.is_none_or(|name| name.as_str() == Some(PROTOCOL));
    let version_ok = version.is_none_or(|asked| asked.as_u64() == Some(PROTOCOL_VERSION));
    if protocol_ok && version_ok {
        return Ok(());
    }
    Err(Failure::ProtocolMismatch {
        protocol: protocol.map(|name| name.as_str().map_or_else(|| name.to_string(), str::to_string)),
        version: version.and_then(J::as_u64),
    })
}
```

The client's half reads the answer into the server's identity, or a
refusal it can print:

<a name="chunk-protocol-client"></a><sub>[`src/protocol.rs`](../../crates/x0k-plan/src/protocol.rs) · `#protocol-client`</sub>

```rust {#protocol-client}
/// Who answered a `hello`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerIdentity {
    pub version: u64,
    pub package: String,
    pub server_build: String,
    /// The machine configuration (`graded-introspection` §4).
    pub build: String,
    pub jet_registry: String,
    pub jets: u64,
    pub jet_mode: String,
    /// The server's per-request step bound, `None` for none.
    pub request_steps: Option<u64>,
    /// The server's per-request memory bound in bytes built, `None` for
    /// none or for a server from before it had one.
    pub request_memory: Option<u64>,
    /// What the server serves beyond the version's verbs; empty for a
    /// server from before capabilities.
    pub capabilities: Vec<String>,
    /// The introspection grades the server supplies; empty for a server
    /// from before it named them, which is a claim of none.
    pub grades: Vec<Grade>,
}

impl ServerIdentity {
    /// Whether the server named `capability` in its hello.
    pub fn can(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|named| named == capability)
    }

    /// Whether the server supplies `grade`.
    pub fn supplies(&self, grade: Grade) -> bool {
        self.grades.contains(&grade)
    }

    /// `Ok` when the server supplies `grade`, and otherwise the refusal a
    /// client answers a question that needs it with, asking nothing.
    pub fn require(&self, grade: Grade) -> Result<(), Failure> {
        if self.supplies(grade) { Ok(()) } else { Err(grade_unavailable(grade, &self.grades)) }
    }
}

/// What a client requires of the server it handshakes with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expectation {
    pub version: u64,
    /// The `server_build` required, or `None` to accept any build of the
    /// version.
    pub server_build: Option<String>,
}

impl Expectation {
    /// An in-tree client's: this protocol version, served by a server built
    /// from the same source as the client.
    pub fn this_build() -> Expectation {
        Expectation { version: PROTOCOL_VERSION, server_build: Some(server_build().to_string()) }
    }

    /// A client with no build of its own to compare: the version alone.
    pub fn version_only() -> Expectation {
        Expectation { version: PROTOCOL_VERSION, server_build: None }
    }
}

/// Why a client will not talk to a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The server has no `hello` verb: it predates the handshake.
    Predates { error: String },
    /// The server speaks another protocol version (`None`: it did not say).
    Version { ours: u64, theirs: Option<u64> },
    /// The server was built from other source than the client expects.
    Build { ours: String, theirs: String },
    /// The answer is not a handshake answer.
    Malformed(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Predates { error } => write!(
                f,
                "predates the protocol handshake (protocol 0; it answered `hello` with {error:?}); \
                 this client speaks protocol {PROTOCOL_VERSION}"
            ),
            Refusal::Version { ours, theirs: Some(theirs) } => {
                write!(f, "speaks protocol {theirs}, this client speaks protocol {ours}")
            }
            Refusal::Version { ours, theirs: None } => {
                write!(f, "did not say which protocol it speaks; this client speaks protocol {ours}")
            }
            Refusal::Build { ours, theirs } => write!(
                f,
                "is stale: it was built from different source than this client (server build {}, \
                 this client's {})",
                short(theirs),
                short(ours)
            ),
            Refusal::Malformed(detail) => write!(f, "answered the handshake with {detail}"),
        }
    }
}

fn short(build: &str) -> &str {
    build.get(..12).unwrap_or(build)
}

/// The sentence a client refuses a server with: which binary, why, and the
/// command that rebuilds it where this client found it. Only the client
/// knows the last: a server beside a `vm_host`, one in a cargo target
/// directory, and one a launcher vouched for are each rebuilt differently.
pub fn refusal_message(path: &std::path::Path, refusal: &Refusal, rebuild: &str) -> String {
    format!("vm_server at {} {refusal}; rebuild with {rebuild}", path.display())
}

/// The rebuild command for a server cargo built into a target directory
/// (`<target>/<profile>/vm_server`), in that directory.
pub fn cargo_rebuild(path: &std::path::Path) -> String {
    let profile = path.parent().and_then(|dir| dir.file_name()).and_then(|name| name.to_str());
    let target = path.parent().and_then(std::path::Path::parent);
    let profile = match profile {
        Some("debug") | None => String::new(),
        Some("release") => " --release".to_string(),
        Some(other) => format!(" --profile {other}"),
    };
    match target {
        Some(target) => format!(
            "`cargo build -p x0k-plan --features jemalloc --bin vm_server{profile} --target-dir {}`",
            target.display()
        ),
        None => format!("`cargo build -p x0k-plan --features jemalloc --bin vm_server{profile}`"),
    }
}

/// Judge a `hello` answer against what the client requires.
pub fn check_hello(answer: &J, expected: &Expectation) -> Result<ServerIdentity, Refusal> {
    let text = |field: &str| answer.get(field).and_then(J::as_str).map(str::to_string);
    if answer.get("ok").and_then(J::as_bool) != Some(true) {
        let error = text("error").unwrap_or_else(|| answer.to_string());
        return Err(match Failure::from_answer(answer) {
            Some(Failure::ProtocolMismatch { .. }) => Refusal::Version {
                ours: expected.version,
                theirs: answer.pointer("/failure/speaks").and_then(J::as_u64),
            },
            _ if error.contains("unknown op") => Refusal::Predates { error },
            _ => Refusal::Malformed(error),
        });
    }
    if text("protocol").as_deref() != Some(PROTOCOL) {
        return Err(Refusal::Malformed(format!("protocol {:?}", answer.get("protocol"))));
    }
    let version = answer.get("version").and_then(J::as_u64);
    if version != Some(expected.version) {
        return Err(Refusal::Version { ours: expected.version, theirs: version });
    }
    let theirs = text("server_build").ok_or_else(|| Refusal::Malformed("no server_build".into()))?;
    if let Some(ours) = &expected.server_build {
        if *ours != theirs {
            return Err(Refusal::Build { ours: ours.clone(), theirs });
        }
    }
    let machine = |field: &str| answer.pointer(&format!("/machine/{field}")).and_then(J::as_str).map(str::to_string);
    Ok(ServerIdentity {
        version: expected.version,
        package: text("package").unwrap_or_default(),
        server_build: theirs,
        build: machine("build").ok_or_else(|| Refusal::Malformed("no machine build".into()))?,
        jet_registry: machine("jet_registry").unwrap_or_default(),
        jets: answer.pointer("/machine/jets").and_then(J::as_u64).unwrap_or(0),
        jet_mode: machine("jet_mode").unwrap_or_default(),
        request_steps: answer.pointer("/limits/request_steps").and_then(J::as_u64),
        request_memory: answer.pointer("/limits/request_memory").and_then(J::as_u64),
        capabilities: answer.get("capabilities").and_then(J::as_array).into_iter().flatten()
            .filter_map(J::as_str).map(str::to_string).collect(),
        grades: answer.get("grades").and_then(J::as_array).into_iter().flatten()
            .filter_map(J::as_str).filter_map(Grade::named).collect(),
    })
}
```

## Failures

Every `ok: false` answer carries `failure`, an object whose `kind` is
one of a closed set, with the fields that kind names:

| `kind` | fields | meaning |
|---|---|---|
| `budget_exhausted` | `resource`, `scope`, `budget`, `consumed`, `resumable`, and `k`, `execution` where they apply | the request spent the budget it ran under (§ "Budgets") |
| `protocol_mismatch` | `protocol`, `version` (what was asked), `speaks` | a hello this server cannot serve |
| `resource_limit` | `resource`, `limit` | one of the machine's or the server's bounds: nesting depth, wire bytes, work stack, held handles |
| `invalid_input` | `context`, `detail` | a request, or a value it carries, the server does not accept: a missing field, an unknown verb or handle, a seed that does not verify |
| `pin_mismatch` | `module`, `entry`, `stage`, `fact`, `path`, `pinned`, `found` | a compile held to its pin (`pin: true`) whose source or pinned program is not the one its pin records (§ "Pins") |
| `evaluation` | `detail` | the program failed in the machine |
| `grade_unavailable` | `grade`, `supplies`, `deepest` | the question needs an introspection grade this unit does not supply (§ "Grades") |

`error` stays beside it, word for word what it said before the kinds
existed, so a client that only reads `error` reads what it always read.
A client reads `kind` and must treat a kind it does not know as fatal to
the request, like `evaluation`.

<a name="chunk-protocol-failures"></a><sub>[`src/protocol.rs`](../../crates/x0k-plan/src/protocol.rs) · `#protocol-failures`</sub>

```rust {#protocol-failures}
/// A verb's typed failure: the `failure` object of an `ok: false` answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A request spent a budget it ran under.
    BudgetExhausted(Exhaustion),
    /// A hello for another protocol (`Some` when it named one) or version.
    ProtocolMismatch { protocol: Option<String>, version: Option<u64> },
    /// One of the machine's or the server's bounds.
    ResourceLimit { resource: String, limit: u64 },
    /// A request, or a value it carries, the server does not accept.
    InvalidInput { context: String, detail: String },
    /// A compile held to its pin that does not match it, named (§ "Pins").
    PinMismatch(crate::pin::PinMismatch),
    /// The program failed in the machine.
    Evaluation { detail: String },
    /// The question needs an introspection grade the unit does not supply.
    GradeUnavailable { grade: Grade, supplies: Vec<Grade> },
    /// A kind this build does not know, kept as it came.
    Other { kind: String },
}

impl Failure {
    /// The kind an evaluator error is.
    pub fn of(error: &EvalError) -> Failure {
        match error {
            EvalError::ResourceLimit { resource, limit } => {
                Failure::ResourceLimit { resource: resource.to_string(), limit: *limit }
            }
            EvalError::InvalidInput { context, detail } => {
                Failure::InvalidInput { context: context.to_string(), detail: detail.clone() }
            }
            other => Failure::Evaluation { detail: other.to_string() },
        }
    }

    /// A request the server refuses before anything runs.
    pub fn invalid(context: &str, detail: impl Into<String>) -> Failure {
        Failure::InvalidInput { context: context.to_string(), detail: detail.into() }
    }

    pub fn kind(&self) -> &str {
        match self {
            Failure::BudgetExhausted(_) => "budget_exhausted",
            Failure::ProtocolMismatch { .. } => "protocol_mismatch",
            Failure::ResourceLimit { .. } => "resource_limit",
            Failure::InvalidInput { .. } => "invalid_input",
            Failure::PinMismatch(_) => "pin_mismatch",
            Failure::Evaluation { .. } => "evaluation",
            Failure::GradeUnavailable { .. } => "grade_unavailable",
            Failure::Other { kind } => kind,
        }
    }

    pub fn to_json(&self) -> J {
        let mut object = match self {
            Failure::BudgetExhausted(exhaustion) => exhaustion.to_json(),
            Failure::ProtocolMismatch { protocol, version } => json!({
                "protocol": protocol, "version": version, "speaks": PROTOCOL_VERSION,
            }),
            Failure::ResourceLimit { resource, limit } => json!({"resource": resource, "limit": limit}),
            Failure::InvalidInput { context, detail } => json!({"context": context, "detail": detail}),
            Failure::PinMismatch(mismatch) => mismatch.to_json(),
            Failure::Evaluation { detail } => json!({"detail": detail}),
            Failure::GradeUnavailable { grade, supplies } => json!({
                "grade": grade.as_str(),
                "supplies": supplies.iter().map(|grade| grade.as_str()).collect::<Vec<_>>(),
                "deepest": supplies.iter().max().map(|grade| grade.as_str()),
            }),
            Failure::Other { .. } => json!({}),
        };
        object["kind"] = J::String(self.kind().to_string());
        object
    }

    /// The `failure` an answer carries, if it carries one.
    pub fn from_answer(answer: &J) -> Option<Failure> {
        let failure = answer.get("failure")?;
        let text = |field: &str| failure.get(field).and_then(J::as_str).unwrap_or_default().to_string();
        let number = |field: &str| failure.get(field).and_then(J::as_u64);
        Some(match failure.get("kind")?.as_str()? {
            "budget_exhausted" => Failure::BudgetExhausted(Exhaustion::from_json(failure)?),
            "protocol_mismatch" => Failure::ProtocolMismatch {
                protocol: failure.get("protocol").and_then(J::as_str).map(str::to_string),
                version: number("version"),
            },
            "resource_limit" => Failure::ResourceLimit { resource: text("resource"), limit: number("limit")? },
            "invalid_input" => Failure::InvalidInput { context: text("context"), detail: text("detail") },
            // A refusal whose stage or fact this build does not know is
            // still a pin refusal: kept as its kind, fatal, never read as
            // another fact.
            "pin_mismatch" => crate::pin::PinMismatch::from_json(failure)
                .map_or_else(|| Failure::Other { kind: "pin_mismatch".into() }, Failure::PinMismatch),
            "evaluation" => Failure::Evaluation { detail: text("detail") },
            "grade_unavailable" => Failure::GradeUnavailable {
                grade: Grade::named(&text("grade"))?,
                supplies: failure.get("supplies").and_then(J::as_array).into_iter().flatten()
                    .filter_map(J::as_str).filter_map(Grade::named).collect(),
            },
            other => Failure::Other { kind: other.to_string() },
        })
    }

    /// The `ok: false` answer: `error` for a person, `failure` for a program.
    pub fn answer(&self, error: impl fmt::Display) -> J {
        json!({"ok": false, "error": error.to_string(), "failure": self.to_json()})
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::BudgetExhausted(exhaustion) => write!(f, "{exhaustion}"),
            Failure::ProtocolMismatch { protocol, version } => write!(
                f,
                "protocol mismatch: asked for {} version {}, this vm_server speaks {PROTOCOL} version {PROTOCOL_VERSION}",
                protocol.as_deref().unwrap_or(PROTOCOL),
                version.map_or_else(|| "(any)".to_string(), |version| version.to_string()),
            ),
            Failure::ResourceLimit { resource, limit } => write!(f, "{resource} exceeded (limit={limit})"),
            Failure::InvalidInput { context, detail } => write!(f, "{context}: {detail}"),
            Failure::PinMismatch(mismatch) => write!(f, "{mismatch}"),
            Failure::Evaluation { detail } => f.write_str(detail),
            Failure::GradeUnavailable { grade, supplies } => write!(f, "unavailable at this grade: the question \
                needs {}, and the unit supplies {}", grade.as_str(),
                if supplies.is_empty() { "none".to_string() }
                else { supplies.iter().map(|grade| grade.as_str()).collect::<Vec<_>>().join(", ") }),
            Failure::Other { kind } => write!(f, "{kind}"),
        }
    }
}
```

## Pins

A **pin** is a compiled program held to the record of the compile that
made it. A root the server reads from (`SERVITOR_ROOT`, or the tree it was
built in) records its pins in one manifest, `kernel/COGS-MANIFEST.json`,
written by the tool that compiles them. Its `hash_alg` names the digest
every hash in it is taken under (`blake3` or `sha256`), and each row of
its `entries` is one pinned entry, found by its `(module, entry)`:
`source`, the source's path under the root; `source_hash`, the digest of
that source closed over the modules it `use`s; `seed`, the path of the
compiled program, a full-dump bundle; `seed_hash`, that file's digest; and
`op_tags`, the effect tags the program was compiled with. The manifest is
the only place a pin is written down. A host supplies pins the way it
supplies the manifest, as files at a root, and the server reads no other
record, so this crate names no application's entries.

A source **closed over its uses** is the bytes a pin hashes. It is the
source's own bytes followed, for each module it `use`s in the order
`selfhost::module_closure` loads them, by a separator `\0use `, the
module's name, `\0`, and the module's source. A source that uses nothing
hashes as its bytes alone. The compile links exactly that closure into
the bundle, so editing a used module is an edit to every pin whose source
uses it.

A row may name a `prefix`: files under the root whose text comes before
the source. The pinned text is then each prefix file followed by a
newline, in the row's order, and the source after them, and that composed
text is what is closed over its uses and hashed. A compile held to such a
row is handed the composed text, since the server hashes what it is
handed and reads no source of its own at that stage. A load composes it
from the root, so an edit to a prefix file refuses the pin as an edit to
the source does.

A pin is checked at two stages, and a refusal names the one it failed at:

- **compile**: the source a request carries, closed over its uses, has the
  row's `source_hash`. A request whose source is not the pinned source is
  refused before anything is read but the manifest.
- **load**: the program the row names, read from the root, has the row's
  `seed_hash` before it is installed. A host that loads a pinned program
  from the root without carrying a source (an in-process caller, which
  holds no request) checks the source the row names on disk at this stage
  too.

A refusal is a `pin_mismatch` failure. It names the entry
(`module`, `entry`), the `stage`, the `fact` that did not hold, the
`path` of the file the fact is about, what the pin records (`pinned`) and
what was found (`found`). The facts are a closed set: `pin` (the manifest
has no row for the entry), `manifest` (the manifest, or the row, does not
read), `source` and `seed` (the file does not read; `found` says why), and
`source_hash` and `seed_hash` (the file reads and its digest is not the
one recorded).

<a name="chunk-pin-head"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-head`</sub>

```rust {#pin-head file=src/pin.rs}
//! Pins: a compiled program held to the manifest row its compile was
//! recorded under, checked at compile and at load, and refused by name
//! (`x0k:implementation/plan-vm/vm-server`, "Pins"). `vm_server` checks a
//! compile held to its pin here, and a host that loads pinned programs in
//! its own process calls the same check.

use serde_json::{json, Value as J};
use std::fmt;
use std::path::{Path, PathBuf};

/// Where a root records its pins, relative to the root.
pub const MANIFEST: &str = "kernel/COGS-MANIFEST.json";

/// A pinned entry's name: the key its manifest row is found by. A host
/// names the entries it asks with these; the pin itself is the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PinName {
    pub module: &'static str,
    pub entry: &'static str,
}

impl PinName {
    pub const fn new(module: &'static str, entry: &'static str) -> PinName {
        PinName { module, entry }
    }
}

impl fmt::Display for PinName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.module, self.entry)
    }
}

/// Where a pin was checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinStage {
    /// The source a compile request carries.
    Compile,
    /// The pinned program, and the pinned source, read from the root.
    Load,
}

/// Which fact a pin check found not to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinFact {
    /// The manifest has no row for the entry.
    Pin,
    /// The manifest, or the entry's row, does not read.
    Manifest,
    /// The pinned source does not read, or does not close over its uses.
    Source,
    /// The source's digest is not the row's `source_hash`.
    SourceHash,
    /// The pinned program does not read.
    Seed,
    /// The program's digest is not the row's `seed_hash`.
    SeedHash,
}

impl PinStage {
    pub fn as_str(self) -> &'static str {
        match self {
            PinStage::Compile => "compile",
            PinStage::Load => "load",
        }
    }

    pub fn parse(text: &str) -> Option<PinStage> {
        [PinStage::Compile, PinStage::Load].into_iter().find(|stage| stage.as_str() == text)
    }
}

impl PinFact {
    const ALL: [PinFact; 6] = [
        PinFact::Pin, PinFact::Manifest, PinFact::Source,
        PinFact::SourceHash, PinFact::Seed, PinFact::SeedHash,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PinFact::Pin => "pin",
            PinFact::Manifest => "manifest",
            PinFact::Source => "source",
            PinFact::SourceHash => "source_hash",
            PinFact::Seed => "seed",
            PinFact::SeedHash => "seed_hash",
        }
    }

    pub fn parse(text: &str) -> Option<PinFact> {
        PinFact::ALL.into_iter().find(|fact| fact.as_str() == text)
    }
}
```

The refusal is one value on both sides of the line: the server answers it
as `failure`, a client reads it back with `from_json`, and a host checking
in its own process returns the same value. Its sentence names the entry,
the file and both sides of the fact, so a reader learns which file drifted
rather than that something did.

<a name="chunk-pin-mismatch"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-mismatch`</sub>

```rust {#pin-mismatch file=src/pin.rs}
/// A pin check's refusal: which entry, at which stage, which fact, about
/// which file, what the pin records and what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinMismatch {
    pub module: String,
    pub entry: String,
    pub stage: PinStage,
    pub fact: PinFact,
    /// The file the fact is about, as the checking side found it.
    pub path: String,
    /// What the pin records; empty when the fact is a file that did not read.
    pub pinned: String,
    /// What was found: a digest, or why the file did not read.
    pub found: String,
}

impl PinMismatch {
    /// The `failure` fields this refusal crosses the line as (without
    /// `kind`, which the protocol adds).
    pub fn to_json(&self) -> J {
        json!({
            "module": self.module, "entry": self.entry,
            "stage": self.stage.as_str(), "fact": self.fact.as_str(),
            "path": self.path, "pinned": self.pinned, "found": self.found,
        })
    }

    /// The refusal a `pin_mismatch` failure carries, or `None` when its
    /// stage or fact is not one this build knows.
    pub fn from_json(failure: &J) -> Option<PinMismatch> {
        let text = |field: &str| failure.get(field).and_then(J::as_str).unwrap_or_default().to_string();
        Some(PinMismatch {
            module: text("module"),
            entry: text("entry"),
            stage: PinStage::parse(failure.get("stage")?.as_str()?)?,
            fact: PinFact::parse(failure.get("fact")?.as_str()?)?,
            path: text("path"),
            pinned: text("pinned"),
            found: text("found"),
        })
    }
}

impl fmt::Display for PinMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (module, entry, stage, path) = (&self.module, &self.entry, self.stage.as_str(), &self.path);
        match self.fact {
            PinFact::Pin => write!(f, "no pin for {module}.{entry} in {path}"),
            PinFact::Manifest | PinFact::Source | PinFact::Seed => write!(
                f, "pinned {module}.{entry} refused at {stage}: the pinned {} {path} is unreadable: {}",
                self.fact.as_str(), self.found,
            ),
            PinFact::SourceHash | PinFact::SeedHash => write!(
                f, "pinned {module}.{entry} refused at {stage}: the pin records {} {}, this tree has {} ({path})",
                if self.fact == PinFact::SourceHash { "source hash" } else { "seed hash" },
                self.pinned, self.found,
            ),
        }
    }
}

impl std::error::Error for PinMismatch {}

/// The refusal for `module.entry` at `stage`.
pub fn refusal(
    module: &str, entry: &str, stage: PinStage, fact: PinFact, path: &Path,
    pinned: impl Into<String>, found: impl Into<String>,
) -> PinMismatch {
    PinMismatch {
        module: module.to_string(), entry: entry.to_string(), stage, fact,
        path: path.display().to_string(), pinned: pinned.into(), found: found.into(),
    }
}
```

The manifest is read whole and its row found by name. A row that lacks a
field the check reads is a manifest that does not read, named as such,
rather than a pin that silently never matches.

<a name="chunk-pin-manifest"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-manifest`</sub>

```rust {#pin-manifest file=src/pin.rs}
/// A root's manifest: the digest it records under and its rows.
#[derive(Clone, Debug)]
pub struct PinManifest {
    pub path: PathBuf,
    pub hash_alg: String,
    entries: Vec<J>,
}

/// One pinned entry's row, its fields read out and the row kept whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinRow {
    pub module: String,
    pub entry: String,
    pub source: String,
    pub source_hash: String,
    pub seed: String,
    pub seed_hash: String,
    /// Files under the root whose text precedes the source, each followed
    /// by a newline, in the bytes `source_hash` is taken over.
    pub prefix: Vec<String>,
    pub op_tags: J,
    /// The row as the manifest holds it.
    pub recorded: J,
}

impl PinManifest {
    /// The manifest at `root`, read for `module.entry` at `stage`: the
    /// refusal names that entry.
    pub fn read(root: &Path, module: &str, entry: &str, stage: PinStage) -> Result<PinManifest, PinMismatch> {
        let path = root.join(MANIFEST);
        let unreadable = |found: String| refusal(module, entry, stage, PinFact::Manifest, &path, "", found);
        let bytes = std::fs::read(&path).map_err(|error| unreadable(error.to_string()))?;
        let manifest: J = serde_json::from_slice(&bytes).map_err(|error| unreadable(error.to_string()))?;
        let hash_alg = manifest.get("hash_alg").and_then(J::as_str).unwrap_or("sha256").to_string();
        if !matches!(hash_alg.as_str(), "blake3" | "sha256") {
            return Err(unreadable(format!("unsupported hash_alg {hash_alg:?}")));
        }
        let entries = manifest.get("entries").and_then(J::as_array).cloned()
            .ok_or_else(|| unreadable("no entries list".to_string()))?;
        Ok(PinManifest { path, hash_alg, entries })
    }

    /// `bytes`' digest under the manifest's algorithm.
    pub fn digest(&self, bytes: &[u8]) -> String {
        match self.hash_alg.as_str() {
            "blake3" => blake3::hash(bytes).to_hex().to_string(),
            _ => {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(bytes))
            }
        }
    }

    /// The row for `module.entry`, or the refusal saying there is none or
    /// that it does not read.
    pub fn row(&self, module: &str, entry: &str, stage: PinStage) -> Result<PinRow, PinMismatch> {
        let recorded = self.entries.iter()
            .find(|row| {
                row.get("module").and_then(J::as_str) == Some(module)
                    && row.get("entry").and_then(J::as_str) == Some(entry)
            })
            .ok_or_else(|| refusal(module, entry, stage, PinFact::Pin, &self.path, "", ""))?;
        let field = |name: &str| recorded.get(name).and_then(J::as_str).map(str::to_string)
            .ok_or_else(|| refusal(module, entry, stage, PinFact::Manifest, &self.path, "",
                format!("the row has no text field {name:?}")));
        let op_tags = recorded.get("op_tags").filter(|tags| tags.is_object()).cloned()
            .ok_or_else(|| refusal(module, entry, stage, PinFact::Manifest, &self.path, "",
                "the row has no op_tags object"))?;
        let prefix = match recorded.get("prefix") {
            None => Vec::new(),
            Some(parts) => parts.as_array()
                .and_then(|parts| parts.iter().map(|part| part.as_str().map(str::to_string)).collect())
                .ok_or_else(|| refusal(module, entry, stage, PinFact::Manifest, &self.path, "",
                    "the row's prefix is not a list of paths"))?,
        };
        Ok(PinRow {
            module: module.to_string(), entry: entry.to_string(),
            source: field("source")?, source_hash: field("source_hash")?,
            seed: field("seed")?, seed_hash: field("seed_hash")?,
            prefix, op_tags, recorded: recorded.clone(),
        })
    }
}
```

Closing a source over its uses needs the checkout its modules resolve
against. The caller names it: the server names the tree it serves from, and
an in-process host the checkout that owns its root. A source that uses
nothing needs none.

<a name="chunk-pin-source"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-source`</sub>

```rust {#pin-source file=src/pin.rs}
/// A source as its pin hashes it, with the modules it `use`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedSource {
    pub text: String,
    /// Each used module by name and source, after the modules it uses: the
    /// closure `CogCompiler::entries_in_set` links into the bundle.
    pub uses: Vec<(String, String)>,
    /// The bytes a pin's `source_hash` is taken over.
    pub pinned: Vec<u8>,
    /// Every file those bytes were read from: the source, then each used
    /// module's file.
    pub read: Vec<PathBuf>,
}

/// `bytes`, the source at `path`, closed over its `use`s against
/// `repository`, the checkout its modules resolve in.
pub fn pinned_source(path: &Path, bytes: Vec<u8>, module: &str, repository: Option<&Path>)
    -> Result<PinnedSource, String>
{
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let mut pinned = text.as_bytes().to_vec();
    let mut uses = Vec::new();
    let mut read = vec![path.to_path_buf()];
    if !crate::selfhost::scan_use_deps(&text).is_empty() {
        let repository = repository
            .ok_or_else(|| format!("{} uses modules and no checkout owns it", path.display()))?;
        let closure = crate::selfhost::module_closure(&text, module, repository)
            .map_err(|error| error.to_string())?;
        for used in closure {
            pinned.extend_from_slice(b"\0use ");
            pinned.extend_from_slice(used.name.as_bytes());
            pinned.push(0);
            pinned.extend_from_slice(used.source.as_bytes());
            read.push(used.path);
            uses.push((used.name, used.source));
        }
    }
    Ok(PinnedSource { text, uses, pinned, read })
}
```

The checks themselves. `check_source` is the compile stage, over bytes the
caller already closed; `load_seed` reads the pinned program and holds it to
its row; `load` is the whole check for a host that holds no request: the
row, the source on disk closed over its uses, and the program.

<a name="chunk-pin-check"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-check`</sub>

```rust {#pin-check file=src/pin.rs}
/// `bytes`, the text of the source `row` names, after the row's prefix files
/// read under `root`, each followed by a newline: the text a row with a
/// prefix pins, and the one a compile held to that row is handed. Also the
/// prefix files read, in order. A prefix file that does not read refuses at
/// the load stage by its own path.
pub fn composed(root: &Path, row: &PinRow, bytes: Vec<u8>) -> Result<(Vec<u8>, Vec<PathBuf>), PinMismatch> {
    let (mut composed, mut parts) = (Vec::new(), Vec::new());
    for part in &row.prefix {
        let part = root.join(part);
        composed.extend(std::fs::read(&part).map_err(|error| {
            refusal(&row.module, &row.entry, PinStage::Load, PinFact::Source, &part, "", error.to_string())
        })?);
        composed.push(b'\n');
        parts.push(part);
    }
    composed.extend(bytes);
    Ok((composed, parts))
}

/// The source check: `pinned`, a source at `path` closed over its uses,
/// against the row's `source_hash`. Its digest when it holds.
pub fn check_source(manifest: &PinManifest, row: &PinRow, stage: PinStage, path: &Path, pinned: &[u8])
    -> Result<String, PinMismatch>
{
    let found = manifest.digest(pinned);
    if found != row.source_hash {
        return Err(refusal(&row.module, &row.entry, stage, PinFact::SourceHash, path,
            row.source_hash.clone(), found));
    }
    Ok(found)
}

/// A pinned program read from its root and held to its row.
#[derive(Clone, Debug)]
pub struct PinnedSeed {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub digest: String,
}

/// The load check: the program `row` names, read under `root`, against the
/// row's `seed_hash`.
pub fn load_seed(root: &Path, manifest: &PinManifest, row: &PinRow) -> Result<PinnedSeed, PinMismatch> {
    let path = root.join(&row.seed);
    let bytes = std::fs::read(&path).map_err(|error| {
        refusal(&row.module, &row.entry, PinStage::Load, PinFact::Seed, &path, "", error.to_string())
    })?;
    let digest = manifest.digest(&bytes);
    if digest != row.seed_hash {
        return Err(refusal(&row.module, &row.entry, PinStage::Load, PinFact::SeedHash, &path,
            row.seed_hash.clone(), digest));
    }
    Ok(PinnedSeed { path, bytes, digest })
}

/// A pinned entry loaded from its root: its row, its source closed over its
/// uses and that closure's digest, and its program.
#[derive(Clone, Debug)]
pub struct PinnedLoad {
    pub manifest: PathBuf,
    pub hash_alg: String,
    pub row: PinRow,
    pub source: PinnedSource,
    pub source_digest: String,
    pub seed: PinnedSeed,
}

impl PinnedLoad {
    /// The installed program's identity, as a pinned compile answers it:
    /// `<hash_alg>:<seed hash>`.
    pub fn program(&self) -> String {
        format!("{}:{}", self.hash_alg, self.seed.digest)
    }
}

/// The whole check for a host that holds no request: `module.entry`'s row
/// at `root`, the source it names closed over its uses against `repository`,
/// and the program it names. Every fact is checked at the load stage, in
/// that order, and the first that does not hold is the refusal.
pub fn load(root: &Path, module: &str, entry: &str, repository: Option<&Path>) -> Result<PinnedLoad, PinMismatch> {
    let stage = PinStage::Load;
    let manifest = PinManifest::read(root, module, entry, stage)?;
    let row = manifest.row(module, entry, stage)?;
    let path = root.join(&row.source);
    let unreadable = |found: String| refusal(module, entry, stage, PinFact::Source, &path, "", found);
    let bytes = std::fs::read(&path).map_err(|error| unreadable(error.to_string()))?;
    let (composed, parts) = composed(root, &row, bytes)?;
    let mut source = pinned_source(&path, composed, module, repository).map_err(unreadable)?;
    source.read.splice(1..1, parts);
    let source_digest = check_source(&manifest, &row, stage, &path, &source.pinned)?;
    let seed = load_seed(root, &manifest, &row)?;
    Ok(PinnedLoad {
        manifest: manifest.path.clone(), hash_alg: manifest.hash_alg.clone(),
        row, source, source_digest, seed,
    })
}
```

The checks are proved on a scratch root, where each fact can be broken
alone.

<a name="chunk-pin-tests"></a><sub>[`src/pin.rs`](../../crates/x0k-plan/src/pin.rs) · `#pin-tests`</sub>

```rust {#pin-tests file=src/pin.rs}
#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "module Pinned\nlet main : Nat = 7\n";
    const SEED: &[u8] = b"{\"a compiled\": \"bundle\"}";

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(bytes))
    }

    /// A root pinning `Pinned.main`: its source, its program, and the row
    /// that records both.
    fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("kernel")).unwrap();
        std::fs::write(root.path().join("pinned.gls"), SOURCE).unwrap();
        std::fs::write(root.path().join("pinned.dump.json"), SEED).unwrap();
        std::fs::write(root.path().join(MANIFEST), serde_json::to_vec(&json!({
            "hash_alg": "sha256", "version": 1,
            "entries": [{
                "module": "Pinned", "entry": "main", "op_tags": {},
                "source": "pinned.gls", "source_hash": sha256(SOURCE.as_bytes()),
                "seed": "pinned.dump.json", "seed_hash": sha256(SEED),
            }],
        })).unwrap()).unwrap();
        root
    }

    #[test]
    fn a_matching_pin_loads_its_program() {
        let root = root();
        let loaded = load(root.path(), "Pinned", "main", None).expect("the pin holds");
        assert_eq!(loaded.seed.bytes, SEED);
        assert_eq!(loaded.source.pinned, SOURCE.as_bytes(), "a source that uses nothing hashes as itself");
        assert_eq!(loaded.program(), format!("sha256:{}", sha256(SEED)));
    }

    #[test]
    fn each_broken_fact_refuses_by_name() {
        let root = root();
        let refused = |fact: PinFact, stage: PinStage, file: &str| {
            let mismatch = load(root.path(), "Pinned", "main", None).expect_err("a broken fact refuses");
            assert_eq!((mismatch.fact, mismatch.stage), (fact, stage), "{mismatch}");
            assert_eq!((mismatch.module.as_str(), mismatch.entry.as_str()), ("Pinned", "main"));
            assert!(mismatch.path.ends_with(file), "{mismatch}");
            mismatch
        };

        std::fs::write(root.path().join("pinned.dump.json"), b"another program").unwrap();
        let seed = refused(PinFact::SeedHash, PinStage::Load, "pinned.dump.json");
        assert_eq!((seed.pinned.as_str(), seed.found.as_str()), (sha256(SEED).as_str(), sha256(b"another program").as_str()));
        assert!(seed.to_string().contains("the pin records seed hash"), "{seed}");
        std::fs::remove_file(root.path().join("pinned.dump.json")).unwrap();
        refused(PinFact::Seed, PinStage::Load, "pinned.dump.json");

        std::fs::write(root.path().join("pinned.gls"), format!("{SOURCE}-- edited\n")).unwrap();
        let source = refused(PinFact::SourceHash, PinStage::Load, "pinned.gls");
        assert!(source.to_string().contains("the pin records source hash"), "{source}");
        std::fs::remove_file(root.path().join("pinned.gls")).unwrap();
        assert!(refused(PinFact::Source, PinStage::Load, "pinned.gls").to_string().contains("pinned.gls is unreadable"));

        let unpinned = load(root.path(), "Pinned", "other", None).expect_err("no row");
        assert_eq!(unpinned.fact, PinFact::Pin);
        assert_eq!(unpinned.to_string(), format!("no pin for Pinned.other in {}", root.path().join(MANIFEST).display()));
        std::fs::write(root.path().join(MANIFEST), b"not json").unwrap();
        refused(PinFact::Manifest, PinStage::Load, MANIFEST);
    }

    #[test]
    fn the_compile_stage_checks_the_source_it_is_handed() {
        let root = root();
        let manifest = PinManifest::read(root.path(), "Pinned", "main", PinStage::Compile).unwrap();
        let row = manifest.row("Pinned", "main", PinStage::Compile).unwrap();
        let path = root.path().join(&row.source);
        assert_eq!(check_source(&manifest, &row, PinStage::Compile, &path, SOURCE.as_bytes()),
            Ok(sha256(SOURCE.as_bytes())));
        let asked = format!("{SOURCE}-- not the pinned source\n");
        let mismatch = check_source(&manifest, &row, PinStage::Compile, &path, asked.as_bytes()).unwrap_err();
        assert_eq!((mismatch.stage, mismatch.fact), (PinStage::Compile, PinFact::SourceHash));
        assert_eq!(mismatch.found, sha256(asked.as_bytes()));
        assert_eq!(PinMismatch::from_json(&mismatch.to_json()), Some(mismatch));
    }

    /// A pin covers the modules its source uses: the pin taken over the
    /// closure proves, and an edit to the used module alone refuses it.
    #[test]
    fn an_edit_to_a_used_module_moves_the_pin() {
        let checkout = tempfile::tempdir().unwrap();
        let modules = checkout.path().join("substrate/crates/platform/gls");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(modules.join("Helper.gls"), "module Helper\n").unwrap();
        let cell = checkout.path().join("cell");
        std::fs::create_dir_all(cell.join("kernel")).unwrap();
        let text = "module Uses\nuse Helper\n";
        std::fs::write(cell.join("uses.gls"), text).unwrap();
        std::fs::write(cell.join("uses.dump.json"), SEED).unwrap();

        let source = pinned_source(&cell.join("uses.gls"), text.as_bytes().to_vec(), "Uses", Some(checkout.path())).unwrap();
        assert_eq!(source.uses, vec![("Helper".to_string(), "module Helper\n".to_string())]);
        assert_eq!(source.pinned, b"module Uses\nuse Helper\n\0use Helper\0module Helper\n");
        assert!(pinned_source(&cell.join("uses.gls"), text.as_bytes().to_vec(), "Uses", None)
            .unwrap_err().contains("no checkout owns it"));
        std::fs::write(cell.join(MANIFEST), serde_json::to_vec(&json!({
            "hash_alg": "blake3",
            "entries": [{
                "module": "Uses", "entry": "main", "op_tags": {},
                "source": "uses.gls", "source_hash": blake3::hash(&source.pinned).to_hex().to_string(),
                "seed": "uses.dump.json", "seed_hash": blake3::hash(SEED).to_hex().to_string(),
            }],
        })).unwrap()).unwrap();
        load(&cell, "Uses", "main", Some(checkout.path())).expect("the closure the pin was taken over proves");

        std::fs::write(modules.join("Helper.gls"), "module Helper\n-- edited\n").unwrap();
        let refusal = load(&cell, "Uses", "main", Some(checkout.path())).expect_err("an edited used module must refuse");
        assert_eq!(refusal.fact, PinFact::SourceHash, "{refusal}");
    }

    /// A row with a prefix pins the prefix files and the source as one
    /// text: the load reads them so, a compile is handed them so, and an
    /// edit to a prefix file alone refuses.
    #[test]
    fn a_row_with_a_prefix_pins_the_composed_text() {
        let root = root();
        std::fs::write(root.path().join("shared.gls"), "let shared : Nat = 1").unwrap();
        let composed_text = format!("let shared : Nat = 1\n{SOURCE}");
        let row = |prefix: J| serde_json::to_vec(&json!({
            "hash_alg": "sha256",
            "entries": [{
                "module": "Pinned", "entry": "main", "op_tags": {}, "prefix": prefix,
                "source": "pinned.gls", "source_hash": sha256(composed_text.as_bytes()),
                "seed": "pinned.dump.json", "seed_hash": sha256(SEED),
            }],
        })).unwrap();
        std::fs::write(root.path().join(MANIFEST), row(json!(["shared.gls"]))).unwrap();

        let loaded = load(root.path(), "Pinned", "main", None).expect("the composed text is what the row pins");
        assert_eq!(loaded.source.text, composed_text);
        assert_eq!(loaded.source.read, [root.path().join("pinned.gls"), root.path().join("shared.gls")]);

        // The compile stage hashes what it is handed: the composed text
        // holds, and the bare source of a row with a prefix does not.
        let manifest = PinManifest::read(root.path(), "Pinned", "main", PinStage::Compile).unwrap();
        let pinned = manifest.row("Pinned", "main", PinStage::Compile).unwrap();
        assert_eq!(pinned.prefix, ["shared.gls"]);
        let path = root.path().join("pinned.gls");
        let (handed, _) = composed(root.path(), &pinned, SOURCE.as_bytes().to_vec()).unwrap();
        assert!(check_source(&manifest, &pinned, PinStage::Compile, &path, &handed).is_ok());
        let bare = check_source(&manifest, &pinned, PinStage::Compile, &path, SOURCE.as_bytes()).unwrap_err();
        assert_eq!(bare.fact, PinFact::SourceHash);

        std::fs::write(root.path().join("shared.gls"), "let shared : Nat = 2").unwrap();
        assert_eq!(load(root.path(), "Pinned", "main", None).unwrap_err().fact, PinFact::SourceHash);
        std::fs::remove_file(root.path().join("shared.gls")).unwrap();
        let absent = load(root.path(), "Pinned", "main", None).unwrap_err();
        assert_eq!((absent.fact, absent.path.ends_with("shared.gls")), (PinFact::Source, true), "{absent}");
        std::fs::write(root.path().join(MANIFEST), row(json!("shared.gls"))).unwrap();
        assert_eq!(load(root.path(), "Pinned", "main", None).unwrap_err().fact, PinFact::Manifest);
    }
}
```

The server's half is proved over the line, against a pin a real root
records: Servitor's route entry, copied with its source, its program and
the manifest into a scratch root the server is pointed at, where each file
can be broken without touching the tree. A matching pin installs the
program its row names; a source that is not the pinned one is refused at
compile; a program that is not the pinned one is refused at load; and
each refusal reads back as the typed value, naming the entry.

<a name="chunk-pin-server-tests"></a><sub>[`tests/vm_server_pins.rs`](../../crates/x0k-plan/tests/vm_server_pins.rs) · `#pin-server-tests`</sub>

```rust {#pin-server-tests file=tests/vm_server_pins.rs}
//! A compile held to its pin, over the line: answered by the pinned program,
//! or refused by name at compile and at load (vm-server, "Pins").
// Servitor's route entry is the pin under test, so the test needs the x0k
// checkout (`x0k-checkout` in Cargo.toml).
#![cfg(feature = "x0k-checkout")]
// Each test runs vm_server as a process: rung 2 (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

use serde_json::{json, Value as J};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use x0k_plan::pin::{PinFact, PinManifest, PinMismatch, PinStage, MANIFEST};
use x0k_plan::protocol::{Failure, PIN_CHECK};

const MODULE: &str = "Route";
const ENTRY: &str = "route_decide";

fn servitor() -> PathBuf {
    Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("../../../cells/servitor")
}

/// A scratch root holding the route entry's source, program and the manifest
/// that records them, and the source's text.
fn scratch_root() -> (tempfile::TempDir, String) {
    let real = servitor();
    let manifest = PinManifest::read(&real, MODULE, ENTRY, PinStage::Load).expect("the tree records its pins");
    let row = manifest.row(MODULE, ENTRY, PinStage::Load).expect("the route entry is pinned");
    let root = tempfile::tempdir().expect("a scratch root");
    for file in [row.source.as_str(), row.seed.as_str(), MANIFEST] {
        let target = root.path().join(file);
        std::fs::create_dir_all(target.parent().expect("a file has a parent")).expect("a directory");
        std::fs::copy(real.join(file), target).expect("the pinned file copies");
    }
    let source = std::fs::read_to_string(real.join(&row.source)).expect("the route source reads");
    (root, source)
}

struct Server {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Server {
    fn at(root: &Path) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vm_server"))
            .env("SERVITOR_ROOT", root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("vm_server starts");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Server { child, stdin, stdout }
    }

    fn ask(&mut self, request: J) -> J {
        self.stdin.write_all(format!("{request}\n").as_bytes()).and_then(|_| self.stdin.flush())
            .expect("vm_server accepts a request");
        let mut line = String::new();
        assert_ne!(self.stdout.read_line(&mut line).expect("vm_server answers"), 0, "vm_server died");
        serde_json::from_str(line.trim_end()).expect("vm_server answers JSON")
    }

    fn compile_pinned(&mut self, source: &str, entry: &str) -> J {
        self.ask(json!({"op": "compile", "source": source, "module": MODULE, "entry": entry, "pin": true}))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The refusal an answer carries, read back as the typed value.
fn refusal(answer: &J) -> PinMismatch {
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["failure"]["kind"], "pin_mismatch", "{answer}");
    match Failure::from_answer(answer) {
        Some(Failure::PinMismatch(mismatch)) => mismatch,
        other => panic!("not a pin refusal: {other:?} from {answer}"),
    }
}

#[test]
fn a_matching_pin_is_answered_by_its_pinned_program() {
    let (root, source) = scratch_root();
    let row = PinManifest::read(root.path(), MODULE, ENTRY, PinStage::Load).unwrap()
        .row(MODULE, ENTRY, PinStage::Load).unwrap();
    let mut server = Server::at(root.path());
    let hello = server.ask(json!({"op": "hello"}));
    assert!(hello["capabilities"].as_array().unwrap().iter().any(|named| named == PIN_CHECK), "{hello}");

    let answer = server.compile_pinned(&source, ENTRY);
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["program"], format!("sha256:{}", row.seed_hash), "the pin's program, named by its seed");
    assert_eq!(answer["pin"]["seed_hash"], row.seed_hash.as_str());
    assert_eq!(answer["op_tags"], row.op_tags);
    // Installed under that name: a start naming it runs it (one step is
    // enough to know it was found).
    let started = server.ask(json!({"op": "start", "program": answer["program"], "budget": null,
        "limits": {"steps": 1}}));
    assert!(!started.to_string().contains("unknown program"), "{started}");
}

#[test]
fn a_source_that_is_not_the_pinned_one_is_refused_at_compile() {
    let (root, source) = scratch_root();
    let mut server = Server::at(root.path());
    let edited = format!("{source}\n-- one comment is enough\n");
    let mismatch = refusal(&server.compile_pinned(&edited, ENTRY));
    assert_eq!((mismatch.module.as_str(), mismatch.entry.as_str()), (MODULE, ENTRY));
    assert_eq!((mismatch.stage, mismatch.fact), (PinStage::Compile, PinFact::SourceHash), "{mismatch}");
    assert!(mismatch.path.ends_with("orchestrator/route.gls"), "{mismatch}");

    let unpinned = refusal(&server.compile_pinned(&source, "no_such_entry"));
    assert_eq!((unpinned.stage, unpinned.fact), (PinStage::Compile, PinFact::Pin), "{unpinned}");
    assert_eq!(unpinned.entry, "no_such_entry");

    let both = server.ask(json!({"op": "compile", "source": source, "module": MODULE, "entry": ENTRY,
        "pin": true, "recipe": "recipe:blake3:00"}));
    assert_eq!(both["failure"]["kind"], "invalid_input", "{both}");
}

#[test]
fn a_program_that_is_not_the_pinned_one_is_refused_at_load() {
    let (root, source) = scratch_root();
    let row = PinManifest::read(root.path(), MODULE, ENTRY, PinStage::Load).unwrap()
        .row(MODULE, ENTRY, PinStage::Load).unwrap();
    let seed = root.path().join(&row.seed);
    let mut altered = std::fs::read(&seed).unwrap();
    altered.extend_from_slice(b"\n");
    std::fs::write(&seed, &altered).unwrap();

    let mut server = Server::at(root.path());
    let mismatch = refusal(&server.compile_pinned(&source, ENTRY));
    assert_eq!((mismatch.stage, mismatch.fact), (PinStage::Load, PinFact::SeedHash), "{mismatch}");
    assert_eq!((mismatch.module.as_str(), mismatch.entry.as_str()), (MODULE, ENTRY));
    assert_eq!(mismatch.pinned, row.seed_hash);
    assert_ne!(mismatch.found, row.seed_hash);
    assert_eq!(mismatch.path, seed.display().to_string());

    std::fs::remove_file(&seed).unwrap();
    let absent = refusal(&server.compile_pinned(&source, ENTRY));
    assert_eq!((absent.stage, absent.fact), (PinStage::Load, PinFact::Seed), "{absent}");
}
```

## Budgets

A tail loop runs in constant space, so a program that never ends runs
until something stops it. The server has always bounded each request
(`X0K_VM_REQUEST_STEPS`, default 2^34 machine steps), which keeps one
divergent body from holding the server. That bound is the server's. A
host also needs one of its own: how much an **execution** may spend, set
when it starts and carried across its suspensions, so a run that has
spent what its caller would pay for stops, says so in a form a program
reads, and can go on if the caller decides to pay more.

`start`, `restore` and `resume` take `limits`, a budget for each
resource the execution names:

```json
{"op": "start", "arg": ..., "execution": "e1", "limits": {"steps": 2000000, "memory": 268435456}}
```

- `steps` is machine steps; `memory` is bytes the machine builds (§ "A
  memory budget counts what is built").
- On `start` and `restore`, each limit is the execution's budget of that
  resource. A resource it does not name has none.
- Every suspension of the execution keeps what was left of each budget
  when it suspended. A `resume` spends from that; a limit it names
  replaces that resource's, which is how a caller grants a new budget,
  and a resource it does not name keeps what it had.
- Each request may spend the least of the execution's remaining steps
  and the server's per-request step bound, and build the least of the
  execution's remaining memory and the server's per-request memory bound.
  Its answer says what it `spent` of both, `{"steps": s, "memory": m}`,
  and, for each resource under a budget, what is `remaining`.
- Every other request is held to the server's per-request bounds too.
  A `compile` may carry `limits` of its own, which lower the server's
  bounds for that request and never raise them; it belongs to no
  execution, so nothing carries over and nothing is `remaining`. Its
  answer says what it `spent` of memory (§ "The request memory bound").
- A limit the server does not enforce is refused as `invalid_input`,
  never ignored: a client that asks for a bound must not believe it has
  one. The hello answer's `limits.execution` lists the limits a server
  enforces, and a server from before memory budgets refuses `memory`.

A request that reaches a bound is answered:

```json
{"ok": false, "error": "execution step budget exceeded (limit=1200)",
 "failure": {"kind": "budget_exhausted", "resource": "steps", "scope": "execution",
             "budget": 1200, "consumed": 1200, "resumable": true, "k": 7, "execution": "e1"}}
```

`resource` says which budget it was, `steps` or `memory`. `scope` says
whose bound it was: `execution` when the execution's remaining budget was
the smaller, `request` when the server's per-request bound of that
resource was, or the request was a `compile`, which belongs to no
execution and has nothing to resume. `budget` is what the request was allowed and
`consumed` what it spent before it was stopped. A step exhaustion
consumes exactly its budget; a memory exhaustion consumes more, by what
the step that crossed the budget built, since the machine compares
between steps (`x0k:implementation/plan-vm/machine`, "Every run has a
step budget"). `resumable` is true when the request was a `resume`: the
suspension it named, `k`, is held again exactly as it was, and a `resume`
of `k` with a larger `limits` runs the same segment from the same
boundary. A `start` that is stopped holds nothing (start it again with a
larger budget); a `request`-scope exhaustion of a `resume` is resumable
on a server with a larger per-request bound, by `snapshot` and
`restore`. The error text of a `request`-scope step exhaustion is what it
was before the kinds existed; a `request`-scope memory exhaustion reads
`vm_server request memory budget exceeded (limit=N bytes)`.

### A budget never changes what a segment costs

`graded-introspection` §4 makes a step an address: a segment's reduction
is deterministic in cost as well as in result under one machine
configuration. A budget must not move that address, and it does not. The
server meters a request with the machine's step allowance
(`x0k:implementation/plan-vm/machine`, "Every run has a step budget"),
which every top-level run of the request is compared against and draws
down; it is never an input to what a run reduces. The jet seam's argument
normalization is charged to the run like any other step, and a seam run's
ceiling is the smaller of the seam's own guard and what is left: a run
that ends under the budget left every seam run room for its whole cost, so
whether a jet fires does not depend on a budget either, and a seam run the
budget stops stops the request as any step past it would. So a
segment that ends under a budget ends exactly as it ends with none, and
its `spent` is the same number. A segment that does not end under it
leaves nothing behind: its tables close with the request and no value is
changed in place, so the retry costs what the first attempt would have.
The contract's clauses B1 to B3 check all three, and B4 and B5 check them
for memory.

### A memory budget counts what is built

A memory budget has to meet the same rule: the same number every time,
under one configuration, and cheap enough to count on the machine's
hottest path. The process's own measures fail the first test. Resident
memory and the allocator's statistics depend on what the allocator keeps
cached, on when the sharing table sweeps its dead keys, and on every other
execution the same server holds, so one segment would read differently
from one run to the next. The live heap of an execution is not a function
of its segment at all: a host that holds a snapshot or a handle keeps the
values it reaches alive.

So the machine counts, as it counts steps, the bytes its value
constructors build: each application, law, pin and natural node, and the
limbs of each natural above a word (`x0k:implementation/plan-vm/machine`,
"The value model"). The count is **gross**: a node built and freed a step
later stays counted, as a step taken stays taken. That is what makes it a
function of the segment, and it is the bound a host needs, since the heap
a request can grow by is at most what it builds; counting the live heap
instead would need a collector's accounting on every step, and would
still not be the same number from one run to the next. A machine cache
that builds values (a law's compiled plan, a pin made for a bare law)
builds them uncounted, so a cold server and a warm one count a segment
alike, and a planned law call and an interpreted one count the same
bytes. The count costs one add per constructor and one compare per step
(§ "What it costs" below).

A budget is a ceiling only between steps. One step can build more than
any budget leaves (`Mul` squares a width, `Bex 2^40` is 128 GiB), so the
machine also refuses to build any natural wider than its **width bound**
(`limits.nat_bits` in the hello, 2^32 bits unless `X0K_VM_NAT_BITS` says
otherwise), before it allocates, as a `resource_limit` failure whose
`resource` is `natural width (bits)`. That bound is the host's safety
net, not an execution's budget: it holds for every request, budgeted or
not, and below it no answer changes.

### The request memory bound

An execution's memory budget is the caller's to set, and a caller that
sets none was bounded only by the width bound per natural and by its
steps. So the server also bounds what every request may build, as it
bounds what every request may step: `X0K_VM_REQUEST_MEMORY` bytes, counted
as an execution's are, `none` for no bound, by default
`DEFAULT_REQUEST_MEMORY`, 2^36 (64 GiB). A client that sends no `limits`,
an old one included, gets the default.

A compile is the request this is for: it reduces the compiler over a
source the client chose, with no execution around it. Its count is the
compile's own, and it must not depend on what a cache held, or a source
a bounded server refuses cold would be answered warm once any unbounded
compile site had cached it. Three caches stand between a compile and its
runs, and none of them moves the count:

- **The cog cache** (`x0k:implementation/plan-vm/self-host`, "One cache,
  wherever we compile") records with each answer what its compile
  built, and a hit charges that (`eval::charge_memory`), for a module's
  assembler and for an entry's bundle alike. The compiler image it loads
  once is loaded outside the count, and a compile's loading is kept apart
  from whatever sharing the caller holds.
- **The compile memo** (a recipe this server already answered, b2387edd)
  charges what the compile it stands for built, before it installs
  anything.
- **The plan caches** (a law's compiled plan, a pin made for a bare law)
  build uncounted, as they always have (§ "A memory budget counts what is
  built").

So a compile counts the same bytes cold, warm, half warm and from the
memo, and a bound that refuses it on one path refuses it on all of them;
the refusal's `consumed` is at least the bound, and a hit's is its whole
count, charged at once. A pinned cog is not compiled at all: its answer
is read from the checkout, whatever the cache holds, and counts only what
installing it builds. A compile answers `spent: {"memory": m}` and no
steps: a hit takes none, and steps are not charged for one.

**Choosing the default.** Cold compiles through this server's compile
path, measured on arca on 2026-10-04 (bytes built, and the server's peak
resident set, which includes the 1.37 GB a cold start spends arming the
body jets):

| compile | built | peak |
|---|---|---|
| `work-loop-sense-survey.gls`, the largest drive compile by steps | 16.1 GB | 1.4 GB |
| `rite-validator.gls`, the largest pinned cog | 22.7 GB | 1.4 GB |
| `Compiler.gls`, the compiler compiling itself | 47.2 GB | 6.6 GB |
| `servitor-surface.gls`, the largest generated module | 48.0 GB | 6.8 GB |
| `triage/gls/fold.gls`, the largest cell | 53.1 GB | 4.8 GB |
| a source nested 3,000 deep (`BPLAN.add 1 (…)`) | 5.5 GB | 1.4 GB |
| nested 6,000 deep | 12.7 GB | 3.9 GB |
| nested 12,000 deep | 31.9 GB | 14.2 GB |

The default has to sit above every real compile in the tree, the
self-compile and the largest cell included, which builds 53.1 GB: 2^36 is
1.3 times that, three times the largest cog, and four times the largest
drive. A request can grow the heap by at most what it builds, so 2^36
also bounds one request to a quarter of arca's 256 GB, which is what
keeps a hostile request from endangering the host; a larger power of two
would let one request take half of it.

The table also says what the default cannot do. The count is gross, and
a deep source is costly in **live** memory, not in building: its live
set grows with the square of the depth, so 12,000 deep peaks at 14.2 GB
having built 31.9 GB, less than any of the large real compiles. No gross
bound refuses it without refusing those. The default keeps a request's
heap growth bounded; a host that serves untrusted sources, or runs under
a tighter memory cap than the host's, sets `X0K_VM_REQUEST_MEMORY` (or a
compile's `limits.memory`) to what it can afford: at 2^33, the
12,000-deep source is refused in 10 to 25 s on a loaded arca, without
the server's resident set leaving its start-up 1.4 GB. That is below what the larger
drives and cogs build cold, so it suits a server of untrusted sources,
not Servitor's (a pinned cog is answered from its pin and never compiled,
but a source that has moved past its pin is compiled). Bounding the live
set itself is open (§ "What is open").

### What it costs

Measured with `compile_profile --bench small` on arca on 2026-10-04
(instructions retired, user space, least of five, each run its own
process), on release builds of one tree before and after this change; the
set's pinned compiler seed and kernel source had moved since its
baselines were recorded, so the two builds ran one re-pinned copy of the
set rather than being compared with the baselines:

| case | steps | before | after | change |
|---|---|---|---|---|
| `world-fold-quarter` | 18,117,645 | 4,809,218,232 | 4,869,075,273 | +1.24% |
| `kernel-cog` | 14,223,274 | 3,864,838,131 | 3,916,186,213 | +1.33% |
| `c09-strategies-cog` | 51,947,015 | 13,333,539,323 | 13,503,303,086 | +1.27% |

The steps are the same on both sides, as they must be. About 0.9 points
are the constructors' adds (three instructions each, the thread pointer,
the offset and the add); a build with them taken out measured +0.7 to
+0.8%, of which a compare of the count on every step was 0.4, and that
compare is now made only by a run with a ceiling (the loop folds it into
the step budget's one compare, so an unbounded run pays nothing for it).
The width guard on `Inc` and `Add` measured under 0.05%. The cost is a
deliberate one, past the contract's 0.5% instruction threshold
(`x0k:implementation/plan-vm/contract`, "What a benchmark is"), and it is
what a deterministic memory measure costs on a machine that builds a node
on most steps.

<a name="chunk-protocol-budgets"></a><sub>[`src/protocol.rs`](../../crates/x0k-plan/src/protocol.rs) · `#protocol-budgets`</sub>

```rust {#protocol-budgets}
/// Whose bound a budget exhaustion met.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetScope {
    /// The execution's remaining budget was the smaller bound.
    Execution,
    /// The server's per-request bound was.
    Request,
}

impl BudgetScope {
    pub fn as_str(self) -> &'static str {
        match self {
            BudgetScope::Execution => "execution",
            BudgetScope::Request => "request",
        }
    }
}

/// What a budget is a budget of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    /// Machine steps.
    Steps,
    /// Bytes the machine's constructors build.
    Memory,
}

impl Resource {
    pub fn as_str(self) -> &'static str {
        match self {
            Resource::Steps => "steps",
            Resource::Memory => "memory",
        }
    }

    fn named(name: &str) -> Option<Resource> {
        match name {
            "steps" => Some(Resource::Steps),
            "memory" => Some(Resource::Memory),
            _ => None,
        }
    }
}

/// A request stopped by a budget it ran under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exhaustion {
    pub resource: Resource,
    pub scope: BudgetScope,
    /// What the request was allowed.
    pub budget: u64,
    /// What it spent before it was stopped.
    pub consumed: u64,
    /// The suspension held again, resumable with a new budget.
    pub resumable: Option<u64>,
    pub execution: Option<String>,
}

impl Exhaustion {
    fn to_json(&self) -> J {
        let mut object = json!({
            "resource": self.resource.as_str(),
            "scope": self.scope.as_str(),
            "budget": self.budget,
            "consumed": self.consumed,
            "resumable": self.resumable.is_some(),
        });
        if let Some(k) = self.resumable {
            object["k"] = json!(k);
        }
        if let Some(execution) = &self.execution {
            object["execution"] = json!(execution);
        }
        object
    }

    /// A failure with no `resource` is a step exhaustion, as every one was
    /// before memory budgets.
    fn from_json(failure: &J) -> Option<Exhaustion> {
        let scope = match failure.get("scope")?.as_str()? {
            "execution" => BudgetScope::Execution,
            "request" => BudgetScope::Request,
            _ => return None,
        };
        let resource = match failure.get("resource").and_then(J::as_str) {
            None => Resource::Steps,
            Some(name) => Resource::named(name)?,
        };
        Some(Exhaustion {
            resource,
            scope,
            budget: failure.get("budget")?.as_u64()?,
            consumed: failure.get("consumed")?.as_u64()?,
            resumable: failure.get("k").and_then(J::as_u64)
                .filter(|_| failure.get("resumable").and_then(J::as_bool) == Some(true)),
            execution: failure.get("execution").and_then(J::as_str).map(str::to_string),
        })
    }
}

impl fmt::Display for Exhaustion {
    /// A `request`-scope exhaustion reads as the server's request bound
    /// always read.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.resource, self.scope) {
            (Resource::Memory, BudgetScope::Execution) => {
                write!(f, "execution memory budget exceeded (limit={} bytes)", self.budget)
            }
            (Resource::Memory, BudgetScope::Request) => {
                write!(f, "vm_server request memory budget exceeded (limit={} bytes)", self.budget)
            }
            (Resource::Steps, BudgetScope::Execution) => {
                write!(f, "execution step budget exceeded (limit={})", self.budget)
            }
            (Resource::Steps, BudgetScope::Request) => {
                write!(f, "vm_server request step budget exceeded (limit={})", self.budget)
            }
        }
    }
}

/// What an execution verb's `limits` grant: each resource it names a
/// budget for, `None` where it names none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub steps: Option<u64>,
    pub memory: Option<u64>,
}

impl Limits {
    /// These limits over what a suspension carried: each resource named
    /// here replaces that one, and the rest keep what they had.
    pub fn over(self, held: Limits) -> Limits {
        Limits { steps: self.steps.or(held.steps), memory: self.memory.or(held.memory) }
    }

    /// The answer's `remaining`: each budgeted resource, `None` when the
    /// execution has no budget at all.
    pub fn to_json(self) -> Option<J> {
        let mut object = serde_json::Map::new();
        if let Some(steps) = self.steps {
            object.insert("steps".into(), json!(steps));
        }
        if let Some(memory) = self.memory {
            object.insert("memory".into(), json!(memory));
        }
        (!object.is_empty()).then_some(J::Object(object))
    }
}

/// The budgets an execution verb's `limits` grant. A limit this server
/// does not enforce is refused, never ignored.
pub fn request_limits(request: &J) -> Result<Limits, Failure> {
    let given = match request.get("limits") {
        None | Some(J::Null) => return Ok(Limits::default()),
        Some(J::Object(given)) => given,
        Some(other) => return Err(Failure::invalid("limits", format!("{other} is not an object of limits"))),
    };
    let mut limits = Limits::default();
    for (name, value) in given {
        let Some(resource) = Resource::named(name) else {
            return Err(Failure::invalid(
                "limits",
                format!("{name:?} is not a limit this vm_server enforces; it enforces \"steps\" and \"memory\""),
            ));
        };
        let Some(amount) = value.as_u64() else {
            let unit = match resource {
                Resource::Steps => "a step count",
                Resource::Memory => "a byte count",
            };
            return Err(Failure::invalid("limits", format!("{name} {value} is not {unit}")));
        };
        match resource {
            Resource::Steps => limits.steps = Some(amount),
            Resource::Memory => limits.memory = Some(amount),
        }
    }
    Ok(limits)
}

/// The bytes one request's runs may build unless `X0K_VM_REQUEST_MEMORY`
/// says otherwise (§ "The request memory bound").
pub const DEFAULT_REQUEST_MEMORY: u64 = 1 << 36;

/// The per-request memory bound `X0K_VM_REQUEST_MEMORY` sets: a byte count,
/// or `none` for no bound (`Ok(None)`); unset, [`DEFAULT_REQUEST_MEMORY`].
/// Any other value is refused with the sentence that says why, and the
/// caller decides what to do about it.
pub fn request_memory_bound() -> Result<Option<u64>, String> {
    match std::env::var("X0K_VM_REQUEST_MEMORY") {
        Err(_) => Ok(Some(DEFAULT_REQUEST_MEMORY)),
        Ok(value) if value.trim() == "none" => Ok(None),
        Ok(value) => value.trim().parse().map(Some).map_err(|_| {
            format!("X0K_VM_REQUEST_MEMORY={value:?} is not a byte count or `none`")
        }),
    }
}
```

## Remembering a pure reduction

The cog cache remembers what a compile built and the compile memo what
this server answered (§ "The request memory bound"); nothing remembered
what a program computed. A pinned program applied to a value and reduced
to a normal form, with no effect yielded on the way, is a function of
the two and of the machine that reduced it: run again, it answers the
same value at the same cost (`graded-introspection` §4). A host asks such
reductions again and again, a sealed body's check of one method or a
route decided over one table, so the server remembers them, across
executions and across servers, keyed by the program's pin and its input.

### What is remembered

A **pure reduction** is a `start` of a content-named program on an `arg`
that ends `done` within its request: no `pending` boundary, no refusal,
no exhausted budget. Only that is stored. A start that reaches an effect
answers its pending boundary as any start does and stores nothing, and
the resumes after it are not starts, so they are never remembered. A
refusal and an exhaustion store nothing either, so the store only ever
holds a finished normal form.

A program is **content-named** when its identity names its bytes:
`blake3:<hex>` of a dumped bundle, or the `<alg>:<seed hash>` a pinned cog
is installed under (§ "The verbs"). That identity is the pin of the key.
A `recipe:` identity names the compile that made an undumpable program,
not the program, so a remembered start of one runs as a plain start and
stores nothing: slower, never wrong.

### The verb: an option on `start`

`start` takes `memo: true`. It is an option rather than a verb of its
own for three reasons.

- A hit has to be the answer the start gives: the same boundary,
  `spent`, `remaining` and `execution`. On the same verb that is true by
  construction, and every client's step decoder reads a hit unchanged.
- Purity is found, not declared. A client asks for a remembered start
  without knowing whether the program reaches an effect, and if it does,
  the pending boundary is answered as always. A `reduce` verb would have
  to refuse that case, and its caller would start again.
- `limits`, `execution` and the budget rules are the start's already.

A remembered start names its input in `arg` alone. One that carries a
`budget` (an argument applied before `arg`, which the key would not name)
or no `arg` is refused as `invalid_input`, as is a `memo` that is not a
boolean (`request_memo`). `memo: false`, or none, is a plain start.

### The key and the value

The **input** half of the key is the BLAKE3 of the seed bytes of `arg`'s
value, the format a snapshot is already named by, so there is no new
encoding. A seed shares a node by identity, so one value spelt with a
table row used twice and spelt with the row written out twice would seed
differently. The server therefore reads `arg` as a tree, one node per
occurrence (`plan_data_from_table`, `plan_data_to_value`), and seeds
that, so two spellings of one value are one input (`canonical_input`). A
remembered start reduces that tree as well, so its cost is the value's,
not the spelling's. Every client in this tree already sends trees, and
for a tree it is the value a plain start loads.

The key also names the **machine**. A cost means something only under one
configuration (§ "The handshake"), and whether a reduction finishes at
all depends on the width bound. So the entry's file name is the BLAKE3,
over length-prefixed parts, of the format (`MEMO_FORMAT`), the machine
(`machine_digest`: the evaluator build, the jet registry and its size,
the jet mode the request reduces under, and the width bound), the pin and
the input. A server under another configuration asks for other names, as
a new compiler asks the cog cache for other keys. The server's own source
is not in the name: the value and its cost are the evaluator's, and the
entry's layout is `MEMO_FORMAT`'s.

The **value** is the seed of the normal form the cold start answered,
read back from its `done` table as a tree. A hit loads it
(`SeedLoadMode::Preserving`) and answers it through the same `done` path
a run's value takes, which dumps it to the same table, byte for byte.

An entry is one file, `<key>.memo`, written atomically: a first line
naming the format and the BLAKE3 of the rest, a header line, and the
seed.

```text
x0k-plan-vm reduction memo 1 <blake3 of the rest>
{"pin": …, "input": …, "machine": …, "steps": s, "memory": m}
<seed bytes>
```

The first line's BLAKE3 covers the header and the seed together, so a
torn write, a flipped bit in a recorded cost or in the value, and a
file copied under another key's name are all detected. The server
removes such an entry and runs the start, which stores it again. A
corrupt entry is never served.

### What a hit costs

A hit charges what the reduction it stands for was charged, as the
compile memo charges what its compile built (§ "The request memory
bound"). An entry records the `spent` of the cold start that stored it:
the steps and bytes its request's runs took, the reduction and the dump
of its answer both. A hit answers the stored value, puts the request's
meter back where the request found it, and charges the record: the step
allowance is drawn down by the recorded steps, and the recorded bytes go
through `eval::charge_memory`. Its `spent` is therefore the cold
`spent`, its `remaining` the budget less that, and the whole answer the
cold one, byte for byte.

A budget has to refuse a hit exactly as it refuses the run, and a total
cannot always say how the run is refused. A step exhaustion consumes its
budget exactly, but a memory exhaustion consumes what the crossing step
built, and a request under both budgets is stopped by whichever it
crosses first. Neither is in a total. So a hit is served only when its
recorded cost is strictly under both what the request may step and what
it may build (`Cost::fits`). A reduction that costs less than both
bounds is never stopped by them, because both counts only grow. Any
other request runs the reduction, and the run is the refusal, byte for
byte, as it is with no memo at all. Cold or warm, then, a remembered
start answers what the run answers: value, `spent`, `remaining` and
failure. The contract's clauses K1 and K2 check both halves.

### Where it lives, and how much

Like the cog cache and the snapshot store, the memo lives with the
**user**: `X0K_VM_MEMO` when it is set (`off` for none), otherwise
`x0k/vm-memo` under the account's platform cache directory, found from
the password database (`selfhost::host_cache_home`). Every server on the
host answers from it, and the key keeps their configurations apart.

It is **bounded**: `X0K_VM_MEMO_BUDGET` bytes, by default
`DEFAULT_MEMO_BUDGET`, 256 MiB, a quarter of the snapshot store's. It
sweeps as the snapshot store does. A memo lists the store at its first
store and counts what it stores on top; when the count passes the budget
it removes the least recently used entries until the rest fit in seven
eighths of it, and a hit counts as a use. An entry larger than the whole
budget is not stored. Eviction only costs time: a start whose entry has
gone runs.

It is the account's **alone**. A remembered value is the normal form of a
program on an input, and either can be private: a route decided over a
table of someone's messages leaves that table's answer in the store. So the
directory is made mode 0700 and each entry 0600, as the cog cache's and the
snapshot store's are (`selfhost::private_dir`, `x0k:implementation/plan-vm/self-host`,
"One cache, wherever we compile"). A directory this account owns that group
or others may reach is tightened to 0700 and used; the entries already in
it are out of reach from then on. A directory another account owns, or one
that cannot be tightened, is not used: every request it would have served
runs without the memo, a `start` with `memo: true` answered as a plain
start, since a cache never refuses work. Each is logged once
(`cache.tightened`, `cache.not_private`) when the crate is built with
`tracing`. The check is made at each recall and each store. The hello still
names `reduction_memo`: a server without its store answers what a server
with it does, only later.

<a name="chunk-memo"></a><sub>[`src/memo.rs`](../../crates/x0k-plan/src/memo.rs) · `#memo`</sub>

```rust {#memo file=src/memo.rs}
//! The reduction memo (`x0k:implementation/plan-vm/vm-server`,
//! "Remembering a pure reduction"): a pinned program's normal form on one
//! input, kept with what reducing it cost, under the program's content
//! identity and the BLAKE3 of the input's seed bytes, per machine
//! configuration. `vm_server` answers a remembered `start` from it; the
//! library half is here so a host that reduces in process can share it.

use serde_json::{json, Value as J};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::datum::{plan_data_from_table, plan_data_to_value};
use crate::eval::{machine_configuration, nat_width_limit, EvalError};
use crate::seed::{load_seed_with_mode, save_seed, SeedLoadMode};
use crate::selfhost::{host_cache_home, private_store, write_atomically, StoreLog};
use crate::value::V;

/// The format every entry names on its first line, and a part of every
/// key: a change to what an entry holds moves it, and the old entries are
/// never asked for again.
pub const MEMO_FORMAT: &str = "x0k-plan-vm reduction memo 1";

/// The bytes the store holds unless `X0K_VM_MEMO_BUDGET` says otherwise,
/// 256 MiB.
pub const DEFAULT_MEMO_BUDGET: u64 = 1 << 28;

/// What a sweep that has to remove anything leaves the store at, in
/// eighths of the budget.
const MEMO_SWEPT_TO: u64 = 7;

/// What a reduction was charged: its machine steps and the bytes its runs
/// built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub steps: u64,
    pub memory: u64,
}

impl Cost {
    /// Whether a request that may take `steps` and build `memory` bytes
    /// finishes a reduction of this cost, in whatever order the reduction
    /// spends them: strictly under both, since both counts only grow.
    pub fn fits(self, steps: u64, memory: u64) -> bool {
        self.steps < steps && self.memory < memory
    }
}

/// Whether a program identity names the program's bytes: `blake3:<hex>` of
/// a dumped bundle, or the `blake3:`/`sha256:` seed hash a pinned cog is
/// installed under. A `recipe:` identity names a compile, not a program.
pub fn content_named(program: &str) -> bool {
    program.strip_prefix("blake3:").or_else(|| program.strip_prefix("sha256:"))
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
}

/// BLAKE3 over length-prefixed parts, as hex.
fn digest(parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hasher.finalize().to_hex().to_string()
}

/// The machine a cost is quoted under, as one digest: the evaluator build,
/// the jet registry and its size, the jet mode this thread reduces under,
/// and the width bound, which decides whether a reduction finishes at all.
pub fn machine_digest() -> String {
    let machine = machine_configuration();
    digest(&[
        machine.build.as_bytes(),
        machine.jet_registry.as_bytes(),
        &(machine.jets as u64).to_le_bytes(),
        machine.jet_mode.as_str().as_bytes(),
        &nat_width_limit().to_le_bytes(),
    ])
}

/// A request's input as the memo reads it: the value `table` spells, built
/// as a tree with one node per occurrence, and that tree's seed bytes. Two
/// spellings of one value, a row shared or written twice, a natural in
/// more hex digits than it needs, are one input.
pub fn canonical_input(table: &J) -> Result<(V, Vec<u8>), EvalError> {
    let refused = |detail: String| EvalError::InvalidInput { context: "memo input", detail };
    let data = plan_data_from_table(table).map_err(|error| refused(error.0))?;
    let value = plan_data_to_value(&data).map_err(|error| refused(error.0))?;
    let seed = save_seed(&value)?;
    Ok((value, seed))
}

/// Where a remembered reduction is found: the program, the input and the
/// machine that reduced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoKey {
    /// The program's content identity ([`content_named`]).
    pub pin: String,
    /// The BLAKE3 hex of the input's seed bytes ([`canonical_input`]).
    pub input: String,
    /// [`machine_digest`] when the key was made.
    pub machine: String,
}

impl MemoKey {
    /// The key for `pin` on the input whose seed bytes are `input_seed`,
    /// under this thread's machine configuration now.
    pub fn new(pin: &str, input_seed: &[u8]) -> MemoKey {
        MemoKey {
            pin: pin.to_string(),
            input: blake3::hash(input_seed).to_hex().to_string(),
            machine: machine_digest(),
        }
    }

    /// The entry's file name.
    pub fn file_name(&self) -> String {
        let parts: [&[u8]; 4] =
            [MEMO_FORMAT.as_bytes(), self.machine.as_bytes(), self.pin.as_bytes(), self.input.as_bytes()];
        format!("{}.memo", digest(&parts))
    }
}

/// One remembered reduction, as its file holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub pin: String,
    pub input: String,
    pub machine: String,
    pub cost: Cost,
    /// The normal form's seed bytes.
    pub value: Vec<u8>,
}

impl Entry {
    /// The file's bytes: a line naming the format and the BLAKE3 of the
    /// rest, then the header on a line of its own, then the seed.
    pub fn encode(&self) -> Vec<u8> {
        let header = json!({
            "pin": self.pin, "input": self.input, "machine": self.machine,
            "steps": self.cost.steps, "memory": self.cost.memory,
        })
        .to_string();
        let mut body = Vec::with_capacity(header.len() + 1 + self.value.len());
        body.extend_from_slice(header.as_bytes());
        body.push(b'\n');
        body.extend_from_slice(&self.value);
        let mut bytes = format!("{MEMO_FORMAT} {}\n", blake3::hash(&body).to_hex()).into_bytes();
        bytes.extend_from_slice(&body);
        bytes
    }

    /// An entry read back, or why the bytes are not one: another format,
    /// bytes that do not hash to their check, or a header that does not
    /// parse.
    pub fn decode(bytes: &[u8]) -> Result<Entry, String> {
        let line_end = |from: &[u8]| from.iter().position(|&byte| byte == b'\n');
        let first = line_end(bytes).ok_or_else(|| "no first line".to_string())?;
        let check = std::str::from_utf8(&bytes[..first]).ok()
            .and_then(|text| text.strip_prefix(MEMO_FORMAT))
            .and_then(|rest| rest.strip_prefix(' '))
            .ok_or_else(|| format!("not a {MEMO_FORMAT:?} entry"))?;
        let body = &bytes[first + 1..];
        if blake3::hash(body).to_hex().as_str() != check {
            return Err("its bytes do not hash to its check".to_string());
        }
        let split = line_end(body).ok_or_else(|| "no header line".to_string())?;
        let header: J = serde_json::from_slice(&body[..split]).map_err(|error| format!("header: {error}"))?;
        let text = |field: &str| header.get(field).and_then(J::as_str).map(str::to_string)
            .ok_or_else(|| format!("header has no {field}"));
        let number = |field: &str| header.get(field).and_then(J::as_u64)
            .ok_or_else(|| format!("header has no {field}"));
        Ok(Entry {
            pin: text("pin")?,
            input: text("input")?,
            machine: text("machine")?,
            cost: Cost { steps: number("steps")?, memory: number("memory")? },
            value: body[split + 1..].to_vec(),
        })
    }
}

/// What a memo has done. A hit and a run answer alike, so a count is the
/// only way to tell them apart from outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoStats {
    pub hits: u64,
    pub misses: u64,
    pub stored: u64,
    /// Entries found corrupt, or filed under a key not their own, and
    /// removed.
    pub dropped: u64,
    /// Entries a sweep removed to keep the store to its budget.
    pub evicted: u64,
}

/// The store of remembered reductions.
pub struct ReductionMemo {
    dir: Option<PathBuf>,
    budget: u64,
    /// The bytes the store held after this memo's last sweep plus what it
    /// has stored since; `None` before its first sweep.
    held: Mutex<Option<u64>>,
    stats: Mutex<MemoStats>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Mark an entry used now; false when it is gone.
fn touch(path: &Path) -> bool {
    fs::File::options()
        .append(true)
        .open(path)
        .and_then(|file| file.set_modified(std::time::SystemTime::now()))
        .is_ok()
}

impl ReductionMemo {
    /// A memo at an explicit directory, holding at most `budget` bytes.
    pub fn at(dir: impl Into<PathBuf>, budget: u64) -> ReductionMemo {
        ReductionMemo { dir: Some(dir.into()), budget, held: Mutex::new(None), stats: Mutex::default() }
    }

    /// No memo: every recall misses and nothing is stored.
    pub fn none() -> ReductionMemo {
        ReductionMemo { dir: None, budget: 0, held: Mutex::new(None), stats: Mutex::default() }
    }

    /// The host's one memo: `X0K_VM_MEMO` when it is set (`off` for none),
    /// otherwise `x0k/vm-memo` under the account's platform cache
    /// directory, holding `X0K_VM_MEMO_BUDGET` bytes (default
    /// [`DEFAULT_MEMO_BUDGET`]).
    pub fn shared() -> ReductionMemo {
        let budget = std::env::var("X0K_VM_MEMO_BUDGET").ok()
            .and_then(|bytes| bytes.trim().parse().ok())
            .unwrap_or(DEFAULT_MEMO_BUDGET);
        match std::env::var_os("X0K_VM_MEMO") {
            Some(dir) if dir == "off" => ReductionMemo::none(),
            Some(dir) => ReductionMemo::at(PathBuf::from(dir), budget),
            None => host_cache_home()
                .map(|cache| ReductionMemo::at(cache.join("x0k").join("vm-memo"), budget))
                .unwrap_or_else(ReductionMemo::none),
        }
    }

    /// Whether there is a store to remember in.
    pub fn enabled(&self) -> bool {
        self.dir.is_some()
    }

    pub fn stats(&self) -> MemoStats {
        *lock(&self.stats)
    }

    fn count(&self, change: impl FnOnce(&mut MemoStats)) {
        change(&mut lock(&self.stats));
    }

    /// The directory to remember in, when it may be used: this account's
    /// alone, mode 0700, tightened if it was wider ([`private_store`]).
    /// Another account's is passed over, and the request runs as if there
    /// were no memo.
    fn store(&self) -> Option<&Path> {
        static LOG: StoreLog = StoreLog::new();
        let dir = self.dir.as_deref()?;
        private_store(dir, "reduction memo", &LOG).then_some(dir)
    }

    /// The normal form remembered under `key`, and what reducing it cost.
    /// An entry that does not verify, or names another key than the one it
    /// is filed under, is removed and reads as absent: never served.
    pub fn recall(&self, key: &MemoKey) -> Option<(V, Cost)> {
        let dir = self.store()?;
        let path = dir.join(key.file_name());
        let Ok(bytes) = fs::read(&path) else {
            self.count(|stats| stats.misses += 1);
            return None;
        };
        let found = Entry::decode(&bytes).ok()
            .filter(|entry| entry.pin == key.pin && entry.input == key.input && entry.machine == key.machine)
            .and_then(|entry| Some((load_seed_with_mode(&entry.value, SeedLoadMode::Preserving).ok()?, entry.cost)));
        match found {
            Some(found) => {
                touch(&path);
                self.count(|stats| stats.hits += 1);
                Some(found)
            }
            None => {
                let _ = fs::remove_file(&path);
                self.count(|stats| {
                    stats.dropped += 1;
                    stats.misses += 1;
                });
                None
            }
        }
    }

    /// Remember that `key` reduced to `value` at `cost`; false when there is
    /// no store, or none this account can keep private, the entry is larger
    /// than the whole budget, or the write failed. Every failure only costs a
    /// later run.
    pub fn remember(&self, key: &MemoKey, value: &V, cost: Cost) -> bool {
        let Some(dir) = self.store() else { return false };
        let Ok(seed) = save_seed(value) else { return false };
        let entry = Entry { pin: key.pin.clone(), input: key.input.clone(), machine: key.machine.clone(), cost, value: seed };
        let bytes = entry.encode();
        if bytes.len() as u64 > self.budget {
            return false;
        }
        let path = dir.join(key.file_name());
        if !write_atomically(&path, &bytes) {
            return false;
        }
        self.count(|stats| stats.stored += 1);
        let mut held = lock(&self.held);
        *held = match held.map(|held| held.saturating_add(bytes.len() as u64)) {
            Some(total) if total <= self.budget => Some(total),
            _ => Some(self.sweep(dir, &path)),
        };
        true
    }

    /// When the store is over its budget, remove the least recently used
    /// entries other than `kept` until the rest fit in `MEMO_SWEPT_TO`
    /// eighths of it, and answer the bytes it holds after. A file another
    /// server removed first is skipped.
    fn sweep(&self, dir: &Path, kept: &Path) -> u64 {
        let Ok(listing) = fs::read_dir(dir) else { return 0 };
        let mut held: Vec<(std::time::SystemTime, u64, PathBuf)> = listing
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "memo"))
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), entry.path()))
            })
            .collect();
        let mut total: u64 = held.iter().map(|(_, len, _)| len).sum();
        if total <= self.budget {
            return total;
        }
        let swept_to = self.budget / 8 * MEMO_SWEPT_TO;
        held.sort();
        let mut evicted = 0;
        for (_, len, path) in held {
            if total <= swept_to {
                break;
            }
            if path != kept && fs::remove_file(&path).is_ok() {
                total -= len;
                evicted += 1;
            }
        }
        self.count(|stats| stats.evicted += evicted);
        total
    }
}
```

The memo's own claims are checked without a server: two spellings of one
value are one input, a remembered value comes back with its cost, a
corrupt or misfiled entry is dropped and never served, the store keeps to
its budget by dropping the least recently used, a key moves with the
machine, and a store is this account's alone. The server's half, that a hit answers and costs what the run
does, is the contract's (`x0k:implementation/plan-vm/contract`, "The
protocol", clauses K1 to K4).

<a name="chunk-memo-tests"></a><sub>[`src/memo.rs`](../../crates/x0k-plan/src/memo.rs) · `#memo-tests`</sub>

```rust {#memo-tests file=src/memo.rs}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{nat_u, val_eq};

    const PIN: &str = "blake3:0000000000000000000000000000000000000000000000000000000000000001";

    fn input(table: J) -> Vec<u8> {
        canonical_input(&table).expect("a data table").1
    }

    fn key(n: u64) -> MemoKey {
        MemoKey::new(PIN, &input(json!({"table": [["n", format!("{n:x}")]], "root": 0})))
    }

    #[test]
    fn two_spellings_of_one_value_are_one_input() {
        let tree = input(json!({"table": [["n", "1"], ["n", "7"], ["a", 0, 1], ["n", "1"], ["n", "7"],
            ["a", 3, 4], ["a", 2, 5]], "root": 6}));
        let shared = input(json!({"table": [["n", "1"], ["n", "7"], ["a", 0, 1], ["a", 2, 2]], "root": 3}));
        let padded = input(json!({"table": [["n", "01"], ["n", "007"], ["a", 0, 1], ["a", 2, 2]], "root": 3}));
        assert_eq!(tree, shared, "a shared row is the value it spells");
        assert_eq!(tree, padded, "so is a natural in more digits than it needs");
        let other = input(json!({"table": [["n", "1"], ["n", "8"], ["a", 0, 1], ["a", 2, 2]], "root": 3}));
        assert_ne!(tree, other);
        assert!(canonical_input(&json!({"table": [["l", "1", 0, 1]], "root": 0})).is_err(), "data only");
        assert!(content_named(PIN) && content_named(&format!("sha256:{}", "a".repeat(64))));
        assert!(!content_named(&format!("recipe:blake3:{}", "a".repeat(64))) && !content_named("blake3:A1"));
    }

    #[test]
    fn a_remembered_reduction_comes_back_with_its_cost() {
        let dir = tempfile::tempdir().unwrap();
        let memo = ReductionMemo::at(dir.path().join("memo"), DEFAULT_MEMO_BUDGET);
        let cost = Cost { steps: 438, memory: 4536 };
        assert!(memo.recall(&key(1)).is_none(), "nothing yet");
        assert!(memo.remember(&key(1), &nat_u(6), cost));
        let (value, recalled) = memo.recall(&key(1)).expect("remembered");
        assert!(val_eq(&value, &nat_u(6)));
        assert_eq!(recalled, cost);
        assert!(memo.recall(&key(2)).is_none(), "another input is another entry");
        let other_program = MemoKey { pin: PIN.replace("01", "02"), ..key(1) };
        assert!(memo.recall(&other_program).is_none(), "another program is another entry");
        assert_eq!(memo.stats(), MemoStats { hits: 1, misses: 3, stored: 1, dropped: 0, evicted: 0 });

        let none = ReductionMemo::none();
        assert!(!none.enabled() && !none.remember(&key(1), &nat_u(6), cost) && none.recall(&key(1)).is_none());
        assert!(Cost { steps: 9, memory: 9 }.fits(10, 10));
        assert!(!cost.fits(438, u64::MAX) && !cost.fits(u64::MAX, 4536), "a cost the bound meets exactly runs");
    }

    #[test]
    fn a_corrupt_entry_is_dropped_and_never_served() {
        let dir = tempfile::tempdir().unwrap();
        let memo = ReductionMemo::at(dir.path(), DEFAULT_MEMO_BUDGET);
        let path = dir.path().join(key(1).file_name());
        let cost = Cost { steps: 438, memory: 4536 };
        type Corruption = (&'static str, fn(&mut Vec<u8>));
        let corruptions: [Corruption; 4] = [
            ("a flipped bit in the value", |bytes| *bytes.last_mut().unwrap() ^= 1),
            ("a recorded cost changed", |bytes| {
                let at = bytes.windows(8).position(|window| window == b"\"steps\":").unwrap();
                bytes[at + 8] = b'9';
            }),
            ("a torn write", |bytes| bytes.truncate(bytes.len() / 2)),
            ("another format", |bytes| bytes[0] = b'y'),
        ];
        for (how, corrupt) in corruptions {
            assert!(memo.remember(&key(1), &nat_u(6), cost));
            let mut bytes = fs::read(&path).unwrap();
            corrupt(&mut bytes);
            fs::write(&path, &bytes).unwrap();
            assert!(memo.recall(&key(1)).is_none(), "{how} is not served");
            assert!(!path.exists(), "{how}: the entry is removed");
        }
        // A whole entry filed under another key's name names its own key.
        assert!(memo.remember(&key(2), &nat_u(7), cost));
        fs::copy(dir.path().join(key(2).file_name()), &path).unwrap();
        assert!(memo.recall(&key(1)).is_none(), "an entry under another key's name is not served");
        assert!(!path.exists());
        assert_eq!(memo.stats().dropped, 5);
        assert!(memo.recall(&key(2)).is_some(), "the entry where it belongs still answers");
    }

    #[test]
    fn the_store_keeps_to_its_budget_and_drops_the_least_recently_used() {
        let dir = tempfile::tempdir().unwrap();
        let cost = Cost { steps: 1, memory: 1 };
        let pause = || std::thread::sleep(std::time::Duration::from_millis(5));
        let size = {
            let probe = ReductionMemo::at(dir.path().join("probe"), DEFAULT_MEMO_BUDGET);
            assert!(probe.remember(&key(0), &nat_u(100), cost));
            fs::metadata(dir.path().join("probe").join(key(0).file_name())).unwrap().len()
        };
        let budget = size * 4;
        let store = dir.path().join("store");
        let memo = ReductionMemo::at(&store, budget);
        for n in 0..4 {
            assert!(memo.remember(&key(n), &nat_u(100 + n), cost));
            pause();
        }
        assert!(memo.recall(&key(0)).is_some(), "a use");
        pause();
        // The fifth entry passes the budget: the sweep keeps three, the one
        // used and the two newest.
        assert!(memo.remember(&key(4), &nat_u(104), cost));
        assert!(memo.recall(&key(1)).is_none() && memo.recall(&key(2)).is_none(), "the least recently used went");
        assert!(memo.recall(&key(0)).is_some() && memo.recall(&key(4)).is_some(), "the used and the newest stay");
        for n in 5..16 {
            assert!(memo.remember(&key(n), &nat_u(100 + n), cost));
            pause();
        }
        let held: u64 = fs::read_dir(&store).unwrap().map(|entry| entry.unwrap().metadata().unwrap().len()).sum();
        assert!(held <= budget, "{held} bytes held over a budget of {budget}");
        assert!(memo.stats().evicted >= 10, "{:?}", memo.stats());
        assert!(memo.recall(&key(15)).is_some(), "the newest is held");
        let small = ReductionMemo::at(dir.path().join("small"), size - 1);
        assert!(!small.remember(&key(0), &nat_u(100), cost), "an entry larger than the budget is not stored");
    }

    #[cfg(unix)]
    #[test]
    fn the_store_is_this_accounts_alone() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        let dir = tempfile::tempdir().unwrap();
        let cost = Cost { steps: 438, memory: 4536 };
        let fresh = dir.path().join("fresh").join("memo");
        let memo = ReductionMemo::at(&fresh, DEFAULT_MEMO_BUDGET);
        assert!(memo.remember(&key(1), &nat_u(6), cost));
        assert_eq!(mode(&fresh), 0o700, "a fresh store is the account's alone");
        assert_eq!(mode(&fresh.join(key(1).file_name())), 0o600, "and so is each entry");

        // A directory this account made 0755 before, with an entry in it, is
        // tightened and used.
        let open = dir.path().join("open");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
        fs::copy(fresh.join(key(1).file_name()), open.join(key(1).file_name())).unwrap();
        let opened = ReductionMemo::at(&open, DEFAULT_MEMO_BUDGET);
        assert!(opened.recall(&key(1)).is_some(), "an over-wide store this account owns answers");
        assert_eq!(mode(&open), 0o700, "once it is tightened");
        assert!(opened.remember(&key(2), &nat_u(7), cost));
        assert_eq!(mode(&open.join(key(2).file_name())), 0o600);

        // Another account's store is passed over: nothing served, nothing stored.
        let other = fs::metadata(&open).unwrap().uid() + 1;
        crate::selfhost::as_owner(other, || {
            assert!(opened.recall(&key(1)).is_none(), "another account's entries are not served");
            assert!(!opened.remember(&key(3), &nat_u(8), cost), "nor is anything stored there");
        });
        assert!(!open.join(key(3).file_name()).exists());
    }

    #[test]
    fn a_key_moves_with_the_machine() {
        let before = key(1);
        let width = nat_width_limit();
        crate::eval::set_nat_width_limit(width / 2);
        let narrower = key(1);
        crate::eval::set_nat_width_limit(width);
        assert_ne!(before.machine, narrower.machine);
        assert_ne!(before.file_name(), narrower.file_name());
        assert_eq!(before, key(1));
    }
}
```

## Versions

The version is one integer. It moves when a change is one an existing
client cannot ignore: a verb removed or renamed, a field whose meaning
changed, a request field a client relies on that an older server would
silently drop. Adding a verb, an optional request field the server
refuses when it cannot honour it, an answer field, or a failure kind does
not move it, because clients ignore answer fields they do not read and
treat unknown kinds as fatal. A server speaks exactly one version; a
breaking change is a new major release of the crate as well
(`plan-vm-public-surface`, Consequences).

| version | what it is |
|---|---|
| 0 | the protocol before the handshake: no `hello`, failures as `error` text only |
| 1 | `hello` with the server's build and machine configuration; typed `failure` on every refusal; execution budgets of steps and memory (`limits`, `spent`, `remaining`, `budget_exhausted`) and the natural width bound (`limits.nat_bits`) |

A version-0 client keeps working against a version-1 server: it never
sends `hello`, and every answer it reads is a superset of what it read.
Memory budgets came to version 1 after step budgets without moving it, by
the rule above: `limits.memory` is an optional request field that a
server without it refuses (it was never ignored), `spent.memory`,
`remaining.memory`, `resource: "memory"` and `limits.nat_bits` are answer
fields, and a failure that names no `resource` is a step exhaustion. A
client that needs a memory budget reads `limits.execution` in the hello
before it asks for one.

The request memory bound came the same way. A client that sends no
`limits` is served as before, under the server's default; `spent` on a
compile, `limits.request_memory`, `limits.compile` and a `request`-scope
memory exhaustion are answer fields. A compile's `limits` is the one
request field an earlier version-1 server would silently drop, since its
compile read no limits, so a client that relies on it reads
`limits.compile` in the hello before it sends one.

The reduction memo (§ "Remembering a pure reduction") is protocol V6 of
the publication plan, and it came without moving the version either.
`memo` is an optional request field, and an earlier version-1 server
silently drops it, but nothing a client reads depends on it: a hit
answers what the start answers, at the same `spent`, so a server that
ignores `memo` differs only in how soon it answers. A client that wants
to know reads the `reduction_memo` capability in the hello. A malformed
`memo` is refused, never ignored. `capabilities` is an answer field, and
a hello without it names none.

The pin check (§ "Pins") is protocol V4 of the publication plan, and it
came the same way. `pin` is an optional request field and `pin_mismatch`
a failure kind; a server refuses a malformed `pin`, and a `pin` beside a
`recipe`, rather than ignore it. An earlier version-1 server silently
drops `pin` and compiles the source when it does not match, which is the
one difference a client relies on, so a client that needs the refusal
reads the `pin_check` capability before it sends one (the client's
`compile_pinned` does).

## The client

A host that drives the VM as a process runs it through this crate's
client, `x0k_plan::client::BevaluateClient`. It shells each `force`
to the server: `compile`, then `start`, then `resume` after every
effect. Each step answers a `StepResp`: a `Pending` effect (its tag, its
argument as data, and an opaque continuation handle `k`) or a `Done`
final value. The continuation is a compiled law and never crosses the
line. Only data and integer handles do, which is what kept a journal
indifferent to which evaluator produced it while there were two. The
name is the legacy Python backend's, `bevaluate`; the client outlived it.

The protocol is the machine's, and launching a server is the host's job.
A host says which binary to start, in what directory and environment,
and what it holds on the process while the client lives (`Launch`).
Servitor's launch, for example, resolves the binary from its own
environment and claims the pid from its orphan reaper
(`x0k:implementation/servitor/rust-host`, "eval_client"). The client
owns everything after the spawn: the pipes, the handshake, every verb,
the step decoder and the kill and wait at drop. It holds the host's
claim until after that wait. A host's errors stay its own: every client
error converts into the host's error type, so a host's callers see the
same error they saw when the client was the host's own code.

Opening a client is a process spawn, so the client counts them. Sharing
one evaluator across the bodies of one walk
(`x0k:implementation/servitor/expression`, "A step whose body is a cog")
is a claim about how many get opened, and a claim about a count is
checked by counting: `evaluator_opens` is the difference a caller
measures across a span it controls.

`start_remembered` is the client's remembered start (§ "Remembering a
pure reduction"). It asks `memo: true` only of a server whose hello named
`reduction_memo`, and a plain start of any other, since the two answer
alike; `run_pure_remembered` is `run_pure` over it. No caller in the tree
is moved onto it by this change: a host that asks the same pure body the
same question opts in where it does.

`compile_pinned` is the client's compile held to its pin (§ "Pins"). It
asks only a server whose hello named `pin_check`, and refuses to ask any
other, since an older server would compile a source that does not match.
Its answer is two-layered on purpose: the outer error is the client's (a
broken pipe, a server that refused for another reason), and the inner one
is the pin's refusal, the `PinMismatch` value the server sent, which a
host matches by its stage and fact rather than reading a sentence.

<a name="chunk-client-types"></a><sub>[`src/client.rs`](../../crates/x0k-plan/src/client.rs) · `#client-types`</sub>

```rust {#client-types file=src/client.rs}
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin};
use std::thread;

use crate::datum::{plan_data_from_table, plan_data_to_table, PlanData};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepResp {
    Pending { tag: u64, arg: PlanData, k: u64 },
    Done { value: PlanData },
}

#[derive(Clone, Debug, Default)]
pub struct BevaluateClientOptions {
    pub repo_root: Option<PathBuf>,
    pub vm_server: Option<PathBuf>,
}

/// Why a client call failed. A host converts it into its own error
/// (`Launch::Error`), one variant each.
#[derive(Debug)]
pub enum ClientError {
    /// The pipe to the server broke.
    Io(std::io::Error),
    /// An answer line was not JSON.
    Json(serde_json::Error),
    /// An answer's value was not data.
    InvalidValue(String),
    /// The server refused, or answered outside the protocol.
    Bevaluate(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::Io(error) => write!(f, "io error: {error}"),
            ClientError::Json(error) => write!(f, "json error: {error}"),
            ClientError::InvalidValue(message) => write!(f, "invalid value: {message}"),
            ClientError::Bevaluate(message) => write!(f, "bevaluate error: {message}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<std::io::Error> for ClientError {
    fn from(error: std::io::Error) -> Self {
        ClientError::Io(error)
    }
}

impl From<serde_json::Error> for ClientError {
    fn from(error: serde_json::Error) -> Self {
        ClientError::Json(error)
    }
}

/// How a host starts its `vm_server`: which binary, in what directory and
/// environment, and what it holds on the process while the client lives.
pub trait Launch: Sized {
    /// The host's error, which every client error converts into.
    type Error: From<ClientError> + std::fmt::Display;
    /// Start the server with its stdin and stdout piped, and its stderr
    /// piped too if the client should forward it.
    fn launch(options: BevaluateClientOptions) -> Result<Launched<Self>, Self::Error>;
}

/// A started server, before the handshake.
pub struct Launched<L> {
    pub child: Child,
    /// What the host holds on `child`. The client drops it after the wait.
    pub owned: L,
    /// The binary, as a refused handshake names it.
    pub vm_server: PathBuf,
    /// How the refusal says to rebuild it.
    pub rebuild: String,
}

pub struct BevaluateClient<L> {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    /// Who answered the handshake: protocol version, build, machine
    /// configuration.
    identity: Option<crate::protocol::ServerIdentity>,
    /// The host's claim on `child`, held only for its `Drop`. Declared last
    /// so it is released after the wait in this type's own `drop`, and held
    /// as a value so the fallible setup between the spawn and the
    /// constructed client releases it on the way out.
    _owned: L,
}

pub fn invert_tags(op_tags: &BTreeMap<String, u64>) -> BTreeMap<u64, String> {
    op_tags
        .iter()
        .map(|(name, tag)| (*tag, name.clone()))
        .collect()
}

thread_local! {
    /// How many evaluator processes this thread has opened, ever.
    ///
    /// A count rather than a gauge: what a caller wants to know is whether a run
    /// that should have shared one evaluator opened several, and a difference
    /// across a span answers that where a live count cannot — a process opened and
    /// dropped inside the span leaves a gauge exactly where it found it.
    ///
    /// The count is per thread because every caller measures a span of its own
    /// thread's work: a client opens its evaluator on the thread that asked for
    /// it. A process-wide count let one thread's open land inside another
    /// thread's span, so concurrent callers (tests on parallel threads) read
    /// each other's cost.
    static EVALUATOR_OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The counter above, for a caller measuring a span of its own thread.
pub fn evaluator_opens() -> usize {
    EVALUATOR_OPENS.with(std::cell::Cell::get)
}
```

The client forwards the server's stderr on a background thread, so a
failing evaluator is visible. Its first line is the handshake (§ "The
handshake"): the server has to speak this client's protocol version and
be built from the same source the client links, or the client does not
start. Its error names the binary, both builds, and the host's rebuild
instruction. A bound compile also requires the server to attest the
recipe it compiled under.

A sealed body is a pure program: a host that runs one on a compiled
client (`run_pure`) gets its value, and a body that performs an effect
is refused by the entry it was compiled at.

<a name="chunk-client-spawn"></a><sub>[`src/client.rs`](../../crates/x0k-plan/src/client.rs) · `#client-spawn`</sub>

```rust {#client-spawn file=src/client.rs}
fn validate_compilation_recipe(response: &Value, expected: Option<&str>) -> Result<(), ClientError> {
    if expected.is_some_and(|expected| response.get("recipe").and_then(Value::as_str) != Some(expected)) {
        return Err(ClientError::Bevaluate("compile response does not attest the requested compilation recipe".into()));
    }
    Ok(())
}

/// A compile answer's effect tags.
fn compiled_op_tags(response: &Value) -> Result<BTreeMap<String, u64>, ClientError> {
    let op_tags = response.get("op_tags").and_then(Value::as_object).ok_or_else(|| {
        ClientError::Bevaluate("compile response missing op_tags object".to_string())
    })?;
    let mut out = BTreeMap::new();
    for (name, value) in op_tags {
        out.insert(name.clone(), value_as_u64(value, "op tag")?);
    }
    Ok(out)
}

/// What a compile held to its pin installed: the pinned program's identity
/// and its effect tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedCompile {
    pub program: String,
    pub op_tags: BTreeMap<String, u64>,
}

impl<L: Launch> BevaluateClient<L> {
    pub fn new() -> Result<Self, L::Error> {
        Self::with_options(BevaluateClientOptions::default())
    }

    pub fn with_options(opts: BevaluateClientOptions) -> Result<Self, L::Error> {
        let Launched { mut child, owned, vm_server, rebuild } = L::launch(opts)?;
        EVALUATOR_OPENS.with(|opens| opens.set(opens.get() + 1));
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ClientError::Bevaluate("failed to open bevaluate stdin".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ClientError::Bevaluate("failed to open bevaluate stdout".to_string()))?;
        if let Some(stderr) = child.stderr.take() {
            thread::spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => eprint!("[vm_server] {line}"),
                        Err(_) => break,
                    }
                }
            });
        }
        let mut client = Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            identity: None,
            _owned: owned,
        };
        let answer = client.exchange(crate::protocol::hello())?;
        let identity = crate::protocol::check_hello(
            &answer,
            &crate::protocol::Expectation::this_build(),
        )
        .map_err(|refusal| {
            ClientError::Bevaluate(crate::protocol::refusal_message(&vm_server, &refusal, &rebuild))
        })?;
        client.identity = Some(identity);
        Ok(client)
    }

    /// Who answered the handshake: the protocol version, the server's build
    /// and its machine configuration.
    pub fn identity(&self) -> Option<&crate::protocol::ServerIdentity> {
        self.identity.as_ref()
    }

    pub fn compile(
        &mut self,
        source: &str,
        module: &str,
        entry: &str,
    ) -> Result<BTreeMap<String, u64>, L::Error> {
        self.compile_with_recipe(source, module, entry, None)
    }

    /// Compile on the same protocol, optionally requiring an exact recipe.
    /// A bound compile requires the evaluator to attest the recipe it used.
    pub fn compile_with_recipe(
        &mut self, source: &str, module: &str, entry: &str, recipe: Option<&str>,
    ) -> Result<BTreeMap<String, u64>, L::Error> {
        let mut req = Map::new();
        req.insert("op".to_string(), Value::String("compile".to_string()));
        req.insert("source".to_string(), Value::String(source.to_string()));
        req.insert("module".to_string(), Value::String(module.to_string()));
        req.insert("entry".to_string(), Value::String(entry.to_string()));
        if let Some(recipe) = recipe {
            req.insert("recipe".to_string(), Value::String(recipe.to_string()));
        }
        let resp = self.call(Value::Object(req))?;
        validate_compilation_recipe(&resp, recipe)?;
        Ok(compiled_op_tags(&resp)?)
    }

    /// Compile `module.entry` held to its pin: the program its pin names,
    /// or the pin's refusal, by name, as the inner error. Asked only of a
    /// server whose hello named `pin_check`.
    pub fn compile_pinned(
        &mut self, source: &str, module: &str, entry: &str,
    ) -> Result<Result<PinnedCompile, crate::pin::PinMismatch>, L::Error> {
        if !self.identity.as_ref().is_some_and(|identity| identity.can(crate::protocol::PIN_CHECK)) {
            return Err(ClientError::Bevaluate(format!(
                "this vm_server does not check pins (its hello names no {:?}); it would compile \
                 {module}.{entry} rather than refuse a source that is not pinned",
                crate::protocol::PIN_CHECK,
            )).into());
        }
        let answer = self.exchange(serde_json::json!({
            "op": "compile", "source": source, "module": module, "entry": entry, "pin": true,
        }))?;
        if let Some(crate::protocol::Failure::PinMismatch(mismatch)) = crate::protocol::Failure::from_answer(&answer) {
            return Ok(Err(mismatch));
        }
        let answer = answered(answer)?;
        let program = answer.get("program").and_then(Value::as_str)
            .ok_or_else(|| ClientError::Bevaluate("pinned compile response names no program".into()))?
            .to_string();
        Ok(Ok(PinnedCompile { program, op_tags: compiled_op_tags(&answer)? }))
    }

    pub fn start(&mut self, budget: Option<u64>, arg: Option<&PlanData>) -> Result<StepResp, L::Error> {
        let mut req = Map::new();
        req.insert("op".to_string(), Value::String("start".to_string()));
        req.insert(
            "budget".to_string(),
            budget.map_or(Value::Null, |n| Value::Number(Number::from(n))),
        );
        if let Some(arg) = arg {
            req.insert("arg".to_string(), plan_data_to_table(arg));
        }
        Ok(self.call_step(Value::Object(req))?)
    }

    pub fn resume(&mut self, k: u64, result: &PlanData) -> Result<StepResp, L::Error> {
        let mut req = Map::new();
        req.insert("op".to_string(), Value::String("resume".to_string()));
        req.insert("k".to_string(), Value::Number(Number::from(k)));
        req.insert("result".to_string(), plan_data_to_table(result));
        Ok(self.call_step(Value::Object(req))?)
    }

    /// Run the compiled body, a sealed pure program, on `input`: its value,
    /// or a refusal naming `entry` if it performs an effect.
    pub fn run_pure(&mut self, entry: &str, input: &PlanData) -> Result<PlanData, L::Error> {
        let step = self.start(None, Some(input))?;
        Ok(pure_value(entry, step)?)
    }

    /// A start the server may answer from its reduction memo: `memo: true`
    /// when its hello named `reduction_memo`, a plain start otherwise. The
    /// answer is the same either way, only sooner on a hit.
    pub fn start_remembered(&mut self, arg: &PlanData) -> Result<StepResp, L::Error> {
        let memo = self.identity.as_ref().is_some_and(|identity| identity.can(crate::protocol::REDUCTION_MEMO));
        Ok(self.call_step(remembered_start(arg, memo))?)
    }

    /// [`run_pure`](Self::run_pure) as a remembered start.
    pub fn run_pure_remembered(&mut self, entry: &str, input: &PlanData) -> Result<PlanData, L::Error> {
        let step = self.start_remembered(input)?;
        Ok(pure_value(entry, step)?)
    }

    /// The evaluator's process id, for a caller measuring what the evaluator
    /// spent (the method walker's cost budget reads its CPU time).
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn shutdown(&mut self) -> Result<(), L::Error> {
        let mut req = Map::new();
        req.insert("op".to_string(), Value::String("shutdown".to_string()));
        let _ = self.call(Value::Object(req))?;
        Ok(())
    }

    fn call_step(&mut self, req: Value) -> Result<StepResp, ClientError> {
        let resp = self.call(req)?;
        parse_step_resp(&resp)
    }

    /// One request out and its answer in, whatever the answer says.
    pub fn exchange(&mut self, req: Value) -> Result<Value, ClientError> {
        let request = crate::codec::encode_wire_value(&req)
            .map_err(|error| ClientError::Bevaluate(error.to_string()))?;
        self.stdin.write_all(&request)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;

        let line = crate::codec::read_wire_line(&mut self.stdout)?
            .ok_or_else(|| ClientError::Bevaluate("bevaluate server closed stdout".into()))?;
        Ok(serde_json::from_str(line.trim_end())?)
    }

    fn call(&mut self, req: Value) -> Result<Value, ClientError> {
        let resp = self.exchange(req)?;
        answered(resp)
    }
}

/// An answer as the client reads it: `ok`, or the server's refusal.
pub fn answered(resp: Value) -> Result<Value, ClientError> {
    match resp.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(resp),
        Some(false) => Err(ClientError::Bevaluate(
            resp.get("error")
                .and_then(Value::as_str)
                .unwrap_or("server returned ok:false without error")
                .to_string(),
        )),
        None => Err(ClientError::Bevaluate(
            "bevaluate response missing boolean ok".to_string(),
        )),
    }
}

/// A sealed body's value, or the refusal naming `entry` when it performed
/// an effect.
fn pure_value(entry: &str, step: StepResp) -> Result<PlanData, ClientError> {
    match step {
        StepResp::Done { value } => Ok(value),
        StepResp::Pending { tag, .. } => Err(ClientError::Bevaluate(format!(
            "sealed cog body {entry:?} performed effect {tag}: a sealed body is pure",
        ))),
    }
}

/// A start of the current program on `arg`, remembered when `memo`. Its
/// input is `arg` alone, as a remembered start's must be.
fn remembered_start(arg: &PlanData, memo: bool) -> Value {
    let mut req = Map::new();
    req.insert("op".to_string(), Value::String("start".to_string()));
    req.insert("arg".to_string(), plan_data_to_table(arg));
    if memo {
        req.insert("memo".to_string(), Value::Bool(true));
    }
    Value::Object(req)
}

impl<L> Drop for BevaluateClient<L> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The claim is released by the `_owned` field, which drops after this
        // body and therefore after the wait it protects.
    }
}
```

The step parser is unchanged by the handshake: a boundary that also says
what it `spent` and has `remaining` reads as before, and a refusal with a
typed `failure` is still its `error` text (`x0k:implementation/plan-vm/contract`,
clause W4):

<a name="chunk-client-handshake-test"></a><sub>[`src/client.rs`](../../crates/x0k-plan/src/client.rs) · `#client-handshake-test`</sub>

```rust {#client-handshake-test file=src/client.rs}
#[cfg(test)]
mod handshake {
    use super::*;

    #[test]
    fn the_old_step_parser_reads_a_new_answer() {
        let arg = serde_json::json!({"table": [["n", "7"]], "root": 0});
        let pending = serde_json::json!({"ok": true, "status": "pending", "tag": 3, "arg": arg, "k": 9,
            "spent": {"steps": 120}, "remaining": {"steps": 5}});
        assert!(matches!(parse_step_resp(&pending), Ok(StepResp::Pending { tag: 3, k: 9, .. })));
        let done = serde_json::json!({"ok": true, "status": "done", "value": arg, "spent": {"steps": 1}});
        assert!(matches!(parse_step_resp(&done), Ok(StepResp::Done { .. })));
        let failure = crate::protocol::Failure::invalid("resume request", "unknown continuation handle 4");
        let refused = failure.answer("resume request: unknown continuation handle 4");
        assert_eq!(refused["error"], "resume request: unknown continuation handle 4");
    }

    #[test]
    fn a_remembered_start_asks_memo_only_of_a_server_that_names_it() {
        let arg = PlanData::Nat("7".into());
        let asked = remembered_start(&arg, true);
        assert_eq!(asked["memo"], true);
        assert_eq!(asked["arg"], plan_data_to_table(&arg));
        assert_eq!(crate::protocol::request_memo(&asked), Ok(true), "a well-formed remembered start");
        assert!(remembered_start(&arg, false).get("memo").is_none(), "a plain start otherwise");
        let effect = pure_value("probe", StepResp::Pending { tag: 4, arg: arg.clone(), k: 0 }).unwrap_err();
        assert!(effect.to_string().contains("performed effect 4"), "{effect}");
    }
}
```

Decoding a step is the inverse marshalling: a `Pending`'s tag, argument and
handle, or a `Done`'s value, pulled out of the answer and turned back into
`PlanData`:

<a name="chunk-client-decode"></a><sub>[`src/client.rs`](../../crates/x0k-plan/src/client.rs) · `#client-decode`</sub>

```rust {#client-decode file=src/client.rs}
fn parse_step_resp(resp: &Value) -> Result<StepResp, ClientError> {
    let status = resp
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| ClientError::Bevaluate("step response missing status".to_string()))?;
    match status {
        "pending" => Ok(StepResp::Pending {
            tag: value_as_u64(
                resp.get("tag")
                    .ok_or_else(|| ClientError::Bevaluate("pending missing tag".to_string()))?,
                "pending tag",
            )?,
            arg: table_data(
                resp.get("arg")
                    .ok_or_else(|| ClientError::Bevaluate("pending missing arg".to_string()))?,
            )?,
            k: value_as_u64(
                resp.get("k")
                    .ok_or_else(|| ClientError::Bevaluate("pending missing k".to_string()))?,
                "pending continuation handle",
            )?,
        }),
        "done" => Ok(StepResp::Done {
            value: table_data(
                resp.get("value")
                    .ok_or_else(|| ClientError::Bevaluate("done missing value".to_string()))?,
            )?,
        }),
        other => Err(ClientError::Bevaluate(format!(
            "unknown step response status {other:?}"
        ))),
    }
}

fn table_data(value: &Value) -> Result<PlanData, ClientError> {
    plan_data_from_table(value).map_err(|error| ClientError::InvalidValue(error.0))
}

fn value_as_u64(value: &Value, label: &str) -> Result<u64, ClientError> {
    value
        .as_u64()
        .ok_or_else(|| ClientError::Bevaluate(format!("{label} must be a nonnegative integer")))
}
```

<a name="chunk-client-decode-tests"></a><sub>[`src/client.rs`](../../crates/x0k-plan/src/client.rs) · `#client-decode-tests`</sub>

```rust {#client-decode-tests file=src/client.rs}
#[cfg(test)]
mod eval_step_parse {
    #[test]
    fn bound_compile_requires_exact_recipe_attestation() {
        for response in [serde_json::json!({"op_tags": {}}),
            serde_json::json!({"op_tags": {}, "recipe": "other"}),
            serde_json::json!({"op_tags": {}, "recipe": 17})] {
            assert!(super::validate_compilation_recipe(&response, Some("wanted")).is_err());
        }
        assert!(super::validate_compilation_recipe(
            &serde_json::json!({"op_tags": {}, "recipe": "wanted"}), Some("wanted")).is_ok());
        assert!(super::validate_compilation_recipe(&serde_json::json!({"op_tags": {}}), None).is_ok());
    }

    use super::{invert_tags, parse_step_resp, StepResp};
    use crate::datum::PlanData;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    fn err_msg(resp: &Value) -> String {
        match parse_step_resp(resp) {
            Ok(other) => panic!("expected Err, got {other:?}"),
            Err(err) => err.to_string(),
        }
    }

    #[test]
    fn done_response_parses_value() {
        let resp = json!({"status": "done", "value": {"table": [["n", "2a"]], "root": 0}});
        assert_eq!(
            parse_step_resp(&resp).unwrap(),
            StepResp::Done {
                value: PlanData::Nat("2a".to_string())
            }
        );
    }

    #[test]
    fn pending_response_parses_tag_arg_k() {
        let resp = json!({"status": "pending", "tag": 3, "arg": {"table": [["n", "01"]], "root": 0}, "k": 7});
        assert_eq!(
            parse_step_resp(&resp).unwrap(),
            StepResp::Pending {
                tag: 3,
                arg: PlanData::Nat("01".to_string()),
                k: 7
            }
        );
    }

    #[test]
    fn non_object_response_errs_on_missing_status() {
        for resp in [json!("done"), json!(null), json!([1, 2]), json!(42)] {
            assert!(err_msg(&resp).contains("missing status"));
        }
    }

    #[test]
    fn missing_status_errs() {
        assert!(err_msg(&json!({"value": ["n", "00"]})).contains("missing status"));
        // status present but not a string is the same failure
        assert!(err_msg(&json!({"status": 7})).contains("missing status"));
    }

    #[test]
    fn unknown_status_errs_with_label() {
        assert!(err_msg(&json!({"status": "suspend"})).contains("\"suspend\""));
    }

    #[test]
    fn pending_missing_fields_err_with_field_name() {
        assert!(err_msg(&json!({"status": "pending"})).contains("pending missing tag"));
        assert!(err_msg(&json!({"status": "pending", "tag": 3})).contains("pending missing arg"));
        assert!(err_msg(&json!({"status": "pending", "tag": 3, "arg": {"table": [["n", "01"]], "root": 0}}))
            .contains("pending missing k"));
        assert!(err_msg(&json!({"status": "done"})).contains("done missing value"));
    }

    #[test]
    fn non_numeric_tag_or_k_errs_with_label() {
        let bad_tag = json!({"status": "pending", "tag": "x", "arg": {"table": [["n", "01"]], "root": 0}, "k": 7});
        assert!(err_msg(&bad_tag).contains("pending tag"));
        let neg_tag = json!({"status": "pending", "tag": -1, "arg": {"table": [["n", "01"]], "root": 0}, "k": 7});
        assert!(err_msg(&neg_tag).contains("pending tag"));
        let bad_k = json!({"status": "pending", "tag": 3, "arg": {"table": [["n", "01"]], "root": 0}, "k": "x"});
        assert!(err_msg(&bad_k).contains("pending continuation handle"));
        let frac_k = json!({"status": "pending", "tag": 3, "arg": {"table": [["n", "01"]], "root": 0}, "k": 1.5});
        assert!(err_msg(&frac_k).contains("pending continuation handle"));
    }

    #[test]
    fn malformed_arg_dump_value_errs() {
        let resp = json!({"status": "pending", "tag": 3, "arg": {"not": "a node"}, "k": 7});
        assert!(parse_step_resp(&resp).is_err());
        let law = json!({"table": [["n", "1"], ["n", "0"], ["l", "1", 0, 1]], "root": 2});
        assert!(err_msg(&json!({"status": "done", "value": law})).contains("not a data row"));
    }

    #[test]
    fn invert_tags_round_trips() {
        let mut op_tags = BTreeMap::new();
        op_tags.insert("Agent.turn".to_string(), 1u64);
        op_tags.insert("Tool.call".to_string(), 2u64);
        let inverted = invert_tags(&op_tags);
        assert_eq!(inverted.len(), 2);
        assert_eq!(inverted.get(&1), Some(&"Agent.turn".to_string()));
        assert_eq!(inverted.get(&2), Some(&"Tool.call".to_string()));
        assert!(invert_tags(&BTreeMap::new()).is_empty());
    }
}
```

## The clients in this tree

- This crate's `BevaluateClient` (§ "The client") handshakes as it starts
  its `vm_server`, with `Expectation::this_build()`, and fails to start
  with the binary's path, the refusal and its host's rebuild instruction.
  Servitor's rust-host launches it (`x0k:implementation/servitor/rust-host`,
  "eval_client").
- `vm_host`'s `ChildWire` (`x0k:implementation/plan-vm/vm-host`, "A line
  to a vm_server process") does the same.
- The contract suite's protocol clauses speak the line directly
  (`x0k:implementation/plan-vm/contract`, "The protocol").
- Servitor's cargo seam does not speak the line: it reduces pinned bodies
  in its own process (`x0k:implementation/servitor/cargo-seam`). It runs
  this crate's pin check (`pin::load`) on every body it loads, and a
  refusal reaches its callers as the `PinMismatch` this server would send.

`gls_backend serve` is not a client: it speaks `tools/gls serve`'s own
step protocol, in process, with no `vm_server` between. The drive
launcher's `--validate-only` smoke (`tools/drive`) is a version-0 client
and keeps working; its binary is already vouched by content.

## Tests

<a name="chunk-protocol-tests"></a><sub>[`src/protocol.rs`](../../crates/x0k-plan/src/protocol.rs) · `#protocol-tests`</sub>

```rust {#protocol-tests}
#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> J {
        hello_answer_bounded(Some(1 << 34), Some(DEFAULT_REQUEST_MEMORY))
    }

    #[test]
    fn a_server_of_this_build_is_admitted_and_names_its_machine() {
        let identity = check_hello(&answer(), &Expectation::this_build()).expect("this build");
        assert_eq!(identity.version, PROTOCOL_VERSION);
        assert_eq!(identity.server_build, server_build());
        assert_eq!(identity.build, crate::selfhost::evaluator_build());
        assert_eq!(identity.request_steps, Some(1 << 34));
        assert_eq!(identity.request_memory, Some(DEFAULT_REQUEST_MEMORY));
        let older = check_hello(&hello_answer(None), &Expectation::this_build()).expect("this build");
        assert_eq!((older.request_steps, older.request_memory), (None, None));
        assert!(!identity.jet_mode.is_empty());
    }

    #[test]
    fn a_server_names_the_grades_it_supplies_and_a_question_past_them_is_refused_by_grade() {
        let identity = check_hello(&answer(), &Expectation::this_build()).expect("this build");
        assert_eq!(identity.grades, server_grades());
        assert!(identity.supplies(Grade::Captured), "snapshot and restore are this server's");
        assert_eq!(identity.supplies(Grade::Emitted), cfg!(feature = "observability"));
        assert!(identity.supplies(Grade::ReExecutable), "evaluate forks a held suspension");
        assert!(identity.supplies(Grade::Retained), "the ring of recent requests is always written");
        assert!(!identity.supplies(Grade::Recorded), "the journal is the host's, and so is its grade");
        let refusal = identity.require(Grade::Recorded).unwrap_err();
        assert_eq!(refusal.kind(), "grade_unavailable");
        let said = refusal.to_json();
        assert_eq!((&said["grade"], &said["deepest"]), (&json!("recorded"), &json!("re_executable")), "{said}");
        assert_eq!(Failure::from_answer(&refusal.answer("no")), Some(refusal), "the refusal reads back as it was sent");
        assert!(identity.require(Grade::Captured).is_ok());

        let mut older = answer();
        older.as_object_mut().unwrap().remove("grades");
        let older = check_hello(&older, &Expectation::this_build()).expect("a hello without grades");
        assert!(older.grades.is_empty() && older.require(Grade::Captured).is_err(), "no grades named is none claimed");
        assert_eq!((verb_grade("evaluate"), verb_grade("retained"), verb_grade("start")),
            (Some(Grade::ReExecutable), Some(Grade::Retained), None));
        assert_eq!(Grade::ALL.map(|grade| Grade::named(grade.as_str())), Grade::ALL.map(Some));
    }

    #[test]
    fn a_stale_build_is_refused_by_name() {
        let mut stale = answer();
        stale["server_build"] = json!("0123456789abcdef");
        let refusal = check_hello(&stale, &Expectation::this_build()).unwrap_err();
        assert!(matches!(refusal, Refusal::Build { .. }), "{refusal:?}");
        assert!(refusal.to_string().contains("is stale"), "{refusal}");
        assert!(refusal.to_string().contains("0123456789ab"), "{refusal}");
        let said = refusal_message(std::path::Path::new("/t/target/debug/vm_server"), &refusal,
            &cargo_rebuild(std::path::Path::new("/t/target/debug/vm_server")));
        assert!(said.starts_with("vm_server at /t/target/debug/vm_server is stale"), "{said}");
        assert!(said.ends_with("rebuild with `cargo build -p x0k-plan --features jemalloc --bin vm_server --target-dir /t/target`"), "{said}");
        assert!(cargo_rebuild(std::path::Path::new("/t/target/release/vm_server")).contains(" --release "));
        check_hello(&stale, &Expectation::version_only()).expect("any build of the version");
    }

    #[test]
    fn another_version_and_a_server_without_hello_are_refused() {
        let mut later = answer();
        later["version"] = json!(PROTOCOL_VERSION + 1);
        assert_eq!(
            check_hello(&later, &Expectation::version_only()).unwrap_err(),
            Refusal::Version { ours: PROTOCOL_VERSION, theirs: Some(PROTOCOL_VERSION + 1) }
        );
        let old = json!({"ok": false, "error": "unknown op \"hello\""});
        let refusal = check_hello(&old, &Expectation::version_only()).unwrap_err();
        assert!(matches!(refusal, Refusal::Predates { .. }), "{refusal:?}");
        assert!(refusal.to_string().contains("protocol 0"), "{refusal}");
    }

    #[test]
    fn the_server_refuses_a_hello_it_cannot_serve() {
        admit(&hello()).expect("its own hello");
        admit(&json!({"op": "hello"})).expect("a hello that asks nothing");
        let failure = admit(&json!({"op": "hello", "version": PROTOCOL_VERSION + 1})).unwrap_err();
        let answer = failure.answer(&failure);
        assert_eq!(answer["failure"]["kind"], "protocol_mismatch");
        assert_eq!(answer["failure"]["speaks"], PROTOCOL_VERSION);
        assert_eq!(
            check_hello(&answer, &Expectation { version: PROTOCOL_VERSION + 1, server_build: None }).unwrap_err(),
            Refusal::Version { ours: PROTOCOL_VERSION + 1, theirs: Some(PROTOCOL_VERSION) }
        );
        assert!(admit(&json!({"op": "hello", "protocol": "something-else"})).is_err());
    }

    #[test]
    fn every_failure_round_trips_through_its_answer() {
        for failure in [
            Failure::BudgetExhausted(Exhaustion {
                resource: Resource::Steps, scope: BudgetScope::Execution, budget: 1200, consumed: 1200,
                resumable: Some(7), execution: Some("e1".into()),
            }),
            Failure::BudgetExhausted(Exhaustion {
                resource: Resource::Steps, scope: BudgetScope::Request, budget: 1 << 34, consumed: 1 << 34,
                resumable: None, execution: None,
            }),
            Failure::BudgetExhausted(Exhaustion {
                resource: Resource::Memory, scope: BudgetScope::Execution, budget: 4096, consumed: 4152,
                resumable: Some(3), execution: None,
            }),
            Failure::BudgetExhausted(Exhaustion {
                resource: Resource::Memory, scope: BudgetScope::Request, budget: 1 << 33, consumed: (1 << 33) + 56,
                resumable: None, execution: None,
            }),
            Failure::ProtocolMismatch { protocol: Some("p".into()), version: Some(9) },
            Failure::ResourceLimit { resource: "wire frame bytes".into(), limit: 7 },
            Failure::InvalidInput { context: "resume request".into(), detail: "unknown continuation handle 4".into() },
            Failure::PinMismatch(crate::pin::refusal("Route", "route_decide", crate::pin::PinStage::Compile,
                crate::pin::PinFact::SourceHash, std::path::Path::new("orchestrator/route.gls"), "0a", "0b")),
            Failure::PinMismatch(crate::pin::refusal("Route", "route_decide", crate::pin::PinStage::Load,
                crate::pin::PinFact::Seed, std::path::Path::new("orchestrator/route.dump.json"), "", "gone")),
            Failure::Evaluation { detail: "E: hole encountered".into() },
            Failure::Other { kind: "a_later_kind".into() },
        ] {
            let answer = failure.answer(&failure);
            assert_eq!(answer["ok"], false);
            assert_eq!(Failure::from_answer(&answer), Some(failure.clone()), "{answer}");
        }
        let limit = EvalError::ResourceLimit { resource: "request nesting depth", limit: 8 };
        assert_eq!(Failure::of(&limit).answer(&limit)["error"], limit.to_string());
    }

    #[test]
    fn a_request_bound_exhaustion_reads_as_it_always_read() {
        let request = Failure::BudgetExhausted(Exhaustion {
            resource: Resource::Steps, scope: BudgetScope::Request, budget: 99, consumed: 99,
            resumable: None, execution: None,
        });
        assert_eq!(request.to_string(), "vm_server request step budget exceeded (limit=99)");
        let memory = Exhaustion {
            resource: Resource::Memory, scope: BudgetScope::Request, budget: 64, consumed: 120,
            resumable: None, execution: None,
        };
        assert_eq!(memory.to_string(), "vm_server request memory budget exceeded (limit=64 bytes)");
        let execution = Exhaustion { scope: BudgetScope::Execution, ..memory };
        assert_eq!(execution.to_string(), "execution memory budget exceeded (limit=64 bytes)");
        let mut answer = request.answer(&request);
        assert_eq!(answer["failure"]["resumable"], false);
        assert!(answer["failure"].get("k").is_none(), "{answer}");
        // A step exhaustion from before memory budgets named no resource.
        answer["failure"].as_object_mut().unwrap().remove("resource");
        assert_eq!(Failure::from_answer(&answer), Some(request));
    }

    #[test]
    fn limits_grant_steps_and_memory_and_refuse_what_they_cannot_enforce() {
        let none = Limits::default();
        assert_eq!(request_limits(&json!({"op": "start"})), Ok(none));
        assert_eq!(request_limits(&json!({"limits": null})), Ok(none));
        assert_eq!(request_limits(&json!({"limits": {}})), Ok(none));
        assert_eq!(request_limits(&json!({"limits": {"steps": 5}})), Ok(Limits { steps: Some(5), memory: None }));
        assert_eq!(
            request_limits(&json!({"limits": {"steps": 5, "memory": 4096}})),
            Ok(Limits { steps: Some(5), memory: Some(4096) })
        );
        for refused in [json!({"steps": -1}), json!({"steps": "5"}), json!({"memory": -1}), json!({"heap": 1}), json!(5)] {
            let failure = request_limits(&json!({"limits": refused})).unwrap_err();
            assert_eq!(failure.kind(), "invalid_input", "{refused}");
        }
        assert_eq!(request_limits(&json!({"limits": {"steps": "5"}})).unwrap_err().to_string(),
            "limits: steps \"5\" is not a step count");
        // A resume's limits replace what the suspension carried, resource by resource.
        let held = Limits { steps: Some(10), memory: Some(20) };
        assert_eq!(Limits { steps: Some(3), memory: None }.over(held), Limits { steps: Some(3), memory: Some(20) });
        assert_eq!(none.to_json(), None);
        assert_eq!(Limits { steps: None, memory: Some(8) }.to_json(), Some(json!({"memory": 8})));
    }

    #[test]
    fn the_hello_names_both_budgets_and_the_width_bound() {
        let limits = &answer()["limits"];
        assert_eq!(limits["execution"], json!(["steps", "memory"]));
        assert_eq!(limits["compile"], json!(["steps", "memory"]));
        assert_eq!(limits["request_memory"].as_u64(), Some(DEFAULT_REQUEST_MEMORY));
        assert_eq!(limits["nat_bits"].as_u64(), Some(crate::eval::nat_width_limit()));
    }

    #[test]
    fn the_hello_names_what_the_server_serves() {
        let serving = hello_answer_serving(None, None, &[REDUCTION_MEMO]);
        assert_eq!(serving["capabilities"], json!(["reduction_memo"]));
        assert!(check_hello(&serving, &Expectation::this_build()).unwrap().can(REDUCTION_MEMO));
        assert!(!check_hello(&answer(), &Expectation::this_build()).unwrap().can(REDUCTION_MEMO));
        let mut before = answer();
        before.as_object_mut().unwrap().remove("capabilities");
        let identity = check_hello(&before, &Expectation::this_build()).expect("a server from before capabilities");
        assert!(identity.capabilities.is_empty(), "names none");
    }

    #[test]
    fn a_pinned_compile_asks_by_a_flag_and_names_no_recipe() {
        assert_eq!(request_pin(&json!({"op": "compile"})), Ok(false));
        assert_eq!(request_pin(&json!({"pin": null, "recipe": "r"})), Ok(false));
        assert_eq!(request_pin(&json!({"pin": false})), Ok(false));
        assert_eq!(request_pin(&json!({"pin": true, "recipe": null})), Ok(true));
        for refused in [json!({"pin": true, "recipe": "r"}), json!({"pin": "yes"}), json!({"pin": 1})] {
            assert_eq!(request_pin(&refused).unwrap_err().kind(), "invalid_input", "{refused}");
        }
        let serving = hello_answer_serving(None, None, &[PIN_CHECK]);
        assert!(check_hello(&serving, &Expectation::this_build()).unwrap().can(PIN_CHECK));
    }

    /// A pin refusal crosses the line typed and reads as a sentence naming
    /// the entry, the stage, the fact and both sides of it.
    #[test]
    fn a_pin_refusal_names_its_entry_stage_and_fact() {
        let mismatch = crate::pin::refusal("Route", "route_decide", crate::pin::PinStage::Compile,
            crate::pin::PinFact::SourceHash, std::path::Path::new("/r/orchestrator/route.gls"), "aa", "bb");
        let failure = Failure::PinMismatch(mismatch.clone());
        let answer = failure.answer(&failure);
        assert_eq!(answer["failure"], json!({
            "kind": "pin_mismatch", "module": "Route", "entry": "route_decide", "stage": "compile",
            "fact": "source_hash", "path": "/r/orchestrator/route.gls", "pinned": "aa", "found": "bb",
        }));
        assert_eq!(answer["error"], "pinned Route.route_decide refused at compile: the pin records \
            source hash aa, this tree has bb (/r/orchestrator/route.gls)");
        let mut unknown = answer.clone();
        unknown["failure"]["fact"] = json!("a_later_fact");
        assert_eq!(Failure::from_answer(&unknown), Some(Failure::Other { kind: "pin_mismatch".into() }),
            "a fact this build does not know is not read as another");
    }

    #[test]
    fn a_remembered_start_names_its_input_in_arg_alone() {
        let arg = json!({"table": [["n", "1"]], "root": 0});
        assert_eq!(request_memo(&json!({"op": "start", "arg": arg})), Ok(false));
        assert_eq!(request_memo(&json!({"memo": false, "arg": arg})), Ok(false));
        assert_eq!(request_memo(&json!({"memo": null})), Ok(false));
        assert_eq!(request_memo(&json!({"memo": true, "arg": arg, "budget": null})), Ok(true));
        for refused in [
            json!({"memo": true}),
            json!({"memo": true, "arg": null}),
            json!({"memo": true, "arg": arg, "budget": 5}),
            json!({"memo": "yes", "arg": arg}),
        ] {
            assert_eq!(request_memo(&refused).unwrap_err().kind(), "invalid_input", "{refused}");
        }
    }
}
```

## What is open

- **A bound on what a request holds live.** Every request is bounded in
  what it builds (§ "The request memory bound"), but the count is gross,
  and a default that admits the large real compiles admits a source whose
  live set grows with the square of its nesting: 12,000 deep peaks at
  14.2 GB having built 31.9 GB. Bounding the live heap deterministically
  would need a collector's accounting the machine does not keep; until
  then a host under a tight memory cap lowers `X0K_VM_REQUEST_MEMORY`.
- **A cache hit's steps.** A compile the cog cache answers is charged the
  bytes its compile built but none of its steps, so a compile's step count
  still depends on the cache, and a compile reports no steps.
- **The server's source as a tangled chapter.** `vm_server.rs` is still
  written directly. The digest covers it, so a stale binary is refused
  either way; bringing it in is the `ingest-code` skill's work.
- **Servitor's route cache is not on the memo yet.** Its residency row
  (`SF-routecache`, `substrate/cells/servitor/residency.md`) is a pinned
  pure reduction: the pinned route body over one request, a suspension
  refused. But that body is reduced in process by Servitor's cargo seam
  (`x0k:implementation/servitor/cargo-seam`), not through this server,
  and with no meter, so nothing there knows what a reduction cost; and
  the surface's own cache is held per surface and keyed by the pin
  generation, which its tests hold as claims (two surfaces share
  nothing, a re-recorded manifest row misses). Moving it means metering
  the seam's resident reduction in a sharing scope of its own, deleting
  the surface's answer cache and its stats, and trading those two claims
  for content keys, which would answer both cases from the memo. That is
  more than a minimal change to Servitor, so it waits for that decision.
  The library half (`x0k_plan::memo`) is shaped for the move: its key,
  store and charge do not assume a server.
- **A compile that does not ask for its pin still matches bare bytes.**
  Without `pin`, the server loads a pinned program when the request's
  source bytes, and the source on disk, hash to the row's `source_hash`,
  and compiles the source otherwise, as it always has. A row's
  `source_hash` is taken over the source closed over its uses (§ "Pins"),
  so a source that `use`s modules never matches there and is compiled
  every time: in Servitor's manifest that is fourteen of its eighteen rows
  (the method validator's ten entries, the goal output's and the finish
  reader's, and the surface projection's two). A compile held to its pin
  closes the source first and is not affected. Matching the closure on
  the unasked path would change the program identity those compiles
  answer (a recipe's `blake3:` dump identity becomes the pin's
  `<alg>:<seed hash>`), which a host's journal rows record, so it waits
  for the hosts to ask for their pins.
- **A resume's pure tail.** Only a start is remembered. The reduction
  after a resume is pure too when it ends `done`, but its input is a
  continuation, which no client names by content; remembering it would
  key on the snapshot of the suspension it resumed.
