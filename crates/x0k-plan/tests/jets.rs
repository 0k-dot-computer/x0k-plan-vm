//! Jet-layer gate: a jet must change nothing (results identical jetted vs
//! jetless), canary mode must catch a lying jet, and a green run must
//! prove the jet actually fired. The demonstration law is hand-built —
//! `double(x) = x + x` via a BPLAN `Add` spine — so the test owns its
//! content identity end to end.

use num_bigint::BigUint;
use x0k_plan::eval::{clear_jets, force, jet_fire_count, register_jet, set_jet_mode, JetMode};
use x0k_plan::seed::compute_pin_id;
use x0k_plan::value::{app, get_nat, law, nat_big, nat_u, pin, str_nat, val_eq, V};

/// `(0 x)` — quote in the law-body language.
fn quote(v: V) -> V {
    app(nat_u(0), v)
}

/// `(0 f x)` — apply in the law-body language.
fn body_apply(f: V, x: V) -> V {
    app(app(nat_u(0), f), x)
}

/// `double = P(L(1, 0, (0 q(P(66)) (0 (0 q("Add") 1) 1))))` —
/// body builds the BPLAN spine `("Add" x x)` and dispatches it via P(66).
fn double_law_pin() -> V {
    let add = nat_big(str_nat("Add"));
    let arg = nat_u(1); // de Bruijn: the single argument
    let spine = body_apply(body_apply(quote(add), arg.clone()), arg);
    let body = body_apply(quote(pin(nat_u(66))), spine);
    pin(law(BigUint::from(1u32), nat_u(0), body))
}

#[test]
fn jet_parity_and_canary() {
    clear_jets();
    let d = double_law_pin();

    // Jetless baseline: the interpreted body works.
    let jetless = force(app(d.clone(), nat_u(21))).unwrap();
    assert!(val_eq(&jetless, &nat_u(42)));

    // A correct jet fires and agrees, in both On and Canary modes.
    let id = compute_pin_id(&d).unwrap();
    register_jet(id.clone(), |e| Some(nat_big(get_nat(&e[0]) * 2u32)));
    for mode in [JetMode::On, JetMode::Canary] {
        set_jet_mode(mode);
        let before = jet_fire_count();
        let jetted = force(app(d.clone(), nat_u(21))).unwrap();
        assert!(val_eq(&jetted, &jetless), "jetted result differs");
        assert!(jet_fire_count() > before, "jet did not fire");
    }

    // A recompiled/different law (different content hash) never matches:
    // change the law's name nat and the jet stops firing — fail-safe.
    let renamed = pin(law(
        BigUint::from(1u32),
        nat_u(7),
        match &*d {
            x0k_plan::value::Val::Pin { inner, .. } => match &**inner {
                x0k_plan::value::Val::Law { body, .. } => body.clone(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        },
    ));
    set_jet_mode(JetMode::On);
    let before = jet_fire_count();
    let renamed_out = force(app(renamed, nat_u(21))).unwrap();
    assert!(val_eq(&renamed_out, &nat_u(42)));
    assert_eq!(jet_fire_count(), before, "jet fired on a different law");

    // A lying jet is caught by canary — which is why gates run canary.
    register_jet(id, |e| Some(nat_big(get_nat(&e[0]) * 2u32 + 1u32)));
    set_jet_mode(JetMode::Canary);
    let caught = force(app(d.clone(), nat_u(21)));
    assert!(caught.is_err(), "canary let a lying jet through");
    assert!(caught.unwrap_err().to_string().contains("JET DIVERGENCE"));
    clear_jets();
}

#[test]
fn jet_perf_delta_report() {
    clear_jets();
    let d = double_law_pin();
    let n = 20_000u64;

    let t0 = std::time::Instant::now();
    for i in 0..n {
        force(app(d.clone(), nat_u(i))).unwrap();
    }
    let jetless = t0.elapsed();

    let id = compute_pin_id(&d).unwrap();
    register_jet(id, |e| Some(nat_big(get_nat(&e[0]) * 2u32)));
    set_jet_mode(JetMode::On);
    let t1 = std::time::Instant::now();
    for i in 0..n {
        force(app(d.clone(), nat_u(i))).unwrap();
    }
    let jetted = t1.elapsed();

    // Report, don't assert a direction: current dispatch hashes the pin's
    // seed bytes per firing, so tiny laws can be slower jetted — the
    // honest finding that real jet targets need precomputed identities.
    println!(
        "jet perf delta (double x{n}): jetless {jetless:?} vs jetted {jetted:?} ({} fires)",
        jet_fire_count()
    );
    assert!(jet_fire_count() >= n);
    clear_jets();
}
