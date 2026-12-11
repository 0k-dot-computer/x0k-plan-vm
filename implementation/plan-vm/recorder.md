# The recorder: what a server remembers of the requests behind it

```turtle folio:document
implementation:plan-vm\/recorder a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The retained grade for vm_server: a ring of the server's recent requests bounded by a byte budget, overwritten as it turns and surfaced whole when a request fails or a client asks, with the cost law that its size never depends on the work a request did." ;
    x0k:concerns "plan", "introspection", "recorder", "retention", "cost-laws" ;
    x0k:cites implementation:plan-vm\/vm-server,
        implementation:plan-vm\/machine ;
    x0k:constrainedBy architecture:graded-introspection,
        architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:8613c47a-3d27-4631-bf93-173763c7c5d8 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/recorder.rs" .
```

When a request to `vm_server` fails, the question is what led up to it,
and nobody had turned anything on. The journal answers for the
execution's boundary: which effect was asked and what it was answered.
It does not say what the server was asked in between, by whom, at what
cost, or what it answered the request before. A host that wants to know
has to have been logging already, at a volume chosen before the failure
was known to matter.

`x0k:architecture/graded-introspection` §5 names the alternative: the
**Retained** grade, a bounded ring of interior events that is always
written, costs a fixed amount of memory, and is read only when something
asks for it. The central idea is that the ring's size is a budget in
bytes and nothing else: a request that reduces for a hundred million
steps leaves the same row a request that reduces for ten does. So the
ring can always be on.

Alice's host compiles a method, starts it, and resumes it twice; the
third resume fails in the machine. She asks:

```json
{"op": "retained"}
```

and reads the five requests in order, the last with its failure's kind,
together with the same five as they stood at the moment of the failure,
which stays readable after the ring has turned past them.

## The contract

- **The heaviest laws beside it.** Where the server is built to profile
  (`observability`), the answer carries the thirty-two laws that have
  taken the most steps since the server started, by name with their
  steps and entries, and a surfaced copy carries them as they stood at
  its trigger. The profile is the machine's own
  (`x0k:implementation/plan-vm/machine`); it is read at a trigger or a
  request and at no other time. A build without it answers an empty table.
- **One row per request.** A row is the request's ordinal in this
  process, its verb, the execution it named, how it ended (a status or a
  failure's kind), the effect tag it stopped at, the steps and bytes it
  spent, and how long it took.
- **A byte budget, counted in columnar form.** A number is eight bytes
  whatever its value and a text is its length, so a row's size depends on
  its verb's and its execution's names and on nothing the request
  computed. The ring holds the newest rows that fit the budget
  (`X0K_VM_RETAINED_BUDGET`, default 256 KiB; `0` keeps none) and drops
  the oldest to make room. A row larger than the budget is not kept.
- **Surfaced on a trigger, otherwise overwritten.** When a request ends
  in a failure of the machine or of a bound (`evaluation`,
  `resource_limit`, `budget_exhausted`), the ring as it stands is copied
  aside with the trigger's name; a canary's divergence is an `evaluation`
  failure and surfaces as one. A request that answers but takes longer
  than the stall bound (`X0K_VM_RETAINED_STALL_MS`, default thirty
  seconds) surfaces it as a `stall`. The copy is replaced only by the
  next trigger. A client's `retained` request is the last trigger: it is
  answered the ring and the last surfaced copy.
- **Captures have their own byte budget, reported beside the ring's.**
  The snapshots a server keeps for later evaluation are bounded by the
  snapshot store's budget in serialized bytes
  (`x0k:implementation/plan-vm/vm-server`, `X0K_VM_SNAPSHOTS_BUDGET`),
  and the `retained` answer says that budget and what this server has
  counted against it. Retention is the two budgets together; neither
  grows with the work a request does.
- **Columnar.** The answer is column names and rows of values in that
  order, the shape the timeline's tables take
  (`x0k:architecture/observability-timeline` §13), so the same reader
  takes both.
- **Cost law.** What the recorder holds is bounded by the budget, never by
  the work a request does: two runs with the same requests, one of which
  reduces a hundred times the steps of the other, hold the same bytes.

## A row

<a name="chunk-recorder-row"></a><sub>[`src/recorder.rs`](../../crates/x0k-plan/src/recorder.rs) · `#recorder-row`</sub>

```rust {#recorder-row}
//! The recorder: `vm_server`'s retained ring of its recent requests
//! (`corpora/x0k/implementation/plan-vm/recorder.md`).

use std::collections::VecDeque;

use serde_json::{json, Value as J};

/// The columns of a retained row, in the order a row's values take.
pub const COLUMNS: [&str; 8] = ["request", "op", "execution", "outcome", "tag", "steps", "memory", "micros"];

/// One request as the ring keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The request's ordinal in this process, from 1.
    pub request: u64,
    pub op: String,
    pub execution: Option<String>,
    /// `pending`, `done`, `ok`, or the kind of the failure it ended in.
    pub outcome: String,
    /// The effect tag a pending answer stopped at.
    pub tag: Option<u64>,
    pub steps: u64,
    pub memory: u64,
    pub micros: u64,
}

impl Row {
    /// The row's size in columnar form: eight bytes a number, and a text's
    /// own length. Nothing a request computed is in it.
    pub fn bytes(&self) -> u64 {
        const NUMBERS: u64 = 5;
        8 * NUMBERS + (self.op.len() + self.execution.as_deref().map_or(0, str::len) + self.outcome.len()) as u64
    }

    fn values(&self) -> J {
        json!([self.request, self.op, self.execution, self.outcome, self.tag, self.steps, self.memory, self.micros])
    }

    /// Whether the request ended in a failure that surfaces the ring.
    pub fn triggers(&self) -> bool {
        matches!(self.outcome.as_str(), "evaluation" | "resource_limit" | "budget_exhausted")
    }
}
```

A row is read off the answer the server is about to send, so recording
asks the machine nothing and cannot fail a request:

<a name="chunk-recorder-read"></a><sub>[`src/recorder.rs`](../../crates/x0k-plan/src/recorder.rs) · `#recorder-read`</sub>

```rust {#recorder-read}
impl Row {
    /// The row for request number `request`, which asked `op` of
    /// `execution` and was answered `answer` after `micros`.
    pub fn of(request: u64, op: &str, execution: Option<&str>, answer: &J, micros: u64) -> Row {
        let outcome = match answer.pointer("/failure/kind").and_then(J::as_str) {
            Some(kind) => kind,
            None => answer.get("status").and_then(J::as_str).unwrap_or("ok"),
        };
        let spent = |resource: &str| answer.pointer(&format!("/spent/{resource}")).and_then(J::as_u64)
            .or_else(|| answer.pointer("/failure/consumed").and_then(J::as_u64).filter(|_| resource == "steps"))
            .unwrap_or(0);
        Row {
            request,
            op: op.to_string(),
            execution: execution.map(str::to_string),
            outcome: outcome.to_string(),
            tag: answer.get("tag").and_then(J::as_u64),
            steps: spent("steps"),
            memory: spent("memory"),
            micros,
        }
    }
}
```

## The ring

The ring is the newest rows that fit. Keeping a row drops the oldest
until it does; a row that triggers copies the ring aside after it is
kept, so the copy ends with the failure.

<a name="chunk-recorder-ring"></a><sub>[`src/recorder.rs`](../../crates/x0k-plan/src/recorder.rs) · `#recorder-ring`</sub>

```rust {#recorder-ring}
/// The default budget of the retained ring, in bytes.
pub const DEFAULT_BUDGET: u64 = 256 * 1024;

/// How long a request may take before the ring is surfaced as a stall:
/// thirty seconds, in microseconds.
pub const DEFAULT_STALL_MICROS: u64 = 30_000_000;

/// One law as the machine's profile counts it: its name, the steps taken
/// inside it and not inside a law it called, and how often it was entered.
pub type LawRow = (String, u64, u64);

/// The columns of a law row.
pub const LAW_COLUMNS: [&str; 3] = ["law", "steps", "entries"];

/// The most laws a table holds: the heaviest, by steps.
pub const LAW_ROWS: usize = 32;

/// A ring surfaced by a trigger: what it held then, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surfaced {
    pub trigger: String,
    /// The request that triggered it.
    pub request: u64,
    pub rows: Vec<Row>,
    /// The heaviest laws since the server started, as they stood then.
    pub laws: Vec<LawRow>,
}

/// The retained ring: recent rows within a byte budget, and the last
/// surfaced copy.
#[derive(Debug)]
pub struct Recorder {
    budget: u64,
    /// The microseconds past which a request that answered counts as a stall.
    stall: u64,
    held: u64,
    rows: VecDeque<Row>,
    surfaced: Option<Surfaced>,
    requests: u64,
}

impl Recorder {
    pub fn new(budget: u64) -> Recorder {
        Recorder { budget, stall: DEFAULT_STALL_MICROS, held: 0, rows: VecDeque::new(), surfaced: None, requests: 0 }
    }

    /// The same recorder, calling a request a stall past `micros`.
    pub fn stalling_at(mut self, micros: u64) -> Recorder {
        self.stall = micros;
        self
    }

    /// The process's recorder: `X0K_VM_RETAINED_BUDGET` bytes, or the
    /// default when it is unset or not a number.
    pub fn from_env() -> Recorder {
        let number = |name: &str| std::env::var(name).ok().and_then(|value| value.trim().parse::<u64>().ok());
        Recorder::new(number("X0K_VM_RETAINED_BUDGET").unwrap_or(DEFAULT_BUDGET))
            .stalling_at(number("X0K_VM_RETAINED_STALL_MS").map_or(DEFAULT_STALL_MICROS, |ms| ms.saturating_mul(1000)))
    }

    /// The ordinal the next request takes.
    pub fn next_request(&mut self) -> u64 {
        self.requests += 1;
        self.requests
    }

    /// The bytes the ring holds, by [`Row::bytes`].
    pub fn bytes(&self) -> u64 {
        self.held
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter()
    }

    /// Keep `row` with no law table to surface beside it.
    pub fn keep(&mut self, row: Row) {
        self.keep_with(row, Vec::new);
    }

    /// Keep `row`, dropping the oldest rows until it fits, and surface the
    /// ring when the row is a trigger, with the heaviest of the laws `laws`
    /// answers. `laws` is asked only then.
    pub fn keep_with(&mut self, row: Row, laws: impl FnOnce() -> Vec<LawRow>) {
        // A failure names itself; a request that answered, and took longer
        // than the stall bound to do it, is a stall.
        let trigger = if row.triggers() { Some(row.outcome.clone()) }
            else if row.micros >= self.stall { Some("stall".to_string()) }
            else { None };
        let (size, trigger) = (row.bytes(), trigger.map(|trigger| (trigger, row.request)));
        if size <= self.budget {
            while self.held + size > self.budget {
                match self.rows.pop_front() {
                    Some(oldest) => self.held -= oldest.bytes(),
                    None => break,
                }
            }
            self.held += size;
            self.rows.push_back(row);
        }
        if let Some((trigger, request)) = trigger {
            self.surfaced = Some(Surfaced { trigger, request, rows: self.rows.iter().cloned().collect(),
                laws: heaviest(laws()) });
        }
    }

    /// The `retained` verb's answer with no law table.
    pub fn answer(&self) -> J {
        self.answer_with(Vec::new())
    }

    /// The `retained` verb's answer: the ring, its budget, the last
    /// surfaced copy, and the heaviest of `laws` as they stand now and as
    /// they stood at the trigger, each as columns and rows.
    pub fn answer_with(&self, laws: Vec<LawRow>) -> J {
        let table = |rows: &mut dyn Iterator<Item = &Row>| rows.map(Row::values).collect::<Vec<J>>();
        let law_table = |laws: &[LawRow]| json!({"columns": LAW_COLUMNS, "rows": laws});
        json!({
            "ok": true,
            "columns": COLUMNS,
            "rows": table(&mut self.rows.iter()),
            "budget": self.budget,
            "bytes": self.held,
            "requests": self.requests,
            "laws": law_table(&heaviest(laws)),
            "surfaced": self.surfaced.as_ref().map(|surfaced| json!({
                "trigger": surfaced.trigger,
                "request": surfaced.request,
                "rows": table(&mut surfaced.rows.iter()),
                "laws": law_table(&surfaced.laws),
            })),
        })
    }
}

/// The [`LAW_ROWS`] heaviest of `laws`, heaviest first.
fn heaviest(mut laws: Vec<LawRow>) -> Vec<LawRow> {
    laws.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    laws.truncate(LAW_ROWS);
    laws
}
```

## What holds it to the contract

<a name="chunk-recorder-tests"></a><sub>[`src/recorder.rs`](../../crates/x0k-plan/src/recorder.rs) · `#recorder-tests`</sub>

```rust {#recorder-tests}
#[cfg(test)]
mod tests {
    use super::*;

    fn row(request: u64, steps: u64, outcome: &str) -> Row {
        Row { request, op: "resume".into(), execution: Some("alice".into()), outcome: outcome.into(),
            tag: Some(1), steps, memory: steps * 24, micros: steps / 17 }
    }

    #[test]
    fn the_ring_holds_the_newest_rows_within_its_budget() {
        let size = row(1, 1, "pending").bytes();
        let mut ring = Recorder::new(3 * size + size / 2);
        for request in 1..=10 {
            ring.keep(row(request, request, "pending"));
            assert!(ring.bytes() <= 3 * size + size / 2, "never past the budget");
        }
        assert_eq!(ring.rows().map(|row| row.request).collect::<Vec<_>>(), [8, 9, 10]);
        assert_eq!(ring.bytes(), 3 * size);
        let mut none = Recorder::new(0);
        none.keep(row(1, 1, "pending"));
        assert_eq!((none.rows().count(), none.bytes()), (0, 0), "a budget of nothing keeps nothing");
    }

    /// The cost law: the same requests hold the same bytes whether each
    /// reduced ten steps or a hundred times a thousand.
    #[test]
    fn what_the_ring_holds_does_not_depend_on_the_work_a_request_did() {
        let held = |steps: u64| {
            let mut ring = Recorder::new(DEFAULT_BUDGET);
            for request in 1..=500 {
                ring.keep(row(request, steps * request, if request % 97 == 0 { "evaluation" } else { "pending" }));
            }
            (ring.bytes(), ring.rows().count(), ring.surfaced.as_ref().map(|surfaced| surfaced.rows.len()))
        };
        assert_eq!(held(10), held(100_000), "a hundredfold and more of the steps, and not a byte");
    }

    #[test]
    fn a_failure_surfaces_the_ring_as_it_stood_and_the_ring_turns_on() {
        let size = row(1, 1, "evaluation").bytes();
        let mut ring = Recorder::new(4 * size);
        for request in 1..=3 {
            ring.keep(row(request, 5, "pending"));
        }
        ring.keep(row(4, 5, "evaluation"));
        for request in 5..=9 {
            ring.keep(row(request, 5, "done"));
        }
        let said = ring.answer();
        assert_eq!(said["columns"], json!(COLUMNS));
        assert_eq!(said["rows"].as_array().unwrap().len(), 4, "the ring has turned past the failure");
        assert_eq!(said["rows"][0][0], 6);
        let surfaced = &said["surfaced"];
        assert_eq!((&surfaced["trigger"], &surfaced["request"]), (&json!("evaluation"), &json!(4)));
        let kept: Vec<u64> = surfaced["rows"].as_array().unwrap().iter().map(|row| row[0].as_u64().unwrap()).collect();
        assert_eq!(kept, [1, 2, 3, 4], "what led up to it, ending with it");
        assert_eq!(surfaced["rows"][3][3], "evaluation");
    }

    #[test]
    fn a_trigger_keeps_the_heaviest_laws_as_they_stood_and_asks_for_them_only_then() {
        let asked = std::cell::Cell::new(0);
        let laws = |scale: u64| {
            asked.set(asked.get() + 1);
            (0..40u64).map(|n| (format!("law_{n:02}"), n * scale, n)).collect::<Vec<LawRow>>()
        };
        let mut ring = Recorder::new(DEFAULT_BUDGET);
        ring.keep_with(row(1, 5, "pending"), || laws(1));
        assert_eq!(asked.get(), 0, "a request that triggers nothing reads no profile");
        ring.keep_with(row(2, 5, "evaluation"), || laws(10));
        assert_eq!(asked.get(), 1);
        let said = ring.answer_with(laws(100));
        let rows = |pointer: &str| said.pointer(pointer).and_then(J::as_array).cloned().unwrap_or_default();
        assert_eq!(said["laws"]["columns"], json!(LAW_COLUMNS));
        assert_eq!(rows("/laws/rows").len(), LAW_ROWS, "the heaviest, and no more");
        assert_eq!(rows("/laws/rows")[0], json!(["law_39", 3900, 39]), "as they stand now");
        assert_eq!(rows("/surfaced/laws/rows")[0], json!(["law_39", 390, 39]), "and as they stood at the failure");
        assert_eq!(rows("/surfaced/laws/rows").len(), LAW_ROWS);
        assert_eq!(ring.answer()["laws"]["rows"], json!([]), "a build that keeps no profile has an empty table");
    }

    #[test]
    fn a_request_that_took_too_long_surfaces_the_ring_as_a_stall() {
        let mut ring = Recorder::new(DEFAULT_BUDGET).stalling_at(1_000);
        let took = |request: u64, micros: u64| Row { micros, ..row(request, 5, "pending") };
        ring.keep(took(1, 999));
        assert!(ring.surfaced.is_none(), "under the bound is no stall");
        ring.keep(took(2, 1_000));
        let surfaced = ring.surfaced.clone().expect("a stall surfaces the ring");
        assert_eq!((surfaced.trigger.as_str(), surfaced.request, surfaced.rows.len()), ("stall", 2, 2));
        ring.keep(Row { micros: 5_000, ..row(3, 5, "evaluation") });
        assert_eq!(ring.surfaced.as_ref().unwrap().trigger, "evaluation", "a failure names itself, however long it took");
        assert_eq!(Recorder::new(1).stall, DEFAULT_STALL_MICROS);
    }

    #[test]
    fn a_row_is_read_off_the_answer_the_server_sends() {
        let pending = json!({"ok": true, "status": "pending", "tag": 3, "k": 9, "spent": {"steps": 40, "memory": 800}});
        let read = Row::of(7, "resume", Some("alice"), &pending, 12);
        assert_eq!(read, Row { request: 7, op: "resume".into(), execution: Some("alice".into()),
            outcome: "pending".into(), tag: Some(3), steps: 40, memory: 800, micros: 12 });
        let failed = json!({"ok": false, "error": "no", "failure": {"kind": "budget_exhausted", "consumed": 99}});
        let read = Row::of(8, "start", None, &failed, 1);
        assert_eq!((read.outcome.as_str(), read.steps, read.triggers()), ("budget_exhausted", 99, true));
        assert!(!Row::of(9, "hello", None, &json!({"ok": true}), 0).triggers());
    }
}
```

## Derived detail costs the window

The other half of the cost law is about what is not kept. Detail about
the inside of a segment is never recorded; it is derived when asked, by
running a fork from the nearest held boundary
(`x0k:implementation/plan-vm/vm-server`, "Evaluating at a cut"). So it
costs the window re-run and nothing of what came before the boundary:
two executions that differ a hundredfold in the work done before their
first held boundary answer the same question from it at the same cost.
The test runs both on a real server and compares what the fork spent.

<a name="chunk-recorder-detail-test"></a><sub>`../../quarantine/x0k-vm-host/tests/recorder_detail.rs` · `#recorder-detail-test`</sub>

```rust {#recorder-detail-test file=../../quarantine/x0k-vm-host/tests/recorder_detail.rs}
//! Derived detail costs the re-run window, never the work before the cut
//! (`corpora/x0k/implementation/plan-vm/recorder.md`, "Derived detail
//! costs the window").

use std::path::{Path, PathBuf};

use serde_json::{json, Value as J};
use x0k_journal::admit::JsonRow;
use x0k_journal::{ExecId, FileJournal, JournalStore};
use x0k_plan::codec::{decode_ctor, dump_data_table, load_table};
use x0k_vm_host::host::{Answer, ChildWire, Program, SnapshotIndex, VmHost, Wire};
use x0k_plan::value::nat_u;

/// A method that works for as long as it is told before it first asks,
/// then asks twice.
const SLOW: &str = "\
external mod Reaver.BPLAN {
  add : Nat -> Nat -> Nat
  sub : Nat -> Nat -> Nat
}

eff Oracle {
  ask : Nat -> Nat
}

let burn : Nat -> Nat -> Nat
  = fn n -> fn acc -> match n {
      | 0 -> acc
      | _ -> burn (Reaver.BPLAN.sub n 1) (Reaver.BPLAN.add acc 1)
    }

let slow : Nat -> Nat
  = fn work -> (
      first <- ask (burn work 0) in
      second <- ask first in
      pure (Reaver.BPLAN.add first second))
";

fn servitor() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).ancestors().nth(4)
        .expect("the crate sits four levels under the checkout").join("substrate/cells/servitor")
}

fn nat(table: &J) -> u64 {
    let (n, _) = decode_ctor(&load_table(table).unwrap()).unwrap();
    u64::try_from(&n).unwrap()
}

/// Run `slow` on `work` to its end in `dir`, and answer what the whole run
/// spent before its first held boundary and what a fork from that boundary,
/// answered 5, spends.
fn fork_cost(dir: &Path, work: u64) -> (u64, u64) {
    std::env::set_var("SERVITOR_ROOT", servitor());
    std::env::set_var("X0K_VM_SNAPSHOTS", dir.join("snapshots"));
    let server = &Path::new(env!("CARGO_BIN_EXE_vm_host")).with_file_name("vm_server");
    let journal = FileJournal::open(dir.join(format!("{work}.jsonl"))).unwrap();
    let execution = ExecId::new(format!("slow-{work}"));
    let method = Program { source: SLOW, module: "Oracle", entry: "slow" };
    let before = std::cell::Cell::new(0u64);
    let mut wire = ChildWire::spawn(server).unwrap();
    let answer = VmHost::new().index(SnapshotIndex::at(dir.join(format!("{work}.index"))))
        .bind_effect("ask", |_, arg| {
            if before.get() == 0 {
                before.set(nat(arg));
            }
            Ok(Answer { value: dump_data_table(&nat_u(5)).unwrap(), recorded: None })
        })
        .run(&mut wire, &journal, &execution, &method, Some(&dump_data_table(&nat_u(work)).unwrap())).unwrap();
    assert_eq!((nat(&answer), before.get()), (10, work), "the method burned what it was told, then asked");
    let held = JournalStore::read(&journal, &execution, 0, u64::MAX).unwrap().into_iter()
        .find_map(|row| row.row.data().and_then(|data| data["snapshot"].as_str().map(str::to_string)))
        .expect("the first boundary is held");
    let fork = wire.call(json!({"op": "evaluate", "snapshot": held, "result": dump_data_table(&nat_u(5)).unwrap()})).unwrap();
    assert_eq!((&fork["status"], &fork["fork"]), (&json!("pending"), &json!(true)), "{fork}");
    (work, fork["spent"]["steps"].as_u64().expect("a fork says what it spent"))
}

#[test]
fn a_fork_costs_its_window_whatever_was_done_before_the_cut() {
    let dir = tempfile::tempdir().unwrap();
    let (little, after_little) = fork_cost(dir.path(), 50);
    let (much, after_much) = fork_cost(dir.path(), 5_000);
    assert!(much >= 100 * little, "the work before the cut differs a hundredfold");
    assert_eq!(after_little, after_much, "and the fork from the cut costs the same steps");
    assert!(after_much > 0 && after_much < 5_000, "the window, not the history: {after_much}");
}
```

## What is open

- **The law table is the process's, not a request's.** It says which laws
  have cost most since the server started, at the trigger and now. It
  does not say which laws one request spent its steps in; that is the
  difference of two readings, which nothing takes.
- **A stall is seen only once it ends.** The trigger fires when a slow
  request answers. A request that never answers surfaces nothing, since
  the server is one thread and is inside it.
- **Captures and the ring are two budgets, not one.** §5 counts held
  captures against the ring's budget. Here the snapshot store keeps its
  own, far larger, and held suspensions are bounded by count
  (`HANDLES_HELD`) and are not serialized to be measured.
- **Derived detail is a question, not a table.** A fork answers where it
  stops and what it spent; nothing writes the steps between in columnar
  form or caches them.
- **Not on the timeline.** The answer has the timeline's columnar shape
  and is read by asking the server; nothing registers it as a table in a
  query session.
