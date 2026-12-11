//! One `vm_server` holds several programs: a compile names the program it
//! installed, a start may name any installed program, and a suspension of one
//! program stays resumable while others are installed and run.

// Each test runs vm_server as a process: rung 2 (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

use serde_json::{json, Value as J};
use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

const ASKS: &str = "\
eff Agent {
  turn : Nat -> Nat
}

type Drive =
  | Effect Nat Nat Nat
  | Value Nat

let _reify : Nat -> Nat -> Nat -> Drive
  = fn tag arg k -> Effect tag arg k

let _kroot : Nat -> Nat -> Drive
  = fn d v -> Value v
";

fn call(stdin: &mut ChildStdin, stdout: &mut BufReader<ChildStdout>, request: J) -> J {
    stdin
        .write_all(format!("{request}\n").as_bytes())
        .and_then(|_| stdin.flush())
        .expect("vm_server accepts a request");
    let mut line = String::new();
    assert_ne!(stdout.read_line(&mut line).expect("vm_server answers"), 0, "vm_server died");
    serde_json::from_str(line.trim_end()).expect("vm_server answers JSON")
}

fn nat(n: u64) -> J {
    json!({"table": [["n", format!("{n:x}")]], "root": 0})
}

#[test]
fn one_server_holds_several_programs_and_their_suspensions() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vm_server"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("vm_server starts");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: J| call(&mut stdin, &mut stdout, request);

    let echo = format!("{ASKS}\nlet prog : Nat\n  = req <- turn 0 in\n    pure req\n");
    let seven = format!("{ASKS}\nlet prog : Nat\n  = req <- turn 1 in\n    pure 7\n");
    let compiled = ask(json!({"op": "compile", "source": echo, "module": "Echo", "entry": "prog"}));
    assert_eq!(compiled["ok"], true, "{compiled}");
    let echo_id = compiled["program"].as_str().expect("a compile names its program").to_string();
    let first = ask(json!({"op": "start", "budget": null}));
    assert_eq!((first["status"].as_str(), &first["arg"]), (Some("pending"), &nat(0)), "{first}");

    let compiled = ask(json!({"op": "compile", "source": seven, "module": "Seven", "entry": "prog"}));
    let seven_id = compiled["program"].as_str().expect("a compile names its program").to_string();
    assert_ne!(echo_id, seven_id);
    let second = ask(json!({"op": "start", "budget": null}));
    assert_eq!(second["arg"], nat(1), "start runs the program compiled last: {second}");

    // Installing the second program left the first one's suspension alive.
    let done = ask(json!({"op": "resume", "k": first["k"], "result": nat(42)}));
    assert_eq!((done["status"].as_str(), &done["value"]), (Some("done"), &nat(42)), "{done}");
    // A start may name an installed program that is not the current one.
    let again = ask(json!({"op": "start", "program": echo_id, "budget": null}));
    assert_eq!(again["arg"], nat(0), "{again}");
    let done = ask(json!({"op": "resume", "k": second["k"], "result": nat(3)}));
    assert_eq!(done["value"], nat(7), "{done}");
    let done = ask(json!({"op": "resume", "k": again["k"], "result": nat(5)}));
    assert_eq!(done["value"], nat(5), "{done}");

    let unknown = ask(json!({"op": "start", "program": "blake3:none", "budget": null}));
    assert_eq!(unknown["ok"], false, "{unknown}");
    assert!(unknown["error"].as_str().unwrap().contains("unknown program"), "{unknown}");

    // An unresumed suspension is released by handle, once.
    let held = ask(json!({"op": "start", "program": seven_id, "budget": null}));
    assert_eq!(ask(json!({"op": "release", "k": held["k"]}))["ok"], true);
    assert_eq!(ask(json!({"op": "release", "k": held["k"]}))["ok"], false);
    assert_eq!(ask(json!({"op": "resume", "k": held["k"], "result": nat(0)}))["ok"], false);

    let _ = ask(json!({"op": "shutdown"}));
    let _ = child.wait();
}

/// A text as the reader takes it: `A(length, content)`, content the bytes
/// read as a little-endian nat.
fn text(bytes: &[u8]) -> J {
    let content: String = bytes.iter().rev().map(|byte| format!("{byte:02x}")).collect();
    let content = content.trim_start_matches('0');
    json!({"table": [["n", format!("{:x}", bytes.len())], ["n", if content.is_empty() { "0" } else { content }], ["a", 0, 1]], "root": 2})
}

/// A body that `use`s `Core.Read` is compiled with the modules it uses, and
/// the reader's jets are armed where it runs: a 15 KB survey reply is found
/// and read in milliseconds. By the laws alone the marker scan took 2.4 s and
/// the payload's read 3.6 s.
#[test]
fn a_body_reads_a_survey_reply_through_the_armed_reader() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vm_server"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("vm_server starts");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: J| call(&mut stdin, &mut stdout, request);

    let body = "use Core.Read { Marked, marker_payload, found_ok, found_text, json_read, json_read_ok }\n\n\
let read_survey : Marked -> Nat\n  = fn found -> if (found_ok found)\n    \
then (if (json_read_ok (json_read (found_text found))) then 2 else 1)\n    else 0\n\n\
let prog : Text -> Nat\n  = fn reply -> pure (read_survey (marker_payload reply \"REPORT-SURVEY:\"))\n";
    let compiled = ask(json!({"op": "compile", "source": body, "module": "Survey", "entry": "prog"}));
    assert_eq!(compiled["ok"], true, "{compiled}");

    let mut survey = String::from("{\"entries\": [");
    for rank in 0.. {
        if survey.len() > 13_600 {
            break;
        }
        if rank > 0 {
            survey.push(',');
        }
        survey.push_str(&format!(
            "{{\"rank\": {rank}, \"unit\": \"unit-{rank:04}\", \"members\": [\"a{rank}\", \"b{rank}\"], \
             \"statement\": \"a campaign worth \\u00e9 naming, number {rank}\"}}"
        ));
    }
    survey.push_str("], \"generated_at\": \"2026-09-29T00:00:00Z\"}");
    let prose = "The survey follows; every entry was read from the campaign ledger.\n".repeat(21);
    let reply = format!("{prose}REPORT-SURVEY: {survey}\n");
    assert!(reply.len() > 15_000, "{}", reply.len());

    let started = std::time::Instant::now();
    let read = ask(json!({"op": "start", "budget": null, "arg": text(reply.as_bytes())}));
    let elapsed = started.elapsed();
    assert_eq!((read["status"].as_str(), &read["value"]), (Some("done"), &nat(2)), "{read}");
    let broken = format!("{prose}REPORT-SURVEY: {}\n", &survey[..survey.len() - 1]);
    let refused = ask(json!({"op": "start", "budget": null, "arg": text(broken.as_bytes())}));
    assert_eq!(refused["value"], nat(1), "found, and refused as JSON: {refused}");
    assert!(elapsed < std::time::Duration::from_millis(500), "the read took {elapsed:?}");
    eprintln!("survey reply of {} bytes read in {elapsed:?}", reply.len());

    drop(stdin);
    child.wait().expect("vm_server exits");
}

/// A body that never ends is refused by the request's step budget, by name,
/// and the server goes on answering: a tail loop runs in constant space, so
/// nothing else would stop it.
#[test]
fn a_divergent_body_is_refused_by_the_request_budget_and_the_server_keeps_serving() {
    const BUDGET: u64 = 400_000_000;
    let mut child = Command::new(env!("CARGO_BIN_EXE_vm_server"))
        .env("X0K_VM_REQUEST_STEPS", BUDGET.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("vm_server starts");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: J| call(&mut stdin, &mut stdout, request);

    let spin = format!(
        "{ASKS}\nlet spin : Nat -> Nat\n  = fix fn self n -> self n\n\nlet prog : Nat\n  = req <- turn (spin 0) in\n    pure req\n"
    );
    let echo = format!("{ASKS}\nlet prog : Nat\n  = req <- turn 0 in\n    pure req\n");
    let compiled = ask(json!({"op": "compile", "source": spin, "module": "Spin", "entry": "prog"}));
    assert_eq!(compiled["ok"], true, "{compiled}");
    let started = std::time::Instant::now();
    let refused = ask(json!({"op": "start"}));
    assert_eq!(refused["ok"], false, "{refused}");
    let error = refused["error"].as_str().unwrap_or_default();
    assert_eq!(
        error,
        format!("vm_server request step budget exceeded (limit={BUDGET})"),
        "{refused}"
    );
    eprintln!("refused in {:?}", started.elapsed());

    let compiled = ask(json!({"op": "compile", "source": echo, "module": "Echo", "entry": "prog"}));
    assert_eq!(compiled["ok"], true, "{compiled}");
    let first = ask(json!({"op": "start"}));
    assert_eq!((first["status"].as_str(), &first["arg"]), (Some("pending"), &nat(0)), "{first}");
    let done = ask(json!({"op": "resume", "k": first["k"], "result": nat(9)}));
    assert_eq!((done["status"].as_str(), &done["value"]), (Some("done"), &nat(9)), "{done}");
    let _ = ask(json!({"op": "shutdown"}));
    let _ = child.wait();
}
