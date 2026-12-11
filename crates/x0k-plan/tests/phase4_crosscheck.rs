use x0k_plan::assembler::{emit, load_module};

#[test]
#[ignore = "measurement"]
fn reemit_size() {
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let src = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap();
    eprintln!("original: {} bytes", src.len());
    let env = load_module(&src).unwrap();
    // Emit a few individually first — a whole-module emit could blow up,
    // because compileExpr inlines each resolved global by value.
    let mut names: Vec<&String> = env.keys().collect();
    names.sort();
    for n in ["Compiler_Ok", "Compiler_nat_byte_len", "Compiler_lex", "Compiler_main"] {
        let t = std::time::Instant::now();
        match emit(env.get(n).unwrap()) {
            Ok(s) => eprintln!("{n}: {} bytes in {:?}", s.len(), t.elapsed()),
            Err(e) => eprintln!("{n}: emit failed: {e}"),
        }
    }
}

#[test]
#[ignore = "writes cross-check .plan pairs"]
fn emit_crosscheck_pairs() {
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let out = std::path::PathBuf::from(std::env::var("X0K_EMIT_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let orig = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap();
    let env = load_module(&orig).unwrap();
    // Bindings that emit small enough to be a practical pair, spanning
    // constructors, arithmetic helpers and a recursive law.
    let picks = ["Compiler_Ok", "Compiler_Cons", "Compiler_MkPair",
                 "Compiler_nat_byte_len", "Compiler_shift_left", "Compiler_nat_eq"];
    let mut n = 0;
    for name in picks {
        let Some(v) = env.get(name) else { eprintln!("{name}: absent"); continue };
        let Ok(text) = emit(v) else { eprintln!("{name}: emit failed"); continue };
        if text.len() > 200_000 { eprintln!("{name}: {} bytes, skipped", text.len()); continue; }
        // A: reaver reading the ORIGINAL module, tracing this binding.
        std::fs::write(out.join(format!("A_{name}.plan")),
            format!("{orig}\n(Trace {name} 0)\n")).unwrap();
        // B: reaver reading OUR re-emission of the same value.
        std::fs::write(out.join(format!("B_{name}.plan")),
            format!("@boot\n(#bind {name} {text})\n(Trace {name} 0)\n")).unwrap();
        eprintln!("pair {name}: {} bytes", text.len());
        n += 1;
    }
    eprintln!("wrote {n} pairs");
}

#[test]
#[ignore = "diagnostic"]
fn count_tokens() {
    use x0k_plan::codec::decode_ctor;
    use x0k_plan::eval::{apply, force};
    use x0k_plan::value::{nat_big, pin, str_nat, Val};
    use num_bigint::BigUint;
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let rel = std::env::var("X0K_GLS").unwrap_or_else(|_| "gallowglass/compiler/src/Compiler.gls".into());
    let gls = std::fs::read_to_string(root.join(&rel)).unwrap();
    let lex = pin(env.get("Compiler_lex").unwrap().clone());
    let mut cur = apply(lex, nat_big(str_nat(&gls)))
        .and_then(|f| apply(f, nat_big(BigUint::ZERO)))
        .and_then(|f| apply(f, nat_big(BigUint::from(1u32))))
        .and_then(|f| apply(f, nat_big(BigUint::from(1u32)))).unwrap();
    // Walk the cons list: Cons is (1 head tail), Nil is 0.
    let t = std::time::Instant::now();
    let mut n = 0usize;
    loop {
        let f = force(cur.clone()).unwrap();
        if matches!(&*f, Val::Nat(z) if z == &BigUint::ZERO) { eprintln!("NIL after {n} tokens in {:?}", t.elapsed()); break; }
        match decode_ctor(&f) {
            Ok((_, args)) if args.len() == 2 => { n += 1; cur = args[1].clone(); }
            Ok((tag, args)) => { eprintln!("STOPPED at {n}: ctor {tag} with {} args", args.len()); break; }
            Err(e) => { eprintln!("STOPPED at {n}: {e}"); break; }
        }
        if n > 400_000 { eprintln!("over 400k tokens, stopping"); break; }
        if n.is_multiple_of(50_000) { eprintln!("  {n} tokens, {:?}", t.elapsed()); }
    }
    eprintln!("source is {} bytes", gls.len());
}

#[test]
#[ignore = "emits a differ vector for the lex call"]
fn emit_lex_vector() {
    use x0k_plan::value::{app, nat_big, pin, str_nat, Val, V};
    use num_bigint::BigUint;
    fn tree(v: &V) -> serde_json::Value {
        match &**v {
            Val::Nat(n) => serde_json::json!(["n", n.to_str_radix(16)]),
            Val::Pin { inner: i, .. } => serde_json::json!(["p", tree(i)]),
            Val::App(f, x) => serde_json::json!(["a", tree(f), tree(x)]),
            Val::Law { arity, name, body } => serde_json::json!(["l", arity.to_str_radix(16), tree(name), tree(body)]),
            Val::Hol => panic!("hole"),
        }
    }
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let gls = std::fs::read_to_string(root.join("gallowglass/tests/reaver/fixtures/repro_d8_let_in_arm.gls")).unwrap();
    // Correct input shape: bytes are MkPair(length, content), not a raw nat.
    let bytes = x0k_plan::selfhost::encode_bytes(&env, &gls).unwrap();
    let mut spine = app(pin(env.get("Compiler_lex").unwrap().clone()), bytes);
    for a in [BigUint::ZERO, BigUint::from(1u32), BigUint::from(1u32)] {
        spine = app(spine, nat_big(a));
    }
    let _ = str_nat("");
    let out = std::path::PathBuf::from(std::env::var("X0K_EMIT_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let j = serde_json::json!({"kind":"value","value": tree(&spine)});
    let s = serde_json::to_string(&j).unwrap();
    eprintln!("lex vector: {} bytes", s.len());
    std::fs::write(out.join("lexcall.json"), s).unwrap();
}

#[test]
#[ignore = "diagnostic"]
fn decode_first_token() {
    use x0k_plan::codec::decode_ctor;
    use x0k_plan::eval::{apply, force};
    use x0k_plan::value::{nat_big, pin, str_nat, Val};
    use num_bigint::BigUint;
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let gls = "let main : Nat = 5\n";
    eprintln!("source: {gls:?}");
    let lex = pin(env.get("Compiler_lex").unwrap().clone());
    let toks = apply(lex, nat_big(str_nat(gls)))
        .and_then(|f| apply(f, nat_big(BigUint::ZERO)))
        .and_then(|f| apply(f, nat_big(BigUint::from(1u32))))
        .and_then(|f| apply(f, nat_big(BigUint::from(1u32)))).unwrap();
    let f = force(toks).unwrap();
    let (tag, args) = decode_ctor(&f).unwrap();
    eprintln!("list ctor {tag}, {} args", args.len());
    for (i, a) in args.iter().enumerate() {
        let fv = force(a.clone()).unwrap();
        match decode_ctor(&fv) {
            Ok((t, inner)) => {
                eprintln!("  arg{i}: ctor {t}, {} fields", inner.len());
                for (j, x) in inner.iter().enumerate() {
                    match force(x.clone()) {
                        Ok(xv) => eprintln!("    f{j}: {}", match &*xv {
                            Val::Nat(n) => { let b = n.to_bytes_le(); format!("Nat({n}) {:?}", String::from_utf8_lossy(&b)) },
                            other => format!("{:?}", std::mem::discriminant(other)) }),
                        Err(e) => eprintln!("    f{j}: {e}"),
                    }
                }
            }
            Err(_) => eprintln!("  arg{i}: {:?}", &*fv),
        }
    }
}

#[test]
#[ignore = "diagnostic"]
fn probe_byte_accessors() {
    use x0k_plan::eval::{apply, force};
    use x0k_plan::value::{nat_big, pin, str_nat, Val};
    use num_bigint::BigUint;
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let s = "let main : Nat = 5\n";
    let src = nat_big(str_nat(s));
    let call = |name: &str, args: Vec<BigUint>| {
        let Some(f) = env.get(name) else { eprintln!("{name}: absent"); return };
        let mut acc = Ok(pin(f.clone()));
        // first arg is the source for the accessors we care about
        acc = acc.and_then(|g| apply(g, src.clone()));
        for a in args { acc = acc.and_then(|g| apply(g, nat_big(a))); }
        match acc.and_then(force) {
            Ok(v) => eprintln!("{name} -> {}", match &*v {
                Val::Nat(n) => { let b=n.to_bytes_le(); format!("Nat({n}) {:?}", String::from_utf8_lossy(&b)) },
                _ => "non-nat".into() }),
            Err(e) => eprintln!("{name} -> ERROR {e}"),
        }
    };
    eprintln!("source {s:?}; first byte should be {} ('l')", b'l');
    call("Compiler_bytes_at", vec![BigUint::ZERO]);
    call("Compiler_bytes_at", vec![BigUint::from(1u32)]);
    call("Compiler_nat_byte_len", vec![]);
    call("Compiler_bytes_length", vec![]);
    call("Compiler_shift_right", vec![BigUint::from(8u32)]);
}

#[test]
#[ignore = "diagnostic"]
fn main_with_bytes_pair() {
    use x0k_plan::codec::decode_ctor;
    use x0k_plan::eval::{apply, force};
    use x0k_plan::value::{nat_big, pin, str_nat, Val};
    use num_bigint::BigUint;
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let s = std::fs::read_to_string(root.join("gallowglass/tests/reaver/fixtures/repro_d8_let_in_arm.gls")).unwrap();
    // A "bytes" value is MkPair(content, length) — read_all builds exactly that.
    let mkpair = pin(env.get("Compiler_MkPair").unwrap().clone());
    // Field order is (length, content): with content first, `bytes_length`
    // returned the content and `byte_at(0)` returned 317 & 0xFF = 61.
    let bytes = apply(mkpair, nat_big(BigUint::from(s.len())))
        .and_then(|f| apply(f, nat_big(str_nat(&s))))
        .unwrap();
    // CONTROL: the compiler's own accessors must now read the input back.
    for (name, args) in [("Compiler_bytes_length", vec![]), ("Compiler_bytes_at", vec![BigUint::ZERO])] {
        let mut acc = Ok(pin(env.get(name).unwrap().clone()));
        acc = acc.and_then(|g| apply(g, bytes.clone()));
        for a in args { acc = acc.and_then(|g| apply(g, nat_big(a))); }
        match acc.and_then(force) {
            Ok(v) => eprintln!("CONTROL {name} -> {:?}", match &*v { Val::Nat(n)=>n.to_string(), _=>"non-nat".into() }),
            Err(e) => eprintln!("CONTROL {name} -> ERROR {e}"),
        }
    }
    x0k_plan::eval::clear_jets();
    let reg = x0k_plan::jets::register_for_module(&env);
    x0k_plan::eval::set_jet_mode(x0k_plan::eval::JetMode::On);
    eprintln!("jets bound: {:?}", reg.bound);
    let t = std::time::Instant::now();
    match apply(pin(env.get("Compiler_main").unwrap().clone()), bytes).and_then(force) {
        Err(e) => eprintln!("MAIN error in {:?}: {e}", t.elapsed()),
        Ok(v) => match decode_ctor(&v) {
            Ok((tag, args)) => {
                eprintln!("MAIN ctor {tag} / {} args in {:?}", args.len(), t.elapsed());
                for (i,a) in args.iter().enumerate() {
                    match force(a.clone()) { Ok(f) => eprintln!("  arg{i}: {}", match &*f {
                        Val::Nat(n)=>{let b=n.to_bytes_le(); format!("Nat, {} bytes: {:?}", b.len(), String::from_utf8_lossy(&b).chars().take(120).collect::<String>())},
                        _=>"non-nat".into()}), Err(e)=>eprintln!("  arg{i}: ERROR {e}") }
                }
            }
            Err(e) => eprintln!("MAIN not a ctor: {e}"),
        },
    }
}

#[test]
#[ignore = "writes our compiler output for comparison"]
fn write_our_output() {
    use x0k_plan::selfhost::compile;
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    x0k_plan::eval::clear_jets();
    x0k_plan::jets::register_for_module(&env);
    x0k_plan::eval::set_jet_mode(x0k_plan::eval::JetMode::On);
    let src = std::fs::read_to_string(root.join(std::env::var("X0K_GLS").unwrap())).unwrap();
    let t = std::time::Instant::now();
    let out = compile(&env, &src).expect("compile");
    eprintln!("compiled {} bytes -> {} bytes in {:?}", src.len(), out.len(), t.elapsed());
    std::fs::write(std::env::var("X0K_OUT").unwrap(), &out).unwrap();
}

/// The crate directory cargo runs this test from.
fn manifest_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
}
