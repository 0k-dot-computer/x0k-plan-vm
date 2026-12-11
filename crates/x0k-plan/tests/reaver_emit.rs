use x0k_plan::assembler::emit;
use x0k_plan::codec::load_full;
use x0k_plan::value::Val;

#[test]
#[ignore = "writes .plan files and prints our answers, for a reaver cross-check"]
fn emit_corpus_for_reaver() {
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("vectors");
    let out = std::path::PathBuf::from(std::env::var("X0K_EMIT_DIR").expect("X0K_EMIT_DIR"));
    std::fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    let mut lines = Vec::new();
    for path in files {
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if json["kind"].as_str() != Some("value") { continue; }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if name.starts_with("v24") || name.starts_with("v27") { continue; }
        let v = match load_full(&json["value"]) { Ok(v) => v, Err(_) => continue };
        let text = match emit(&v) { Ok(t) => t, Err(_) => continue };
        std::fs::write(out.join(format!("{name}.plan")),
            format!("@boot\n(#bind probe {text})\n(Trace probe 0)\n")).unwrap();
        let ours = match x0k_plan::eval::force(v) {
            Err(_) => "<none>".to_string(),
            Ok(f) => match &*f {
                Val::Nat(n) => n.to_str_radix(10),
                Val::Pin { .. } => "<pin>".into(),
                Val::Law { .. } => "<law>".into(),
                Val::App(..) => "<app>".into(),
                Val::Hol => "<hol>".into(),
            },
        };
        lines.push(format!("{name}|{ours}"));
    }
    std::fs::write(out.join("../ours_answers.txt"), lines.join("\n") + "\n").unwrap();
    eprintln!("emitted {} vectors", lines.len());
}
