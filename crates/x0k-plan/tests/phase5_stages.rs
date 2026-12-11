//! Stage-by-stage timing of the gallowglass compiler on our evaluator.
//!
//! Distinguishes "slow but progressing" from "not terminating". Our TCO means
//! a non-terminating tail loop shows up as 100% CPU with flat RSS — the same
//! signature as a long computation — so per-stage timings with a bounded
//! source are how the two get told apart.

use num_bigint::BigUint;
use x0k_plan::assembler::load_module;
use x0k_plan::codec::decode_ctor;
use x0k_plan::eval::{apply, force, set_jet_mode, clear_jets, JetMode};
use x0k_plan::selfhost::encode_bytes;
use x0k_plan::value::{nat_big, pin, Val, V};

#[test]
#[ignore = "diagnostic"]
fn stages() {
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

    let src = std::env::var("X0K_SRC").unwrap_or_else(|_| "let main : Nat = 5\n".to_string());
    eprintln!("source {} bytes", src.len());
    let b = encode_bytes(&env, &src).unwrap();
    let g = |n: &str| pin(env.get(n).unwrap_or_else(|| panic!("{n} absent")).clone());
    let ap = |f: V, xs: Vec<V>| {
        let mut a = Ok(f);
        for x in xs {
            a = a.and_then(|g| apply(g, x));
        }
        a.unwrap()
    };
    let n = |v: u64| nat_big(BigUint::from(v));

    let t = std::time::Instant::now();
    let toks = ap(g("Compiler_lex"), vec![b.clone(), n(0), n(1), n(1)]);
    // Walk the whole list: laziness would otherwise hide the cost in a WHNF.
    let mut cur = toks.clone();
    let mut count = 0usize;
    loop {
        let f = force(cur.clone()).unwrap();
        if matches!(&*f, Val::Nat(z) if z == &BigUint::ZERO) {
            break;
        }
        let Ok((_, args)) = decode_ctor(&f) else { break };
        if args.len() != 2 {
            break;
        }
        count += 1;
        if count <= 20 || count.is_multiple_of(100) {
            eprintln!("  token {count} at {:?}", t.elapsed());
        }
        cur = args[1].clone();
        if count > 100_000 {
            eprintln!("  over 100k tokens, stopping");
            break;
        }
    }
    eprintln!("lex: {count} tokens in {:?}", t.elapsed());

    let t = std::time::Instant::now();
    let rt = force(ap(g("Compiler_collect_record_types"), vec![toks.clone()])).unwrap();
    eprintln!(
        "collect_record_types: {:?} in {:?}",
        decode_ctor(&rt).map(|(t, a)| (t, a.len())),
        t.elapsed()
    );

    let t = std::time::Instant::now();
    let prog = force(ap(
        g("Compiler_parse_program"),
        vec![rt.clone(), toks.clone()],
    ))
    .unwrap();
    eprintln!(
        "parse_program: {:?} in {:?}",
        decode_ctor(&prog).map(|(t, a)| (t, a.len())),
        t.elapsed()
    );
}
