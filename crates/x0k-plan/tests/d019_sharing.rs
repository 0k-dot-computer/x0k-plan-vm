//! D-019 attribution: is an unevaluated redex re-evaluated once per reference?
//!
//! `SPEC.txt` reduces by in-place graph mutation (`o#x`); this machine returns
//! new values without updating the node. If that is the mechanism, a redex
//! referenced from k places is evaluated k times, and under recursion that
//! compounds — which is the exponential D-019 measured.
//!
//! The probe uses a JET as the counter. A jet fires once per evaluation of
//! the law it replaces, so `double(x) = Add x x` applied to an unevaluated
//! `nat_byte_len(255)` answers the question directly: one firing means the
//! result was shared, two means it was recomputed.

use num_bigint::BigUint;
use x0k_plan::assembler::load_module;
use x0k_plan::eval::{apply, clear_jets, force, jet_fire_count, set_jet_mode, JetMode};
use x0k_plan::value::{app, law, nat_big, nat_str, pin, str_nat, Val, V};

fn quote(v: V) -> V {
    app(nat_big(BigUint::ZERO), v)
}
fn body_apply(f: V, x: V) -> V {
    app(app(nat_big(BigUint::ZERO), f), x)
}

#[test]
#[ignore = "diagnostic"]
fn shared_redex_evaluation_count() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let env = load_module(
        &std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
            .unwrap(),
    )
    .unwrap();
    clear_jets();
    let reg = x0k_plan::jets::register_for_module(&env);
    assert!(reg.missing.is_empty(), "jet must bind: {reg:?}");
    set_jet_mode(JetMode::On);

    // double(x) = Add x x — one argument, referenced TWICE in the body.
    let add = nat_big(str_nat("Add"));
    let spine = body_apply(
        body_apply(quote(add), nat_big(BigUint::from(1u32))),
        nat_big(BigUint::from(1u32)),
    );
    let body = body_apply(quote(pin(nat_big(BigUint::from(66u32)))), spine);
    let double = pin(law(BigUint::from(1u32), nat_big(BigUint::ZERO), body));

    // An UNEVALUATED redex whose law is jetted: nat_byte_len(255) = 1.
    let jetted = pin(env.get("Compiler_nat_byte_len").unwrap().clone());
    let redex = app(jetted, nat_big(BigUint::from(255u32)));

    let before = jet_fire_count();
    let out = force(apply(double, redex).unwrap()).unwrap();
    let fires = jet_fire_count() - before;

    let got = match &*out {
        Val::Nat(n) => n.clone(),
        other => panic!("expected a nat, got {other:?}"),
    };
    // CONTROL: the answer must be right, or the probe is measuring a broken
    // computation rather than a sharing property.
    assert_eq!(got, BigUint::from(2u32), "double(nat_byte_len(255)) must be 2");

    eprintln!("SHARED-REDEX jet fires = {fires} (1 = shared, 2 = recomputed)");
    let _ = nat_str(&BigUint::ZERO);
}

/// Same shape, three references, to tell "recomputed per reference" from
/// "computed twice for some other reason".
#[test]
#[ignore = "diagnostic"]
fn three_references() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let env = load_module(
        &std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
            .unwrap(),
    )
    .unwrap();
    clear_jets();
    x0k_plan::jets::register_for_module(&env);
    set_jet_mode(JetMode::On);

    // triple(x) = Add (Add x x) x
    let add = || nat_big(str_nat("Add"));
    let r = || nat_big(BigUint::from(1u32));
    let bplan = || quote(pin(nat_big(BigUint::from(66u32))));
    let inner = body_apply(bplan(), body_apply(body_apply(quote(add()), r()), r()));
    let outer = body_apply(bplan(), body_apply(body_apply(quote(add()), inner), r()));
    let triple = pin(law(BigUint::from(1u32), nat_big(BigUint::ZERO), outer));

    let jetted = pin(env.get("Compiler_nat_byte_len").unwrap().clone());
    let redex = app(jetted, nat_big(BigUint::from(255u32)));

    let before = jet_fire_count();
    let out = force(apply(triple, redex).unwrap()).unwrap();
    let fires = jet_fire_count() - before;
    let got = match &*out {
        Val::Nat(n) => n.clone(),
        other => panic!("expected a nat, got {other:?}"),
    };
    assert_eq!(got, BigUint::from(3u32));
    eprintln!("THREE-REF jet fires = {fires} (1 = shared, 3 = recomputed per reference)");
}
