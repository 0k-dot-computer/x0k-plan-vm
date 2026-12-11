//! Differential harness: run the vector corpus through an INDEPENDENT PLAN
//! evaluator — reaver, upstream's Haskell PLAN implementation, the one the
//! spec was frozen from — and through this crate's Rust evaluator, and report
//! where they disagree.
//!
//! This is an on-demand tool, not a gate. The always-on check is the Rust
//! contract suite (`tests/contract.rs`), whose frozen corpus
//! (`vectors/frozen/`) holds what this harness once checked against the
//! retired legacy Python lane. When to run it is stated in the contract
//! chapter, § "When the independent oracle runs": evaluator-semantics
//! changes, a new D-0xx adjudication, a fuzz campaign, and triaging a
//! suspected divergence. Performance-only changes that keep step counts
//! identical do not need it.
//!
//! Value vectors (`"kind":"value"`, a full-dump PLAN value) are forced on both
//! sides and their normal forms compared structurally. Cog vectors
//! (`"kind":"cog"`) are skipped: the oracle has no effect-protocol lane, and
//! their event streams and canonical bytes are frozen in the contract suite.
//! Every corpus run also holds the oracle's answers against the frozen
//! records, forced to the depth the oracle prints at (D-032), and prints that
//! count beside the live comparison.
//!
//! Where reaver and plan-vm disagree, live or against a frozen record, a
//! third engine runs as the tie-breaker: `spec/Plan.hs`, the PLAN
//! specification's own reference interpreter (`oracle/spec/`, built by the
//! flake as `spec-oracle`). The run ends with the three-way table, plan-vm /
//! reaver / spec-Plan.hs, and "not run" wherever Plan.hs cannot evaluate the
//! vector. `--spec-oracle` runs it on every vector instead. Its answer is
//! evidence for a ruling, not the ruling (contract chapter, same section).
//!
//! No Python runs anywhere in this harness. The default
//! oracle was marduk, upstream Gallowglass's Python runtime, served by a
//! Python sidecar that also compiled cog bundles with the bootstrap compiler.
//! The operator retired it in favour of reaver. `--freeze-bundles`
//! now compiles with the self-hosted compiler this crate runs natively.
//!
//! Usage:
//!   cargo run --bin differ -- [--vectors DIR] [--reaver BIN] [--spec BIN] [--spec-oracle]
//!       (--reaver defaults to $X0K_REAVER_ORACLE, else `reaver-oracle` on PATH,
//!        built by `nix build .#reaver-oracle`; --spec to $X0K_SPEC_ORACLE,
//!        else `spec-oracle` on PATH, built by `nix build .#spec-oracle`)
//!   cargo run --bin differ -- --fuzz SEED [--fuzz-count N] [--fuzz-form legacy|spec] [--spec-oracle]
//!   cargo run --bin differ -- --fuzz-pure SEED [--fuzz-count N]     (no oracle)
//!   cargo run --bin differ -- --freeze-bundles    (compile missing cog bundles; no oracle)
//!   cargo run --release --bin differ -- --bench VECTOR [--bench-iters N]  (no oracle)
//!
//! Exit code 0 iff every vector agrees (or both lanes refuse). A vector whose
//! frozen record says it does not decode (D-034: a pin whose interior is a
//! redex) is a ruled refusal: it counts as neither a pass nor a failure, and
//! the run prints what reaver answered for it. It fails only if plan-vm stops
//! refusing it. Every Rust-side run is bounded by a per-run step budget
//! (`CASE_STEP_BUDGET`); a vector plan-vm spends it on (v25, a divergent
//! argument) is a BUDGET verdict, also neither a pass nor a failure, unless
//! the oracle reached a value there. Each oracle process runs under a heap
//! limit (`+RTS -M2g`, `X0K_ORACLE_HEAP`); a vector it reaches the limit on
//! is a HEAP verdict, neither a pass nor a failure. Unimplemented surface is
//! printed explicitly at the end — no silent gaps.

use num_bigint::BigUint;
use serde_json::{json, Value as J};
#[cfg(test)]
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use x0k_plan::codec::{
    canonical_data_bytes, decode_ctor, dump_data, dump_full, journal_hash_bytes, load_data,
    load_full, nat_to_hex,
};
use x0k_plan::eval::{arity, force, set_run_step_budget, EvalError};
use x0k_plan::seed::{compute_pin_id, load_seed, save_seed};
use x0k_plan::selfhost::{compile_cog, compiler_environment};
use x0k_plan::value::{app, law, nat_u, pin, str_nat, val_eq, Val, V};

/// The plan machine allocates on nearly every step, so this binary
/// allocates through jemalloc (x0k-plan's `jemalloc` feature says why).
#[cfg(all(unix, feature = "jemalloc"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// The checkout this crate sits in: four levels above its manifest
/// (`substrate/crates/platform/x0k-plan`).
fn repo_root() -> PathBuf {
    x0k_plan::selfhost::source_root()
        .to_path_buf()
}

/// This crate's directory in that checkout: whichever of its homes is there.
fn crate_dir() -> PathBuf {
    let root = repo_root();
    x0k_plan::selfhost::CRATE_HOMES
        .iter()
        .map(|home| root.join(home))
        .find(|dir| dir.is_dir())
        .unwrap_or(root)
}

/// Read a JSON file with serde's recursion limit off: compiled bundles nest
/// deeper than 128 levels, and every input is a file this repo produced.
fn read_deep_json(path: &Path) -> Result<J, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).map_err(|e| format!("{}: {e}", path.display()))
}

/// The oracle: reaver, upstream's Haskell PLAN implementation, behind a
/// one-JSON-line-in/out protocol (`oracle/reaver/ReaverOracle.hs`, built by
/// the flake as `reaver-oracle`). It is the implementation the spec was frozen
/// from, and it serves `eval_dump` only.
const REAVER_BACKEND: &str = "reaver";

/// The tie-breaker: `spec/Plan.hs`, the PLAN specification's own reference
/// interpreter, behind the same protocol (`oracle/spec/SpecOracle.hs`, built
/// by the flake as `spec-oracle`). It runs where reaver and plan-vm disagree,
/// or on every vector under `--spec-oracle`, and it answers "not run" for what
/// Plan.hs does not evaluate: BPLAN and RPLAN, and the opcode pins whose
/// meaning Plan.hs and `SPEC.txt` read apart.
const SPEC_BACKEND: &str = "spec-Plan.hs";

/// Oracles the harness once had, refused by name when a script asks for one.
/// The legacy Python lane (`dev/harness/bplan.py`) and marduk were both
/// retired.
const RETIRED_ORACLES: &[&str] = &["legacy", "marduk"];

struct LineProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// Which evaluator answers, for every line this run prints.
    label: &'static str,
}

/// The heap each oracle process may use, as GHC's `-M` takes it. Both
/// oracles are GHC binaries built with `-rtsopts`, and their builds default
/// to `-M8g` (`oracle/*/*.cabal`). On a divergent term each grew to that
/// inside its 10 s timeout, beside the other: differ bounds them itself, so
/// the bound holds whoever runs it. `X0K_ORACLE_HEAP` overrides it.
const ORACLE_HEAP_DEFAULT: &str = "2g";

fn oracle_heap() -> String {
    std::env::var("X0K_ORACLE_HEAP").unwrap_or_else(|_| ORACLE_HEAP_DEFAULT.to_string())
}

/// Did an oracle refuse because it reached its heap limit? Both answer
/// `<label>: heap overflow` and go on serving. That is a limit, not the
/// engine's answer, so it is a verdict of its own ([`ValueCase::OracleHeap`]).
fn is_heap_refusal(py: &Result<J, String>) -> bool {
    py.as_ref().is_err_and(|e| e.ends_with("heap overflow"))
}

impl LineProc {
    /// Spawn an oracle binary under the heap limit. It needs no checkout
    /// and no cwd.
    fn spawn(bin: &str, label: &'static str) -> Result<LineProc, String> {
        Self::spawn_with_heap(bin, label, &oracle_heap())
    }

    fn spawn_with_heap(bin: &str, label: &'static str, heap: &str) -> Result<LineProc, String> {
        let mut child = Command::new(bin)
            .args(["+RTS", &format!("-M{heap}"), "-RTS"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn {bin}: {e}"))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Ok(LineProc {
            child,
            stdin,
            stdout,
            label,
        })
    }

    fn spawn_reaver(bin: &str) -> LineProc {
        LineProc::spawn(bin, REAVER_BACKEND).unwrap_or_else(|e| {
            panic!("{e} (nix build .#reaver-oracle, then --reaver <out>/bin/reaver-oracle)")
        })
    }

    fn call(&mut self, req: &J) -> Result<J, String> {
        serde_json::to_writer(&mut self.stdin, req).map_err(|e| e.to_string())?;
        self.stdin.write_all(b"\n").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        let n = self
            .stdout
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("oracle closed stdout".into());
        }
        let mut decoder = serde_json::Deserializer::from_str(line.trim_end());
        decoder.disable_recursion_limit();
        let resp: J = serde::Deserialize::deserialize(&mut decoder).map_err(|e| e.to_string())?;
        match resp.get("ok").and_then(J::as_bool) {
            Some(true) => Ok(resp),
            Some(false) => Err(resp
                .get("error")
                .and_then(J::as_str)
                .unwrap_or("ok:false")
                .to_string()),
            None => Err(format!("response missing ok: {resp}")),
        }
    }
}

impl Drop for LineProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One Rust drive's observable outcome, for the bench.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The protocol event stream (pending events + done value), plus the
    /// canonical bytes at every boundary.
    Events(Vec<J>, Vec<Vec<u8>>),
    Error(String),
}

fn scripted_result(results: &[J], i: usize) -> Option<J> {
    results.get(i).map(|r| {
        if let Some(n) = r.as_u64() {
            json!(["n", format!("{n:x}")])
        } else {
            r.clone()
        }
    })
}

/// Drive the Rust evaluator over a compiled cog bundle and its script.
fn drive_rust(
    entry: V,
    reify: V,
    kroot: V,
    budget: Option<u64>,
    arg: Option<&J>,
    results: &[J],
) -> Outcome {
    let mut comp = entry;
    if let Some(b) = budget {
        comp = app(comp, nat_u(b));
    }
    if let Some(a) = arg {
        match load_data(a) {
            Ok(v) => comp = app(comp, v),
            Err(e) => return Outcome::Error(format!("bad arg: {e}")),
        }
    }
    let mut events = Vec::new();
    let mut canon: Vec<Vec<u8>> = Vec::new();
    let mut cur = match force(app(app(comp, reify.clone()), kroot)) {
        Ok(v) => v,
        Err(e) => return Outcome::Error(format!("start: {e}")),
    };
    let mut i = 0usize;
    loop {
        let (tag, args) = match decode_ctor(&cur) {
            Ok(t) => t,
            Err(e) => return Outcome::Error(format!("decode_ctor: {e}")),
        };
        if tag == BigUint::ZERO {
            // Effect tag arg k
            if args.len() != 3 {
                return Outcome::Error(format!("Effect arity {} != 3", args.len()));
            }
            let eff_tag = match force(args[0].clone()) {
                Ok(v) => match &*v {
                    x0k_plan::value::Val::Nat(n) => match u64::try_from(n) {
                        Ok(t) => t,
                        Err(_) => return Outcome::Error("effect tag too large".into()),
                    },
                    _ => return Outcome::Error("effect tag not a nat".into()),
                },
                Err(e) => return Outcome::Error(format!("tag: {e}")),
            };
            // Canonical bytes first (the journal-hash preimage); the event's
            // dump JSON is parsed back from those exact bytes so the two
            // views can never drift.
            let arg_bytes = match canonical_data_bytes(&args[1]) {
                Ok(b) => b,
                Err(e) => return Outcome::Error(format!("arg dump: {e}")),
            };
            let arg_dump: J =
                serde_json::from_slice(&arg_bytes).expect("own canonical bytes parse");
            canon.push(arg_bytes);
            events.push(json!({"pending": {"tag": eff_tag, "arg": arg_dump}}));
            let Some(result) = scripted_result(results, i) else {
                return Outcome::Error("out of scripted results".into());
            };
            i += 1;
            let result_v = match load_data(&result) {
                Ok(v) => v,
                Err(e) => return Outcome::Error(format!("bad result: {e}")),
            };
            cur = match force(app(app(args[2].clone(), reify.clone()), result_v)) {
                Ok(v) => v,
                Err(e) => return Outcome::Error(format!("resume: {e}")),
            };
        } else if tag == BigUint::from(1u32) {
            // Value v
            if args.len() != 1 {
                return Outcome::Error(format!("Value arity {} != 1", args.len()));
            }
            match canonical_data_bytes(&args[0]) {
                Ok(b) => {
                    let d: J = serde_json::from_slice(&b).expect("own canonical bytes parse");
                    canon.push(b);
                    events.push(json!({"done": d}));
                    return Outcome::Events(events, canon);
                }
                Err(e) => return Outcome::Error(format!("done dump: {e}")),
            }
        } else {
            return Outcome::Error(format!("unexpected WHNF head tag {tag}"));
        }
    }
}

/// Outcome of comparing one PLAN value through both lanes.
enum ValueCase {
    /// Normal forms structurally equal.
    Match,
    /// Both lanes errored — agreement in kind, zero value coverage.
    BothErr(String, String),
    /// Genuine divergence; human-readable reason.
    Diverge(String),
    /// plan-vm refuses the value at decode by ruling, so there is nothing
    /// to compare: a pin whose interior is a redex (D-034).
    Ruled,
    /// plan-vm spent its step budget ([`CASE_STEP_BUDGET`]) before it
    /// reached a deep normal form, so there is no answer to compare: not a
    /// pass, since nothing agreed, and not a divergence while the oracle
    /// reached no value either. Carries the oracle's answer, and whether it
    /// was a value — that case is a failure, since the oracle finished
    /// where plan-vm did not.
    Budget { oracle: String, oracle_answered: bool },
    /// The oracle reached its heap limit ([`oracle_heap`]) before it
    /// answered: no oracle answer, so neither agreement nor divergence.
    /// Carries plan-vm's side, for the record.
    OracleHeap(String),
}

/// The prefix plan-vm's refusal carries when a run spent its step budget,
/// so the comparison can tell budget exhaustion from every other refusal.
const BUDGET_REFUSAL: &str = "step budget exhausted";

/// plan-vm's refusal as text, with budget exhaustion marked.
fn rust_refusal(e: EvalError) -> String {
    match e {
        EvalError::ResourceLimit { resource: "run step budget", limit } => {
            format!("{BUDGET_REFUSAL} (limit={limit})")
        }
        e => e.to_string(),
    }
}

fn is_budget_refusal(rs: &Result<V, String>) -> bool {
    rs.as_ref().is_err_and(|e| e.starts_with(BUDGET_REFUSAL))
}

/// The D-034 refusal a value meets at decode, if that is why it does not
/// load. Any other load failure is not a ruling, and is `None` here.
fn decode_refusal(value_node: &J) -> Option<String> {
    match load_full(value_node) {
        Err(e @ EvalError::RedexPin { .. }) => Some(e.to_string()),
        _ => None,
    }
}

/// Does this full-dump tree hold a pin whose interior is a redex, a spine
/// whose head has `n` arguments and `1 <= A(head) <= n`?
///
/// Restated over the JSON on purpose, not by calling the decoder: the fuzz
/// lanes hold the decoder's refusals to this, so a guard that refuses too
/// much or too little is a violation, not a quiet shift in what gets
/// compared. Head arities as the machine reads them: a law its own, a pin
/// of a law that law's, any other pin 1, a nat 0. Tree and DAG node forms;
/// a back-reference (`r`) is not followed, and the generator emits none.
fn json_holds_redex_pin(node: &J) -> bool {
    let Some(arr) = node.as_array() else { return false };
    let tag = arr.first().and_then(J::as_str).unwrap_or("");
    let kids: Vec<&J> = match tag {
        "a" => arr.iter().skip(1).collect(),
        "a!" | "p!" => arr.iter().skip(2).collect(),
        "p" => arr.iter().skip(1).collect(),
        "l" => arr.iter().skip(2).collect(),
        "l!" => arr.iter().skip(3).collect(),
        _ => vec![],
    };
    let interior = match tag {
        "p" => arr.get(1),
        "p!" => arr.get(2),
        _ => None,
    };
    interior.is_some_and(json_is_redex) || kids.into_iter().any(json_holds_redex_pin)
}

/// Is this full-dump node itself a redex, at its own spine's head?
fn json_is_redex(node: &J) -> bool {
    let mut args = 0u64;
    let mut cur = node;
    loop {
        let Some(arr) = cur.as_array() else { return false };
        match arr.first().and_then(J::as_str).unwrap_or("") {
            "a" => cur = &arr[1],
            "a!" => cur = &arr[2],
            _ => break,
        }
        args += 1;
    }
    let hex_arity = |field: Option<&J>| {
        BigUint::parse_bytes(field.and_then(J::as_str).unwrap_or("0").as_bytes(), 16)
            .unwrap_or_default()
    };
    let arr = cur.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let arity = match arr.first().and_then(J::as_str).unwrap_or("") {
        "l" => hex_arity(arr.get(1)),
        "l!" => hex_arity(arr.get(2)),
        "p" | "p!" => {
            let inner = if arr[0] == "p" { arr.get(1) } else { arr.get(2) };
            let inner = inner.and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]);
            match inner.first().and_then(J::as_str).unwrap_or("") {
                "l" => hex_arity(inner.get(1)),
                "l!" => hex_arity(inner.get(2)),
                _ => BigUint::from(1u32),
            }
        }
        _ => BigUint::ZERO,
    };
    arity > BigUint::ZERO && arity <= BigUint::from(args)
}

/// Does this full-dump tree hold an application spine headed by the pin
/// `<1>` with three or more arguments, the one shape with no seed (D-035)?
///
/// Restated over the JSON for the reason `json_holds_redex_pin` is: the
/// pure lane holds `save_seed`'s refusals to it, so a writer that refuses
/// too much or too little is a violation. This one counts the whole spine
/// from its root, where the writer tests a fixed depth. Tree and DAG node
/// forms; a back-reference (`r`) is not followed, and the generator emits
/// none.
fn json_holds_pin_one_spine(node: &J) -> bool {
    let Some(arr) = node.as_array() else { return false };
    let tag = arr.first().and_then(J::as_str).unwrap_or("");
    let kids: Vec<&J> = match tag {
        "a" | "p" => arr.iter().skip(1).collect(),
        "a!" | "p!" | "l" => arr.iter().skip(2).collect(),
        "l!" => arr.iter().skip(3).collect(),
        _ => vec![],
    };
    json_is_pin_one_spine(node) || kids.into_iter().any(json_holds_pin_one_spine)
}

/// Is this full-dump node a spine headed by the pin `<1>`, with at least
/// three arguments?
fn json_is_pin_one_spine(node: &J) -> bool {
    let mut args = 0u64;
    let mut cur = node;
    loop {
        let Some(arr) = cur.as_array() else { return false };
        match arr.first().and_then(J::as_str).unwrap_or("") {
            "a" => cur = &arr[1],
            "a!" => cur = &arr[2],
            _ => break,
        }
        args += 1;
    }
    let arr = cur.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let inner = match arr.first().and_then(J::as_str).unwrap_or("") {
        "p" => arr.get(1),
        "p!" => arr.get(2),
        _ => return false,
    };
    let inner = inner.and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let is_one = (inner.first().and_then(J::as_str) == Some("n"))
        .then(|| inner.get(1))
        .flatten()
        .and_then(J::as_str)
    .and_then(|hex| BigUint::parse_bytes(hex.as_bytes(), 16))
    .is_some_and(|n| n == BigUint::from(1u32));
    is_one && args >= 3
}

/// Force a full-dump value on both lanes and compare the normal forms
/// structurally.
///
/// Normal forms only. Seed bytes, pin ids and canonical bytes were asserted
/// against the legacy lane's own encoders, which operated on legacy values;
/// reaver has no such encoders, and running ours over its normal form would
/// compare an encoder with itself. Those observations are frozen in the
/// contract suite instead.
fn compare_value_case(oracle: &mut LineProc, value_node: &J) -> ValueCase {
    let py = oracle.call(&json!({"op":"eval_dump","value":value_node}));
    if decode_refusal(value_node).is_some() {
        return ValueCase::Ruled;
    }
    compare_response(oracle.label, &py, &rust_nf(value_node))
}

/// An oracle reply in one line, for a ruled row.
fn oracle_cell(py: &Result<J, String>) -> String {
    match py {
        Ok(resp) => format!("answers {}", resp["value"]),
        Err(e) => format!("refuses ({e})"),
    }
}

/// Force every redex a normal form still holds: a stuck application's
/// arguments, a pin's interior, a law's name and body.
///
/// Every comparison needs it, because every oracle answer is a read-back. A
/// reaver value is a Haskell heap, evaluated as far as it has been demanded,
/// and the only way to print one is to demand all of it; `spec/Plan.hs`
/// prints the same way. So an oracle's answer to `(0 (K 5 2))` is `(0 5)`
/// where ours keeps the redex the spec's `E` never reached. That is not a
/// difference in evaluation: v42-v44 ask all three engines what `E` left,
/// with an answer that is a nat and so cannot be forced by printing, and all
/// three leave the redex (D-032, restating D-003, D-007 and D-031(b)).
/// Compared as-is, every such value would be a divergence of printers, not
/// of engines. Forced here on the Rust side, and on the frozen record's
/// value before an oracle is held against it (`record_value`), both sides
/// meet at the same depth, and a remaining difference is a difference in
/// what the redexes reduce to.
///
/// Depth bound for [`deep_nf`]. A value whose normal form is infinite (a law
/// that rebuilds itself under a stuck head) has no deep normal form, and
/// reaver answers it by timing out; this is the Rust side's refusal.
const DEEP_NF_DEPTH: usize = 20_000;

fn deep_nf(
    v: V,
    memo: &mut std::collections::HashMap<*const Val, (V, V)>,
    depth: usize,
) -> Result<V, String> {
    if depth > DEEP_NF_DEPTH {
        return Err(format!("no deep normal form within depth {DEEP_NF_DEPTH}"));
    }
    let key = std::rc::Rc::as_ptr(&v);
    if let Some((_, done)) = memo.get(&key) {
        return Ok(done.clone());
    }
    let w = force(v.clone()).map_err(rust_refusal)?;
    let out = match &*w {
        Val::App(f, x) => {
            let f = deep_nf(f.clone(), memo, depth + 1)?;
            let x = deep_nf(x.clone(), memo, depth + 1)?;
            app(f, x)
        }
        Val::Pin { inner, .. } => pin(deep_nf(inner.clone(), memo, depth + 1)?),
        Val::Law { arity, name, body } => {
            let name = deep_nf(name.clone(), memo, depth + 1)?;
            let body = deep_nf(body.clone(), memo, depth + 1)?;
            law(arity.clone(), name, body)
        }
        _ => w.clone(),
    };
    // The input is kept alive beside its answer, so its address cannot be
    // reused by a later node while the memo holds it.
    memo.insert(key, (v, out.clone()));
    Ok(out)
}

/// The Rust lane's answer: the value forced, then every redex it still holds.
fn rust_nf(value_node: &J) -> Result<V, String> {
    load_full(value_node)
        .and_then(force)
        .map_err(rust_refusal)
        .and_then(|v| deep_nf(v, &mut std::collections::HashMap::new(), 0))
}

/// The comparison itself, over both answers already in hand, so the corpus
/// run can hold the same answers against the frozen record and the spec
/// interpreter too.
fn compare_response(label: &str, py: &Result<J, String>, rs: &Result<V, String>) -> ValueCase {
    if is_budget_refusal(rs) {
        return ValueCase::Budget {
            oracle: oracle_cell(py),
            oracle_answered: py.is_ok(),
        };
    }
    if is_heap_refusal(py) {
        return ValueCase::OracleHeap(match rs {
            Ok(v) => format!("plan-vm answers {}", brief(v, 60)),
            Err(e) => format!("plan-vm refuses ({e})"),
        });
    }
    match (py, rs) {
        (Ok(resp), Ok(rust_nf)) => {
            let py_nf = match load_full(&resp["value"]) {
                Ok(v) => v,
                Err(e) => return ValueCase::Diverge(format!("cannot load oracle NF: {e}")),
            };
            if val_eq(&py_nf, rust_nf) {
                ValueCase::Match
            } else {
                ValueCase::Diverge(format!(
                    "NORMAL FORMS DIFFER\n    {label}: {}\n    rust:   {rust_nf:?}",
                    resp["value"]
                ))
            }
        }
        (Err(pe), Err(re)) => ValueCase::BothErr(pe.clone(), re.clone()),
        // Both asymmetric arms print the SURVIVING side's normal form. Without
        // it a row says only that the lanes disagreed, and the value that one
        // lane produced where the other refused is the whole content of the
        // disagreement — it cost a detour to recover by hand once (D-014).
        (Ok(pv), Err(re)) => ValueCase::Diverge(format!(
            "rust errored, {label} succeeded: {re}\n    {label} NF: {pv}"
        )),
        (Err(pe), Ok(rv)) => ValueCase::Diverge(format!(
            "{label} errored, rust succeeded: {pe}\n    rust NF:   {rv:?}"
        )),
    }
}

/// A frozen record's value at the depth an oracle answers in: the record's
/// `nf`, which is `E`'s answer with its redexes left in place, forced the
/// way [`rust_nf`] forces the live value. `Err` when forcing refuses, as it
/// does on v25's divergent argument, and an oracle that refuses there agrees
/// in kind. `None` when the record holds no value.
fn record_value(expect: &J) -> Option<Result<V, String>> {
    if expect["nf"].is_null() {
        return None;
    }
    let frozen = load_full(&expect["nf"]).ok()?;
    Some(deep_nf(frozen, &mut std::collections::HashMap::new(), 0))
}

/// Hold an oracle's answer against a vector's frozen record (clause Z1's
/// `expect`): `Some(true)` when they agree — the same normal form, or both a
/// refusal — `Some(false)` when not, `None` when there is no record to hold.
/// Refusals agree in kind only; the two engines' error texts share nothing.
///
/// The record is forced before the comparison ([`record_value`]). Held as
/// written, v24, v25 and v27 disagreed with reaver on every run, and the
/// disagreement was reaver's printer forcing what the record keeps (D-032).
fn frozen_verdict(py: &Result<J, String>, record: Option<&J>) -> Option<bool> {
    // An oracle at its heap limit gave no answer to hold.
    if is_heap_refusal(py) {
        return None;
    }
    let expect = &record?["expect"];
    if let Some(frozen) = record_value(expect) {
        return Some(match (py, frozen) {
            (Ok(resp), Ok(frozen)) => {
                load_full(&resp["value"]).is_ok_and(|nf| val_eq(&nf, &frozen))
            }
            (Err(_), Err(_)) => true,
            _ => false,
        });
    }
    if !expect["error"].is_null() {
        return Some(py.is_err());
    }
    None
}

// ---------------------------------------------------------------------------
// The tie-breaker: the spec's own interpreter, run where the two disagree.
// ---------------------------------------------------------------------------

/// What `spec/Plan.hs` answered for one vector.
enum SpecSide {
    /// A deep normal form.
    Nf(V),
    /// Plan.hs reached no normal form: an unmatched pattern (the spec's
    /// divergence), a cyclic value, a limit, or the timeout.
    Refused(String),
    /// Plan.hs cannot evaluate this vector, or did not run; the reason says
    /// which. Never read as an answer.
    NotRun(String),
}

/// The spec interpreter, spawned the first time a vector needs it.
struct Tiebreak {
    bin: String,
    /// Run on every vector, not only on the disagreements (`--spec-oracle`).
    all: bool,
    proc: Option<LineProc>,
    /// Why it could not be spawned, once that is known.
    unavailable: Option<String>,
}

impl Tiebreak {
    fn new(bin: String, all: bool) -> Tiebreak {
        Tiebreak {
            bin,
            all,
            proc: None,
            unavailable: None,
        }
    }

    fn answer(&mut self, value_node: &J) -> SpecSide {
        if let Some(why) = &self.unavailable {
            return SpecSide::NotRun(why.clone());
        }
        if self.proc.is_none() {
            match LineProc::spawn(&self.bin, SPEC_BACKEND).and_then(|mut p| {
                p.call(&json!({"op":"substrate_info"}))
                    .map(|info| (p, info))
            }) {
                Ok((p, info)) => {
                    println!(
                        "tie-breaker: {SPEC_BACKEND} {}",
                        info["rev"].as_str().unwrap_or("<unknown>")
                    );
                    self.proc = Some(p);
                }
                Err(e) => {
                    eprintln!(
                        "differ: {e}: the spec interpreter is NOT RUN on any vector \
                         (nix build .#spec-oracle, then --spec <out>/bin/spec-oracle)"
                    );
                    self.unavailable = Some(format!("no spec-oracle binary ({e})"));
                    return self.answer(value_node);
                }
            }
        }
        let proc = self.proc.as_mut().expect("spawned above");
        match proc.call(&json!({"op":"eval_dump","value":value_node})) {
            Ok(resp) => match load_full(&resp["value"]) {
                Ok(v) => SpecSide::Nf(v),
                Err(e) => SpecSide::NotRun(format!("its answer did not load: {e}")),
            },
            Err(e) => {
                if let Some(why) = e.strip_prefix("not run: ") {
                    SpecSide::NotRun(why.to_string())
                } else if e.ends_with("heap overflow") {
                    SpecSide::NotRun(format!("it reached its heap limit ({})", oracle_heap()))
                } else if let Some(why) = e.strip_prefix("spec-Plan.hs: ") {
                    SpecSide::Refused(why.to_string())
                } else if let Some(why) = e.strip_prefix("load: ") {
                    SpecSide::NotRun(format!("its input did not load: {why}"))
                } else {
                    // A protocol failure is the harness's, not the spec's:
                    // drop the process so the next vector gets a fresh one.
                    self.proc = None;
                    SpecSide::NotRun(format!("the spec interpreter failed: {e}"))
                }
            }
        }
    }
}

/// An oracle's reply as a value, or its refusal.
fn oracle_nf(py: &Result<J, String>) -> Result<V, String> {
    match py {
        Ok(resp) => load_full(&resp["value"]).map_err(|e| format!("cannot load its NF: {e}")),
        Err(e) => Err(e.clone()),
    }
}

/// A frozen record's `expect` as a value forced to the oracles' depth
/// ([`record_value`]), or as a refusal; `None` without one.
fn record_nf(record: Option<&J>) -> Option<Result<V, String>> {
    let expect = &record?["expect"];
    if let Some(value) = record_value(expect) {
        return Some(value);
    }
    (!expect["error"].is_null()).then(|| Err("refusal".to_string()))
}

/// Does the spec interpreter's run agree with this side? A normal form must be
/// the same value; a refusal agrees with a refusal, in kind only. `None` when
/// the spec was not run.
fn spec_agrees(spec: &SpecSide, side: &Result<V, String>) -> Option<bool> {
    match spec {
        SpecSide::Nf(s) => Some(side.as_ref().is_ok_and(|v| val_eq(v, s))),
        SpecSide::Refused(_) => Some(side.is_err()),
        SpecSide::NotRun(_) => None,
    }
}

/// Which of plan-vm and reaver the spec interpreter's run agrees with.
fn spec_verdict(
    spec: &SpecSide,
    rust: &Result<V, String>,
    reaver: &Result<V, String>,
) -> &'static str {
    match (spec_agrees(spec, rust), spec_agrees(spec, reaver)) {
        (Some(true), Some(true)) => "both",
        (Some(true), Some(false)) => "plan-vm",
        (Some(false), Some(true)) => "reaver",
        (Some(false), Some(false)) => "neither",
        _ => "not run",
    }
}

/// A short PLAN rendering for a table cell: `(f x y)`, `<i>`, `{a m b}`, nats
/// in decimal, cut at `cap` characters. It walks the value as a tree and
/// stops at the cap, so a shared DAG costs no more than the cell.
fn brief(v: &V, cap: usize) -> String {
    fn go(v: &V, out: &mut String, cap: usize) {
        if out.len() > cap {
            return;
        }
        match &**v {
            Val::Nat(n) => out.push_str(&n.to_string()),
            Val::Pin { inner, .. } => {
                out.push('<');
                go(inner, out, cap);
                out.push('>');
            }
            Val::Law { arity, name, body } => {
                out.push_str(&format!("{{{arity} "));
                go(name, out, cap);
                out.push(' ');
                go(body, out, cap);
                out.push('}');
            }
            Val::App(..) => {
                let mut spine = vec![];
                let mut head = v;
                while let Val::App(f, x) = &**head {
                    spine.push(x);
                    head = f;
                }
                out.push('(');
                go(head, out, cap);
                for x in spine.iter().rev() {
                    out.push(' ');
                    go(x, out, cap);
                }
                out.push(')');
            }
            Val::Hol => out.push_str("<>"),
        }
    }
    let mut out = String::new();
    go(v, &mut out, cap);
    if out.chars().count() > cap {
        out = out.chars().take(cap.saturating_sub(1)).collect::<String>() + "…";
    }
    out
}

fn side_cell(side: &Result<V, String>) -> String {
    match side {
        Ok(v) => brief(v, 30),
        Err(_) => "refuses".into(),
    }
}

fn spec_cell(spec: &SpecSide) -> String {
    match spec {
        SpecSide::Nf(v) => brief(v, 30),
        SpecSide::Refused(_) => "refuses".into(),
        SpecSide::NotRun(_) => "not run".into(),
    }
}

/// One line of the three-way report, for the fuzz lane's per-case output.
fn three_way_line(rust: &Result<V, String>, reaver: &Result<V, String>, spec: &SpecSide) -> String {
    let mut line = format!(
        "plan-vm {} | reaver {} | {SPEC_BACKEND} {} → agrees with {}",
        side_cell(rust),
        side_cell(reaver),
        spec_cell(spec),
        spec_verdict(spec, rust, reaver)
    );
    match spec {
        SpecSide::NotRun(why) => line.push_str(&format!(" (not run: {why})")),
        SpecSide::Refused(why) => line.push_str(&format!(" ({SPEC_BACKEND} refuses: {why})")),
        SpecSide::Nf(_) => {}
    }
    line
}

/// A corpus vector's three-way row.
struct ThreeWayRow {
    name: String,
    /// Why the tie-breaker ran: "live", "record", both, or "forced".
    trigger: String,
    rust: Result<V, String>,
    reaver: Result<V, String>,
    record: Option<Result<V, String>>,
    spec: SpecSide,
}

fn print_three_way(rows: &[ThreeWayRow], all: bool) {
    println!();
    println!(
        "three-way: plan-vm / reaver / {SPEC_BACKEND}, {}",
        if all {
            "on every value vector (--spec-oracle)"
        } else {
            "on the vectors where reaver and plan-vm disagree, live or against the record"
        }
    );
    if rows.is_empty() {
        println!("  (none)");
        return;
    }
    println!(
        "  {:<34} {:<8} {:<31} {:<31} {:<31} spec agrees with",
        "vector", "why", "plan-vm (live)", "reaver", SPEC_BACKEND
    );
    for r in rows {
        let mut verdict = spec_verdict(&r.spec, &r.rust, &r.reaver).to_string();
        if let Some(rec) = &r.record {
            match spec_agrees(&r.spec, rec) {
                Some(true) => verdict.push_str("; the record too"),
                Some(false) => verdict.push_str("; not the record"),
                None => {}
            }
        }
        println!(
            "  {:<34} {:<8} {:<31} {:<31} {:<31} {}",
            r.name,
            r.trigger,
            side_cell(&r.rust),
            side_cell(&r.reaver),
            spec_cell(&r.spec),
            verdict
        );
    }
    for r in rows {
        if let Some(Ok(rec)) = &r.record {
            if !r.rust.as_ref().is_ok_and(|v| val_eq(v, rec)) {
                println!(
                    "  {}: plan-vm's frozen record, forced, is {}",
                    r.name,
                    brief(rec, 60)
                );
            }
        }
    }
    for r in rows {
        match &r.spec {
            SpecSide::NotRun(why) => println!("  {}: {SPEC_BACKEND} not run: {why}", r.name),
            SpecSide::Refused(why) => println!("  {}: {SPEC_BACKEND} refuses: {why}", r.name),
            SpecSide::Nf(_) => {}
        }
    }
    let mut tally: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for r in rows {
        *tally
            .entry(spec_verdict(&r.spec, &r.rust, &r.reaver))
            .or_insert(0) += 1;
    }
    let tally: Vec<String> = tally.iter().map(|(k, n)| format!("{k} {n}")).collect();
    println!("  {SPEC_BACKEND} agrees with: {}", tally.join(", "));
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeedLayout {
    bytes: usize,
    cells: u64,
    pin_rows: u64,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct SharingDelta {
    grain: String,
    fingerprint: String,
    before_objects: u64,
    before_refs: u64,
    after_objects: u64,
    after_refs: u64,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct RoundtripObservation {
    stable: bool,
    first: SeedLayout,
    second: SeedLayout,
    sharing: Vec<SharingDelta>,
}

#[cfg(test)]
fn seed_u64(data: &[u8], offset: usize) -> Result<u64, String> {
    let bytes: [u8; 8] = data
        .get(offset..offset + 8)
        .ok_or_else(|| format!("seed header truncated at byte {offset}"))?
        .try_into()
        .map_err(|_| format!("seed header field at byte {offset} changed width"))?;
    Ok(u64::from_le_bytes(bytes))
}

#[cfg(test)]
struct ProbeBits<'a> {
    data: &'a [u8],
    bit: usize,
}

#[cfg(test)]
impl ProbeBits<'_> {
    fn read(&mut self) -> Result<u64, String> {
        let byte = *self
            .data
            .get(self.bit / 8)
            .ok_or_else(|| format!("seed fragment stream ended at bit {}", self.bit))?;
        let value = u64::from((byte >> (self.bit % 8)) & 1);
        self.bit += 1;
        Ok(value)
    }

    fn read_bits(&mut self, width: u32) -> Result<u64, String> {
        let mut value = 0u64;
        for shift in 0..width {
            value |= self.read()? << shift;
        }
        Ok(value)
    }

    fn read_size(&mut self) -> Result<u64, String> {
        let mut width = 0u32;
        while self.read()? == 0 {
            width += 1;
            if width > 63 {
                return Err("seed fragment size exceeds u64".into());
            }
        }
        match width {
            0 => Ok(0),
            1 => Ok(1),
            _ => Ok((1 << (width - 1)) | self.read_bits(width - 1)?),
        }
    }
}

#[cfg(test)]
fn seed_layout(data: &[u8]) -> Result<SeedLayout, String> {
    if data.len() < 40 {
        return Err(format!("seed is only {} bytes", data.len()));
    }
    let holes = seed_u64(data, 0)?;
    let bigs = seed_u64(data, 8)?;
    let words = seed_u64(data, 16)?;
    let bytes = seed_u64(data, 24)?;
    let cells = seed_u64(data, 32)?;
    let bigs_usize = usize::try_from(bigs).map_err(|_| "bignat count exceeds usize")?;
    let mut offset = 40usize;
    let mut big_words = 0usize;
    for _ in 0..bigs_usize {
        let count = usize::try_from(seed_u64(data, offset)?)
            .map_err(|_| "bignat word count exceeds usize")?;
        big_words = big_words
            .checked_add(count)
            .ok_or("bignat word count overflow")?;
        offset = offset.checked_add(8).ok_or("seed offset overflow")?;
    }
    offset = offset
        .checked_add(big_words.checked_mul(8).ok_or("bignat bytes overflow")?)
        .and_then(|n| n.checked_add(usize::try_from(words).ok()?.checked_mul(8)?))
        .and_then(|n| n.checked_add(usize::try_from(bytes).ok()?))
        .ok_or("seed atom-table offset overflow")?;
    let mut reader = ProbeBits {
        data: data
            .get(offset..)
            .ok_or_else(|| format!("seed atom table ends past byte {offset}"))?,
        bit: 0,
    };
    let mut scope = holes
        .checked_add(bigs)
        .and_then(|n| n.checked_add(words))
        .and_then(|n| n.checked_add(bytes))
        .ok_or("seed scope size overflow")?;
    let mut pin_rows = 0u64;
    for _ in 0..cells {
        let size = reader.read_size()?;
        let ref_width = if scope > 1 {
            (64 - (scope - 1).leading_zeros()).max(1)
        } else {
            0
        };
        let head = reader.read_bits(ref_width)?;
        if holes > 0 && head == 0 {
            pin_rows += 1;
        }
        for _ in 0..size {
            if reader.read()? != 1 {
                return Err("saved seed contains a non-leaf fragment argument".into());
            }
            let _ = reader.read_bits(ref_width)?;
        }
        scope = scope.checked_add(1).ok_or("seed scope size overflow")?;
    }
    Ok(SeedLayout {
        bytes: data.len(),
        cells,
        pin_rows,
    })
}

#[cfg(test)]
#[derive(Clone)]
enum ProfileNode {
    Nat(String),
    Pin(usize),
    Law {
        arity: String,
        name: usize,
        body: usize,
    },
    App(usize, usize),
}

#[cfg(test)]
fn profile_children(node: &ProfileNode) -> Vec<usize> {
    match node {
        ProfileNode::Nat(_) => vec![],
        ProfileNode::Pin(child) => vec![*child],
        ProfileNode::Law { name, body, .. } | ProfileNode::App(name, body) => {
            vec![*name, *body]
        }
    }
}

#[cfg(test)]
fn value_id(value: &V) -> usize {
    std::rc::Rc::as_ptr(value) as usize
}

#[cfg(test)]
fn sharing_profile(value: &V) -> BTreeMap<(String, String), (u64, u64)> {
    let root = value_id(value);
    let mut nodes = HashMap::new();
    let mut incoming = HashMap::from([(root, 1u64)]);
    let mut work = vec![value.clone()];
    while let Some(current) = work.pop() {
        let id = value_id(&current);
        if nodes.contains_key(&id) {
            continue;
        }
        let node = match &*current {
            Val::Nat(n) => ProfileNode::Nat(n.to_str_radix(16)),
            Val::Pin { inner, .. } => {
                work.push(inner.clone());
                ProfileNode::Pin(value_id(inner))
            }
            Val::Law { arity, name, body } => {
                work.push(name.clone());
                work.push(body.clone());
                ProfileNode::Law {
                    arity: arity.to_str_radix(16),
                    name: value_id(name),
                    body: value_id(body),
                }
            }
            Val::App(fun, arg) => {
                work.push(fun.clone());
                work.push(arg.clone());
                ProfileNode::App(value_id(fun), value_id(arg))
            }
            // Same contract as the seed dump: a hole is machinery, never
            // data, so profiling one means it escaped its law environment.
            Val::Hol => panic!("a hole escaped into a profiled value"),
        };
        for child in profile_children(&node) {
            *incoming.entry(child).or_insert(0) += 1;
        }
        nodes.insert(id, node);
    }

    let mut fingerprints: HashMap<usize, [u8; 32]> = HashMap::new();
    let mut work = vec![(root, false)];
    while let Some((id, ready)) = work.pop() {
        if fingerprints.contains_key(&id) {
            continue;
        }
        let node = nodes.get(&id).expect("profile node disappeared");
        if !ready {
            work.push((id, true));
            for child in profile_children(node).into_iter().rev() {
                if !fingerprints.contains_key(&child) {
                    work.push((child, false));
                }
            }
            continue;
        }
        let mut hash = Sha256::new();
        match node {
            ProfileNode::Nat(hex) => {
                hash.update(b"n\0");
                hash.update(hex.as_bytes());
            }
            ProfileNode::Pin(child) => {
                hash.update(b"p\0");
                hash.update(fingerprints[child]);
            }
            ProfileNode::Law { arity, name, body } => {
                hash.update(b"l\0");
                hash.update(arity.as_bytes());
                hash.update(b"\0");
                hash.update(fingerprints[name]);
                hash.update(fingerprints[body]);
            }
            ProfileNode::App(fun, arg) => {
                hash.update(b"a\0");
                hash.update(fingerprints[fun]);
                hash.update(fingerprints[arg]);
            }
        }
        fingerprints.insert(id, hash.finalize().into());
    }

    let mut profile = BTreeMap::new();
    for (id, node) in nodes {
        let grain = match node {
            ProfileNode::Pin(_) => "pin",
            ProfileNode::Law { .. } => "law",
            _ => continue,
        };
        let fingerprint = fingerprints[&id]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let counts = profile
            .entry((grain.to_string(), fingerprint))
            .or_insert((0u64, 0u64));
        counts.0 += 1;
        counts.1 += incoming.get(&id).copied().unwrap_or_default();
    }
    profile
}

#[cfg(test)]
fn sharing_delta(before: &V, after: &V) -> Vec<SharingDelta> {
    let before = sharing_profile(before);
    let after = sharing_profile(after);
    let keys: std::collections::BTreeSet<_> = before.keys().chain(after.keys()).cloned().collect();
    keys.into_iter()
        .filter_map(|(grain, fingerprint)| {
            let before_count = before
                .get(&(grain.clone(), fingerprint.clone()))
                .copied()
                .unwrap_or_default();
            let after_count = after
                .get(&(grain.clone(), fingerprint.clone()))
                .copied()
                .unwrap_or_default();
            (before_count != after_count).then(|| SharingDelta {
                grain,
                fingerprint: fingerprint[..12].to_string(),
                before_objects: before_count.0,
                before_refs: before_count.1,
                after_objects: after_count.0,
                after_refs: after_count.1,
            })
        })
        .collect()
}

#[cfg(test)]
fn roundtrip_probe(value: &V) -> Result<RoundtripObservation, String> {
    let first = save_seed(value).map_err(|e| format!("rust save_seed: {e}"))?;
    let loaded = load_seed(&first).map_err(|e| format!("rust load_seed: {e}"))?;
    let second = save_seed(&loaded).map_err(|e| format!("rust re-save: {e}"))?;
    Ok(RoundtripObservation {
        stable: first == second,
        first: seed_layout(&first)?,
        second: seed_layout(&second)?,
        sharing: sharing_delta(value, &loaded),
    })
}

/// Destructure the oracle's transport bundle A(A(entry, reify), kroot).
fn split_bundle(bundle: V) -> Result<(V, V, V), String> {
    use x0k_plan::value::Val;
    let (outer_f, kroot) = match &*bundle {
        Val::App(f, x) => (f.clone(), x.clone()),
        _ => return Err("bundle not an App".into()),
    };
    match &*outer_f {
        Val::App(entry, reify) => Ok((entry.clone(), reify.clone(), kroot)),
        _ => Err("bundle inner not an App".into()),
    }
}

// ---------------------------------------------------------------------------
// Fuzz mode: seeded random PLAN values + small random law programs, both
// lanes, canonical-bytes-deep. `--fuzz <seed>` (reproducible; the seed is
// mandatory and printed — no wall-clock defaults).
// ---------------------------------------------------------------------------

/// splitmix64: tiny, seedable, reproducible; no external deps.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

fn jn(n: u64) -> J {
    json!(["n", format!("{n:x}")])
}
fn jname(s: &str) -> J {
    json!(["n", nat_to_hex(&str_nat(s))])
}
fn ja(f: J, x: J) -> J {
    json!(["a", f, x])
}
fn jspine(head: J, args: Vec<J>) -> J {
    args.into_iter().fold(head, ja)
}
fn jop(op: u64) -> J {
    json!(["p", jn(op)])
}

/// BPLAN prims safe to feed arbitrary subterms.
const PRIMS: &[(&str, usize)] = &[
    ("Inc", 1),
    ("Dec", 1),
    ("Force", 1),
    ("Add", 2),
    ("Sub", 2),
    ("Mul", 2),
    ("Div", 2),
    ("Mod", 2),
    ("Eq", 2),
    ("Cmp", 2),
    ("Type", 1),
    ("IsPin", 1),
    ("IsLaw", 1),
    ("IsApp", 1),
    ("IsNat", 1),
    ("Hd", 1),
    ("Sz", 1),
    ("Unpin", 1),
    ("Seq", 2),
    ("Trace", 2),
    ("Throw", 1),
    ("Try", 2),
    ("Pin", 1),
    ("Law", 3),
    ("Elim", 6),
];

/// Shift prims only ever get small literal shift counts: a huge shift is a
/// documented non-goal (clean error here, unbounded allocation there).
const SHIFT_PRIMS: &[&str] = &["Lsh", "Rsh", "Bex"];

fn gen_nat(rng: &mut Rng) -> J {
    match rng.below(10) {
        0..=5 => jn(rng.below(11)),
        6..=7 => jn(rng.below(300)),
        8 => jn(rng.next() % 100_000),
        _ => jn(rng.next()),
    }
}

/// Which calling convention the generator emits for Pin / Law / Elim.
///
/// The corpus and this generator were written against LEGACY, where `<0>`,
/// `<1>` and `<2>` are the constructors applied directly. `SPEC.txt` defines
/// only `S0`, with 0/1/2 as INNER opcodes under the single dispatcher `<0>`
/// (adjudication D-001). A generator stuck on one convention cannot explore
/// the other, so a reaver fuzz run in `Legacy` mode rediscovers
/// D-001 forever and finds nothing else — its divergence *rate* is an
/// artifact of the generator, not a measurement of the evaluator.
#[derive(Clone, Copy, PartialEq)]
enum OpForm {
    /// `(<0> i)`, `(<1> a m b)`, `(<2> p l a z m o)` — what legacy accepts.
    Legacy,
    /// `(<0> (0 i))`, `(<0> (1 a m b))`, `(<0> (2 p l a z m o))` — what the
    /// spec defines and what reaver accepts.
    Spec,
}

impl OpForm {
    /// Wrap an inner-opcode spine the way the selected convention expects.
    fn ctor(self, inner: u64, args: Vec<J>) -> J {
        match self {
            OpForm::Legacy => jspine(jop(inner), args),
            OpForm::Spec => ja(jop(0), jspine(jn(inner), args)),
        }
    }
}

fn gen_value(rng: &mut Rng, depth: u32, form: OpForm) -> J {
    if depth == 0 {
        return match rng.below(10) {
            0..=6 => gen_nat(rng),
            // Bare opcode pins as leaf VALUES. Under the spec `<1>` and
            // `<2>` name nothing, so emitting them in Spec mode would only
            // manufacture D-001 hits.
            7 => match form {
                OpForm::Legacy => jop([0u64, 1, 2, 66, 82][rng.below(5) as usize]),
                OpForm::Spec => jop([0u64, 66, 82][rng.below(3) as usize]),
            },
            _ => json!(["p", gen_nat(rng)]),
        };
    }
    match rng.below(20) {
        0..=3 => gen_nat(rng),
        4..=8 => {
            // BPLAN named-prim call through op 66: (P66 ("Name" a1 … aN)).
            // The name nat is sometimes quoted (A(N0, nat)) to exercise
            // nat_str_extract's quoted path; arity is sometimes wrong on
            // purpose (arity-error parity).
            let (name, arity) = PRIMS[rng.below(PRIMS.len() as u64) as usize];
            let head = if rng.chance(20) {
                ja(jn(0), jname(name))
            } else {
                jname(name)
            };
            let n_args = if rng.chance(85) {
                arity
            } else {
                rng.below(arity as u64 + 2) as usize
            };
            let args = (0..n_args)
                .map(|_| gen_value(rng, depth - 1, form))
                .collect();
            ja(jop(66), jspine(head, args))
        }
        9 => {
            let name = SHIFT_PRIMS[rng.below(3) as usize];
            let sh = jn(rng.below(300));
            let args = if name == "Bex" {
                vec![sh]
            } else {
                vec![gen_value(rng, depth - 1, form), sh]
            };
            ja(jop(66), jspine(jname(name), args))
        }
        10 => form.ctor(0, vec![gen_value(rng, depth - 1, form)]), // Pin
        11 => {
            // canonical opcode 1 (Law): (P1 name arity body), arity verbatim.
            let arity = rng.below(4);
            form.ctor(
                1,
                vec![
                    gen_nat(rng),
                    jn(arity),
                    gen_body(rng, arity as u32, depth - 1, form),
                ],
            )
        }
        12 => {
            // canonical opcode 2 (Elim): six args.
            let args = (0..6).map(|_| gen_value(rng, depth - 1, form)).collect();
            form.ctor(2, args)
        }
        13..=16 => {
            // Random law program, usually saturated (sometimes under/over).
            let arity = 1 + rng.below(3);
            let body = gen_body(rng, arity as u32, depth - 1, form);
            let lawv = json!(["l", format!("{arity:x}"), gen_nat(rng), body]);
            let n_app = if rng.chance(75) {
                arity
            } else {
                rng.below(arity + 2)
            };
            let args = (0..n_app)
                .map(|_| gen_value(rng, depth - 1, form))
                .collect();
            jspine(lawv, args)
        }
        17 => json!(["p", gen_value(rng, depth - 1, form)]),
        _ => ja(
            gen_value(rng, depth - 1, form),
            gen_value(rng, depth - 1, form),
        ),
    }
}

/// Law-body grammar: de Bruijn refs (incl. self and out-of-range literals),
/// (0 f x) apply, (0 x) quote, (1 v k) let.
fn gen_body(rng: &mut Rng, arity: u32, depth: u32, form: OpForm) -> J {
    if depth == 0 {
        return jn(rng.below(arity as u64 + 3));
    }
    match rng.below(10) {
        0..=2 => jn(rng.below(arity as u64 + 3)),
        3 => ja(jn(0), gen_value(rng, depth - 1, form)), // quote
        4..=6 => ja(
            ja(jn(0), gen_body(rng, arity, depth - 1, form)),
            gen_body(rng, arity, depth - 1, form),
        ), // apply
        7 => ja(
            ja(jn(1), gen_body(rng, arity, depth - 1, form)),
            gen_body(rng, arity + 1, depth - 1, form),
        ), // let
        8 => gen_nat(rng),
        _ => ja(
            jn(0),
            ja(
                jop(66),
                jspine(jname("Add"), vec![jn(rng.below(5)), jn(rng.below(5))]),
            ),
        ), // quoted prim call
    }
}

/// Direct subvalues of a full-dump tree node (shrink candidates).
fn subvalues(node: &J) -> Vec<J> {
    let arr = match node.as_array() {
        Some(a) => a,
        None => return vec![],
    };
    match arr[0].as_str().unwrap_or("") {
        "a" => vec![arr[1].clone(), arr[2].clone()],
        "p" => vec![arr[1].clone()],
        "l" => vec![arr[2].clone(), arr[3].clone()],
        _ => vec![],
    }
}

fn with_child(node: &J, idx: usize, child: J) -> J {
    let mut arr = node.as_array().unwrap().clone();
    let slot = match arr[0].as_str().unwrap_or("") {
        "a" => idx + 1,
        "p" => 1,
        "l" => idx + 2,
        _ => return node.clone(),
    };
    arr[slot] = child;
    J::Array(arr)
}

/// One fuzz case: the normal-form comparison.
fn fuzz_check(oracle: &mut LineProc, node: &J) -> ValueCase {
    compare_value_case(oracle, node)
}

/// Greedy structural minimization: replace the node with 0, hoist a child,
/// zero a child, or hoist a grandchild — keep any candidate that still
/// diverges, to fixpoint. (The divergence *class* may shift while shrinking;
/// the driver reports the minimized case's own reason.)
fn shrink(oracle: &mut LineProc, mut node: J) -> J {
    'outer: loop {
        let mut cands = vec![jn(0)];
        let subs = subvalues(&node);
        cands.extend(subs.iter().cloned());
        for (i, s) in subs.iter().enumerate() {
            cands.push(with_child(&node, i, jn(0)));
            for g in subvalues(s) {
                cands.push(with_child(&node, i, g));
            }
        }
        for cand in cands {
            if cand == node {
                continue;
            }
            if matches!(fuzz_check(oracle, &cand), ValueCase::Diverge(_)) {
                node = cand;
                continue 'outer;
            }
        }
        return node;
    }
}

#[derive(Default)]
struct PureStats {
    roots: usize,
    subterms: usize,
    forced_ok: usize,
    forced_err: usize,
    data_nfs: usize,
    data_seed_rts: usize,
    own_seed_loads: usize,
    malformed_refused: usize,
    /// Subterms holding a pinned redex, each refused at decode (D-034).
    redex_pins_refused: usize,
    /// Subterms holding a `<1>` spine of three or more arguments, each
    /// refused at save (D-035).
    pin_one_spines_refused: usize,
}

impl PureStats {
    fn add(&mut self, other: PureStats) {
        self.roots += other.roots;
        self.subterms += other.subterms;
        self.forced_ok += other.forced_ok;
        self.forced_err += other.forced_err;
        self.data_nfs += other.data_nfs;
        self.data_seed_rts += other.data_seed_rts;
        self.own_seed_loads += other.own_seed_loads;
        self.malformed_refused += other.malformed_refused;
        self.redex_pins_refused += other.redex_pins_refused;
        self.pin_one_spines_refused += other.pin_one_spines_refused;
    }
}

fn collect_full_dump_nodes(node: &J, out: &mut Vec<J>) {
    out.push(node.clone());
    for child in subvalues(node) {
        collect_full_dump_nodes(&child, out);
    }
}

fn assert_arity_law(v: &V) -> Result<(), String> {
    let mut stack = vec![v.clone()];
    let mut visited = 0usize;
    while let Some(cur) = stack.pop() {
        visited = visited
            .checked_add(1)
            .ok_or_else(|| "arity invariant traversal overflow".to_string())?;
        if visited > 200_000 {
            return Err("arity invariant traversal exceeded 200000 nodes".into());
        }
        match &*cur {
            Val::App(f, x) => {
                let base = arity(f);
                let want = if base == BigUint::ZERO {
                    BigUint::ZERO
                } else {
                    base - 1u32
                };
                let got = arity(&cur);
                if got != want {
                    return Err(format!("arity(App(f,x)) = {got}, expected {want}"));
                }
                stack.push(f.clone());
                stack.push(x.clone());
            }
            Val::Pin { inner, .. } => stack.push(inner.clone()),
            // A hole reaching a value the differ is checking would mean one
            // escaped the law environment it belongs to — a bug worth naming
            // loudly rather than skipping past.
            Val::Hol => return Err("a hole escaped into a checked value".into()),
            Val::Law { name, body, .. } => {
                stack.push(name.clone());
                stack.push(body.clone());
            }
            Val::Nat(_) => {}
        }
    }
    Ok(())
}

/// `v` with every redex inside it reduced, built by forcing node by node and
/// rebuilding — no JSON involved, so the data codec's round trip has
/// something independent to answer to. `None` when the reduced form holds a
/// law or pin, or forcing a node errs; the dump refuses those too.
///
/// Memoised by node identity, as the sharing rule asks
/// (`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware"): a
/// node reached twice is reduced once and its reduction shared. `val_eq`
/// compares structure, so the sharing in the answer is not observable to the
/// law that reads it. Each memo entry keeps its key alive, so an address is
/// never reused while the memo can answer for it.
fn reduced_data(v: &V) -> Option<V> {
    enum S {
        Enter(V),
        Combine(V),
    }
    let mut reduced: std::collections::HashMap<*const Val, (V, V)> = std::collections::HashMap::new();
    let mut stack = vec![S::Enter(v.clone())];
    let mut out: Vec<V> = Vec::new();
    while let Some(s) = stack.pop() {
        match s {
            S::Enter(node) => {
                if let Some((_, done)) = reduced.get(&std::rc::Rc::as_ptr(&node)) {
                    out.push(done.clone());
                    continue;
                }
                let forced = force(node.clone()).ok()?;
                match &*forced {
                    Val::Nat(_) => {
                        reduced.insert(std::rc::Rc::as_ptr(&node), (node, forced.clone()));
                        out.push(forced);
                    }
                    Val::App(f, x) => {
                        stack.push(S::Combine(node));
                        stack.push(S::Enter(x.clone()));
                        stack.push(S::Enter(f.clone()));
                    }
                    _ => return None,
                }
            }
            S::Combine(node) => {
                let x = out.pop()?;
                let f = out.pop()?;
                let done = app(f, x);
                reduced.insert(std::rc::Rc::as_ptr(&node), (node, done.clone()));
                out.push(done);
            }
        }
    }
    out.pop()
}

/// Clause D1 (the contract chapter, "Codec laws"). The data codec names the reduced
/// form, and `force` stops at weak head normal form (D-007), so `v` may still
/// hold redexes under a nat head: the load must equal `v`'s reduced form,
/// which is `v` itself exactly when nothing was left to reduce. And a dump is
/// a byte fixpoint: re-dumping the load gives the same JSON. Returns the
/// loaded data value, or `None` when the dump refuses `v` (clause D3).
fn assert_data_codec_round_trip(v: &V, context: &str) -> Result<Option<V>, String> {
    let Ok(dump) = dump_data(v) else {
        return Ok(None);
    };
    let loaded = load_data(&dump).map_err(|e| format!("{context}: load own dump: {e}"))?;
    let reduced = reduced_data(v)
        .ok_or_else(|| format!("{context}: dump_data accepted a value with no reduced data form"))?;
    if !val_eq(&loaded, &reduced) {
        return Err(format!(
            "{context}: load_data(dump_data(v)) is not v's reduced form"
        ));
    }
    let redump = dump_data(&loaded).map_err(|e| format!("{context}: dump own load: {e}"))?;
    if redump != dump {
        return Err(format!("{context}: dump_data(load_data(d)) changed the dump"));
    }
    let bytes = canonical_data_bytes(v).map_err(|e| format!("{context}: canonical bytes: {e}"))?;
    let compact = serde_json::to_vec(&dump).map_err(|e| format!("{context}: JSON encode: {e}"))?;
    if bytes != compact {
        return Err(format!(
            "{context}: canonical bytes differ from compact dump JSON"
        ));
    }
    let reparsed: J = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{context}: parse canonical bytes: {e}"))?;
    let reloaded =
        load_data(&reparsed).map_err(|e| format!("{context}: load reparsed dump: {e}"))?;
    if !val_eq(&reloaded, &loaded) {
        return Err(format!("{context}: reparsed canonical bytes changed value"));
    }
    let b3 = journal_hash_bytes(&bytes, "blake3")
        .map_err(|e| format!("{context}: blake3 journal hash: {e}"))?;
    let sh = journal_hash_bytes(&bytes, "sha256")
        .map_err(|e| format!("{context}: sha256 journal hash: {e}"))?;
    if b3.len() != 64 || sh.len() != 64 {
        return Err(format!(
            "{context}: journal hash length is not 64 hex chars"
        ));
    }
    Ok(Some(loaded))
}

/// What the own-seed law found on one subterm.
enum SeedTotality {
    /// The value saved, and its seed obeyed D-027.
    Held,
    /// The value holds a `<1>` spine of three or more arguments, and saving
    /// and naming it were both refused (D-035).
    RefusedAtSave,
}

/// The own-seed law. `pin_one_spine` is `json_holds_pin_one_spine` on the
/// subterm's dump: where it holds, `save_seed` and `compute_pin_id` must
/// refuse with `PinOneSpine`, and nowhere else.
fn assert_seed_totality(
    v: &V,
    pin_one_spine: bool,
    context: &str,
) -> Result<SeedTotality, String> {
    let bytes = match (save_seed(v), pin_one_spine) {
        (Err(EvalError::PinOneSpine), true) => {
            return match compute_pin_id(v) {
                Err(EvalError::PinOneSpine) => Ok(SeedTotality::RefusedAtSave),
                Ok(id) => Err(format!("{context}: a <1> spine was refused at save but named {id} (D-035)")),
                Err(e) => Err(format!("{context}: pin id of a <1> spine: {e}")),
            };
        }
        (Ok(_), true) => return Err(format!("{context}: a <1> spine of three or more arguments saved (D-035)")),
        (Err(e @ EvalError::PinOneSpine), false) => {
            return Err(format!("{context}: refused as a <1> spine, and holds none: {e}"))
        }
        (Err(e), _) => return Err(format!("{context}: save_seed: {e}")),
        (Ok(bytes), false) => bytes,
    };
    // D-027: a seed loads exactly when its value evaluates; a refused
    // evaluation is a refused load, never a fallback value.
    match (load_seed(&bytes), force(v.clone())) {
        (Ok(loaded), Ok(_)) => {
            save_seed(&loaded).map_err(|e| format!("{context}: save loaded seed: {e}"))?;
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(e)) => {
            return Err(format!(
                "{context}: own seed loaded, but its value is refused: {e}"
            ))
        }
        (Err(e), Ok(_)) => return Err(format!("{context}: load own seed: {e}")),
    }
    let id = compute_pin_id(v).map_err(|e| format!("{context}: pin id: {e}"))?;
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{context}: malformed pin id {id:?}"));
    }
    Ok(SeedTotality::Held)
}

fn pure_contract_case(case_index: usize, node: &J) -> Result<PureStats, String> {
    use std::rc::Rc;
    let mut stats = PureStats {
        roots: 1,
        ..PureStats::default()
    };
    let mut nodes = Vec::new();
    collect_full_dump_nodes(node, &mut nodes);
    for (sub_index, subnode) in nodes.iter().enumerate() {
        let context = format!("case {case_index}/subterm {sub_index}");
        // D-034: the generator makes pin literals over arbitrary interiors,
        // some of them redexes. Those must be refused at decode, by the
        // RedexPin kind, exactly when the JSON-level predicate says so.
        let pinned_redex = json_holds_redex_pin(subnode);
        let v = match load_full(subnode) {
            Err(EvalError::RedexPin { .. }) if pinned_redex => {
                stats.redex_pins_refused += 1;
                continue;
            }
            Ok(_) if pinned_redex => {
                return Err(format!("{context}: a pinned redex decoded (D-034)"));
            }
            Err(e @ EvalError::RedexPin { .. }) => {
                return Err(format!("{context}: refused as a pinned redex, and holds none: {e}"));
            }
            Ok(v) => v,
            Err(e) => return Err(format!("{context}: generator emitted bad dump: {e}")),
        };
        stats.subterms += 1;
        assert_arity_law(&v).map_err(|e| format!("{context}: {e}"))?;
        // D-035: a `<1>` spine of three or more arguments has no seed. It
        // still decodes and evaluates, so only the seed law is replaced, by
        // the save refusal, exactly where the JSON-level predicate finds one.
        match assert_seed_totality(&v, json_holds_pin_one_spine(subnode), &context)? {
            SeedTotality::Held => stats.own_seed_loads += 1,
            SeedTotality::RefusedAtSave => stats.pin_one_spines_refused += 1,
        }
        match force(v.clone()) {
            Err(_) => stats.forced_err += 1,
            Ok(nf) => {
                stats.forced_ok += 1;
                assert_arity_law(&nf).map_err(|e| format!("{context}/nf: {e}"))?;
                let again = force(nf.clone()).map_err(|e| format!("{context}: re-force: {e}"))?;
                if !Rc::ptr_eq(&nf, &again) {
                    return Err(format!(
                        "{context}: normal-form re-force changed allocation"
                    ));
                }
                if let Some(data) = assert_data_codec_round_trip(&nf, &context)? {
                    stats.data_nfs += 1;
                    // Clause S1 is about data, and `nf` may still hold a
                    // redex under its nat head; the reduced form is the data.
                    let bytes = save_seed(&data)
                        .map_err(|e| format!("{context}: save data NF seed: {e}"))?;
                    let loaded = load_seed(&bytes)
                        .map_err(|e| format!("{context}: load data NF seed: {e}"))?;
                    if !val_eq(&loaded, &data) {
                        return Err(format!("{context}: data NF seed round-trip changed value"));
                    }
                    stats.data_seed_rts += 1;
                }
            }
        }
    }
    Ok(stats)
}

/// The most steps one top-level run may take, in every lane that forces a
/// value: the pure lane, the oracle fuzz lane and the corpus run. The
/// generator writes divergent terms — `({1 6 (0 0 0)} 5)` is a law that
/// applies itself to itself in tail position, forever, in constant space —
/// and the corpus holds one (v25's argument is `omega`). Without a bound the
/// first one stalls the run. The data codec forces at every node, and so
/// does the deep normal form every oracle comparison reads, so a divergent
/// redex under a nat head, which `force` at weak head normal form never
/// touches, stalls `dump_data` and [`deep_nf`] the same way. A run over the
/// budget refuses: the pure lane's laws count that as a clean error, and the
/// oracle lanes report it as its own verdict ([`ValueCase::Budget`]).
const CASE_STEP_BUDGET: u64 = 10_000_000;

/// Pure lane: no oracle, no Python — the contract's mechanical laws at
/// 10-100x differential scale. Every generated root and generated subterm
/// must load, obey arity laws, terminate-or-error under the evaluator's
/// budgets, and keep the codec/seed invariants stated in the contract chapter.
/// Random bytes are also thrown at the seed loader, which must answer
/// Ok/Err without panicking.
fn run_fuzz_pure(seed: u64, count: usize, form: OpForm) -> i32 {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    set_run_step_budget(CASE_STEP_BUDGET);
    println!(
        "pure-fuzz mode: seed={seed} count={count} (no oracle; contract laws; reproduce: cargo run --bin differ -- --fuzz-pure {seed} --fuzz-count {count})"
    );
    let mut rng = Rng(seed);
    let mut totals = PureStats::default();
    for i in 0..count {
        let depth = 2 + rng.below(4) as u32;
        let node = gen_value(&mut rng, depth, form);
        let checked = catch_unwind(AssertUnwindSafe(|| pure_contract_case(i, &node)));
        match checked {
            Ok(Ok(stats)) => totals.add(stats),
            Ok(Err(e)) => {
                eprintln!("case {i}: PURE CONTRACT VIOLATION: {e}");
                eprintln!("  value: {node}");
                return 1;
            }
            Err(_) => {
                eprintln!("case {i}: PANIC across pure Rust public boundary");
                eprintln!("  value: {node}");
                return 1;
            }
        }

        // Malformed bytes: random blobs at the loader.
        let blob_len = rng.below(200) as usize;
        let blob: Vec<u8> = (0..blob_len).map(|_| rng.below(256) as u8).collect();
        let blob_result = catch_unwind(AssertUnwindSafe(|| load_seed(&blob)));
        match blob_result {
            Ok(Err(_)) => totals.malformed_refused += 1,
            Ok(Ok(_)) => {}
            Err(_) => {
                eprintln!("case {i}: PANIC while loading random seed bytes (len={blob_len})");
                return 1;
            }
        }
        if (i + 1) % 2000 == 0 {
            println!("  … {} cases", i + 1);
        }
    }
    println!();
    println!(
        "pure-fuzz(seed={seed}): {} roots / {} subterms; {} pinned-redex subterms refused at decode (D-034); {} <1> spines refused at save (D-035); {} forced ok / {} clean errors; {} data NFs dump/load+hash asserted; {} data seed round-trips; {} own-seed load checks; {} random blobs refused cleanly; 0 violations",
        totals.roots,
        totals.subterms,
        totals.redex_pins_refused,
        totals.pin_one_spines_refused,
        totals.forced_ok,
        totals.forced_err,
        totals.data_nfs,
        totals.data_seed_rts,
        totals.own_seed_loads,
        totals.malformed_refused
    );
    0
}

/// Both lanes and the spec interpreter on one value, for a minimized case.
fn three_way(
    oracle: &mut LineProc,
    tb: &mut Tiebreak,
    node: &J,
) -> (Result<V, String>, Result<V, String>, SpecSide) {
    let py = oracle.call(&json!({"op":"eval_dump","value":node}));
    (rust_nf(node), oracle_nf(&py), tb.answer(node))
}

fn run_fuzz(
    oracle: &mut LineProc,
    tb: &mut Tiebreak,
    seed: u64,
    count: usize,
    form: OpForm,
) -> i32 {
    println!(
        "fuzz mode: seed={seed} count={count} (reproduce: cargo run --bin differ -- --fuzz {seed} --fuzz-count {count})"
    );
    let mut rng = Rng(seed);
    let mut ok = 0usize;
    let mut both_err = 0usize;
    let mut divergences = 0usize;
    // Pinned redexes (D-034): plan-vm refuses them at decode by ruling, so
    // they are counted apart, with what reaver did, never as agreement.
    let mut ruled = 0usize;
    let mut ruled_oracle_answered = 0usize;
    // Cases plan-vm ran out of step budget on (`ValueCase::Budget`): no
    // answer to compare, and a divergence when the oracle answered a value.
    let mut budget = 0usize;
    // Cases the oracle reached its heap limit on: no answer to compare.
    let mut oracle_heap_limited = 0usize;
    // Both-error agreement is zero value coverage — bucket the oracle-lane
    // reasons so a generator that mostly manufactures one error is visible.
    let mut err_buckets: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    // What the spec interpreter sided with, over the cases it ran on.
    let mut spec_tally: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for i in 0..count {
        let depth = 2 + rng.below(4) as u32; // 2..=5
        let value = gen_value(&mut rng, depth, form);
        let py = oracle.call(&json!({"op":"eval_dump","value":value}));
        let rs = rust_nf(&value);
        // The generator still makes pinned redexes; the decoder's refusal is
        // held to the JSON-level predicate, and the case leaves the comparison.
        match (json_holds_redex_pin(&value), decode_refusal(&value)) {
            (true, Some(_)) => {
                ruled += 1;
                ruled_oracle_answered += usize::from(py.is_ok());
                continue;
            }
            (false, None) => {}
            (expected, got) => {
                divergences += 1;
                eprintln!(
                    "case {i}: D-034 GUARD MISMATCH: pinned redex {expected}, decode refusal {got:?}"
                );
                eprintln!("  value: {value}");
                continue;
            }
        }
        let case = compare_response(oracle.label, &py, &rs);
        let spec = if tb.all || matches!(case, ValueCase::Diverge(_)) {
            let spec = tb.answer(&value);
            *spec_tally
                .entry(spec_verdict(&spec, &rs, &oracle_nf(&py)))
                .or_insert(0) += 1;
            Some(spec)
        } else {
            None
        };
        match case {
            ValueCase::Match => ok += 1,
            ValueCase::BothErr(pe, _) => {
                both_err += 1;
                let bucket: String = pe.chars().take(60).collect();
                *err_buckets.entry(bucket).or_insert(0) += 1;
            }
            ValueCase::Ruled => ruled += 1,
            ValueCase::OracleHeap(_) => oracle_heap_limited += 1,
            ValueCase::Budget { oracle: cell, oracle_answered } => {
                budget += 1;
                if oracle_answered {
                    divergences += 1;
                    eprintln!(
                        "case {i}: plan-vm spent its step budget ({CASE_STEP_BUDGET}), {} {cell}",
                        oracle.label
                    );
                    eprintln!("  value: {value}");
                }
            }
            ValueCase::Diverge(reason) => {
                divergences += 1;
                eprintln!("case {i}: DIVERGENCE: {reason}");
                eprintln!("  value: {value}");
                if let Some(spec) = &spec {
                    eprintln!(
                        "  three-way: {}",
                        three_way_line(&rs, &oracle_nf(&py), spec)
                    );
                }
                let min = shrink(oracle, value.clone());
                let min_reason = match fuzz_check(oracle, &min) {
                    ValueCase::Diverge(r) => r,
                    _ => "(shrink lost the divergence — report the original)".into(),
                };
                eprintln!("  minimized: {min}");
                eprintln!("  minimized reason: {min_reason}");
                if min != value {
                    let (mrs, mrv, mspec) = three_way(oracle, tb, &min);
                    eprintln!(
                        "  three-way, minimized: {}",
                        three_way_line(&mrs, &mrv, &mspec)
                    );
                }
                if divergences >= 10 {
                    eprintln!("stopping after 10 divergences");
                    break;
                }
            }
        }
        if (i + 1) % 50 == 0 {
            println!(
                "  … {} cases ({ok} match, {both_err} both-error, {divergences} divergences)",
                i + 1
            );
        }
    }
    println!();
    println!(
        "fuzz(seed={seed}): {ok} normal forms match, {both_err} both-error (agreement in kind), {divergences} divergences"
    );
    println!(
        "  {ruled} pinned redexes refused at decode (D-034), not compared; {label} answered {ruled_oracle_answered} of them",
        label = oracle.label
    );
    println!(
        "  {budget} step-budget exhaustions ({CASE_STEP_BUDGET} steps a run), not compared"
    );
    println!(
        "  {oracle_heap_limited} cases where {} reached its heap limit ({}), not compared",
        oracle.label,
        oracle_heap()
    );
    let mut buckets: Vec<(String, usize)> = err_buckets.into_iter().collect();
    buckets.sort_by_key(|bucket| std::cmp::Reverse(bucket.1));
    for (reason, n) in buckets.iter().take(6) {
        println!("  both-error x{n}: {reason}…");
    }
    let spec_runs: usize = spec_tally.values().sum();
    let tally: Vec<String> = spec_tally.iter().map(|(k, n)| format!("{k} {n}")).collect();
    println!(
        "  {SPEC_BACKEND} on {spec_runs} {}: agrees with {}",
        if tb.all {
            "cases (--spec-oracle)"
        } else {
            "divergent cases"
        },
        if tally.is_empty() {
            "-".to_string()
        } else {
            tally.join(", ")
        }
    );
    if divergences == 0 {
        0
    } else {
        1
    }
}

/// A cog vector and the compiled bundle frozen beside it.
struct FrozenCog {
    vector: J,
    bundle: V,
}

fn frozen_cog(vectors_dir: &Path, name: &str) -> Result<FrozenCog, String> {
    let vector = read_deep_json(&vectors_dir.join(format!("{name}.json")))?;
    if vector["kind"] != "cog" {
        return Err(format!("{name} is not a cog vector"));
    }
    let record = read_deep_json(&vectors_dir.join(format!("frozen/{name}.json")))?;
    let bundle = load_full(&record["bundle"]).map_err(|e| format!("{name} bundle: {e}"))?;
    Ok(FrozenCog { vector, bundle })
}

/// Drive a frozen cog once, from a fresh split of its bundle.
fn drive_frozen(cog: &FrozenCog) -> Outcome {
    let (entry, reify, kroot) = match split_bundle(cog.bundle.clone()) {
        Ok(parts) => parts,
        Err(e) => return Outcome::Error(format!("bundle: {e}")),
    };
    let budget = cog.vector["budget"].as_u64();
    let arg = cog.vector.get("arg").filter(|a| !a.is_null());
    let results: Vec<J> = cog.vector["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    drive_rust(entry, reify, kroot, budget, arg, &results)
}

/// `--bench VECTOR`: time the Rust drive of one cog vector's frozen bundle.
/// No oracle and no Python. `tools/perf-budget --measure` parses the
/// `µs/boundary` figure; the per-boundary cost IS the per-effect-decision
/// latency the perf budget is stated in. The engine is warm after the first
/// drive, as it is in a host that serves many decisions.
fn run_bench(vectors_dir: &Path, name: &str, iters: usize) -> i32 {
    let cog = match frozen_cog(vectors_dir, name) {
        Ok(cog) => cog,
        Err(e) => {
            eprintln!("bench: {e}");
            return 2;
        }
    };
    let boundaries = match drive_frozen(&cog) {
        Outcome::Events(events, _) => events.len(),
        Outcome::Error(e) => {
            eprintln!("bench: {name} does not drive: {e}");
            return 1;
        }
    };
    let iters = iters.max(1);
    let start = std::time::Instant::now();
    for _ in 0..iters {
        if let Outcome::Error(e) = drive_frozen(&cog) {
            eprintln!("bench: {name} failed mid-run: {e}");
            return 1;
        }
    }
    let per_drive = start.elapsed().as_secs_f64() * 1e6 / iters as f64;
    println!("bench {name}: {iters} drives, {boundaries} boundaries per drive");
    println!(
        "  rust:   {per_drive:.1} µs/drive  ({:.1} µs/boundary)",
        per_drive / boundaries as f64
    );
    0
}

/// `--freeze-bundles`: compile every cog vector that has no frozen record yet,
/// with the self-hosted compiler of record, and write the record holding only
/// its bundle. The contract suite's rebaseline then fills the observations.
/// Existing records are never touched: a bundle is an input, and recompiling
/// one silently would move a frozen expectation without anyone asking.
///
/// The records frozen on 2026-09-26 hold bundles from the Python bootstrap
/// compiler, which the retired marduk sidecar served. A bundle frozen here
/// comes from `compiler/dist/Compiler.plan` run on this crate's evaluator, the
/// compiler `compile_cogs` pins servitor's cogs with. The two compilers need
/// not share bytes, and nothing asks them to: a record's bundle is its input.
fn freeze_bundles(vectors_dir: &Path) -> i32 {
    let frozen_dir = vectors_dir.join("frozen");
    let mut env = None;
    let mut written = 0usize;
    for path in corpus_files(vectors_dir) {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let record_path = frozen_dir.join(format!("{name}.json"));
        let vector = match read_deep_json(&path) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("  {e}");
                return 1;
            }
        };
        if vector["kind"] != "cog" || record_path.exists() {
            continue;
        }
        // The compiler loads once, and only when some cog needs it.
        if env.is_none() {
            let seed_path = tracked_gallowglass().join("compiler/dist/Compiler.plan");
            let loaded = std::fs::read_to_string(&seed_path)
                .map_err(|e| format!("{}: {e}", seed_path.display()))
                .and_then(|seed| compiler_environment(&seed).map_err(|e| e.to_string()));
            match loaded {
                Ok(loaded) => env = Some(loaded),
                Err(e) => {
                    eprintln!("  compiler: {e}");
                    return 1;
                }
            }
        }
        let Some(env) = env.as_ref() else { return 1 };
        let module = vector["module"].as_str().unwrap_or("Eff");
        let source = vector["source"].as_str().unwrap_or("");
        let entry = vector["entry"].as_str().unwrap_or("");
        let bundle = compile_cog(env, source, module)
            .and_then(|cog| cog.bundle(entry))
            .and_then(|bundle| dump_full(&bundle));
        let bundle = match bundle {
            Ok(b) => b,
            Err(e) => {
                eprintln!("  {name}: compile: {e}");
                return 1;
            }
        };
        let record = format!(
            "{{\n \"vector\": {},\n \"kind\": \"cog\",\n \"bundle\": {bundle}\n}}\n",
            json!(name)
        );
        if let Err(e) = std::fs::write(&record_path, record) {
            eprintln!("  {}: {e}", record_path.display());
            return 1;
        }
        println!("  {name}: bundle frozen");
        written += 1;
    }
    println!(
        "freeze-bundles: {written} new bundle(s). Now observe them:\n  \
         X0K_PLAN_VM_REBASELINE=1 cargo test -p x0k-plan --test contract z1_"
    );
    0
}

/// The corpus: top-level `vectors/*.json`, sorted. Subdirectories hold other
/// suites' fixtures and the frozen records, and are not vectors.
fn corpus_files(vectors_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(vectors_dir)
        .expect("vectors dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

/// The compiler of record: the tracked fork in this checkout
/// (`third-party/gallowglass`, its divergences committed — `FORK.md`), whose
/// `compiler/dist/Compiler.plan` `--freeze-bundles` runs.
fn tracked_gallowglass() -> PathBuf {
    repo_root().join("third-party/gallowglass")
}

fn run() -> i32 {
    let mut vectors_dir = crate_dir().join("vectors");
    // Reaver reads only the spec's constructor convention, so the generator
    // defaults to it. `--fuzz-form legacy` generates the direct `<1>`/`<2>`
    // dispatch forms, for when that mismatch is the thing under test (D-001).
    let mut fuzz_form = OpForm::Spec;
    let mut fuzz_seed: Option<u64> = None;
    let mut fuzz_pure_seed: Option<u64> = None;
    let mut fuzz_count: usize = 500;
    let mut freeze = false;
    let mut bench: Option<String> = None;
    let mut bench_iters: usize = 2000;
    let mut reaver_bin =
        std::env::var("X0K_REAVER_ORACLE").unwrap_or_else(|_| "reaver-oracle".to_string());
    let mut spec_bin =
        std::env::var("X0K_SPEC_ORACLE").unwrap_or_else(|_| "spec-oracle".to_string());
    let mut spec_all = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--vectors" => vectors_dir = PathBuf::from(it.next().expect("--vectors DIR")),
            "--fuzz-form" => {
                fuzz_form = match it.next().map(|x| x.as_str()) {
                    Some("legacy") => OpForm::Legacy,
                    Some("spec") => OpForm::Spec,
                    other => panic!("--fuzz-form expects legacy|spec, got {other:?}"),
                }
            }
            "--fuzz-pure" => {
                fuzz_pure_seed = Some(
                    it.next()
                        .expect("--fuzz-pure SEED")
                        .parse()
                        .expect("--fuzz-pure SEED must be a u64"),
                )
            }
            "--fuzz" => {
                fuzz_seed = Some(
                    it.next()
                        .expect("--fuzz SEED")
                        .parse()
                        .expect("--fuzz SEED must be a u64"),
                )
            }
            "--fuzz-count" => {
                fuzz_count = it
                    .next()
                    .expect("--fuzz-count N")
                    .parse()
                    .expect("--fuzz-count N must be a usize")
            }
            "--freeze-bundles" => freeze = true,
            "--bench" => bench = Some(it.next().expect("--bench VECTOR").clone()),
            "--bench-iters" => {
                bench_iters = it
                    .next()
                    .expect("--bench-iters N")
                    .parse()
                    .expect("--bench-iters N must be a usize")
            }
            "--oracle" => {
                // Reaver is the only oracle, so the flag chooses nothing. It
                // is still read, so that a script asking for a retired oracle
                // gets a refusal rather than a reaver run it did not ask for.
                let asked = it.next().map(String::as_str).unwrap_or("");
                if asked != REAVER_BACKEND {
                    let why = if RETIRED_ORACLES.contains(&asked) {
                        "was retired on 2026-09-26"
                    } else {
                        "is not an oracle"
                    };
                    eprintln!("differ: --oracle {asked:?} {why}; reaver is the oracle");
                    return 2;
                }
            }
            "--reaver" => reaver_bin = it.next().expect("--reaver BIN").clone(),
            "--spec" => spec_bin = it.next().expect("--spec BIN").clone(),
            "--spec-oracle" => spec_all = true,
            other => {
                eprintln!("unknown arg {other}");
                return 2;
            }
        }
    }

    // The lanes that need no oracle dispatch before spawning one.
    if let Some(seed) = fuzz_pure_seed {
        return run_fuzz_pure(seed, fuzz_count, fuzz_form);
    }
    if let Some(name) = bench {
        return run_bench(&vectors_dir, &name, bench_iters);
    }

    if freeze {
        return freeze_bundles(&vectors_dir);
    }

    // Reaver has no Gallowglass tree to be off-pin from: the binary IS its
    // pin, and it reports the revision it was built from.
    let mut oracle = LineProc::spawn_reaver(&reaver_bin);
    match oracle.call(&json!({"op":"substrate_info"})) {
        Ok(info) => println!(
            "oracle: reaver {}",
            info["rev"].as_str().unwrap_or("<unknown>")
        ),
        Err(e) => {
            eprintln!("differ: reaver substrate_info failed: {e}");
            return 2;
        }
    }
    let label = oracle.label;
    println!("oracle heap limit: {} per oracle process (X0K_ORACLE_HEAP)", oracle_heap());
    let mut tb = Tiebreak::new(spec_bin, spec_all);
    // Every force on the Rust side — the live value, its deep normal form,
    // the frozen record's — is a run under the case budget, so a vector
    // that diverges (v25) ends as a verdict instead of stalling the run.
    set_run_step_budget(CASE_STEP_BUDGET);

    if let Some(seed) = fuzz_seed {
        let code = run_fuzz(&mut oracle, &mut tb, seed, fuzz_count, fuzz_form);
        let _ = oracle.call(&json!({"op":"shutdown"}));
        return code;
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped_cog = 0usize;
    // The same oracle answers held against the frozen records, which are the
    // contract; the live Rust lane above should equal them, and Z1 says so.
    let mut frozen_agree: Vec<String> = Vec::new();
    let mut frozen_disagree: Vec<String> = Vec::new();
    let mut three_way_rows: Vec<ThreeWayRow> = Vec::new();
    // Vectors the frozen record says do not decode (D-034): neither passed
    // nor failed while plan-vm keeps refusing them.
    let mut ruled_refusals: Vec<String> = Vec::new();
    // Vectors plan-vm spent its step budget on: neither passed nor failed
    // while the oracle reaches no value either.
    let mut budget_exhausted: Vec<String> = Vec::new();
    // Vectors the oracle reached its heap limit on: neither passed nor
    // failed, since it gave no answer.
    let mut heap_limited: Vec<String> = Vec::new();

    for path in &corpus_files(&vectors_dir) {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let vec_json = match read_deep_json(path) {
            Ok(v) => v,
            Err(e) => panic!("{name}: bad vector JSON: {e}"),
        };
        let ok = match vec_json["kind"].as_str().unwrap_or("") {
            "value" => {
                let py = oracle.call(&json!({"op":"eval_dump","value":vec_json["value"]}));
                let record =
                    read_deep_json(&vectors_dir.join("frozen").join(format!("{name}.json"))).ok();
                let record_refuses = record
                    .as_ref()
                    .and_then(|r| r["expect"]["load"]["error"].as_str())
                    .is_some_and(|kind| kind.starts_with("RedexPin"));
                match (record_refuses, decode_refusal(&vec_json["value"])) {
                    (true, Some(why)) => {
                        println!("RULED {name}: plan-vm refuses at decode ({why}); {label} {}", oracle_cell(&py));
                        ruled_refusals.push(name.clone());
                        continue;
                    }
                    (false, None) => {}
                    (frozen, live) => {
                        eprintln!(
                            "  {name}: the record says decode refusal {frozen}, the live decoder says {live:?}"
                        );
                        failed += 1;
                        println!("FAIL {name}");
                        continue;
                    }
                }
                let frozen = frozen_verdict(&py, record.as_ref());
                let record_off = frozen == Some(false);
                match frozen {
                    Some(true) => frozen_agree.push(name.clone()),
                    Some(false) => frozen_disagree.push(name.clone()),
                    None => {}
                }
                let rs = rust_nf(&vec_json["value"]);
                let case = compare_response(label, &py, &rs);
                // The tie-breaker runs where reaver and plan-vm disagree:
                // live, or reaver against plan-vm's frozen record.
                let live_off = matches!(case, ValueCase::Diverge(_));
                if live_off || record_off || tb.all {
                    let trigger = match (live_off, record_off) {
                        (true, true) => "live+rec",
                        (true, false) => "live",
                        (false, true) => "record",
                        (false, false) => "forced",
                    };
                    three_way_rows.push(ThreeWayRow {
                        name: name.clone(),
                        trigger: trigger.into(),
                        spec: tb.answer(&vec_json["value"]),
                        reaver: oracle_nf(&py),
                        record: record_nf(record.as_ref()),
                        rust: rs,
                    });
                }
                match case {
                    ValueCase::Match => true,
                    ValueCase::BothErr(pe, re) => {
                        println!("  {name}: both lanes error ({label}: {pe}; rust: {re}) — treated as agreement");
                        true
                    }
                    ValueCase::Diverge(reason) => {
                        eprintln!("  {name}: {reason}");
                        false
                    }
                    // Not built by `compare_response`; the decode check above
                    // already took every ruled vector.
                    ValueCase::Ruled => true,
                    ValueCase::OracleHeap(rust) => {
                        println!(
                            "HEAP {name}: {label} reached its heap limit ({}); {rust}",
                            oracle_heap()
                        );
                        heap_limited.push(name.clone());
                        continue;
                    }
                    ValueCase::Budget { oracle: cell, oracle_answered } => {
                        println!(
                            "BUDGET {name}: plan-vm spent its step budget ({CASE_STEP_BUDGET} steps a run); {label} {cell}"
                        );
                        budget_exhausted.push(name.clone());
                        if !oracle_answered {
                            continue;
                        }
                        eprintln!("  {name}: {label} reached a value where plan-vm ran out of budget");
                        false
                    }
                }
            }
            "cog" => {
                // Counted as skipped, never as passed. Driving a cog through
                // the oracle is the whole compile/start/resume effect
                // protocol, not a dumper swap; the cog observations are frozen in the
                // contract suite (clause Z1).
                println!("  {name}: SKIPPED (cog; frozen in the contract suite)");
                skipped_cog += 1;
                continue;
            }
            other => {
                eprintln!("  {name}: unknown vector kind {other:?}");
                false
            }
        };
        if ok {
            passed += 1;
            println!("PASS {name}");
        } else {
            failed += 1;
            println!("FAIL {name}");
        }
    }

    let _ = oracle.call(&json!({"op":"shutdown"}));

    println!();
    println!(
        "differential harness: {passed} passed, {failed} failed, {} total (oracle: {label}); \
         {skipped_cog} cog vectors skipped",
        passed + failed
    );
    println!(
        "  ruled decode refusals (D-034), neither passed nor failed: {}",
        if ruled_refusals.is_empty() { "-".to_string() } else { ruled_refusals.join(" ") }
    );
    println!(
        "  step-budget exhaustions ({CASE_STEP_BUDGET} steps a run), neither passed nor failed \
         unless {label} answered: {}",
        if budget_exhausted.is_empty() { "-".to_string() } else { budget_exhausted.join(" ") }
    );
    println!(
        "  {label} heap-limit refusals ({}), neither passed nor failed: {}",
        oracle_heap(),
        if heap_limited.is_empty() { "-".to_string() } else { heap_limited.join(" ") }
    );
    println!(
        "  {label} vs frozen records: {} agree, {} disagree{}{}",
        frozen_agree.len(),
        frozen_disagree.len(),
        if frozen_disagree.is_empty() { "" } else { ": " },
        frozen_disagree.join(" ")
    );
    println!(
        "  This run compares NORMAL FORMS. Seed bytes, pin ids, canonical bytes and cog event \
         streams are frozen in the contract suite (tests/contract.rs, clause Z1)."
    );
    print_three_way(&three_way_rows, tb.all);
    println!();
    println!(
        "implemented: PLAN core WHNF reduction (Pin/Law/App/Nat); the spec core dispatcher\n             <0> with S0(0 i)=Pin, S0(1 a m b)=Law, S0(2 p l a z m o)=Elim\n             (<1>/<2> are NOT opcodes — see adjudication D-001);"
    );
    println!("             law bodies (de Bruijn refs, (0 f x) apply, (0 x) quote, (1 v k) lets);");
    println!(
        "             BPLAN op-66 named prims: Pin Law Elim Inc Dec Force Add Sub Mul Div Mod"
    );
    println!("             Eq Cmp Lsh Rsh Bex Type IsPin IsLaw IsApp IsNat Hd Sz Unpin Seq Trace");
    println!("             Throw Try (a throw caught as data; an evaluator fault never is)");
    println!("             (+ the Elim no-eval intercept); no x0k extension: fixed point is");
    println!("             Gallowglass laws, Core.Fixed (D-033);");
    println!("             RPLAN op-82 is explicitly refused;");
    println!("             dump_value/load_value data codec; decode_ctor; effect drive loop;");
    println!("             canonical bytes + native journal hash (blake3|sha256); seed format");
    println!("             save/load + BLAKE3 pin ids; served protocols (gls_backend serve/eval,");
    println!("             vm_server).");
    println!("NOT implemented (explicit gaps): Plan Assembler text format; RPLAN I/O ops");
    println!("             (upstream marks them tentative).");

    if failed == 0 {
        0
    } else {
        1
    }
}

fn main() {
    // The evaluator runs on an explicit work stack (eval.rs) and needs no
    // giant native stack, but `deep_nf` (the reaver comparison) recurses on
    // the value's shape, and a fuzz case can be deep. A 1 GiB stack is
    // address space, not memory, until something uses it.
    let lane = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(run)
        .expect("spawn the harness thread");
    std::process::exit(lane.join().unwrap_or(101));
}

/// The crate directory cargo runs these tests from.
#[cfg(test)]
fn manifest_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
}

#[cfg(test)]
mod roundtrip_characterization {
    use super::*;

    fn observation_pin(observation: &RoundtripObservation) -> String {
        let sharing = observation
            .sharing
            .iter()
            .map(|delta| {
                format!(
                    "{}@{}:{}x{}>{}x{}",
                    delta.grain,
                    delta.fingerprint,
                    delta.before_objects,
                    delta.before_refs,
                    delta.after_objects,
                    delta.after_refs,
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let mechanism: String = Sha256::digest(sharing.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!(
            "{}:{}/{}/{}/{}/{}/{}/d{}/m{}",
            if observation.stable {
                "stable"
            } else {
                "unstable"
            },
            observation.first.bytes,
            observation.second.bytes,
            observation.first.cells,
            observation.second.cells,
            observation.first.pin_rows,
            observation.second.pin_rows,
            observation.sharing.len(),
            &mechanism[..12],
        )
    }

    fn layout(bytes: usize, cells: u64, pin_rows: u64) -> SeedLayout {
        SeedLayout {
            bytes,
            cells,
            pin_rows,
        }
    }

    fn observation(
        stable: bool,
        first: SeedLayout,
        second: SeedLayout,
        sharing: Vec<SharingDelta>,
    ) -> RoundtripObservation {
        RoundtripObservation {
            stable,
            first,
            second,
            sharing,
        }
    }

    fn vectors() -> PathBuf {
        manifest_dir().join("vectors")
    }

    /// Every corpus vector as the value its roundtrip starts from: a value
    /// vector's own value, or a cog's frozen compiled bundle, exactly as the
    /// compiler's dump shared it.
    fn corpus_nodes() -> Result<Vec<(String, J)>, String> {
        let mut nodes = Vec::new();
        for path in corpus_files(&vectors()) {
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            let vector = read_deep_json(&path)?;
            let node = match vector["kind"].as_str() {
                Some("value") => vector["value"].clone(),
                Some("cog") => read_deep_json(&vectors().join(format!("frozen/{name}.json")))?
                    ["bundle"]
                    .clone(),
                kind => return Err(format!("{name}: unexpected vector kind {kind:?}")),
            };
            nodes.push((name, node));
        }
        Ok(nodes)
    }

    fn explicitly_shared_law(reference_count: usize) -> J {
        let shared = json!(["l!", 0, "1", ["n", "72616873"], ["n", "1"]]);
        let mut value = json!(["a!", 1, ["n", "63"], shared]);
        for id in 2..=reference_count {
            value = json!(["a!", id, value, ["r", 0]]);
        }
        value
    }

    fn deep_pin_chain(depth: usize) -> J {
        (0..depth).fold(json!(["n", "7"]), |value, _| json!(["p", value]))
    }

    fn suspension_arg() -> J {
        let nat = |n: u64| json!(["n", format!("{n:x}")]);
        [nat(10), nat(20)]
            .into_iter()
            .fold(nat(0), |head, arg| json!(["a", head, arg]))
    }

    /// The durable form of the contract fixture's `fan_out` suspended at its
    /// first effect, closed over its reifying dispatch as `vm_server` export
    /// does. The bundle is frozen in `tests/fixtures/`, compiled from
    /// `tests/fixtures/protocol-fixture.gls` (the contract chapter's
    /// "Durable host suspensions") by the self-hosted compiler. It replaces
    /// Servitor's `Strategies.fanout_ab`, which the published repository
    /// does not carry.
    fn rust_suspension(arg: &J) -> Result<V, String> {
        let fixture = manifest_dir()
            .join("tests/fixtures/protocol-fixture-fan-out.bundle.json");
        let bundle = load_full(&read_deep_json(&fixture)?).map_err(|e| e.to_string())?;
        let (entry, reify, kroot) = split_bundle(bundle)?;
        let arg = load_full(arg).map_err(|e| e.to_string())?;
        let current =
            force(app(app(app(entry, arg), reify.clone()), kroot)).map_err(|e| e.to_string())?;
        let (tag, args) = decode_ctor(&current).map_err(|e| e.to_string())?;
        if tag != BigUint::ZERO || args.len() != 3 {
            return Err(format!(
                "spike start is not Effect/3: tag={tag}, arity={}",
                args.len()
            ));
        }
        Ok(app(
            app(app(nat_u(0), args[0].clone()), args[1].clone()),
            app(args[2].clone(), reify),
        ))
    }

    /// Characterization of every corpus vector's seed roundtrip, on this
    /// engine. Each row once carried the legacy Python lane's roundtrip
    /// beside ours; that lane is retired, and the rows keep our column
    /// unchanged.
    ///
    /// The baseline lives in `vectors/roundtrip-characterization.snapshot`
    /// (adjudication D-011, `x0k:implementation/plan-vm/adjudications`).
    /// Adding a vector is a regenerate; a *changed* row for an *unchanged*
    /// vector is a real failure.
    ///
    /// Regenerate deliberately, and read the diff:
    ///   X0K_PLAN_VM_REBASELINE=1 cargo test -p x0k-plan roundtrip_char
    #[test]
    fn roundtrip_char_corpus() {
        let got: Vec<String> = corpus_nodes()
            .unwrap()
            .iter()
            .map(|(name, node)| {
                // D-034: a pinned redex does not decode, so it has no seed.
                if decode_refusal(node).is_some() {
                    return format!("{name}|refused-decode");
                }
                let value = load_full(node).unwrap_or_else(|e| panic!("{name}: load: {e}"));
                // D-035: a `<1>` spine of three or more arguments has no seed.
                let bytes = match save_seed(&value) {
                    Err(EvalError::PinOneSpine) => return format!("{name}|refused-save"),
                    saved => saved.unwrap_or_else(|e| panic!("{name}: save: {e}")),
                };
                // D-027: a seed whose evaluation is refused does not load, so
                // there is no second save to characterize.
                if load_seed(&bytes).is_err() {
                    return format!("{name}|refused-load");
                }
                let rust = roundtrip_probe(&value).unwrap();
                format!("{name}|{}", observation_pin(&rust))
            })
            .collect();
        let path = vectors().join("roundtrip-characterization.snapshot");
        let rendered = format!("{}\n", got.join("\n"));
        if std::env::var_os("X0K_PLAN_VM_REBASELINE").is_some() {
            std::fs::write(&path, &rendered).unwrap();
            return;
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "{}: {e} — regenerate with X0K_PLAN_VM_REBASELINE=1",
                path.display()
            )
        });
        assert_eq!(
            rendered.lines().collect::<Vec<_>>(),
            expected.lines().collect::<Vec<_>>()
        );
    }

    #[test]
    fn roundtrip_char_handbuilt_sharing_and_pin_depth() {
        let mut got = Vec::new();
        for (name, node) in [
            ("explicit-sharing", explicitly_shared_law(32)),
            ("deep-pin-chain", deep_pin_chain(24)),
        ] {
            let rust = roundtrip_probe(&load_full(&node).unwrap()).unwrap();
            got.push((name, rust));
        }
        // plan-vm holds 112 bytes across the roundtrip. The fixture is a
        // 32-deep STUCK application (head is the nat 0x63) holding 32
        // back-references to one shared law. D-003 ruled that forcing a stuck
        // application does not force its argument, so the share survives and
        // the roundtrip is a byte fixpoint. (The retired legacy lane expanded
        // the share into 32 law rows and grew to 304 bytes.)
        let sharing = observation(true, layout(112, 36, 1), layout(112, 36, 1), vec![]);
        let pins = observation(true, layout(80, 24, 24), layout(80, 24, 24), vec![]);
        assert_eq!(
            got,
            vec![("explicit-sharing", sharing), ("deep-pin-chain", pins)]
        );
    }

    #[test]
    fn roundtrip_char_suspension_spike() {
        // A real compiled program's suspension, the contract fixture's
        // `fan_out`. Our Normalizing roundtrip holds it at 1464 bytes
        // byte-for-byte. (Servitor's `Strategies.fanout_ab`, the earlier
        // fixture, held at 1824; the retired legacy lane grew that
        // to 2144.)
        let rust = roundtrip_probe(&rust_suspension(&suspension_arg()).unwrap()).unwrap();
        assert_eq!(
            rust,
            observation(true, layout(1_464, 355, 39), layout(1_464, 355, 39), vec![])
        );
    }
}

/// Clause D1 as a standing property over the pure-fuzz generator: every
/// generated subterm that forces to a dumpable value round-trips through the
/// data codec to its reduced form, and re-dumps to the same bytes. The seeds
/// include the five that minimized to D1's named vectors in the contract chapter.
#[cfg(test)]
mod data_codec_round_trip {
    use super::*;

    #[test]
    fn holds_over_the_fuzz_generator() {
        set_run_step_budget(CASE_STEP_BUDGET);
        let mut checked = 0usize;
        for seed in [1u64, 2, 3, 5, 8, 0xD1] {
            let mut rng = Rng(seed);
            for case in 0..150 {
                let depth = 2 + rng.below(4) as u32;
                let node = gen_value(&mut rng, depth, OpForm::Spec);
                let mut nodes = Vec::new();
                collect_full_dump_nodes(&node, &mut nodes);
                for (sub, subnode) in nodes.iter().enumerate() {
                    let Ok(v) = load_full(subnode) else { continue };
                    let Ok(nf) = force(v) else { continue };
                    let context = format!("seed {seed} case {case}/subterm {sub}: {subnode}");
                    if assert_data_codec_round_trip(&nf, &context)
                        .unwrap_or_else(|e| panic!("{e}"))
                        .is_some()
                    {
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 1_000, "only {checked} data values reached the codec");
    }
}

/// The corpus run's budget verdict: v25's argument diverges, so plan-vm
/// spends the case budget forcing it, and the comparison reports that as a
/// BUDGET verdict — not as both lanes refusing, which would count it a pass.
#[cfg(test)]
mod case_step_budget {
    use super::*;

    #[test]
    fn v25_is_a_budget_verdict() {
        set_run_step_budget(CASE_STEP_BUDGET);
        let vector = read_deep_json(
            &manifest_dir().join("vectors/v25_omega_stuck_arg.json"),
        )
        .expect("v25 reads");
        let rs = rust_nf(&vector["value"]);
        assert!(is_budget_refusal(&rs), "v25 should spend the budget, got {rs:?}");
        let timed_out: Result<J, String> = Err("reaver: <<timeout>>".into());
        assert!(matches!(
            compare_response("reaver", &timed_out, &rs),
            ValueCase::Budget { oracle_answered: false, .. }
        ));
        let answered: Result<J, String> = Ok(json!({"ok": true, "value": ["n", "0"]}));
        assert!(matches!(
            compare_response("reaver", &answered, &rs),
            ValueCase::Budget { oracle_answered: true, .. }
        ));
        // Any other refusal is still a refusal, not a budget verdict.
        let other: Result<V, String> = Err("E: hole encountered".into());
        assert!(matches!(
            compare_response("reaver", &timed_out, &other),
            ValueCase::BothErr(..)
        ));
        set_run_step_budget(u64::MAX);
    }
}

/// An oracle at its heap limit is a verdict of its own. The live half runs
/// when the reaver oracle is on hand (`X0K_REAVER_ORACLE`, as the corpus
/// run takes it): v25's divergent argument under a 64 MiB heap.
#[cfg(test)]
mod oracle_heap_limit {
    use super::*;

    #[test]
    fn a_heap_overflow_is_its_own_verdict() {
        let heap: Result<J, String> = Err("reaver: heap overflow".into());
        assert!(matches!(
            compare_response("reaver", &heap, &Ok(nat_u(1))),
            ValueCase::OracleHeap(_)
        ));
        assert!(matches!(
            compare_response("reaver", &heap, &Err("E: hole encountered".into())),
            ValueCase::OracleHeap(_)
        ));
        assert_eq!(frozen_verdict(&heap, Some(&json!({"expect": {"error": "x"}}))), None);
        let timeout: Result<J, String> = Err("reaver: <<timeout>>".into());
        assert!(matches!(
            compare_response("reaver", &timeout, &Err("E: hole encountered".into())),
            ValueCase::BothErr(..)
        ));
    }

    #[test]
    fn a_divergent_term_reaches_the_oracle_heap_limit() {
        let Ok(bin) = std::env::var("X0K_REAVER_ORACLE") else {
            eprintln!("X0K_REAVER_ORACLE is unset: the live half is NOT RUN");
            return;
        };
        let vector = read_deep_json(
            &manifest_dir().join("vectors/v25_omega_stuck_arg.json"),
        )
        .expect("v25 reads");
        let mut oracle = LineProc::spawn_with_heap(&bin, REAVER_BACKEND, "64m").expect("spawn");
        let py = oracle.call(&json!({"op": "eval_dump", "value": vector["value"]}));
        assert!(is_heap_refusal(&py), "expected a heap overflow, got {py:?}");
        assert!(matches!(
            compare_response(REAVER_BACKEND, &py, &Ok(nat_u(0))),
            ValueCase::OracleHeap(_)
        ));
        // It goes on serving after the overflow.
        assert!(oracle.call(&json!({"op": "substrate_info"})).is_ok());
        let _ = oracle.call(&json!({"op": "shutdown"}));
    }
}

/// The differ's own value walks under the sharing rule
/// (`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware"),
/// each held to a value that doubles 64 times — 2^64 paths over 65 nodes —
/// on a small stack: it finishes in bounded time and memory, or refuses.
#[cfg(test)]
mod sharing_walks {
    use super::*;

    /// `levels` doublings of `leaf`: each level applies the one below to
    /// itself, so the value spells 2^levels leaves.
    fn doubling(leaf: V, levels: usize) -> V {
        (0..levels).fold(leaf, |below, _| app(below.clone(), below))
    }

    fn on_a_small_stack(check: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(check)
            .expect("spawn")
            .join()
            .expect("the walk is bounded");
    }

    #[test]
    fn deep_nf_and_reduced_data_memoise_a_doubling_dag() {
        on_a_small_stack(|| {
            let dag = doubling(nat_u(1), 64);
            let nf = deep_nf(dag.clone(), &mut HashMap::new(), 0).expect("memoised by identity");
            assert!(val_eq(&nf, &dag));
            let reduced = reduced_data(&dag).expect("memoised by identity");
            assert!(val_eq(&reduced, &doubling(nat_u(1), 64)));
        });
    }

    #[test]
    fn brief_and_the_arity_law_stop_at_their_bounds() {
        on_a_small_stack(|| {
            let dag = doubling(nat_u(1), 64);
            assert!(brief(&dag, 60).chars().count() <= 60);
            let refused = assert_arity_law(&dag).unwrap_err();
            assert!(refused.contains("exceeded 200000 nodes"), "{refused}");
        });
    }
}
