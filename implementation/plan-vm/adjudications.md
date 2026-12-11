# Adjudication ledger

```turtle folio:document
implementation:plan-vm\/adjudications a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Every disagreement between this evaluator and an independent oracle, or between the oracles, and how each was ruled from `SPEC.txt` with the vector that pins it: the record the frozen corpus is re-frozen against." ;
    x0k:concerns "plan", "gallowglass", "conformance", "adjudication", "verification" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:95f0c60e-feeb-4317-b5d3-55e6def18fff ;
    x0k:cites implementation:plan-vm\/contract,
        implementation:plan-vm\/machine .
```

Every place the three oracles disagree, and how the disagreement was ruled.

This file is the ADR's own machinery finally running. From
`gallowglass-substrate.md` § "PLAN is a specification":

> A case the reference cannot decide — upstream's own two evaluators
> disagree on a documented codec case, and there will be others — is
> adjudicated *in the artifact*, as a reviewed decision recorded with the
> vector that pins it… Until adjudicated, the artifact names the case as
> ambiguous — a statement no reference-implementation parity target can make.

**Authority runs one way.** An engine behavior the vectors do not license is
a defect. A ruling is not "whichever oracle we like"; it is a reading of
`SPEC.txt`, with the vector that pins it.

## How to add a row

One section per divergence. Never delete a row — supersede it, so a reversed
ruling stays legible.

```markdown
### D-NNN — <one-line description>

- **Vector:** `x0k-plan/vectors/<file>.json` (minimal reproducer)
- **Sides:** legacy → X, marduk → Y, reaver → Z, plan-vm → W
- **Governing rule:** `SPEC.txt` rule <R>, or `NONE — the spec does not decide`
- **Status:** `open` | `ruled` | `ambiguous` | `superseded by D-MMM`
- **Ruling:** <what the artifact says, and why>
- **Consequence:** <what changed in plan-vm, if anything>
- **Upstream:** <issue/PR link, or `not filed`>
```

`ambiguous` is a **legitimate terminal state** for a case the spec genuinely
does not decide. Recording it honestly beats picking a winner silently — that
is the whole reason this file exists.

## Rows

**Operator decision, 2026-08-26 — delete, don't mode.** Every Consequence
below that says "mode-scoped" is superseded by this: there is one evaluator
and it obeys the spec. Legacy behaviour is preserved as a *pre-Spec binary*
kept for comparison, and as the differ's legacy oracle lane — not as a branch
inside the runtime. The rows are left as written rather than edited, because
the reasoning that led to the mode is part of the record; this note is the
supersession.

First populated 2026-08-26, by the first run of the corpus against a second
oracle. 23 value vectors, legacy vs marduk: **16 agree, 7 diverge**, and the
seven are two mechanisms, not seven. The ADR's adjudication machinery had
never fired before this run, for the reason the ADR gave: with one oracle
there is nothing to disagree with.

### D-001 — `<1>` / `<2>` direct-dispatch opcode pins are not in the spec

- **Vector:** `x0k-plan/vectors/v04_op_pin.json` — `(<0> 7)`, three nodes,
  the smallest case. Same mechanism: `v05_op_law` (`<1>`), `v06_elim_nat`,
  `v07_elim_app_scrutinee`, `v17_elim_pin`, `v18_elim_law` (`<2>`).
- **Sides:** legacy → evaluates; marduk → `PlanError("S: unknown outer
  opcode", 1|2)` and `("S0: unknown inner opcode", 7)`; reaver → has no
  `op 1` or `op 2` clause at all (`src/hs/Plan.hs:329-331`); plan-vm →
  evaluates, having been ported from legacy.
- **Governing rule:** `SPEC.txt` `X[<o:@> x, e] = Ex; Sox` together with the
  S rules — and **only `S0` is defined**:

      S0(0 i)           = Ei; <i>
      S0(1 a m b)       = Ea; J(Na+1)mb
      S0(2 p l a z m o) = Eo; Cplazmo

  0, 1 and 2 are INNER opcodes under the single core dispatcher `<0>`. There
  is no `S1` and no `S2`. Checked in all four copies carried in this tree —
  `vendor/plan/spec/SPEC.txt`, `SPEC-1c.txt`, `SPEC-2c.txt`, and reaver's
  `doc/plan-spec.txt` — which agree verbatim. This is not a case the
  reference cannot decide; it is one the reference decides unanimously.
- **Status:** `ruled`
- **Ruling:** **Legacy is the outlier and legacy is wrong.** `<1>` and `<2>`
  as outer opcodes are an extension with no license anywhere in the spec, and
  `<0>` is licensed but means something different: the spec's `<0>` is the
  core *dispatcher*, whose single argument is an `(inner …)` spine, whereas
  legacy's `<0>` is the Pin *constructor* applied directly. Both
  spec-carrying implementations reject the legacy form, independently, in two
  languages.
- **Consequence:** Nothing changes in plan-vm yet, and that restraint is the
  point — the divergence is now attributed, and the fix belongs to the mode
  split (`49f7460c`, Phase 3b), not to this row. Under `LegacyPython` the
  form keeps evaluating, because servitor's journals contain values produced
  through it. Under `Spec` it must raise. Six of this cone's own regression
  vectors encode the unlicensed convention, so they become mode-scoped
  fixtures rather than conformance evidence — a vector that pins an extension
  is not thereby wrong, but it must stop being counted as proof of
  conformance.
- **Consequence, resolved 2026-08-26** (the mode is gone; see the operator
  note at the top of this section, so "mode-scoped fixture" had nowhere to
  live). The six vectors were **worse than dead**: under the spec dispatcher
  both plan-vm and marduk refuse the legacy form, so `v04`/`v05`/`v06`/`v07`/
  `v17`/`v18` all *passed* the spec lane **by mutual error** — six PASS rows
  advertising Pin/Law/Elim coverage that did not exist. Disposition:
  - `v04_op_pin` and `v05_op_law` **retired** — `v26_specform_pin` and
    `v29_law_arity_plus_one` already are their spec-form rewrites, verbatim.
  - `v06`/`v07`/`v17`/`v18` **rewritten** into `S0(2 p l a z m o)` form, with
    a fifth, `v32_elim_zero`, for the `z` branch no fossil ever covered.
    Non-target handlers are now distinct sentinels `0xB1`–`0xB5`, so a
    wrong-branch bug surfaces as a recognisable nat instead of `0`. The
    rewrite immediately paid for itself: it found **D-010**.
  - `v07` was additionally **misnamed**. Its scrutinee `((law{arity 2} 5) 6)`
    is saturated, so `Eo` reduced it to a nat and the vector took the `m`
    branch — it had never tested an application scrutinee in either
    convention. It now uses `(9 7)`, stuck in WHNF.
  - The assertion the fossils were making *by accident* — that `<1>` and
    `<2>` are not opcodes — is now made **on purpose** by `v33` and `v34`,
    named for what they pin. These are the one place the legacy lane's
    disagreement is the point rather than a wart.
- **Upstream:** not filed. Not an upstream defect — legacy is the evaluator
  upstream is retiring, and `dev/harness/marduk.py`'s own docstring already
  names the blocker ("once codegen no longer emits direct-dispatch `<1>`/`<2>`
  opcode pins").

### D-002 — BPLAN `nat` coercion: does a quoted-nat pin unwrap?

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v09_add_quoted_pin.json` —
  `(<0x42> (Add <3> 4))`, i.e. BPLAN (`0x42` = 66 = `strNat("B")`) `Add`
  applied to a pin-of-3 and 4.
- **Sides:** legacy → `7`; marduk → `4`; reaver → `4` (**executed**
  2026-08-26, `substrate/crates/platform/x0k-plan/vectors/reaver/d002_d003_trace.plan`); plan-vm →
  `7`.
- **Governing rule:** BPLAN sits *above* core PLAN, so `SPEC.txt` is not the
  authority here — reaver's `Plan.hs` op 66 is, and it is unambiguous:
  `op 66 ["Add", x, y] = N (nat x + nat y)` (`src/hs/Plan.hs:339`) over
  `nat x = case x of N n -> n; _ -> 0` (`src/hs/Types.hs:42`). A pin is not
  `N`, so it coerces to 0 and the sum is 4. Core `SPEC.txt`'s own `N` rule
  (`N[x:@] = x; N[_] = 0`) says the same thing one layer down, so the two
  layers agree.
- **Status:** `ruled`
- **Ruling:** **`4` is correct; the unwrap is a legacy artifact.** Our own
  `machine.md` already called it "a compiler fossil worth naming" — the
  bootstrap compiler's `body_nat` encoding leaks pins into positions
  arithmetic later consumes, and the port kept the unwrap because "compiled
  code depends on it… exactly as the reference does". That last clause is
  what this row retires: it was true of the *parity* reference and is false
  of the specification. Two independent implementations, in Python and
  Haskell, coerce the pin to zero.
- **Consequence:** Same shape as D-001 and for the same reason — mode-scoped,
  not deleted. The unwrap is load-bearing for compiled Gallowglass output, so
  removing it under `LegacyPython` would break the compiler; `Spec` mode must
  coerce to 0. Phase 3b owns the change; `machine.md`'s prose needs the
  "exactly as the reference does" sentence corrected in the same unit,
  because it now asserts something the vectors disprove.
- **Upstream:** not filed. Candidate for the upstream track (`0c1f8830`) as a
  *compiler* question — the encoding leak is the defect, not the evaluator's
  handling of it.

### D-001a — supersedes D-001's *consequence*: nothing live emits the form

- **Evidence:** all 9 cog vectors compiled with the pinned bootstrap compiler
  and every pin-of-a-nat in the output counted. Result: `<66>` ×7, and
  **zero** `<0>`, `<1>`, `<2>`. The legacy opcode-pin convention is emitted by
  nothing on the live compile path.
- **Instrument note, because the first answer was wrong:** the initial scan
  reported zero for *everything* including `<66>`, which would have "confirmed"
  the same conclusion by accident. It was blind — it skipped `["r", id]`
  back-references, and separately looked only at static application heads,
  where `<66>` never appears because compiled code carries it as a constant
  inside law bodies and builds the application during reduction. The count
  above is a census of pins-of-nats anywhere in the tree, validated against a
  positive control (`v09`, known to contain `<66>`) before it was believed.
- **Status:** `ruled` — supersedes the Consequence paragraph of D-001 only;
  D-001's ruling stands unchanged.
- **Ruling:** D-001 said the legacy form must keep evaluating under
  `LegacyPython` "because servitor's journals contain values produced through
  it". That is now doubtful as stated: the form is dead syntax on the compile
  path, so the only things exercising it are six of our own hand-written
  vectors and the evaluator's willingness to run them. **The indicated action
  is delete, not mode.**
- **Consequence:** Phase 3b should not build a mode for D-001. The six vectors
  become spec-form rewrites or retire as fossils. What this does NOT establish
  is that no *existing servitor journal* contains such a value — that is a
  separate question about durable data, it has not been checked, and it is the
  only thing that could still justify the mode. Named here so the check is not
  skipped by the phase that would benefit from skipping it.
- **Upstream:** not filed.

### D-001b — the complement: plan-vm silently mis-evaluates the SPEC form

D-001 recorded that legacy *accepts* an unlicensed extension. This is the
other direction, and it is the worse one.

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v26_specform_pin.json` — `(<0> (0 7))`,
  the spec's own Pin construction.
- **Sides:** marduk → `Pin(7)`, per `S0(0 i) = Ei; <i>`. plan-vm → **`Pin(App(Nat 0, Nat 7))`** — it reads `<0>` as the direct Pin
  constructor and pins the inner-opcode spine verbatim. legacy → same as
  plan-vm.
- **Governing rule:** as D-001. `SPEC.txt` defines only `S0`, whose argument
  is the `(inner …)` spine.
- **Status:** `ruled`
- **Ruling:** **plan-vm cannot evaluate conformant programs, and fails
  silently.** It does not reject the spec form; it returns a different value.
  That is strictly worse than an error: a caller has no signal. Every
  spec-form Pin, Law and Elim in a program handed to plan-vm today is
  quietly mis-evaluated.
- **Consequence — and this CORRECTS Phase 3b's work list.** The phase said
  "delete the `<0>`/`<1>`/`<2>` direct-dispatch acceptance". Deletion alone
  is not enough and would leave the runtime unable to evaluate anything: the
  `<0>` case must be **replaced** by the spec's dispatcher (read the
  argument's spine, take the head nat as the inner opcode, dispatch to
  Pin/Law/Elim), and `<1>`/`<2>` must stop being opcodes. That is an
  implementation, not a removal.
- **Note the harness again scores it PASS on the legacy lane** — the same
  shape as `v25`, but sharper: v25 was two lanes agreeing on an *error*,
  this is two lanes agreeing on a *wrong value*. Nothing about a green
  legacy run distinguishes it from correctness.
- **Upstream:** not filed. Ours.

### D-003 — a stuck application forces its argument

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v24_stuck_app_arg.json` —
  `(0 ((law 2 …) cd 2))`. Found by the marduk fuzz lane (seed 1), minimized by
  the harness.
- **Sides:** legacy → `App(Nat 0, App(App(Law…) cd) 2)` with the argument
  **forced** to `Nat 2`; marduk → argument left unreduced; plan-vm → forces,
  agreeing with legacy; reaver → not executed (see below).
- **Attribution before ruling:** the same minimized vector was run through the
  legacy oracle, where it passes. So this is a real legacy↔marduk divergence,
  not our port drifting from its own parity target — a distinction worth one
  extra run, because the two have opposite fixes.
- **Governing rule:** `SPEC.txt`, three rules composing:

      E[o:(f x)] = Ef; Ho(Af)     -- only the HEAD is evaluated
      A@         = 0              -- a nat has arity 0
      Hoa        = o              -- arity != 1: return the app untouched

  `(0 x)` evaluates the head to `0`, takes `A@ = 0`, and falls to `Hoa = o`,
  which returns the application as-is. Nothing in the rule set reaches `x`.
  The argument is forced only inside `X` (`Xe(<o:@> x) = Ex; Sox`) or by a law
  body — neither of which a stuck app enters.
- **Status:** `ruled`
- **Ruling:** **marduk is correct; legacy and plan-vm over-reduce.** A stuck
  application must leave its argument untouched. This one matters more than
  D-001 and D-002 because it is not a fossil of a retired convention — it is a
  live semantic difference about how much work an evaluator does, and it is
  observable in the result, not merely in the cost.
- **Consequence:** **Over-reduction changes termination — demonstrated, not
  argued.** `substrate/crates/platform/x0k-plan/vectors/v25_omega_stuck_arg.json` is `(0 (omega 0))`:
  a stuck head whose argument diverges. Per the rules above it is *already a
  value*, and marduk returns it. plan-vm dies with `work stack exceeded
  (limit=1000000)`; legacy dies with `RecursionError`. So this is not a
  cosmetic difference in a printed form — a term the spec calls a value is a
  hard error in our evaluator. Phase 3b's deletion fixes it.

  **And note how the harness scores it.** On the legacy lane the vector
  PASSES, under "both lanes error — treated as agreement". The two lanes do
  agree; they are also both wrong. That rule is load-bearing for genuine
  error-parity cases, but it cannot distinguish "agree because correct" from
  "agree because they share a defect", and a corpus built only against legacy
  could never have surfaced this. It took a second oracle to see it, which is
  the cone's premise stated as a concrete instance.
- **Upstream:** not filed. Legacy is the retiring evaluator; not worth a
  report against it.
- **Reaver: EXECUTED 2026-08-26 — agrees with marduk.** Upgraded from the
  reading first recorded here, and the upgrade nearly went the other way.

  A hand-written Plan Assembler case traced with
  `(Trace (0 (B ("Add" 2 3))) 0)` prints `(0 5)` — the *legacy* answer —
  which would have been written down as "reaver sides with legacy". It is an
  artifact: reaver's printer deep-forces to render, so `Trace` cannot
  distinguish an evaluator that forced the argument from a printer that did.

  The discriminator is `Seq` (`op 66 ["Seq", x, y] = x seq y`,
  `src/hs/Plan.hs:412`) — WHNF, no printing — against a divergent `omega`:

  | case | result |
  |---|---|
  | `(Seq 1 42)` | `42` — control, Seq works |
  | `(Seq (omega 0) 42)` | `"Error" "omega"` — **Seq really forces** |
  | `(Seq (0 (omega 0)) 42)` | `42` — the stuck app's argument is NOT forced |

  The middle row is what makes the third mean anything; without it a `42` is
  equally consistent with "Seq never forces". Files and run recipe:
  `substrate/crates/platform/x0k-plan/vectors/reaver/`.

  So the split is legacy + plan-vm forcing, against marduk + reaver + the
  spec's own rules. Two-to-two by count, three-to-one by authority.

### D-006 — `S0` does not check its argument count

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v28_s0_extra_args.json` — `(<0> (0 7 9))`.
- **Sides:** marduk → `PlanError("S0(Pin): expected 1 arg", [7, 9])`.
  plan-vm → succeeds, pinning `7` and discarding `9`.
- **Governing rule:** `SPEC.txt` writes `S0(0 i)` with exactly one argument,
  `S0(1 a m b)` with three, `S0(2 p l a z m o)` with six. An over-applied
  inner opcode is not a case the rules cover.
- **Status:** `ruled`
- **Ruling:** **plan-vm is wrong to accept it.** `dispatch_core` reads its
  arguments positionally with `value_at` and never checks the count, so extra
  arguments are silently dropped. Silently dropping part of a program is the
  same defect shape as D-001b — a wrong answer with no signal — and it
  arrived in the very commit that fixed D-001b, which is worth noticing: the
  new dispatcher inherited the old one's tolerance.
- **Consequence:** **Fixed.** `dispatch_core` now checks `rest.len()` against
  each rule's arity and refuses otherwise; `v28_s0_extra_args` passes against
  marduk.
- **Upstream:** not filed. Ours.

### D-007 — plan-vm normalizes under a pin; the spec does not descend

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v27_pin_interior.json` —
  `Pin((<0> 7))`, a pin whose interior is a term that does not reduce.
- **Sides:** marduk → returns the pin untouched. plan-vm → errors,
  `_bop: unknown opcode 7`, because it evaluated the interior.
- **Governing rule:** `SPEC.txt`'s E has three cases —
  `E[o:(f x)] = Ef; Ho(Af)`, `E[<>] = E[<>]`, and `E[o] = o`. A pin is not
  an application and not a hole, so it takes the third: **it is returned as
  itself.** Nothing reduces a pin's contents.
- **Status:** `ruled`
- **Ruling:** **The spec is right and plan-vm over-normalizes.** Our `Eval`
  arm for `Val::Pin` recurses into the interior; the spec's E does not. This
  is the same family as D-003 — doing more work than the rules license —
  but wider, because it affects every pin rather than one stuck-application
  shape, and it can turn a value into an error, which is what the vector
  shows.
- **Consequence:** **Deliberately NOT fixed in the same unit as D-001/2/3.**
  Changing normalization depth is a different order of change: it touches
  what "the answer" means for every value with a pin in it, and the whole
  existing corpus was built against the deep-normalizing reading. It wants
  its own increment, its own vectors, and its own look at the `dump_value`
  seam, whose canonical bytes are defined over *forced* values. Recorded
  here so the next increment starts from a ruling rather than a rediscovery.
- **RESOLVED 2026-08-26, by `5efd0ffd43cc` ("E stops at WHNF") — and found
  by accident.** Probing `r3` for D-012 measured normalization depth in three
  positions against marduk, with the bare redex as a control:

  | position | result |
  |---|---|
  | `(<0> (0 5))` at the root — CONTROL | reduces to `<5>` |
  | the same term inside a pin | **untouched** |
  | the same term as a law's name, and as its body | **untouched** |

  All three agree with marduk, and `v27_pin_interior` passes the spec lane.
  The increment this row reserved was already spent, inside the WHNF change,
  and nobody noticed because the row was never re-read after that commit. The
  honest lesson is about the ledger, not the evaluator: a `ruled` row with a
  deferred consequence needs re-checking when a neighbouring fix lands, or it
  quietly describes a past.
- **2026-10-03, D-034:** v27's pin holds a redex at its interior's head, and
  since D-034 no decoder builds that pin, so v27 is now a decode refusal. The
  depth this row ruled, that `E` does not descend into a pin, is held by v43
  and v44, whose pins hold a refusing redex below a stuck head.
- **Upstream:** not filed.

### D-009 — law arity `Na+1`: MARDUK is the outlier

The row the ADR predicted. "Upstream's own two evaluators disagree on a
documented codec case, and there will be others" — here is one, and it is the
first divergence where the reference we have been treating as the
spec-conformant oracle is the one that is wrong.

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v29_law_arity_plus_one.json` —
  `(<0> (1 2 3 4))`.
- **Sides:** `SPEC.txt` → `S0(1 a m b) = Ea; J(Na+1)mb`, so arity `N(2)+1 = 3`.
  reaver → **arity 3**, executed: `(#law 3 (self a b c) #(4))`
  (`op 0 [N 1, !a, !m, !b] = L (nat a + 1) m b`, `src/hs/Plan.hs:330`).
  marduk → **arity 2**: its `S0(1 …)` computes `arity = N(a_arg)` and returns
  `Law(N(m_arg), arity, b_arg)`, with no `+1`. plan-vm → 3.
- **Governing rule:** `SPEC.txt`'s `S0(1 a m b) = Ea; J(Na+1)mb`, unchanged
  across all four copies in this tree.
- **Status:** `ruled`
- **Ruling:** **`Na+1` is correct. marduk is wrong.** The spec text and the
  other spec-carrying implementation agree against it, and marduk's own
  source comment cites `Jamb = Eb; Baa0bb; {a m b}` — the J rule — while
  passing it `Na` rather than the `Na+1` the S rule hands J.
- **Why the `+1` is there:** it is PLAN's increment. The spec has no
  numeric primitive that adds one, but making a law with `<0>` tag 1 at
  arity field `n` yields arity `n+1`, and `<0>` tag 2's case split hands a
  law's arity to its law branch, so the two together count: read a made
  law's arity back and you have `n+1`. In a body, `0` names the law
  itself, so recursion plus the case split's predecessor arm builds
  addition from nothing. The same rule means a law made by `S0` never has
  arity 0. Checked on plan-vm by the Understanding x0k study session:
  `(<0> (2 0 F3 0 0 0 (<0> (1 5 0 0))))` with `F3 = {3 'F3' 1}` gives 6;
  an `INC` law built this way gives `(INC (INC 5))` = 7; a recursive `ADD`
  gives `(ADD 3 4)` = 7 in 612 steps and `(ADD 20 22)` = 42 in 3,132, where
  the `<66>` Add jet takes 27. A marduk-style `Na` would leave PLAN unable
  to count without a primitive.
- **Consequence:** none for plan-vm, which already computes `Na+1`. The
  vector is committed **expecting the marduk lane to fail it**, and that is
  the point: a red entry there now records marduk's defect rather than ours,
  so "the marduk lane is green" stops being usable as a bare gate and has to
  be read row by row. That is the cost of having a second oracle, and it is
  cheaper than the alternative, which is not knowing.
- **Upstream:** **not filed, and this is the strongest candidate yet** —
  a one-line discrepancy against the spec text in the backend upstream made
  default, with a reproducing vector and reaver's answer beside it. Belongs
  to the outbound track (`0c1f8830`).

### D-008 — BPLAN arg counts and arity-0 laws: it splits, and each half falls a different way

Opened as one row and it was two questions. Both are now executed against
reaver rather than read, and the answers point in opposite directions — which
is why bundling them would have produced one wrong fix.

**Half one — argument counts. We were wrong.**

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v30_bplan_extra_args.json` —
  `(<66> (IsLaw 5 9))`, a named op given two arguments where its clause takes
  one.
- **Sides:** reaver → **errors**, executed: `error, called at
  src/hs/Plan.hs:473`, which is the catch-all `op o (x : xs) = error ("no
  primop " …)` sitting after every exact-list clause. marduk → errors.
  plan-vm → answered, indexing the args and ignoring the surplus.
- **Governing rule:** `Plan.hs` writes every `op 66` case as a pattern match
  on an exact argument list (`op 66 ["IsLaw", x]`), so a wrong count matches
  no clause and reaches the catch-all.
- **Status:** `ruled`
- **Ruling:** **Exact counts, for every named op.** plan-vm required this for
  `Law` and `Elim` only, on a code comment reading "the reference indexes
  args for general prims (extras ignored)" — true of the *legacy* reference.
  Indexing and dropping the surplus is the D-001b/D-006 shape a third time: a
  program says something the rules do not define and gets an answer anyway.
- **Consequence:** **Fixed.** `dispatch_prim` requires `args.len() == need`.
  `v30` passes the spec lane.

**Half two — arity-0 laws. MARDUK is wrong, and it is D-009 again.**

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v31_bplan_law_arity_zero.json` —
  `(<66> (Law 0 3 4))`.
- **Sides:** reaver → a law of **arity 1**, executed:
  `(#law 3 (self a) #(4))`, from `op 66 ["Law", !a, !m, !b] = L (nat a + 1) m
  b`. marduk → `PlanError("BPLAN Law: arity 0 is not a law")`. plan-vm →
  arity 1, agreeing with reaver.
- **Status:** `ruled`
- **Ruling:** **Not a rule at all — a symptom.** marduk's `_bp_law` computes
  `arity = N(a)` with no `+1` and must therefore reject 0, because 0 would be
  a nonsense arity. With the spec's `Na+1` there is nothing to reject: `a=0`
  is a law of arity 1. So the check exists *because of* the missing
  increment. D-009 found that defect on the core `S0` path; this is the same
  defect on the op-66 path, and marduk carries it in both places.
- **Consequence:** none for plan-vm. `v31` is committed **expecting the
  marduk lane to fail it**, alongside `v29`.
- **Upstream:** strengthens the D-009 report — one discrepancy, two call
  sites, each with an executed reaver answer.

### D-010 — the law eliminator's field order: `l a m b` or `l m a b`?

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v18_elim_law.json`, with
  `x0k-plan/vectors/reaver/d010_l_field{1,2,3}.plan` and
  `d010_ctrl_m.plan`
- **Sides:** legacy → n/a (the legacy `<2>` opcode is D-001; it never reaches
  this question in spec form), marduk → `l m a b` (name first), reaver →
  `l a m b` (arity first), plan-vm → `l a m b`
- **Governing rule:** `SPEC.txt` line 15, `C_l___{a m b} = l a m b`, read
  with `A{a m b} = a` (line 8) fixing `a` as the arity field
- **Status:** `ruled`
- **Ruling:** **The spec decides, and marduk contradicts it.** Eliminating
  the law `{a=2 m=5 b=(0 9)}` through a three-argument handler that returns
  its k-th parameter:

  | k | plan-vm | marduk | reaver |
  |---|---|---|---|
  | 1 | `2` (arity) | `5` | **`2`** |
  | 2 | `5` (name) | `2` | **`5`** |
  | 3 | body | body | **body** |

  A clean transposition of the first two fields; the third agrees. The
  attribution is exact — `marduk/runtime/core.py:425` `def C(...)` carries
  the spec text `C_l___{a m b} = l a m b` in its own docstring and then
  executes `App(App(App(l, o.name), o.args), o.body)` eleven lines below it.
  The implementation contradicts the rule it quotes, in the same function. It
  is a transcription slip, not a design disagreement, which is why no reading
  of marduk's intent can rescue it.
- **What was ruled out before ruling:** two hypotheses fit the first
  observation equally well — marduk shifting de Bruijn refs, or marduk
  reordering the handler's arguments. Three probes at refs 1/2/3 separated
  them (a shift would move all three; a transposition moves two and fixes
  one), and a **positive control** — an arity-3 law saturated directly, no
  eliminator, at all three refs — passed on both lanes, exonerating the ref
  machinery. Storage order is exonerated too, and by marduk's own behaviour:
  the control's law is `{arity 3, name 0}`, and marduk both saturates it at
  three arguments and (per D-009's `v31`) refuses arity 0, so it cannot have
  been reading field 1 as the name.
- **Consequence:** none for plan-vm — we already match spec and reaver.
  `v18_elim_law` joins `v29` and `v31` as a vector committed **expecting the
  marduk lane to fail it**. This is the third such row, and the second in
  marduk's law plumbing specifically: D-009 (construction drops the `+1` on
  arity, two call sites) and now D-010 (elimination transposes arity and
  name). Both sit within ~65 lines of `core.py`.
- **Upstream:** not filed. Bundle with D-009 — same file, same subsystem,
  each with an executed reaver answer.

### D-011 — three `roundtrip_characterization` tests are red, and have been for four commits

- **Vector:** `cargo test -p x0k-plan` —
  `roundtrip_char_handbuilt_sharing_and_pin_depth`,
  `roundtrip_char_suspension_spike`, `roundtrip_char_corpus`
- **Sides:** plan-vm's seed roundtrip → `stable: true`; the recorded baseline
  and the live legacy reference → `stable: false`
- **Governing rule:** `NONE — the spec does not decide`. Seed sharing is a
  serializer property, not a PLAN reduction rule.
- **Status:** `ruled`
- **Found by:** running `cargo test` at the end of the Phase 3b fossil
  disposal. The differ lanes were green throughout; **nothing in this cone's
  routine had ever run the crate's own tests**, so three failures sat
  unnoticed across four commits. `RUNNING.md` documented the differ lanes and
  not this, which is exactly how the gap persisted.
- **Attribution (bracketed by execution, not read):** restoring
  `src/{codec,seed,eval,value}.rs` and `src/bin/differ.rs` to each candidate
  revision and re-running:

  | revision | handbuilt | suspension | corpus |
  |---|---|---|---|
  | `c91ab9802e1a` (pre-Spec) | pass | pass | **fail** |
  | `a29690b1b63a` (TCO) | fail | fail | fail |
  | `5efd0ffd43cc` (WHNF + codec) | fail | fail | fail |
  | `321ccb0c37f1` (parent) | fail | fail | fail |

  So **`a7b5372a46ec`** — the spec conversion itself — turned the first two
  red. The initial suspect was the codec change in `5efd0ffd43cc`, and the
  bracket **refuted** it. The rust side moved and the reference side did not
  (it still matches its recorded value exactly), so this is our behaviour
  changing, not the v1.0.0 oracle pin.
- **`roundtrip_char_corpus` is a different and lesser thing:** its baseline
  is a hardcoded 32-entry list ending at `v23`. Every vector added since
  (`v24`–`v34`) fails it on length alone; the `c01`–`v23` rows still match
  byte-for-byte. A stale snapshot the corpus outgrew, not a semantic
  regression — same disease as the fossil vectors, one directory over.
- **The open question, stated so it is not answered by accident:** our
  roundtrip preserving sharing where legacy expands it is almost certainly
  *better*, and it follows from adjudicated rulings (D-003 above all: we no
  longer force a stuck application's argument, so shares survive the dump).
  But these are **characterization** tests — they record legacy's observed
  behaviour, and this cone deliberately stopped answering to legacy. Rebaking
  the constants is therefore legitimate and must be **ruled**, not done
  quietly to get a green. Re-baking without a ruling is the precise failure
  this ledger exists to prevent.
- **Status (superseded by the ruling below):** `open`
- **Ruling, 2026-08-26:** **The behaviour is right and the tests were wrong —
  but wrong in a more interesting way than a stale constant.** All three were
  **parity gates wearing characterization tests' clothing**, at three
  different depths of the same file:

  1. `roundtrip_char_handbuilt…` asserted `got == [(name, expected, expected)]`
     — *one* constant for both lanes, so the assertion could not express "we
     diverge from legacy, deliberately."
  2. `roundtrip_char_suspension_spike` did the same with
     `assert_eq!(rust, expected); assert_eq!(reference, expected);`.
  3. `observe_node` — the shared probe — returned `Err` the moment the two
     lanes disagreed, aborting the entire corpus run at `c05_match_cog`.

  A cone whose premise is that plan-vm stopped answering to legacy cannot
  keep an instrument that treats any divergence from legacy as a crash. That
  is the ruling; the constants are a detail beneath it.
- **Mechanism, attributed:** the `explicit-sharing` fixture is a 32-deep
  **stuck** application (head is the nat `0x63`) holding 32 back-references
  to one shared law. Pre-D-003 the dump forced a stuck application's
  arguments, expanding the share into 32 law rows (112 → 304 bytes);
  **D-003** ruled that forcing a stuck app does *not* force its argument —
  settled by executing reaver — so the share survives and our roundtrip is a
  byte fixpoint. The fixture contains no pin-of-nat and no `<0>` dispatch, so
  D-001 and D-002 **structurally cannot** reach it; that is what narrows the
  commit-level bracket to D-003 by elimination rather than by code-reading.
- **Consequence:**
  - Each lane is now asserted **separately**, against its own baseline, so the
    divergence is *recorded* rather than forced to zero.
  - `observe_node` renders `name|<plan-vm>|<legacy>` and a disagreeing row is
    a row, not an abort.
  - The corpus baseline moved out of a 32-entry inline array (frozen at `v23`)
    into `substrate/crates/platform/x0k-plan/vectors/roundtrip-characterization.snapshot`, with
    `X0K_PLAN_VM_REBASELINE=1` to regenerate. Adding a vector is now a
    regenerate; a *changed row for an unchanged vector* still fails, which is
    the assertion worth keeping. Verified by perturbing the snapshot and
    confirming the test goes red, then restoring — a baseline that cannot fail
    is not a baseline.
  - **What the gate had been hiding: 17 of 41 rows diverge between the lanes.**
    Most visible is `c09_strategies_converge`, servitor's real cog, where our
    re-dump holds 1600 bytes against legacy's 1896. Classifying those 17 by
    mechanism is a *separate* increment and is **not** claimed here — the
    differ lanes already adjudicate evaluation; this is a serialization-shape
    readout that has never been legible before.
  - `RUNNING.md` gains `cargo test -p x0k-plan` as a standing lane.
- **Note on `Normalizing` vs `Preserving`:** post-D-003 the default
  `Normalizing` roundtrip holds the strategies suspension at 1824 bytes — the
  figure `12d390113491` could previously reach only with `Preserving`. The two
  modes now **agree on this value**. They are not thereby the same mode and
  nothing here claims they are; whether the distinction still earns its keep
  is a real question, and it is not this row's to answer.
- **Upstream:** n/a — ours.

### D-012 — the contract suite still contracts for LEGACY, and one of its contracts now hangs

- **Vector:** `cargo test -p x0k-plan --test contract`, authored in
  `corpora/x0k/implementation/plan-vm/contract.md`
- **Sides:** 47/47 green at `c91ab9802e1a` (pre-Spec); **36 passed, 10 failed,
  1 hangs** at `e26e2df8`
- **Governing rule:** varies per contract — that is the point of the row
- **Status:** `ruled`
- **Found by:** the D-011 ruling's verification pass. I had been grepping
  `cargo test` output for `roundtrip`, which hid an entire second suite in
  plain sight — the same instrument-blindness this ledger has now recorded
  three times, and this time it was my grep, not the code's.
- **Attributed by execution, not by reading:** restoring
  `src/{eval,value,codec,seed}.rs` to `c91ab9802e1a` returns the suite to
  47/47. The spec conversion invalidated eleven contracts.
- **The ten failures map one-for-one onto rulings already made**, which is why
  this is bookkeeping rather than alarm: `n2_quoted_pin_nat_leak_is_one_level`
  is D-002 (we removed the leak, deliberately);
  `p6_extra_args_dropped_except_constructors` is D-006 (we now check exact
  argument counts); `c2_pin_and_elim_dispatch` and `a1_base_arities` are
  D-001; `c1_three_law_constructions` is D-001/D-009 territory;
  `r4_depth_bounded_but_stack_is_explicit` is the TCO deletion. Each contract
  is a true statement about the evaluator we deliberately stopped being.
- **`f2_tail_loop_refused` is the one that is NOT bookkeeping.** It does not
  fail — it **hangs**, and it hung this tick's verification run for two
  minutes before being isolated. The contract asserted that a tail loop is
  *refused* by the depth limit. Real TCO made that loop run forever in
  constant space, which is exactly what Phase 3b set out to achieve and
  exactly what makes the contract false. LOOP.md flagged the question in
  advance — "decide explicitly whether DEPTH_LIMIT survives: engine policy is
  legitimate, imitating CPython is not" — and this is the answer arriving with
  a consequence attached: `machine.md`'s own framing is that "the evaluator's
  callers are hostile by construction", and `vm_server` can now be handed a
  tail loop that never returns where it previously errored. **A non-terminating
  input is a different failure mode from a rejected one, and the cone has not
  ruled on which one it wants.** That is a real open question, not a stale
  test.
- **Consequence:** Re-authoring the ten against `SPEC.txt` instead of against
  legacy **is Phase 3a** (`9e66f9db`, "SPEC.txt rules as a table-driven
  suite"), so D-012 needs no bespoke remedy — it needs Phase 3a.
- **CLOSED 2026-08-26. The contract suite is 47/47.** Of the eleven:
  - **One was the evaluator's fault, not the contract's** — `p5`, which
    became D-013 and went green with no edit. Probing before rewriting is
    what caught it.
  - **One was a false clause** — `f2`, D-012a, deleted and replaced.
  - **Nine were transcription**, and each was checked against `SPEC.txt` or
    an executed oracle before being rewritten, never against our own output:
    `n2` → `N[_] = 0`, a pin is not a nat at any depth (marduk: `Add(<40>,2)`
    is 2). `a1` → `A<i> = 1` unconditionally; the opcode arity table is gone
    with the opcodes. `e1`/`c2` → `<0>`'s argument is a tagged spine, and the
    bare form now errors. `c1` → `S0(1 a m b)` with `N(a)+1`, plus the legacy
    form asserted to *refuse*. `p1` → the pin argument reads as zero.
    `p6` → renamed `p6_every_prim_takes_its_arity_exactly`; marduk refuses
    `Add(1,2,3)` outright, so the "extras dropped in general" split never
    existed. `r3` → **inverted**: normalization does *not* enter pins or
    laws, which also resolved D-007 above. `r4` → the nesting **direction**
    was wrong; `E` descends into the head, and the old test tripped the guard
    only because the pre-Spec evaluator forced arguments too (D-003).
- **Observation, measured and not chased:** the suite went from 0.21s to
  22.75s, and `r4` alone accounts for 22.69s — roughly 7s to force each
  ~100_000-deep head-nested spine. 100k reductions should be microseconds, so
  something on that path is superlinear. **Phase 5 runs `Compiler.main`,
  which is deep**, so this is worth an attributed look before blaming the
  self-hosting run for being slow. Recorded as a measurement; no mechanism is
  claimed.
- **Upstream:** n/a — ours.

#### D-012a — `f2_tail_loop_refused` asserted a false contract: RULED, 2026-08-26

- **Vector:** `loop(x) = self x`, i.e. `pin(law(1, 0, (0 0 1)))` applied to a
  nat; `substrate/crates/platform/x0k-plan/vectors/reaver/d012_tail_loop.plan` and
  `d012_ctrl_terminates.plan`
- **Sides, all obtained by EXECUTION:**

  | evaluator | tail loop |
  |---|---|
  | **reaver** (PLAN proper, frozen and canonical) | **runs forever** — killed at 120s |
  | **marduk** | **runs forever** — killed at 60s |
  | legacy | errors, with `RecursionError: maximum recursion depth exceeded` |
  | plan-vm, pre-Spec | errored, via the anti-TCO frame limit |
  | plan-vm, now | runs forever |

- **Governing rule:** `SPEC.txt` `E[<>] = E[<>]` — the specification contains
  a deliberately non-terminating rule, and PLAN is Turing-complete. A general
  termination guarantee is not available, so "a tail loop is refused" cannot
  be a conformance property.
- **Status:** `ruled`
- **Ruling:** **The contract was false and is deleted, not repaired.** The two
  evaluators that are not legacy both run the term forever; the only refusal
  in the table that is not ours comes from **CPython's stack**, which is
  precisely what `machine.md` says is gone: "that was a deliberate
  anti-optimization in service of parity with an evaluator upstream has
  retired". Our own pre-Spec refusal was an artifact of the frame design, not
  a decision anyone made.
- **Instrument note, because the first probe was wrong:** the initial run of
  this experiment used `(0 x)` — *quote* in the body language — where the
  contract's `body_apply` builds `(0 f x)`, *apply*. Both oracles cheerfully
  returned `1` and would have "settled" the question in the opposite
  direction. Caught by a terminating control (`d012_ctrl_terminates.plan`
  returns `7` instantly), which is the only reason the hang later read as a
  hang rather than as a broken harness.
- **Replaced by `f2_tail_recursion_runs_in_constant_space`,** which asserts
  what Phase 3b actually bought: `count(n) = S0(2 0 0 0 0 self n)` at
  `DEPTH_LIMIT + 150_000` returns 0 without exhausting anything. Phase 5
  depends on this property and nothing tested it — the only prior evidence
  was a hand-read RSS figure in prose. Its first draft was **vacuous-shaped**
  (the zero arm returns 0 and 0 was the expected answer, so collapsing on
  step one would also have passed); it now carries a discriminator that
  replaces `self` with a literal and asserts the succ arm fires exactly once
  with the argument decremented.
- **The residual, named rather than fixed:** neither `DEPTH_LIMIT` (value
  depth) nor `WORK_STACK_LIMIT` (stack size) bounds a **constant-space** loop
  — a tail loop grows neither, so no guard trips, ever. There is therefore no
  evaluator-level bound on reduction *time*, and `vm_server`'s `budget` is an
  argument passed into the cog program, not evaluator fuel. The ADR licenses
  fuel as engine policy ("observable in whether a reduction completes, never
  in what it computes"), so adding it would be legitimate — but it needs a
  named consumer asking for it, and none has. Recorded so the next reader
  finds a decision rather than an oversight. **Adding a guard here without
  one would be exactly the ratchet AGENTS.md warns about**: a defensive bound
  restored because its absence feels uncomfortable, not because a mechanism
  was attributed.

### D-013 — BPLAN `Trace` never evaluated its first argument, and all three references do

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v35_trace_forces_first_arg.json` —
  `(<66> ("Trace" (<42> 0) 5))`; reaver cases
  `d013_{ctrl_trace,trace_strict,seq_strict}.plan`
- **Sides:** legacy → error, marduk → error, **reaver → error**, plan-vm →
  **`5`**
- **Governing rule:** `NONE in SPEC.txt` — op 66 is upstream's BPLAN
  extension, not part of PLAN. The authority is therefore what upstream's
  evaluators do, and for once **all three agree with each other and against
  us**. That unanimity is what makes this a defect rather than an
  adjudication.
- **Status:** `ruled`
- **Ruling:** **Ours was wrong. Fixed.** `Trace` *prints* the argument it is
  handed; it cannot be lazy in it. Every reference errors on
  `Trace((<42> 0), 5)` because the erroring argument is evaluated before the
  call can produce anything.
- **Attribution, exact:** `prim_eager_count("Trace")` was `0`, and
  `dispatch_prim` special-cased `"Trace" => vals.push(args[1])` — returning
  the second argument without ever touching the first, **alone among the 27
  named prims**. `Seq`, its structural twin, had eager count 1 and errored
  correctly, which is why the divergence hid: the sibling case passed. The
  fix folds `Trace` into the ordinary eager loop and gives it `Seq`'s combine
  arm; this engine has no console, so once the argument is forced the
  observable behaviour of the two is identical.
- **Why it appeared now:** D-003 removed the forcing of a stuck application's
  argument. Before that, the op-66 spine got forced on the way in and
  `Trace`'s laziness was unobservable — the argument had already been
  evaluated by someone else. Removing the over-forcing was correct and
  exposed a latent bug beneath it. **This is the first case in the cone where
  a ruling in our favour uncovered a defect of ours**, which is worth stating
  plainly: D-003 was right, and it was also load-bearing for a mistake.
- **How it was found — and the tick it inverted:** `p5_dispatch_strictness_
  and_second_arg` was on D-012's list of ten "transcription" contracts to be
  rewritten against `SPEC.txt`. Probing it before rewriting showed the
  contract was **right** and the code was wrong. It now passes untouched.
  Had the tick done what D-012 proposed — rewrite the failing contracts to
  match the evaluator — this defect would have been *written into the
  contract as intended behaviour*. That is precisely the failure mode
  `LOOP.md` names first ("DO NOT 'FIX' A DIVERGENCE BY MATCHING WHICHEVER
  ORACLE YOU CONSULTED"), and the oracle it would have matched was ourselves.
- **Consequence:** `machine.md` fixed and re-tangled; `v35` added and passing
  with byte-identical error text on both lanes; `p5` restored to green with
  no edit. D-012's remaining set drops from ten to **nine**, and every one of
  those nine must now be probed rather than assumed.
- **Upstream:** n/a — ours.

### D-014 — we have no hole, so a self-referential `let` returns its own de Bruijn index

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v36_selfref_let_leaks_index.json` — an
  arity-1 law whose body is `(1 2 2)`: bind `v` = ref 2, the slot being
  created, then return ref 2.
- **Sides:** marduk → `PlanLoop: E: hole encountered`; plan-vm → **`Nat(2)`**;
  **legacy → `Nat(2)`, the same wrong answer**; reaver → **not reached** (see
  below).
- **This row is the cone's thesis in one line.** `v36` **passes** the legacy
  lane. The defect was inherited bug-for-bug from `bplan.py`: the parity port
  reproduced it faithfully, every legacy-oracle run has been green on it, and
  it took the spec-conformant oracle to see it at all. A green parity gate
  was never evidence of correctness — this is what that costs, measured.
- **Governing rule:** `SPEC.txt` `Baneb(1 _ k) = Ek; B[a,n+1,(e <>),b,k]`
  puts a **hole** `<>` in the new environment slot, and `E[<>] = E[<>]` — the
  reduction does not terminate.
- **Status:** `ruled`
- **Ruling:** **Ours is wrong, and wrong in the worst available way.** The
  spec says this reduction never completes. marduk reifies the loop as an
  error, which is a legitimate engine choice for an unobservable
  non-termination (the same licence D-012a granted for tail loops, used the
  other way because here the loop is *detectable*). We return a value. Any
  terminating answer is incorrect, and `2` is worse than most: it is the de
  Bruijn **index** leaking out as a literal.
- **Attribution:** `Val` has four constructors — `Nat`, `Pin`, `Law`, `App` —
  where marduk has five. **There is no hole.** So the let's slot is never
  created, ref 2 is out of range, and it falls through `Rnex = x`, which
  returns the reference nat as a literal. That fallback is correct for a
  genuinely out-of-range reference and wrong here, and nothing distinguishes
  the two cases because the information that would distinguish them is the
  slot that does not exist. This is the silent-wrong-answer shape of D-001b
  and D-006: a program says something the rules do not define and gets an
  answer anyway.
- **How it was found:** building Phase 3a's rule-by-rule traceability table.
  `E[<>] = E[<>]` had no covering clause, and asking *why* — rather than
  writing "gap" in the cell — turned a missing table entry into an executed
  divergence. The table has already paid for itself and it does not exist yet.
- **Reaver was NOT reached, and the attempt is worth recording.** Two
  `.plan` cases were written and both returned the law body unreduced —
  including the **control**, which marduk and plan-vm both reduce to `5`. The
  control disproved the harness, so the probe measured nothing and both files
  were deleted rather than left in the corpus as a trap. Expressing a raw
  de Bruijn body through the Plan Assembler needs the Phase 4 reader, not a
  hand-written `#law`.
- **Consequence:** `v36` is committed **expecting the spec lane to fail it**,
  and it is the **first such vector that is ours** — `v29`, `v31` and `v18`
  are marduk's. "The spec lane's failures are all marduk's" was true until
  today and must stop being said. The fix is a fifth `Val` constructor plus
  the `B`/`L` slot plumbing; it is structural, it touches `Type`/dump/seed
  boundaries where a hole must never escape into data, and it is the next
  increment. **It is not "deferred"** — D-007 sat deferred through a commit
  that had already fixed it, and this row is not repeating that.
- **FIXED 2026-08-26, same day, in the increment this row named.** `Val` has
  a fifth constructor, `Hol`, and `Judge` is now the `B` pre-pass the spec
  describes: it walks the whole let spine first, allocates one hole per let,
  bumps `n` by that many, and only then lets `L` fill the slots in order. The
  environment is threaded through `JudgeLet` rather than mutated, so each
  value sees earlier bindings filled and everything after it still a hole —
  which is exactly what makes the bindings recursive.
  - `v36` now passes the spec lane with matching diagnosis: marduk
    `PlanLoop: E: hole encountered`, us `E: hole encountered`. **And it now
    FAILS the legacy lane**, which is the correct direction — legacy still
    has the defect. The row flipped lanes, and that flip is the fix.
  - `HoleEncountered` is its own `EvalError` variant, deliberately **not**
    `InternalInvariant`. A program that writes a self-referential `let` has
    asked for `E[<>] = E[<>]`; that is a property of the program, not a
    broken assumption of ours. Same argument as the `UnknownOuterOpcode` /
    `UnknownInnerOpcode` split.
  - **A variant, not a sentinel, and the compiler proved the point:** it
    enumerated six boundaries — `arity`, `E`, `Elim`'s scrutinee, BPLAN
    `Type`, the seed dump, and two differ traversals (one of them
    `cfg(test)`-only, which the ordinary build did not reach). Each got an
    explicit arm rather than a catch-all, so a sixth constructor breaks the
    build instead of silently encoding as something it is not.
  - New contract clause `l4_let_slots_exist_before_they_are_filled` pins
    self-reference and forward-reference as refusals, with **two** controls:
    an ordinary let still returns 5, and a *backward* reference still
    resolves. Without the second, a machine that simply refused every
    multi-let body would satisfy the clause.
- **Instrument note:** the first rebaseline of the roundtrip snapshot showed
  an **empty diff**, which read as "nothing changed". It was not — the test
  binary had failed to compile on the `cfg(test)` boundary, so the
  regenerate never ran. An empty diff from a regenerate is only evidence if
  the regenerate actually executed.
- **Upstream:** n/a — ours.

### D-015 — instantiating a law body EXECUTED it; the spec constructs

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v37_body_apply_constructs.json`, distilled
  from `Compiler.plan`'s `Compiler_nat_byte_len` applied to `0x6E6F62`
- **Sides:** marduk → **`3`** (correct: that nat is three bytes); plan-vm →
  **work stack exhausted**, at 1M and still at 8M — unbounded, not merely
  over a limit; reaver → loads the file, but under Haskell laziness, which
  defers rather than settles the question
- **Governing rule:** `SPEC.txt` `Rne(0 f x) = Ef; Ex; (Rnef Rnex)`
- **Status:** `ruled`
- **Ruling:** **Ours was wrong.** The rule **constructs** an application
  node; it does not run one. marduk reads it the same way and says so in
  code: `return App(R(n, e, f), R(n, e, x))` (`core.py:367`). `K::KalApp`
  pushed `Work::Apply`, which executes as soon as a spine saturates — so
  *instantiating* a law body ran every application inside it, including
  branches the program had not selected.
- **Why that is fatal rather than merely eager:** `nat_byte_len` is
  `Elim(p, l, a, z = inc(self(shift_right _1 8)), m = const 0,
  o = nat_eq(_1, 0))`. The recursive call lives in the branch that is *not*
  taken at the base case. Executing it while building the handlers recurses
  before `Elim` can ever dispatch, so the base case is unreachable — the
  program cannot terminate no matter what its scrutinee says.
- **How it was found:** Phase 4. The reader loaded 594 of 726 bindings and
  stopped, and `bind_one` named the binding. Minimizing reached
  `Compiler_nat_byte_len` in two steps. **Nothing in the corpus had this
  shape** — 34 vectors, 52 contract clauses and four fuzz seeds never built a
  law whose unselected branch recurses, because every prior vector was
  hand-written or came from servitor's codegen. A real program found it in
  its first hour.
- **The instrument note from D-014 paid off immediately.** The differ row
  read `rust errored, python succeeded` — and, because that arm now prints
  the surviving lane's normal form, also `python NF: 3`. Without yesterday's
  two-line change this row would have said only that the lanes disagreed.
- **Second-order consequence, caught by a clause written for it:** with body
  application constructing, a tail call now *reaches* `K::EvalResult`, which
  was adding 1 to `depth`. `f2_tail_recursion_runs_in_constant_space` failed
  at exactly `DEPTH_LIMIT`. That increment conflated two quantities — how
  deeply nested a value is (what `DEPTH_LIMIT` bounds) and how many tail
  steps a program has taken (unbounded by design) — and was invisible while
  the eager version consumed tail calls inside the body. `Ho1 = o#Xoo; Eo`
  evaluates in tail position, so `depth` now passes through unchanged.
- **Consequence:** both changes landed; `v37` passes with marduk. **No
  existing observation moved**: the roundtrip snapshot regenerated with one
  added row and zero changed rows, the spec lane held at 3 failures (all
  marduk's), and the legacy lane was unchanged apart from `v37`'s ordinary
  D-001 seed row.
- **Upstream:** n/a — ours.

### D-016 — a hostile vector had been silently accepted, and the suite red with it

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/hostile/eval-deep-app.json`
- **Status:** `ruled`
- **Ruling:** stale expectation, not a regression — **verified by restoring
  `eval.rs` to the parent commit and re-running**, where it was already red.
  The case built `app(nat_u(7), value)`, argument-nested, which stopped being
  deep *to the evaluator* when D-003 ruled that forcing a stuck application
  does not force its argument. It now head-nests, restoring what the case is
  for: a value deep enough to smash a native stack must return a typed error.
  Identical correction to `r4`'s, for the identical reason.
- **How it was missed:** `--test contract` and `--bin differ` were being run,
  and `--test hostile` was not. **This is D-012's lesson recurring, with the
  same author** — the previous instance was a whole suite hidden by a grep
  for `roundtrip`, this one a whole suite hidden by never running the
  unfiltered command. `RUNNING.md` now says to run `cargo test -p x0k-plan`
  with no filter and read the exit code, not a grep.
- **Upstream:** n/a — ours.

### D-017 — `Compiler_main` on the real compiler source emits only `@boot`

- **Vector:** `Compiler_main` applied to `compiler/src/Compiler.gls`
  (514,178 bytes); reproduce with
  `cargo test -p x0k-plan --test phase5_diagnostics --release -- --ignored`
- **Sides:** plan-vm → a 6-byte result decoding to `"@boot\n"`;
  reaver → **not obtained** (see below)
- **Status:** `ruled` (see the resolution below)
- **What was established before the reference run:**
  - `Compiler_nat_byte_len` on the source returns exactly `514178`, so the
    input encoding is right — the compiler's own function says so.
  - `Compiler_lex` returns a non-empty token list (a `Cons`).
  - `Compiler_collect_record_types` returns Nil, and
    `Compiler_parse_program(record_types, tokens)` returns **Nil** — an empty
    program. Argument order checked against `Compiler_main`'s own body.
  - `Compiler_main_reaver` is only `read_all → Compiler_main → output`, so
    there is no setup step being skipped and no prelude being prepended.
  - The `nat_byte_len` jet fires **zero** times on this path, so the pipeline
    exits before any byte-length work.
- **What is NOT established, and why:** whether reaver produces a real
  `Compiler.plan` from the same source *on this machine*.
  `tools/build-self-host.sh` exceeded a 260-second box without finishing —
  consistent with `MANIFEST.json`'s 2,634 s figure and therefore **not
  evidence either way**. `MANIFEST.json` documents that the vendored
  `Compiler.plan` was produced this way, which is a strong prior and not a
  measurement I have taken. Until that run completes, "we diverge from
  reaver" is a hypothesis, not a finding, and this row says so.
- **CORRECTION, 2026-08-26, same day: the attribution below was WRONG, and it
  was mine.** `Compiler_main` does not take a raw nat. A gallowglass "bytes"
  value is `MkPair(length, content)` — `Compiler_read_all` builds exactly that
  — and `Compiler_bytes_at` is `byte_at(bytes_content(b), i)`. I passed the
  content nat alone, so `bytes_content` extracted 0, and **the lexer
  correctly reported `TkEof` on empty input**. Every downstream observation
  followed from that: one token, an empty parse, a six-byte `@boot`.
  Nothing was wrong with the evaluator.
  - Caught by giving the probe a **control**: with the pair supplied,
    `Compiler_bytes_length` returns exactly **317** for a 317-byte file and
    `Compiler_bytes_at(0)` returns **101**, which is `'e'`, and the fixture
    begins `external`. With the fields swapped the control read 61 — which is
    `317 & 0xFF`, the length being indexed as content. That arithmetic is
    what identified the field order.
  - `Compiler_main` on the correctly-shaped input now runs for **minutes
    instead of returning in 160 µs**. It is compiling.
  - **What the reference run still bought, and it is a lot:** 37m51s
    producing **1,184,734 bytes byte-identical to the vendored
    `Compiler.plan`** — the Phase H fixed point reproduced on this machine
    rather than trusted from a manifest, which means **Phase 5(b)'s expected
    output is already in the tree**. The run was not wasted; my reading of it
    was premature.
  - **The lesson is the one this ledger keeps teaching.** An end-to-end
    difference (reaver emits 1.18 MB, we emit 6 bytes) is an observation. It
    is not an attribution, and I wrote one anyway — going as far as "the
    defect is ours" — on a difference whose cause I had not isolated. The
    D-015 precedent made "ours" the *likely* answer and I let a prior stand
    in for a measurement, which is precisely the move this cone exists to
    stop making.
- **SUPERSEDED reasoning, kept because a reversed ruling stays legible:** `tools/build-self-host.sh` on the same source with the same seed
  finished in **37m51s** and produced **1,184,734 bytes — byte-identical to
  the vendored `Compiler.plan`**. That is the Phase H compile-self fixed
  point, reproduced on this machine rather than trusted from a manifest. So
  reaver emits a complete 1.18 MB module where we emit 6 bytes. The fork is
  closed: it is not my expectation that is wrong.
- **Localized, and far cheaper to chase than feared.** `Compiler_lex` emits
  **exactly one token and then Nil** — on a 514,178-byte source, on a
  946-byte one, and on a 317-byte one, in ~25 µs each. The lexer is not
  scanning the input at all; it bails after the first token. `parse_program`
  returning Nil is the correct response to a one-token program, so the parser
  was never the problem — the earlier note that "lex returns a non-empty token
  list" was true and misleading, because a `Cons` with a `Nil` tail is
  non-empty.
- **Consequence:** the target is `Compiler_lex`'s loop, reproducible on a
  317-byte file, so the 38-minute run is not needed to iterate. The precedent
  stands: D-015 was the same shape — a defect that 36 vectors, 52 clauses and
  four fuzz seeds never had the shape to find.
- **A gate materialized for free.** Phase 5(b) needs an expected output to
  byte-compare against, and the fixed point means **the vendored
  `Compiler.plan` IS that output**. No artifact needs preserving; the target
  is already in the tree, and now verified locally rather than assumed.
- **Status:** `ruled`
- **Upstream:** n/a.

### D-020 — bounded fixed point is an intentional x0k BPLAN extension: SUPERSEDED by D-033

- **Vector:** `v39_fixed_point_extension`
- **Sides:** x0k-plan constructs canonical `(0 0 15 1)` data. Direct
  legacy evaluation raises `ValueError: bplan: unknown op 'Fixed'`; its corpus
  lane first records a seed-load structural divergence because the unknown
  redex survives there while plan-vm normalizes it. Marduk raises
  `NotImplementedError: BPLAN op 'Fixed'`. Reaver raises `no primop "B"
  "Fixed" of size = 3`.
- **Status:** `superseded by D-033` (operator decision, 2026-09-27). The row
  is kept as written; the extension it ruled on is gone.
- **Ruling:** This is a deliberate extension, not an upstream-conformance
  claim. The prioritization mechanism requires byte-deterministic signed
  arithmetic with explicit scale and bounded overflow behavior; frozen PLAN
  provides only naturals and the upstream BPLAN tables provide no such type.
  The extension stays behind opcode 66, preserves PLAN's four core
  constructors, and represents every result as ordinary app/nat data. Its
  semantics are contracted by F1–F4 and the `fixed_point` test family.
- **Consequence:** Three-oracle runs must continue to report this row as the
  one expected extension divergence. A future upstream operation with the
  same name does not silently erase the row; it triggers re-adjudication.
- **Upstream:** n/a — the capability is x0k-specific.

### D-019 — lexing costs ~7x per token: exponential re-evaluation, and OURS

- **Vector:** `Compiler_lex` on a **19-byte** source, correctly shaped as
  `MkPair(len, content)`; reproduce with
  `cargo test -p x0k-plan --test phase5_stages --release -- --ignored --nocapture`
- **Sides:** marduk → lexes the 317-byte fixture in **1 second**, returning a
  real token list. plan-vm → **token 1 at 0.28 s, token 2 at 4.68 s, token 3
  at 32.3 s** on a *19-byte* source, and no further.
- **Status:** `ruled` — attributed and fixed; see below.
- **The growth is the finding.** Each token costs about **7× the previous
  one**. That is exponential, not the quadratic that governs the bytes
  primitives, and it does not scale with input size: 19 bytes and 317 bytes
  both stall within the first handful of tokens. Extrapolating, token 7 is
  days.
- **I diagnosed this wrong twice before measuring it, and both errors have
  the same shape.** First I read 100% CPU with flat RSS as "just slow, needs
  jets". Then, when a 19-byte source also failed to finish, I read the same
  signature as "non-termination" — our TCO makes an infinite tail loop look
  exactly like this. Both readings were inferences from a *signature*.
  Printing per-token timings took one minute and settled it: it is neither.
  **A signature is consistent with several mechanisms; that is what makes it
  a signature and not a measurement.**
- **Hypothesis, explicitly not an attribution:** lost sharing. Exponential
  blowup in a single left-to-right pass is the signature of work being
  redone, and `machine.md` § "What this machine is not" already records that
  `SPEC.txt` describes reduction as **in-place graph mutation** (`o#x`) while
  this machine returns new values without updating the node. Every reference
  to an unevaluated node then re-evaluates it. D-015 plausibly made that
  observable by changing `K::KalApp` from executing to *constructing* — which
  is correct per the rule and leaves more unevaluated nodes around to be
  re-forced. **That is a story that fits the numbers, which is exactly what
  the last two readings also were.** It needs a measurement — a reduction
  counter, or a memoized-update experiment — before anything is changed.
- **ATTRIBUTED 2026-08-26, by measurement rather than by reading.** A jet
  fires once per evaluation of the law it replaces, which makes it a counter.
  Applying `double(x) = Add x x` — one argument, two references — to an
  **unevaluated** `nat_byte_len(255)`:

  | references to one unevaluated redex | evaluations |
  |---|---|
  | 2 | **2** |
  | 3 | **3** |

  **Exactly one evaluation per reference.** There is no update-in-place and no
  memoization: a redex reachable from k places is reduced k times. Under
  recursion, where each level references the previous level's unevaluated
  result from several handler positions, that compounds to k^depth — the
  ~7×-per-token growth D-019 measured. Both probes assert the *answer* (2 and
  3) as a control, so this is not counting a broken computation.
- **This is a deviation from the spec's reduction model, not a tuning
  choice.** `SPEC.txt` reduces by in-place graph mutation — the `o#x` rules —
  and `machine.md` § "What this machine is not" already records that this
  machine returns new values instead. That was written as a difference in
  *style*. It is a difference in **complexity class**, and the corpus could
  never have shown it: all 38 vectors are shallow, and exponentials only bite
  with depth. `Compiler.plan` is the first thing in this repo deep enough to
  expose it.
- **Consequence:** this is the Phase 5 blocker, and it is not a jets
  question. Jets make a slow thing fast; nothing makes an exponential
  tractable at scale.
- **FIXED: per-run memoization, keyed by node identity.** The choice between
  the two options turned on the codec, and the codec ruled *for* memoization
  rather than against it: the seed dump dedups by `Rc::as_ptr`, and a memo
  returns **the same result `Rc`** for repeat evaluations, so it *increases*
  the sharing the codec is trying to find. The indirection cell would have
  been more faithful to `o#x` and would have changed `V` everywhere, for a
  contract that was not actually in tension.
  - The table holds the **key's `Rc`** as well as the result. Not redundant:
    the key is a raw pointer, and without an owning clone a node could be
    freed and a different value allocated at the same address — turning the
    memo into a source of wrong answers rather than fast ones.
  - Sound because PLAN reduction is pure: no effects at the core, and RPLAN
    refuses (D-018). `depth` is deliberately not part of the key — it bounds
    nesting, it does not change the answer.
  - Consulted only on the application path, which is the only shape `E`
    recurses into.
- **Verified as a cost change and not an answer change**, which is the whole
  claim: the sharing probes go 2→1 and 3→1 with their answer controls intact;
  the spec lane holds at 33/36 with the same three marduk defects; the legacy
  lane holds at 25/45; the whole crate suite stays green. Nothing moved
  except time.
- **Effect, measured:** lexing 19 bytes went from *token 3 at 32.3 s and
  never finishing* to **7 tokens in 0.40 s**, and `parse_program` from `Nil`
  to a real program. The 317-byte fixture now compiles end to end in ~34 s.
- **Status:** `ruled`
- **Upstream:** n/a — ours.

### D-018 — RPLAN op 82 answered `0` where the reference refuses

- **Vector:** `substrate/crates/platform/x0k-plan/vectors/v38_rplan_refuses.json` — `(<82> ("Now" 0))`
- **Sides:** marduk → `NotImplementedError: RPLAN op 82: implemented in
  marduk.runtime.rplan (not yet wired)`; plan-vm → **`0`**
- **Governing rule:** `NONE` in `SPEC.txt` — RPLAN is upstream's extension and
  upstream marks it *tentative*.
- **Status:** `ruled`
- **Ruling:** **A stub that answers is worse than one that refuses, and this
  was also a live divergence.** `eval.rs` returned `0` for every RPLAN
  operation. The named ops behind 82 are `Input`, `Output`, `Warn`,
  `ReadFile`, `Print`, `Stamp`, `Now` — a clock, a filesystem and two console
  streams. A program asking `Now` got `0` and carried on computing with an
  invented number, with nothing anywhere reporting that the answer was made
  up. That is the silent-wrong-answer shape of D-001b, D-006 and D-014.
  It now refuses with `UnimplementedOpcode`, matching marduk.
- **Why the corpus never caught it:** nothing exercised the opcode. The
  spec-form fuzz lane hit it **once** — D-000b classified one of ten seed-2
  divergences as "RPLAN 82" — and it was set aside as a known stub rather
  than followed. A classified divergence is not a ruled one, and this row is
  what that distinction costs when it is skipped.
- **Staying out is the decision, not a gap.** Recorded in `machine.md`
  § "RPLAN: the opcode we decline". x0k's effects live above the spec (the
  fold and reified-continuation conventions), upstream marks RPLAN tentative
  so building now buys a moving target, and it is off the self-hosting path
  **by measurement**: of 726 bindings in `Compiler.plan`, exactly 5 reach
  opcode 82 and `Compiler_main` is not among them. What would reopen it is a
  cell needing PLAN-level I/O rather than x0k-level effects — and then the
  work is vectors against reaver's RPLAN, not a guess at seven operations.
- **Upstream:** n/a — ours.

### D-000d — the loaded compiler cross-checks against reaver, at a bounded scope

- **Method:** for a binding in the shipped `Compiler.plan`, compare reaver
  tracing it **from the original module** against reaver tracing **our
  re-emission of the value we loaded from that module**. Agreement means our
  reader recovered the value the text denotes, judged by the canonical
  implementation rather than by us.
- **Result:** 6 of 6 agree on the **full** traced value, not a first line —
  `Compiler_Ok`, `Compiler_Cons`, `Compiler_MkPair`, `Compiler_shift_left`,
  `Compiler_nat_byte_len` (8 lines) and `Compiler_nat_eq` (11 lines).
- **Status:** `ruled`
- **Scope, stated because the criterion says "file" and this is not one:**
  Phase 4's third exit criterion asks that a reference load of *the same file*
  yield a structurally equal value. This is six bindings, chosen to span
  constructors, an arithmetic helper and a recursive law. The whole-file
  version is **not available**, and the reason is measured rather than
  assumed: re-emitting `Compiler_main` produces **446,742,582 bytes from a
  1,184,734-byte source**, a 377× blowup, because `compileExpr` inlines every
  resolved global by value and the emitter has no way to recover the sharing
  that `#bind` provided. `Compiler_lex` alone is 292 KB.
- **Consequence:** a whole-module cross-check needs a **sharing-aware
  emitter** — one that detects repeated subvalues and re-binds them — which
  is a real piece of work and not a tweak. Until then this row is the
  strongest statement available about the reader's fidelity, and it is a
  sample.
- **First extraction was wrong, and the control caught it.** Reaver echoes
  each `#bind` name as it loads, so "the line after the binding's name" picks
  up the *next* binding's echo rather than the trace — every pair read as
  DIFFER with nonsense on the left. The traced value is at the end of the
  output, and for multi-line values the whole block has to be compared;
  comparing one line would have called `nat_eq` agreement on its last three
  characters.
- **Upstream:** n/a.

### D-000c — the reaver corpus lane, and what it confirmed

- **Method:** every value vector emitted as Plan Assembler text and run under
  reaver, answers compared to ours. Phase 2's stuck remainder; the blocker was
  a value→text emitter, which `assembler.md` now has.
- **Result:** **25 agree, 0 differ.** Refusals line up exactly — `v23`, `v28`,
  `v30`, `v33`, `v34`, `v35`, `v36` are refused by both.
- **Status:** `ruled`
- **Ruling:** reaver — PLAN proper, frozen and canonical — agrees with this
  evaluator on every corpus vector it can express. Three of those rows are
  the ones this cone turned on:
  - **`v18_elim_law` → 2.** D-010, where marduk says 5. The hand-written
    reaver case already said this; now the corpus does.
  - **`v36_selfref_let_leaks_index` → refused.** D-014, which we shipped a
    fifth `Val` constructor to get right and legacy still gets wrong.
  - **`v37_body_apply_constructs` → 3.** D-015, found hours earlier by the
    Phase 4 reader.
  - **`v29` → `(#law 3 …)`** and **`v31` → accepted**, confirming D-009's
    reading against marduk on both call sites.
- **What this does NOT claim.** Two vectors have **no assembler text**: `v24`
  holds an unreduced redex in argument position, `v27` inside a pin, and the
  value language evaluates what it reads. Their inexpressibility is the
  assembler's, not the emitter's, and it is a permanent limit on what reaver
  can adjudicate — recorded rather than rounded off. Cog vectors are also out
  (they are the servitor effect protocol, not values).
- **One row reads as a difference and is not.** `v19_seq`: ours `77`, reaver
  `"M"`. 77 is ASCII `M` and reaver renders a nat as a string when it can.
  Recorded because the next reader of this table will trip on it.
- **Upstream:** n/a.

### D-000b — the spec-form fuzz lane is saturated, not dry

- **Method:** four seeds (1–4) of the spec-form generator against the marduk
  oracle, 28 minimized divergences, each classified by mechanism.
- **Result:** 18 × D-003 (stuck application forces its argument), 9 × D-001b
  (`<0>` dispatch), 1 × D-002 (quoted-nat pin unwrap). **Zero unclassified.**
  Seed 4 produced no divergences at all.
- **Status:** `ruled`
- **Ruling:** The lane has nothing further to teach *at this pin*. Every
  divergence it produces is downstream of three already-adjudicated defects,
  so more seeds buy more instances, not more knowledge. This is saturation —
  the finder is working and the findings are exhausted — and it is a
  different claim from "the evaluator is conformant", which nothing here
  supports.
- **Consequence:** Fuzzing is not the next increment; **fixing is**. Re-run
  these seeds after Phase 3b, where they become a regression check with a
  known-good answer (zero divergences) rather than a discovery tool.
- **Honesty note on the classifier:** its first version reported one "new
  mechanism". That was a missing rule, not a finding — the case was
  `(<66> (Add 0 <8>))`, a BPLAN op with a pin argument, i.e. D-002. A
  classifier's `UNCLASSIFIED` bucket measures the classifier as much as the
  corpus, and the first reading of it was wrong.

### D-000 — what agreed

- **Vector:** the other 16 of 23 value vectors.
- **Sides:** legacy and marduk produce structurally equal normal forms.
- **Status:** `ruled` (recorded because a run finding no divergence in a
  region is evidence, and unrecorded evidence gets re-derived)
- **Ruling:** Core WHNF reduction, de Bruijn law bodies, and the BPLAN
  arithmetic/comparison/bit ops agree between the two evaluators on every
  vector that does not go through D-001 or D-002.
- **Consequence:** none.
- **Coverage this does NOT claim, stated because a narrower green reads as
  the wider one:** 9 cog vectors were skipped (the effect protocol is
  legacy-side); no seed/pin-id and no canonical-byte assertions ran on the
  marduk lane (both are servitor host-protocol codec over legacy Vals); the
  fuzz lanes were run against marduk (seed 1) but not against reaver; and
  reaver is still not an *oracle* — it has now executed three hand-written
  cases (D-002, D-003, and two instrument controls), which settles those rows
  but is not the corpus. D-001's reaver side remains a reading of `Plan.hs`
  (the absence of any `op 1` / `op 2` clause) — which, for an absence, is
  about as strong as reading gets.

## Divergences already known before this cone

Carried in from prior work, to be re-checked against marduk and reaver rather
than re-derived:

- **Seed dedup is sharing-sensitive.** Seed bytes encode one `MkPin-1` row
  per law-nesting depth via CPython obmalloc freelist behavior. Regression
  vector `v22_seed_law_dedup`. This is a *CPython artifact leaking into
  canonical bytes* — the strongest existing evidence that legacy-parity was
  the wrong target. Prime upstream issue candidate (intent `0c1f8830`).
- **`nat()` unwraps quoted-nat pins.** A compiler encoding leak, documented
  as load-bearing in `corpora/x0k/implementation/plan-vm/machine.md`.
- **Three law-construction entry paths** (canonical opcode 1 / BPLAN `Law`
  intercept / `_b_law` fallback with `+1` and evaluated fields) that do not
  obviously agree.
- **Single-letter do-bind parse failure** in the bootstrap compiler. Upstream
  issue candidate; affects fuzz generation, not evaluation.

### D-021 — the evaluation memo is unbounded, and stage (c) cannot run

- **Vector:** `cargo test -p x0k-plan --test phase5_stage_c --release -- --ignored`
  (compiling `Compiler.gls`, 514,178 B)
- **Status:** `closed` — superseded by main's `Weak`-memo (see Closure below).
- **Measurement:** RSS climbs ~2 GB/s and does not level off. 19 GB at 10 s,
  49 GB at 25 s, 77 GB at 40 s, 104 GB at 55 s, 134 GB at 70 s. Killed both
  times before it could exhaust a 249 GB machine that is the operator's shared
  build box. **reaver compiles the same source in ~1.9 GB**, so this is
  roughly 70× the reference's appetite, not a large-input inevitability.
- **This is a defect in D-019's fix, and it is mine.** Memoization traded an
  exponential in time for an unbounded appetite for memory. The table holds an
  owning `Rc` per memoized node — necessary, so the address cannot be recycled
  — and nothing ever evicts. At 317 bytes that is invisible; at 514 KB it is
  fatal.
- **The first bound I tried did not work, and the record says so.** Memoizing
  only nodes with `Rc::strong_count > 1` was supposed to keep the table to
  genuinely shared nodes. Re-measured: **134 GB at 70 s, indistinguishable
  from the unfiltered rate.** In a compiler most nodes *are* shared, so
  filtering on sharing filters almost nothing. It is kept — it is worth ~1.6×
  in wall time from reduced churn — but its comment now states what it does
  and what it does not, because a comment claiming a fix that measurement has
  refuted is worse than no comment.
- **Not the same as D-019's mechanism, and worth not conflating:** D-019 was
  work redone, visible as time. This is work *retained*, visible as memory.
  The fix for the first caused the second.
- **Next:** bound the table — a size cap with eviction, or scoping the memo to
  a sub-computation rather than a whole run — and then find out what the
  ceiling actually needs to be, given reaver does it in 1.9 GB. **Not attempted
  here**: memory-management design at the end of a long session is how a fix
  becomes the next defect, which is precisely what this row is about.
- **Stage (b) is unaffected** and still byte-matches the reference; this is a
  scale problem, not a correctness one.
- **Upstream:** n/a — ours.
- **Closure (2026-09-01, salvaged from the `plan-vm-spec` branch):** this row
  was authored on a workspace branch (`0ba038e75`, 2026-08-27) whose owning-`Rc`
  memo never landed; main's memo landed independently as
  `HashMap<*const Val, (Weak<Val>, V), PtrHash>` with a `retain` sweep
  (`x0k-plan/src/eval.rs:57`, the `cff8f9f5e` lineage), which bounds
  retention by liveness rather than a size cap — the address-recycling hazard
  the owning `Rc` existed to prevent is answered by the `Weak` upgrade check
  instead. Status: **closed by supersession.** The row is preserved for its
  negative result — the `strong_count > 1` bound refuted by measurement — and
  for the D-019→D-021 lineage (a time fix becoming a memory defect). The
  branch's companion D-020 (jet seam hashing every law per call; per-node key
  cache, 37.99s → 4.42s) was likewise superseded by `seed::pin_id` on main and
  is not renumbered in: its mechanism is documented at the pin-identity seam.
  The branch is deleted; its two commits (`e8b7da42a`, `0ba038e75`) remain in
  the repo store under intent `abcf616d` for archaeology.

### D-022 — identity under in-place update: constructed form, and update state ends with its segment: RULED, 2026-09-26

- **Status:** `ruled`. The operator accepted it on 2026-09-26. It was
  drafted as a proposal under intent `c724500e`. It gates the
  in-place-update unit (intent `adc356f3`), and the contract clauses it
  wrote (U1–U3) are now normative.
- **Vector:** `x0k-plan/vectors/identity/i01_pin_interior_forced_elsewhere.json`,
  `i02_hash_across_sharing_path.json` and
  `i03_load_cached_seed_applied_twice.json`. They are tangled from
  `contract.md` § "Identity under update" and checked by
  `u1_seed_identity_is_the_constructed_form`,
  `u2_pin_survives_forcing_through_another_reference`,
  `u2_hash_before_and_after_a_sharing_path` and
  `u3_load_cached_seed_applied_twice`.
- **The question.** `gallowglass-substrate`'s accepted clause "The evaluator
  executes compiled laws and updates in place" left an Open Question: *how
  in-place update meets values shared beyond one reduction.* `S0(0 i) = Ei;
  <i>` wraps a weak-head value whose sub-terms may be referenced elsewhere.
  A law body's quoted constant is shared by every call to the law. Hosts
  keep evaluated seeds across dispatches (`cell-dispatch` load cache,
  `90a8c681`). A literal `o#x` therefore rewrites pin interiors, seed bytes
  and the `OnceCell` pin-id memo after those values have been named, and it
  carries reduction state from one segment into the next.
- **Sides.** All four references build a pin at WHNF. They disagree about
  what names it:
  - **SPEC.txt** defines no hash. Its prose says only "content addressing"
    (`upstream/SPEC.txt:51-53`). `S0(0 i) = Ei; <i>` (`:13`) is WHNF.
    Upstream `spec/Plan.hs:7` has `P !Val` and `:25` has `op 0 n = P n`.
  - **reaver** builds pins at WHNF: `op 0 [N 0, !n] = mkPin n`
    (`src/hs/Plan.hs:329`), and the pinned value is strict to WHNF only
    (`Types.hs:21`, `P ByteString [Val] !Val`). The hash is lazy SHA-256 of
    `canonize` (`Plan.hs:301-304`, `Print.hs:558`), and `extract` walks and
    forces the whole value (`Print.hs:138-146`). A saturated application is
    a GHC thunk rather than an `A` node (`Plan.hs:251-252`), so the hash is
    taken over the **normal form**. GHC's own thunk updates cannot move it,
    and it diverges when the contents do. Pin equality is hash equality
    (`Types.hs:35`).
  - **planvm-amd64** normalizes at pin time (`plan.s:3647-3649`,
    `MkPin: FORCE`) and copies the result into a frozen heap. Its manual
    calls that the old behaviour: "In the new PLAN standard, pins are *not*
    guaranteed to be normalized". The manual plans to separate construction
    from freezing and to freeze "only then" at step end
    (`doc/planvm-amd64.tex:6888-6901`). `ROADMAP.md:64-65` agrees, and so
    does `doc/judge.tex:536` ("does not force pins and laws on
    construction"). The hash field is `0` (`doc/MANUAL.org:2199`). Thunks
    are overwritten with indirections, but the frozen copy is out of their
    reach.
  - **marduk** declares "Pin items reduce to WHNF, not full normal form"
    (`runtime/core.py:40-42`, `:470-473`). It updates cells in place
    (`core.py:135`), and those updates are visible through a pin's
    contents. It has no content hash.
  - **gallowglass**, whose PinId this crate reproduces, computes
    `compute_pin_id = hash(save_seed(v))` (`bootstrap/pin.py:42-48`,
    `spec/07-seed-format.md:452-466`). `seed.py` serializes the structure
    it is given and evaluates nothing (`dev/harness/seed.py:240-246`). That
    is **constructed form**. Its docs contradict each other:
    `spec/04-plan-encoding.md:518,536` say a pin is "always in normal
    form", and `SPEC.md:50` says WHNF.
  - **plan-vm today** also uses constructed form. `intern` dedups by `Rc`
    identity (`src/seed.rs:101`, `:148`) and evaluates nothing. `pin_id`
    memoizes in the node's `OnceCell` (`src/value.rs:31`,
    `src/seed.rs:481`). Values are never mutated, so nothing can go stale.
    `dump_data` forces at every node (`src/codec.rs`, "Forces at every
    node"), so journals already name the reduced form.
- **Governing rule:** `NONE — the spec does not decide.` SPEC.txt has no
  hash. 07-seed-format §10 says the xocore spec "does not mandate a hash
  algorithm". The references that do name pins disagree: reaver uses the
  normal form, and gallowglass the constructed form.
- **Ruling:**
  - **(a) Identity.** There are two codecs with two identities. The data
    codec (journal preimage) takes identity over the **reduced** form, as
    it already does. The seed codec takes it over the **constructed** form:
    seed bytes, pin id, pin-id memo, and host caches keyed on seed bytes.
    `<(9 (I 4))>` and `<(9 4)>` are different pins. Constructed form is
    chosen over reaver's normal form for four reasons. It is total, so
    `v27`'s erroring interior still has a name. The seed codec transports
    redexes by construction (S5 bundles, durable suspensions). Every PinId
    already on the network is such a hash. And it costs a walk rather than
    a normalization. What this gives up is agreement with reaver on pins
    that hold redexes.
  - **(b) Reach.** For identity, updates are **kept from reaching**
    readers at all. Constructor fields are write-once, and `o#x` records
    the result beside them. For cost, update state is **confined to the
    segment**. A node shared beyond one segment carries no reduction state
    into the next, so each segment that opens from the same capture
    performs the same reductions. Pins are neither normalized nor frozen
    at pin time, because `S0` is WHNF and normalizing would turn `v27` into
    an error. Freezing alone would not suffice either: captures are not all
    pins.
- **Consequence: engine obligations for the in-place unit (`adc356f3`).**
  1. Write-once constructor fields. `o#x` records the result in an
     indirection or result slot. Destructive overwrite is allowed only
     where no identity reader can reach the node afterwards.
  2. `intern`/`save_seed`, `compute_pin_id`, the `pin_id` memo, `val_eq`
     and the jet key read constructor fields only. `dump_data` may follow
     result slots.
  3. `S0` stays at WHNF, with no normalize or freeze at pin or hash time.
  4. A segment boundary the engine can see, which hosts mark at every
     journaled edge. The contract's `segment` bracket is where it binds.
     Update state on nodes shared beyond the segment is invisible after
     the boundary. The mechanism (epoch stamp, undo log, capture overlay)
     is the engine's choice, and `u3`'s per-segment reduction counts are
     the test.
  5. Retire the thread-local sharing cache without inheriting its reach
     (see Measurement).
- **Measurement: today's engine meets U1/U2 but not U3 in general.**
  `eval.rs`'s memo is thread-local (`MEMO`, `eval.rs:1734`) and outlives
  every call. An entry keyed on a node a host keeps alive answers the next
  segment's reduction. The probe used the `i03` shape with a costlier
  quoted constant, `C = (I (I … (J 4)))`, and a jet on `J` as the counter,
  over three dispatches of one load-cached program:

  | nesting of `C` | reductions of `J` per segment |
  |---|---|
  | 0, 5 | `[1, 1, 1]` |
  | 10, 20, 40 | `[1, 0, 0]` |

  The journals are identical in every row. The violation is cost only,
  which is what the engine-policy rule governs. The shipped `i03` is below
  `MEMO_MIN_STEPS`, so it passes today, and that is an accident of size,
  recorded here. The probe was a throwaway test and is not committed,
  because a red vector would break the "passes today" bar. It becomes a
  vector when the in-place unit binds `segment`.
- **Legacy lane (run 2026-09-25, `differ --vectors <dir holding i01–i03>`, 0/3):**
  `assert_seed` first compares the seed bytes of each loaded vector. That
  check **agreed** with the reference `save_seed` on all three vectors, so
  the goldens are the reference's bytes and not only ours. All three then
  fail at the next step, **LOADED SEED VALUES DIFFER**, because the two
  lanes load the same bytes into different values. Legacy normalizes
  everywhere. In `i01` it loads `(7 <(0 (9 4))> 4)`, with the pin's
  interior and the argument reduced. In `i03` it loads the law with `C`
  already reduced to `4` inside its body. Ours stops at WHNF and returns the
  redexes as built. The mechanism is the D-003/D-007 family. For this
  row, legacy's load-and-resave amounts to taking identity over the reduced
  form, which is the reading D-022 rejects. That makes the failure
  expected, and it is the point of the row. Run the three with `--vectors`
  on a directory whose parent holds `oracle/`, because the differ locates
  the oracle at `<vectors>/../oracle/plan_oracle.py`. A run against
  `vectors/identity` directly dies at `substrate_info`.
- **Upstream:** not filed. Candidate: the gallowglass doc contradiction
  (`04-plan-encoding.md` vs `SPEC.md`), and whether a PinId is over
  constructed or normal form, which reaver and `pin.py` answer differently.

## The reaver oracle's first run (2026-09-26): four classes, PROPOSED

`differ --oracle reaver` (reaver `f72fe24d`, `oracle/reaver/ReaverOracle.hs`)
ran the value corpus and three spec-form fuzz seeds. Corpus: 34 of 37 agree
live, 31 of 37 against the frozen records. Fuzz seeds 1–3: 1061 normal forms
match, 315 both-error, 23 divergences. Every divergence falls in one of the
four classes below. Nothing here has been ruled, and no row below changes the
evaluator. They are drafted for operator review.

The rows sit here, ahead of the freeze section, because main has edited
D-023 to D-026 since this lane branched, and a row appended beside them would
conflict. Their order in this file is not their order in time. D-027 is left
unassigned. Of the 23 fuzz divergences, D-028 accounts for 7, D-029 for 10,
D-030 for 1 and D-031 for 5.

### D-028 — the bare-nat BPLAN `Law` intercept drops the `+1` and evaluates nothing: RULED, 2026-09-26

- **Vector:** `x0k-plan/vectors/v14_law_intercept.json`, `(<66> (Law 2 7 1))`,
  and `v31_bplan_law_arity_zero.json`, `(<66> (Law 0 3 4))`. Fuzz: 7 of the 23
  divergences. The smallest is `(<66> (Law <4> 4 49242))`.
- **Sides:** plan-vm → `{2 7 1}` and `{0 3 4}`, arity verbatim, fields
  unevaluated. reaver → `{3 7 1}` and `{1 3 4}`. Where a field diverges or
  errors, reaver errors too (`(<66> "Sz")` as a name: `no primop "B" "Sz"`)
  and plan-vm answers. legacy (`bplan.py _bop`) → plan-vm's answer, which is
  where plan-vm got it. marduk → arity `a`, with fields evaluated, and it
  refuses `a = 0` (D-009).
- **Governing rule:** `Plan.hs` `op 66 ["Law", !a, !m, !b] = L (nat a + 1) m b`.
  All three fields are forced by the bang patterns, and the arity is `a+1`.
  `SPEC.txt` `S0(1 a m b) = Ea; J(Na+1)mb` is the same rule on the core path.
- **Status:** `ruled`. The operator accepted it on 2026-09-26.
  **Implemented** 2026-09-26 in change `zqpolqps` (lane
  `claude-planvm-rulings`), together with D-031(a): both intercept arms are
  deleted, so a bare-nat `Law` or `Pin` spine takes `dispatch_prim`. v14 is
  re-frozen to `{3 7 1}` and v31 to `{1 3 4}`. Nothing else in the frozen
  corpus moved. Contract clause C1, the crate README and `machine.md` no
  longer call the intercept deliberate.
- **Where the intercept came from.** `eval.rs`'s `("Law", 3)` arm ports
  legacy `bplan.py`. Its `_bop` routes a bare-nat `Law` spine to
  `L(a if is_nat(a) else 0, n, b)`. That routing existed "through bplan's
  jet-aware constructors" so that `Elim` scrutinees would not fall back to the
  jet-less `plan.evaluate`. The `+1` and the field evaluation were dropped
  along the way. That was a side effect of a performance routing, not a
  decision about law semantics. `README.md` ("Law-construction semantics
  differ by entry path, deliberately"), `machine.md` ("three entry paths with
  three different semantics, all ported, all load-bearing") and contract
  clause C1 ("A second convention, deliberately — it is upstream's
  extension") then recorded the port as design. "Upstream" there means the
  legacy harness, and that lane has been retired. The design note describes a
  legacy quirk. It is not the evaluator's spec.
- **D-025 is wrong on the facts, and so is D-008's second half.** Both say
  plan-vm answers v31 with arity 1, "agreeing with reaver". v31's head is the
  bare nat `"Law"` with three arguments, so it takes the intercept, which
  has had no `+1` since before D-008 was written (`eval.rs` as of
  2026-08-28). plan-vm answers arity 0, and the frozen record holds
  `["l!",0,"0",["n","3"],["n","4"]]`, not the arity-1 law D-025's
  Consequence describes. Nobody executed plan-vm on v31 for either row. The
  reaver answer was carried across as ours. D-025's ruling ("plan-vm is right")
  is therefore unsupported. Its governing rule is right, and it is this row's
  rule.
- **Ruling (proposed):** reaver is right. Delete the intercept's `Law` arm so
  that a bare-nat `Law` spine takes `dispatch_prim`'s `"Law"` arm, which
  already evaluates three fields eagerly (`prim_eager_count`) and adds the
  `+1`. That is `Plan.hs`'s rule verbatim. The `Pin` arm beside it has the
  same origin and is D-031(a). The `Elim` arm is not affected: it is
  constructed without evaluation in `Plan.hs` too (`match p l a z m o`, only
  `o` forced).
- **Consequence (if ruled):** v14 re-freezes to `{3 7 1}`, and v31 to
  `{1 3 4}`, which is what D-025 said it held. D-025 becomes `superseded by
  D-028`. It cannot be edited in this commit without conflicting with main,
  so the landing should mark it. Contract clause C1's intercept assertion
  flips to arity 3. README and `machine.md` lose the "three paths" paragraph:
  two of the three were one quirk. Measured blast radius: see the
  measurement note below.
- **Upstream:** n/a. The quirk is ours and legacy's, not reaver's.

### D-029 — `Div` and `Mod` by zero: zero here, an exception in reaver: RULED, 2026-09-26

- **Vector:** none in the corpus when ruled. Since 2026-10-04,
  `x0k-plan/vectors/v54_div_by_zero_is_zero.json`, `(<66> (Div 7 0))`,
  holds the ruling (intent 3ad8eeee). Minimal fuzz reproducers: `(<66> (Div <0> <1>))`
  (the quoted-nat pins read as 0 and 1 under N2) and `(<66> (Mod 12805 <8>))`.
  10 of the 23 fuzz divergences.
- **Sides:** plan-vm → `0` (contract clause P1: "`Div` and `Mod` by zero are
  zero, not errors"). legacy → `0`. marduk → `0`. reaver → Haskell
  `divide by zero`, an exception that is not a PLAN value and cannot be caught
  by `Try`, because `planTry` catches only `PLAN_EXN`.
- **Governing rule:** `NONE — the spec does not decide`. `Div` and `Mod` are
  BPLAN, not `SPEC.txt`. `Plan.hs` `op 66 ["Div", x, y] = N (nat x `div` nat y)`
  says nothing on purpose about zero. It inherits GHC's behavior.
- **Status:** `ruled`. The operator accepted it on 2026-09-26.
- **Ruling (proposed):** `ambiguous`, and plan-vm keeps `0`. Two independent
  implementations chose `0` deliberately. Reaver's answer is a host crash
  rather than a PLAN result: no PLAN program can observe it, since `Try`
  cannot catch it. The self-hosted compiler already guards the divisor itself
  (`Compiler.gls`: "`Reaver.BPLAN.div` in a 0-guard"), which shows compiled
  code cannot rely on reaver here in any case. Servitor's orchestrator `.gls`
  files declare `div` directly, and whether they ever divide by zero was not
  measured.
- **Consequence:** none for plan-vm. The reaver lane buckets
  `reaver: divide by zero` against a Rust `0` as an expected divergence.
  Nothing frozen changes: no frozen record exercises it.
- **Upstream:** candidate. Ask reaver to define the zero divisor, either as
  `0` or as a PLAN `Throw`.

### D-030 — `Hd` returns one application level; reaver and marduk return the spine's head: RULED, 2026-09-26

- **Vector:** none in the corpus. Minimal fuzz reproducer (seed 2):
  `(<66> (Hd ({1 4 (0 3 3)} ({1 0 (1 0 1)} ({1 10 2} <0>)) 11696259800027155551)))`,
  which reduces to `Hd (3 3 N)`.
- **Sides:** plan-vm → `(3 3)` (`Val::App(f, _) => f`, the function part of
  the outermost binary application). legacy → the same (`_b_hd`: `v.fun`).
  reaver → `3`. marduk → `3`, and its source says why: "Reaver's Hd returns
  the App's f (innermost head). For a multi-arg spine (((f a) b) c), this is
  f — i.e. spine[0]."
- **Governing rule:** `Plan.hs` `op 66 ["Hd", r] = case r of A f _ -> f; x -> x`,
  where `A f xs` holds the whole spine, so `f` is its head.
- **Status:** `ruled`. The operator accepted it on 2026-09-26. It is implemented only after its blast radius over pinned cogs and cell seeds is measured; a pinned change returns to the operator before landing.
  **Measured and implemented** 2026-09-26 in change `psstrtqx` (lane
  `claude-planvm-rulings`), on top of D-028. Nothing pinned moved.
  `compile_cogs --verify`, uncached (`X0K_COG_CACHE=off`): all 14 pinned cog
  artifacts byte-identical, exit 0. `tools/cell-seed check` is in step for
  calendar, sci, triage, thoughthook and settlement; that compile path
  serializes and never evaluates. The cells' evaluating tests are green:
  `x0k-thoughthook` (30), `x0k-cell-faces --features dispatch` sci_schedule,
  triage_outstanding, package_programs and claim_inference_contract (11), the
  calendar, sci and triage pytest suites (134), and `x0k-operations`
  `cell_dispatch` (97 of 98; the one red,
  `captured_inference_edge_refuses_untrusted_callers_without_submission`,
  needs the gate's `SERVITOR_CONTROL_TEST_BIN` and does not reach `Hd`). In
  the frozen corpus only the new v40 record appears. No `.gls` reachable from
  those cells declares `Reaver.BPLAN.hd`, and neither compiler lowers to
  `Hd` on its own. The selfhost fixture's `head_pin` answer is unchanged (1):
  `hd (add 1)` is the pinned `add` either way.
- **Ruling (proposed):** reaver is right, and marduk already followed it.
  plan-vm has legacy's `Hd`: the D-001b shape again, a port of the retired
  lane's reading. `Hd` should walk to the spine's head.
- **Consequence (if ruled):** a one-line evaluator change, with a new
  corpus vector `v40_hd_spine_head` frozen at `3`. Blast radius, not
  measured: no live `.gls` source declares `Reaver.BPLAN.hd`. The only user
  is the selfhost fixture `bplan_intrinsics.gls` on main (`head_pin`), and
  that fixture's recorded answer should be re-derived. The self-hosted
  compiler does not lower `hd`.
- **Upstream:** n/a.

### D-031 — pins: reaver forces a pin's whole interior; plan-vm forces none, or the head: RULED, 2026-09-26

Two mechanisms, five fuzz divergences (one (a), four (b)), one symptom, a pin whose interior holds a
failing or divergent redex. reaver refuses it, and plan-vm answers or
refuses the other way round.

- **(a) the BPLAN `Pin` intercept.** `(<66> (Pin (<0> (0 (<165> <32987>)))))`,
  fuzz seed 3. plan-vm's bare-nat `("Pin", 1)` arm wraps its argument
  unevaluated. This is legacy `_bop` again, the same routing as D-028. Both
  `Plan.hs` (`op 66 ["Pin", i] = mkPin i`) and `SPEC.txt` (`S0(0 i) = Ei; <i>`)
  evaluate the argument. `dispatch_prim`'s `"Pin"` arm evaluates it to WHNF
  (`prim_eager_count` 1). **Ruling (proposed):** delete the arm with D-028's.
  The fallback is the spec. On this reproducer, both sides then refuse.
- **(b) how deep a pin is forced.** reaver's `mkPin` hashes the *printed*
  value (`SHA256.hash (canonize pins v)`), and printing forces the whole
  interior. A reaver pin is therefore always in full normal form. `SPEC.txt`
  forces the interior to WHNF only, and D-022 ruled plan-vm's identity is
  the constructed form. Fuzz seeds 2 and 3 have four cases: a pin literal
  whose interior is an unreduced redex (`<(<66> (0 "Law" <66> <7> <10>))>`
  and three like it). reaver cannot hold that value at all, because loading
  it forces it. plan-vm holds it and, in one case, refuses to execute it
  (`_bexec: bad pin content App(…)`, correct under `SPEC.txt`'s `X`, which
  has no rule for a pinned application). Since D-034 (2026-10-03) plan-vm
  does not hold it at all: a pin whose interior is a redex is refused at
  decode, before it can be stored, hashed or executed, and `_bexec` sees only
  a pinned application already in WHNF. **Ruling (proposed):** `ambiguous`,
  no change. Deep forcing is a consequence of how reaver computes a hash, not
  a rule of PLAN. A pin whose interior is a redex is not reachable by
  evaluation under `SPEC.txt` at all: `S0(0 i)` evaluates `i` first. Only the
  codec and the fuzz generator can build one. This is v24 and v27's limit
  (D-000c) seen again in fuzz.
- **Sides, together:** plan-vm → answers, (a) unevaluated, (b) constructed
  form. reaver → refuses, or answers where plan-vm refuses (the `_bexec`
  case). marduk → not run on these.
- **Governing rule:** (a) `SPEC.txt` `S0(0 i) = Ei; <i>` and `Plan.hs`
  `op 66 ["Pin", i]`. (b) `NONE — SPEC.txt` does not say how deep a pin is
  forced, and D-022 chose.
- **Status:** `ruled`. The operator accepted it on 2026-09-26. (a) is
  implemented with D-028, in change `zqpolqps`.
- **Consequence:** (a) as D-028's. No corpus vector exercises the intercept
  on a failing argument, so nothing frozen moves. (b) none. The harness
  should stop generating pin literals whose interiors are redexes on the
  reaver lane, or bucket them as inexpressible, the way `reaver_emit.rs`
  skips v24/v27. D-034 did the second: both fuzz lanes bucket them as
  decode refusals.
- **Upstream:** n/a.

### Measurement: what a `+1` on the intercept turns red

Measured 2026-09-26 on this lane (base `7ca12d88`), with the intercept's
arm patched to `a+1` and not committed (`law-plus1.patch`, kept outside the
tree). The patch also carried an `X0K_LAW_INTERCEPT_TRACE` counter.

- **`cargo test -p x0k-plan`: three reds, all of them the frozen v14/v31
  answers.** `contract::c1_three_law_constructions`: the clause's intercept
  assertion, `expect(bop("Law", [2,7,9]), 2, …)`, now sees 3.
  `contract::z1_z2_the_frozen_corpus_holds`: v14 and v31 only. Their `nf`
  (`{3 7 1}`, `{1 3 4}`) and `resave` changed. Their input `seed` and
  `pin_id` did not, because a seed is the input's bytes.
  `differ::roundtrip_characterization::roundtrip_char_corpus`: v14 and v31
  only. All 9 cog records, and the 35 other value records, are unchanged.
  The other suites are green.
- **`compile-cogs --verify`: every pinned cog seed is byte-identical.** The
  trace counted **zero** intercept executions across all 14 manifest
  entries' compiles. Neither the self-hosted compiler nor any pinned cog
  reaches the arm. The run still exits 1 on `manifest differs:
  kernel/COGS-MANIFEST.json`. That mismatch is **not the patch's doing**, and
  it is not the seeds'. Every entry's `source_hash` and `seed_hash` matches
  its file. The manifest's `gallowglass.upstream_manifest.compiler_source`
  row records `Compiler.gls` at 561,583 bytes, but the tree holds 561,607.
  That is a pre-existing drift in the manifest header, last touched
  2026-09-06. It needs its own look, because `--verify` is red on this base
  without any evaluator change.
- **Compiled code does not use the arm.** `Core.PLAN.mk_law` is the only
  source-level route to a bare-nat `Law` spine: codegen lowers it to a pinned
  arity-3 law whose body is `(<66> ("Law" a m b))`. No `.gls` in the tree
  calls it, and `Compiler.gls` only lists it in the prim table. The
  bootstrap's `_law_app` helper (`_LAW_NAME_NAT`) is defined and never
  called. The only dumps holding the `Law` name nat as a spine head are v14
  and its staging copy.

**Blast radius:** v14 and v31's frozen records, contract clause C1's intercept
line, and two lines of `roundtrip-characterization.snapshot`. No cog, cell
seed, pin id or compiled output moves.

### Reaver becomes the only oracle; the run after D-028 and D-030 (2026-09-26)

The operator retired marduk as the differential harness's oracle on
2026-09-26, and change `kmrqmpsn` (lane `claude-planvm-rulings`) made reaver
the default and only one. `differ` refuses `--oracle marduk` and
`--oracle legacy` by name. `oracle/plan_oracle.py` is deleted, so no Python
runs in the evaluation chain. `--freeze-bundles`, the one thing that sidecar
still did, now compiles with the self-hosted compiler natively.

One corpus run, on the evaluator with D-028 and D-030 in it (reaver
`f72fe24d`, 38 value vectors, 9 cogs skipped):

| | count | vectors |
|---|---|---|
| agree live, same normal form | 27 | |
| agree live, both refuse | 10 | v23, v25, v27, v28, v30, v33, v34, v35, v36, v38 |
| disagree live | 1 | v39: reaver has no `Fixed` (D-020) |
| reaver vs frozen records: agree | 34 | v14, v31 (D-028) and v40 (D-030) among them |
| reaver vs frozen records: disagree | 4 | v24, v25, v27: unreduced redexes (D-003, D-007); v39 (D-020) |

Every disagreement is one of the expected classes. No corpus vector
exercises D-029 (a zero divisor) or D-031(b) (a pin literal whose interior
is a redex), so neither appears here; they appear in fuzz runs, and the run
did not include one.

## The freeze (2026-09-26): marduk's four disagreements, re-adjudicated

The operator retired the legacy Python lane on 2026-09-26. The corpus's
checks became frozen records (`x0k-plan/vectors/frozen/`, contract clause
Z1), and the differential harness became an on-demand tool against marduk
alone. Its last run before the freeze agreed on 33 of 37 value vectors. Eight
of those 33 agreements are both-error. The four rows below re-adjudicate the
four disagreements for one new question: **which answer does the frozen
record hold?** Each was already ruled when marduk first joined the corpus, and
each row says so rather than re-deriving it. All four are **PROPOSED for
operator review**. The records hold this engine's answer, and Z1 passes on
them today.

### The legacy lane's last run, sorted (2026-09-26)

Before the lane was retired the harness ran the corpus against legacy one
last time, from a binary built from the pre-retirement `differ.rs` and oracle.
It passed 25 of 46. All 9 cogs agreed on event streams, per-boundary canonical
bytes and journal hashes. The seed bytes of all 37 value vectors agreed with
the reference `save_seed`, so the frozen `seed` and `pin_id` fields are the
reference's bytes as well as ours. The 21 failures were sorted against the
rows above. Twenty stop at `LOADED SEED VALUES DIFFER`: the two loaders
evaluate the same bytes and get different values. v33 stops at its normal
form.

| Vector | What legacy does | Ruled by |
|---|---|---|
| v06, v07, v17, v18, v32 | reads `<0>` as the direct pin constructor, so the spec-form eliminator loads as a pin | D-001 / D-001b |
| v26 | the same, on the spec-form pin | D-001b |
| v29 | the same, on spec-form law construction; marduk's arity is separately wrong | D-001b, D-009 |
| v28 | the same, and also accepts `S0`'s surplus argument | D-001b, D-006 |
| v33, v34 | evaluates the legacy `<1>`/`<2>` opcodes plan-vm refuses | D-001, D-001a |
| v09 | unwraps a quoted-nat pin in arithmetic (`7`, not `4`) | D-002 |
| v24, v25 | forces a stuck application's argument (v25: the forcing diverges, and the load falls back) | D-003 |
| v27 | normalizes under the pin | D-007, D-022 |
| v30 | answers `IsLaw 5 9` by ignoring the surplus argument | D-008 |
| v36 | returns the de Bruijn index where plan-vm meets the hole | D-014 |
| v37 | executes the law body where the spec constructs | D-015 |
| v38 | answers RPLAN op 82 with `0` | D-018 |
| v39 | has no `Fixed` | D-020 |
| v23, v35 | both lanes refuse to evaluate (D-008's exact counts, D-013's strict `Trace`); the loaded values differ only in each loader's fallback | see below; D-027 |

**None is unexplained by the evaluator rows, but v23 and v35 rest on one
thing no row rules on.** When evaluating a loaded template fails, both loaders
keep an unevaluated form. Legacy keeps the raw template, whose pins are
applications of the pin constructor `(P(0) x)`; that reading is legacy's
direct-`<0>` convention (D-001b). plan-vm's normalizing load keeps built `Pin`
nodes. The representation of a failed load has no ruling of its own. It
matters only for seeds whose evaluation fails, and the frozen `resave` field
now pins plan-vm's side of it.

D-027 (below, ruled 2026-09-26) settles it: neither fallback. Such a load is
the evaluation's typed error.

### D-023 — freeze `v18_elim_law` at the arity: RULED, 2026-09-26

- **Vector:** `x0k-plan/vectors/v18_elim_law.json`
- **Sides:** marduk → `5` (the name field), plan-vm → `2` (the arity field),
  reaver → `2` (executed under D-010). Run:
  `differ --oracle marduk`, 2026-09-26.
- **Governing rule:** `SPEC.txt` `C_l___{a m b} = l a m b`, with
  `A{a m b} = a` fixing `a` as the arity.
- **Status:** `ruled`. The operator accepted it on 2026-09-26.
- **Ruling:** plan-vm is right. It is D-010 unchanged: marduk's `C` transposes
  arity and name against the rule its own docstring quotes.
- **Consequence:** the frozen record holds `nf = ["n","2"]`. A marduk run keeps
  reporting this vector as a failure, and that failure is expected.
- **Upstream:** not filed; bundle with D-009/D-010.

### D-024 — freeze `v29_law_arity_plus_one` at arity 3: RULED, 2026-09-26

- **Vector:** `x0k-plan/vectors/v29_law_arity_plus_one.json`, `(<0> (1 2 3 4))`
- **Sides:** marduk → a law of arity 2, plan-vm → arity 3, reaver → arity 3
  (executed under D-009).
- **Governing rule:** `SPEC.txt` `S0(1 a m b) = Ea; J(Na+1)mb`.
- **Status:** `ruled`. The operator accepted it on 2026-09-26.
- **Ruling:** plan-vm is right. It is D-009 unchanged: marduk passes `Na` to
  `J` where the rule passes `Na+1`.
- **Consequence:** the frozen record holds the arity-3 law. The failure is
  expected on a marduk run.
- **Upstream:** not filed; the strongest candidate (D-009).

### D-025 — freeze `v31_bplan_law_arity_zero` as a law of arity 1: SUPERSEDED by D-028

- **Vector:** `x0k-plan/vectors/v31_bplan_law_arity_zero.json`, `(<66> (Law 0 3 4))`
- **Sides:** marduk → `PlanError: BPLAN Law: arity 0 is not a law`, plan-vm →
  a law of arity 1, reaver → arity 1 (executed under D-008).
- **Governing rule:** `Plan.hs` `op 66 ["Law", !a, !m, !b] = L (nat a + 1) m b`,
  the op-66 twin of `S0`'s `Na+1`.
- **Status:** `superseded` by D-028 (operator, 2026-09-26). Its plan-vm column was copied from reaver, not run: plan-vm answered v31 through the intercept with arity 0. Since D-028's change `zqpolqps` it answers arity 1, and the frozen record holds that.
- **Ruling:** plan-vm is right. It is D-008's second half unchanged: marduk's
  refusal exists only because it drops the `+1`.
- **Consequence:** the frozen record holds the arity-1 law. The failure is
  expected on a marduk run.
- **Upstream:** not filed; strengthens D-009.

### D-026 — freeze `v39_fixed_point_extension` at `(0 0 15 1)`: RULED, 2026-09-26; SUPERSEDED by D-033

- **Vector:** `x0k-plan/vectors/v39_fixed_point_extension.json`
- **Sides:** marduk → `NotImplementedError: BPLAN op 'Fixed'`, plan-vm →
  `(0 0 15 1)`, reaver → `no primop` (recorded under D-020).
- **Governing rule:** `NONE — the spec does not decide`. `Fixed` is an x0k
  BPLAN extension.
- **Status:** `ruled`. The operator accepted it on 2026-09-26.
- **Ruling:** plan-vm's answer is the contract. It is D-020 unchanged: the
  extension is deliberate and contracted by F1–F4, so no reference can
  confirm or refute it.
- **Consequence:** the frozen record holds `(0 0 15 1)` and its canonical
  bytes. This is the one expected extension divergence on a marduk run.
- **Upstream:** n/a.

### D-027 — a load whose evaluation fails is a typed error, never a value: RULED, 2026-09-26

- **Status:** `ruled`. The operator accepted the direction on 2026-09-26:
  when evaluating a loaded seed fails, the load returns a typed error, never
  a value. Contract clause S6 (`contract.md` § "A load whose evaluation
  fails is an error") is normative from this row.
- **Vector:** `x0k-plan/vectors/v23_law_extra_args.json` and
  `v35_trace_forces_first_arg.json`, the two the freeze sorted under this
  question. Checked by `s6_a_failed_load_is_the_evaluations_error`, which also
  loads `A(P(9), 4)` from clause S1, and by Z1: the frozen `resave` field of
  value vector whose seed's evaluation errs now records that error's kind.
  That is seven records, not two: v23, v28, v30, v34, v35, v36 and v38. The
  other five held the same fallback in their `resave` bytes; only v23 and
  v35 made it visible, because legacy's fallback differed there. v33 errs as
  a value but not as a seed: `(<1> n a b)` saves as a law's constructor
  spine, which the loader reads structurally (D-005), so its seed loads as a
  law and its record is unchanged. **Superseded for v33 by D-035
  (2026-10-03):** that spine has no seed, and saving it is refused.
- **Sides:** legacy → the raw template, pins as `(P(0) x)` applications
  (`seed.py`'s fallback under its direct-`<0>` convention, D-001b);
  plan-vm before this row → the raw template with built `Pin` nodes
  (`seed.rs`, `force(template).unwrap_or(template)`); marduk → not asked (the
  oracle's seed ops were retired with the legacy lane,
  `oracle/plan_oracle.py` `RETIRED_OPS`); reaver → has no seed loader.
- **Governing rule:** `NONE — the spec does not decide.` `SPEC.txt` has no
  seed format. `07-seed-format.md` says loading evaluates the template and
  does not say what a failed evaluation loads as; `seed.py`'s fallback is an
  implementation choice, not a stated rule.
- **Ruling:** a seed denotes the value its template evaluates to. When that
  evaluation fails there is no such value, and the load answers the
  evaluation's own `EvalError`, the same kind `force` returns on the saved
  value. The fallback is rejected because it is a value no evaluation
  produced: its shape was each loader's choice, a caller running it cannot
  tell it from a value that loaded, and re-saving it writes a seed the
  original never meant. The preserving mode is untouched. It evaluates
  nothing, so it still returns the template, and S4's fixpoint still holds.
- **Consequence:** `codec.md`'s loader returns `force(template)` under
  `Normalizing` (`seed.rs`). The seven frozen records above re-baselined
  (`resave` only; every other field unchanged). The differ's pure lane
  (`assert_seed_totality`) accepts a refused own-seed load exactly when the
  value's evaluation is refused too, and the round-trip characterization
  snapshot records the same seven vectors as `refused-load` instead of a
  byte layout. `CONTRACT.md` clause S4 updated.
- **Oracle run (2026-09-26, `differ --oracle marduk`, under `tools/heavy`):**
  33 of 37 value vectors pass, 9 cogs skipped. The four failures are D-023 to
  D-026's (v18, v29, v31, v39), the same as the freeze's run. marduk has no
  seed ops, so it cannot see this row directly; the run shows the loader
  change moved no normal form.
- **Upstream:** not filed. Candidate, with the D-005 family: `seed.py`
  falls back silently where `07-seed-format.md` is silent.

## Read-back, not evaluation (2026-09-27): D-003, D-007 and D-031(b) restated, RULED

### D-032 — every engine leaves a stuck argument and a pin's interior unforced; the disagreements were printers: RULED, 2026-10-03

- **Vectors:** `x0k-plan/vectors/v41_bad_pinned_app_refused.json` (the
  control), `v42_stuck_arg_not_forced`, `v43_pin_interior_whnf_only`,
  `v44_pin_literal_interior_not_forced`, and `v45_pinned_redex_executed`. Each
  of v42 to v44 carries v41's refusing term `(<(0 1)> 2)` where evaluation must
  not reach it, and eliminates the value holding it with `S0(2 …)`, whose
  branches ignore their fields and answer a nat. A nat carries no redex, so no
  printer can force one: the answer says what evaluation did, and nothing
  else. First written by the spec-oracle lane (2026-09-27, uncommitted),
  re-created here.
- **Sides (runs, 2026-09-27, `differ --spec-oracle`; plan-vm at this change,
  reaver `f72fe24d`, spec-Plan.hs `429816f4`):**

  | vector | plan-vm | reaver | spec-Plan.hs |
  |---|---|---|---|
  | v41 `(<(0 1)> 2)`, control | refuses | refuses (`tried to run a pinned app`) | refuses (`running bad pin`) |
  | v42 a stuck app `(0 BAD)`, eliminated | 179 | 179 | 179 |
  | v43 a pin built by `S0(0 i)` over `(0 (0 BAD))`, eliminated | 177 | 177 | 177 |
  | v44 the pin literal `<(0 BAD)>`, eliminated | 177 | 177 | 177 |
  | v45 the pin literal `<({2 0 1} {1 0 0xb6} 0)>`, applied to 5 | refuses (`_bexec: bad pin content`) | 182 | 182 |

  The control is what makes the other rows mean anything: without it a nat
  answer is equally consistent with a `BAD` that does not refuse.
- **Governing rule:** `SPEC.txt` `E[o:(f x)] = Ef; Ho(Af)` with `Hoa = o`
  (a stuck application is returned untouched), `S0(0 i) = Ei; <i>` (a pin's
  interior is taken to WHNF, no further), and `E[o] = o` (a pin is not
  descended). For v45: `X[<{a m b}>, e]` and `X[<o:@> x, e]` are the only
  rules for executing a pin, and neither matches a pin holding an
  application. `SPEC.txt` has no rule that evaluates a pin's interior before
  `X` dispatches on it.
- **Status:** `ruled`. The operator accepted it on 2026-10-03, with rule 4 below added.
- **Finding.** On v42 to v44 the three engines agree, and they agree with the
  rules: no engine forces a stuck application's argument, and no engine
  forces a pin's interior past WHNF, whether the pin was built by `S0` or
  loaded as a literal. D-003, D-007 and D-031(b) each recorded an engine
  forcing where plan-vm does not. That was the read-back. reaver's and
  `Plan.hs`'s `eval_dump` print the answer, and printing demands every redex
  the value holds; plan-vm's frozen record holds `E`'s answer with the redex
  left in place. So the rows compared a printer's depth with an evaluator's.
  D-003's 2026-08-26 `Seq` table had already shown this for one case. D-031(b)'s
  mechanism ("a reaver pin is always in full normal form", because `mkPin`
  hashes the printed value) is contradicted by v43 and v44, whose pins hold a
  refusing redex and are built and eliminated without refusing.
- **Ruling: the three rows become comparison rules, and the harness follows
  them.**
  1. **Every comparison meets at deep normal form.** An oracle's answer is a
     read-back, so it is deep. `differ` forces plan-vm's live value with
     `deep_nf`, and, new here, forces the frozen record's value the same way
     (`record_value`) before holding an oracle against it. A record's `E`
     answer and its deep form are the same value at two depths, and only
     the deep one is comparable with a printer. A record whose deep form
     refuses (v25's divergent argument) agrees in kind with an oracle that
     refuses.
  2. **What `E` leaves unforced is checked by a nat answer, never by a
     printed value.** v42 to v44 are that check. They are the evidence for
     the depth `E` stops at, and all three engines are held to them.
  3. **The frozen record keeps `E`'s answer.** Clause Z1 compares plan-vm
     with itself, at the depth plan-vm evaluates to, and needs no change.
  4. **The frozen records are the authority on where `E` stops.** In x0k that
     depth is observable: a pin's identity is a hash over its constructed form
     (D-022), so an unforced redex and its value are different pins. No oracle
     can testify to it except through a nat answer (rule 2). An agreement in
     which both sides refuse or diverge (v25) is agreement in kind only, and
     weak evidence that the two diverge the same way.
- **Consequence:** `differ.rs` forces the record before `frozen_verdict` and
  the three-way table compare with it. Against the frozen records reaver now
  disagrees on one value vector, v39 (D-020's `Fixed`), where it disagreed on
  four; v24, v25 and v27 agree. v24 and v25 are also where the spec
  interpreter now agrees with the record. Nothing in the evaluator changes,
  and no existing frozen record changes. D-003's, D-007's and D-031(b)'s
  rulings about the evaluator stand as written; what this row withdraws is
  their premise that another engine *evaluates* differently.
- **Open, and not read-back: v45. RULED by D-034 (2026-10-03):** such a pin
  is refused at decode, so v45 is a decode refusal and the differ reports it
  as ruled, not as a failure. The paragraph below is the state before that
  ruling. Executing a pin whose interior is a redex
  is a real disagreement. plan-vm refuses, as `SPEC.txt`'s `X` has no rule
  for it. reaver and `Plan.hs` answer 182: both hold a pin's interior as a
  thunk and force it when the pin is executed. The value is not reachable by
  evaluation, because `S0(0 i)` evaluates `i` first, so only the codec and the
  fuzz generator build it; this is the `_bexec` case D-031(b) recorded from
  fuzz seed 3. The proposal is `ambiguous`: `SPEC.txt` does not say what a
  codec-built pin holding a redex executes to, and two engines answering one
  way is evidence, not a rule. The alternative is to evaluate the interior to
  WHNF before `X` dispatches, which would make plan-vm answer 182 too. The
  frozen record holds plan-vm's refusal, and `differ` reports v45 as a
  failure until the operator rules.
- **Upstream:** n/a.

## Fixed point leaves the evaluator (2026-09-27)

### D-033 — decimal fixed point is Gallowglass laws with jets; opcode 66 has no `Fixed*` names: RULED, 2026-09-27

- **Supersedes:** D-020 (the op-66 extension) and D-026 (v39 frozen at
  `(0 0 15 1)`).
- **Vectors:** `v39_fixed_point_extension` (the op-66 call, now refused);
  `v46_fixed_point_law_crosses_zero`, `v47_fixed_point_law_refuses_zero_divisor`
  and `v48_fixed_point_law_order` (the laws, as the self-hosted compiler
  emitted them on 2026-09-27, frozen as data).
- **Sides (runs, 2026-09-27, `differ --spec-oracle`; reaver `f72fe24d`,
  spec-Plan.hs `429816f4`):**

  | vector | plan-vm | reaver | spec-Plan.hs |
  |---|---|---|---|
  | v39 `(<66> ("Fixed" 0 15 1))` | refuses (`bplan: unknown op "Fixed"`) | refuses (`no primop "B" "Fixed"`) | not run: BPLAN |
  | v46 `sub (mul 0.8 0.75) 0.65`, scale 9 | `(0 1 50000000 9)` | `(0 1 50000000 9)` | not run: BPLAN |
  | v47 `div 1.0 0.0`, scale 1 | refuses | refuses (`tried to run a pinned app`) | not run: BPLAN |
  | v48 `cmp (min -0.03 0.03) -0.02` | 0 | 0 | not run: BPLAN |

  Before this row v39 was the one expected disagreement of every reaver run.
  Now it agrees, and the law form of the same arithmetic runs on reaver too.
  `Plan.hs` still cannot run it, because the laws use `Reaver.BPLAN`
  arithmetic and `Plan.hs` has only the core. Written over Peano nats they
  would run there, at a cost no `i128` magnitude could pay.
- **Governing rule:** `NONE — the spec does not decide.` `SPEC.txt` has nats
  and no other number. Neither ruling claims otherwise: D-020 said fixed
  point was x0k's extension of BPLAN, and this row says it is x0k's library.
- **Status:** `ruled`. The operator accepted the conversion on 2026-09-27.
- **Ruling:** fixed point is a Gallowglass prelude module, `Core.Fixed`
  (`substrate/crates/platform/gls/core/fixed.gls`, from
  `corpora/x0k/implementation/gallowglass/fixed-point.md`). Its laws define
  construction, add, subtract, multiply, divide, compare, min and max over
  nats, with the representation (`(0 sign magnitude scale)`), the `i128`
  bound, the scale rule and the refusals D-020's primitives had. A refusal is
  the application of a pinned application, which no engine runs. The
  evaluator accelerates the eight laws with jets keyed by their pin ids
  (`jets.md`, "Fixed point"), and canary mode holds each jet to its law
  (`fixed_point_gate`). Opcode 66 no longer knows `Fixed`, `FixedAdd`,
  `FixedSub`, `FixedMul`, `FixedDiv`, `FixedCmp`, `FixedMin` or `FixedMax`
  (contract clause FP0). The reason is D-020's own consequence read the other
  way. A primitive only this engine has is a definition nothing else can
  check. A law is checked by every engine that runs BPLAN, and the jet is
  held to it.
- **Consequence:**
  - `machine.md` drops the eight names and `fixed_combine`. `FixedPoint`
    stays in `value.rs` as the decoder the jets use.
  - `contract.md`'s F1–F4 become FP1–FP4 in `jets.md`'s gate, stated over
    the laws.
  - v39's frozen record holds the refusal. v46 to v48 are new records.
  - `lib/fixed-point.gls` no longer holds the op-66 spellings. The laws are
    in `core/fixed.gls`, and the Q32 layer is unchanged.
  - The compiler's intrinsic table (`cg_core_plan_bplan_prims`) never had a
    `Fixed` row. The old spellings went straight through
    `(Core.PLAN.pin 66)`, so the compiler has nothing to remove.
  - Nothing compiled uses the laws yet. The prioritization cell's fold is
    ordinal and has never called a `Fixed*` operation.
- **Upstream:** n/a.

## Decoding refuses a pinned redex (2026-10-03)

### D-034 — a pin whose interior is a redex is refused at decode, with a typed error: RULED, 2026-10-03

- **Vectors:** `x0k-plan/vectors/v27_pin_interior.json` (`<(<0> 7)>`)
  and `v45_pinned_redex_executed.json` (`<({2 0 1} {1 0 0xb6} 0)>` applied to
  5), now decode refusals. `v41` to `v44` stay admitted, as the controls.
- **Definition.** A **redex**, as the 2026-10-03 scan defined it: a spine
  whose head `h` carries `n` arguments with `1 ≤ A(h) ≤ n`. A pin is
  refused when its interior's own spine is one. An interior that is an
  application already in WHNF is admitted: a partial application
  (`A(h) > n`), or a stuck head (a nat, `A = 0`). So is a redex nested in
  the interior's arguments, as in v44's `<(0 BAD)>`.
- **Sides (runs, 2026-10-03, `differ --spec-oracle` on v27 and v41 to v45;
  plan-vm before at `592062d0`, after at this change; reaver `f72fe24d`,
  spec-Plan.hs `429816f4`):**

  | vector | plan-vm before | plan-vm after | reaver | spec-Plan.hs |
  |---|---|---|---|---|
  | v27 `<(<0> 7)>` | `E` returns the pin; forcing its interior refuses (`S0: unknown inner opcode 7`) | refuses at decode (`RedexPin: a pinned nat`, arity 1, 1 argument) | refuses (`no primop 0 7`) | not run: `<0>` outside an `S0` call |
  | v45 `(<({2 0 1} {1 0 0xb6} 0)> 5)` | refuses at execution (`_bexec: bad pin content`) | refuses at decode (`RedexPin: a law`, arity 2, 2 arguments) | 182 | 182 |
  | v41 `(<(0 1)> 2)` | refuses (`_bexec`) | refuses (`_bexec`) | refuses | refuses |
  | v42 / v43 / v44 | 179 / 177 / 177 | 179 / 177 / 177 | 179 / 177 / 177 | 179 / 177 / 177 |

- **Governing rule:** `SPEC.txt`'s `X` executes a pin only as
  `X[<{a m b}>, e]` or `X[<o:@> x, e]`, and has no rule for a pin holding an
  application. `S0(0 i) = Ei; <i>` evaluates `i` before it wraps it, so no
  evaluation builds a pin whose interior is a redex. `SPEC.txt` has no codec
  and does not say what bytes describing one load as. The ruling is x0k's,
  not agreement with an engine.
- **Status:** `ruled`. The operator accepted it on 2026-10-03.
- **Ruling:** every decoder that builds a pin from bytes refuses a pin whose
  interior is a redex, with a typed error that names the shape:
  `EvalError::RedexPin { head, arity, args }`, kind `RedexPin: <head>`. The
  reasons:
  1. `SPEC.txt`'s `X` has no rule for executing such a pin, and
     `S0(0 i) = Ei; <i>` means evaluation can never build one. A value no
     program can produce, and no rule can run, has no meaning to preserve.
  2. D-022: every accepted pin's BLAKE3 identity is taken over a
     constructible form. Reducing the interior on load to make the bytes
     admissible would re-key the pin, because its decoded id would differ
     from the one its bytes were saved under. So the decoder refuses and does
     not repair.
  3. D-027: a failed load is a typed error, never a value.
  4. It closes a hole at `vm_server`'s `restore`, which accepts
     client-supplied inline seed hex (`vm_server.rs:909`). Until now, a
     malformed pin could be stored and hashed into snapshots and failed only
     when something executed it.
- **reaver and spec `Plan.hs` answer 182 on v45.** Each holds a pin's
  interior as a thunk and forces it when the pin is executed. That goes
  beyond `SPEC.txt`, which has no rule that evaluates a pin's interior before
  `X` dispatches on it. Two engines answering one way is evidence of how they
  are built, not a rule of PLAN. D-032 proposed `ambiguous` and named
  evaluating the interior to WHNF before `X` as the alternative. This ruling
  takes neither: the pin does not decode.
- **Evidence (read-only investigation, 2026-10-03, main @ `7d3e9172`):**
  - The refusal was at execution: `eval.rs:760`, `Work::Exec`'s `Val::Pin`
    arm, `_bexec: bad pin content`.
  - The decoders admitted such pins: `seed.rs:851-853` (the seed's pin
    constructor), `codec.rs:215,232` (`load_full`, tree and DAG) and `:510`
    (`load_table`). `force` does not descend into pins (`eval.rs:588`), so
    nothing between decode and execution noticed.
  - A scan of more than 50M stored pins found no redex pin: the committed
    seeds, `Compiler.plan`, the cog caches, 18,314 vm snapshots, and the
    seeds under `~/.0k`. The only hits were hand-written vectors: v27 and
    v45.
  - A scratch guard in those three decoders turned exactly three tests red,
    all from v27 and v45: `assembler::gate::g4_corpus_round_trips_through_text`,
    `roundtrip_char_corpus` and `z1_z2_the_frozen_corpus_holds`.
  - Pure fuzz rejected 3 to 42 roots per 2,000. The generator wraps
    arbitrary values in pin literals, and a BPLAN call such as `<(<66> …)>`
    is a pinned nat of arity 1 with its one argument.
- **Confirmation with the guard in place (this change, 2026-10-03, arca):**
  every committed `.seed` (25) decodes, in preserving mode. In the cog
  caches (`~/.cache/x0k/cog-cache`, `cog`), all 24 seeds and all 9,674 JSON
  dumps decode. The 5,285 Plan Assembler text entries that load on their own
  hold 5,052,741 pins, none with a redex interior. The other 1,569 refer to
  names in other modules and do not load alone, which is unrelated to this
  ruling. `Compiler.plan` holds 25,863 pins and none is refused. All 18,177
  snapshots in `~/.cache/x0k/vm-snapshots` decode (9 more were evicted
  during the scan). 1,548 of the 1,556 seeds under `~/.0k` decode. The
  other 8 are vendored upstream `sire.seed` copies that fail earlier with
  `non-canonical nested fragment argument`, as they did before.
- **Consequence:**
  - `machine.md`: `EvalError::RedexPin`; `check_pin_interior` and
    `decoded_pin` beside `arity`. `codec.md`: `load_full`'s `p` and `p!`
    arms, `load_table`'s `p` row and the seed loader's pin constructor (both
    modes) build with `decoded_pin`. The data codec carries no pins and is
    unchanged; `x0k_plan::data` is untouched. `vm_server` `restore` now
    decodes inline bytes before it keeps them, so a refused seed never
    enters the snapshot store.
  - Contract clause S7 (`contract.md`, "A pin whose interior is a redex does
    not decode"): `s7_a_pinned_redex_is_refused_at_decode` holds every
    transport, including the seed bytes `save_seed` wrote for v27 and v45
    before this ruling, and admits v41 to v44 plus three hand-built WHNF
    interiors. `s7_restore_refuses_a_pinned_redex_and_keeps_nothing` holds
    the `vm_server` path. Clause Z1 records a vector that does not decode as
    `{"load": {"error": kind}}`. v27 and v45 were re-baselined to that shape,
    and no other record moved. `roundtrip-characterization.snapshot` lists
    them as `refused-decode`. The assembler gate (g4) names them as refused
    at decode, apart from its inexpressible set.
  - `differ`: the corpus run reports v27 and v45 as **ruled** decode
    refusals, counted as neither passed nor failed, and prints reaver's
    answer. A vector stops being ruled, and fails, if the record and the live
    decoder ever disagree about it.
  - **The fuzzer: a named bucket, not a narrowed generator.** Both fuzz lanes
    keep generating pin literals over arbitrary interiors. A subterm (pure
    lane) or case (oracle lane) holding a pinned redex is expected to be
    refused at decode with `RedexPin`. It is counted in its own bucket
    (`pinned-redex subterms refused at decode`; `pinned redexes refused at
    decode, not compared`) and leaves the comparison. The expectation comes
    from `json_holds_redex_pin`, which restates the redex test over the JSON
    rather than calling the decoder. A guard that refuses too much or too
    little is therefore a violation. This keeps coverage honest in three
    ways. First, the generator's distribution, and so every recorded seed
    (D-031 cites seeds 2 and 3), still reproduces. Second, the refusals are
    a checked property, where a narrowed generator would never test the
    guard. Third, the comparison totals no longer silently include or
    exclude these cases, because the bucket is printed beside them, and
    shrinking cannot drift into the ruled case.
  - **Fuzz runs (2026-10-03, arca, reaver `f72fe24d`, spec-Plan.hs
    `429816f4`).** On `--fuzz 2 --fuzz-count 500`, before this change, the
    run stopped at 10 divergences. One was a pinned redex: case 41,
    `_bexec: bad pin content App(Pin(0), …)`, which reaver answered with
    `(109 2)`. Four were D-029 zero divisors (cases 118, 360, 373 and 398),
    and five came after reaver crashed at case 409 and broke the pipe. After
    this change, the same seed buckets 34 cases as pinned redexes refused at
    decode (reaver answered 21 of them), with no guard mismatch. Its 10
    divergences are the same four zero divisors and six broken-pipe cases,
    and none is a pinned redex. Seed 3
    exceeds the 900 s bound before and after, so it reports nothing either
    way.
  - **The pure-lane round-trip red is unchanged.** `load_data(dump_data(v))
    changed value` predates this ruling and is left alone. On seeds 1, 2 and 3
    (2,000 cases) it stops the run at the same case before and after: case 2
    subterm 3, case 0 subterm 3, and case 1. Only seed 3's subterm moves,
    from 0 to 6, because subterms 0 to 5 hold a pinned redex and are now
    refused at decode before the codec check reaches them. With that red
    suppressed in a scratch build (not committed), seeds 1 and 2 stop at
    case 4 on a second red that it had masked: `save loaded seed: a hole is
    not data`, on a subterm with no pinned redex. This change does not
    affect that red either.
  - The cog key moves (codec and seed sources changed), so the seat
    rewarms.
- **Upstream:** not filed. `SPEC.txt` has no codec, and what bytes describing
  an unconstructible pin load as is a codec question.

## A `<1>` spine and a law share their seed bytes (2026-10-03)

### D-035 — a `<1>`-headed spine of three arguments has no seed, and saving one is refused: RULED, 2026-10-03

- **Status:** `ruled`. The operator accepted **option 2, refuse at save**,
  on 2026-10-03, over the draft's proposal of option 1. The ruling and the
  operator's reasoning replace the proposal paragraph below.
- **Found by:** `differ --fuzz-pure 7`, case 1936, subterm 25, at 4,000
  cases (intent a28da59c). The pure lane's own-seed law
  (`assert_seed_totality`) reports `own seed loaded, but its value is
  refused: S: unknown outer opcode 1`. It is older than the let-knot fix
  `e0df9c67`. The subterm is
  `(<1> 2 47369 (<0> (2 8 ({3 10 3} 84482 0 6) 4410596879072673599 ({3 2 5} 2 9 <165>) 5 (<66> (7760196 0 38917)))))`.
- **Minimised:** `(<1> 0 1 0)`, and `(<1> 2 3 0)` for a reading that keeps
  the three fields apart. Any spine whose head is `<1>` and which has exactly
  three arguments has the shape. With two arguments, `(<1> 2 3)`, the seed
  load refuses as `force` does. With four, `(<1> 2 3 0 0)`, the seed loads
  as `({3 2 0} 0)`. The corpus already holds one: `v33_legacy_outer_opcode_refused`,
  `(<1> 5 2 1)`. Its frozen record pairs `error: UnknownOuterOpcode: 1`
  with a `resave` equal to its `seed`, so its seed loads.
- **Sides (runs, 2026-10-03, arca, lane `claude-planvm-small` at `4d1bd851`;
  reaver `f72fe24d`, spec-Plan.hs `429816f4`; differ `--vectors <scratch>
  --spec-oracle`, and a scratch test calling `save_seed`, `load_seed` and
  `compute_pin_id`, both under a 16G cgroup cap):**

  | value | plan-vm `force` | reaver | spec-Plan.hs | plan-vm `load_seed(save_seed(v))` |
  |---|---|---|---|---|
  | case 1936 subterm 25 | refuses, `S: unknown outer opcode 1` | refuses, `no primop 1 2 of size = 0` | not run | `Law { arity: 47369, name: 2, body: … }` |
  | `(<1> 2 3 0)` | refuses, same | refuses, same | not run | `{3 2 0}`, a law |
  | `(<1> 0 1 0)` | refuses, same | refuses, `no primop 1 0 …` | not run | `{1 0 0}`, a law |
  | `(<1> 2 3 0 0)` | refuses, same | refuses, same | not run | `({3 2 0} 0)` |
  | `(<1> 2 3)` | refuses, same | refuses, same | not run | refuses, same as `force` |
  | `(<0> (1 2 3 0))`, the SPEC form | `{3 3 0}` | `{3 3 0}` | `{3 3 0}` | `{3 3 0}`; preserving load equal |

  The spec column is not run because the harness cannot express `<1>`
  outside an `S0` call to `Plan.hs`, where the pin's nat names the
  primitive (D-001). No answer is inferred for it.

  **The collision, run:** `save_seed((<1> 2 3 0))` and `save_seed({3 2 0})`
  are the same 56 bytes,
  `0100…0400…0400…01020300626ce9f30900000000000000`, and `compute_pin_id`
  gives both the same id, `a50a5f148c57200c…`. The preserving load of those
  bytes is not the spine, because the law constructor row is recognized
  structurally in both modes (`codec.md`, the scope walk's comment).
- **Attribution.** This is not an evaluator bug. The two engines that run
  it both refuse the value, plan-vm under D-001 (`<1>` is not an opcode).
  It is the seed format: a law crosses as `(((MkPin 1) name) arity) body`,
  and `MkPin 1` is the pin `<1>`. So the format's encoding of a law is,
  byte for byte, the encoding of the spine `(<1> name arity body)`. The
  loader resolves the ambiguity toward the law, structurally, in both
  modes. The code comment cites "adjudication D-005" for that, and no
  D-005 row exists (`substrate/cells/servitor/evidence/loadseed1-survey.md`).
  D-027 already names v33 as this exception in passing. But S6 states the
  rule without it, and the pure lane enforces S6 as written. So the
  disagreement is between two rules of ours, not between engines.
- **Governing rule:** `NONE — the spec does not decide.` `SPEC.txt` has no
  seed format, and under it `(<1> n a b)` has no rule and is refused. The
  seed format is upstream's, written in the reading where `<1>` builds a
  law.
- **Options:**
  1. **Rule the exemption (no codec change).** A seed's law constructor row
     denotes a law, wherever it sits. A value that is a `<1>` spine of three
     arguments has no seed of its own. Its bytes are its law's, and it loads
     as that law. S6 gains the exception by name, this row stands in for the
     missing D-005, and the pure lane's own-seed law accepts exactly this
     shape, as a named bucket like D-034's. No record moves, and the cog key
     does not move. The cost is that `save_seed` and `compute_pin_id` are not
     injective on values evaluation can hold unforced, for example
     `(0 (<1> 2 3 0))` and `(0 {3 2 0})`.
  2. **Refuse at save.** `save_seed` and `compute_pin_id` refuse a value
     holding a `<1>` spine of three or more arguments, with a typed error,
     so no two values share bytes. v33's frozen `seed`, `resave` and
     `pin_id` become that refusal. The codec changes, so the cog key moves,
     and every stored seed and snapshot must be scanned first, as D-034's
     were.
  3. **Encode the law constructor distinctly.** This breaks byte
     compatibility with upstream seeds and every pin id taken over them.
     Listed for completeness, not proposed.
- **Ruling: option 2, refuse at save.** `save_seed` and `compute_pin_id`,
  and so every path that writes a value as seed bytes, refuse a value
  holding an application spine whose head is the pin `<1>` (`Pin` of
  `Nat 1`) applied to three or more arguments. The refusal is a typed error
  that names D-035 and the shape. A law value is not affected. The
  operator's reasoning:
  1. **Under D-001 (the `SPEC.txt` reading), `<1>` is not an opcode.**
     `(<1> n a b)` refuses when forced, and laws are built by
     `<0>(1 a m b)`. So the spine `(<1> n a b)` and the law `{a n b}` are
     different values.
  2. **The seed format conflates them.** The format is inherited from
     upstream's reading, and it writes a law as that spine. A program can
     construct the spine (`<1>` is `(<0> 1)`) and hold it unforced, for
     example `(0 (<1> 2 3 0))`, including inside a pin or a suspended
     continuation.
  3. **Option 1 would break the core property** that `load(save(v))`
     behaves as `v`, and it would let two values share a pin id. The
     divergence shows up exactly when the argument is forced after a save
     and a load, that is, in replay. Option 1 would accept the upstream
     reading in the codec while rejecting it in the evaluator.
  4. **Option 2 is the minimal consistent rule.** The format represents
     faithfully what it can, and it refuses the one shape it cannot, with a
     typed error at the boundary. That matches D-034 and D-027. Laws are
     unaffected: a law value still saves to exactly the upstream bytes, and
     no existing pin id moves.
  5. **No scan is needed.** Any such value saved in the past already became
     law bytes, indistinguishable from a real law's. By construction nothing
     is recoverable or migratable, and the rule only stops new ones. This
     drops the scan that option 2 listed above.
  6. **Known cost.** A program holding such a value cannot be snapshotted.
     It gets a typed refusal, which is correct, because under our semantics
     the value is a latent error.
- **Fewer than three arguments are not refused.** `(<1> a)` and
  `(<1> a b)` have bytes of their own, which no law shares. Run on
  2026-10-03 (lane `claude-planvm-d035`, a scratch test): `(<1> 2)` and
  `(<1> 2 3)` load back in preserving mode as the value itself, equal to it
  and a byte fixpoint, and the normalizing load refuses with
  `S: unknown outer opcode 1`, exactly as `force` does. That is D-027's rule
  for any refusing value. Held unforced, `(0 (<1> 2 3))` loads as itself in
  both modes. So S6 holds for them with no exception, and refusing them
  would refuse values the format represents faithfully.
- **Consequence:**
  - `machine.md`: `EvalError::PinOneSpine`. `codec.md`: the seed's
    interning walk refuses the shape at the application node of the spine
    that has exactly three arguments, a node every longer spine contains.
    The loader's phantom "adjudication D-005" citation becomes D-035.
  - Contract clause S6 gains the exception by name: the save refusal. A
    clause test covers v33 `(<1> 5 2 1)` and `(<1> 2 3 0)`, a pin and a
    suspension holding such a spine, and the law beside each, which still
    saves to the bytes it saved to before. v33's frozen `seed`, `resave` and
    `pin_id` become the refusal, and no other record moves.
  - The pure fuzz lane's own-seed law (`assert_seed_totality`) counts the
    shape in a named bucket that expects the save refusal exactly where an
    independent predicate finds the shape, as D-034's bucket does. Fuzz
    seed 7 then passes.
  - The cog key moves (the seed source changed), so the seat rewarms.
- **Confirmation with the refusal in place (2026-10-03, arca, lane
  `claude-planvm-d035`, each run under a 16G cgroup cap):**
  - The only frozen observations that moved are v33's `seed`, `pin_id` and
    `resave`, now `{"error":"PinOneSpine"}`; its `error` stays
    `UnknownOuterOpcode: 1`. The round-trip characterization moved one row,
    v33, from `stable:48/48/…` to `refused-save`.
  - The law `{2 5 1}` that v33 used to save as still saves to v33's old
    seed bytes and pin id (`b32266bc…`), and those bytes load as the law in
    both modes (`s6_exception_a_pin_one_spine_is_refused_at_save`).
  - All 26 committed `.seed` files load in preserving mode and re-save to
    their own bytes, and none is refused at save in either mode.
    `tools/cell-seed check all`: every seed in step with its source.
    `compile-cogs.sh --verify` under `tools/heavy warm`: 17 pinned cog
    artifacts verified.
  - `cargo test -p x0k-plan`: green, contract suite 75 of 75.
  - `differ --fuzz-pure 1..20 --fuzz-count 4000`: 0 violations on every
    seed. Seed 7 passes, with 3 subterms in the D-035 bucket. Seeds 1 and 19
    bucket 4 and 1; the other seeds bucket none.
- **Upstream:** not filed. It belongs with D-001: the seed format and
  `SPEC.txt` read `<1>` differently.

## Primitive edges, found by writing their contracts (2026-10-04)

Intent 3ad8eeee asked for a contract row per jet and per BPLAN primitive,
with every error edge stated. Writing the rows turned up two edges where
plan-vm and reaver answer differently and no rule decides. Both were drafted
here for the operator, who ruled both on 2026-10-04 as proposed. The frozen
record of each one's vector holds plan-vm's old answer until the ruling is
implemented, when it re-freezes as each entry's consequence says.

The runs behind both rows were made on 2026-10-04 on arca, in lane
`claude-planvm-jets` on main@origin `206eae23`, with reaver `f72fe24d` and
spec-Plan.hs `429816f4`. Each was a `differ --spec-oracle` run under a 16G
cgroup cap, once over the corpus and once over a scratch directory of the
reproducers named below.

### D-036 — a shift count past a machine word answers where the answer is certain and refuses the rest as a resource: RULED, 2026-10-04

- **Status:** `ruled`. The operator accepted **option 2** on 2026-10-04, as
  proposed, and `prim_combine` in `machine.md` implements it.

- **Vector:** `x0k-plan/vectors/v55_rsh_count_past_word.json`,
  `(<66> (Rsh 5 2^64))`. The other reproducers were run from scratch and are
  not in the corpus.
- **Found by:** `Compiler_byte_at`'s jet. For an index whose bit offset
  `8 i` is past a word, it answered 0, and its gate asserted that it did. Its
  law shifts through `Rsh` and refuses there. The jet now declines, which
  restores jet = law (`jets.md`, "The second jet"). The question left over
  is which of the two answers is right.
- **Sides (runs):**

  | value | plan-vm | reaver | spec-Plan.hs |
  |---|---|---|---|
  | `Rsh 5 2^64` (v55) | refuses, `IntegerOutOfRange: BPLAN shift amount` | `0` | not run |
  | `Rsh 0 2^64` | refuses, the same | `0` | not run |
  | `Lsh 0 2^64` | refuses, the same | `0` | not run |
  | `Lsh 1 2^64` | refuses, the same | heap limit (`+RTS -M2g`) | not run |
  | `Bex 2^64` | refuses, the same | heap limit | not run |
  | `Rsh 5 (2^64 − 1)`, the in-range control | `0` | `0` | not run |

  The spec column is not run because `Plan.hs` has no BPLAN. No answer is
  inferred for it.
- **Why reaver answers.** `Plan.hs`'s `toix` clamps a count above
  `maxBound :: Int` to `maxBound`. So `Rsh x c` shifts by 2^63 − 1, which is
  0 for every natural a heap can hold, and `Lsh 0 c` is 0. `Lsh 1 c` and
  `Bex c` try to build a natural 2^63 bits wide.
- **Governing rule:** `NONE — the spec does not decide`. `Lsh`, `Rsh` and
  `Bex` are BPLAN.
- **Options:**
  1. **Keep the refusal.** Every count past a word is `IntegerOutOfRange`,
     whatever the answer would be. That is easy to state, and any engine
     with word-sized counts meets it. The cost is that two answers are
     refused although they are small and certain: `Rsh x c` and `Lsh 0 c`
     are 0. An engine with a wider count type would have to refuse them on
     purpose. Through `Rsh`, the compiler's `byte_at` and Core.Text's
     `nat_byte_at` refuse every index from 2^61 on.
  2. **Answer what has an answer, and refuse the rest as a resource.**
     `Rsh x c` with `c ≥ 2^64` answers 0, because under the width bound
     (contract P7) no natural is 2^64 bits wide. `Lsh 0 c` answers 0.
     `Lsh x c` with `x > 0`, and `Bex c`, refuse with `ResourceLimit
     { resource: "natural width (bits)" }`, because their answer is wider
     than any bound a host can set: the bound is a `u64` count of bits. P7
     already refuses `Bex 2^40` that way. This agrees with reaver wherever
     reaver answers, and a shift never raises `IntegerOutOfRange` again.
- **Ruling: option 2.** Under option 1, a second implementation that
  answers `Rsh 5 2^64` with 0 is right by arithmetic and wrong by this
  contract, and reaver is already that implementation. A resource refusal is
  something the contract already permits any host ("everything here holds
  modulo resource limits"). A semantic refusal of a certain answer is not.
- **Consequence:** `prim_combine`'s shift arms change as above,
  and contract clause P3 is restated. v55 re-freezes to `["n","0"]`.
  `jet_byte_at` and `jet_text_byte_at` stop declining past a word. The
  differ's "NOT implemented: shift counts beyond u64" line goes. The cog key
  moves, because `eval.rs` and `jets.rs` change. No pinned cog is expected
  to move, since none shifts by 2^64. `compile-cogs.sh --verify` checks that
  when the ruling is implemented.
- **Upstream:** not filed. Reaver's clamp gives option 2's answers for
  `Rsh`, and for `Lsh 0`, by accident rather than by rule.

### D-037 — BPLAN `Force` normalizes its whole argument: RULED, 2026-10-04

- **Status:** `ruled`. The operator accepted **option 2, force deeply**, on
  2026-10-04, as proposed, and the machine's `K::Deep` frame in
  `machine.md` implements it. The table below is the run that found the
  difference, before the ruling.

- **Vector:** `x0k-plan/vectors/v56_force_normalizes_deeply.json`,
  `(<66> (Type (<66> (Force (9 ⊥)))))`, with `⊥ = (<42> 0)`, which refuses
  when it is evaluated. As D-032 does, the vector eliminates the value to a
  nat, so no printer can force it.
- **Found by:** writing `Force`'s row in the contract's primitive table. Its
  eager count is 1, as `Type`'s is. So it evaluates its argument to weak head
  and returns it, and no clause said whether that was intended.
- **Sides (runs):**

  | value | plan-vm | reaver | spec-Plan.hs |
  |---|---|---|---|
  | `Type (Force (9 ⊥))` (v56) | `3` | refuses, `no primop 42 0` | not run |
  | `Type (9 ⊥)`, the control | `3` | `3` | not run |
  | `Type (Seq (9 ⊥) 1)` | `0` | `0` | not run |

  The control shows that both engines leave `⊥` alone when nothing asks for
  it (D-032). The difference is `Force` alone.
- **Why they differ.** `Plan.hs` has `op 66 ["Force", x] = force x`, and
  reaver's `force` normalizes the whole value, every application argument
  and pin interior included. plan-vm's `Force` is the identity on its
  eagerly evaluated argument. The eager loop evaluates to weak head, `E`,
  which does not enter a stuck application's argument (D-003, D-032).
- **Governing rule:** `NONE — the spec does not decide`. `Force` is BPLAN.
  `SPEC.txt`'s `E` is weak head and has no deep form.
- **Options:**
  1. **Keep weak head.** `Force x` is then `Seq x x`: its name promises more
     than it does. A program written against reaver that forces a value to
     surface a latent refusal, or to make a value safe to pin or snapshot,
     gets neither here. It gets no error either.
  2. **Force deeply.** Normalize the whole argument, refusing where any part
     refuses, as reaver does. This needs a new evaluation path. The machine
     can already reach a deep normal form when reading a value back (the
     codec's dumps, the differ's `deep_nf`), but not as a step of
     evaluation. A divergence inside an argument nothing reads would now
     hang `Force`, which is what `force` means. D-034 refuses a pinned redex
     at decode, and a deep `Force` before `Pin` is how a program would avoid
     building one.
- **Ruling: option 2.** `Force` exists to do what `E` does not. No
  Gallowglass source in the checkout calls `Core.PLAN.force`, which is the
  only name the compiler lowers to it (`Compiler.gls`, `nn_bplan_Force`). So
  the change moves no compiled cog's answer, only the cog key.
- **Consequence:** a deep-normalizing arm for `Force` in
  `machine.md`, bounded like every walk ("Every walk is sharing-aware").
  The contract table's `Force` row and the clause test
  `p8_force_normalizes_all_of_its_argument` change. v56 re-freezes to the
  refusal.
  The cog key moves.
- **Upstream:** not filed. Reaver's behaviour is the name's, and it is the
  one this proposal adopts.
