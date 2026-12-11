//! Adversarial corpus: every case must be rejected with a typed error and
//! must never unwind through the public parsing/evaluation boundary.

// Rung 2 (`rung-2` in Cargo.toml): one case runs vm_server as a process.
#![cfg(feature = "rung-2")]

use serde_json::{json, Value as J};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use x0k_plan::codec::{load_full, load_table, MAX_FULL_DUMP_DEPTH, MAX_TEXT_BYTES};
use x0k_plan::eval::{force, EvalError};
use x0k_plan::seed::load_seed;
use x0k_plan::value::{app, nat_u};

fn case_error(detail: impl Into<String>) -> EvalError {
    EvalError::InvalidInput {
        context: "hostile test vector",
        detail: detail.into(),
    }
}

fn decode_hex(hex: &str) -> Result<Vec<u8>, EvalError> {
    if !hex.len().is_multiple_of(2) {
        return Err(case_error("odd-length hexadecimal seed"));
    }
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let text = std::str::from_utf8(pair).map_err(|e| case_error(e.to_string()))?;
            u8::from_str_radix(text, 16).map_err(|e| case_error(e.to_string()))
        })
        .collect()
}

fn required<'a>(case: &'a J, field: &str) -> Result<&'a J, EvalError> {
    case.get(field)
        .ok_or_else(|| case_error(format!("missing field {field}")))
}

fn exercise(case: &J) -> Result<(), EvalError> {
    let kind = required(case, "kind")?
        .as_str()
        .ok_or_else(|| case_error("kind is not a string"))?;
    match kind {
        "seed_hex" => {
            let hex = required(case, "data")?
                .as_str()
                .ok_or_else(|| case_error("data is not a string"))?;
            load_seed(&decode_hex(hex)?)?;
        }
        "full" => {
            load_full(required(case, "value")?)?;
        }
        "full_eval" => {
            force(load_full(required(case, "value")?)?)?;
        }
        "table" => {
            load_table(required(case, "value")?)?;
        }
        "generated_giant_nat" => {
            // The width is stated past the codec's own bound, never as a
            // number: a bound that moves keeps this case one digit past it.
            // A nat's hex width is bounded at twice the text bound.
            let past = required(case, "digits_past_bound")?
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| case_error("digits_past_bound is not a positive usize"))?;
            let digits = 2 * MAX_TEXT_BYTES + past;
            match load_full(&json!(["n", "f".repeat(digits)])) {
                Err(EvalError::ResourceLimit { .. }) => return Err(case_error("refused by budget")),
                Err(other) => panic!("a giant nat is refused by a budget, not by {other}"),
                Ok(_) => {}
            }
        }
        "generated_deep_app" => {
            // Stated past the full dump's own bound, as the giant nat is: this
            // named 1025 against a ceiling of 1024 and was accepted the day the
            // full dump got a ceiling of its own (codec chapter, "The full dump
            // nests along pins").
            let past = required(case, "depth_past_bound")?
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| case_error("depth_past_bound is not a positive usize"))?;
            let depth = MAX_FULL_DUMP_DEPTH + past;
            let mut value = json!(["n", "0"]);
            for _ in 0..depth {
                value = json!(["a", ["n", "0"], value]);
            }
            let result = load_full(&value);
            std::mem::forget(value);
            result?;
        }
        "generated_eval_app" => {
            let depth = required(case, "depth")?
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| case_error("depth is not a usize"))?;
            // HEAD-nested, and the direction is the whole case. This built
            // `app(nat_u(7), value)` — argument-nesting — at first,
            // which stopped being deep *to the evaluator* when D-003 ruled
            // that forcing a stuck application does not force its argument:
            // `E[o:(f x)] = Ef; Ho(Af)` descends into the head, the head here
            // is a nat, and the spine is already in normal form. The vector
            // had been silently accepted ever since, and the suite red with
            // it. Head-nesting restores what the case is FOR — a value deep
            // enough to smash a native stack must come back as a typed error.
            // Same correction `r4` in contract.md needed, for the same reason.
            let mut value = nat_u(0);
            for _ in 0..depth {
                value = app(value, nat_u(7));
            }
            let result = force(value.clone());
            std::mem::forget(value);
            result?;
        }
        other => return Err(case_error(format!("unknown case kind {other}"))),
    }
    Ok(())
}

#[test]
fn hostile_vectors_return_typed_errors_without_panicking() {
    let directory = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("vectors/hostile");
    let mut paths: Vec<_> = std::fs::read_dir(&directory)
        .expect("hostile vector directory must exist")
        .map(|entry| entry.expect("hostile vector entry must be readable").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    paths.sort();
    assert!(paths.len() >= 12, "expected at least 12 hostile cases");

    for path in paths {
        let text = std::fs::read_to_string(&path).expect("hostile vector must be readable");
        let case: J = serde_json::from_str(&text).expect("hostile vector JSON must be valid");
        let outcome = catch_unwind(AssertUnwindSafe(|| exercise(&case)));
        match outcome {
            Ok(Err(_)) => {}
            Ok(Ok(())) => panic!("{} was accepted", path.display()),
            Err(_) => panic!("{} panicked", path.display()),
        }
    }
}

/// One request line to a live `vm_server`, one response line back.
fn serve_line(
    stdin: &mut std::process::ChildStdin,
    stdout: &mut std::io::BufReader<std::process::ChildStdout>,
    line: &str,
) -> J {
    use std::io::{BufRead, Write};
    stdin
        .write_all(line.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .and_then(|_| stdin.flush())
        .expect("vm_server must accept a request line");
    let mut response = String::new();
    let read = stdout
        .read_line(&mut response)
        .expect("vm_server must answer");
    assert_ne!(read, 0, "vm_server died on {} bytes of request", line.len());
    serde_json::from_str(response.trim_end()).expect("vm_server answers JSON")
}

/// The wire's own hostile case. A request value crosses as the codec's flat
/// table, so a well-formed request nests four levels at most and `vm_server`
/// pre-scans every line against a bound of eight before parsing it. A line
/// 10,000 deep must come back as an ordinary `{"ok":false}` naming that bound,
/// not a stack-overflow abort, and the server must keep serving. A real table
/// request and a line at the bound still parse.
#[test]
fn vm_server_refuses_a_request_nested_past_the_request_bound() {
    use std::process::{Command, Stdio};

    // `MAX_REQUEST_DEPTH` in `src/bin/vm_server.rs`.
    const BOUND: usize = 8;

    let mut child = Command::new(env!("CARGO_BIN_EXE_vm_server"))
        .env("X0K_COG_CACHE", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("vm_server must spawn");
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stdout = std::io::BufReader::new(child.stdout.take().expect("piped stdout"));
    // `{"op":…,"x":<depth arrays>}` nests `depth + 1` deep. An unknown op is
    // answered only after a successful parse, so its error proves the parse.
    let request = |arrays: usize| {
        format!(
            "{{\"op\":\"depth-probe\",\"x\":{}{}}}",
            "[".repeat(arrays),
            "]".repeat(arrays)
        )
    };
    let parsed = |response: &J| {
        response.get("ok") == Some(&J::Bool(false))
            && response
                .get("error")
                .and_then(J::as_str)
                .is_some_and(|e| e.starts_with("unknown op"))
    };

    let refused = serve_line(&mut stdin, &mut stdout, &request(10_000));
    assert_eq!(refused.get("ok"), Some(&J::Bool(false)), "{refused}");
    let error = refused.get("error").and_then(J::as_str).unwrap_or("");
    assert!(error.contains("request nesting depth"), "{refused}");

    let table = r#"{"op":"depth-probe","x":{"table":[["n","5"],["n","2"],["a",0,1]],"root":2}}"#;
    let shallow = serve_line(&mut stdin, &mut stdout, table);
    assert!(parsed(&shallow), "a table request must parse: {shallow}");

    let at_bound = serve_line(&mut stdin, &mut stdout, &request(BOUND - 1));
    assert!(parsed(&at_bound), "a line at the bound must parse: {at_bound}");
    let past_bound = serve_line(&mut stdin, &mut stdout, &request(BOUND));
    assert!(!parsed(&past_bound), "{past_bound}");
    let error = past_bound.get("error").and_then(J::as_str).unwrap_or("");
    assert!(error.contains("request nesting depth"), "{past_bound}");

    let bye = serve_line(&mut stdin, &mut stdout, "{\"op\":\"shutdown\"}");
    assert_eq!(bye.get("status").and_then(J::as_str), Some("bye"), "{bye}");
    let _ = child.wait();
}
