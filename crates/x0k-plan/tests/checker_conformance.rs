//! `tools/gls check` and the runtime compiler give one verdict.
//!
//! The runtime compiles a cog with `selfhost::CogCompiler` (what vm_server
//! runs for serve and every cell host). `tools/gls check` is what an author
//! runs before that. The check once ran the Python bootstrap
//! compiler, whose grammar differs from the self-hosted one: it accepted
//! binders named `run` or `pure` (keywords to the self-hosted lexer) and
//! refused single-letter top-level names (type variables to the bootstrap
//! lexer), so a body passed the check and failed only when it ran, ~50 s a
//! round. The check now asks the runtime's compiler through `gls_backend`.
//! Since `third-party/gallowglass/FORK.md` divergence 33 the runtime compiler
//! reads `run` and `pure` as names too, so those four programs now compile
//! under both, as they did under the bootstrap.
//!
//! Each program below is one that split the two compilers, plus controls.
//! Both verdicts are asserted, and each is also held to the expected one, so
//! a check that agreed by refusing everything still fails.

// `tools/gls` and gls_backend run as processes: rung 2 (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

// `tools/gls` is x0k's repository tool, run under Python; the published
// repository carries neither (`x0k-checkout` in Cargo.toml).
#![cfg(feature = "x0k-checkout")]

use std::path::{Path, PathBuf};
use std::process::Command;

use x0k_plan::selfhost::{CogCache, CogCompiler};

fn repo() -> PathBuf {
    x0k_plan::selfhost::source_root()
        .to_path_buf()
}

/// (name, source, the runtime compiler accepts it). Every source binds `main`.
const PROGRAMS: &[(&str, &str, bool)] = &[
    ("control", "let apply_it = λ value → value\nlet main = apply_it 3\n", true),
    ("run_arm_binder", "type Box = | MkBox Nat\nlet unbox = λ bx → match bx { | MkBox run → run }\nlet main = unbox (MkBox 3)\n", true),
    ("pure_arm_binder", "type Box = | MkBox Nat\nlet unbox = λ bx → match bx { | MkBox pure → pure }\nlet main = unbox (MkBox 3)\n", true),
    ("run_parameter", "let apply_it = λ run → run\nlet main = apply_it 3\n", true),
    ("run_let_in", "let main = let run = 1 in run\n", true),
    ("handle_let", "let handle = 1\nlet main = handle\n", false),
    ("handle_parameter", "let apply_it = λ handle → handle\nlet main = apply_it 3\n", false),
    ("single_letter_top_level", "let a = 1\nlet main = a\n", true),
    ("single_letter_parameter", "let apply_it = λ x → x\nlet main = apply_it 3\n", true),
    ("single_letter_arm_binders", "type Two = | MkTwo Nat Nat\nlet first = λ tw → match tw { | MkTwo a b → a }\nlet main = first (MkTwo 3 4)\n", true),
    // `from`, `at` and `version` are bootstrap keywords the runtime compiler
    // binds (the codec and `rite-validator.gls` use them); the bootstrap-era
    // check could not parse the validator at all.
    ("from_at_version_binders", "let pick = λ from at version → from\nlet main = pick 3 4 5\n", true),
];

fn runtime_accepts(compiler: &mut CogCompiler, source: &str) -> Result<(), String> {
    compiler.entry(source, "Probe", "main").map(|_| ()).map_err(|error| error.to_string())
}

fn check_accepts(scratch: &Path, name: &str, source: &str) -> Result<(), String> {
    let file = scratch.join(format!("{name}.gls"));
    std::fs::write(&file, source).expect("write the probe");
    let output = Command::new("python3")
        .arg(repo().join("tools/gls"))
        .arg("check")
        .arg(format!("Probe={}", file.display()))
        .env("X0K_GLS_BACKEND_BIN", env!("CARGO_BIN_EXE_gls_backend"))
        .current_dir(repo())
        .output()
        .expect("run tools/gls");
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

#[test]
fn gls_check_refuses_exactly_what_the_runtime_compiler_refuses() {
    let seed = std::fs::read(repo().join("third-party/gallowglass/compiler/dist/Compiler.plan"))
        .expect("the tracked compiler seed");
    let mut compiler = CogCompiler::new(seed, CogCache::shared());
    let scratch = tempfile::tempdir().expect("scratch");
    let mut wrong = Vec::new();
    for (name, source, accepted) in PROGRAMS {
        let runtime = runtime_accepts(&mut compiler, source);
        let check = check_accepts(scratch.path(), name, source);
        if runtime.is_ok() != *accepted || check.is_ok() != *accepted {
            wrong.push(format!(
                "{name}: expected {}; runtime {runtime:?}; tools/gls check {check:?}",
                if *accepted { "accept" } else { "refuse" },
            ));
        }
    }
    assert!(wrong.is_empty(), "verdicts split:\n{}", wrong.join("\n"));
}
