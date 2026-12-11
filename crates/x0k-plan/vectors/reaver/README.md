# Reaver adjudication cases

Hand-written Plan Assembler text, run against reaver to settle rows in
`corpora/x0k/implementation/plan-vm/adjudications.md` by **execution**
rather than by reading `Plan.hs`.

Reaver cannot yet consume the main corpus: it eats Plan Assembler text, and
the 23 value vectors are dumps (a value -> text *emitter* is the missing
piece, and Phase 4 builds the *reader*). These files are the manual
stand-in — small enough to write by hand, which is why they exist.

Run one with the flake's `plan-assembler` (`reaverPlanAssembler`, built from
`third-party/vendor-snapshots/reaver-f72fe24d.bundle`; kept out of the default
dev shell because it is a GHC package):

```
nix build .#reaver-plan-assembler -o /tmp/reaver
cp /tmp/reaver/share/reaver/boot.plan <dir-holding-these>/
/tmp/reaver/bin/plan-assembler <dir-holding-these> <stem>
```

`boot.plan` must sit alongside (the `@boot` prelude directive); the package
ships it under `share/reaver/`.

## The files

| File | Settles | Result |
|---|---|---|
| `d002_d003_trace.plan` | D-002 | `4` — reaver coerces a quoted-nat pin to 0, agreeing with marduk against legacy's `7` |
| `seq_ctrl.plan` | instrument | `42` — `Seq` works |
| `seq_pos.plan` | instrument | `"Error" "omega"` — **`Seq` really does force**; without this the next row proves nothing |
| `seq_quest.plan` | D-003 | `42` — forcing a stuck app does NOT force its argument |
| `d010_ctrl_m.plan` | instrument | `2` — reaver runs a **spec-form** `S0(2 …)` at all |
| `d010_l_field1.plan` | D-010 | `2` — field 1 is the **arity**, agreeing with `SPEC.txt` and us against marduk's `5` |
| `d010_l_field2.plan` | D-010 | `5` — field 2 is the **name** (marduk: `2`) |
| `d010_l_field3.plan` | D-010 | `(0 (0 0) (0 9))` — field 3 is the body; all three oracles agree |
| `d012_ctrl_terminates.plan` | instrument | `7` instantly — a terminating law returns, so a hang below is a hang |
| `d012_tail_loop.plan` | D-012a | **no output, killed at 120s** — reaver runs a tail loop forever |
| `d013_ctrl_trace.plan` | instrument | `5` — a well-formed BPLAN `Trace` returns its second argument |
| `d013_trace_strict.plan` | D-013 | **error** — reaver evaluates `Trace`'s first argument |
| `d013_seq_strict.plan` | D-013 | **error** — and `Seq` likewise, the twin we already matched |

## Why `Seq` and not `Trace`

`d002_d003_trace.plan` also contains a D-003 case, and reading its output
would have recorded the **wrong** answer. `(Trace x 0)` prints `(0 5)` — the
legacy-shaped result — because the printer deep-forces to render. That says
nothing about whether the *evaluator* forced the argument.

`Seq` is `x `seq` y` (`src/hs/Plan.hs:412`): WHNF, no printing. Pairing it
with a divergent `omega` turns "was the argument forced" into an observable
difference between an error and a `42`. `seq_pos.plan` exists solely to prove
the instrument can produce the error at all — a discriminator that cannot
fail is not a discriminator.

## Why three fields and not one

`d010_l_field1` alone would have been ambiguous: marduk returning `5` where
we return `2` is equally consistent with *shifted de Bruijn refs* and with
*transposed handler arguments*. Running all three refs separates them — a
shift moves every answer, a transposition moves two and leaves one fixed —
and `d010_ctrl_m.plan` is there because a discriminator that cannot fire
proves nothing: it establishes that reaver executes the spec-form eliminator
before any of its answers are read as evidence. Same discipline as `Seq`
above, for the same reason.
