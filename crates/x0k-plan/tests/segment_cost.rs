//! A reduction segment's cost is deterministic under a fixed machine
//! configuration (`graded-introspection` §4; `gallowglass-substrate`, engine
//! policy): the same segment takes the same steps cold and after any history
//! on the same thread, because no sharing carries into or out of it and a
//! nested run never touches its sharing.
//!
//! The probe is a thunk that costs hundreds of steps interpreted —
//! `nat_byte_len` of a 500-byte natural — so a table that leaked it across a
//! boundary would show up as a cheaper second run.

use num_bigint::BigUint;
use x0k_plan::assembler::{load_module, Env};
use x0k_plan::eval::{
    apply, clear_jets, force, jet_fire_count, register_jet_law, segment_steps, set_jet_args, set_jet_mode,
    JetArg, JetMode, Segment, SegmentCounts, SegmentLabel, TRACE_ROWS_PER_SEGMENT,
};
use x0k_plan::jets::COMPILER_JETS;
use x0k_plan::value::{app, nat_big, nat_u, pin, str_nat, Val, V};

fn compiler_env() -> Env {
    let path = x0k_plan::selfhost::source_root()
        .join("third-party")
        .join("gallowglass/compiler/dist/Compiler.plan");
    load_module(&std::fs::read_to_string(path).expect("Compiler.plan")).expect("load")
}

fn law_of(env: &Env, name: &str) -> V {
    pin(env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone())
}

/// `nat_byte_len(2^4000)`, unevaluated.
fn costly(env: &Env) -> V {
    app(law_of(env, "Compiler_nat_byte_len"), nat_big(BigUint::from(1u32) << 4000u32))
}

/// Steps `run` charges inside one fresh segment.
fn in_segment(run: impl FnOnce()) -> u64 {
    let _segment = Segment::open();
    let before = segment_steps();
    run();
    segment_steps() - before
}

#[test]
fn a_segment_costs_the_same_cold_and_after_any_history() {
    clear_jets();
    let env = compiler_env();
    let thunk = costly(&env);
    let walk = || {
        force(thunk.clone()).expect("forces");
        force(thunk.clone()).expect("forces again");
    };

    let cold = in_segment(walk);
    let once = in_segment(|| {
        force(thunk.clone()).expect("forces");
    });
    assert!(once > 64, "the probe is worth remembering: {once} steps");
    assert!(cold < 2 * once, "a segment shares within itself: {cold} vs twice {once}");

    // History: the same node forced outside any segment, in other segments,
    // inside a load, and around a nested segment.
    force(thunk.clone()).expect("unscoped");
    in_segment(walk);
    {
        let _load = Segment::loading();
        force(thunk.clone()).expect("loading");
    }
    {
        let _outer = Segment::open();
        force(thunk.clone()).expect("in the opener");
        in_segment(walk);
        force(thunk.clone()).expect("in the opener again");
    }

    assert_eq!(in_segment(walk), cold, "the same segment, after history, costs the same");
}

#[test]
fn a_load_charges_no_segment() {
    clear_jets();
    let env = compiler_env();
    let thunk = costly(&env);
    let _segment = Segment::open();
    let before = segment_steps();
    {
        let _load = Segment::loading();
        force(thunk.clone()).expect("loads");
    }
    assert_eq!(segment_steps(), before, "a load is charged to no segment");
}

/// Jets on, with only `lte` registered so the argument stays interpreted.
/// The seam normalizes `thunk` in a run of its own, charged to the segment
/// as the law's own forcing of it would be. What it forces is shared with
/// the machine for the rest of the segment and no further, so the segment
/// costs the same every time it runs.
#[test]
fn the_jet_seam_shares_within_the_segment_and_no_further() {
    clear_jets();
    let env = compiler_env();
    let (name, jet) = COMPILER_JETS
        .iter()
        .find(|(name, _)| *name == "Compiler_lte")
        .expect("lte has a jet");
    register_jet_law(env.get(*name).expect("lte is bound"), *jet).expect("registers");
    set_jet_mode(JetMode::On);

    let thunk = costly(&env);
    let lte = || {
        let partial = apply(law_of(&env, "Compiler_lte"), thunk.clone()).expect("applies");
        force(apply(partial, nat_big(BigUint::from(1000u32))).expect("applies")).expect("forces");
    };
    let seam_then_machine = || {
        lte();
        force(thunk.clone()).expect("forces");
    };
    let seam_alone = in_segment(lte);
    let machine_alone = in_segment(|| {
        force(thunk.clone()).expect("forces");
    });
    let first = in_segment(seam_then_machine);
    let again = in_segment(seam_then_machine);
    let fires = jet_fire_count();
    clear_jets();

    assert!(fires >= 3, "the jet fired: {fires}");
    assert!(
        seam_alone >= machine_alone,
        "normalizing the argument is charged to the segment, as forcing it is: \
         {seam_alone} vs {machine_alone}"
    );
    assert!(
        first < seam_alone + machine_alone,
        "the machine is handed what the seam forced: {first} vs {seam_alone} + {machine_alone}"
    );
    assert_eq!(again, first, "and nothing past the segment: the same segment costs the same");
}

thread_local! {
    /// The first argument `lte_noting_its_first` was handed, held weakly.
    static NOTED: std::cell::RefCell<Option<std::rc::Weak<Val>>> = const { std::cell::RefCell::new(None) };
}

/// `lte`'s jet, noting the first argument it was handed: the weak head the
/// machine evaluated for it.
fn lte_noting_its_first(args: &[V]) -> Option<V> {
    NOTED.with(|noted| *noted.borrow_mut() = args.first().map(std::rc::Rc::downgrade));
    let (_, lte) = COMPILER_JETS.iter().find(|(name, _)| *name == "Compiler_lte")?;
    lte(args)
}

/// An argument a jet always forces is evaluated by the machine, and its
/// weak head is remembered against the cell it came from, for later reads.
/// Once that cell has died and the segment that forced it has closed, the
/// weak head is let go: what a segment's reads forced does not outlive both.
#[test]
fn a_closed_segment_keeps_no_weak_head_of_a_dead_cell() {
    clear_jets();
    let env = compiler_env();
    let id = register_jet_law(env.get("Compiler_lte").expect("lte is bound"), lte_noting_its_first).expect("registers");
    set_jet_args(&id, &[JetArg::Forced, JetArg::Forced]);
    set_jet_mode(JetMode::On);
    {
        let _segment = Segment::open();
        let partial = apply(law_of(&env, "Compiler_lte"), costly(&env)).expect("applies");
        force(apply(partial, nat_big(BigUint::from(1000u32))).expect("applies")).expect("forces");
    }
    let fires = jet_fire_count();
    clear_jets();
    let noted = NOTED.with(|noted| noted.borrow_mut().take()).expect("the jet was handed the weak head");
    assert!(fires >= 1, "the jet fired: {fires}");
    assert!(noted.upgrade().is_none(), "the cell died and its segment closed, so its weak head is let go");
}

/// Everything a segment counts, from a fresh segment around `run`.
fn counted(run: impl FnOnce()) -> SegmentCounts {
    let segment = Segment::open_as(SegmentLabel { host: "segment_cost", ..SegmentLabel::default() });
    run();
    segment.finish("ok").expect("a segment reports").counts
}

/// The `vm_segment` row's counts are as deterministic as its steps: the
/// same segment reports the same counts cold and after history, and its
/// steps are the ones `segment_steps` charged.
#[test]
fn a_segment_reports_the_same_counts_cold_and_after_any_history() {
    clear_jets();
    let env = compiler_env();
    let thunk = costly(&env);
    let walk = || {
        force(thunk.clone()).expect("forces");
        force(thunk.clone()).expect("forces again");
    };
    let before = segment_steps();
    let cold = counted(walk);
    assert_eq!(cold.steps, segment_steps() - before, "the row's steps are the charged steps");
    assert!(cold.memo_hits >= 1, "the second force is answered by the table: {cold:?}");
    assert!(cold.memo_inserts >= 1 && cold.memo_misses >= cold.memo_inserts, "{cold:?}");
    assert!(cold.law_calls > 0, "{cold:?}");
    assert_eq!((cold.jet_fires, cold.interior_steps, cold.traces), (0, 0, 0), "{cold:?}");

    force(thunk.clone()).expect("unscoped");
    {
        let _outer = Segment::open();
        force(thunk.clone()).expect("in the opener");
        counted(walk);
    }
    assert_eq!(counted(walk), cold, "the same segment, after history, counts the same");
}

/// `Trace(message, value)` through BPLAN op 66, unevaluated.
fn traced(message: &str, value: u64) -> V {
    let named = app(app(nat_big(str_nat("Trace")), nat_big(str_nat(message))), nat_u(value));
    app(pin(nat_u(66)), named)
}

/// `Trace` answers its second argument, whether or not a row is written,
/// and every call is counted; rows stop at the per-segment allowance.
#[test]
fn trace_is_counted_and_leaves_the_answer_alone() {
    clear_jets();
    let segment = Segment::open_as(SegmentLabel { host: "segment_cost", ..SegmentLabel::default() });
    for i in 0..100 {
        let answer = force(traced(&format!("trace {i}"), i)).expect("forces");
        assert_eq!(x0k_plan::value::get_nat(&answer), i.into(), "Trace answers its second argument");
    }
    let report = segment.finish("ok").expect("a segment reports");
    assert_eq!(report.counts.traces, 100);
    assert!(report.trace_rows <= TRACE_ROWS_PER_SEGMENT, "{}", report.trace_rows);
    assert_eq!(report.outcome, "ok");
    assert_eq!(report.label.host, "segment_cost");
}

/// A segment's report names the machine configuration its counts hold
/// under: the evaluator build, the jet registry and the jet mode.
#[test]
fn a_segment_names_its_machine_configuration() {
    clear_jets();
    let report = Segment::open().finish("ok").expect("reports");
    assert_eq!(report.configuration.jet_mode, JetMode::Off);
    assert_eq!(report.configuration.jets, 0);
    assert_eq!(report.configuration.build.len(), 64, "the build is a BLAKE3 digest");
    let empty = report.configuration.jet_registry.clone();

    let env = compiler_env();
    let (name, jet) = COMPILER_JETS.iter().find(|(name, _)| *name == "Compiler_lte").expect("lte");
    register_jet_law(env.get(*name).expect("lte is bound"), *jet).expect("registers");
    set_jet_mode(JetMode::On);
    let jetted = Segment::open().finish("ok").expect("reports").configuration;
    clear_jets();
    assert_eq!((jetted.jets, jetted.jet_mode), (1, JetMode::On));
    assert_ne!(jetted.jet_registry, empty, "a registered jet changes the registry's identity");
}
