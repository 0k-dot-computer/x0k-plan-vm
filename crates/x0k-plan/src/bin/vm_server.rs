//! vm_server — servitor's evaluator line protocol served by the Rust PLAN VM.
//!
//! The rust-host `eval_client` speaks to it one JSON line per request and
//! response (compile / start / resume / release / snapshot / restore /
//! shutdown). One server holds several programs: a
//! compile answers the installed program's identity (`program`) and makes it
//! current, and a `start` may name any installed program; continuation
//! handles are the server's, so a compile never invalidates another
//! program's suspensions. Data crosses as the codec's flat table
//! (`load_table` / `dump_data_table`), in both directions: request values,
//! answers and effect arguments. A table's rows never nest, so no list is
//! too long to cross; the host journals its own bytes for the value, so the
//! wire form does not reach a journal hash.
//! Compilation first checks servitor's tangle-time pinned cog seeds:
//! `kernel/COGS-MANIFEST.json` records the source and seed hashes for known
//! `(module, entry)` pairs, and a matching seed loads directly into the
//! compiled bundle. A compile that asks `pin: true` is held to its pin
//! (`x0k_plan::pin`, protocol V4): the request's source, closed over its
//! uses, against the row at compile, and the seed against the row at load;
//! either one that does not hold is refused as a typed `pin_mismatch` naming
//! the entry, the stage and the fact, and nothing is compiled instead. A
//! source no pin covers — a test's inline cog, a drive
//! whose `.gls` has moved on — is compiled here and now by
//! `selfhost::CogCompiler`, running the tracked seed at
//! `gallowglass/compiler/dist/Compiler.plan` on this evaluator. Nothing in
//! this process spawns anything: compilation, evaluation, the WHNF spine
//! inspection, and the continuation-handle store are all native. A compile
//! is seconds rather than the bootstrap's milliseconds, so a source that
//! misses the pins is remembered in the shared cog cache — the same
//! directory `compile_cogs` verifies its pins out of, keyed the same way.
//! A source that `use`s modules is compiled with its closure from this
//! checkout (`selfhost::module_closure`), and its bundle carries their laws.
//! At start the server arms the jets bodies read with (`Core.Read`,
//! `Core.Fixed`: `jets::arm_for_bodies`); unarmed, a body answers by its laws.
//!
//! A held suspension is also a value (V1, `x0k:architecture/execution-journal`
//! §3): `snapshot` seed-encodes it and names it by the BLAKE3 of those bytes,
//! keeping it in the snapshot store; `restore` takes a name (and optionally
//! the bytes), refuses bytes that do not hash to the name, and answers the
//! suspended boundary behind a new handle. The encoded value carries its own
//! code, so a server that never compiled the program restores it, and a
//! snapshot outlives the server that took it.
//!
//! Many executions share one server (V2). A `start` or `restore` may name an
//! `execution`, an id the caller assigns; each suspension of that run carries
//! it, every answer echoes it, and a `resume`, `snapshot` or `release` that
//! names another execution than its handle's is refused. `release` with an
//! `execution` and no `k` lets all of that execution's suspensions go. The
//! server keeps no journal and sees no journal position.
//!
//! An execution may carry budgets (V3). `start`, `restore` and `resume`
//! take `limits: {"steps": n, "memory": m}`, the steps the execution may
//! spend and the bytes the machine may build for it from there on; a resume
//! keeps what its execution had left at the suspension of each resource it
//! names no limit for. Each request may spend the least of its execution's
//! steps and the server's per-request bound, and the least of its
//! execution's memory and the server's; every answer says what it
//! `spent` of both and, under a budget, what `remaining`; a request a bound
//! stops is answered with a typed `budget_exhausted` failure naming the
//! resource, and a resume's suspension stays held, resumable with a new
//! budget. A budget is a ceiling, never an input: what a segment costs is
//! the same with one as without.
//!
//! Every request is bounded, not only an execution's: a `compile` (which
//! may carry `limits` of its own, never more than the server's) and every
//! other verb build under the server's per-request memory bound, so a
//! hostile source is refused by name before it takes the host. A compile
//! the cog cache or this server's memo answers is charged what it built
//! when it was compiled, so its count, and whether the bound refuses it, do
//! not depend on what either held; its answer says what it `spent` of
//! memory.
//!
//! A pure reduction is remembered (V6). A `start` with `memo: true` of a
//! content-named program on an `arg` that ends `done` within its request is
//! kept in the reduction memo (`x0k_plan::memo`) under the program's
//! identity and the BLAKE3 of the input's seed bytes, with what the start
//! spent; a later remembered start of the same program on the same value,
//! in this server or another, answers the kept value and is charged the
//! kept cost, so its answer is the run's, byte for byte. A request that may
//! not spend that cost runs instead, so a budget refuses it as it refuses
//! the run. A start that reaches an effect, is refused or exhausts a budget
//! stores nothing.
//!
//! Env: `SERVITOR_ROOT` (default sibling `servitor/` in this monorepo) —
//! the checkout whose cogs and pins are read, and beside which the
//! `gallowglass/` seed sits; `X0K_COG_CACHE` (default: the host's one cog
//! cache, `~/.cache/x0k/cog-cache`; `off` for none); `X0K_VM_SNAPSHOTS`
//! (default `~/.cache/x0k/vm-snapshots`; `off` for none, when a snapshot
//! crosses only inline); `X0K_VM_SNAPSHOTS_BUDGET` (bytes the store holds
//! before it removes the least recently used snapshots; default 1 GiB);
//! `X0K_VM_REQUEST_STEPS` (the machine steps one request may spend, every
//! run it opens together; `none` for no bound; default
//! [`DEFAULT_REQUEST_STEPS`]); `X0K_VM_REQUEST_MEMORY` (the bytes one
//! request's runs may build, counted as the machine counts them; `none` for
//! no bound; default `protocol::DEFAULT_REQUEST_MEMORY`); `X0K_VM_NAT_BITS` (the widest natural, in
//! bits, the machine builds for any request; default
//! `eval::DEFAULT_NAT_WIDTH_BITS`); `X0K_VM_MEMO` (default
//! `~/.cache/x0k/vm-memo`; `off` for none) and `X0K_VM_MEMO_BUDGET` (bytes
//! the reduction memo holds before it removes the least recently used
//! entries; default `memo::DEFAULT_MEMO_BUDGET`).
//!
//! The protocol is versioned and written down in
//! `x0k:implementation/plan-vm/vm-server`, whose library half
//! (`x0k_plan::protocol`) this server and its Rust clients share. A
//! client opens with `hello` and is answered with the protocol version, this
//! server's build and its machine configuration, so it can refuse a stale
//! binary by name; a client that never says hello is served as before. Every
//! `{"ok":false}` carries a typed `failure` beside its `error` text.
//!
//! The client aborts the drive on any `{"ok":false}`.

use serde_json::{json, Value as J};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use x0k_plan::embed::{stop_of, Effect, Program, Stop};
use x0k_plan::codec::{
    dump_data_table, load_full, load_table, split_bundle,
    read_wire_line, encode_wire_value, MAX_WIRE_BYTES,
};
use x0k_plan::datum::{plan_data_from_table, plan_data_to_value};
use x0k_plan::eval::{
    charge_memory, force, memory_spent, set_memory_allowance, set_nat_width_limit, set_step_allowance,
    step_allowance, EvalError, Segment, SegmentLabel, DEFAULT_NAT_WIDTH_BITS,
};
use x0k_plan::memo::{self, Cost, MemoKey, ReductionMemo};
use x0k_plan::pin::{self, PinFact, PinManifest, PinMismatch, PinStage};
use x0k_plan::protocol::{self, BudgetScope, Exhaustion, Failure, Limits, Resource};
use x0k_plan::recorder::{Recorder, Row};
use x0k_plan::selfhost::{
    host_cache_home, module_closure, private_store, write_atomically, CachedBundle, CogCache, CogCompiler, StoreLog,
};
use x0k_plan::seed::{load_seed_with_mode, save_seed, SeedLoadMode};
use x0k_plan::value::{get_nat, nat_u, V};

/// The machine allocates on nearly every step, so this binary allocates
/// through jemalloc (x0k-plan's `jemalloc` feature says why).
#[cfg(all(unix, feature = "jemalloc"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// The machine steps one request may spend unless `X0K_VM_REQUEST_STEPS`
/// says otherwise. A tail loop runs in constant space, so a divergent or
/// hostile body would otherwise spin until its host's own timeout; with a
/// bound it is refused by name and the server keeps serving. The largest
/// requests (cog cache off) are cold compiles: `work-loop-sense-survey.gls`
/// about 1.20 G steps, the one-express bookkeeping and rules and the rite
/// validator about 0.62 G each (first measured at 1.80, 0.92 and 0.93 G
/// under the earlier cost rule; the survey's and the validator's compiles
/// re-measured at 0.664 and 0.666 of that under the rule `machine.md` states,
/// a hoisted closed spine and an uncharged gateway spine). A body's own
/// segments are far smaller: the rite validator's first check of the 96-node
/// work loop is 18.7 M, a serve drive's start or resume under 1 M. 2^34
/// (17.2 G) is the smallest power of two over nine times the largest (14x
/// it), a few minutes of reduction.
pub const DEFAULT_REQUEST_STEPS: u64 = 1 << 34;

/// This server's per-request step budget (`u64::MAX`: none).
fn request_step_budget() -> u64 {
    match std::env::var("X0K_VM_REQUEST_STEPS") {
        Ok(v) if v.trim() == "none" => u64::MAX,
        Ok(v) => v.trim().parse().unwrap_or_else(|_| {
            eprintln!("vm_server: X0K_VM_REQUEST_STEPS={v:?} is not a step count or `none`; using {DEFAULT_REQUEST_STEPS}");
            DEFAULT_REQUEST_STEPS
        }),
        Err(_) => DEFAULT_REQUEST_STEPS,
    }
}

/// This server's per-request memory bound in bytes built (`u64::MAX`:
/// none).
fn request_memory_budget() -> u64 {
    match protocol::request_memory_bound() {
        Ok(bound) => bound.unwrap_or(u64::MAX),
        Err(why) => {
            eprintln!("vm_server: {why}; using {}", protocol::DEFAULT_REQUEST_MEMORY);
            protocol::DEFAULT_REQUEST_MEMORY
        }
    }
}

/// The widest natural this server's machine builds, in bits.
fn nat_width_bits() -> u64 {
    match std::env::var("X0K_VM_NAT_BITS") {
        Ok(v) => v.trim().parse().unwrap_or_else(|_| {
            eprintln!("vm_server: X0K_VM_NAT_BITS={v:?} is not a bit count; using {DEFAULT_NAT_WIDTH_BITS}");
            DEFAULT_NAT_WIDTH_BITS
        }),
        Err(_) => DEFAULT_NAT_WIDTH_BITS,
    }
}

/// A request refused before anything ran: its `error` text as it always
/// read, typed as invalid input.
/// The machine's law profile on this thread, for the retained ring: every
/// law's name, exclusive steps and entries since the server started, or
/// nothing in a build that keeps no profile.
fn law_rows() -> Vec<x0k_plan::recorder::LawRow> {
    #[cfg(feature = "observability")]
    {
        x0k_plan::eval::law_step_counts()
    }
    #[cfg(not(feature = "observability"))]
    {
        Vec::new()
    }
}

fn invalid(context: &str, error: &str) -> J {
    Failure::invalid(context, error).answer(error)
}

fn wire_err(context: &'static str, detail: impl Into<String>) -> EvalError {
    EvalError::InvalidInput {
        context,
        detail: detail.into(),
    }
}

/// The deepest request line we parse. A request is one object whose fields are
/// scalars, strings, or a value table (`{"table": [[..], ..], "root": n}`):
/// four levels at most, so a bound of eight refuses nothing the protocol
/// accepts and keeps the parser's recursion shallow.
const MAX_REQUEST_DEPTH: usize = 8;

/// Refuse a request line nested deeper than `limit`, before any parser
/// recurses into it. One linear pass over the bytes, no allocation: count
/// `[`/`{` against `]`/`}` outside strings, where a backslash consumes the
/// byte after it. Byte-wise is exact for UTF-8, whose multi-byte sequences
/// never contain an ASCII byte. For any prefix the JSON parser accepts, our
/// count is its recursion depth there; on a stray closer or bad escape the
/// parser stops, so the count only needs to be an upper bound past that.
fn check_request_depth(line: &str, limit: usize) -> Result<(), EvalError> {
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;
    for &byte in line.as_bytes() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth = depth.saturating_add(1);
                if depth > limit {
                    return Err(EvalError::ResourceLimit {
                        resource: "request nesting depth",
                        limit: limit as u64,
                    });
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

/// A value a request carries (`start`'s `arg`, `resume`'s `result`): the
/// codec's flat table (`load_table`), whose rows never nest, so it carries a
/// list of any length the codec's row budget admits. The value is data: a row
/// that is a law or a pin is refused.
fn load_request_value(node: &J) -> Result<V, EvalError> {
    let Some(rows) = node.get("table") else {
        return Err(wire_err("request value", "not a value table"));
    };
    if let Some(row) = rows.as_array().into_iter().flatten()
        .find(|row| !matches!(row.get(0).and_then(J::as_str), Some("n" | "a")))
    {
        return Err(wire_err("request value table", format!("non-data row {row}")));
    }
    load_table(node)
}

/// Parse one request line, after `check_request_depth` has held it to
/// `MAX_REQUEST_DEPTH`.
fn parse_request(line: &str) -> Result<J, EvalError> {
    if line.len() > MAX_WIRE_BYTES {
        return Err(EvalError::ResourceLimit { resource: "wire frame bytes", limit: MAX_WIRE_BYTES as u64 });
    }
    check_request_depth(line, MAX_REQUEST_DEPTH)?;
    serde_json::from_str(line).map_err(|e| wire_err("bad request JSON", e.to_string()))
}

fn servitor_root() -> PathBuf {
    std::env::var("SERVITOR_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| default_servitor_root())
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

fn decode_hex(encoded: &str) -> Result<Vec<u8>, EvalError> {
    if !encoded.len().is_multiple_of(2) {
        return Err(wire_err(
            "suspension seed",
            "hex payload has an odd number of digits",
        ));
    }
    encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let digit = |byte: u8| match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            };
            let high = digit(pair[0])
                .ok_or_else(|| wire_err("suspension seed", "payload contains a non-hex digit"))?;
            let low = digit(pair[1])
                .ok_or_else(|| wire_err("suspension seed", "payload contains a non-hex digit"))?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn trace_seed_pinned(
    module: &str,
    entry: &str,
    seed_path: &Path,
    source_hash: &str,
    seed_hash: &str,
) {
    #[cfg(feature = "observability")]
    {
        let _activity = tracing::info_span!(
            "activity",
            activity.id = %uuid::Uuid::new_v4(),
            "activity.type" = "eval.seed.pinned",
            module,
            entry,
            seed = %seed_path.display(),
            source_hash,
            seed_hash,
        )
        .entered();
        tracing::info!(
            event_type = "eval.seed.pinned",
            module,
            entry,
            seed = %seed_path.display(),
            source_hash,
            seed_hash,
            "loaded pinned compiled cog seed"
        );
    }
    #[cfg(not(feature = "observability"))]
    let _ = (module, entry, seed_path, source_hash, seed_hash);
}

/// A pinned program's bytes as the parts a program is installed as.
///
/// The pinned artifact is canonical full-dump JSON, NOT the seed format. The
/// seed format carries the bundle's arities exactly; what broke the earlier
/// seed pinning was the load MODE. A bundle is a saturated application, so
/// the default normalizing load reduces it (loudly for
/// Servitor.Methodology/build_then_express — split_bundle: "bundle inner not
/// an App"; silently for the other seven artifacts). SeedLoadMode::Preserving
/// round-trips all eight as byte fixpoints, so this sidestep is no longer
/// forced; re-pinning is an operator call. See the contract chapter's clause
/// S7. The bytes were hash-verified against their row, so they are a trusted
/// stream, and they have to be: the bundle JSON nests deeper than
/// serde_json's default 128-frame recursion limit.
fn pinned_parts(bytes: &[u8]) -> Result<(V, V, V), String> {
    let text = std::str::from_utf8(bytes).map_err(|err| format!("artifact not UTF-8: {err}"))?;
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let artifact: J = serde::Deserialize::deserialize(&mut de)
        .map_err(|err| format!("artifact JSON invalid: {err}"))?;
    let bundle = load_full(&artifact).map_err(|err| format!("artifact load failed: {err}"))?;
    split_bundle(&bundle).map_err(|err| format!("seed bundle invalid: {err}"))
}

/// Why a compile held to its pin was not answered: its pin's refusal, or the
/// machine's.
enum Refused {
    Pin(PinMismatch),
    Eval(EvalError),
}

impl From<PinMismatch> for Refused {
    fn from(mismatch: PinMismatch) -> Self {
        Refused::Pin(mismatch)
    }
}

fn trace_seed_stale(module: &str, entry: &str, reason: &str) {
    #[cfg(feature = "observability")]
    {
        let _activity = tracing::warn_span!(
            "activity",
            activity.id = %uuid::Uuid::new_v4(),
            "activity.type" = "eval.seed.stale",
            module,
            entry,
            reason,
        )
        .entered();
        tracing::warn!(
            event_type = "eval.seed.stale",
            module,
            entry,
            reason,
            "compiling the cog from source"
        );
    }
    // Always-on stderr breadcrumb even without the observability feature:
    // a silent fall-through to a fresh compile is indistinguishable from
    // the pin never engaging, and that ambiguity has real debug cost.
    #[cfg(not(feature = "observability"))]
    eprintln!("vm_server: pinned cog artifact stale for {module}/{entry}: {reason} — compiling from source");
}

/// BLAKE3 of a data dump's canonical bytes — the diagnostic identity the
/// observability rows carry (field names say the alg explicitly; the
/// deployment's journal alg may differ).
#[cfg(feature = "observability")]
fn dump_blake3(dump: &J) -> String {
    serde_json::to_vec(dump)
        .ok()
        .and_then(|b| x0k_plan::codec::journal_hash_bytes(&b, "blake3").ok())
        .unwrap_or_default()
}

/// The seed is the repository's tracked `third-party/gallowglass/` tree.
/// Its location is deliberately not independently overridable:
/// any tree other than the tracked one carries a
/// `compiler/dist/Compiler.plan` built from some other source — pointing the
/// cog compiler at it would silently compile every cog with a compiler this
/// fork exists to correct. `SERVITOR_ROOT` is the one knob.
fn repository_root() -> PathBuf {
    let servitor = servitor_root();
    // The configured cell is <repo>/substrate/cells/servitor.
    servitor.ancestors().nth(3).unwrap_or(&servitor).to_path_buf()
}

fn compiler_seed_path() -> PathBuf {
    repository_root().join("third-party/gallowglass/compiler/dist/Compiler.plan")
}

/// The shared compile surface, pointed at this checkout: the tracked seed
/// under `third-party/gallowglass/`, and the one cog cache every native compile site in
/// the monorepo answers out of. Nothing is read until the first compile and
/// the 1.2 MB image is armed only if that compile misses — a server whose
/// drives are all pinned never opens either.
fn cog_compiler() -> Result<CogCompiler, EvalError> {
    let path = compiler_seed_path();
    let seed = fs::read(&path)
        .map_err(|error| wire_err("compiler seed", format!("{}: {error}", path.display())))?;
    Ok(CogCompiler::new(seed, CogCache::shared()))
}

/// Where snapshots are kept: `X0K_VM_SNAPSHOTS` when it is set (`off` for
/// none), otherwise `x0k/vm-snapshots` under the account's cache directory,
/// one `<blake3 hex>.seed` file per snapshot. It is a cache in the journal's
/// sense: a name proves its bytes, and deleting the store changes nothing but
/// the time a resume takes (it replays instead).
///
/// It is the account's alone: a snapshot is a machine's whole state, its
/// inputs included. The directory is made mode 0700 and each snapshot 0600;
/// one this account owns that others can reach is tightened to 0700 and
/// used, and one another account owns is not (`selfhost::private_dir`, as
/// the cog cache and the reduction memo do): a keep answers `stored: false`
/// with the inline snapshot still whole, and a restore by name finds it
/// absent, as it would an evicted one. Each is logged once.
///
/// The store holds at most `X0K_VM_SNAPSHOTS_BUDGET` bytes of snapshots
/// (default [`SNAPSHOT_BUDGET`]). Keeping one past the budget removes the
/// least recently used others, oldest first, until the rest fit under
/// [`SNAPSHOT_SWEPT_TO`] of it; a snapshot is used when it is kept or
/// restored. The one just kept always stays, even alone over the budget, so
/// a snapshot answered `stored` is readable.
///
/// Knowing whether a keep is past the budget takes a sweep: a listing of the
/// store and a stat of every file in it. The host's one store holds tens of
/// thousands of snapshots, so a sweep at every keep made the walker's held
/// boundaries pay ~50 ms each, and a full store paid it again at the next
/// keep (b2387edd). So a server sweeps at its first new snapshot, then counts
/// what it keeps on top of what that sweep found, and sweeps again only when
/// the count passes the budget; the sweep's margin under the budget is what
/// the following keeps fill before the next one. What other servers keep in
/// the meantime is not counted, so the store can run over its budget by
/// their keeps until one of them sweeps.
struct SnapshotStore {
    dir: Option<PathBuf>,
    budget: u64,
    /// The bytes the store held after this server's last sweep plus what it
    /// has kept since; `None` before its first sweep.
    held: std::cell::Cell<Option<u64>>,
}

/// The default snapshot budget, 1 GiB.
const SNAPSHOT_BUDGET: u64 = 1 << 30;

/// The share of the budget a sweep that has to remove anything leaves the
/// store at, as a fraction `numerator / 8`: an eighth of the budget is the
/// headroom the next keeps fill before another sweep.
const SNAPSHOT_SWEPT_TO: u64 = 7;

impl SnapshotStore {
    fn shared() -> SnapshotStore {
        let dir = match std::env::var_os("X0K_VM_SNAPSHOTS") {
            Some(dir) if dir == "off" => None,
            Some(dir) => Some(PathBuf::from(dir)),
            None => host_cache_home().map(|cache| cache.join("x0k").join("vm-snapshots")),
        };
        let budget = std::env::var("X0K_VM_SNAPSHOTS_BUDGET")
            .ok()
            .and_then(|bytes| bytes.parse().ok())
            .unwrap_or(SNAPSHOT_BUDGET);
        SnapshotStore { dir, budget, held: std::cell::Cell::new(None) }
    }

    /// Keep `seed` under its hex name; false when there is no store or the
    /// write failed (the answer says so, and an inline snapshot still holds).
    /// A snapshot already kept is only marked used, which adds nothing to
    /// the store.
    fn keep(&self, hex: &str, seed: &[u8]) -> bool {
        let Some(dir) = self.store() else { return false };
        let path = dir.join(format!("{hex}.seed"));
        if path.is_file() {
            return touch(&path);
        }
        let kept = write_atomically(&path, seed);
        if kept {
            match self.held.get().map(|held| held.saturating_add(seed.len() as u64)) {
                Some(held) if held <= self.budget => self.held.set(Some(held)),
                _ => self.held.set(Some(self.evict(dir, &path))),
            }
        }
        kept
    }

    /// The store's directory when it may be used: this account's alone.
    fn store(&self) -> Option<&Path> {
        static LOG: StoreLog = StoreLog::new();
        let dir = self.dir.as_deref()?;
        private_store(dir, "snapshot store", &LOG).then_some(dir)
    }

    fn read(&self, name: &str, hex: &str) -> Result<Vec<u8>, EvalError> {
        let dir = self.store().ok_or_else(|| {
            wire_err("restore request", format!("snapshot {name} is absent: no snapshot store this account can keep private"))
        })?;
        let path = dir.join(format!("{hex}.seed"));
        let bytes = fs::read(&path)
            .map_err(|error| wire_err("restore request", format!("snapshot {name} is absent: {error}")))?;
        touch(&path);
        Ok(bytes)
    }

    /// Sweep: when the store is over its budget, remove the least recently
    /// used snapshots other than `kept` until it fits under
    /// [`SNAPSHOT_SWEPT_TO`] of it, and answer the bytes it holds after. A
    /// file another server removed first is skipped.
    fn evict(&self, dir: &Path, kept: &Path) -> u64 {
        let Ok(listing) = fs::read_dir(dir) else { return 0 };
        let mut held: Vec<(std::time::SystemTime, u64, PathBuf)> = listing
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "seed"))
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), entry.path()))
            })
            .collect();
        let mut total: u64 = held.iter().map(|(_, len, _)| len).sum();
        if total <= self.budget {
            return total;
        }
        let swept_to = self.budget / 8 * SNAPSHOT_SWEPT_TO;
        held.sort();
        for (_, len, path) in held {
            if total <= swept_to {
                break;
            }
            if path != kept && fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
        total
    }
}

/// Mark a snapshot used now; false when it is gone.
fn touch(path: &Path) -> bool {
    fs::File::options()
        .append(true)
        .open(path)
        .and_then(|file| file.set_modified(std::time::SystemTime::now()))
        .is_ok()
}

/// The hex of a `blake3:<64 lowercase hex>` snapshot name.
fn snapshot_hex(name: &str) -> Result<&str, EvalError> {
    name.strip_prefix("blake3:")
        .filter(|hex| hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or_else(|| wire_err("restore request", format!("snapshot name {name:?} is not blake3:<64 hex>")))
}

/// A suspension held behind a handle: the stop it is (`embed::Effect`),
/// which builds the value a snapshot writes and the term a resume runs,
/// and carries the reifying dispatch for the next suspension the resumed
/// run reaches.
struct HeldSuspension {
    effect: Effect,
    /// The execution the caller started or restored it under (V2), which
    /// every later suspension of that run inherits.
    execution: Option<String>,
    /// What its execution had left of each budget when it suspended (V3),
    /// which a resume that names no limit of its own spends from.
    remaining: Limits,
}

/// What the request being answered may spend: the least of what the server
/// allows one request and what the request's execution has left, of its
/// steps (`allowed`) and of its memory (`memory`, `u64::MAX` when neither
/// bounds it), and the execution's budgets themselves (`remaining`).
#[derive(Clone, Copy)]
struct Meter {
    allowed: u64,
    memory: u64,
    remaining: Limits,
}

/// The execution a request names: an opaque id the caller assigns
/// (`x0k:architecture/effect-identity` §1), at most 256 bytes, no controls.
fn request_execution(req: &J) -> Result<Option<String>, EvalError> {
    match req.get("execution") {
        None | Some(J::Null) => Ok(None),
        Some(J::String(id)) if !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control) => {
            Ok(Some(id.clone()))
        }
        Some(other) => Err(wire_err("execution", format!("{other} is not an execution id"))),
    }
}

/// Refuse a request that names an execution other than the handle's.
fn check_execution(k: u64, held: &HeldSuspension, named: Option<&str>) -> Result<(), EvalError> {
    match named {
        Some(named) if held.execution.as_deref() != Some(named) => Err(wire_err(
            "execution",
            format!("handle {k} belongs to execution {:?}, not {named:?}", held.execution),
        )),
        _ => Ok(()),
    }
}

/// A program's identity. A bundle's is `blake3:<hex>` of the dump bytes it
/// is installed from. A bundle the codec could not dump (nesting past
/// `MAX_FULL_DUMP_DEPTH`) has no bytes, so its identity is the compile that made
/// it, `recipe:blake3:<recipe digest>`; the prefix keeps the two forms apart,
/// so a recipe-named program is never taken for one with bytes. Naming such a
/// bundle by its empty dump gave every one of them `blake3` of no bytes, and
/// two different programs answered to one id: whichever was installed last
/// ran for both.
fn program_identity(dump: &[u8], recipe: &str) -> String {
    if dump.is_empty() {
        format!("recipe:blake3:{recipe}")
    } else {
        format!("blake3:{}", blake3::hash(dump).to_hex())
    }
}

/// A compile this server answered: the program it installed, its parts, and
/// the answer it gave. A repeat of the recipe installs those parts again
/// rather than trusting whatever is held under the id.
#[derive(Clone)]
struct Answered {
    program: String,
    parts: (V, V, V),
    answer: J,
    /// What the compile built, which answering it again charges.
    built: u64,
}

/// How many programs one server holds. A host thread asks a handful — the
/// walked program and the cogs beside it — so the bound is a guard against a
/// client that compiles without end, not a working limit. Past it the
/// oldest program other than the current one is let go.
const PROGRAMS_HELD: usize = 32;

/// How many unresumed suspensions one server holds. A resume releases its
/// handle; one a client never resumes stays until `release`.
const HANDLES_HELD: usize = 1 << 16;

/// Holds the installed programs and live or imported continuation handles.
/// Every compile installs its program under its identity and makes it the
/// current one; `start` runs the current program, or the one a request
/// names. Handles belong to the server, not to a program, so installing a
/// program leaves every other program's suspensions resumable. Normal effect
/// traffic still crosses as data; export/import additionally carries a whole
/// Pending value through the seed codec.
struct Evaluator {
    compiler: Option<CogCompiler>,
    /// The current program's identity ([`program_identity`]): the seed each
    /// request's `vm_segment` row names.
    program: Option<String>,
    /// Installed programs by identity, and their installation order.
    programs: HashMap<String, Program>,
    installed: Vec<String>,
    /// The compile answers this server has given, by recipe, while the
    /// program each names is still installed.
    answered: HashMap<String, Answered>,
    handles: HashMap<u64, HeldSuspension>,
    next: u64,
    snapshots: SnapshotStore,
    /// The reduction memo a remembered start is answered from (V6).
    memo: ReductionMemo,
    /// The server's per-request step bound (`u64::MAX`: none).
    request_steps: u64,
    /// The server's per-request memory bound (`u64::MAX`: none).
    request_memory: u64,
    /// The request being answered.
    meter: Meter,
}

impl Evaluator {
    fn new(request_steps: u64, request_memory: u64) -> Evaluator {
        Evaluator {
            compiler: None,
            program: None,
            programs: HashMap::new(),
            installed: Vec::new(),
            answered: HashMap::new(),
            handles: HashMap::new(),
            next: 0,
            snapshots: SnapshotStore::shared(),
            memo: ReductionMemo::shared(),
            request_steps,
            request_memory,
            meter: Meter { allowed: request_steps, memory: request_memory, remaining: Limits::default() },
        }
    }

    /// Meter the request about to run (V3): it may spend the least of the
    /// server's per-request bound and what its execution has left, of its
    /// steps and of its memory. The step allowance is never `u64::MAX`,
    /// which the machine reads as no allowance and does not count down, so
    /// what a request spent can always be read back; the machine counts what
    /// a request builds whether or not it is bounded, and compares only when
    /// it is.
    fn meter(&mut self, remaining: Limits) {
        let allowed = remaining.steps
            .map_or(self.request_steps, |left| left.min(self.request_steps))
            .min(u64::MAX - 1);
        let memory = remaining.memory.map_or(self.request_memory, |left| left.min(self.request_memory));
        set_step_allowance(allowed);
        set_memory_allowance(memory);
        self.meter = Meter { allowed, memory, remaining };
    }

    /// Meter a request that belongs to no execution, a compile: its own
    /// `limits` may lower the server's per-request bounds, never raise them,
    /// and what stops it is the request's bound.
    fn meter_request(&mut self, limits: Limits) {
        self.meter(limits);
        self.meter.remaining = Limits::default();
    }

    /// The machine steps the request has spent so far.
    fn spent(&self) -> u64 {
        self.meter.allowed.saturating_sub(step_allowance())
    }

    /// An execution verb's answer: what it spent and, under a budget, what
    /// its execution has left, which the suspension it reached keeps for
    /// the resume after. The budget is a ceiling the machine compares
    /// against and never an input to what it reduces, so `spent` is what
    /// the segment costs under this machine configuration, budget or none
    /// (`graded-introspection` §4).
    fn settle(&mut self, outcome: Result<J, EvalError>, resumed: Option<u64>, execution: Option<&str>) -> J {
        let (spent, built) = (self.spent(), memory_spent());
        let mut answer = match outcome {
            Ok(answer) => answer,
            Err(error) => return self.refuse(error, resumed, execution),
        };
        answer["spent"] = json!({"steps": spent, "memory": built});
        let budgets = self.meter.remaining;
        let left = Limits {
            steps: budgets.steps.map(|left| left.saturating_sub(spent)),
            memory: budgets.memory.map(|left| left.saturating_sub(built)),
        };
        if let Some(remaining) = left.to_json() {
            answer["remaining"] = remaining;
            if let Some(held) = answer.get("k").and_then(J::as_u64).and_then(|k| self.handles.get_mut(&k)) {
                held.remaining = left;
            }
        }
        answer
    }

    /// A request's error as the client reads it. A run the meter stopped is
    /// the budget the request ran under, exhausted: the execution's own when
    /// that was the smaller bound, the server's per-request one otherwise.
    /// `resumed` is the handle a `resume` named, held again when it was.
    fn refuse(&self, error: EvalError, resumed: Option<u64>, execution: Option<&str>) -> J {
        let (resource, scope, budget, consumed) = match error {
            EvalError::ResourceLimit { resource: "run step budget", .. } => {
                let scope = match self.meter.remaining.steps {
                    Some(left) if left <= self.request_steps => BudgetScope::Execution,
                    _ => BudgetScope::Request,
                };
                (Resource::Steps, scope, self.meter.allowed, self.spent())
            }
            EvalError::ResourceLimit { resource: "run memory budget", .. } => {
                let scope = match self.meter.remaining.memory {
                    Some(left) if left <= self.request_memory => BudgetScope::Execution,
                    _ => BudgetScope::Request,
                };
                (Resource::Memory, scope, self.meter.memory, memory_spent())
            }
            _ => return Failure::of(&error).answer(&error),
        };
        let failure = Failure::BudgetExhausted(Exhaustion {
            resource,
            scope,
            budget,
            consumed,
            resumable: resumed.filter(|k| self.handles.contains_key(k)),
            execution: execution.map(str::to_string),
        });
        failure.answer(&failure)
    }

    /// The compile surface, built on the first compile and kept: it holds
    /// the seed every cache key is proved against, and the environment it
    /// arms on a miss is worth keeping across compiles.
    fn compiler(&mut self) -> Result<&mut CogCompiler, EvalError> {
        if self.compiler.is_none() {
            self.compiler = Some(cog_compiler()?);
        }
        self.compiler.as_mut().ok_or(EvalError::InternalInvariant(
            "compile surface unavailable after construction",
        ))
    }

    /// Install a program under its identity and make it current.
    fn install(&mut self, id: String, (entry, reify, kroot): (V, V, V)) {
        self.installed.retain(|held| *held != id);
        while self.installed.len() >= PROGRAMS_HELD {
            let oldest = self.installed.remove(0);
            self.programs.remove(&oldest);
        }
        self.installed.push(id.clone());
        self.programs.insert(id.clone(), Program::from_parts(entry, reify, kroot));
        self.program = Some(id);
        let programs = &self.programs;
        self.answered.retain(|_, held| programs.contains_key(&held.program));
    }

    /// Answer a recipe this server already compiled, while the program it
    /// installed is held: its parts are installed again, through the same
    /// door as a first compile, and the first answer is given again.
    fn recall(&mut self, recipe: &str) -> Option<J> {
        let Answered { program, parts, answer, .. } = self.answered.get(recipe)
            .filter(|held| self.programs.contains_key(&held.program)).cloned()?;
        self.install(program, parts);
        Some(answer)
    }

    /// What answering a held recipe again costs: what its compile built,
    /// charged before anything is installed, so the memo answers within the
    /// same bound, and with the same count, as the compile it stands for.
    fn recall_charged(&mut self, recipe: &str) -> Result<Option<J>, EvalError> {
        let held = self.answered.get(recipe).filter(|held| self.programs.contains_key(&held.program));
        if let Some(built) = held.map(|held| held.built) {
            charge_memory(built)?;
        }
        Ok(self.recall(recipe))
    }

    /// Install what a recipe compiled to, remember the answer, and give it.
    /// What the request has built by now, the compile and the install, is
    /// what a repeat is charged.
    fn admit(&mut self, recipe: String, compiled: &CachedBundle) -> Result<J, EvalError> {
        let parts = split_bundle(&compiled.value()?)?;
        let program = program_identity(&compiled.dump, &recipe);
        self.install(program.clone(), parts.clone());
        let answer = json!({"ok": true, "op_tags": compiled.op_tags, "program": program, "recipe": recipe});
        let built = memory_spent();
        self.answered.insert(recipe, Answered { program, parts, answer: answer.clone(), built });
        Ok(answer)
    }

    /// A source no pin covers. What comes back is the bundle's dump — the
    /// same bytes a pin holds — so a first compile and a cache hit install
    /// the identical value, rather than the fresh path installing a graph
    /// nothing had round-tripped.
    fn compile(&mut self, source: &str, module: &str, entry: &str, expected_recipe: Option<&str>) -> Result<J, EvalError> {
        if expected_recipe.is_none() {
            if let Some(resp) = self.compile_pinned(source, module, entry) {
                return Ok(resp);
            }
        }
        // A source that `use`s modules is compiled with its closure, from
        // this checkout, and its bundle carries their laws.
        let closure = module_closure(source, module, &repository_root())?;
        let uses: Vec<(&str, &str)> =
            closure.iter().map(|used| (used.name.as_str(), used.source.as_str())).collect();
        // The recipe names the immutable bytes actually handed to the
        // compiler, including its loaded image, rather than a later disk read.
        let recipe = x0k_plan::selfhost::CogRequest {
            seed: blake3::hash(self.compiler()?.seed()).to_hex().to_string(),
            source: source.to_string(), module: module.to_string(),
            entries: Some(vec![entry.to_string()]),
            uses: closure.iter().map(|used| (used.name.clone(), used.source.clone())).collect(),
        }.digest();
        if expected_recipe.is_some_and(|expected| expected != recipe) {
            return Err(EvalError::InvalidInput {
                context: "compilation recipe",
                detail: "the requested recipe differs from the loaded compiler and module content".into(),
            });
        }
        // The recipe names everything the answer is made of, so a recipe
        // this server has answered, whose program it still holds, is answered
        // again from memory. A drive compiles its driver and its method at
        // every run and call; reading the bundle back from the cog cache each
        // time cost a disk read per compile that IO pressure stretched to
        // hundreds of milliseconds (b2387edd).
        if let Some(answer) = self.recall_charged(&recipe)? {
            return Ok(answer);
        }
        let compiled = self.compiler()?
            .entries_in_set(source, module, &[entry], &uses)?
            .remove(entry)
            .ok_or(EvalError::InternalInvariant("a compiled entry went missing"))?;
        let answer = self.admit(recipe, &compiled)?;
        // Activity breadcrumb (event_type column) + structured log row
        // (fields_json) — the house launch-instrumentation pattern.
        #[cfg(feature = "observability")]
        {
            // Both counters are cumulative for this process, so a server
            // that has quietly stopped hitting the cache reads as a rising
            // `module_compiles` beside a flat `cache_hits`.
            let (cache_hits, module_compiles) = self
                .compiler
                .as_ref()
                .map(|compiler| (compiler.hits(), compiler.compiles()))
                .unwrap_or_default();
            let _activity = tracing::info_span!(
                "activity",
                activity.id = %uuid::Uuid::new_v4(),
                "activity.type" = "plan.cog.compiled",
                module,
                entry,
            )
            .entered();
            tracing::info!(
                event_type = "plan.cog.compiled",
                module,
                entry,
                cache_hits,
                module_compiles,
                "cog compiled"
            );
        }
        Ok(answer)
    }

    /// A compile that did not ask for its pin, answered from one when the
    /// request's bytes and the source on disk hash to the row's
    /// `source_hash`; `None` (compile the source) otherwise. The comparison
    /// is of bare bytes, not the closure a row is taken over, so a source
    /// that `use`s modules misses here (vm-server, "What is open").
    fn compile_pinned(&mut self, source: &str, module: &str, entry: &str) -> Option<J> {
        let servitor = servitor_root();
        if !servitor.join(pin::MANIFEST).is_file() {
            return None;
        }
        let stale = |reason: String| {
            trace_seed_stale(module, entry, &reason);
            None
        };
        let manifest = match PinManifest::read(&servitor, module, entry, PinStage::Compile) {
            Ok(manifest) => manifest,
            Err(mismatch) => return stale(mismatch.to_string()),
        };
        let row = match manifest.row(module, entry, PinStage::Compile) {
            Ok(row) => row,
            Err(mismatch) if mismatch.fact == PinFact::Pin => return None,
            Err(mismatch) => return stale(mismatch.to_string()),
        };
        let requested_hash = manifest.digest(source.as_bytes());
        if requested_hash != row.source_hash {
            return stale(format!("request source hash {requested_hash} != manifest {}", row.source_hash));
        }
        let source_path = servitor.join(&row.source);
        let disk_hash = match fs::read(&source_path) {
            Ok(bytes) => manifest.digest(&bytes),
            Err(err) => return stale(format!("source {} unavailable: {err}", source_path.display())),
        };
        if disk_hash != row.source_hash {
            return stale(format!("disk source hash {disk_hash} != manifest {}", row.source_hash));
        }
        let seed = match pin::load_seed(&servitor, &manifest, &row) {
            Ok(seed) => seed,
            Err(mismatch) => return stale(mismatch.to_string()),
        };
        let parts = match pinned_parts(&seed.bytes) {
            Ok(parts) => parts,
            Err(reason) => return stale(reason),
        };
        let id = format!("{}:{}", manifest.hash_alg, seed.digest);
        self.install(id.clone(), parts);
        trace_seed_pinned(module, entry, &seed.path, &row.source_hash, &seed.digest);
        Some(json!({"ok": true, "op_tags": row.op_tags, "program": id}))
    }

    /// A compile held to its pin (`pin: true`): the request's source, closed
    /// over its uses, against the row at compile, then the seed against the
    /// row at load. It answers the pinned program or refuses by name; it never
    /// compiles the source.
    fn compile_held_to_pin(&mut self, source: &str, module: &str, entry: &str) -> Result<J, Refused> {
        let servitor = servitor_root();
        let manifest = PinManifest::read(&servitor, module, entry, PinStage::Compile)?;
        let row = manifest.row(module, entry, PinStage::Compile)?;
        let source_path = servitor.join(&row.source);
        let asked = pin::pinned_source(&source_path, source.as_bytes().to_vec(), module, Some(&repository_root()))
            .map_err(|found| pin::refusal(module, entry, PinStage::Compile, PinFact::Source, &source_path, "", found))?;
        pin::check_source(&manifest, &row, PinStage::Compile, &source_path, &asked.pinned)?;
        let seed = pin::load_seed(&servitor, &manifest, &row)?;
        let parts = pinned_parts(&seed.bytes).map_err(|reason| Refused::Eval(EvalError::InvalidInput {
            context: "pinned program", detail: format!("{}: {reason}", seed.path.display()),
        }))?;
        let id = format!("{}:{}", manifest.hash_alg, seed.digest);
        self.install(id.clone(), parts);
        trace_seed_pinned(module, entry, &seed.path, &row.source_hash, &seed.digest);
        Ok(json!({
            "ok": true, "op_tags": row.op_tags, "program": id,
            "pin": {"module": module, "entry": entry, "source_hash": row.source_hash, "seed_hash": row.seed_hash},
        }))
    }

    /// Run a program from its entry: the one `program` names, or the current
    /// one.
    fn start(&mut self, program: Option<&str>, budget: Option<u64>, arg: Option<&J>,
        execution: Option<String>) -> Result<J, EvalError> {
        let parts = self.program_parts(program)?;
        let arg = arg.map(load_request_value).transpose()?;
        self.run_from(parts, budget, arg, execution)
    }

    /// The parts of the program `program` names, or of the current one.
    fn program_parts(&self, program: Option<&str>) -> Result<Program, EvalError> {
        let Some(id) = program.or(self.program.as_deref()) else {
            return Err(wire_err("start request", "received before compile"));
        };
        self.programs.get(id).cloned().ok_or_else(|| wire_err("start request", format!("unknown program {id:?}")))
    }

    /// Run a program's entry on its arguments to its first boundary.
    fn run_from(&mut self, program: Program, budget: Option<u64>, arg: Option<V>,
        execution: Option<String>) -> Result<J, EvalError> {
        let lead: Vec<V> = budget.map(nat_u).into_iter().chain(arg).collect();
        let cur = force(program.call(&lead))?;
        self.step(cur, program.reify().clone(), execution)
    }

    /// What a remembered start (V6) is remembered under, and the input it
    /// runs on: `None` when the memo is off, the program is not one this
    /// server holds under a content identity, or the input is not data the
    /// memo reads, and then the start runs as a plain one, which answers
    /// whatever it answers. The input is the value `arg` spells, built as a
    /// tree, so two spellings of one value are one key and cost alike.
    fn remembering(&self, program: Option<&str>, arg: Option<&J>) -> Option<(MemoKey, V)> {
        if !self.memo.enabled() {
            return None;
        }
        let id = program.or(self.program.as_deref())?;
        if !memo::content_named(id) || !self.programs.contains_key(id) {
            return None;
        }
        let (input, seed) = memo::canonical_input(arg?).ok()?;
        Some((MemoKey::new(id, &seed), input))
    }

    /// Answer a remembered start from the memo, charged what the run it
    /// stands for spent: the request's meter is put back where the request
    /// found it and drawn down by the recorded steps and bytes, so `spent`
    /// and `remaining` are the run's. `None` when nothing is remembered, or
    /// the request may not spend the recorded cost: a budget the run would
    /// meet stops the run itself, so its refusal is the run's.
    fn recall_reduction(&mut self, key: &MemoKey, execution: Option<&str>) -> Option<J> {
        let (value, cost) = self.memo.recall(key)?;
        if !cost.fits(self.meter.allowed, self.meter.memory) {
            return None;
        }
        let answer = self.done(&value, execution.map(str::to_string)).ok()?;
        set_step_allowance(self.meter.allowed - cost.steps);
        set_memory_allowance(self.meter.memory);
        charge_memory(cost.memory).ok()?;
        Some(answer)
    }

    /// Remember a remembered start that ended `done`, with what it spent.
    /// Anything else, a pending boundary, a refusal or an exhaustion, is
    /// not a pure reduction and is not kept.
    fn remember_reduction(&self, key: &MemoKey, answer: &J) {
        if answer.get("ok") != Some(&J::Bool(true)) || answer.get("status").and_then(J::as_str) != Some("done") {
            return;
        }
        let spent = |resource: &str| answer.get("spent").and_then(|spent| spent.get(resource)).and_then(J::as_u64);
        let (Some(steps), Some(memory)) = (spent("steps"), spent("memory")) else { return };
        let value = answer.get("value")
            .and_then(|table| plan_data_from_table(table).ok())
            .and_then(|data| plan_data_to_value(&data).ok());
        if let Some(value) = value {
            self.memo.remember(key, &value, Cost { steps, memory });
        }
    }

    fn resume(&mut self, k: u64, result: &J, execution: Option<&str>) -> Result<J, EvalError> {
        // One-shot: a continuation is resumed once.
        let held = self.handles.get(&k).ok_or_else(|| {
            wire_err("resume request", format!("unknown continuation handle {k}"))
        })?;
        check_execution(k, held, execution)?;
        let result_v = load_request_value(result)?;
        let held = self.handles.remove(&k).expect("the handle was just read");
        let (effect, run) = (held.effect.clone(), held.execution.clone());
        let outcome = force(effect.answered(result_v)).and_then(|cur| self.step(cur, effect.reify().clone(), run));
        // A run its budget stopped leaves nothing behind: the segment's
        // tables close with the request, and a value is never changed in
        // place. So the suspension is held again exactly as it was, and a
        // resume with a larger budget runs the same segment from the same
        // boundary, at the same cost (V3).
        if matches!(outcome, Err(EvalError::ResourceLimit { resource: "run step budget" | "run memory budget", .. })) {
            self.handles.insert(k, held);
        }
        outcome
    }

    /// Let a suspension go unresumed.
    fn release(&mut self, k: u64, execution: Option<&str>) -> Result<J, EvalError> {
        let held = self.handles.get(&k).ok_or_else(|| {
            wire_err("release request", format!("unknown continuation handle {k}"))
        })?;
        check_execution(k, held, execution)?;
        self.handles.remove(&k);
        Ok(json!({"ok": true}))
    }

    /// Let every suspension of one execution go: the execution ended, or its
    /// host lost it. Other executions' handles stay.
    fn release_execution(&mut self, execution: &str) -> J {
        let before = self.handles.len();
        self.handles.retain(|_, held| held.execution.as_deref() != Some(execution));
        json!({"ok": true, "released": before - self.handles.len()})
    }

    /// V1 snapshot: the held suspension as a value named by the BLAKE3 of its
    /// seed bytes, kept in the snapshot store. `inline` answers the bytes too,
    /// for a host that keeps them elsewhere. The handle stays resumable.
    fn snapshot(&self, k: u64, inline: bool, execution: Option<&str>) -> Result<J, EvalError> {
        let held = self.handles.get(&k).ok_or_else(|| {
            wire_err("snapshot request", format!("unknown continuation handle {k}"))
        })?;
        check_execution(k, held, execution)?;
        let seed = save_seed(&held.effect.held())?;
        let hex = blake3::hash(&seed).to_hex().to_string();
        let stored = self.snapshots.keep(&hex, &seed);
        if !stored && !inline {
            return Err(wire_err("snapshot request", "no snapshot store kept it; ask inline"));
        }
        let mut answer = json!({
            "ok": true, "snapshot": format!("blake3:{hex}"), "bytes": seed.len(), "stored": stored,
        });
        if inline {
            answer["seed"] = J::String(encode_hex(&seed));
        }
        Ok(answer)
    }

    /// V1 restore: the snapshot `name` names, from `seed` when the request
    /// carries the bytes (then kept in the store too) or from the store. Bytes
    /// that do not hash to the name are refused, as is a value that is not a
    /// `Pending`; the answer is the suspended boundary behind a new handle.
    /// Resume a fork of a held suspension with `result` and answer where
    /// the fork stops, its next boundary or its value, keeping nothing: the
    /// suspension named by `k` stays held and resumable, a snapshot stays
    /// what it was, and the fork's own next suspension is never held. A
    /// value is never changed in place, so the fork costs what the segment
    /// costs and the original cannot observe it.
    fn evaluate(&mut self, k: Option<u64>, snapshot: Option<(&str, Option<&str>)>, result: &J) -> Result<J, EvalError> {
        let effect = match (k, snapshot) {
            (Some(k), _) => self.handles.get(&k)
                .ok_or_else(|| wire_err("evaluate request", format!("unknown continuation handle {k}")))?
                .effect.clone(),
            (None, Some((name, encoded))) => self.pending_of(name, encoded, false)?,
            (None, None) => return Err(wire_err("evaluate request", "evaluate without k or snapshot")),
        };
        let result = load_request_value(result)?;
        let mut answer = force(effect.answered(result)).and_then(|cur| self.step(cur, effect.reify().clone(), None))?;
        if let Some(fork) = answer.get("k").and_then(J::as_u64) {
            self.handles.remove(&fork);
        }
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("k");
            fields.insert("fork".into(), J::Bool(true));
        }
        Ok(answer)
    }

    /// The suspension a snapshot holds: its durable value, its closed
    /// continuation and that continuation's reifying dispatch. Inline bytes
    /// are kept in the store only when `keep`.
    fn pending_of(&self, name: &str, encoded: Option<&str>, keep: bool) -> Result<Effect, EvalError> {
        let hex = snapshot_hex(name)?;
        let bytes = match encoded {
            Some(encoded) => decode_hex(encoded)?,
            None => self.snapshots.read(name, hex)?,
        };
        let actual = blake3::hash(&bytes).to_hex().to_string();
        if actual != hex {
            return Err(wire_err(
                "restore request",
                format!("snapshot {name} does not verify: its bytes hash to blake3:{actual}"),
            ));
        }
        // Decode before keeping: bytes the seed reader refuses, such as a pin
        // whose interior is a redex (D-034), never enter the store.
        let held = load_seed_with_mode(&bytes, SeedLoadMode::Preserving)?;
        if encoded.is_some() && keep {
            self.snapshots.keep(hex, &bytes);
        }
        Effect::from_held(&held)
            .map_err(|_| wire_err("restore request", "seed does not encode Effect(tag, arg, k) with its reifying dispatch"))
    }

    fn restore(&mut self, name: &str, encoded: Option<&str>, execution: Option<String>) -> Result<J, EvalError> {
        let effect = self.pending_of(name, encoded, true)?;
        self.hold_pending(effect, execution)
    }

    fn hold_pending(&mut self, effect: Effect, execution: Option<String>) -> Result<J, EvalError> {
        let eff = force(effect.tag().clone())?;
        let eff_tag = u64::try_from(&get_nat(&eff)).map_err(|_| EvalError::IntegerOutOfRange {
            context: "effect tag",
            value: get_nat(&eff).to_string(),
        })?;
        let arg = dump_data_table(effect.arg())?;
        if self.handles.len() >= HANDLES_HELD {
            return Err(EvalError::ResourceLimit {
                resource: "held continuation handles",
                limit: HANDLES_HELD as u64,
            });
        }
        let handle = self.next;
        self.next = self.next.checked_add(1).ok_or(EvalError::ResourceLimit {
            resource: "continuation handles",
            limit: u64::MAX,
        })?;
        self.handles.insert(
            handle,
            HeldSuspension { effect, execution: execution.clone(), remaining: Limits::default() },
        );
        let mut answer = json!({
            "ok": true, "status": "pending", "tag": eff_tag, "arg": arg, "k": handle
        });
        if let Some(execution) = execution {
            answer["execution"] = J::String(execution);
        }
        Ok(answer)
    }

    /// Read where a program at weak head stopped (`embed::stop_of`): an
    /// effect's continuation stays here behind a monotone handle, and only
    /// data crosses the wire.
    fn step(&mut self, cur: V, reify: V, execution: Option<String>) -> Result<J, EvalError> {
        match stop_of(&cur, &reify)? {
            Stop::Effect(effect) => {
                let response = self.hold_pending(effect, execution)?;
                #[cfg(feature = "observability")]
                {
                    let eff_tag = response.get("tag").and_then(J::as_u64).unwrap_or_default();
                    let handle = response.get("k").and_then(J::as_u64).unwrap_or_default();
                    let arg = response.get("arg").cloned().unwrap_or(J::Null);
                    let _activity = tracing::info_span!(
                        "activity",
                        activity.id = %uuid::Uuid::new_v4(),
                        "activity.type" = "plan.effect.pending",
                        tag = eff_tag,
                        k = handle,
                    )
                    .entered();
                    tracing::info!(
                        event_type = "plan.effect.pending",
                        tag = eff_tag,
                        k = handle,
                        arg_blake3 = %dump_blake3(&arg),
                        "effect pending"
                    );
                }
                Ok(response)
            }
            Stop::Value(value) => self.done(&value, execution),
        }
    }

    /// The `done` boundary of a run's final value: a run's own, or one the
    /// reduction memo remembered, through the same dump.
    fn done(&self, value: &V, execution: Option<String>) -> Result<J, EvalError> {
        let value = dump_data_table(value)?;
        #[cfg(feature = "observability")]
        {
            let _activity = tracing::info_span!(
                "activity",
                activity.id = %uuid::Uuid::new_v4(),
                "activity.type" = "plan.effect.done",
            )
            .entered();
            tracing::info!(
                event_type = "plan.effect.done",
                value_blake3 = %dump_blake3(&value),
                "cog drive done"
            );
        }
        let mut answer = json!({"ok": true, "status": "done", "value": value});
        if let Some(execution) = execution {
            answer["execution"] = J::String(execution);
        }
        Ok(answer)
    }
}

/// How a request's segment ended, as its `vm_segment` row says it.
fn outcome_of(resp: &J) -> &'static str {
    if resp.get("ok").and_then(J::as_bool) != Some(true) {
        return match resp.pointer("/failure/kind").and_then(J::as_str) {
            Some("budget_exhausted") => "exhausted",
            _ => "error",
        };
    }
    match resp.get("status").and_then(J::as_str) {
        Some("pending") => "pending",
        Some("done") => "done",
        _ => "ok",
    }
}

fn default_servitor_root() -> PathBuf {
    x0k_plan::selfhost::source_root()
        .join("substrate/cells/servitor")
}

fn request_recipe(request: &J) -> Result<Option<&str>, EvalError> {
    match request.get("recipe") {
        None | Some(J::Null) => Ok(None),
        Some(J::String(recipe)) => Ok(Some(recipe.as_str())),
        Some(_) => Err(EvalError::InvalidInput {
            context: "compilation recipe", detail: "expected a text recipe".into(),
        }),
    }
}

fn main() {
    // Timeline rows (parquet, via the writer daemon) when built with
    // `x0k-subscriber`, which installs x0k's subscriber for the plain
    // `tracing` events the machine and this server emit; stderr-only
    // otherwise. Init failure is non-fatal — the server's job is the
    // protocol, not the telemetry.
    #[cfg(feature = "x0k-subscriber")]
    let _ = x0k_env::init_logging("x0k-plan");
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let budget = request_step_budget();
    let memory = request_memory_budget();
    // The width bound holds for every request, budgeted or not: no single
    // step builds a natural wider than it, so no one step can take the
    // host's memory before a budget is compared (machine, "The named
    // primitives").
    set_nat_width_limit(nat_width_bits());
    let mut ev = Evaluator::new(budget, memory);
    // The jets of the modules bodies read with (`Core.Read`, `Core.Fixed`),
    // armed once for this thread, which evaluates every request. Unarmed,
    // a body still answers, by its laws.
    if let Some(unarmed) = x0k_plan::jets::arm_for_bodies(&repository_root()) {
        eprintln!("vm_server: {unarmed}");
    }
    let mut recorder = Recorder::from_env();
    let mut input = stdin.lock();
    loop {
        let line = match read_wire_line(&mut input) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => {
                let _ = writeln!(out, "{}", Failure::invalid("request line", error.to_string()).answer(&error));
                let _ = out.flush();
                break;
            }
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Each request is one reduction segment: a cog runs from one
        // suspension to the next, and a suspension is captured as a value, so
        // no sharing carries from one request into the next
        // (`x0k:implementation/plan-vm/machine`). The journal is the rust
        // host's, and its position does not cross this wire, so the row
        // names the program only.
        let segment = Segment::open_as(SegmentLabel {
            host: "vm_server",
            seed: ev.program.clone(),
            ..SegmentLabel::default()
        });
        // Every request is metered by the server's per-request bounds, of
        // steps and of memory; an execution verb meters again by its
        // execution's budget, and a compile by its own limits.
        ev.meter(Limits::default());
        // What the retained ring keeps of this request: its ordinal, when
        // it began, and the verb and execution it named once it is read.
        let (request, began) = (recorder.next_request(), std::time::Instant::now());
        let mut asked: (String, Option<String>) = (String::new(), None);
        let resp = match parse_request(line).and_then(|req| Ok((request_execution(&req)?, req))) {
            Err(e) => Failure::of(&e).answer(&e),
            Ok((execution, req)) => { asked = (req.get("op").and_then(J::as_str).unwrap_or("").to_string(), execution.clone());
              match req.get("op").and_then(J::as_str).unwrap_or("") {
                // The retained grade: the ring of recent requests and the
                // last one a failure surfaced (`recorder.md`).
                "retained" => {
                    let mut said = recorder.answer_with(law_rows());
                    // The other half of what the server retains: its
                    // snapshots, bounded by the store's own byte budget.
                    said["captures"] = json!({"budget": ev.snapshots.budget, "bytes": ev.snapshots.held.get()});
                    said
                }
                // The handshake: who this server is, or why it will not
                // serve the version asked for. Answered inside the request's
                // segment, so the jet mode it names is the one requests
                // reduce under.
                "hello" => match protocol::admit(&req) {
                    Ok(()) => protocol::hello_answer_serving(
                        (budget != u64::MAX).then_some(budget),
                        (memory != u64::MAX).then_some(memory),
                        if ev.memo.enabled() {
                            &[protocol::REDUCTION_MEMO, protocol::PIN_CHECK]
                        } else {
                            &[protocol::PIN_CHECK]
                        },
                    ),
                    Err(failure) => failure.answer(&failure),
                },
                // A compile is bounded as a request: by the server's
                // per-request bounds, or the lower `limits` it carries. It
                // answers what it built; it reports no steps, because a
                // cache hit takes none and steps are not charged for one.
                // A compile that asks `pin: true` is held to its pin and
                // answered by it or refused by name (protocol V4).
                "compile" => match protocol::request_limits(&req)
                    .and_then(|limits| Ok((limits, protocol::request_pin(&req)?)))
                {
                    Err(failure) => failure.answer(&failure),
                    Ok((limits, pinned)) => {
                        ev.meter_request(limits);
                        let source = req.get("source").and_then(J::as_str).unwrap_or("");
                        let module = req.get("module").and_then(J::as_str).unwrap_or("Eff");
                        let entry = req.get("entry").and_then(J::as_str).unwrap_or("");
                        let compiled = if pinned {
                            ev.compile_held_to_pin(source, module, entry)
                        } else {
                            request_recipe(&req)
                                .and_then(|recipe| ev.compile(source, module, entry, recipe))
                                .map_err(Refused::Eval)
                        };
                        match compiled {
                            Ok(mut answer) => {
                                answer["spent"] = json!({"memory": memory_spent()});
                                answer
                            }
                            Err(Refused::Pin(mismatch)) => {
                                let failure = Failure::PinMismatch(mismatch);
                                failure.answer(&failure)
                            }
                            Err(Refused::Eval(error)) => ev.refuse(error, None, None),
                        }
                    }
                },
                // The execution verbs (V3): each may carry `limits`, the
                // steps and memory its execution may spend from here on. A
                // start or a restore runs unbudgeted in what it names no
                // limit for; a resume spends what its execution had left at
                // the suspension of each resource it names none for.
                // A start may ask to be remembered (V6, `memo`): answered
                // from the reduction memo when it holds this program on
                // this value and the request may spend what that cost, run
                // otherwise, and kept when the run ends `done`.
                "start" => match protocol::request_limits(&req)
                    .and_then(|limit| Ok((limit, protocol::request_memo(&req)?)))
                {
                    Err(failure) => failure.answer(&failure),
                    Ok((limit, memo)) => {
                        ev.meter(limit);
                        let program = req.get("program").and_then(J::as_str);
                        let arg = req.get("arg").filter(|a| !a.is_null());
                        match memo.then(|| ev.remembering(program, arg)).flatten() {
                            None => {
                                let budget = req.get("budget").and_then(J::as_u64);
                                let outcome = ev.start(program, budget, arg, execution.clone());
                                ev.settle(outcome, None, execution.as_deref())
                            }
                            Some((key, input)) => match ev.recall_reduction(&key, execution.as_deref()) {
                                Some(answer) => ev.settle(Ok(answer), None, execution.as_deref()),
                                None => {
                                    // A recall that declined may have read;
                                    // the run starts from a fresh meter.
                                    ev.meter(limit);
                                    let outcome = ev.program_parts(program)
                                        .and_then(|parts| ev.run_from(parts, None, Some(input), execution.clone()));
                                    let answer = ev.settle(outcome, None, execution.as_deref());
                                    ev.remember_reduction(&key, &answer);
                                    answer
                                }
                            },
                        }
                    }
                },
                "resume" => match (req.get("k").and_then(J::as_u64), req.get("result"), protocol::request_limits(&req)) {
                    (_, _, Err(failure)) => failure.answer(&failure),
                    (Some(k), Some(result), Ok(limit)) => {
                        let (remaining, owner) = match ev.handles.get(&k) {
                            Some(held) => (limit.over(held.remaining), held.execution.clone()),
                            None => (limit, None),
                        };
                        ev.meter(remaining);
                        let outcome = ev.resume(k, result, execution.as_deref());
                        ev.settle(outcome, Some(k), owner.as_deref())
                    }
                    (None, _, _) => invalid("resume request", "resume without k"),
                    (_, None, _) => invalid("resume request", "resume without result"),
                },
                "release" => match (req.get("k").and_then(J::as_u64), execution.as_deref()) {
                    (Some(k), execution) => ev
                        .release(k, execution)
                        .unwrap_or_else(|error| Failure::of(&error).answer(&error)),
                    (None, Some(execution)) => ev.release_execution(execution),
                    (None, None) => invalid("release request", "release without k or execution"),
                },
                "snapshot" => match req.get("k").and_then(J::as_u64) {
                    Some(k) => ev
                        .snapshot(k, req.get("inline").and_then(J::as_bool).unwrap_or(false), execution.as_deref())
                        .unwrap_or_else(|error| Failure::of(&error).answer(&error)),
                    None => invalid("snapshot request", "snapshot without k"),
                },
                "restore" => match (req.get("snapshot").and_then(J::as_str), protocol::request_limits(&req)) {
                    (_, Err(failure)) => failure.answer(&failure),
                    (Some(name), Ok(limit)) => {
                        ev.meter(limit);
                        let outcome = ev.restore(name, req.get("seed").and_then(J::as_str), execution.clone());
                        ev.settle(outcome, None, execution.as_deref())
                    }
                    (None, _) => invalid("restore request", "restore without snapshot"),
                },
                "evaluate" => match (req.get("result"), protocol::request_limits(&req)) {
                    (_, Err(failure)) => failure.answer(&failure),
                    (None, _) => invalid("evaluate request", "evaluate without result"),
                    (Some(result), Ok(limit)) => {
                        ev.meter(limit);
                        let snapshot = req.get("snapshot").and_then(J::as_str)
                            .map(|name| (name, req.get("seed").and_then(J::as_str)));
                        let outcome = ev.evaluate(req.get("k").and_then(J::as_u64), snapshot, result);
                        ev.settle(outcome, None, None)
                    }
                },
                "shutdown" => {
                    let _ = writeln!(out, "{}", json!({"ok": true, "status": "bye"}));
                    let _ = out.flush();
                    return;
                }
                // A verb a grade reserves is refused by that grade, so a
                // client learns what this server cannot see, not that the
                // verb is misspelt.
                other => match protocol::verb_grade(other) {
                    Some(grade) => {
                        let supplies = protocol::server_grades();
                        let named: Vec<&str> = supplies.iter().map(|grade| grade.as_str()).collect();
                        protocol::grade_unavailable(grade, &supplies).answer(format!(
                            "{other} needs the {} grade, and this server supplies {}", grade.as_str(), named.join(", ")))
                    }
                    None => invalid("request", &format!("unknown op {other:?}")),
                },
            } },
        };
        let (resp, encoded) = match encode_wire_value(&resp) {
            Ok(encoded) => (resp, encoded),
            Err(error) => {
                let refused = Failure::of(&error).answer(&error);
                let encoded = encode_wire_value(&refused).expect("bounded resource error");
                (refused, encoded)
            }
        };
        recorder.keep_with(Row::of(request, &asked.0, asked.1.as_deref(), &resp,
            u64::try_from(began.elapsed().as_micros()).unwrap_or(u64::MAX)), law_rows);
        segment.finish(outcome_of(&resp));
        if out.write_all(&encoded).and_then(|_| out.write_all(b"\n"))
            .and_then(|_| out.flush()).is_err() { break; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x0k_plan::value::{app, Val};

    /// The snapshot store is the account's alone: made 0700, each snapshot
    /// 0600, and a directory this account made 0755 is tightened and used.
    /// (Another account's is passed over: `selfhost`'s and `memo`'s tests.)
    #[cfg(unix)]
    #[test]
    fn the_snapshot_store_is_this_accounts_alone() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).expect("stat").permissions().mode() & 0o7777;
        let at = |dir: &Path| SnapshotStore {
            dir: Some(dir.to_path_buf()),
            budget: SNAPSHOT_BUDGET,
            held: std::cell::Cell::new(None),
        };
        let scratch = tempfile::tempdir().expect("scratch");
        let (hex, fresh) = ("ab".repeat(32), scratch.path().join("fresh"));
        let store = at(&fresh);
        assert!(store.keep(&hex, b"seed"));
        assert_eq!((mode(&fresh), mode(&fresh.join(format!("{hex}.seed")))), (0o700, 0o600));
        assert_eq!(store.read("s", &hex).expect("kept"), b"seed");

        let open = scratch.path().join("open");
        fs::create_dir(&open).expect("a directory made before");
        fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).expect("0755");
        let opened = at(&open);
        assert!(opened.keep(&hex, b"seed"), "a 0755 store this account owns keeps");
        assert_eq!((mode(&open), mode(&open.join(format!("{hex}.seed")))), (0o700, 0o600), "once it is tightened");
        assert_eq!(opened.read("s", &hex).expect("kept"), b"seed");
    }

    /// A bundle the codec refuses, whose entry is `entry`: its root holds an
    /// application spine nested past `MAX_FULL_DUMP_DEPTH`, so it has no dump.
    fn undumpable(entry: u64) -> CachedBundle {
        let mut deep = nat_u(0);
        for _ in 0..(x0k_plan::codec::MAX_FULL_DUMP_DEPTH + 2) {
            deep = app(deep, nat_u(0));
        }
        let bundle = app(app(nat_u(entry), nat_u(0)), deep);
        let refused = CachedBundle::of(&bundle, &std::collections::BTreeMap::new(), &Default::default());
        assert!(refused.dump.is_empty(), "the codec refuses it");
        refused
    }

    /// The entry of the program a request with no `program` would run.
    fn current_entry(ev: &Evaluator) -> V {
        let id = ev.program.as_deref().expect("a current program");
        ev.programs[id].entry().clone()
    }

    /// Two programs the codec cannot dump are two programs. Both were once
    /// named `blake3` of no bytes, and the recipe memo then answered the
    /// first recipe again by making that shared id current, which held the
    /// second program: the gate's ask ran under the retry history's append.
    #[test]
    fn two_undumpable_programs_keep_apart_and_a_repeat_installs_its_own() {
        let mut ev = Evaluator::new(u64::MAX, u64::MAX);
        let (gate, append) = ("ab".repeat(32), "cd".repeat(32));
        let first = ev.admit(gate.clone(), &undumpable(1)).expect("admitted");
        let second = ev.admit(append.clone(), &undumpable(2)).expect("admitted");
        assert_eq!(first["program"], format!("recipe:blake3:{gate}"));
        assert_eq!(second["program"], format!("recipe:blake3:{append}"));
        assert_ne!(first["program"], second["program"]);

        // The same recipe compiled twice: the second answer is the first,
        // and the program now current is the one that recipe compiled.
        assert_eq!(ev.recall(&gate), Some(first.clone()));
        assert_eq!(ev.program.as_deref(), first["program"].as_str());
        assert!(x0k_plan::value::val_eq(&current_entry(&ev), &nat_u(1)), "the gate's own entry");
        assert_eq!(ev.recall(&append), Some(second.clone()));
        assert!(x0k_plan::value::val_eq(&current_entry(&ev), &nat_u(2)), "the append's own entry");
        assert_eq!(ev.recall(&"ef".repeat(32)), None, "a recipe never answered is compiled");
    }

    /// A bundle with bytes is named by them, and a recipe whose program was
    /// let go from the held set is not answered from memory.
    #[test]
    fn a_dumped_program_is_named_by_its_bytes_and_a_let_go_one_is_compiled_again() {
        assert_eq!(program_identity(b"[]", "r"), format!("blake3:{}", blake3::hash(b"[]").to_hex()));
        assert_eq!(program_identity(b"", "r"), "recipe:blake3:r");
        let mut ev = Evaluator::new(u64::MAX, u64::MAX);
        let recipe = "01".repeat(32);
        ev.admit(recipe.clone(), &undumpable(7)).expect("admitted");
        for other in 0..PROGRAMS_HELD {
            ev.admit(format!("{other:064x}"), &undumpable(8)).expect("admitted");
        }
        assert_eq!(ev.recall(&recipe), None, "its program was let go, so it is compiled afresh");
        assert!(ev.answered.len() <= PROGRAMS_HELD, "what is remembered is bounded by what is held");
    }

    /// A client that compiles ten times as many programs as the server
    /// holds: what is held and what is remembered stay at the bound, and
    /// the current program is the last one compiled.
    #[test]
    fn ten_times_the_programs_held_keeps_to_the_bound() {
        let mut ev = Evaluator::new(u64::MAX, u64::MAX);
        for other in 0..10 * PROGRAMS_HELD {
            ev.admit(format!("{other:064x}"), &undumpable(other as u64)).expect("admitted");
            assert!(ev.installed.len() <= PROGRAMS_HELD, "{} held", ev.installed.len());
            assert!(ev.answered.len() <= PROGRAMS_HELD, "{} remembered", ev.answered.len());
        }
        let last = format!("{:064x}", 10 * PROGRAMS_HELD - 1);
        assert_eq!(ev.recall(&last).and_then(|answer| answer["program"].as_str().map(String::from)), ev.program);
    }

    /// Every request may build at most the server's bound; a compile's or
    /// an execution's own limit lowers it, never raises it; and a memory
    /// exhaustion names the bound that was the smaller: the execution's when
    /// it was, the request's otherwise, and always the request's for a
    /// compile.
    #[test]
    fn every_request_is_held_to_the_request_memory_bound() {
        let mut ev = Evaluator::new(u64::MAX, 1000);
        let stopped = || EvalError::ResourceLimit { resource: "run memory budget", limit: 0 };
        let scope_of = |ev: &Evaluator| {
            let refused = ev.refuse(stopped(), None, None);
            (refused["failure"]["scope"].clone(), refused["failure"]["budget"].as_u64())
        };
        ev.meter(Limits::default());
        assert_eq!(scope_of(&ev), (json!("request"), Some(1000)), "a request that names no limit");
        ev.meter_request(Limits { steps: None, memory: Some(10) });
        assert_eq!(scope_of(&ev), (json!("request"), Some(10)), "a compile's own limit is still the request's");
        ev.meter_request(Limits { steps: None, memory: Some(5000) });
        assert_eq!(scope_of(&ev), (json!("request"), Some(1000)), "and cannot raise the server's");
        ev.meter(Limits { steps: None, memory: Some(10) });
        assert_eq!(scope_of(&ev), (json!("execution"), Some(10)), "an execution's smaller budget");
        ev.meter(Limits { steps: None, memory: Some(5000) });
        assert_eq!(scope_of(&ev), (json!("request"), Some(1000)), "an execution's larger budget");
        set_memory_allowance(u64::MAX);
        set_step_allowance(u64::MAX);
    }

    fn nested(depth: usize) -> String {
        format!("{}{}", "[".repeat(depth), "]".repeat(depth))
    }

    #[test]
    fn compilation_recipe_is_optional_text_and_other_forms_refuse() {
        assert_eq!(super::request_recipe(&json!({})).unwrap(), None);
        assert_eq!(super::request_recipe(&json!({"recipe": null})).unwrap(), None);
        assert_eq!(super::request_recipe(&json!({"recipe": "held"})).unwrap(), Some("held"));
        for value in [json!(17), json!(true), json!([]), json!({})] {
            assert!(super::request_recipe(&json!({"recipe": value})).is_err());
        }
    }

    #[test]
    fn request_depth_counts_structure_and_stops_past_the_limit() {
        assert!(check_request_depth(&nested(3), 3).is_ok());
        assert!(matches!(
            check_request_depth(&nested(4), 3),
            Err(EvalError::ResourceLimit {
                resource: "request nesting depth",
                limit: 3
            })
        ));
        // Siblings do not add up: depth is the widest open run, not a total.
        assert!(check_request_depth("[[],[],[],{}]", 2).is_ok());
        assert!(check_request_depth("[[],[],{\"a\":[]}]", 3).is_ok());
        assert!(check_request_depth("[[],[],{\"a\":[]}]", 2).is_err());
    }

    #[test]
    fn request_depth_skips_string_contents_and_their_escapes() {
        // Brackets inside a string are text.
        assert!(check_request_depth(r#"{"s":"[[[[{{{{"}"#, 1).is_ok());
        // An escaped quote does not close the string ...
        assert!(check_request_depth(r#"{"s":"\"[[[["}"#, 1).is_ok());
        // ... and an escaped backslash does not escape the closing quote.
        assert!(check_request_depth(r#"{"s":"\\","t":[[1]]}"#, 2).is_err());
        assert!(check_request_depth(r#"{"s":"\\","t":[[1]]}"#, 3).is_ok());
        // Multi-byte UTF-8 inside and outside strings changes nothing.
        assert!(check_request_depth("{\"é\":\"ü[\",\"x\":[\"✓\"]}", 2).is_ok());
    }

    /// A list far longer than the request depth bound loads from the table and
    /// answers as the table; a table holding a law, and a value that is not a
    /// table, are refused.
    #[test]
    fn a_request_value_table_carries_any_length_of_data_only() {
        let length = x0k_plan::codec::MAX_CODEC_DEPTH * 4;
        let mut rows = vec![json!(["n", "0"]), json!(["n", "1"])];
        let mut list = 0;
        for _ in 0..length {
            rows.push(json!(["a", 1, 0]));
            rows.push(json!(["a", rows.len() - 1, list]));
            list = rows.len() - 1;
        }
        let table = json!({"table": rows, "root": list});
        let line = json!({"op": "start", "arg": table}).to_string();
        let parsed = parse_request(&line).expect("a table line is shallow");
        let mut value = load_request_value(&parsed["arg"]).expect("loads");
        let mut walked = 0;
        while let Val::App(cell, tail) = &*value.clone() {
            assert!(matches!(&**cell, Val::App(..)), "a cons cell");
            walked += 1;
            value = tail.clone();
        }
        assert_eq!(walked, length);
        let answer = dump_data_table(&load_request_value(&parsed["arg"]).unwrap()).expect("dumps");
        let line = json!({"ok": true, "status": "done", "value": answer}).to_string();
        let mut value = load_request_value(&parse_request(&line).unwrap()["value"]).expect("reloads");
        let mut answered = 0;
        while let Val::App(_, tail) = &*value.clone() {
            answered += 1;
            value = tail.clone();
        }
        assert_eq!(answered, length, "the answer carries the whole list back");
        let law_row = json!({"table": [["n", "1"], ["n", "0"], ["l", "1", 0, 1]], "root": 2});
        assert!(load_request_value(&law_row).unwrap_err().to_string().contains("non-data row"));
        assert!(load_request_value(&json!(["n", "7"])).is_err(), "only the table loads");
    }

    #[test]
    fn a_refused_line_answers_with_the_resource_limit_error() {
        let line = format!("{{\"op\":\"resume\",\"k\":0,\"result\":{}}}", nested(10_000));
        match parse_request(&line) {
            Err(e @ EvalError::ResourceLimit { .. }) => {
                assert!(e.to_string().contains("request nesting depth"), "{e}")
            }
            other => panic!("expected a resource-limit refusal, got {other:?}"),
        }
    }
}
