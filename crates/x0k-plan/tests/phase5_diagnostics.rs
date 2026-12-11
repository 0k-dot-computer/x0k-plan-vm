use num_bigint::BigUint;
use x0k_plan::assembler::load_module;
use x0k_plan::eval::{apply, clear_jets, force, jet_fire_count, set_jet_mode, JetMode};
use x0k_plan::jets::register_for_module;
use x0k_plan::value::{nat_big, pin, str_nat, Val};

#[test]
#[ignore = "measurement"]
fn jet_speedup() {
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let gls = std::fs::read_to_string(root.join("gallowglass/compiler/src/Compiler.gls")).unwrap();
    let law = pin(env.get("Compiler_nat_byte_len").unwrap().clone());

    clear_jets();
    register_for_module(&env);
    set_jet_mode(JetMode::On);
    let before = jet_fire_count();

    for kb in [1usize, 8, 64, 512] {
        let n = (kb * 1024).min(gls.len());
        let slice: String = gls.chars().take(n).collect();
        let v = nat_big(str_nat(&slice));
        let t = std::time::Instant::now();
        let r = apply(law.clone(), v).and_then(force);
        let el = t.elapsed();
        match r {
            Ok(f) => {
                let got = match &*f { Val::Nat(x) => x.to_biguint(), _ => BigUint::ZERO };
                eprintln!("JETTED nat_byte_len({:>7} B) = {} in {:?}", slice.len(), got, el);
            }
            Err(e) => eprintln!("JETTED nat_byte_len({:>7} B) FAILED in {:?}: {e}", slice.len(), el),
        }
    }
    eprintln!("jet fired {} times", jet_fire_count() - before);
    clear_jets();
}

#[test]
#[ignore = "long"]
fn self_host_attempt() {
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let gls = std::fs::read_to_string(root.join("gallowglass/compiler/src/Compiler.gls")).unwrap();
    clear_jets();
    let reg = register_for_module(&env);
    eprintln!("jets bound: {:?}", reg.bound);
    set_jet_mode(JetMode::On);
    let main = env.get("Compiler_main").unwrap().clone();
    let t = std::time::Instant::now();
    let r = apply(main, nat_big(str_nat(&gls)));
    eprintln!("apply returned in {:?}", t.elapsed());
    match r {
        Err(e) => eprintln!("SELFHOST error: {e}"),
        Ok(v) => {
            let t2 = std::time::Instant::now();
            match x0k_plan::codec::decode_ctor(&v) {
                Ok((tag, args)) => {
                    eprintln!("ctor {tag}, {} args, decoded in {:?}", args.len(), t2.elapsed());
                    for (i, a) in args.iter().enumerate() {
                        let t3 = std::time::Instant::now();
                        match force(a.clone()) {
                            Ok(f) => eprintln!("  arg{i} in {:?}: {}", t3.elapsed(),
                                match &*f { Val::Nat(n) => format!("Nat {} bytes", n.to_bytes_le().len()), _ => "non-nat".into() }),
                            Err(e) => eprintln!("  arg{i} FAILED in {:?}: {e}", t3.elapsed()),
                        }
                    }
                }
                Err(e) => eprintln!("not a ctor: {e}"),
            }
        }
    }
    eprintln!("jet fires: {}", jet_fire_count());
    clear_jets();
}

#[test]
#[ignore = "diagnostic"]
fn pipeline_stages() {
    let root = manifest_dir().parent().unwrap().to_path_buf();
    let env = load_module(&std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan")).unwrap()).unwrap();
    let gls = std::fs::read_to_string(root.join("gallowglass/compiler/src/Compiler.gls")).unwrap();
    clear_jets(); register_for_module(&env); set_jet_mode(JetMode::On);
    let ap = |f: x0k_plan::value::V, xs: Vec<x0k_plan::value::V>| {
        let mut acc = Ok(f);
        for x in xs { acc = acc.and_then(|g| apply(g, x)); }
        acc
    };
    let g = |n: &str| pin(env.get(n).unwrap_or_else(|| panic!("{n} absent")).clone());
    let shape = |v: &x0k_plan::value::V| match &**v {
        Val::Nat(n) => format!("Nat({n})"),
        Val::Pin { .. } => "Pin".to_string(),
        Val::Law{..} => "Law".to_string(),
        Val::App(..) => match x0k_plan::codec::decode_ctor(v) {
            Ok((t, a)) => format!("ctor {t} / {} args", a.len()),
            Err(_) => "App".to_string(),
        },
        Val::Hol => "Hol".into(),
    };
    let src = nat_big(str_nat(&gls));
    let t = std::time::Instant::now();
    let toks = ap(g("Compiler_lex"), vec![src.clone(), nat_big(BigUint::ZERO), nat_big(BigUint::from(1u32)), nat_big(BigUint::from(1u32))]).unwrap();
    eprintln!("lex          -> {} in {:?}", shape(&toks), t.elapsed());
    let t = std::time::Instant::now();
    let rt = ap(g("Compiler_collect_record_types"), vec![toks.clone()]).unwrap();
    eprintln!("record_types -> {} in {:?}", shape(&rt), t.elapsed());
    let t = std::time::Instant::now();
    let prog = ap(g("Compiler_parse_program"), vec![rt.clone(), toks.clone()]).unwrap();
    eprintln!("parse        -> {} in {:?}", shape(&prog), t.elapsed());
    eprintln!("jet fires: {}", jet_fire_count());
    clear_jets();
}

/// The crate directory cargo runs this test from.
fn manifest_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
}
