//! `Core.Read` (`corpora/x0k/implementation/gallowglass/corpus-prelude-reader.md`)
//! and the Core modules that carry checks beside it, under the compiler the
//! runtime runs.
//!
//! Every `t_*` binding of `gls/demo/read-tests.gls` applies the reader to an
//! input whose answer is written down and reduces to 1 when it is right, and
//! so does every `case_*` binding of the check modules of `Core.Json.Order`,
//! `Core.Nat.Arith` and `Core.Rational` (`core-json-order.md`,
//! `core-nat-arith.md` and `core-rational.md` in the same directory). This
//! compiles each module set with the self-hosted seed (`gls_backend eval
//! --spec`, the shared cog cache) and requires every one of them to be 1.
//!
//! Two claims a check cannot make are held here as well: `seq_sort_by`'s step
//! budget at 60 and 1000 elements, read from the steps gls_backend reports
//! for each entry, and that `Core.Rational` refuses a zero denominator, which
//! stops the run it is in.

// gls_backend runs as a process over the host's shared cog cache: rung 2
// (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

use std::path::PathBuf;
use std::process::{Command, Output};

fn repo() -> PathBuf {
    x0k_plan::selfhost::source_root()
        .to_path_buf()
}

const ORDER_TESTS: &str = "substrate/crates/platform/gls/demo/core-json-order-tests.gls";
const RATIONAL_TESTS: &str = "substrate/crates/platform/gls/demo/core-rational-tests.gls";

/// `gls_backend eval` of `entries` from module `name`, the file at `path`
/// under the checkout, run from the checkout root.
fn eval(name: &str, path: &str, entries: &[String]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gls_backend"));
    command
        .arg("eval")
        .arg("--spec")
        .arg(format!("{name}={}", repo().join(path).display()))
        .current_dir(repo());
    for entry in entries {
        command.arg("--entry").arg(entry);
    }
    command.output().expect("run gls_backend")
}

/// Every binding of module `name` whose name starts with `prefix` reduces to
/// 1, and at least `floor` of them were found.
fn every_check_reduces_to_one(name: &str, path: &str, prefix: &str, floor: usize) {
    let source = std::fs::read_to_string(repo().join(path)).expect("the module's checks");
    let checks: Vec<String> = source
        .lines()
        .filter_map(|line| line.strip_prefix("let ")?.strip_prefix(prefix))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(|rest| format!("{name}.{prefix}{rest}"))
        .collect();
    assert!(checks.len() >= floor, "the checks were not found: {checks:?}");
    let output = eval(name, path, &checks);
    assert!(
        output.status.success(),
        "gls_backend eval failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let answers: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON line of answers");
    let wrong: Vec<String> = checks
        .iter()
        .filter(|check| answers[check.as_str()] != serde_json::json!(1))
        .map(|check| format!("{check} = {}", answers[check.as_str()]))
        .collect();
    assert!(wrong.is_empty(), "checks not 1: {wrong:?}");
}

#[test]
fn every_reader_check_reduces_to_one() {
    every_check_reduces_to_one("Demo.ReadTests", "substrate/crates/platform/gls/demo/read-tests.gls", "t_", 25);
}

#[test]
fn every_order_check_reduces_to_one() {
    every_check_reduces_to_one("Demo.CoreJsonOrderTests", ORDER_TESTS, "case_", 17);
}

#[test]
fn every_nat_arith_check_reduces_to_one() {
    every_check_reduces_to_one(
        "Demo.CoreNatArithTests",
        "substrate/crates/platform/gls/demo/core-nat-arith-tests.gls",
        "case_",
        14,
    );
}

#[test]
fn every_rational_check_reduces_to_one() {
    every_check_reduces_to_one("Demo.CoreRationalTests", RATIONAL_TESTS, "case_", 12);
}

/// The steps gls_backend reported on stderr for `entry`.
fn steps_of(stderr: &str, entry: &str) -> u64 {
    let lead = format!("gls_backend: {entry}: ");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix(lead.as_str())?.split(' ').next()?.parse().ok())
        .unwrap_or_else(|| panic!("no step count for {entry} in:\n{stderr}"))
}

/// `seq_sort_by` is a merge sort, so its cost grows as `n log2 n`. Each check
/// shuffles `0..n`, sorts it by a numeric comparison and reads the answer
/// back: 635,603 steps for 60 and 17,012,741 for 1000, with no jets armed.
/// The budgets leave a quarter's headroom. An insertion sort answers the
/// same and costs 387,293,325 steps at 1000, eighteen times the budget.
#[test]
fn sorting_sixty_and_a_thousand_stays_within_its_step_budget() {
    let budgets = [
        ("Demo.CoreJsonOrderTests.case_sort_by_sorts_sixty", 800_000),
        ("Demo.CoreJsonOrderTests.case_sort_by_sorts_a_thousand", 21_000_000),
    ];
    let entries: Vec<String> = budgets.iter().map(|(entry, _)| entry.to_string()).collect();
    let output = eval("Demo.CoreJsonOrderTests", ORDER_TESTS, &entries);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "gls_backend eval failed: {stderr}");
    let answers: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON line of answers");
    for (entry, budget) in budgets {
        assert_eq!(answers[entry], serde_json::json!(1), "{entry} sorted wrong");
        let steps = steps_of(&stderr, entry);
        assert!(steps <= budget, "{entry}: {steps} steps, over its budget of {budget}");
    }
}

/// `rat n 0`, and a division by zero, answer a value the machine refuses to
/// run: the evaluation that forces one fails, and fails on that value.
#[test]
fn a_zero_denominator_and_a_zero_divisor_are_refused() {
    for entry in [
        "Demo.CoreRationalTests.refused_zero_denominator",
        "Demo.CoreRationalTests.refused_zero_divisor",
    ] {
        let output = eval("Demo.CoreRationalTests", RATIONAL_TESTS, &[entry.to_string()]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && stderr.contains("bad pin content"),
            "{entry} was not refused: {} {stderr}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}
