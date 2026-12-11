//! `tools/gls-dup-lint` joins the test sweep.
//!
//! The corpus prelude (`gls/core/*`) exists so that eighteen hand-authored
//! modules stop carrying their own `text_eq`, `band` and JSON accessors. What
//! keeps them from growing back is not the prelude — it is a check that runs
//! without anyone remembering to run it, which is why this shells the lint
//! from a `cargo test` of the crate that owns the corpus's evaluation lanes,
//! the same way `x0k-ingest`'s `ingestgate_ensure_cycle_guard_script_passes`
//! shells its guard.
//!
//! Both directions are asserted in one run. A lint that only ever reports ok
//! is indistinguishable from a lint that looks at nothing, so the second test
//! plants a module redefining `text_eq` and `band` in a scratch tree and
//! requires the lint to name both and exit non-zero.

// It runs `tools/gls-dup-lint` as a process: rung 2 (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

// `tools/gls-dup-lint` and the corpus it sweeps are x0k's; the published
// repository carries neither (`x0k-checkout` in Cargo.toml).
#![cfg(feature = "x0k-checkout")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    x0k_plan::selfhost::source_root()
        .to_path_buf()
}

fn run_lint(extra_root: Option<&Path>) -> (bool, String) {
    let repo = repo();
    let lint = repo.join("tools/gls-dup-lint");
    assert!(lint.is_file(), "{} is missing", lint.display());
    let mut cmd = Command::new("bash");
    cmd.arg(&lint).current_dir(&repo);
    if let Some(root) = extra_root {
        cmd.env("X0K_GLS_DUP_LINT_EXTRA_ROOT", root);
    }
    let out = cmd.output().expect("bash must be on PATH");
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), report)
}

/// The corpus does not redefine a name the prelude exports.
#[test]
fn gls_dup_lint_passes_over_the_corpus() {
    let (ok, report) = run_lint(None);
    assert!(ok, "tools/gls-dup-lint failed:\n{report}");
    assert!(report.contains("gls-dup-lint: ok"), "{report}");
}

/// …and it is looking. A module that redefines `text_eq` and `band` must be
/// named and must turn the lint red — the falsification the lint's own
/// green would otherwise be worth nothing without.
#[test]
fn gls_dup_lint_reds_on_a_planted_duplicate() {
    let scratch = std::env::temp_dir().join(format!("gls-dup-lint-plant-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("scratch dir");
    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _clean = Clean(scratch.clone());

    std::fs::write(
        scratch.join("planted.gls"),
        "external mod Reaver.BPLAN { eq : Nat → Nat → Nat }\n\
         let band : Nat → Nat → Nat = λ a b → if (eq a 1) then b else 0\n\
         let text_eq : Text → Text → Nat = λ s t → band (eq 0 0) (eq 1 1)\n",
    )
    .expect("plant the duplicate");

    let (ok, report) = run_lint(Some(&scratch));
    assert!(!ok, "the lint reported ok over a planted duplicate:\n{report}");
    assert!(report.contains("redefines the corpus prelude's `text_eq`"), "{report}");
    assert!(report.contains("redefines the corpus prelude's `band`"), "{report}");
}
