# x0k-plan — the Rust PLAN evaluator

The **Rust PLAN evaluator** decided in
`corpora/x0k/decisions/architecture/surfaces/gallowglass-substrate.md`: one evaluator shared by
every x0k assembly, byte-compatible by invariant. Canonical home is this
workspace crate; per the operator's crate-home decision (2026-07-18) the
sources are being converted to literate documents at
`knowledge/implementation/plan-vm/` that tangle over this crate, and the
eventual **upstream gallowglass contribution** (their `ROADMAP.md` § "Rust
VM" names it, post-1.0) is a projection cut from the tangled source once the
layout conversation with the maintainer happens (working clone
`~/src/gallowglass-pr`, per the `upstreaming` skill). The evaluator core
(`src/value.rs`, `src/eval.rs`) keeps zero l30 dependencies (num-bigint +
serde_json + blake3 only) so that lift stays verbatim.

The `.rs` bodies here are the interim form, moved verbatim from the staging
spike (`staging/gallowglass-vm`, retired) and pending literate conversion —
see the plan-vm cone under grove intent `dd6aacba`.

## What defines correct

The contract suite. `corpora/x0k/implementation/plan-vm/contract.md` states
what this evaluator promises from the frozen PLAN core, natural-number
algebra, the codec and seed definitions and the machine's own invariants, and
tangles `tests/contract.rs` from those clauses. It is the only always-on
check: `cargo test -p x0k-plan`, and the gate.

The evaluator began as a port of gallowglass's legacy Python backend
(`dev/harness/bplan.py`), held byte-equal to it by the differential harness.
That lane was retired on 2026-09-26. What it checked is frozen as data: every
vector in `vectors/*.json` has a record in `vectors/frozen/` holding its
normal form or error kind, canonical bytes, seed bytes, pin id and re-save
bytes, or, for a cog, its compiled bundle, event stream and per-boundary
canonical bytes. Clause Z1 of the contract suite holds the engine to them.

## Layout

- `src/value.rs` — the four constructors (Pin/Law/App/Nat), BigUint nats.
- `src/eval.rs` — graph reduction: arity/apply/exec/op/match/kal/judge/
  bevaluate, BPLAN op-66 named prims + the Elim intercept, explicit RPLAN refusal. A
  faithful port of `bplan.py` (jetless), rule for rule, run as an explicit-stack
  machine (see the spec note below).
- `src/codec.rs` — the `dump_value` data codec (journal-identical) plus a
  harness-only full-value codec (laws/pins, DAG sharing) used to move
  compiled programs from the Python compiler into this evaluator.
- `src/seed.rs` — the xocore-tech/PLAN seed-format serializer (`save_seed`)
  and pin content-addressing (`compute_pin_id`, BLAKE3-256 per
  spec/07-seed-format.md §10), differentially byte-checked against
  gallowglass's `dev/harness/seed.py` + `bootstrap/pin.py`.
- `src/bin/differ.rs` — the differential harness against reaver, on
  demand (see below).
- `oracle/reaver/` — the reaver oracle: reaver's own `Types`/`Print`/`Plan`
  modules under a thin JSON-line protocol main, built by the flake as
  `reaver-oracle`.
- `oracle/spec/` — the tie-breaker: the specification's own reference
  interpreter, `spec/Plan.hs` from the plan bundle, under the same protocol,
  built by the flake as `spec-oracle`. Both mains share `oracle/OracleJson.hs`.
- `vectors/*.json` — vector corpus: hand-written PLAN values (`kind:
  "value"`) and Gallowglass cog programs driven through the effect protocol
  (`kind:"cog"`), including a snapshot of servitor's production
  `orchestrator/strategies.gls`. `vectors/frozen/` holds each vector's
  frozen observations (contract clause Z1).

## Running the differential harness

The harness runs the corpus through reaver — upstream's Haskell PLAN
implementation, the one the spec was frozen from, which shares no code with
this one — and through this crate, and reports where the normal forms differ.
It is an **on-demand tool**, outside every default test path, the gate and
CI. No Python runs anywhere in it: marduk, the Python runtime that was the
oracle until 2026-09-26, was retired that day, with the sidecar that served
it.

Run it when you change evaluator semantics — reduction, codec or seed
identity, the compiled-law and in-place rewrites, a new jet's first
registration — when you add a D-0xx adjudication, for a fuzz campaign, and
when triaging a suspected divergence. A performance-only change that keeps
step counts identical does not need it. The contract chapter states this
list normatively, in § "When the independent oracle runs".

It needs the `reaver-oracle` binary: `nix build .#reaver-oracle`, then pass
`--reaver result/bin/reaver-oracle` or set `X0K_REAVER_ORACLE`. On arca a
built one is kept under the GC root `~/.local/state/x0k-reaver-oracle/result`.
Heavy runs go through `tools/heavy`.

```
cargo run --bin differ                          # corpus; exit 0 iff all agree
cargo run --bin differ -- --fuzz 42 --fuzz-count 500   # seeded fuzz vs reaver
cargo run --bin differ -- --fuzz-pure 42        # contract-law fuzz, no oracle
cargo run --bin differ -- --freeze-bundles      # compile a new cog's bundle, no oracle
cargo run --release --bin differ -- --bench c09_strategies_converge
```

The corpus run compares normal forms, after forcing every redex the Rust
normal form still holds, because reading a reaver value back forces all of
it. Cog vectors are skipped (the oracle has no effect-protocol lane), and
both-error agreements are counted but loudly annotated. Beside the live
comparison it prints how many of reaver's answers equal the frozen records.
The first run after D-028 and D-030 (2026-09-26, reaver `f72fe24d`) is the
expected shape of a clean one: 37 of 38 value vectors agree live, 10 of them
because both engines refuse, and v39 fails because reaver has no `Fixed`
(D-020). Against the frozen records, reaver agrees on 34 and disagrees on
four: v39, and v24, v25 and v27, whose records hold redexes `E` leaves
unreduced and reaver cannot represent (D-003, D-007). Any other failure is new.

Where reaver and plan-vm disagree, live or against the record, the harness
runs a third engine, `spec/Plan.hs`, and ends with a three-way table:
plan-vm / reaver / spec-Plan.hs, and which of the two the spec interpreter
agrees with. It needs `nix build .#spec-oracle`, passed as `--spec
result/bin/spec-oracle` or `X0K_SPEC_ORACLE`; `--spec-oracle` runs it on every
vector. Plan.hs has only the core's three primitives, so it answers "not run"
for anything that applies BPLAN or RPLAN, and for the opcode pins its
convention reads differently from `SPEC.txt`'s (the header of
`oracle/spec/SpecOracle.hs` says exactly where it stops). On the corpus it runs
13 of 38 value vectors. Its answer is evidence for a ruling, not the ruling.

**Fuzz mode** (`--fuzz <seed>`, seed mandatory and echoed — reproducible by
construction) generates random PLAN values and small random law programs —
BPLAN prim calls (right and deliberately-wrong arity), canonical opcode forms,
random laws over the de Bruijn body grammar, pins, raw stuck apps — and
compares each through both lanes. Divergences are greedily minimized and
reported with the minimized case's own reason. `--fuzz-form legacy` generates
the direct `<1>`/`<2>` dispatch forms instead of the spec's (D-001). Shift
prims only get small literal shift counts.

**Adding a vector.** Write `vectors/<name>.json`; for a cog, run
`--freeze-bundles` to compile its bundle into `vectors/frozen/<name>.json`
with the self-hosted compiler of record (`third-party/gallowglass/compiler/dist/Compiler.plan`).
Run the harness on it, adjudicate any disagreement, then freeze the
observations: `X0K_PLAN_VM_REBASELINE=1 cargo test -p x0k-plan --test
contract z1_`. Read the diff before committing it.

## Status (2026-07-18, session 2, against the since-retired legacy lane): 30/30 vectors green, byte-level deep

Corpus: 30/30 with 40 canonical-byte (journal-hash preimage) assertions.
Fuzz: seeds 1, 7, 42, 20260718 x 500 cases — zero divergences on the
explicit-stack machine, with per-seed match/both-error tallies identical to
the recursive evaluator it replaced (behavioral equivalence on 2000 random
cases). The one divergence fuzz ever caught was the machine rewrite
dropping Unpin's combine arm — pinned as `vectors/v21_unpin_regr.json`.

Implemented: PLAN core WHNF reduction; law bodies (de Bruijn refs, `(0 f
x)` apply, `(0 x)` quote, `(1 v k)` lets); opcodes 0/1/2 via pins; BPLAN
op-66 named prims Pin/Law/Elim/Inc/Dec/Force/Add/Sub/Mul/Div/Mod/Eq/Cmp/
Lsh/Rsh/Bex/Type/IsPin/IsLaw/IsApp/IsNat/Hd/Sz/Unpin/Seq/Trace plus the
no-eval Elim intercept; bounded fixed-point x0k extensions; explicit
RPLAN op-82 refusal; data codec; effect
drive loop.

Session 2 additions: seed-format serialization + BLAKE3 pin ids
(`src/seed.rs`), asserted byte-identical against the real `save_seed` on
every value vector and every fuzz case (2500 cases, 5 seeds — the seed
check runs even on cases whose *evaluation* errors on both lanes).

Also implemented since: jets — an opt-in, content-identity-keyed
acceleration layer (`src/eval.rs`, gated by canary mode and
`tests/jets.rs`; the registry ships empty, so every parity lane still
runs jetless) — and seed *loading* (`load_seed` alongside `save_seed`
and the PinId hash in `src/seed.rs`).

Not implemented (explicit): Plan Assembler text format; RPLAN
I/O ops; recursion-limit edge parity (depth
errors agree in kind, not message); shift counts beyond u64.

## Findings from the port (spec notes)

- The vendored `spec/SPEC.txt` rules (E/A/H/I/R/S/C/N/X/B/L/J) describe
  in-place graph mutation (`o#x`); the legacy Python evaluator is a pure
  recursive normalizer with object-identity reuse instead. Results agree;
  cost model differs. The upstream Rust VM should do real in-place update —
  the parity seam only observes results and journal bytes, so that freedom
  is available.
- Law construction has two entry paths and one rule. The core
  `S0(1 a m b) = Ea; J(Na+1)mb` and BPLAN's `(<66> ("Law" a m b))` both take
  `(arity, name, body)`, evaluate their fields and add one to the arity
  (Plan.hs `op 66`, self-slot reservation). The port once had a third: a
  bare-nat `"Law"` intercept from legacy `_bop` with no `+1` and no
  evaluation, recorded here as deliberate. It was a side effect of a
  performance routing, and adjudication D-028 removed it on 2026-09-26, with
  the matching `Pin` intercept (D-031).
- `nat()` unwraps quoted-nat pins (`P(N(k))` → `k`) in arithmetic ops — an
  encoding leak of the compiler's `body_nat` quoting, load-bearing for
  compiled code.
- Gallowglass parser quirk found while authoring vectors: **single-letter
  do-bind variables fail to parse** (`(r ← ask h in …)` →
  `expected ')' got '←'`; `r1` works). Upstream issue candidate.
- **Seed bytes (and so PinIds) are sharing-sensitive**: `seed.py` dedups
  table cells by `id()`, so two structurally equal values with different
  internal sharing serialize differently. spec/07-seed-format.md §10 calls
  the serialization "deterministic by construction" — true per heap, not
  per value. Differential seed checks therefore run on values loaded from
  the same dump (identical sharing by construction), never on
  evaluator-produced NFs. Upstream issue candidate.
- **Sharper still**: `seed.py` makes a *fresh* `P(1)` per law but its
  `_live` keepalive is never appended to, so a sibling law's `P(1)` reuses
  the just-freed CPython address and accidentally dedups onto the previous
  law's row, while nested laws (overlapping lifetimes) each get their own
  row. The de-facto canonical bytes encode obmalloc freelist behavior:
  one `(MkPin 1)` row per law-nesting depth. `src/seed.rs` reproduces that
  rule (found as a 2-vector byte divergence: v07, v18; pinned by
  `v22_seed_law_dedup`). Upstream should define the canonical dedup and
  fix `_live`. Prime upstream issue candidate.
- `bevaluate` forces to full normal form (name and body of laws included),
  not WHNF; `Seq`/`Trace` return their second argument unforced.
- The evaluator is an explicit-stack machine (defunctionalized
  continuations in `eval.rs`), not native recursion — O(1) native stack, no
  giant-thread-stack workaround. Parity wrinkle: the machine would run tail
  loops (`L x = L x`) in constant space, but CPython has no TCO and raises
  `RecursionError` at sys.recursionlimit — so every `exec` pushes a
  passthrough `K::FrameEnd` marker, making live exec nesting occupy
  work-stack slots exactly as `_bexec` frames occupy the Python stack, and
  `WORK_STACK_LIMIT` plays sys.recursionlimit's role. Depth-limit errors
  agree in kind, not message or threshold. `bevaluate`'s own PLAN-level
  `DEPTH_LIMIT` (100k) is per-frame, as in the original.

## Remaining to full bevaluate parity (estimate)

The evaluator core already covers everything servitor's cogs exercise
today (the production orchestrator cog runs identically), and session 2
landed the journal-hash-level byte assertions, fuzz-scale differential
coverage, the explicit-stack machine, and seed-format + BLAKE3 pin
content-addressing. Remaining: (1) an independent Rust-side journal hash
(today byte-identity of the preimage carries the hash claim; the oracle's
python lacks blake3 so its pin ids are the non-spec sha256 fallback —
cross-check the hash itself once blake3 is importable there); (2)
compiled-source fuzzing (random Gallowglass programs through the real
compiler, not just random PLAN terms and laws); (3) seed *loading* +
round-trip; (4) the upstream-facing half: Plan.hs conformance vectors, the
seed-dedup canonicalization conversation, and the layout/PR conversation
with the maintainer.
