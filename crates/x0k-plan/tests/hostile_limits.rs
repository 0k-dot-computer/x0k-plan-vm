//! Hostile limits at ten times each bound.
//!
//! For every bound the runtime enforces, an input ten times past it must
//! come back as a typed refusal that names the bound, in bounded time and
//! memory: no hang, no panic, no abort, no allocation sized by the hostile
//! input. Each case runs on a thread of its own with a small stack, so a
//! walk that recursed natively would abort here rather than pass, and under
//! a wall-clock ceiling, so a hang fails by name instead of holding the
//! suite. The ceiling detects hangs only and claims no speed: it is one
//! generous `HANG_GUARD`, because this suite runs on shared, loaded hosts
//! (the central gate saw a load of 60). That a refusal comes early, before
//! the work the hostile input asks for, is asserted in what the case read
//! or built, which no load changes. Memory is held by the cap every run of this suite takes (16 GB,
//! no swap); a case that would build what the hostile input asks for fails
//! there.
//!
//! The process-level bounds of `vm_server` (request nesting, line length,
//! step and memory budgets, the width bound, the snapshot store, held
//! suspensions) are the second half of the file, each against a live server.
//!
//! Where a bound is shadowed by another (a table of ten million rows is
//! refused by the JSON node budget before the row bound is read), the case
//! accepts the refusal that fires first and says which one it is.

// Rung 2 (`rung-2` in Cargo.toml): the second half runs vm_server as a
// process, and a bound at ten times takes seconds.
#![cfg(feature = "rung-2")]

use num_bigint::BigUint;
use serde_json::{json, Value as J};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use x0k_plan::assembler::{emit, AsmError, MAX_EMIT_BYTES};
use x0k_plan::codec::{
    check_value_budget, dump_data, dump_data_table, dump_full, encode_wire_value, load_data, load_full, load_table,
    read_wire_line, MAX_CODEC_DEPTH, MAX_FULL_DUMP_DEPTH, MAX_TEXT_BYTES, MAX_VALUE_NODES,
    MAX_VALUE_STRING_BYTES, MAX_WIRE_BYTES,
};
use x0k_plan::data::{
    json_to_plan_strict, plan_input, plan_to_json, DataBoundExceeded, DataError, MAX_DATA_DEPTH,
    MAX_DATA_NODES, MAX_SEQ_ITEMS,
};
use x0k_plan::datum::{plan_data_from_table, MAX_TABLE_DATA_NODES};
use x0k_plan::eval::{
    force, jet_fire_count_for, memory_spent, register_jet_law, set_jet_mode, set_memory_allowance,
    set_nat_width_limit, set_run_step_budget, set_step_allowance, EvalError, JetMode, Segment,
    DEFAULT_NAT_WIDTH_BITS, DEPTH_LIMIT,
};
use x0k_plan::protocol::DEFAULT_REQUEST_MEMORY;
use x0k_plan::seed::{load_seed, save_seed};
#[cfg(feature = "x0k-checkout")]
use x0k_plan::selfhost::{module_closure, CogCache, CogCompiler};
use x0k_plan::value::{app, law, nat_big, nat_u, pin, str_nat, val_eq, MAX_DEBUG_NODES, V};

/// The multiple every case feeds past its bound.
const PAST: usize = 10;

/// The stack a case runs on. Every walk the bounds guard is iterative or
/// bounded to a shallow depth, so this is far more than one needs and far
/// less than a native recursion ten times past any bound would take.
const STACK: usize = 512 << 10;

/// How long a case may take before it counts as hung. Every case answers
/// in seconds on an idle host; this is about eight times the slowest one
/// measured under the gate's load (233 s), so only a hang reaches it.
const HANG_GUARD: Duration = Duration::from_secs(1800);

/// Run `case` on a small stack and wait at most `ceiling` for it. A case
/// that has not answered by then has hung: the thread is left behind (it
/// cannot be stopped) and the test fails naming the bound.
fn hostile<T: Send + 'static>(bound: &str, ceiling: Duration, case: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    let started = Instant::now();
    std::thread::Builder::new()
        .name(format!("hostile {bound}"))
        .stack_size(STACK)
        .spawn(move || {
            let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(case)));
        })
        .expect("spawn a hostile case");
    match rx.recv_timeout(ceiling) {
        Ok(Ok(answer)) => {
            eprintln!("{bound}: answered in {:?}", started.elapsed());
            answer
        }
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(_) => panic!("{bound}: no answer within {ceiling:?} at {PAST}x the bound (a hang)"),
    }
}

/// A `ResourceLimit` naming `resource`, and the limit it met.
fn refused_by(result: Result<impl std::fmt::Debug, EvalError>, resource: &str) -> u64 {
    match result {
        Err(EvalError::ResourceLimit { resource: named, limit }) if named == resource => limit,
        other => panic!("expected a refusal by {resource:?}, got {:?}", other.map(|_| "a value")),
    }
}

/// `A(P(66), ("Name" a1 … aN))`: a BPLAN named-primitive call.
fn bop(name: &str, args: &[V]) -> V {
    let spine = args.iter().fold(nat_big(str_nat(name)), |spine, arg| app(spine, arg.clone()));
    app(pin(nat_u(66)), spine)
}

/// Data nested `depth` deep as JSON, `["a", ["n","0"], …]`, built without
/// recursion (`json!` would serialize `inner` again at every level).
/// Dropping it would recurse once per level, so callers forget it.
fn nested_data_json(depth: usize) -> J {
    (0..depth).fold(json!(["n", "0"]), |inner, _| J::Array(vec![json!("a"), json!(["n", "0"]), inner]))
}

/// A data value nested `depth` deep along its tail.
fn nested_data(depth: usize) -> V {
    (0..depth).fold(nat_u(0), |inner, _| app(nat_u(0), inner))
}

/// `levels` doublings of one node: each level names the one below twice, so
/// the value is `levels + 1` nodes and spells `2^levels` leaves as a tree.
fn doubling(levels: u32, leaf: V, pair: impl Fn(V, V) -> V) -> V {
    (0..levels).fold(leaf, |inner, _| pair(inner.clone(), inner))
}

/// The fewest doublings whose tree is at least `PAST` times `bound`.
fn doublings_past(bound: usize) -> u32 {
    (PAST * bound).next_power_of_two().trailing_zeros()
}

// ---------------------------------------------------------------- codec

/// `MAX_CODEC_DEPTH`: data nested ten times past it is refused on the way
/// in (the JSON budget's depth, the codec's own bound plus its framing) and
/// on the way out (the dump's walk), on a small stack both ways.
#[test]
fn max_codec_depth_refuses_ten_times_past_it() {
    hostile("MAX_CODEC_DEPTH", HANG_GUARD, || {
        let depth = PAST * (MAX_CODEC_DEPTH + 3);
        let deep = nested_data_json(depth);
        let limit = refused_by(load_data(&deep), "value JSON nesting depth");
        assert_eq!(limit as usize, MAX_CODEC_DEPTH + 3);
        std::mem::forget(deep);
        let limit = refused_by(dump_data(&nested_data(PAST * MAX_CODEC_DEPTH)), "data-dump nesting depth");
        assert_eq!(limit as usize, MAX_CODEC_DEPTH);
    });
}

/// `MAX_FULL_DUMP_DEPTH`: the full dump's own bound, both ways.
#[test]
fn max_full_dump_depth_refuses_ten_times_past_it() {
    hostile("MAX_FULL_DUMP_DEPTH", HANG_GUARD, || {
        let deep = nested_data_json(PAST * (MAX_FULL_DUMP_DEPTH + 3));
        let limit = refused_by(load_full(&deep), "value JSON nesting depth");
        assert_eq!(limit as usize, MAX_FULL_DUMP_DEPTH + 3);
        std::mem::forget(deep);
        let deep = (0..PAST * MAX_FULL_DUMP_DEPTH).fold(nat_u(0), |inner, _| app(inner, nat_u(1)));
        let limit = refused_by(dump_full(&deep), "full-dump nesting depth");
        assert_eq!(limit as usize, MAX_FULL_DUMP_DEPTH);
    });
}

/// `MAX_VALUE_NODES`: ten million JSON nodes, refused by count before any
/// PLAN node is built; and a value table of ten million rows, which the
/// node budget refuses before the row bound (`MAX_TABLE_ROWS`, a million)
/// is read: a row is at least one JSON node, so the row bound is shadowed.
#[test]
fn max_value_nodes_refuses_ten_times_past_it() {
    hostile("MAX_VALUE_NODES", HANG_GUARD, || {
        let broad = J::Array(vec![J::Null; PAST * MAX_VALUE_NODES]);
        assert_eq!(refused_by(check_value_budget(&broad), "value JSON nodes") as usize, MAX_VALUE_NODES);
        let rows = J::Array(vec![json!([]); PAST * MAX_VALUE_NODES]);
        let table = json!({"table": rows, "root": 0});
        assert_eq!(refused_by(load_table(&table), "value JSON nodes") as usize, MAX_VALUE_NODES);
        // Out: a data value of ten million nodes is refused by the dump's
        // own count (a third of the JSON budget: three JSON nodes a row),
        // as a table, which has no nesting bound to meet first.
        let list = (0..PAST * MAX_VALUE_NODES / 3).fold(nat_u(0), |tail, _| app(nat_u(1), tail));
        assert_eq!(refused_by(dump_data_table(&list), "data dump nodes") as usize, MAX_VALUE_NODES / 3);
    });
}

/// `MAX_VALUE_STRING_BYTES`: 160 MiB of strings in one value.
#[test]
fn max_value_string_bytes_refuses_ten_times_past_it() {
    hostile("MAX_VALUE_STRING_BYTES", HANG_GUARD, || {
        let text = "x".repeat(PAST * MAX_VALUE_STRING_BYTES);
        let value = json!(["n", text]);
        let limit = refused_by(load_full(&value), "value string bytes");
        assert_eq!(limit as usize, MAX_VALUE_STRING_BYTES);
    });
}

/// The nat width a dump carries (`MAX_TEXT_BYTES` of nat, twice that in
/// hex): a nat ten times wider is refused from its bit count, before its
/// hex is written; one ten times wider in hex is refused on the way in.
#[test]
fn max_nat_hex_digits_refuses_ten_times_past_it() {
    hostile("MAX_NAT_HEX_DIGITS", HANG_GUARD, || {
        let wide = nat_big(BigUint::from(1u32) << (PAST * MAX_TEXT_BYTES * 8));
        let limit = refused_by(dump_data(&wide), "nat hexadecimal width");
        assert_eq!(limit as usize, 2 * MAX_TEXT_BYTES);
        // Ten times past the hex width is past the string budget too, and
        // that budget is charged first.
        let hex = json!(["n", "f".repeat(PAST * 2 * MAX_TEXT_BYTES)]);
        let refused = load_full(&hex);
        assert!(
            matches!(refused, Err(EvalError::ResourceLimit { resource: "value string bytes" | "nat hexadecimal width", .. })),
            "{refused:?}"
        );
        // Under the string budget, past the width: the width refuses.
        let hex = json!(["n", "f".repeat(2 * MAX_TEXT_BYTES + 1)]);
        assert_eq!(refused_by(load_full(&hex), "nat hexadecimal width") as usize, 2 * MAX_TEXT_BYTES);
    });
}

/// A reader that yields `len` bytes of `x` and then a newline, counting
/// what was read from it, so a line ten times the wire bound is never held.
struct Endless {
    left: u64,
    read: u64,
}

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 {
            if buf.is_empty() {
                return Ok(0);
            }
            buf[0] = b'\n';
            self.left = u64::MAX;
            self.read += 1;
            return Ok(1);
        }
        if self.left == u64::MAX {
            return Ok(0);
        }
        let n = buf.len().min(self.left as usize);
        buf[..n].fill(b'x');
        self.left -= n as u64;
        self.read += n as u64;
        Ok(n)
    }
}

/// `MAX_WIRE_BYTES`: a line ten times the frame bound is refused having
/// read at most the bound and a little, and an answer ten times it is
/// refused without a partial write.
#[test]
fn max_wire_bytes_refuses_ten_times_past_it() {
    hostile("MAX_WIRE_BYTES", HANG_GUARD, || {
        let mut source = Endless { left: (PAST * MAX_WIRE_BYTES) as u64, read: 0 };
        let refused = read_wire_line(&mut BufReader::with_capacity(1 << 16, &mut source));
        let error = refused.expect_err("a line ten times the frame bound is refused");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{error}");
        assert!(error.to_string().contains("wire frame bytes"), "{error}");
        assert!(source.read <= (MAX_WIRE_BYTES + (2 << 16)) as u64, "read {} bytes of the line", source.read);

        let answer = J::String("x".repeat(PAST * MAX_WIRE_BYTES));
        assert_eq!(refused_by(encode_wire_value(&answer), "wire frame bytes") as usize, MAX_WIRE_BYTES);
    });
}

// ---------------------------------------------------------------- cell data

fn data_bound(result: Result<impl std::fmt::Debug, DataError>, bound: &str) {
    match result {
        Err(DataError::Bound(DataBoundExceeded { bound: named, .. })) if named == bound => {}
        other => panic!("expected a refusal by {bound}, got {other:?}"),
    }
}

/// `MAX_DATA_DEPTH`: JSON nested ten times past it is refused by both
/// encoders, and a PLAN value ten times past it by the decoder.
#[test]
fn max_data_depth_refuses_ten_times_past_it() {
    hostile("MAX_DATA_DEPTH", HANG_GUARD, || {
        let deep = (0..PAST * MAX_DATA_DEPTH).fold(J::Null, |inner, _| J::Array(vec![inner]));
        data_bound(plan_input(&deep, "a hostile input"), "MAX_DATA_DEPTH");
        data_bound(json_to_plan_strict(&deep, 0), "MAX_DATA_DEPTH");
        let deep = (0..PAST * MAX_DATA_DEPTH)
            .fold(nat_u(0), |inner, _| app(nat_u(4), app(app(nat_u(7), inner), nat_u(6))));
        data_bound(plan_to_json(&deep, 0), "MAX_DATA_DEPTH");
    });
}

/// `MAX_SEQ_ITEMS`: ten times as many items, refused by count in and out.
#[test]
fn max_seq_items_refuses_ten_times_past_it() {
    hostile("MAX_SEQ_ITEMS", HANG_GUARD, || {
        let wide = J::Array(vec![J::Null; PAST * MAX_SEQ_ITEMS]);
        data_bound(json_to_plan_strict(&wide, 0), "MAX_SEQ_ITEMS");
        drop(wide);
        let items = (0..PAST * MAX_SEQ_ITEMS).fold(nat_u(6), |tail, _| app(app(nat_u(7), nat_u(0)), tail));
        data_bound(plan_to_json(&app(nat_u(4), items), 0), "MAX_SEQ_ITEMS");
    });
}

/// `MAX_DATA_NODES`: a shared value that spells ten times as many nodes as
/// a tree, inside the depth and breadth bounds, refused by count.
#[test]
fn max_data_nodes_refuses_ten_times_past_it() {
    hostile("MAX_DATA_NODES", HANG_GUARD, || {
        let levels = doublings_past(MAX_DATA_NODES);
        assert!((levels as usize) < MAX_DATA_DEPTH);
        let shared = doubling(levels, nat_u(0), |a, b| app(nat_u(4), app(app(nat_u(7), a), app(app(nat_u(7), b), nat_u(6)))));
        data_bound(plan_to_json(&shared, 0), "MAX_DATA_NODES");
    });
}

/// `MAX_TABLE_DATA_NODES`: a value table that spells ten times as many
/// nodes, refused before it is built.
#[test]
fn max_table_data_nodes_refuses_ten_times_past_it() {
    hostile("MAX_TABLE_DATA_NODES", HANG_GUARD, || {
        let levels = doublings_past(MAX_TABLE_DATA_NODES) as usize;
        let mut rows = vec![json!(["n", "1"])];
        rows.extend((0..levels).map(|i| json!(["a", i, i])));
        let refused = plan_data_from_table(&json!({"table": rows, "root": levels})).unwrap_err();
        assert!(refused.0.contains("MAX_TABLE_DATA_NODES"), "{refused}");
    });
}

// ---------------------------------------------------------------- seeds

/// `MAX_SEED_ITEMS` (a million): a header claiming ten million items is
/// refused before anything is allocated for them, and a value of ten
/// million distinct nodes is refused by the writer.
#[test]
fn max_seed_items_refuses_ten_times_past_it() {
    hostile("MAX_SEED_ITEMS", HANG_GUARD, || {
        const MAX_SEED_ITEMS: u64 = 1_000_000; // `seed.rs`
        let mut header = Vec::new();
        for count in [0, 0, 0, 0, PAST as u64 * MAX_SEED_ITEMS] {
            header.extend_from_slice(&u64::to_le_bytes(count));
        }
        header.extend_from_slice(&[0u8; 8]);
        assert_eq!(refused_by(load_seed(&header), "seed items"), MAX_SEED_ITEMS);
        let spine = (0..PAST as u64 * MAX_SEED_ITEMS).fold(nat_u(0), |spine, _| app(spine, nat_u(1)));
        assert_eq!(refused_by(save_seed(&spine), "seed serialization items"), MAX_SEED_ITEMS);
    });
}

// ---------------------------------------------------------------- machine

/// `DEPTH_LIMIT`: an application nested ten times past it in its head is
/// refused by a resource bound, on a small stack.
#[test]
fn depth_limit_refuses_ten_times_past_it() {
    hostile("DEPTH_LIMIT", HANG_GUARD, || {
        let deep = (0..PAST as u64 * DEPTH_LIMIT).fold(nat_u(0), |head, _| app(head, nat_u(7)));
        match force(deep) {
            Err(EvalError::ResourceLimit { resource, .. }) => {
                assert!(resource.contains("depth") || resource.contains("stack"), "{resource}")
            }
            other => panic!("expected a resource refusal, got {:?}", other.map(|_| "a value")),
        }
    });
}

/// The width bound (`X0K_VM_NAT_BITS`, default 2^32 bits): every primitive
/// that grows a natural refuses one ten times past it before it allocates,
/// at the default (a 5 GiB natural asked for in one step) and at a narrow
/// bound.
#[test]
fn the_nat_width_bound_refuses_ten_times_past_it() {
    hostile("natural width (bits)", HANG_GUARD, || {
        let width = |v: V| refused_by(force(v), "natural width (bits)");
        let ten = PAST as u64 * DEFAULT_NAT_WIDTH_BITS;
        assert_eq!(width(bop("Bex", &[nat_u(ten)])), DEFAULT_NAT_WIDTH_BITS);
        assert_eq!(width(bop("Lsh", &[nat_u(1), nat_u(ten)])), DEFAULT_NAT_WIDTH_BITS);
        let narrow = 4096u64;
        set_nat_width_limit(narrow);
        let power = |bits: u64| nat_big(BigUint::from(1u32) << bits);
        let ten = PAST as u64 * narrow;
        assert_eq!(width(bop("Bex", &[nat_u(ten)])), narrow);
        assert_eq!(width(bop("Lsh", &[nat_u(1), nat_u(ten)])), narrow);
        assert_eq!(width(bop("Mul", &[power(ten / 2), power(ten / 2)])), narrow);
        assert_eq!(width(bop("Add", &[power(ten), power(ten)])), narrow);
        assert_eq!(width(bop("Inc", &[power(ten)])), narrow);
    });
}

/// `loop n = if n == 0 then 0 else loop (n - 1)`, a tail loop that costs a
/// fixed number of machine steps an iteration and builds a little each.
fn counter() -> V {
    let quote = |v: V| app(nat_u(0), v);
    let body_apply = |f: V, x: V| app(app(nat_u(0), f), x);
    let succ = pin(law(BigUint::from(2u32), nat_u(0), body_apply(nat_u(1), nat_u(2))));
    let spine = [quote(nat_u(2)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0))]
        .into_iter()
        .reduce(&body_apply)
        .expect("parts");
    let spine = body_apply(body_apply(spine, body_apply(quote(succ), nat_u(0))), nat_u(1));
    pin(law(BigUint::from(1u32), nat_u(0), body_apply(quote(pin(nat_u(0))), spine)))
}

/// What a run of `v` costs in steps and bytes built, unbounded. A value
/// is asked once: a reduction outlives its run (the memo table), so each
/// run below builds its own.
fn cost_of(v: V) -> (u64, u64) {
    set_step_allowance(u64::MAX - 1);
    set_memory_allowance(u64::MAX);
    force(v).expect("an unbounded run answers");
    let steps = (u64::MAX - 1) - x0k_plan::eval::step_allowance();
    let built = memory_spent();
    set_step_allowance(u64::MAX);
    (steps, built)
}

/// The run step budget and the step allowance a host meters requests by:
/// a run that would take ten times either is stopped at it, exactly.
#[test]
fn the_step_budgets_refuse_ten_times_past_them() {
    hostile("run step budget", HANG_GUARD, || {
        let run = || app(counter(), nat_u(1_000_000));
        let (steps, _) = cost_of(run());
        assert!(steps > 1_000_000, "{steps}");
        let budget = steps / PAST as u64;
        set_run_step_budget(budget);
        assert_eq!(refused_by(force(run()), "run step budget"), budget);
        set_run_step_budget(u64::MAX);
        set_step_allowance(budget);
        assert_eq!(refused_by(force(run()), "run step budget"), budget);
        assert_eq!(x0k_plan::eval::step_allowance(), 0, "the refused run spent the allowance, no more");
        set_step_allowance(u64::MAX);
    });
}

/// `JET_ARG_STEP_BUDGET` (a million steps an argument): a jetted call whose
/// argument takes ten times that to normalize is declined at the seam, and
/// the law answers it, in the time the law takes; nothing errs or hangs
/// that the law would not. A cheap argument still fires the jet.
///
/// The guard bounds the seam's strictness, not what a run spends: every
/// step the seam takes is charged to the run that met the call. So under a
/// run's step allowance the same call is refused at the allowance, having
/// spent it and no more. An argument costing 780,046 steps does not answer
/// under an allowance of 7,800: its work is the run's, not counted apart as
/// the jet's interior.
#[test]
fn jet_argument_work_is_bounded_by_the_guard_and_the_budget() {
    hostile("JET_ARG_STEP_BUDGET", HANG_GUARD, || {
        const JET_ARG_STEP_BUDGET: u64 = 1_000_000; // `src/eval.rs`
        fn echo(args: &[V]) -> Option<V> {
            args.first().cloned()
        }
        // `id x = x`: the law and its jet agree.
        let id = law(BigUint::from(1u32), nat_u(0x6469), nat_u(1));
        let jet = register_jet_law(&id, echo).expect("the jet registers");
        set_jet_mode(JetMode::On);
        let (per_thousand, _) = cost_of(app(counter(), nat_u(1_000)));
        let n = PAST as u64 * JET_ARG_STEP_BUDGET * 1_000 / per_thousand + 1_000;
        let (cost, _) = cost_of(app(counter(), nat_u(n)));
        assert!(cost >= PAST as u64 * JET_ARG_STEP_BUDGET, "{cost}");
        let answered = force(app(pin(id.clone()), app(counter(), nat_u(n)))).expect("the law answers");
        assert!(val_eq(&answered, &nat_u(0)));
        assert_eq!(jet_fire_count_for(&jet), 0, "the seam declined");
        let cheap = force(app(pin(id.clone()), app(counter(), nat_u(10)))).expect("the jet answers");
        assert!(val_eq(&cheap, &nat_u(0)));
        assert_eq!(jet_fire_count_for(&jet), 1, "a cheap argument fires the jet");

        // An argument a hundred times the allowance, which the guard admits.
        let allowance: u64 = 7_800;
        let n = 100 * allowance * 1_000 / per_thousand + 1_000;
        let call = || app(pin(id.clone()), app(counter(), nat_u(n)));
        let (whole, _) = cost_of(call());
        assert!(whole >= 100 * allowance && whole < JET_ARG_STEP_BUDGET, "{whole}");
        assert_eq!(jet_fire_count_for(&jet), 2, "unbudgeted, the jet fires");
        set_step_allowance(allowance);
        let segment = Segment::open();
        let refused = force(call());
        let report = segment.finish("refused").expect("the segment opened");
        let left = x0k_plan::eval::step_allowance();
        set_step_allowance(u64::MAX);
        assert_eq!(refused_by(refused, "run step budget"), allowance);
        assert_eq!(left, 0, "the refused run spent the allowance, no more");
        assert_eq!(report.counts.steps, allowance + 1, "charged the allowance and the step that met it");
        assert_eq!(report.counts.interior_steps, 0, "nothing the seam ran went uncharged");
        assert_eq!(jet_fire_count_for(&jet), 2, "the refused call never fired the jet");
        eprintln!(
            "JET_ARG_STEP_BUDGET: a call costing {whole} steps under an allowance of {allowance}: \
             refused, charged {}",
            report.counts.steps
        );
        set_jet_mode(JetMode::Off);
    });
}

/// The memory allowance: a run that would build ten times it is stopped
/// at the step that crossed it.
#[test]
fn the_memory_allowance_refuses_ten_times_past_it() {
    hostile("run memory budget", HANG_GUARD, || {
        // A list of cells, each a sum the walk reduces: what the reductions
        // build is what is metered. As many as the dump's node count takes
        // (four nodes a cell), built afresh for each walk, because a
        // reduction outlives its run.
        let list = || (0..80_000u64).fold(nat_u(0), |tail, i| app(app(nat_u(1), bop("Add", &[nat_u(i), nat_u(1)])), tail));
        let force_all = |v: V| dump_data_table(&v).map(|_| ());
        set_memory_allowance(u64::MAX);
        force_all(list()).expect("unbounded, the walk answers");
        let built = memory_spent();
        assert!(built > 0);
        let allowance = built / PAST as u64;
        set_memory_allowance(allowance);
        let refused = force_all(list());
        let over = memory_spent();
        set_memory_allowance(u64::MAX);
        // The run that crossed names what was left to it of the allowance
        // the runs share.
        assert!(refused_by(refused, "run memory budget") <= allowance);
        assert!(over >= allowance && over < 2 * allowance, "built {over} under an allowance of {allowance}");
    });
}

/// `MAX_DEBUG_NODES`: a value that spells ten times as many nodes prints
/// the bound's worth and stops.
#[test]
fn max_debug_nodes_stops_ten_times_past_it() {
    hostile("MAX_DEBUG_NODES", HANG_GUARD, || {
        let shared = doubling(doublings_past(MAX_DEBUG_NODES), nat_u(0), app);
        let text = format!("{shared:?}");
        assert!(text.ends_with('…'), "the print stopped at the bound");
        assert!(text.len() < 64 * MAX_DEBUG_NODES, "{} bytes printed", text.len());
    });
}

/// `MAX_EMIT_BYTES`: a value whose assembler text would be ten times the
/// bound is refused once the text passes it.
#[test]
fn max_emit_bytes_refuses_ten_times_past_it() {
    hostile("MAX_EMIT_BYTES", HANG_GUARD, || {
        // Each leaf writes `(0 0)` and each pair `(` ` ` `)`: past eight
        // bytes a leaf, so the bound's worth of leaves is ten times past it.
        let shared = doubling(doublings_past(MAX_EMIT_BYTES), app(nat_u(0), nat_u(0)), app);
        match emit(&shared) {
            Err(AsmError::Limit { resource: "assembler text bytes", limit }) => assert_eq!(limit, MAX_EMIT_BYTES),
            other => panic!("expected the emit bound, got {:?}", other.map(|text| text.len())),
        }
    });
}

// ---------------------------------------------------------------- vm_server

/// One `vm_server` over pipes.
struct Server {
    child: std::process::Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Server {
    fn spawn(env: &[(&str, String)]) -> Server {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vm_server"));
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("vm_server starts");
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Server { child, stdin, stdout }
    }

    fn line(&mut self, line: &str) -> J {
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .expect("vm_server takes a request");
        self.read()
    }

    fn read(&mut self) -> J {
        let mut answer = String::new();
        assert_ne!(self.stdout.read_line(&mut answer).expect("vm_server answers"), 0, "vm_server died");
        serde_json::from_str(answer.trim_end()).expect("vm_server answers JSON")
    }

    fn ask(&mut self, request: J) -> J {
        self.line(&request.to_string())
    }

    /// The server's peak resident set, in bytes.
    fn peak_rss(&self) -> u64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id())).unwrap_or_default();
        status
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))
            .and_then(|kb| kb.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .map_or(0, |kb| kb * 1024)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const ASKS: &str = "\
external mod Reaver.BPLAN {
  eq  : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  add : Nat → Nat → Nat
  lsh : Nat → Nat → Nat
}

eff Agent {
  turn : Nat -> Nat
}

type Drive =
  | Effect Nat Nat Nat
  | Value Nat

let _reify : Nat -> Nat -> Nat -> Drive
  = fn tag arg k -> Effect tag arg k

let _kroot : Nat -> Nat -> Drive
  = fn d v -> Value v
";

/// A body whose ask never arrives: a tail loop with no end, so any budget
/// is met at ten times and more.
fn spinning_body() -> String {
    format!(
        "{ASKS}\nlet spin : Nat -> Nat\n  = fix fn self n -> self n\n\n\
let prog : Nat -> Nat\n  = fn n -> req <- turn (spin n) in\n    pure req\n"
    )
}

/// A body that builds a list of `n` fresh cells and walks it twice, so what
/// it builds stays live across the first walk; each walk is a tail loop.
fn building_body() -> String {
    format!(
        "{ASKS}\ntype Cells =\n  | Nil\n  | Cell Nat Cells\n\n\
let build : Nat -> Cells\n  = fix fn self n -> if (BPLAN.eq n 0) then Nil else Cell (BPLAN.add n 1) (self (BPLAN.sub n 1))\n\n\
let last : Cells -> Nat\n  = fix fn self cells -> match cells {{\n    | Nil → 0\n    | Cell head rest → match rest {{\n      | Nil → head\n      | Cell next more → self rest\n    }}\n  }}\n\n\
let twice : Cells -> Nat\n  = fn cells -> BPLAN.add (last cells) (last cells)\n\n\
let prog : Nat -> Nat\n  = fn n -> req <- turn (twice (build n)) in\n    pure req\n"
    )
}

fn nat_table(n: u64) -> J {
    json!({"table": [["n", format!("{n:x}")]], "root": 0})
}

fn compiled(server: &mut Server, source: &str, module: &str) {
    let answer = server.ask(json!({"op": "compile", "source": source, "module": module, "entry": "prog"}));
    assert_eq!(answer["ok"], true, "{answer}");
}

/// `MAX_REQUEST_DEPTH` (8): a line nested ten times past it is refused by
/// name before it is parsed, and the server keeps serving.
#[test]
fn vm_server_refuses_a_request_nested_ten_times_past_its_bound() {
    const MAX_REQUEST_DEPTH: usize = 8; // `src/bin/vm_server.rs`
    let mut server = Server::spawn(&[("X0K_COG_CACHE", "off".into())]);
    let depth = PAST * MAX_REQUEST_DEPTH;
    let line = format!("{{\"op\":\"hello\",\"x\":{}{}}}", "[".repeat(depth), "]".repeat(depth));
    let refused = server.line(&line);
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["error"].as_str().unwrap_or("").contains("request nesting depth"), "{refused}");
    let hello = server.ask(json!({"op": "hello"}));
    assert_eq!(hello["ok"], true, "the server keeps serving: {hello}");
}

/// `MAX_WIRE_BYTES` on the server: a request line ten times the frame is
/// refused with a typed answer after reading at most the frame, and the
/// connection ends (its unread rest cannot become a request), without the
/// server holding the line.
#[test]
fn vm_server_refuses_a_line_ten_times_its_frame() {
    let mut server = Server::spawn(&[("X0K_COG_CACHE", "off".into())]);
    let mut stdin = server.stdin.try_clone_writer();
    let writer = std::thread::spawn(move || {
        let chunk = vec![b'x'; 1 << 20];
        let mut written = 0usize;
        while written < PAST * MAX_WIRE_BYTES {
            if stdin.write_all(&chunk).is_err() {
                break;
            }
            written += chunk.len();
        }
        let _ = stdin.write_all(b"\n");
        written
    });
    let started = Instant::now();
    let refused = server.read();
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["error"].as_str().unwrap_or("").contains("wire frame bytes"), "{refused}");
    let written = writer.join().expect("the writer ends when the server stops reading");
    assert!(written < PAST * MAX_WIRE_BYTES, "the server read the whole line ({written} bytes)");
    let peak = server.peak_rss();
    assert!(peak < 4 * MAX_WIRE_BYTES as u64 + (256 << 20), "vm_server peaked at {peak} bytes");
    assert!(started.elapsed() < HANG_GUARD, "{:?}", started.elapsed());
}

trait WriterClone {
    fn try_clone_writer(&mut self) -> std::fs::File;
}

impl WriterClone for ChildStdin {
    /// A second handle on the pipe, so the line can be written from a
    /// thread of its own while this one reads the answer.
    fn try_clone_writer(&mut self) -> std::fs::File {
        use std::os::fd::{AsFd, OwnedFd};
        let fd: OwnedFd = self.as_fd().try_clone_to_owned().expect("dup the pipe");
        std::fs::File::from(fd)
    }
}

/// What a request spent, from its answer.
fn spent(answer: &J, resource: &str) -> u64 {
    answer["spent"][resource].as_u64().unwrap_or_else(|| panic!("no {resource} spent in {answer}"))
}

/// The per-request step budget (`X0K_VM_REQUEST_STEPS`) and the
/// per-execution one (`limits.steps`): a body that would run without end
/// (past ten times either, and every multiple) is refused at exactly the
/// budget, in the time the budget's steps take, and the server keeps
/// serving. A finite body ten times past the run step budget is held the
/// same way in process (`the_step_budgets_refuse_ten_times_past_them`).
#[test]
fn vm_server_step_budgets_refuse_ten_times_past_them() {
    let body = spinning_body();
    let echo = format!("{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn n in\n    pure req\n");
    // Compiled first on a server with no request bound, so the bounded
    // server's compiles answer from the cog cache and the bound meets the
    // runs, not a cold compile.
    let mut warm = Server::spawn(&[]);
    compiled(&mut warm, &body, "Spin");
    compiled(&mut warm, &echo, "Echo");
    drop(warm);

    let budget = 20_000_000u64;
    let mut bounded = Server::spawn(&[("X0K_VM_REQUEST_STEPS", budget.to_string())]);
    compiled(&mut bounded, &body, "Spin");
    let started = Instant::now();
    let refused = bounded.ask(json!({"op": "start", "arg": nat_table(1)}));
    assert_eq!(
        refused["error"].as_str(),
        Some(format!("vm_server request step budget exceeded (limit={budget})").as_str()),
        "{refused}"
    );
    assert_eq!(refused["failure"]["scope"], "request", "{refused}");
    assert!(started.elapsed() < HANG_GUARD, "{:?}", started.elapsed());
    compiled(&mut bounded, &echo, "Echo");
    let small = bounded.ask(json!({"op": "start", "arg": nat_table(10)}));
    assert_eq!(small["status"], "pending", "the server keeps serving: {small}");
    drop(bounded);

    let mut server = Server::spawn(&[]);
    compiled(&mut server, &body, "Spin");
    let refused = server.ask(json!({"op": "start", "arg": nat_table(1), "limits": {"steps": budget}}));
    let failure = &refused["failure"];
    assert_eq!((failure["kind"].as_str(), failure["resource"].as_str()), (Some("budget_exhausted"), Some("steps")), "{refused}");
    assert_eq!(failure["scope"], "execution", "{refused}");
    assert_eq!((failure["budget"].as_u64(), failure["consumed"].as_u64()), (Some(budget), Some(budget)), "{refused}");
}

/// The per-execution memory budget (`limits.memory`): a body that would
/// build ten times it is refused at the step that crossed it, and the
/// server's resident set grows by what the budget allows, not by what the
/// body asked for.
#[test]
fn vm_server_memory_budget_refuses_ten_times_past_it() {
    let body = building_body();
    let n = 1_000_000u64;
    let mut free = Server::spawn(&[]);
    compiled(&mut free, &body, "Build");
    let answer = free.ask(json!({"op": "start", "arg": nat_table(n)}));
    assert_eq!(answer["status"], "pending", "{answer}");
    let built = spent(&answer, "memory");
    let free_peak = free.peak_rss();
    drop(free);

    let budget = built / PAST as u64;
    let mut server = Server::spawn(&[]);
    compiled(&mut server, &body, "Build");
    let before = server.peak_rss();
    let refused = server.ask(json!({"op": "start", "arg": nat_table(n), "limits": {"memory": budget}}));
    let failure = &refused["failure"];
    assert_eq!((failure["kind"].as_str(), failure["resource"].as_str()), (Some("budget_exhausted"), Some("memory")), "{refused}");
    assert_eq!(failure["budget"].as_u64(), Some(budget), "{refused}");
    let consumed = failure["consumed"].as_u64().expect("consumed");
    assert!(consumed >= budget && consumed < 2 * budget, "built {consumed} under {budget}");
    let peak = server.peak_rss();
    eprintln!("memory budget {budget} of {built}: peak {before} -> {peak} (unbudgeted {free_peak})");
    assert!(peak.saturating_sub(before) < (free_peak.saturating_sub(before)) / 2 + (64 << 20), "{before} -> {peak}");
    let small = server.ask(json!({"op": "start", "arg": nat_table(10)}));
    assert_eq!(small["status"], "pending", "the server keeps serving: {small}");
}

/// The width bound on the server (`X0K_VM_NAT_BITS`): a body asking for a
/// natural ten times as wide is refused by name and the server goes on.
#[test]
fn vm_server_width_bound_refuses_ten_times_past_it() {
    let bits = 4096u64;
    let body = format!("{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn (BPLAN.lsh 1 n) in\n    pure req\n");
    // The compiler builds naturals wider than a narrow bound (a source is
    // one), so the body is compiled under the default bound first and the
    // narrow server's compile answers from the cog cache.
    let mut server = Server::spawn(&[]);
    compiled(&mut server, &body, "Wide");
    let mut server = Server::spawn(&[("X0K_VM_NAT_BITS", bits.to_string())]);
    compiled(&mut server, &body, "Wide");
    let refused = server.ask(json!({"op": "start", "arg": nat_table(PAST as u64 * bits)}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["error"].as_str().unwrap_or("").contains("natural width"), "{refused}");
    let narrow = server.ask(json!({"op": "start", "arg": nat_table(bits - 1)}));
    assert_eq!(narrow["status"], "pending", "{narrow}");
    // At the default bound, a natural ten times past it (5 GiB) is refused
    // before it is allocated.
    let mut server = Server::spawn(&[]);
    compiled(&mut server, &body, "Wide");
    let started = Instant::now();
    let refused = server.ask(json!({"op": "start", "arg": nat_table(PAST as u64 * DEFAULT_NAT_WIDTH_BITS)}));
    assert!(refused["error"].as_str().unwrap_or("").contains("natural width"), "{refused}");
    assert!(started.elapsed() < HANG_GUARD, "{:?}", started.elapsed());
    assert!(server.peak_rss() < 2 << 30, "{}", server.peak_rss());
}

/// The snapshot store's byte budget (`X0K_VM_SNAPSHOTS_BUDGET`): keeping
/// ten times its worth of snapshots leaves the store within it.
#[test]
fn vm_server_snapshot_store_keeps_to_its_budget_ten_times_past_it() {
    let store = tempfile::tempdir().expect("a store");
    let body = format!("{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn n in\n    pure req\n");
    let mut probe = Server::spawn(&[("X0K_VM_SNAPSHOTS", "off".into())]);
    compiled(&mut probe, &body, "Snap");
    let pending = probe.ask(json!({"op": "start", "arg": nat_table(1)}));
    let size = probe.ask(json!({"op": "snapshot", "k": pending["k"], "inline": true}))["bytes"].as_u64().expect("bytes");
    drop(probe);

    let budget = 8 * size;
    let mut server = Server::spawn(&[
        ("X0K_VM_SNAPSHOTS", store.path().display().to_string()),
        ("X0K_VM_SNAPSHOTS_BUDGET", budget.to_string()),
    ]);
    compiled(&mut server, &body, "Snap");
    let mut kept = 0u64;
    let mut n = 1u64;
    while kept < PAST as u64 * budget {
        let pending = server.ask(json!({"op": "start", "arg": nat_table(n)}));
        let taken = server.ask(json!({"op": "snapshot", "k": pending["k"]}));
        assert_eq!(taken["stored"], true, "{taken}");
        kept += taken["bytes"].as_u64().unwrap_or(size);
        server.ask(json!({"op": "release", "k": pending["k"]}));
        n += 1;
    }
    let held: u64 = std::fs::read_dir(store.path())
        .expect("the store")
        .map(|entry| entry.expect("an entry").metadata().expect("its size").len())
        .sum();
    assert!(held <= budget, "{held} bytes held under a budget of {budget}, after keeping {kept}");
}

/// The held suspensions bound (`HANDLES_HELD`, 2^16): a client that starts
/// ten times as many runs and resumes none is refused by name past the
/// bound, and a resume of a held one still answers.
#[test]
fn vm_server_held_suspensions_refuse_ten_times_past_them() {
    const HANDLES_HELD: usize = 1 << 16; // `src/bin/vm_server.rs`
    let body = format!("{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn n in\n    pure req\n");
    let mut server = Server::spawn(&[("X0K_VM_SNAPSHOTS", "off".into())]);
    compiled(&mut server, &body, "Held");
    let started = Instant::now();
    let requests = PAST * HANDLES_HELD;
    let mut stdin = server.stdin.try_clone_writer();
    let writer = std::thread::spawn(move || {
        let mut out = std::io::BufWriter::new(&mut stdin);
        for _ in 0..requests {
            out.write_all(b"{\"op\":\"start\",\"arg\":{\"table\":[[\"n\",\"7\"]],\"root\":0}}\n").expect("a request");
        }
        out.flush().expect("the requests");
    });
    let (mut held, mut refused) = (0usize, 0usize);
    let mut first = J::Null;
    for _ in 0..requests {
        let answer = server.read();
        if answer["status"] == "pending" {
            if held == 0 {
                first = answer["k"].clone();
            }
            held += 1;
        } else {
            assert!(answer["error"].as_str().unwrap_or("").contains("held continuation handles"), "{answer}");
            refused += 1;
        }
    }
    writer.join().expect("the writer");
    assert_eq!((held, refused), (HANDLES_HELD, requests - HANDLES_HELD));
    let done = server.ask(json!({"op": "resume", "k": first, "result": nat_table(3)}));
    assert_eq!(done["status"], "done", "{done}");
    assert!(started.elapsed() < HANG_GUARD, "{:?}", started.elapsed());
    eprintln!("{requests} starts in {:?}, peak {} bytes", started.elapsed(), server.peak_rss());
}

// ------------------------------------------------- the request memory bound

/// A body whose ask is `depth` additions nested in one another, as source
/// text: `BPLAN.add 1 (BPLAN.add 1 (… n …))`. The compiler's live memory
/// grows with the square of the depth: unbounded, 12,000 deep compiles at
/// a 14.2 GB peak having built 31.9 GB (measured on arca).
fn nested_source(depth: usize) -> String {
    format!(
        "{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn ({}n{}) in\n    pure req\n",
        "BPLAN.add 1 (".repeat(depth),
        ")".repeat(depth)
    )
}

fn echo_body() -> String {
    format!("{ASKS}\nlet prog : Nat -> Nat\n  = fn n -> req <- turn n in\n    pure req\n")
}

/// A refusal by the request's memory bound, and what it consumed.
fn refused_by_request_memory(answer: &J, bound: u64) -> u64 {
    let failure = &answer["failure"];
    assert_eq!(
        (failure["kind"].as_str(), failure["resource"].as_str(), failure["scope"].as_str()),
        (Some("budget_exhausted"), Some("memory"), Some("request")),
        "{answer}"
    );
    assert_eq!((failure["budget"].as_u64(), &failure["resumable"]), (Some(bound), &json!(false)), "{answer}");
    assert_eq!(answer["error"], format!("vm_server request memory budget exceeded (limit={bound} bytes)"));
    failure["consumed"].as_u64().expect("consumed")
}

/// The per-request memory bound (`X0K_VM_REQUEST_MEMORY`) on a compile: a
/// source nested 12,000 deep is refused by name once it has built the
/// bound, in a fraction of its compile, with the server's resident set far
/// under the suite's cap, and the server keeps serving. The bound is set
/// here as an operator serving untrusted sources sets it: the source builds
/// less than an ordinary large compile does, so the default admits it
/// (`vm-server.md`, "The request memory bound"). The cog cache is off, so
/// the compile is cold; a cache that held it would charge its whole count.
#[test]
fn vm_server_request_memory_refuses_a_source_nested_12000_deep() {
    let bound: u64 = 1 << 33;
    let mut server =
        Server::spawn(&[("X0K_COG_CACHE", "off".into()), ("X0K_VM_REQUEST_MEMORY", bound.to_string())]);
    let hello = server.ask(json!({"op": "hello"}));
    assert_eq!(hello["limits"]["request_memory"].as_u64(), Some(bound), "{hello}");
    let before = server.peak_rss();
    let started = Instant::now();
    let refused =
        server.ask(json!({"op": "compile", "source": nested_source(12_000), "module": "Deep", "entry": "prog"}));
    let elapsed = started.elapsed();
    let consumed = refused_by_request_memory(&refused, bound);
    assert!(consumed >= bound && consumed < bound + (64 << 20), "built {consumed} under {bound}");
    let peak = server.peak_rss();
    eprintln!("12,000 deep under {bound}: refused in {elapsed:?}, peak {before} -> {peak}");
    assert!(peak < 4 << 30, "vm_server peaked at {peak} bytes");
    assert!(elapsed < HANG_GUARD, "{elapsed:?}");
    let answer = server.ask(json!({"op": "compile", "source": echo_body(), "module": "Echo", "entry": "prog"}));
    assert_eq!(answer["ok"], true, "the server keeps serving: {answer}");
}

/// Under the default bound an ordinary compile answers as it did, and it
/// counts the same bytes cold, from the cog cache, and from the server's
/// own memo: what a compile is charged, and whether a bound refuses it, does
/// not depend on what either held. A compile's own `limits.memory` lowers
/// the server's bound for it, and one byte under its count refuses it on
/// every path.
#[test]
fn vm_server_a_compile_counts_alike_cold_and_warm_under_the_default() {
    let cache = tempfile::tempdir().expect("cache directory");
    let cached = || [("X0K_COG_CACHE", cache.path().display().to_string())];
    let ask = json!({"op": "compile", "source": building_body(), "module": "Counted", "entry": "prog"});
    let bounded = |limit: u64| {
        let mut ask = ask.clone();
        ask["limits"] = json!({"memory": limit});
        ask
    };

    let mut cold = Server::spawn(&cached());
    let hello = cold.ask(json!({"op": "hello"}));
    assert_eq!(hello["limits"]["request_memory"].as_u64(), Some(DEFAULT_REQUEST_MEMORY), "{hello}");
    assert_eq!(hello["limits"]["compile"], json!(["steps", "memory"]), "{hello}");
    let first = cold.ask(ask.clone());
    assert_eq!(first["ok"], true, "{first}");
    let built = spent(&first, "memory");
    assert!(built > 0 && built < DEFAULT_REQUEST_MEMORY, "{built}");
    assert_eq!(spent(&cold.ask(ask.clone()), "memory"), built, "the memo charges the compile");
    let refused = cold.ask(bounded(built - 1));
    assert!(refused_by_request_memory(&refused, built - 1) >= built - 1);
    drop(cold);

    let mut warm = Server::spawn(&cached());
    let refused = warm.ask(bounded(built - 1));
    assert_eq!(refused_by_request_memory(&refused, built - 1), built, "a hit charges the whole count at once");
    let hit = warm.ask(bounded(built));
    assert_eq!((spent(&hit, "memory"), &hit["program"]), (built, &first["program"]), "the cog cache: {hit}");
    // A limit past the server's is the server's.
    let refused = Server::spawn(&[cached()[0].clone(), ("X0K_VM_REQUEST_MEMORY", (built - 1).to_string())])
        .ask(bounded(built + 1));
    refused_by_request_memory(&refused, built - 1);
    drop(warm);

    let mut uncached = Server::spawn(&[("X0K_COG_CACHE", "off".into())]);
    let refused = uncached.ask(bounded(built - 1));
    refused_by_request_memory(&refused, built - 1);
    assert_eq!(spent(&uncached.ask(ask), "memory"), built, "no cache at all");
}

/// The pinned cogs compile under the per-request memory default: every
/// `(module, entry)` in servitor's `COGS-MANIFEST.json`, compiled as
/// `vm_server` compiles a source no pin covers (its closure from this
/// checkout, the shared cog cache, whose hits charge what their compile
/// built), answers its pinned bytes inside the default, with room to grow.
/// Servitor's cogs are x0k's, so the published repository runs without this
/// (`x0k-checkout` in Cargo.toml).
#[cfg(feature = "x0k-checkout")]
#[test]
fn the_pinned_cogs_compile_under_the_request_memory_default() {
    use sha2::Digest as _;
    let repo = x0k_plan::selfhost::source_root()
        .to_path_buf();
    let servitor = repo.join("substrate/cells/servitor");
    let manifest: J =
        serde_json::from_slice(&std::fs::read(servitor.join("kernel/COGS-MANIFEST.json")).expect("the manifest"))
            .expect("manifest JSON");
    let hash = |bytes: &[u8]| match manifest["hash_alg"].as_str().unwrap_or("sha256") {
        "blake3" => blake3::hash(bytes).to_hex().to_string(),
        _ => format!("{:x}", sha2::Sha256::digest(bytes)),
    };
    let seed = std::fs::read(repo.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("the seed");
    let mut compiler = CogCompiler::new(seed, CogCache::shared());
    let entries = manifest["entries"].as_array().expect("entries");
    let mut largest = 0;
    for pinned in entries {
        let text = |field: &str| pinned[field].as_str().unwrap_or_else(|| panic!("{field} in {pinned}"));
        let (module, entry) = (text("module"), text("entry"));
        // A composed cog compiles its prefix files, each and a newline, before its source.
        let mut source = String::new();
        for part in pinned["prefix"].as_array().into_iter().flatten() {
            let part = part.as_str().expect("a prefix names a file");
            source.push_str(&std::fs::read_to_string(servitor.join(part)).expect("the cog's prefix"));
            source.push('\n');
        }
        source.push_str(&std::fs::read_to_string(servitor.join(text("source"))).expect("the cog's source"));
        let closure = module_closure(&source, module, &repo).expect("its closure");
        let uses: Vec<(&str, &str)> =
            closure.iter().map(|used| (used.name.as_str(), used.source.as_str())).collect();
        set_memory_allowance(DEFAULT_REQUEST_MEMORY);
        let compiled = compiler.entries_in_set(&source, module, &[entry], &uses);
        let built = memory_spent();
        set_memory_allowance(u64::MAX);
        let compiled = compiled.unwrap_or_else(|error| panic!("{module}.{entry} under the default: {error}"));
        assert_eq!(hash(&compiled[entry].dump), text("seed_hash"), "{module}.{entry} answers its pin");
        eprintln!("{module}.{entry}: {built} bytes built");
        largest = largest.max(built);
    }
    x0k_plan::eval::clear_jets();
    eprintln!("{} cogs, the largest {largest} bytes built, of a default {DEFAULT_REQUEST_MEMORY}", entries.len());
    assert!(!entries.is_empty(), "the manifest names no cogs");
    assert!(largest > 0 && largest <= DEFAULT_REQUEST_MEMORY / 2, "{largest} of {DEFAULT_REQUEST_MEMORY}");
}
