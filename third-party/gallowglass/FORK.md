# The Gallowglass fork rule

This tree is a **fork of upstream Gallowglass, tracked as source**. It is not a
`vendor/` checkout and no tool clones it: `gallowglass/` is repo content, built
and edited like any other directory here.

The rule that keeps the fork honest is a shape, not a policy document:

> **The base is an upstream commit, verbatim. Every divergence from it is one
> commit on top, named for the change it makes.**

So the fork's distance from upstream is always readable as a commit list —
`jj log gallowglass/` from the base forward — rather than as a pile of patch
files whose relationship to any upstream revision has to be reconstructed. A
pin bump becomes "re-copy the new base, replay the divergence commits", and a
divergence commit that upstream accepts simply disappears at the next bump.

`UPSTREAM` records the base: url, commit, tag, and the subset of the upstream
tree that was copied. The subset is deliberate — the editor, tutorials, demos,
benchmarks, images, plans and the rest of the `dev/` scratch tree are left
upstream. What is here is the self-hosted compiler and its seed, the Python
bootstrap compiler with the evaluator harness it runs under (`bootstrap/`,
`dev/harness/`), the prelude, the spec, the kernel shim, the build tools and
the test corpus. The Python lane is in the subset for the reason the rest is:
it is a compiler this repository runs (`tools/gls`, servitor's Python host),
and the tracked fork is the compiler of record for both lanes — a gitignored
clone beside it never is.

**Upstreaming is the exit.** Each divergence commit is meant to become an
upstream PR, and **the commit message is the write-up** — the repro, the
mechanism and the argument travel with the change instead of in a parallel
patch directory. `servitor/patches/` still keeps the two oldest write-ups
(`effect-handler-cps-PR.md`, `cps-tail-pure-wrap-PR.md`) because they predate
the rule and are the text of upstream PR #112; both halves of each change —
the self-hosted compiler's and the Python bootstrap's — are commits here. The
repo-root `upstreaming` skill is the path for sending any of them. Until they
land, this directory is load-bearing substrate: the servitor effect-handler
kernel does not run on a clean upstream checkout.

## The divergence commits

Read them with `jj log -r 'base..@' gallowglass/`; the summaries below say what
each one is for, so the list is legible without replaying the diffs.

| # | commit | Python bootstrap |
|---|---|---|
| 1 | `fix(gallowglass): capture the self-reference in cg_compile_do` | its own commit: `capture the self-reference in the bootstrap's _compile_do` |
| 2 | `fix(gallowglass): implicit pure for value leaves in CPS-tail position` | its own commit: `implicit pure for value leaves in the bootstrap's CPS tail` |
| 3 | `fix(gallowglass): arity-0 fix laws and the dangling pure symbol` | already correct; untouched |
| 4 | `fix(gallowglass): emit law names as bare nats so they survive a round-trip` | has the same defect; not mirrored |
| 5 | `feat(gallowglass): let build-self-host.sh use a plan-assembler on PATH` | n/a |
| 6 | `fix(gallowglass): lex the ASCII bind arrow` | already correct; untouched |
| 7 | `fix(gallowglass): a do-bind may bind the wildcard` | already correct; untouched |
| 8 | `feat(gallowglass): cross-resolve a module set` | already correct (`build_modules`); untouched |
| 9 | `fix(gallowglass): a partially-qualified name resolves` | already correct (`scope.py`); untouched |
| 10 | `fix(gallowglass): the compiler fails closed` | already correct (`LexError`/`ScopeError`); untouched |
| 11 | `fix(gallowglass): read an unknown Unicode operator as an identifier` | already correct (`UNICODE_OPS`); untouched |
| 12 | `feat(gallowglass): the text primitives are values, not host jets` | already correct (`_make_core_text_primitives`); untouched |
| 13 | `fix(gallowglass): a class default body is part of the class` | already correct (`parser.py::_parse_class_member`); untouched |
| 14 | `perf(gallowglass): the codegen name scans stop being quadratic` | never had either cost (its globals are a dict); untouched |
| 15 | `fix(gallowglass): every Reaver.BPLAN intrinsic lowers` | already correct (`_register_ext` against `bplan_deps.PRELUDE_INTRINSICS`); untouched |
| 16 | `fix(gallowglass): a text escape means what the Python lexer says it means` | already correct (`lexer.py::_unescape`); untouched |
| 17 | `fix(gallowglass): a used module's constructor matches by its own tag` | already correct (`build_modules` shares every module's constructors); untouched |
| 18 | `fix(gallowglass): a top-level binder's name is inlined, not a dangling symbol` | already correct (`_maybe_symbol` knows only top-level bindings); untouched |
| 19 | `fix(gallowglass): preserve lexical captures in nested fix` | same closure conversion and regression; repaired together |
| 20 | `fix(gallowglass): a match binds a constructor wider than two fields` | still refuses (`arity > 2 not yet supported`); the bootstrap only locates errors now |
| 21 | `fix(gallowglass): a catch-all answers a one-field value beside wider arms` | same defect (z and m slots answered 0); repaired together (`_handler_wild`) |
| 22 | `fix(gallowglass): a mutual member called from a field arm reads its group's row` | same defect (`_collect_all_names` never saw `__shared__`); repaired together (`_add_shared_if_mutual`) |
| 23 | `fix(gallowglass): a value wider than every field arm takes the catch-all` | same defect (App slot was the identity); repaired together (`_wider_value_app`) |
| 24 | `fix(gallowglass): a named catch-all binds the scrutinee` | refused it too (`unbound variable`); repaired together (`_unname_catch_all`) |
| 25 | `fix(gallowglass): a constrained instance is refused by name` | not mirrored: the bootstrap only locates errors now |
| 26 | `perf(gallowglass): the lexer packs bytes with add` | never had the cost (Python ints); untouched |
| 27 | `perf(gallowglass): the constructor table prepends` | never had the cost (its tables are dicts); untouched |
| 28 | `perf(gallowglass): the globals and the dependency graph are indexed` | never had the cost (its environments are dicts); untouched |
| 29 | `fix(gallowglass): () is an atom` | parses `()` as `ExprUnit`, compiled to 0; untouched |
| 30 | `perf(gallowglass): a saturated primitive call is its gateway application` | still calls the wrapper; not mirrored (the bootstrap only locates errors now) |
| 31 | `fix(gallowglass): refuse nested constructors in field-pattern positions` | parses nested patterns distinctly; untouched (the bootstrap only locates errors now) |
| 32 | `fix(gallowglass): a nat dispatch with a gap answers by tag` | same defect (`_build_nat_dispatch.dispatch` took arm[idx] for every zero predecessor); repaired together (`dispatch(…, base)`) |
| 33 | `fix(gallowglass): run and pure are names where the bootstrap reads names` | already reads both as identifiers; untouched |
| 34 | `fix(gallowglass): a qualified type in a constructor field is one field` | already correct (`_parse_atom_type` reads a qualified name as one atom); untouched |
| 35 | `feat(gallowglass): a refusal says where` | always located its errors (`Loc`); untouched, and no longer run by any tool |
| 36 | `fix(gallowglass): a module's brackets balance` | already refused them (it parses types); untouched, and no longer run by any tool |
| 37 | `fix(gallowglass): a pure entry's computation read as a value is refused` | same silence (its typechecker reads `let y = helper n` at `helper`'s annotated result and checks no effect row); not mirrored (the bootstrap only locates errors now) |
| 38 | `perf(gallowglass): free-variable capture tests the locals first` | never had the cost (its `bound` is a set); untouched |
| 39 | `perf(gallowglass): a do body's hint counts its depth` | grows the hint by `_body` (`_compile_do`); not mirrored (the bootstrap only locates errors now) |
| 40 | `fix(gallowglass): a law name spells its number as it reads` | already correct (`f'{name_hint}_{tag}'` and `f'{name_hint}_succ_{idx}'` in `_build_nat_dispatch`); untouched |
| 41 | `perf(gallowglass): a do chain's free names are found once` | walks the rest of the body at every level too (`_compile_do` calls `_collect_free` on the body); not mirrored (the bootstrap only locates errors now) |
| 42 | `fix(gallowglass): a pattern's constructor that no declaration names is refused` | not checked: the bootstrap is no longer run by any tool; untouched |
| 43 | `fix(gallowglass): a record update or a constructor match on a function is refused` | not checked: the bootstrap is no longer run by any tool; untouched |
| 44 | `fix(gallowglass): a handler resumes and forwards with its own dispatch whatever the tag` | same codegen (the self-host is byte-identical with `_compile_dispatch_fn` + `_build_tag_chain`), so the same defect, inferred; not mirrored (the bootstrap only locates errors now) |
| 45 | `fix(gallowglass): run refuses an operation no handler answers, naming its tag` | answers 0, as silently (`_NULL_DISPATCH`'s body is `(0 0)`, read, not run); not mirrored (the bootstrap only locates errors now) |
| 46 | `feat(gallowglass): an eff block may name its namer` | mirrored: `_parse_eff_decl` reads `namer ÷ Name` (its lexer spells a lone `/` as `÷`) into `DeclEff.namer` |
| 47 | `perf(gallowglass): codegen's SCC pass indexes its tables` | never had the cost (`_tarjan_scc` keeps `index` and `lowlink` in dicts and `on_stack` in a set, and `compile_program` its SCC map in a dict and the emitted SCCs in a set; read, not run); untouched |
| 48 | `perf(gallowglass): the resolver's table and the globals list prepend what they do not hold` | never had the cost (`scope.py` keeps its bindings in dicts, and `codegen.py`'s `Env.globals` is a dict; read, not run); untouched |
| 49 | `fix(gallowglass): a binder spelled like a later let is no dependency on it` | same walk (`_build_dep_graph` collects with `_collect_all_names`, which knows no binder; read, not run); not mirrored (the bootstrap only locates errors now) |
| 50 | `fix(gallowglass): a lifted lambda captures the self of the let that holds it` | same shape (`_compile_lam_lifted` builds its env with no `self_ref_name` and captures only locals; read, not run); not mirrored (the bootstrap only locates errors now) |
| 51 | `fix(gallowglass): a let whose name the module already defines is refused` | refuses it already (`scope.py`'s `_collect_decl` and `_safe_register_con` raise `duplicate definition of 'f'`, a let over a class method excepted; read, not run); not mirrored (the bootstrap only locates errors now) |
| 52 | `feat(gallowglass): binding groups are emitted in dependency order` | emits at the first member's source position too, then any group the walk never reached (`compile_program`; read, not run); not mirrored (the bootstrap only locates errors now) |

**1 and 2 — the effect-handler CPS pair.** A clean upstream checkout
miscompiles servitor cogs: WHNF head-tag garbage and a `Pending` arity error at
effect resume. `substrate/cells/servitor/patches/effect-handler-cps-bug.md` is the bisection
log and `effect-handler-cps-explained.md` the first-principles companion.

**3 — arity-0 `fix` laws and the dangling `pure` symbol.** Two defects that
exist only in the self-hosted compiler, both of which made it emit Plan
Assembler text its own assembler refuses or that no module binds:

- `fix λ self → λ x → …` compiled to an **arity-0 law**. `parse_lambda_params`
  splits the `fix` head at the first arrow, so params written as a nested
  lambda stay in the body and `cg_compile_fix` computed `arity = length Nil =
  0`. Reaver's assembler rejects an empty argument list outright
  (`PlanAssembler.hs:259`), and `self` inside the body resolved to the inner
  lambda rather than the fixpoint, so the recursion was wrong as well.
  `cg_compile_fix` now flattens the body's leading lambdas into the param list,
  arriving at the list Python's `_flatten_params` produces from the whole
  `λ self … → body` chain.
- A reference to the CPS builtin `pure` was emitted as the **bare symbol**
  `pure`. `cg_resolve_global_val` tagged every law-valued global with `PNamed`,
  which `emit_pval` prints as a bind symbol — but `pure` and `run` are builtins
  installed by `cg_register_builtins`, not module bindings, so nothing emits
  `(#bind pure …)` and the reference dangled. They now take `_compile_var`'s
  shape directly: `P(val)` inside a law body, `val` at top level. Python makes
  the same decision on the emit side, where `_maybe_symbol` keys on the
  identity of a top-level bind and `cps_pure_law` is not one.

The self-host gate never caught either: `Compiler.gls` contains no
nested-lambda `fix` and never references `pure`, so the compiler cannot
miscompile itself this way. Servitor's kernel does both, in one law —
`Servitor_Kernel_turn`.

**4 — law names as bare nats.** `emit_plaw` wrote the name as a *quoted*
decimal, `(#law "1852994932" …)`. A Plan Asm reader treats `"…"` as a cord
(`strE = natE . strNat`, reaver `PlanAssembler.hs:73`, which `x0k-plan-vm`
mirrors), so that reads back as the nat of the six-character text
`"1852994932"` and not as `1852994932`, which is `turn`. Law names therefore
did not survive a text round-trip: a value emitted and reloaded had different
law names — and so different pin ids — from the value that produced it.
Emitted bare the name is an all-digit symbol, which the same reader parses as
a nat, so emit and read agree.

Nothing upstream noticed because the compile-self gate compares emitted *text*
and never reloads it. `bootstrap/emit_pla.py::_emit_law` has the identical
quoting, so **the two lanes now disagree on this one byte pattern**: the
upstream PR needs a second hunk there (`return f'(#law {name_dec} {sig}
{body})'`) plus regenerated `tests/compiler/golden/*.pla`, and that half has no
in-tree target because `bootstrap/` is outside the copied subset. In-tree,
`tools/gls compile` read the Python lane's emitter (`bootstrap.emit_pla`),
so the divergence was live for that caller until the verb went on
2026-10-03 (no caller used it; "Seeds are built by the self-hosted
compiler"); it is still an obligation for the upstream PR. That port is now blocked on two compiler gaps rather than on wiring — see
"What still stops the fork replacing the Python lane" below.

**5 — `build-self-host.sh` takes a prebuilt assembler.** The script reached
reaver only by `nix develop`-ing reaver's own flake inside a materialized
`vendor/reaver`: ~12 minutes of GHC substitution plus a cabal build on every
node, and nothing at all on a node without the checkout. It now prefers a
`plan-assembler` already on PATH and falls back to the two source paths
unchanged. x0k's dev shell carries one (`flake.nix`'s `reaverPlanAssembler`,
built from the committed bundle) together with `boot.plan` under
`share/reaver/`, so the Python-free compile path needs no checkout and no
Haskell toolchain. The PATH preference is upstream-shaped; the `share/reaver/`
layout it falls back to is ours.

**6 and 7 — two ways to lose an effectful bind, both silent.** The
self-hosted compiler dropped a `x ← eff … in body` on two different inputs,
and in both cases the `let` it belonged to came out as a **stub law whose
body is its own slot 0**: no CPS worker, no continuation, no reference to the
operation. Nothing said so. The stub reaches a host as a one-argument law
where a value was expected, which is why the symptom is always one of two
messages — `drive Pending: arity 2 != 3` when it lands where the host reads a
`Pending`, and `constructor spine head is not a nat: Law { arity: 1, …, body:
Nat(0) }` when it lands in the data codec.

- **6 — the ASCII bind arrow `<-`.** `spec/06-surface-syntax.md` § 1.2 makes
  the lexer normalise every ASCII digraph to its Unicode form *before* any
  token boundary is decided, and lists `<- → ←`. `lex_one` had an arm for
  `->` and none for `<-` — in fact no arm for the byte `<` at all, so it fell
  to the unknown-byte case and became a `TkErr`. The minimal pair is one
  character wide: the same source with `←` compiles to nine laws including
  the `_do`/`_cont` workers, and with `<-` to five.
- **7 — a wildcard binder.** `_ ← gsetup_one 0 in …` binds nothing, which is
  the point: the effect is performed for what it does, not for what it
  returns. The do-bind production matched `| TkIdent bind_name` only, so `_`
  fell through to `parse_app_expr_pe`, which stops at the `←`. It now tests
  `tok_is toks TkUnderscore` first — the idiom the file already uses for this
  token, because `TkUnderscore` is a nullary constructor and does not
  dispatch as a match arm beside a unary one — and binds `kw_underscore`, the
  same name `tok_eat_ident_or_wild` gives handler arms. The binder's name
  never reaches the output (locals are de Bruijn slots), so this changes
  nothing for a source that was already compiling.

Neither is reachable from the pinned cogs' own compile: `kernel.gls`,
`expression.gls` and `strategies.gls` are Unicode throughout, and the three
pinned `Servitor.Expression` entries do not go through the module's one
wildcard bind. What found both was moving servitor's runtime compile onto the
native path: 34 `servitor-rust-host` lib tests failed, 14 on the ASCII arrow
(inline test cogs are written in ASCII) and 20 on
`Servitor.Expression.drive_one_method_root`, whose body is
`fn _ → ( _ ← gsetup_one 0 in … )` and which no pin covers.

`x0k-plan-vm`'s `selfhost::module_gate` holds both: one test compiles the two
arrow spellings and requires byte-identical output, the other compiles a
wildcard bind and requires it to reference its operation.

Two things this did NOT fix, both real and both larger. First, the
fail-open parser: a `TkErr` anywhere in a source, or a production that cannot
consume its next token, fell into `parse_atom_expr_pe`'s `MkPair (EVar 0)
toks` terminal — a stub law whose body is its own slot 0 — and compilation
continued; that silence is what made both of these cost a suite run to find.
**Divergence 10 closes it.** Second, the lexer's § 1.2 table is mostly
unimplemented, not just `<=`: `/=`, `>=`, `/`, `//`, `exists`, the `LT`/`GT`/
`|>` operators, and the Unicode `≤ ≠ ≥ ∃` all lack arms today. Every
occurrence in the in-tree corpus is inside a comment, so the gap is latent;
a future `<`-family arm must live inside the new `<` chain. That gap is
still open — what divergence 10 changes is that meeting one is now a failed
compile naming the character, not a dropped bind.

**8 — a module set cross-resolves.** `use Probe.Lib` was parsed and then
dropped: `sr_collect_globals` skipped `DUse`, `sr_dispatch` left the
qualified name exactly as it found it, and `cg_var_from_env`'s bare-name
fallback answered `PNat 0` for it. In a law body `PNat 0` is slot 0 — the
enclosing law's own self — so the miscompile was a plausible program, and
the compile exited 0.

What a reference into another module actually needs is small, because the
compiler compiles one module at a time and never holds another's bindings:
it needs to know that the module is *a module of this compilation set*,
which is exactly what the `use` says. `cg_register_uses` binds one key per
`use`d module, `Module.__use__`, in `env.globals` (never emitted); a name
that resolves nowhere else then asks one question of its own dotted prefix,
and if the answer is "that module is used", compiles to the bare bind symbol
the other module's own emit produces. `Probe.Lib.helper` becomes
`Probe_Lib_helper`, which the Plan Assembler links when both texts load
together, and which is byte for byte what the Python lane emits for the same
pair. The minimal pair from the paragraph this replaces now answers 7 on
both lanes.

**What divergence 8 does not reach: a foreign constructor in a pattern.**
Constructing one is fine — `Demo.Fold.Cons x xs` in expression position
compiles to the bind symbol `Demo_Fold_Cons`, which the other module emits —
because a value reference needs nothing but a name. *Matching* on one needs
its tag and its arity at compile time, and those live in a `type` declaration
this compiler never sees: it compiles one module at a time, and a bind symbol
cannot carry them. So `| CancelSweep.PCons p prest → …` does not bind `p` or
`prest`, and (divergence 10) the compile now says so instead of reading slot
0 for both. `cells/calendar/gls/fold.gls` is the case in this tree: twelve
names across thirteen bindings, every one of them an arm binder under a
`use`d constructor. Reaching it means compiling a module *set* — handing
`compile_program` the union of the set's type declarations while emitting
only the target module's binds — which is a second unit, and the one the
`cells/*/gls/fold.gls` callers actually need. Nothing regressed: those
binders compiled to slot 0 before, silently. (Divergence 17 is that second
unit. The diagnosis above was half right: the binder was lost to the parser,
and a foreign constructor's tag was never known either — every one matched
as tag 0.)

`use Probe.Lib { helper }` additionally binds the short spelling.
**The ambiguity rule**: a module-local declaration always wins over an
import — the resolver collects locals first and imports second, so this is
a consequence of the order rather than a check — and a short name two
different `use` declarations both claim belongs to neither: the entry is
removed, the bare spelling resolves nowhere, and (divergence 10) the
compile says so. The qualified spelling always works and is how an author
breaks the tie.

**The ambiguity rule needs BOTH halves, and for one round it had one.** The
resolver drops a twice-claimed short name from its table, which is correct
and was never enough: the import table codegen consults afterwards (below)
is written with `cenv_bind_global`, which removes then prepends, so the
*last* `use` simply won. A three-module set where `Probe.A` and `Probe.B`
both export `helper` compiled `main` to `(Probe_B_helper 6)` and exited 0,
past a resolver that had correctly refused to choose.
`bootstrap/scope.py` says `ambiguous name 'helper' (could be:
Probe.A.helper, Probe.B.helper)`. `cg_register_import_names` now threads the
names already claimed and binds the ambiguity marker for a second claimant,
so both halves agree and the compile names the name.
`selfhost::module_gate::a_name_two_imports_claim_is_a_failed_compile` is the
regression.

An import is registered **twice, deliberately**, and the second time is not
redundancy. The resolver rewrites the short name to its qualified form
wherever `sr_dispatch` reaches it, and codegen answers that through the
module's `__use__` marker. But `sr_dispatch` has a known gap inside lambda
bodies — the comment above its `EVar` arm has said so for as long as the
arm has existed — and what has always covered that gap is
`cg_global_lookup_by_short`, which can only find names *this* module binds.
A foreign one is not there. So `λ t → is_zero t` resolved where
`let x = is_zero 0` did, and the difference was invisible until the
terminal started failing closed. `cg_register_import_names` binds each
imported name under `name.__import__` to the reference the other module
emits, and `cg_foreign_or_unbound` consults it before refusing. The key is
suffixed rather than prefixed so its own short tail is `__import__` and the
short-tail scan never mistakes it for the name it is about. Measured on the
two corpus files that have import lists: `gls/surface/seasons-glance.gls`
and upstream's `prelude/src/Core/Text.gls` both compiled to slot 0 for
these references before, refused in between, and compile now.

**9 — a partially-qualified name resolves.** `BPLAN.add`, where the module
declared is `external mod Reaver.BPLAN`, is legal, and `bootstrap/scope.py`
resolves it. This compiler resolved it to nothing and answered `PNat 0`.
The whole of `tests/reaver/fixtures/` is written that way, so the
miscompile is *baked into a gate*:
`x0k-plan-vm/tests/fixtures/selfhost/repro_d8_let_in_arm.expected.plan`
reads `((_0 _1) 1)` where the source says `BPLAN.add b 1`, and
`selfhost::stage_b::s2_compiles_byte_identically_to_the_reference` has been
asserting that. The expectation is generated by `build-self-host.sh`
driving the seed — and the seed is this compiler, so the gate was pinning
the compiler's own bug, not checking it against anything. It measures
determinism; it never measured correctness.

`cg_global_lookup_by_suffix` closes it: after the existing short-tail scan
misses, look for a global whose key ends with `"." ++ name`. The dot is
required, so `Reaver.BPLAN.readd` does not answer for `add`. Order matters
and is deliberate — the short-tail scan runs first, so every reference that
already resolved resolves the same way and nothing that compiled before
changes bytes. The fixture's expected output is regenerated in the same
commit, and the two lanes now agree on it modulo divergence 4's quoting.

**10 — the compiler fails closed at every terminal it has.** This is the
target the "Two things this does NOT fix" paragraph above named; that
paragraph is now history rather than a plan. The claim is bounded and the
bound is worth stating: what is closed is **every place a production cannot
consume its next token, every unresolvable name, and any byte the lexer has
no rule for**. It is not a claim that the compiler diagnoses ill-typed or
ill-formed programs generally — it has no typechecker, `parse_let_decl`
throws the annotation away, and a source that parses into a *different* legal
program than its author meant still compiles.

The compiler cannot raise: it is a function from bytes to bytes, and no
intermediate has anywhere to put an error. So it writes the refusal into
its own output. A name resolution cannot bind, and a production the parser
cannot complete, both compile to a reference under `__glserr__`, which no
module binds. The emitted text therefore does not load — `AsmError::Unbound`
names the symbol — and `selfhost::compile_module` reads the text first and
fails with the name, the byte, or the production before the loader gets to
it.

- **An unbound name.** `cg_var_from_env`'s `| None → PNat 0  -- unbound:
  return 0 (error in source)` becomes `__glserr__.unbound.<name>`. The
  Python lane already raises `ScopeError: unbound name 'helper'` here.
- **A byte the lexer has no rule for.** A `TkErr` was simply carried along:
  no production consumes it, `is_atom_start` says no, and the enclosing
  expression quietly ends early — which is how one missing lexer arm (`<-`,
  divergence 6) dropped an effectful bind in 34 tests without a word. The
  § 1.2 table is still mostly unimplemented, so this is not a closed class.
  `parse_program` now refuses the whole source and names the character:
  `__glserr__.parse.lex_$`. A stream containing a token the lexer invented
  is not the program on disk, and every structure derived from it is a
  guess, so nothing is parsed around it. The Python lane already raises
  `LexError: unexpected character '$'`.
- **A production that cannot consume its next token.** **Twelve** terminals,
  each answering a distinct `__glserr__.parse.<production>` name, so the
  failure says which one. Five are the `MkPair (EVar 0) toks` shape — the
  atom production, and the four places an identifier the grammar requires is
  absent (handle's return binder, `fix`'s self name, `@pin`'s name, `let`'s
  name in an expression). The other seven hid their `EVar 0` somewhere the
  first pass at this divergence did not reach, and were still silent after
  it:

  - **Three declaration-level.** `parse_decl`'s fallthrough (no declaration
    keyword at all), `let` without a name, and `type` without a name each
    answered `DLet 0` / `DType 0` — and **0 is the reserved no-op name**
    `cg_compile_let_one` drops by design, for the `type Foo = Bar` alias
    placeholder. So an ungrammatical top level did not miscompile; it
    *disappeared*, one token per call, and the file compiled to whatever was
    left. They now bind under `nn_perr_bind` with a named body. (The alias
    placeholders keep `DLet 0` and an `ENat 0` body, which is what
    distinguishes them.)
  - **Four that bind name 0 as a LOCAL**, so their `EVar 0` resolved to a
    real de Bruijn slot rather than to nothing: a match arm whose pattern is
    none of ident / `[` / `_` / `{` (`ArmVar 0 (EVar 0)`), and a handler op
    arm missing its op name, its argument name, or its continuation name.
    Only the body moves; the binder stays 0, which nothing reads.

  All seven were **measured reachable** before the fix, each from a
  three-line source, and each now names its production. The whole set is
  regression-tested by `selfhost::module_gate`'s
  `an_ungrammatical_top_level_is_a_failed_compile` and its siblings.

**11 — an unknown Unicode operator is an identifier.** Divergence 10 makes a
`TkErr` fatal, which turns the § 1.2 gap from latent into blocking — and the
gap is not latent: `⊤` occurs six times in this tree, in
`gls/demo/effect-step.gls`, `gls/protocol/entry-kernel.gls` and
`engagements/sci/cell/gls/fold.gls`, always in a type annotation
(`⊤ → Bytes`). The Python lexer has a whole set for these
(`lexer.py:433`, `←→·⊕⊗⊤⊥∅≠≤≥∈∉⊆÷¬`); the self-hosted lexer's `0xE2` arm knew
four sequences and made a `TkErr` of the rest.

One line closes it for every 3-byte sequence at once: an unrecognised `E2 xx
xx` lexes as `TkIdent seq`. That is right for where the corpus puts them —
type annotations, which `tok_skip_to_equal` walks past unread — and it is
honest where they are not: an operator in expression position becomes an
unbound name, and divergence 10 refuses the compile naming it. The 2-byte
`C2`/`C3` members (`· ÷ ¬`) still lex as `TkErr`; none occurs in this tree
outside a text literal, and a fatal `TkErr` naming the character is the right
answer until one does.

**12 — `Core.Text.Prim` is three PLAN values, not a jet table.** A Text is the
raw application `A(byte_length, content_nat)` — not the tagged-pair encoding
everything else uses — so its constructor and its two readers are expressible
in PLAN and need no host at all: `mk_text` applies one nat to the other, and
each reader eliminates the application through the BPLAN `Elim` gateway and
answers one half. `cg_register_ext_item` now registers them from
`cg_core_text_prims` the way it already registered `Reaver.BPLAN.add`, and
`x0k-plan-vm` learned nothing: no name table, no evaluator arm, no jet keyed by
anything but a pin id.

That is a correction as much as a change. The paragraph below used to say the
*Python evaluator* intercepts these three by name from `dev/harness/bplan.py`'s
jet table, and that the native lane therefore needed a name→jet table of its
own. It does not. `bootstrap/codegen.py::_register_ext` has built them as
pre-compiled laws all along (`_make_core_text_primitives`), and
`_PRELUDE_JETS`' entries for them are a speed jet over those laws — the same
relationship `Core.Nat.add`'s jet has to `Core.Nat.add` — never the semantics.
So the mechanism question the census framed ("a name→jet table at module load,
or compiled laws with jets bound at registration") had already been answered
upstream, in the second way, and this commit is the port rather than a choice.
The two lanes now build the same three values, and nothing but divergence 4's
law-name spelling separates their texts.

Measured by `selfhost::module_gate::the_text_primitives_answer_what_the_python_lane_answers`
over `x0k-plan-vm/tests/fixtures/selfhost/text_prims.gls`, which builds a text,
measures it, reads its content back, compares two texts, and looks a field up
in a generic `NfDatum` record BY NAME. Both lanes answer `2026985384, 3, 7, 13,
1`; against the previous seed the native lane answered
`S: unknown outer opcode 43576712021924720150199395815482333090537632368324419`,
which is the sentinel pin for `Core.Text.Prim.mk_text` being applied.

**The field lookup is the point, and it is why this was the named unblock.** A
host that cannot hand a body a record the body can INSPECT has to hand-encode
every field as a constructor tag, one encoder per body — the seam the
host-decomposition campaign's K2 unit stopped on. Text equality is the whole of
that capability, and text equality is these three items.

**13 — a class default body is part of the class, not the end of it.** Two
parser defects in the same declaration, both fail-open, and the second was
hidden behind the first:

- `tok_skip_to_class_member` walked a member's tokens looking for the next
  `ident :` or a `}`, without counting braces. A member may carry a DEFAULT
  BODY — `neq : a → a → Bool = λ a b → match (eq a b) { … }` — whose `match`
  brace is not the class's, so the scan stopped there,
  `parse_class_member_names` read it as the end of the class and ate the
  class's own brace as the token after it, and every later member arrived at
  declaration level where `parse_decl` has no production for it. Under
  divergence 10 that is a refusal; before it, the members simply disappeared.
  It counts braces now.
- `parse_class_decl` skipped a superclass constraint's tokens without
  re-reading the name after the `=>`, so `class Eq a => Ord a { lt : … }`
  recorded the class as `Eq` and its first method as `Ord`. `parse_class_named`
  is now the head parser and `parse_class_decl` calls it once, after the
  constraint if there is one. One constraint is what this reads; upstream's
  comma-separated list is grammar nothing in this tree writes.

`gallowglass/prelude/src/Core/Nat.gls` — seven defaults across two classes, one
of them with the superclass constraint — is the whole blast radius in this
tree, and it did not compile at all: `the \`decl\` production could not consume
its next token`. It compiles now, and `Core_Nat_inst_Ord_Nat_lte` answers
1, 0, 1 for `(2,3)`, `(3,2)`, `(2,2)`. That is
`selfhost::module_gate::a_class_default_body_does_not_end_the_class`.

**What this does NOT do, measured rather than assumed.** A default body is
SKIPPED, not compiled. Python's `_compile_inst` fills a missing instance method
from `_class_defaults` in a second pass; this lane has no second pass, so
compiling `Core/Nat.gls` on both and diffing the `#bind` names gives 21 against
17, differing two ways:

- **Five absent here**: `inst_Eq_Nat_neq` and `inst_Ord_Nat_{gt,gte,min,max}`,
  the five methods no instance gives explicitly. A call to one is an unbound
  name under divergence 10 — a refusal naming the method, not a wrong answer —
  and nothing in this tree makes one.
- **One extra here**: `Core_Nat_inst_Eq_Nat`, the single-method dict shortcut.
  Both lanes emit that shortcut when an instance ends up with exactly one
  method; `Eq Nat` writes one and Python's second pass makes it two, so Python
  does not. Inert for the same reason — no constrained call site in this tree
  resolves an `Eq Nat` dict — but it is a divergence in the other direction and
  it disappears when the defaults compile.

Closing it is not a fix round: the
defaults have to reach codegen, which means `DClass`'s payload carries them
(a `Pair (List Nat) (List (Pair Nat Expr))`, since the value codec bounds a
constructor at arity 2), `sr_resolve_decls` resolves their bodies instead of
passing `DClass` through, `cg_compile_inst_members` gains Python's second pass
with each compiled sibling bound under its class-method name so a default can
call `eq`, and `parse_class_member_names` parses the body it currently walks
past. Seven sites, a new declaration payload, and its own seed generation.
It is recorded here as the next author's stated target, the way rung 1′ is.

**Two facts from the `plannf-rung1` unit, carried here because this is where
the next compiler author looks.**

- **A pattern binder spelled `class` is the same fail-open path.** `class` is
  the typeclass keyword, so `| B class n → n` does not bind anything: the
  arm's field list ends at the keyword, and the body's name reaches
  `cg_var_from_env` unbound — the constructed value then comes out one arity
  too wide and decodes wrong. Measured 2026-08-30 in
  `corpora/x0k/implementation/servitor/methodology-nf-cog.md`. Re-measured here on the shipped seed:
  it compiles to a law, silently; under divergence 10 the same source is
  `self-host compiler: unbound name \`n\`` and exit 1. The Python lane has
  always refused it (`ParseError: expected 'TOp' '→', got 'TKeyword' 'class'`),
  which is the better message — this compiler names the binder that fell
  through rather than the keyword that ate it.
- **Constructor arity is bounded at 2 by `match`, and by nothing else.**
  ~~Hard-bounded at 2 by the value codec, not by style. A three-argument
  constructor compiles and then fails `dump_full`: `non-data value in dump:
  Pin { … Law { arity: 3 … }`. The bound is load-bearing for the codec.~~
  **Corrected 2026-09-02** against a 3×2×2 measurement — construct / match /
  dump, at arity 3 and 4, on both lanes
  (`substrate/cells/servitor/evidence/arity-bound-attribution.md`, probes alongside it).

  CONSTRUCT is unbounded on both lanes: the value is the ordinary spine
  `A(A(A(A(0,f0),f1),f2),f3)`. DUMP is unbounded on both lanes: the data dump,
  the effect boundary, `save_seed` and the pin id all take arity 3 and 4
  unchanged, and no codec path consults an arity at all — `dump_full` has a
  `Law` arm (`x0k-plan-vm/src/codec.rs:188-206`), `dump_data` peels an App
  spine in a loop (`:404-434`), so does `decode_ctor` (`:473-492`). The bound
  is **not** load-bearing for the codec; it is load-bearing for `match`.

  The quoted error was misread. `non-data value in dump` is `dump_data`'s
  string, not `dump_full`'s, and the `arity: 3` in `Law { arity: 3 … }` is a
  LAW's parameter count — a three-*parameter function* — not a constructor's
  field count. Both halves reproduce on demand:
  `servitor/evidence/arity-bound-probes/lawdump.gls` prints that exact message
  with no constructor wider than 2 in the file, and
  `.../repro.gls` prints it through an arity-3 `match` whose first binder
  was mis-bound onto a field holding a 3-parameter law. The subordinate clause
  in `corpora/x0k/implementation/servitor/methodology-nf-cog.md:33` — "because the match lowers to a
  law the encoder cannot represent" — had it right; the headline did not.

  **Where the bound actually is, per lane.** The Python bootstrap REFUSES at
  compile time, naming it: `codegen: constructors with arity > 2 not yet
  supported in bootstrap match` (`bootstrap/codegen.py:2869`), because
  `_build_field_arm_law` unrolls one `Elim` level per field by hand and only
  ever got two. **This compiler fails open instead**, and that is the third
  member of the `class`-binder family above: `cg_build_app_handler` branches
  two ways on `nat_eq max_arity 1` (`compiler/src/Compiler.gls:6484`), so
  arity 3, 4 or 8 all take the BINARY body, which peels the two OUTERMOST
  fields. A binder at arm position *i* silently receives field
  *i + (arity − 2)*; binders at position ≥ 2 are never bound, so divergence 10
  refuses the arm only when one of them is READ. Measured, arity 3:
  `| C3 a _ _ → a` answers 20 where 10 was meant; `| C3 _ b _ → b` answers 30;
  `| C3 _ _ c → c` is `unbound name \`c\``. Arity 4 is the same shifted by one.
  A mixed-arity match (`| Done x → x | Request t a _ → t`) produces a non-Nat
  that crossed the effect boundary as `{"a":[{"n":"1"},{"n":"b"}]}` with no
  error at all.

  Nothing here relaxes it. The compile-time refusal that is still unowned is
  now better specified: **refuse an arm whose binder count disagrees with the
  constructor table's arity, and one whose constructor name does not resolve.**
  That one recogniser closes all three fail-open arm bugs — the arity one, the
  `class` binder, and the qualified-constructor arm recorded below — without
  touching the codec or the seed format. Relaxing `match` to n-ary is priced in
  the evidence document and is a `gls-resolve`-cone item, native lane only.

**What failing closed exposed, and what it did not.** Two latent stubs, both
pre-existing, both reproduced against the shipped seed before any change of
mine:

| finding | reproduction | disposition |
|---|---|---|
| a **constrained instance** (`instance Eq a => Eq Option`) compiles to `(#bind Module_inst_Eq_a 0)` — the class is read as `Eq`, the type as `a`, and the member list is lost | `instance Eq a => Eq Opt { eq = λ x y → 1 }`; Python emits `Module_inst_Eq_Opt_eq`, this compiler emits two zero bindings | **reported, not fixed** — and it is the twin of the `=>` half of divergence 13, which fixed the same misparse on `parse_class_decl`; whoever takes this one should read that fix first, because the shape of the repair is the same (parse the constraint, then re-read the name after the `=>`). It is a parser gap in `parse_inst_decl`, not one of this unit's five deliverables, and it needs its own seed generation. Its whole blast radius in this tree is upstream's own prelude — `Core/{Option,Pair,Result,List}.gls`, eleven declarations — which no native caller compiles. Nothing under `servitor/`, `cells/`, `gls/` or `engagements/` uses one. |
| `tests/reaver/fixtures/*` reference `BPLAN.add` and got slot 0 | divergence 9 above | **fixed here**, with the staled `.expected.plan` regenerated |
| a **class default method body** (`neq : a → a → Bool = λ a b → …`) has no production: the member scan is brace-blind, so a default's `match` brace ends the class and every later member lands at declaration level | `gallowglass/prelude/src/Core/Nat.gls:18`; refused with `the \`decl\` production could not consume its next token` | **PARSED as of divergence 13**, together with the superclass-constraint misparse it was hiding. Not COMPILED: an instance that omits a method still has none — `Core.Nat` binds 17 names here against Python's 21 — and a call to one is a refusal rather than a wrong answer. The shape of the remaining half is written out under divergence 13. |
| the **unit literal `()`** has no production: `parse_atom_expr_pe` sees `TkLParen` then `TkRParen`, no production matches, and the atom terminal answered `EVar 0` | `gls/protocol/entry-kernel.gls:101`, `content_id_domain ()`; the Python lane compiles it | **reported, not fixed.** Its whole blast radius is four call sites in `gls/protocol/entry-kernel.gls`, whose suite is one of the twelve dark callers; every other `()` in the tree is inside a comment. A production for it is a grammar addition and its own seed generation. |
| `servitor/methodologies/work-loop.gls` is **not Gallowglass** — it is NF v1 methodology text with `#` comments, and every line of it lexes as `TkErr` | any `.gls` sweep picks it up | **reported.** Nothing compiles it as Gallowglass, so nothing breaks; a sweep over `**/*.gls` has to exclude it, which is a thing worth knowing before writing one. |

**14 — the two codegen name scans stop being quadratic.** A performance
divergence, and the first one here that is not a fix: nothing this
compiler emits changes, for any program, and the claim is checked rather
than argued (below). What changes is what codegen costs as a module grows.
The triage cell's `Fold` (`substrate/cells/triage/gls/fold.gls`, 122 KB,
688 lets) cost **91.1 G steps and 3,301 s** cold on the
Rust VM, 97.5% of it in codegen, growing as bytes^1.63
(`compile_profile`, `corpora/x0k/implementation/plan-vm/self-host.md`
"Measuring a compile"). Two loops made it:

- **The bare-name fallback.** A reference that misses direct lookup —
  `cg_var_from_env`'s fallback, `cg_compile_app`'s constrained-call probe
  on every application root, `cg_op_tag_lookup`, the instance-dict lookup —
  scanned every global and computed each key's short tail byte by byte
  (`cg_short_after_dot`), then, on a miss, scanned them all again for a
  dotted suffix. Every application of a local function missed. The scan
  now asks one question per key, answered without the tail: for a name
  `n` with no dot, "is `cg_short_after_dot k` equal to `n`" is exactly "is
  `k` equal to `n`, or does `k` end with `"." ++ n`" — a dotless key is
  its own tail, and a dotted key's tail is what follows its last dot,
  which `n` cannot contain. A name *with* a dot is never a short tail, so
  it skips that scan; a dotless name that missed it cannot hit the suffix
  scan, so only one of the two ever runs. Same predicate, same key order,
  same first match.
- **The dependency graph.** `cg_build_dep_graph` asked `cg_has_var body x`
  for every (body, let) pair, twice when the FQ missed (once more for its
  short tail), and recomputed the short tail each time: 688² candidate
  checks, each a walk of the body. Each body is now walked once into the
  set of names `cg_has_var` could find in it (`cg_var_names`, the same
  dispatch with "is it here" turned into "add it" — including
  `cg_hv_dispatch`'s choice not to look inside `EHandle` op arms), each
  candidate's short tail is computed once per module, and the graph is the
  candidates filtered by membership, in candidate order.

**Measured, after, on the same Rust VM build:**

| | before | after |
|---|---|---|
| triage `Fold` (122 KB), steps | 91.1 G | 16.0 G (−82%) |
| triage `Fold`, wall | 3,301 s | 846 s |
| triage growth exponent, steps ∝ bytes^k | 1.63 | 1.43 |
| world `Fold` (17 KB), steps | 1.73 G | 0.65 G (−62%) |
| world `Fold`, wall | 59 s | 45 s |
| `Compiler.gls` compiling itself, wall | 5,206 s | 1,279 s |

Wall clock was taken on arca under load (≈31 on 32 cores), so the step
counts are the comparison; the JSONs are in
`~/.local/state/x0k-planvm-compiler/` on arca, beside the earlier ones in
`x0k-planvm-tfold/`. Every triage prefix point (0.05, 0.1, 0.25, 1.0) and
the world `Fold` emit the same Plan Assembler as before, to the blake3
(`826f2f62…` and `a212ba38…` at full size).

**Why the output cannot move, and how that is held.** Each rewrite answers
the predicate the old code evaluated, key for key and in the same order, so
the proof obligation is local; the checks are global. The seed is a fixed
point: the previous seed compiling this source and this seed compiling it
again give the same bytes, which is the new compiler reproducing the old
one's output on the largest Gallowglass source there is. Bind by bind, the
new seed differs from the old one in exactly the laws this commit edits or
adds and in nothing else. All fourteen pinned servitor cog artifacts
recompile byte-identically under it (`compile-cogs.sh --verify`), and
`--refresh-pins` changed only `COGS-MANIFEST.json`'s `gallowglass` block —
the seed's own hash, size and provenance. (The sci and triage cell seeds
are compiled by the Python lane, `tools/cell-seed` through `tools/gls`, so
this seed does not reach them.) The profiled modules keep their
`asm_blake3`, and fourteen small sources (the plan-vm self-host fixtures,
the reaver fixtures, upstream's `Core` prelude, a synthetic module) compile
to the same bytes under both seeds.

**What is left.** Codegen, counted as its own phase plus the host-side
decode that forces its lazily built output, fell from 88.8 G to 13.7 G
steps on the triage `Fold`. What leads now is ordinary `assoc_lookup` on
the environment's association lists (≈1.8 G across its laws) and
`collect_record_types` (2.0 G, unchanged). Those are the next cut, and
neither is this divergence's.

**Retires when** upstream lands an equivalent fix — this change, or any
other that removes the per-key short-tail walk from the bare-name fallback
and the pairwise body walk from `cg_build_dep_graph`. Upstream's
`bootstrap/codegen.py` never had either cost (its globals are a dict), so
the PR is the self-hosted compiler's half only and needs no Python hunk,
no regenerated golden and no emitter change; its evidence is upstream's own
compile-self fixed point, which it leaves byte-identical.

**15 — every `Reaver.BPLAN` intrinsic lowers, not nine of them.**
`cg_core_plan_bplan_prims` listed `add sub mul div eq bex lsh rsh seq`, the
nine this compiler's own source uses. Python's `_register_ext` resolves any
`Reaver.BPLAN.<name>` against `bplan_deps.PRELUDE_INTRINSICS` by upper-casing
the first letter, which covers twenty-one. The other twelve (`mod dec cmp type
isPin isLaw isApp isNat hd sz unpin trace`) fell through to the opaque
sentinel pin `P(N(<fq name>))`, and applying one is `S: unknown outer opcode
<nat of the name>`: for `dec`, 132120025475093301155861368207380145490, which
is the bytes of `Reaver.BPLAN.dec`. The evaluator's refusal is correct under
D-001/D-001b, since only `0`, `66` and `82` dispatch. The compiler emitted the
wrong value.

That was the lane-3 refusal of both `cancel-sweep.gls` modules
(`corpora/sci/gls/` and `substrate/cells/calendar/gls/`), which declare
`dec`. It was recorded in `tools/corpus-lane-witness`'s `LANE3_REFUSALS` as an
open lead, and SCI's ledger filed the minimal repro on 2026-09-26. `cmp` is
the same failure waiting for any lane-3 compile of
`substrate/crates/platform/gls/lib/fixed-point.gls` or of the three modules
under `substrate/crates/platform/gls/protocol/` that declare it. The table now
carries all twenty-one, with the twelve new names as LE-packed literals so
that no top-level binding is added. `mod` and `type` are keywords no source
can declare; their rows keep the table a whole mirror. The emitter is
untouched, so one seed generation is already correct.
`selfhost::module_gate::every_reaver_bplan_intrinsic_lowers_as_the_python_lane_lowers`
is the assertion.

**Retires when** upstream's `cg_core_plan_bplan_prims` carries the whole of
`PRELUDE_INTRINSICS`. The PR is the self-hosted half only — twelve table
rows, no Python hunk — and its evidence is the fixture
`x0k-plan-vm/tests/fixtures/selfhost/bplan_intrinsics.gls`, whose answers are
the Python lane's.

**16 — a text escape means what the Python lexer says it means.** Both text
scanners (`lex_scan_text_go`, and `lex_scan_interp_go` for a literal with
`#{…}`) treated a backslash as "take the next byte literally". That is right
for `\\` and `\"` and wrong for everything else: `"\n"` was the one-byte text
`n` (110) where the Python lane reads a newline (10), `"\t"` was `t`, `"\0"`
was `0` (48), and `"\x41"` was the four bytes `x41`. Nothing refused, so every
literal that spells a control byte compiled to a different program — SCI's
`listings.gls` disagreed with the Python lane on two cases for exactly this
reason, and `judgment.gls`, `mail.gls` and thoughthook's fold carry `\n`
literals too. `Compiler.gls` itself contains no text literal, so the seed's
own bytes do not move with this fix.

`bootstrap/lexer.py::_unescape` is the table, and the scanners now decode
through it: `\n \r \t \0` are control bytes, `\\ \"` are themselves, and
`\xHH` is the byte `HH` (four source bytes, `lex_escape_width`). Anything
else is a `LexError` on the Python lane (`unknown escape sequence`,
`invalid hex escape`), so here `lex_text_escapes_ok` checks the literal's
source span first and a failure is a `TkErr` on the backslash: the compile
refuses and says the lexer has no rule for the backslash, which names the
byte if not the rule (divergence 10's contract). The validator skips an escape pair
exactly as the scanners consume it, so the two cannot disagree about where
an escape ends. Nothing else the Python lexer escapes exists here: `b"…"` and
`r"…"` literals have no production in this lexer at all, which is a grammar
gap and not this divergence. `selfhost::module_gate::every_text_escape_reads_as_the_python_lane_reads_it`
is the assertion, over `x0k-plan-vm/tests/fixtures/selfhost/text_escapes.gls`
with the Python lane's answers.

**Retires when** upstream's lexer decodes escapes. The PR is the
self-hosted half only (the Python lexer was always right): five small lexer
helpers and the two scanner arms. It changes no emitted byte for any source
without a backslash escape, and it is not an emitter change, so one seed
generation is already correct.

**17 — a used module's constructor matches by its own tag.** Divergence 8
made a reference into a used module compile, and said plainly what it did
not reach: a *pattern* on a used module's constructor. That arm was wrong
twice over, and the second defect hid behind the first.

- **The parser dropped the qualifier.** `parse_match_arm_pe` took the
  constructor as one identifier, so `| Writes.A x → x` was the constructor
  `Writes` with no fields, and `arm_con_upper_pe`, finding a `.` where it
  wanted `→`, skipped it as if it were an or-pattern's `|` and read `A x`
  as a second alternative sharing the body. In first position the body is
  compiled under `Writes`'s empty field list and `x` is unbound — the
  calendar fold's `unbound name \`text\``, twenty-four first arms of it,
  and two in SCI's fold. In any later position the duplicate is collapsed
  away and the arm compiles.
- **When it compiled, it compiled the wrong dispatch.** The constructor
  table is built from `type` declarations in pass 1, and a used module's
  never reached it — the compiler compiles one module at a time. Every
  lookup of a foreign constructor missed and answered tag 0. With
  `type T = | A Nat | B Nat | C` in `Writes`, a match listing `C`, `B y`,
  `A x` answered 107 for `A 7`, 7 for `B 7` and 0 for `C`, where the Python
  lane answers 7, 107 and 1. Silently: this is what the second-arm spelling
  "worked" by.

The parser now reads the whole dotted name (`parse_qual_name`, both at the
arm's head and after an or-pattern's `|`). The table is the module set's:
`compile_program_in_set` takes the parsed declarations of the modules this
one `use`s and runs pass 1 over each for its table only
(`cg_foreign_contab`), so `Writes.A` is keyed and tagged exactly as `Writes`
keys and tags it, and nothing of `Writes` is emitted here.
`compile_program` is `compile_program_in_set Nil`, so `main` and every
single-module caller compile byte for byte as before. On the host,
`selfhost::compile_module_in_set` parses each used module that declares a
type and hands the list over; `CogCompiler::assembler_in_set` keys the
cache on those sources as well (a changed `type` in a used module is a
different compile); and `gls_backend`'s module set passes each module the
sources of the modules it `use`s, which the topological order has already
placed. A seed older than this divergence binds no
`compile_program_in_set`, and the host then compiles as it did.

What it does not do. A short constructor name that two used modules both
declare is not refused as ambiguous: the lookup takes the first, where
`bootstrap/scope.py` would refuse. A constructor that resolves nowhere is
still tag 0 rather than a failed compile — the recogniser named under
"What failing closed exposed" above is still unowned, and now has one fewer
reason to exist. `selfhost::module_gate::a_used_modules_constructor_matches_by_its_own_tag`
is the assertion, with the Python lane's answers for the pair.

**Retires when** upstream compiles a module set with shared constructor
tables. Upstream's self-hosted compiler has no module set at all (that is
divergence 8), so this rides on 8's PR: the parser half stands alone and
could go first, since a qualified pattern is valid in upstream's grammar
today; the table half is `compile_program_in_set` plus whatever driver
upstream uses to hand it the used modules' declarations.

**18 — a top-level binder's name is inlined, not a dangling symbol.** At
top level (arity 0) there is no slot to bind a name in, so
`cg_compile_elet` binds `let x = … in` as a *global*, and so do a `match`
arm's variable (`cg_compile_fallback_match`) and `@x = …;`
(`cg_compile_pin`). Every reference then went through
`cg_resolve_global_val`, which tags a global with its key so emit prints the
binding's symbol — and this key is the bare `x`. The emitted text named a
symbol `x` that no module binds, and the module refused to load:
`GLS module set: unbound symbol: f`, SCI's `judgment.gls` (and `mail.gls`
through it), after a 22-minute cold compile, from one case whose body is
`let f = str_field k_frame (ask_of c_qset) in …`. The small repros tried
before compiled because their right-hand sides were nats, and a nat is never
tagged. The minimal repro is two lines: `let idn : Nat → Nat = λ n → n` and
`let c : Nat = let fx = idn 3 in fx`.

Python never tags such a name, because `emit_pla.py::_maybe_symbol` only
knows top-level bindings. Here the rule is structural: every module binding
is keyed `Module.name`, so a dotless key that is not a CPS builtin is a
top-level binder's, and `cg_resolve_scope_local_val` inlines it. At top level
that is the value itself. Inside a law body — a lambda under the `let`
captures the name as a global, not a slot — it is the value as a constant:
a nat quoted, a law pinned, a pin as is, and an application *quoted*, since
it was built at top level where a nat means itself and unquoted in a body
its nats would read as slots. A value that already carries a module
binding's tag keeps it, so `let f = helper in …` still emits `helper`.
The builtins `True`, `False` and `Unit` are dotless too, and take the answer
they took before (a nat, quoted in a body). Nothing that loaded before can
change: every reference this touches was a dangling symbol.
`selfhost::module_gate::a_top_level_binder_is_inlined_as_the_python_lane_inlines_it`
is the assertion, over `x0k-plan-vm/tests/fixtures/selfhost/top_level_binders.gls`
with the Python lane's answers.

**Retires when** upstream's `cg_resolve_global_val` stops tagging a
top-level binder's name. Self-hosted half only: two small functions and
one match in `cg_resolve_global_val`, no emitter change.

## Seeds are built by the self-hosted compiler (2026-10-03)

Every committed seed is built by `gls_backend seed --spec`: the module set,
closed over its `use`s, compiled by `compiler/dist/Compiler.plan` on
x0k-plan-vm with each module compiled beside the modules it uses
(`assembler_in_set`), and serialized by the `save_seed` the host loads back.
That is each cell's lane under `substrate/cells/*/programs/`, the shared
`settlement` and `claim-inference` programs, and the seed fixtures of
`x0k-ui-widgets`, `x0k-plan-vm`, the reconciliation probe and the
calendar-core broken fold. `tools/cell-seed` holds every recipe (`build|check
<cell>`, the fixture groups, `all`), and `tools/gls seed`,
`tools/seed-fast-loop.sh`, the broken fixture's `build.sh` and `x0k-daemon`'s
clock-chain test all call the same command. None of them imports the
bootstrap, and `gls_backend` no longer accepts a dump-fed `seed`: a seed is
never built from a bootstrap compile.

**Every seed's bytes moved, and the cause is the lane alone.** No seed's source
changed in the switch; each new seed is what the self-hosted compiler emits
for the source the bootstrap compiled, and the cell seeds are byte-identical
to an independent rebuild of the same tree with the cog cache off. The two
`contract_pin`s that address a seed by its sha256 moved with it — sci's
`sci.capture` and `sci.mail`, and triage's `claim.infer`. The three widget
fixtures and the reconciliation fold did not reproduce their committed bytes
on the bootstrap either, through their own documented recipes, so they had
no reproducible producer before this.
`x0k-plan-vm/tests/fixtures/seasons-glance-pre-decoders.seed` keeps its bytes
and gets no recipe: it is the hand-decoding seasons view from before the
generated decoders, the reference `gls_decoders` compares the generated view
against, and its source left the tree when the decoders replaced it.

**The cost is a cold compile.** With the cog cache warm, all 22 recipes
build in three minutes and `tools/cell-seed check all` answers in seconds.
The cache key carries the evaluator's own source (`selfhost::answerer`), so
an evaluator change makes the next build of every seed cold; the cold cost
was not re-measured on this seed.

**`eval` and `serve` moved too (2026-10-03).** `tools/gls eval` and `serve`
are `gls_backend eval|serve --spec` now: the same specs, named the same way,
compiled by the self-hosted compiler and evaluated on the Rust PLAN VM, with
the CLI shapes their callers already used. The dump-fed `gls_backend eval|serve`
that the bootstrap lane fed went with it. Each caller's parity, old lane
against new on the same tree:

| caller | old → new |
|---|---|
| the ten protocol-core suites (`tools/conformance`, `tools/shadow-parity`: entry-kernel, auth-fold, reconciler, admission, session-lifecycle, `*_vectors` and `*_shadow_parity`), `x0k-sync::live_shadow_replay` | 11/11 green → 11/11 green against the committed vectors; nine needed the wrapper change below first |
| `tools/check-gls-binding` | green → green |
| `x0k-tangle::gls_fold_demo` | 1 passed → 1 passed |
| `substrate/cells/calendar/tests`, `substrate/cells/sci/tests` | 83 and 16 passed → 83 and 16 passed |
| `substrate/cells/world/tests/test_fold.py` | red (its harness looked for `tools/gls` one directory short since the relayout) → 19 passed, harness path fixed |
| `tools/corpus-prelude-tests` | 120/120 on both lanes, agreeing → 120/120; serve stage green on both |
| `tools/corpus-lane-witness` | 431 bindings agreed across both lanes, and the sci fold's 25 (bounded out of the self-hosted lane) answer identically on both when run directly → all 456 answer on the self-hosted lane in 39 s warm |
| `x0k-network`'s `entry_sync` reconciler shadow (off by default) | addressed `tools/gls` and the reconciler one directory short since the relayout, so it could only fail → calls `gls_backend serve --spec` itself, ~3 s per transcript warm against its 15 s bound |

Two tools collapsed to the one lane: `tools/corpus-prelude-tests` and
`tools/corpus-lane-witness` existed to make lanes agree, and with one
compiler left they check that every case answers and every roll-up is 1.
The witness's three recorded refusals and its sci-fold bound were stale
(all compile; the sci fold in about two minutes cold) and are gone; its
calendar floor (88 carried bindings against the survey's 100) was red
before this move and still is.

**A qualified type in a constructor field miscounted the arity**, until
divergence 34. Nine generated test wrappers and `check_gls_binding.rs`'s
declared `| Done Protocol.EntryKernel.Seq` and parenthesised the qualified
type while the fix waited for a seed generation; with it they spell the
type as written again.

**Nothing in a build or check path uses the bootstrap.** `tools/gls
locate`, and the position `check` gives a refusal, were its last callers;
divergence 35 moved both onto the self-hosted compiler, and servitor's
located compile error (`rust-host/src/eval_client.rs`) with them: the
evaluator's own refusal carries the line and column. Outside `tools/gls`,
`proof/research/instruments/mutation_study.py` imports the bootstrap's
parser and typechecker directly — a research instrument, not a build path.
`third-party/staging/gallowglass-vm/oracle/plan_oracle.py` is the
upstream-PR staging copy of the retired differential oracle and runs nowhere
here. Servitor's Python host is gone (2026-09-29), and the `x0k-plan-vm`
differ's oracle has been reaver since 2026-09-26, so neither compiles with
the bootstrap any more.

**What went.** The dump-fed `gls_backend seed`, `eval` and `serve`, and
`tools/gls compile` (the bootstrap compile to Plan Assembler text in
`target/gls`), which no caller used. `gls_backend compile --spec` is the
self-hosted equivalent. With it went the last in-tree caller of
`bootstrap.emit_pla`, so divergence 4 no longer splits a live caller. With
divergence 35 went the bootstrap compile `tools/gls` kept for `locate` and
`check`'s position (its module-set closure and `X0K_GALLOWGLASS`), and
`eval_client.rs`'s second compile of a refused source through it. The
bootstrap stays tracked: it is upstream Gallowglass source with its own
tests, and a bootstrap half of a divergence is still a commit here.

## What still stops the fork replacing the Python lane

The compile step is native everywhere servitor compiles (`compile_cogs`,
`vm_server`, both through `x0k-plan-vm`'s one cog cache). It is native
*nowhere* `tools/gls` compiles. Two of the three measurements that said why
are closed by divergences 8–10 above; the third is still open, and it is the
one with a caller cost attached.

**Closed — a module set cross-resolves.** The minimal pair below answered `7`
on the Python lane and `(#bind Probe_Main_main (0 6))` on this one:

    -- Probe.Lib
    let helper : Nat → Nat = fn n → Reaver.BPLAN.add n 1
    -- Probe.Main
    use Probe.Lib
    let main : Nat = Probe.Lib.helper 6

Both lanes now answer `7`, and the emitted line is the same on both modulo
divergence 4's law-name quoting. `x0k-plan-vm`'s
`selfhost::module_gate::a_cross_module_reference_binds_the_other_modules_symbol`
is the assertion, and it compiles both modules and evaluates the entry rather
than reading a text:

    cargo test -p x0k-plan-vm --lib module_gate

**Closed — the compiler fails closed.** An unbound name, a byte the lexer has
no rule for, and a production that cannot consume its next token are failed
compiles naming the name, the character, or the production. Divergence 10.

**Closed — the text primitives answer.** The bootstrap compiles an external
item it has no entry for to an opaque sentinel pin whose inner nat is the
dotted name, and applying one is `S: unknown outer opcode <nat of
"Core.Text.Prim.text_nat">`. Three items were reaching that fallback on this
lane and not on Python's, because Python's `_register_ext` has a
`_CORE_TEXT_PRIMITIVES` entry the port never carried. Divergence 12 carries it.
No other external in this tree reaches the fallback: the census below counts
every one. (That census missed `Reaver.BPLAN.dec` and `.cmp`, which reached
the same fallback through the BPLAN table rather than the text one. Divergence
15 closes them, and the sentence is true as of it.)

**Re-verified by execution, 2026-09-02, because one reader said otherwise.**
`x0k-plan-vm/src/bin/gls_backend.rs`'s module header still claimed the
opposite — "`Core.Text.Prim` externals have no native jet … `cells/*/gls/fold.gls`
fails to load" — dated the same day as this paragraph. This file was right and
that header was stale; it is corrected. The measurement
(`substrate/cells/servitor/evidence/arity-bound-attribution.md` part 2): `Fold.k_entry`, a
`Core.Text.Prim.text_nat` application, answers `521611275877` on all four
paths — native compile + native eval, Python + Python, Python compile + Rust
eval — and **four of the six `fold.gls` in the tree `check` green on this
lane** (`prioritization` 121 bindings, `doc-author` 74, `triage` 336, `world`
117). `check` IS the load: `build_modules` is `load_module ∘ compile`.

**Two things did turn up in that sweep, and neither is Text.Prim.**
`cells/calendar/gls/fold.gls` fails with `self-host compiler: unbound name
\`text\`` — the **qualified-constructor arm**, third member of the fail-open
arm family above: `| Probe.Lib.AText txt → …` compiles with an empty field
list, so the binder is unbound where the Python lane answers (minimal pair:
`servitor/evidence/arity-bound-probes/{Lib,Main}.gls`). That is what the 49
qualified arms in that fold cost, and it replaces the text-primitive claim as
the named blocker for the two folds that use a module set. Divergence 17
closes it.
`engagements/sci/cell/gls/fold.gls` has **no verdict at all**: 2,331 lines, and
the compile exceeds 1800 s in the dev profile and 2400 s in release (~8.5 GB
RSS). That sweep read compile cost on this lane as strongly superlinear —
213 lines seconds, 439 ~2 min, 1388 ~13 min at 3 GB, 2331 never. It is no
longer a blocker: the same fold, now `substrate/cells/sci/gls/fold.gls` at
4,240 lines, compiles cold in about 5 G steps, and steps grow as
bytes^1.28 (divergence 47). What is still superlinear is in codegen's
window and not attributed to a pass yet: `corpora/x0k/implementation/plan-vm/self-host.md`,
"Measuring a compile".

**Closed by divergence 33 — `run` and `pure` were keywords on this lane and
names on Python's (found 2026-09-27, held until then).** `lex_classify_ident` lexes `run` and `pure` as
`TkRun` and `TkPure`, as upstream v1.0.0 does. Nothing after the lexer takes
either as a name: `tok_eat_ident` ends `parse_lambda_params` at the keyword,
and `parse_atom_expr_pe` has no arm for it. The Python lexer reads both as
identifiers, and neither spec §1.4 nor `COMPILER.md` reserves them. Minimal
pair, run against the dist seed:

    let probe : Nat -> {} Nat = fn run -> run         -- `atom` production could not consume its next token
    let probe : Nat -> {} Nat = fn x -> let run = x in run   -- `let_name` production could not consume …

Both answer `gls check ok` on the Python lane, and so does `fn streak -> streak`
on this one. This is thirteen of the refusals the 2026-09-27 cog warm
(`/tmp/planvm-rewarm4.log`) reported under "the `atom` production". They are
servitor-drive drafts of `select_repeated`, `fn record noop run ->`, recorded
2026-09-26 before 61317fc321 renamed the parameter `prior`. Renaming `run` in
two of them (`Q2`, `Servitor.Body` d5a50cc6) made both compile. The repair
belongs in the parser: `tok_eat_ident` and `parse_atom_expr_pe` would accept
`TkRun`/`TkPure` as the names `run`/`pure`. That only changes compiles that
refuse today. Re-lexing them as identifiers would not be safe, because it
turns `run f x` from `run (f x)` into `(run f) x`. **Held**, because either
repair changes `Compiler.gls` and so the dist seed. `Compiler.plan` is a pin
(the benchmark sets and every cog-cache key name it), and a parallel lane is
moving seed builds onto this compiler. The fix wanted its own seed
generation; divergence 33 below is it.

The rest of that warm's compile failures are not this compiler's, and they
are listed here so no one looks again. Five are keywords used as names
(`fn class -> class`, `external`, `forall`, `use`), which the Python lane
refuses too (`expected pattern, got 'TKeyword'`); one of those is the
deliberate negative fixture in
`substrate/cells/servitor/rust-host/src/eval_client.rs`.
`unbound name Reaver_BPLAN_add` is a draft of `checked_goal_park` missing the
`external mod Reaver.BPLAN` block its committed version has (6eef8de428), and
Python refuses it as `unknown module`. `unbound name text_concat` is a draft
of the `text_escapes.gls` fixture whose `#{…}` interpolation expands to an
undeclared `text_concat` on both lanes. None of them is a stale request: each
fails the same way against today's tree.

**How much of that is real, counted (2026-08-31).** Every `external mod` in
`cells/`, `gls/`, `engagements/` and `servitor/`: `Reaver.BPLAN` ×30,
`Core.Text.Prim` ×18, `Core.PLAN` ×5. **`Core.Text.Prim` is the whole of the
gap** — three items across those eighteen declarations (`mk_text`,
`text_nat`, `text_len`). `Core.Nat.*` and `Core.Text.*` are *not* externals
anywhere in this tree: they are ordinary Gallowglass definitions in
`prelude/src/Core/` — several, `lte` included, as **class default methods**,
which this compiler could not parse at all until divergence 13 — and
`dev/harness/bplan.py`'s `_PRELUDE_JETS` binds them
against the *compiled laws* (`register_prelude_jets` looks each name up in
the compiled dict) as a speed optimisation, not as a semantics the native
lane is missing. The same is true of the three text items themselves, which
is what divergence 12 above corrects: they are compiled laws on the Python
lane too, and the fix was to build the same three values here rather than to
teach an evaluator three names.

**And the fold census was wrong about `use`.** This paragraph used to say that
closing the text gap alone would not move
`x0k-ordering-suite::gls_conformance`, "because every `cells/*/gls/fold.gls`
also matches on `use`d constructors". Counted 2026-08-31: three of the five
folds — `prioritization`, `triage`, `world` — carry **no `use` at all**, and
`prioritization` is the one that suite compiles. Only `calendar` (4) and
`engagements/sci` (2) use a module set, and neither is a caller of that
suite.

**One of the nine has moved.** `x0k-ordering-suite::gls_conformance` compiles
`cells/prioritization/gls/fold.gls` through `gls_backend` as of 2026-08-31 —
the first caller off the Python lane, licensed by a byte comparison of the two
emissions over that file (identical, 68,601 bytes, modulo divergence 4) rather
than by an argument. The seed each lane builds from that identical text still
differs (51,576 bytes here against 35,240), which is the same unattributed
downstream difference `gls/demo/effect-step.gls` showed — and this measurement
localises it, because the compile's own output now provably matches on a corpus
with structure.

**Seven of the remaining eight `tools/gls` callers pass two specs**, a corpus module
plus a generated wrapper that `use`s it (`x0k-network`'s four conformance and
shadow-parity suites, `entry_sync`'s shadow oracle, `x0k-service-codegen`'s
binding check, `x0k-tangle`'s fold demo). The resolution gap that held all
seven is closed, and their suites run (below); what is left between them and
the native lane is the compiler gaps above, not activation.

### Every reader reads this tree (2026-09-25)

There is no clone. The Python bootstrap and its evaluator harness are in the
subset (`UPSTREAM`), divergences 1 and 2 carry a bootstrap commit each, and
every reader below resolves to this directory. `X0K_GALLOWGLASS` (`tools/gls`,
until divergence 35) and `SERVITOR_GALLOWGLASS` (servitor's Python host)
pointed a reader elsewhere, for a deliberate bisection; nothing in the
repository set either, and the differ called such a run OFF-RECORD.

| reader | what it takes from this tree |
|---|---|
| ~~repo-root `tools/gls locate`, and `check`'s located refusal~~ | the last bootstrap compiles; self-hosted since divergence 35 |
| `tools/gls check`, `locate`, `eval`, `serve` and `seed`, `tools/cell-seed`, `tools/seed-fast-loop.sh`, the calendar-core broken fixture, `x0k-daemon::cell_clock_chain` | `compiler/dist/Compiler.plan` and `prelude/src`, through `gls_backend --spec` — no bootstrap (seeds since 2026-10-03, `eval`/`serve` the same day) |
| `tools/check-gls-binding` | `tools/gls serve` |
| ~~`servitor/host/*.py`, `servitor/tests/*.py`, `servitor/tools/gate.sh`~~ | retired with the Python host, 2026-09-29 |
| ~~`x0k-plan-vm::differ`~~ | its oracle is reaver since 2026-09-26; no Python |
| servitor's located compile error (`eval_client.rs`) | the evaluator's own refusal (divergence 35); it no longer calls `tools/gls` |
| the ten vector and shadow-parity suites (a pair per protocol-core domain), and `x0k-tangle`'s fold demo | `tools/gls serve` / `eval` |
| ~~`x0k-ordering-suite::gls_conformance`~~ | moved to `gls_backend` 2026-08-31 |

**The retirement.** The two gitignored clones went together:
`vendor/gallowglass` (the repo-root `tools/vendor.sh`, at this base with no
divergence at all) and `substrate/cells/servitor/vendor/gallowglass` (the
servitor `tools/vendor.sh`, at `3be1e1cc` plus
`cps-combined-applied.patch`, which mirrored divergences 1–2 only). With them
went both scripts, both `vendor.lock`s, the combined patch, the servitor
`vendor-check.sh`, and `tools/spawn-lane`'s two vendoring steps. This section
used to say they would retire when `tools/gls` compiled natively. They
retired first, because the lane they served moved here instead: the tracked
bootstrap is the servitor clone's compiler to the byte (`codegen.py` is
identical, and all 27 modules under `substrate/crates/platform/gls` emit the
same Plan Assembler through either), so nothing that read a clone had to
change behaviour to read this.

### The dark callers run

This section once counted twelve suites whose Gallowglass arm guarded on a
clone and returned through a `println!` that `cargo test` captures. Three
had moved on by 2026-09-25 (the reconciler pair walks up to its root; the
effect-step demo compiles natively). The other nine, and the clock chain
beside them, were still dark, and for two reasons rather than one: the guard
named a clone most checkouts lacked, and since the 2026-09-05 relayout
`CARGO_MANIFEST_DIR.parent()` does not reach the checkout root at all (a crate
sits under `substrate/crates/<area>/`), so `tools/gls` and the
`gls/protocol/*.gls` bodies were addressed one directory short even where the
clone existed. Every one now walks up to the directory holding `tools/gls`,
reads its body from `substrate/crates/platform/gls/`, and has no skip:

| test file | owning doc |
|---|---|
| `x0k-network/tests/admission_vectors.rs` | `implementation/trust-mesh/admission.md` |
| `x0k-network/tests/admission_shadow_parity.rs` | `implementation/sync/shadow-parity.md` |
| `x0k-network/tests/session_lifecycle_vectors.rs` | `implementation/sync/session-lifecycle.md` |
| `x0k-network/tests/session_lifecycle_shadow_parity.rs` | `implementation/sync/shadow-parity.md` |
| `x0k-meadowcap/tests/auth_fold_vectors.rs` | `implementation/sync/auth-fold.md` |
| `x0k-meadowcap/tests/auth_fold_shadow_parity.rs` | `implementation/sync/shadow-parity.md` |
| `x0k-entry-types/tests/entry_kernel_vectors.rs` | `implementation/entry-spine/entry-kernel.md` |
| `x0k-entry-types/tests/entry_kernel_shadow_parity.rs` | `implementation/sync/shadow-parity.md` |
| `x0k-tangle/tests/gls_fold_demo.rs` | `implementation/gallowglass/fold.md` |
| `x0k-daemon/tests/cell_clock_chain.rs` | `implementation/malleable-runtime/cell-clock-chain.md` |

**Measured, 2026-09-25, on this tree.** `tools/conformance --cross-check`:
all five domains GREEN on both evaluation lanes, the Rust VM and the Python
`bevaluate`, `CROSS-CHECK GREEN` — so the four domains whose Gallowglass arm
had been dark (entry-kernel, auth-fold, admission, session-lifecycle) agree
with their Rust bodies position for position, and no divergence turned up.
`tools/shadow-parity`: all five GREEN against the captured live traffic.
`x0k-tangle`'s fold demo (1 passed) and `x0k-daemon`'s clock chain (2
passed, its cell seeded through `tools/gls seed` then and `gls_backend seed
--spec` since 2026-10-03) run rather than skip.

On the one caller corpus that cleared every gap even before divergences 8–10
— `gls/demo/effect-step.gls`, whose only external is `Core.PLAN` and which is
compiled alone — **the two compilers agree byte-for-byte**: normalise divergence 4's law-name quoting in
the Python emitter's output and the two texts are identical. The seed built
from that text is still not the Python lane's (1216 bytes against 1064,
different pin id), and since the compile's own output matches, that
difference is downstream of the compile — in how the value is built, not in
what was compiled. It is unattributed, and it is why even that caller was
left alone.

## The seed and its provenance

`compiler/dist/Compiler.plan` is the bootstrap PLAN image — the compiler
compiled, so that a checkout with no Python can compile anything at all. It is
tracked (the repo-wide `**/dist/` ignore carries an explicit exception for it)
because without it the tree is inert.

`compiler/dist/MANIFEST.json` names the source it was built from, and here the
two agree exactly:

| | MANIFEST.json says | measured |
|---|---|---|
| `compiler/src/Compiler.gls` size | 571411 | 571411 |
| `compiler/src/Compiler.gls` blake3 | `7fd089b0a97add4f476f2755777ed592484f9e06f87de13bff17de0df17fa37c` | same |
| `compiler/dist/Compiler.plan` size | 1264032 | 1264032 |
| `compiler/dist/Compiler.plan` blake3 | `e9eb408ed856b41dc655606f91ef5a66574189d79482441f5f9399bbca137fab` | same |
| `#bind` count | — | 788 |

**This seed is ours, not upstream's.** Upstream v1.0.0 shipped a 1,184,734-byte
image (blake3 `e6ca2627…`) that `bootstrap/codegen.py` built from its own
514,178-byte `Compiler.gls`. The divergence commits edit that source, so from
the first of them upstream's image stopped being an image of the source beside
it, and MANIFEST.json's `compiler_source.blake3` stopped matching the file
next to it. that stale window closed on 2026-08-30, and the seed above was rebuilt
twice on 2026-08-31 the same way: `tools/build-self-host.sh` — reaver's
`plan-assembler`, with no Python anywhere in the path. It was rebuilt once
more on 2026-09-26 for divergence 14, on the Rust PLAN VM rather than reaver
(below), and again the same day for divergences 15–18. The lexical-capture fix
(divergence 19) was rebuilt and fixed-point verified on 2026-09-28. 798 binds rather than
upstream's 726, because the divergence commits add seventy-two top-level
helpers; `x0k-plan-vm`'s `assembler::gate::g1_compiler_plan_loads_whole` pins
that count.

**A rebuild takes two generations whenever a divergence commit changes the
emitter,** because the seed is Plan Assembler *text* and the text is written by
the emitter of whichever seed produced it — so the first generation carries the
fixed emitter while still spelling its own laws the old way. Divergence 4 (law
names as bare nats) was such a change; divergences 6 and 7 are not, so their
first generation is already correct and the second is only the fixed-point
check. Every generation measured so far:

| generation | built by | bytes | brought in |
|---|---|---|---|
| — | the Python bootstrap, upstream v1.0.0 | 1184734 | the base |
| 1 | the previous seed, old emitter | 1204839 | divergences 1–3, quoted law names |
| 2 | generation 1 | 1175853 | divergence 4 — bare law names |
| 3 | generation 2 | byte-identical to generation 2 | fixed point |
| 4 | generation 2 | 1176709 | divergence 6 — the ASCII bind arrow |
| 5 | generation 4 | 1179022 | divergence 7 — the wildcard binder |
| 6 | generation 5 | byte-identical to generation 5 | fixed point |
| 7 | generation 5 | 1228254 | divergences 8–11 |
| 8 | generation 7 | byte-identical to generation 7 | fixed point |
| 9 | generation 7 | 1232049 | the fix round: the import-ambiguity marker and the seven remaining fail-open terminals |
| 10 | generation 9 | byte-identical to generation 9 | fixed point |
| 11 | generation 9 | 1237378 | divergences 12–13 — the text primitives and the class head |
| 12 | generation 11 | byte-identical to generation 11 | fixed point |
| 13 | generation 11, on the Rust VM | 1264032 | divergence 14 — the codegen name scans |
| 14 | generation 13, on the Rust VM | byte-identical to generation 13 | fixed point |
| 15 | generation 13, on the Rust VM | 1281476 | divergences 15–18 — the BPLAN table, text escapes, foreign constructors, top-level binders |
| 16 | generation 15, on the Rust VM | byte-identical to generation 15 | fixed point |
| 17 | generation 15, on the Rust VM | 1283353 | divergence 19 — recursive lexical captures; **this is the shipped seed** |
| 18 | generation 17, on the Rust VM | byte-identical to generation 17 | fixed point |

The fixed-point check is the last row of each run: `tools/build-self-host.sh
compiler/src/Compiler.gls` against the shipped seed reproduces the shipped seed
exactly. Rows 1–9 are earlier generations' measurements, carried forward from
the commits that made them; rows 11 and 12 are this unit's. Neither divergence
12 nor 13 touches the emitter, so generation 11 was already correct and
generation 12 is only the fixed-point check — the shape divergences 6 and 7
had. Both ran 41 minutes on arca. The 28,986-byte drop at generation 2 is precisely two quote characters
times the 14,493 laws in the image. Each generation is ~40 minutes of reaver;
generations 7 through 10 were 41, 41, 42 and 42 minutes on arca.

Generations 13 and 14 ran on the Rust PLAN VM instead of reaver, through
`x0k-plan-vm`'s `selfhost::compile` — `Compiler_main` applied to the source,
which is the pure function `main_reaver` wraps in stdin and stdout, with the
compiler jets armed (`jets.rs`; they are held byte-identical to the
interpreter by their own gate). `selfhost::stage_b` holds the Rust lane to reaver's bytes on a
fixture, and a fixed point needs only one evaluator. Neither
generation touched the emitter, so 13 was already correct and 14 is the
check. Generation 13 — the old compiler — took 5,206 s; generation 14, the
new one compiling the same source, 1,279 s. Both on arca under load.

Generations 15 and 16 ran the same way, through `gls_backend compile --spec
Compiler=compiler/src/Compiler.gls` with `X0K_GLS_SEED` naming the previous
generation and the cog cache off — the same `lex … emit_program` pipeline
`Compiler_main` is, under the module name it hardcodes. None of divergences
15–18 changes the emitter, and `Compiler.gls` has no text literal, no `use`
and no top-level binder a reference reaches, so generation 15 was already
correct and 16 is the check: 1,146 s and about 960 s on arca under load
(≈21 on 32 cores). A third generation was not run, and does not need to be:
generation 16 is generation 15's compiler applied to the source, and since
the two are byte-identical, generation 15's compiler applied to it again is
the same pure computation on the same bytes. The process running generation
16 wrote its output and then died of SIGSEGV in teardown, after the digest
was printed; the bytes are complete (they load, 798 binds, and every
`x0k-plan-vm` gate passes on them), and the crash is recorded here because it
is the evaluator's, not the compiler's, and nobody has chased it. Generation
15 differs from generation 13 in exactly the binds 15–18 edit or add, and
in nothing else (compared bind by bind): eight changed — the BPLAN table,
`lex_one` and the two text scanners, `parse_match_arm_pe` and
`arm_con_upper_pe`, `cg_resolve_global_val`, `compile_program` — and the ten
new helpers.

The source row had drifted before this rebuild, harmlessly. Relayout stage 4
(`a9c353d148f1`, 2026-09-06) moved the file and rewrote two path mentions in
its comments, the pre-relayout path of this file to `third-party/gallowglass/FORK.md`,
24 bytes, without refreshing MANIFEST.json, so the manifest said 561,583 bytes
of a 561,607-byte file. Comments never reach the seed: generation 13 differs
from generation 11 in exactly the binds divergence 14 edits or adds.

Each fixed point also settles a question the fail-closed terminals raise
about themselves: **the compiler accepts its own source.** Generation 10 is
generation 9 compiling `Compiler.gls`, and the only `__glserr__` bytes in it
are four `#bind` NAMES — `Compiler_nn___glserr__` and its three companions,
the constants the machinery is built from. Not one marker *reference*: no unbound
name, no byte the lexer could not read, no production that could not consume
its token, in 554,666 bytes of the largest Gallowglass source there is. (That
those three names exist is also why `selfhost::refuse_marked` requires the
marker to start a symbol rather than merely to appear.)

The `#bind` count stayed 733 across 6 and 7: both were new arms inside existing
functions, not new top-level helpers. Divergences 8–11 add thirty-nine
helpers and take it to **772** — the `use` marker, the import pass on both
the resolver and the codegen side (with the ambiguity marker that keeps the
two halves agreeing), the dotted-suffix lookup, and one reserved name per
fail-closed terminal, of which there are twelve. Divergences 12–13 add eleven
more and take it to **783**: nine for the text primitives (five name nats and
the four builders that shape the three values) and two for the class head —
the brace-counting member scan and the head parser a superclass constraint is
now read in front of. Divergence 14 adds six and removes one, taking it to **788**: the
short-tail test and the scan it drives, the three laws of the one-walk name
collector and the candidate filter it feeds, less the pairwise filter it
replaces. Divergences 15–18 add ten and take it to **798**: none for 15 (its
twelve intrinsic rows are literals), six lexer escape helpers for 16, the
foreign constructor table and the module-set entry for 17, and the tag strip
and the top-level-binder resolver for 18. `x0k-plan-vm`'s
`assembler::gate::g1_compiler_plan_loads_whole` is the assertion, and it is a
count that must not move without a divergence commit that explains it.

**Why a stale seed is worse than a stale artifact.** `compile_cogs` loads this
file and compiles servitor's cog sources *with it directly* — `compiler_environment`
is `load_module(Compiler.plan)` and every cog goes through
`compile_module(&that_env, …)`. It does not first compile `Compiler.gls` and
run the result. So the seed IS the compiler servitor's cogs are built by: a
seed built from unpatched source silently compiles every cog with the
unpatched compiler, whatever the `.gls` beside it says. That is why rebuilding
it was the blocking step for the whole cog-pin lineage, and not a tidying job.

## Pin lineage — settled: the two lanes compile the same program

**Refreshed once more for divergences 12–13 (2026-08-31, later the same day),
and this one is smaller still.** `--verify` failed on exactly one file —
`kernel/COGS-MANIFEST.json`, whose `gallowglass.compiler_plan` records the seed's
own hash and size — so `--refresh-pins` was run and the diff is those two
lines and nothing else: all eight `*.dump.json` came back **byte-identical**.
That is what the two divergences predict. None of the five cog sources declares
`external mod Core.Text.Prim` and none declares a `class`, so neither
divergence has anything to change in them; the pins move only because the
manifest names the compiler that made them. `CACHE_FORMAT_EPOCH` stays 1 for
the same reason as before, and the reason is worth restating because the seed
DID change: the epoch stands for what a cache key cannot see — the dump codec's
output, the cache's file layout, a jet's semantics, the evaluator's result for
an unchanged source — and none of those moved. The seed itself IS in the cache
key, so no entry compiled by the old seed can be served for the new one.

**Refreshed on 2026-08-31, and this time the measurement is trivial.**
Divergences 8–11 changed the compiler, so the pins were recompiled through
`tools/compile-cogs.sh --refresh-pins` against the new seed. All eight
`*.dump.json` came back **byte-identical**; the only line that moved in
`kernel/COGS-MANIFEST.json` is the compiler seed's own hash and size. That is
the whole diff, and `--verify` is green after it. None of the five cog sources
contains a `use`, a partially-qualified name, or anything the fail-closed
terminals reach — `Core.PLAN.inc` is the only dotted name in any of them —
so there was nothing for the new resolution to change. `CACHE_FORMAT_EPOCH`
is **not** bumped: the dump codec, the cache layout, the jets and the
evaluator are all untouched, and the seed is already part of the cache key,
so no entry compiled by the old code can be served to the new.

The eight `servitor/kernel`/`orchestrator` `*.dump.json` pins and
`COGS-MANIFEST.json` were produced by the Python bootstrap under the CPS
patches, and they are not byte-reproducible from this seed. The seat's
standing decision (2026-08-30) held them where they were until someone
settled whether the residue is semantics-preserving. It is. The pins are now
written by the native path, and this is the measurement that licensed the
refresh.

**The experiment.** Both lanes were pointed at the *same* eight
`(source, module, entry)` triples — the files on disk, not the vintage the
old pins were cut from. The Python lane is
`x0k-plan-vm/oracle/plan_oracle.py`'s `compile_dump`, running the bootstrap
compiler out of the gitignored `servitor/vendor/gallowglass` clone under
`effect-handler-cps` + `cps-tail-pure-wrap`. The native lane is
`servitor/tools/compile-cogs.sh` — `x0k_plan_vm::selfhost::compile_module`
against `compiler/dist/Compiler.plan`, this tree's seed. Both emit full-dump
JSON, but the lanes key sharing differently — the native dumper's `seen` map
is content-keyed, the Python lane's was address-keyed — so the raw dumps
differ in `r` back-reference structure. The census unfolds back-references
before comparing; "node for node" below is post-unfolding, and the checker
itself was not kept in the tree (the counts are testimony, re-derivable only
by rebuilding both lanes).

**Every difference falls in one of two classes, and no third class exists.**
Walking the two dumps in lockstep under the evaluator's own decoding rules
(`x0k-plan-vm/src/eval.rs`, `Work::Judge` and `Work::Kal`) turns up no
difference of arity, of law name, of nat payload, of law count, of effect
op tag, or of tree shape. What it turns up is:

| | class | sites |
|---|---|---|
| 1 | a Pin operand in law-body position spelled `(0 x)` by the native lane where Python spells a bare `x` | 911 |
| 2 | de Bruijn slot numbers inside CPS-generated laws | 216, in 5 of the 8 cogs |

**Class 1 is not a difference at all.** `Work::Kal` reads `(0 x)` as *quote:
the value `x`*, and reads any body node that is neither a nat nor an
application headed by `0` as itself. Every one of the 911 sites quotes a
`Pin`, which is exactly such a node — so both spellings evaluate to the same
value by the same two lines of the evaluator. The native lane is the
explicit one; Python leans on the fall-through.

**Class 2 is a per-law parameter permutation, applied at the binder and at
every call site together.** The two halves of this fork — `bootstrap/
codegen.py` and its `Compiler.gls` port — capture a CPS closure's
environment in opposite orders. That shows up as a law whose body reads
slot 2 where the other reads slot 1, *and* as callers that hand that law its
arguments in the matching opposite order. A checker that derives each paired
law's permutation from its body and then **requires** every application of
that law to reorder its arguments by that same permutation (rather than
normalising the difference away) reports **zero divergences for six of the
eight cogs**: `express_conc_drive`, `drive_persistent_root`, `fanout`,
`fanout_ab`, `fanout_hetero`, `eval_reduce`. For `turn` and
`build_then_express` the derivation is underdetermined — a parameter no body
position ever reads leaves its own image unconstrained, so the checker has
to guess it — and the residue there is still slot-class and nothing else.

**The behaviour is checked, not inferred.** `servitor/goldens/` holds
journals minted on 2026-07-18/21, long before this seed existed, from cogs
the Python lane compiled. Against the native-compiled cogs,
`cog_golden check` replays `Strategies.fanout_ab` **bit-exact** (7 entries)
and re-mints it byte-identically, and reproduces all 15 entries of
`Servitor.Expression.build_then_express` with an identical hash chain —
which is to say the two compilations are indistinguishable on recorded
input for the two goldened cogs — and `build_then_express` is one of the two
laws the structural checker could not close. The other, `turn`, **has a
golden as of 2026-08-30**: `Servitor.Kernel.turn` under a scripted oracle
(a tool call, then a text reply), nine entries, replayed bit-exact and
re-minted byte-identically by `cog_golden check`. Both laws the structural
checker could not close are now closed behaviourally. The five class-2
cogs are not enumerated here for the same reason the checker is not in the
tree. The serve and lib suites read the same both ways: 314/0 and 528/0 on
the Python-compiled cogs, 314/0 and 528/0 on the native-compiled ones.

**The standing check that outlives this census is the reaver tripwire, and
it is loud.** The `rust-shadow` eval backend used to hold this position: it
replayed every drive's effect boundary against the Python-compiled lane
inside `eval_client.rs`, best-effort, and **downgraded to `Skipped` when
the replay lane was unavailable** — which, on every node without the
gitignored clone, it was. A check that reports "I did not run" in the same
green as "I ran and agreed" is not a check, so it was retired on
2026-08-30 along with the whole Python eval lane; `SERVITOR_EVAL_BACKEND`
now refuses `python`, `shadow` and `rust-shadow` by name rather than
resolving them to something else.

Its successor is `substrate/crates/platform/x0k-cog-tools/src/bin/reaver_tripwire.rs`
(`corpora/x0k/implementation/servitor/reaver-tripwire.md`), and it adjudicates against **reaver**
— the reference evaluator this document already treats as the ruling
oracle, held as a bundle in `third-party/vendor-snapshots/`, pinned in the
flake and built as `.#reaver-plan-assembler`. It compiles a cog with the tracked seed,
transcribes `vm_server`'s `start`/`resume` as a chain of Plan Assembler
bindings over a golden's recorded answers, and asks reaver at every
recorded boundary which constructor the drive is, its arity, the effect
tag, and the argument — then the final value, hashed the way the journal
hashes it. The probes are BPLAN (`Hd`, `Sz`, `Init`, `Last`), not
Gallowglass, so the check does not lean on our own eliminator codegen for
the answers it exists to adjudicate. Measured on the `turn` golden:
**19 answers, 0 divergent.**

**The loud-failure contract, which is the whole difference from the
oracle it replaces.** There is one error constructor in that file. It says
`CANNOT RUN and is therefore FAILING, not skipping`, it carries
`nix build .#reaver-plan-assembler`, and it covers every way the check can
fail to reach a verdict: reaver absent from `--reaver`,
`REAVER_PLAN_ASSEMBLER` and `PATH`; `boot.plan` missing beside it;
`plan-assembler` exiting non-zero; an answer the parse cannot locate; and
an answer this crate's reader cannot re-read (reaver escapes a
non-printable nat as a string literal, and refusing to compare beats
inventing a divergence). A divergence is an `obs.tripwire` event naming the
scenario, the boundary and both answers, and a non-zero exit. Both
behaviours were demonstrated when it landed: absent reaver exits 1 with
`eval.reaver.unavailable` at ERROR, and a wrong entry argument fires three
`obs.tripwire` events and exits 1.

It is a **standing check, not a gate step**, because reaver is a GHC
package the flake deliberately keeps out of the default dev shell — a gate
step could only red every run on a node that has not built it, or degrade
to a skip, and the skip is the retired oracle by name. What the gate keeps
is what it can honestly check without reaver: that the binary compiles, and
that every `goldens/` directory is either carried by the corpus or has a
written reason it is not.

Its cadence is the existing standing-gate ritual:
`proof/specs/scenarios/standing_gate.md` runs `tools/reaver-tripwire` whenever it
runs `tools/standing-gate`. The wrapper first provisions the pinned evaluator
with `nix build .#reaver-plan-assembler`, then runs the tripwire; agreement,
divergence, and CANNOT-RUN therefore land in the same x0k-spec-runner checkpoint
output, retained run record, and attribution epilogue as the standing-gate
verdict. This reuses the check's existing recurring caller rather than adding
a second scheduler, and preserves the tripwire's exit `1` and build
instructions without translating them into a skip.

**A confound worth naming.** Three of the old pins — the
`Servitor.Expression` ones — were *stale*, not merely differently compiled:
their `source_hash` is `bc169662…` while `orchestrator/expression.gls` on
disk hashes `c8cfe18d…`, because the walker's op collapse (`gstep` replacing
the four role ops) landed after they were cut. Comparing a pin against a
fresh native compile therefore measured a source change as well as a
compiler difference, and that is where the "op tag 15 → 12" residue in the
round-3/4 census came from. It is not a compiler disagreement: recompiled
from the current source, the two lanes agree on every op tag. The runtime
consequence is that `vm_server` had been failing those three pins' hash
check and compiling `expression.gls` through the Python sidecar on every
drive.

**The depth ceiling.** `MAX_CODEC_DEPTH` moved 512 → 1024 in the same
commit as the refresh. Native compilation goes source → Plan Assembler
*text* → parse, and the reader spells a constructor application one level
deeper than the in-memory graph the Python lane dumped, so
`build_then_express` reaches depth 517 where its old pin sat at 491. The
guard is hostile-input hardening; 1024 is twice the measured worst case,
which keeps it doing its job while admitting our own output. The reasoning
lives beside the constant in
`corpora/x0k/implementation/plan-vm/codec.md`.

## Divergence 4 — bare-nat law names: staled artifacts

`tests/compiler/golden/path_b_{curated,mixed}.pla` and
`tests/compiler/test_emit.py` are Path-B (GLS-emitter) output with quoted
law names; the emitter change stales them in-tree, and they are unrunnable
here (`bootstrap/`/`dev/` are outside the subset). Regenerate when the
Python lane mirrors the fix (`emit_pla.py::_emit_law`), together with
upstream's `TestPhaseG3ByteIdentity`. `spec/07-seed-format.md` examples
still spell names quoted.

## Rung 1′ — the next divergence commit: rows the compiler believes

Recorded here rather than done here, so that the next author picks up a stated
target instead of rediscovering it.

Servitor's cogs now declare an effect row on every top-level binding
(`docs/agent/gallowglass-authoring.md`, `tools/gls-rows-lint`). Measured on
this base, **not one of those rows is checked**: `bootstrap/typecheck.py:453-460`
unifies a computation type against a plain type by discarding the row —
"Effects in non-handle positions are not enforced in the bootstrap" — so a
closed `{Oracle}` on a provably pure binding type-checks clean, while changing
the same binding's result type is rejected at once. The self-hosted compiler
never looks at all: `parse_let_decl` throws the annotation away through
`tok_skip_to_equal`. So the row is a legible claim that nothing forces the
author to keep true, which is one rung below what the design is for.

**Rung 1′** closes it from the compiler side rather than the checker's: with a
declared row, require `pure` on every tail value of a binding whose row is
non-empty, and treat calls to such a binding as computations for the
sibling-arm rule — replacing the syntactic leaf classifier that divergence 2
patched. The row stops being decoration and starts driving CPS classification,
which is the same information the classifier is guessing at today. It is one
commit on this tree, and it is the first divergence that would make a row
false-able rather than merely writable.

Two prerequisites the same author will hit immediately, both pre-existing and
both in the Python lane: `pure` is bound for resolution
(`bootstrap/scope.py:203-205`) but has no type in `_init_builtins`, so every
effectful cog dies at its first `pure` before any row is reached; and `eff`
operation signatures are typed with unqualified type names, so four of
servitor's five cogs then die on "cannot unify 'OResp' with
'Servitor.Kernel.OResp'". Neither is caused by rows and neither is fixed by
rung 1′, but nothing downstream of the typechecker is measurable until they
are.


## Recursive closures preserve lexical bindings

A nested `fix` captures the same outer bindings as a lambda. Both compiler
lanes collect those bindings, give the lifted law leading capture parameters,
and apply the law to the captured values at its creation site. Inside that
law, the source self-name denotes the law already applied to those parameters:
recursion must retain the environment, including when self escapes through
a callback. An ordinary lambda binds that closed self-value around the body,
so existing lambda lifting handles subsequent nested scopes. Closed fixes
retain their existing user-visible arity.

`test_nested_fix_preserves_lexical_captures_and_closed_self` in the bootstrap
suite and the corresponding native VM test exercise distinct captured values,
several recursive turns, the enclosing function's recursion, argument
shadowing, passing recursion through a nested lambda, and effect resumption. The original
compilers reject the first captured value as unbound. Servitor's recursive
comparison of frozen handoff payloads supplies the integration witness.

## A match binds a constructor wider than two fields

The self-hosted app handler knew one field and two. A third binder was
dropped, so `| Compare left right next → next` failed as `unbound name
next`, and authors nested `Pair`s instead. An n-field value is
`App(App(… App(tag, f1) …), fn)`, and Elim's App branch hands the handler
the value less its last field and that last field. When the widest field arm
has more than two fields, the handler binds both under names no identifier
can spell (`%f<n>`, `%a<n>`) and matches the shorter value again: every field
arm one field shorter, its dropped binder let-bound to the last field. That
re-match is an ordinary match, so it reduces again until the binary handler
takes over. A one-field arm becomes a nullary arm on the bare tag, which is
what the shorter value is (and that bare tag is then dispatched by the
nat dispatch, whose tag gaps divergence 32 repairs). A named catch-all would
be the whole scrutinee, rebuilt as `%f<n> %a<n>`; since divergence 24 no
named catch-all reaches a handler, because the match binds the scrutinee
once in front of it (`let %s = scrutinee in …`) and the handlers see an
unnamed one.

The Python bootstrap still refuses the match (`constructors with arity > 2
not yet supported`); since `tools/gls check` asks the self-hosted compiler,
the bootstrap only locates errors, and the refusal is its own. The native
test `a_wide_constructor_binds_every_field` covers the first, middle and last
field, every arity in one match, a captured parameter and a wide match inside
a wide arm. The shape this section once listed as still wrong — a value
WIDER than every field arm of a match (a three-field value against two-field
arms and `_`), which reached the binary handler's inner tag dispatch as an
application, not a tag — is divergence 23, and a named catch-all in a
constructor match is divergence 24. A one-field value of a match with a
three-field arm whose one-field siblings' tags are not consecutive answered a
neighbour's arm until divergence 32.

## A catch-all answers a one-field value beside wider arms

In a match whose field arms have two fields, a one-field value reaches the
binary handler with its bare tag as `outer_fun`. Elim sends it to the z slot
(tag 0) or the m slot (tag > 0), and with no arm for its constructor both
slots answered a constant 0, whatever the catch-all said. `match f { |
DLast a s → 1 | _ → 7 }` on `DRefused "x"` was 0. Both compilers now compile
the catch-all into those slots (a constant over `pred` in the m slot), and a
named one would be bound to `outer_fun outer_arg`, the whole scrutinee. Where the
match has no catch-all, the slots are unchanged.

This changes compiled output wherever such a match has a catch-all whose
value is not 0, and so moves the addresses of cogs that contain one (about
300 matches in shipped `.gls`, nearly all `JSeqCons` walks over `Json`, which
only a malformed value reaches with one field). The bootstrap tests
`test_binary_arm_wild_answers_one_field_value_in_{m,z}_slot` and
`test_binary_arm_wild_keeps_its_captures_and_other_arms`, and the native
`a_catch_all_answers_a_one_field_value_beside_wider_arms`, pin it.

## A mutual member called from a field arm reads its group's row

A member of a mutually recursive group reaches a sibling through the group's
shared row, which its law holds at slot 1 and which every law lifted out of
it captures as `__shared__` (`cg_mutual_ref_bapp` looks the name up, and
falls back to slot 1 when it is not a local). The app handler of a
constructor match dropped `__shared__` from its captures (`cg_drop_shared`),
to stay byte-identical with the bootstrap, whose `_build_field_arm_law`
collects captures with the purely syntactic `_collect_all_names`. So a
sibling called from a field arm or a catch-all read slot 1 of the handler's
own frame, a capture or the handler itself: `ping 2 (TwoA 3 4)` answered an
application, not 5. Both compilers now capture it (`cg_drop_shared` is gone;
the bootstrap's `_add_shared_if_mutual` applies `_collect_free`'s rule). No
shipped body outside the test fixtures has the shape (an audit of every
tracked `.gls`, strings and comments stripped, found none), so none answered
wrong. Tests: native `a_mutual_member_answers_from_a_field_arm`, bootstrap
`test_mutual_member_called_from_*`.

## A value wider than every field arm takes the catch-all

A handler dispatches on the tag it expects to find: `outer_fun` when the
widest arm has one field, the inner tag of `outer_fun` when it has two, and
the wide handler reduces to the second. A value with more fields than the
widest arm arrives there with an application where the tag should be, and
that dispatch's App slot was the identity, so the match answered the
application: a three-field value against two-field arms and `_` was garbage,
and so was a two-field value against several one-field arms. The App slot of
those dispatches is now the catch-all (`cg_wider_value_app`, a
`cg_build_wild_app_handler` over it; `cg_build_app_nat_dispatch` is the
tag chain with that slot as a parameter). A match with no catch-all is
unchanged. A single one-field arm with a catch-all already had it. In
shipped bodies, the matches with the shape are ten `Json` matches with
several one-field arms and `_` (sci fold 5, audience 2, kv-card,
claim-inference, doc-author fold), which a bare `JPair`/`JSeqCons` sequence
cell reaches only when handed one instead of a `Json` value. Tests: native
`a_wider_value_takes_the_catch_all`, bootstrap
`test_a_wider_value_takes_the_catch_all`.

## A named catch-all binds the scrutinee

`| other → …` in a constructor match was refused by both compilers as an
unbound name. Both now compile the match as `let %s = scrutinee in match %s {
… | _ → let other = %s in … }` (`cg_unname_catch_all` /
`_unname_catch_all`): the handlers only see an unnamed catch-all, and the
scrutinee is evaluated once. `%s` carries a `%`, which no identifier can.
Tests: native `a_named_catch_all_binds_the_scrutinee`, bootstrap
`test_a_named_catch_all_binds_the_scrutinee`.

## A constrained instance is refused by name

`instance Eq a => Eq Option { … }` needs the context's dictionary as a
parameter of each method. This compiler resolves a dictionary from a type key
read off a call's first argument and has no way to pass one, so the parser
read the context's variable as the instance's type and the rest as members,
and upstream's `Core.Option`, `Core.List`, `Core.Pair` and `Core.Result`
failed as `unbound name ``. The parser now refuses the instance by name
(`__glserr__.unsupported.constrained_instance`, which `refuse_marked` reports
as "does not implement a constrained instance") and skips its body.
Implementing it means dictionary-passing instances; nothing in this tree
needs one, and `tools/gls check` leaves the one demo that uses
`Core.Option` (`demo/prelude-import.gls`) out of its default tree. Test:
native `a_constrained_instance_is_refused_by_name`.

The seed for 22–25 is two generations from the divergence-21 seed: that
seed compiling the 22–24 source gave a compiler of 1,297,188 bytes (1,641 s,
42 GB peak); that compiler compiling this source gave the seed, 1,312,636
bytes and 809 binds (1,701 s); the seed compiling the same source reproduces
it byte for byte (1,705 s). The two later generations ran under a trial
build with jets for the lexer's `bit_or`, `div_nat` and `mod_nat`, which
jets never change the bytes of; it peaked at 87 GB and is not in the tree
(the seam's memo table kept every normalized argument alive).

## The lexer packs bytes with add

The lexer builds each identifier and text literal a byte at a time,
`acc` plus the new byte shifted above every byte already in it. It
combined the two with `bit_or`, which takes one step per bit of the wider
operand, so an L-byte token cost O(L^2) steps: 57% of the steps of a
large generated module's compile, and most of the lexing of this
compiler's own source. The bits are disjoint, so `add` gives the same
value in one primitive step; the E2 three-byte operator read does the same.
`bit_or` itself is unchanged. A 34 KB prefix of `servitor-surface.gls`
compiles in 13 s where it took 50 s. The seed is one generation from the
divergence-25 seed (1,312,588 bytes, 809 binds; 1,195 s, 42 GB peak under
the old lexer); it reproduces itself byte for byte (1,354 s), and so does
the compiler that produces (1,088 s, 18 GB peak, under the memo table's
scaled sweep interval in `x0k:implementation/plan-vm/machine`, without
which the new lexer's generation peaked at 98 GB).

## The constructor table prepends

Codegen's constructor table (`contab`) took each constructor with
`assoc_insert`, a cons over `assoc_remove` of the whole table. The remove
is lazy, so every later lookup walked one pending filter per constructor
already entered: O(n^2) in a module's constructors, and 95% of the steps
of a 143 KB prefix of the generated `servitor-surface.gls` (29 M
`assoc_remove` cells). Every reader of the table (`assoc_lookup`,
`cg_contab_lookup_by_short`) answers the first entry its predicate
accepts, so `contab_insert` now prepends and a newer entry shadows an
older one exactly as the removal did. The short-name fallback compares
each key's short tail with `cg_short_tail_is` (one comparison and one
length) where it walked every byte of every key, and answers a dotted
name, which no short tail can equal, without a scan. Output is byte for
byte unchanged. That prefix compiles in 197 s where it took 566 s (and
2.9 GB peak where it took 15 GB); the whole of `servitor-surface.gls`
compiles cold in 2,176 s at 14.5 GB peak, where it ran past 45 minutes
and 60 GB. The seed is one generation from the divergence-26 seed
(1,313,103 bytes, 810 binds; 1,178 s, 19 GB); it reproduces itself byte
for byte (1,049 s, 18 GB).

## The globals and the dependency graph are indexed

Codegen's global environment was an association list, newest binding
first, and every reference to a global walked it: `cenv_global_lookup`
to find a name, and for a bare name the short-tail fallback scanned it
again comparing each key's tail. On the whole of `servitor-surface.gls`
that was 37 M `assoc_lookup` cells and 9 M short-tail comparisons, about
a third of the decode phase. The environment is now `Globals`: the same
list, which the source-order scans (`cg_find_first_fq_for_val`, the
dotted-suffix fallback) still read, and two `NameMap`s over the same
bindings — by name, and by short tail. A `NameMap` is a binary trie on
the key mod 4093, twelve levels deep, with `assoc_insert` buckets at the
bottom, so a lookup costs the same at any module size. A short tail's
bucket holds its bindings newest first, the order the list holds them
in, so its head is the scan's first match.

The dependency graph asked, for every binding's body, which of the
module's bindings it names by testing every binding against the body's
name list: bindings times names, per binding. It now indexes the
bindings once, by name and by short tail, looks up each name the body
holds, and sorts the hits into binding order; the body's names are
collected without the membership test that deduplicated them.

Output is byte for byte unchanged (the surface and a 143 KB prefix of
it compile to the same assembler text under both seeds). With the
`byte_at` jet (`x0k:implementation/plan-vm/jets`), which reads the
lexer's source a byte in place where the law shifted all of it, the
whole of `servitor-surface.gls` compiles cold in 110 s at 6.5 GB peak,
where it took 2,176 s at 14.5 GB, and a compiler generation takes
114 s at 6.1 GB where it took 866 s at 18 GB. The seed is one generation
from the divergence-27 seed (1,324,652 bytes, 833 binds; 249 s, 6.2 GB);
it reproduces itself byte for byte (114 s, 6.1 GB).

## `()` is an atom

The bootstrap parses `()` as the unit value (`ExprUnit`) and compiles it
to 0; the self-hosted parser's atom production read `(` as the start of
a parenthesised expression and refused the `)` that followed. A `(`
followed at once by `)` is now `ENat 0`, the same value. The one default-
tree module that used it, `Protocol.EntryKernel` (its domain constants
take `()`), compiled only under the bootstrap until now; with it the
whole default tree — `servitor-surface.gls` included — checks cold in
120 s. The seed is one generation from the divergence-28 seed
(1,327,798 bytes, 833 binds; 100 s, 6.1 GB); it reproduces itself byte
for byte (109 s, 6.1 GB).

## A saturated primitive call is its gateway application

An external primitive (`Reaver.BPLAN.eq`, `Core.PLAN.inc`, …) is registered
as a pinned wrapper law whose body is its gateway application, `(#pin (#law
name (_0 a1 … aN) ((#pin g) (name a1 … aN))))` with g 66 (BPLAN) or 82
(RPLAN). Every call compiled to a call of that law, so each primitive cost a
law call around the gateway: applying the arguments, building the wrapper's
body and returning through its frame. A call in a law body with exactly the
wrapper's arity now compiles to the wrapper's body with the arguments in place
of its slots (`cg_inline_prim`, recognising the wrapper by its shape,
`cg_gateway_prim_of`): the same value, reduced without the law call. A partial
or wider call, a call at the top level, and a local that shadows a primitive's
name still take the wrapper.

On the Rust PLAN VM, `eq x 3` in a law body goes from 34 machine steps to 19,
and a law's calls fall by the primitives it makes. The rite validator's first
check of the shipped 96-node work loop is the measure the campaign cares about
(see `x0k:implementation/plan-vm/self-host`); its numbers are in the landing's
commit message. Codegen for constructor matches was measured against it and
left as it is: a match costs what its Elims cost (about 20–40 machine steps
each, most of them building the Elim spine in the law body), one per field
level, and the alternatives tried — one handler frame with lazy per-field
projections, and a generic `spread` law applying the arm to the fields — did
not beat the nested handlers once more than one field is read.

The seed is two generations from the divergence-29 seed, because the change
is to the emitter: generation 1 (that seed compiling this source) still calls
the wrappers in its own laws; generation 1 compiling the source gave this
seed (1,340,284 bytes, 836 binds), and this seed reproduces itself byte for
byte. Every pinned cog body that calls a primitive in a law body moves.

## Nested constructor patterns are refused instead of bound

The restricted parser's constructor fields carry binder names, not nested
patterns. A Pascal-leading identifier is a constructor pattern in the surface
language, so accepting it as a binder changes what the match tests. The parser
marks it as unsupported; `checked_con_arm` emits an unbound
`__glserr__.unsupported.nested_constructor_pattern` refusal without binding the
marker. Positional fields, infix cons tails and record fields share this rule.
Guarded and alternative arms carry the same refusal. Explicit nested matches
retain their behavior; general nested-pattern decision trees remain unsupported.

The native tests `a_nested_constructor_pattern_is_refused_by_name` and
`nested_cons_tail_and_record_field_patterns_are_refused_by_name` reproduce the
silent acceptance under the preceding seed. The positive test
`explicit_nested_matches_keep_constructor_tests_distinct_from_binders` checks
empty, one-element and two-element values independently. The compiler seed is
1,342,581 bytes; its generation and fixed-point proof are recorded in the
landing's evidence and commit message.

**Amendment (2026-10-03): the marker test is one integer compare.** As 31
landed, `con_fields_have_nested_pattern` compared every field binder with the
marker using `nat_eq`. `nat_eq` descends one step per unit of the smaller
operand, and a binder is a packed name: `args` is 1,936,159,329 and `many` is
2,036,227,437. When `nat_eq` is jetted, as in every cog compile, that cost is
hidden. Without the jet, each binder costs its own value in descents, about 51
machine steps per descent. Servitor's `kernel.gls` paid 4.0e9 descents per
compile, and a one-binder probe (`| Wrap ref → ref`) went from 2.36 M steps to
344.6 M. The two `x0k-plan-vm` tests that compile the kernel with jets off,
`jets::gate::jets_emit_the_same_bytes_as_the_interpreter` and
`jets_pin_id_is_computed_once_per_pin_node`, took the main-gate's
`test (plan-vm)` step from 46.7 s to about 2,500 s in every round from
`f263f7fa` on. The comparison is now `Reaver.BPLAN.eq`, the rule
`assoc_lookup`'s note already states for names. Both return 0 on inequality,
so the refusal is unchanged.

This is an amendment to 31 rather than a divergence of its own. It departs from
nothing upstream: it repairs 31's own new law and changes no behaviour, emitted
byte or bind count. The table row and the Python bootstrap note stand as
written.

The seed is one generation from the divergence-31 seed (blake3 `24d99267…`),
because the emitter is untouched. That seed compiling this source gave this
seed: 1,342,576 bytes, 840 binds, sha256 `97808f34…`, blake3 `199e2f81…`, in
65 s on arca. This seed compiling the same source reproduces itself byte for
byte, in 74 s. It differs from the divergence-31 seed in exactly one bind,
`Compiler_con_fields_have_nested_pattern`. Recompiling the 17 pinned cogs leaves
every one byte-identical. The self-hosted lane (`gls_backend seed --spec`,
cog cache off) builds byte-identical `sci`, `calendar` and `triage` fold seeds
under either compiler.

## A nat dispatch with a gap answers by tag

A nat dispatch is a chain of Case_ levels: the first takes the scrutinee,
and each succ law below it takes its level's predecessor. Only the outer
level compared its arm's tag with what a zero scrutinee stands for (the
`tag0 > 0` shift, Python's codegen.py L2025); every level below took its
first remaining arm for a zero predecessor whatever that arm's tag. So the
arm after a gap answered the tag before it, every later arm answered one
tag early, and the last arm's own tag fell through to the catch-all, or to
0: `match 1 { | 0 → 10 | 2 → 12 | _ → 9 }` was 12, `match 3 { … }` was 9.
The nat dispatch also serves every nullary arm of a constructor match (the
z and m slots), so a nullary constructor whose neighbours in the type carry
fields or have no arm answered its neighbour's arm — `| SPair a b → b |
SStop → 1 | SMore a b → a | SSkip → 3 | SDone → 4` gave 4 for `SSkip` and 0
for `SDone` — and so did a one-field value of a match with a three-field
arm, whose bare tag divergence 20's re-match dispatches as a nullary arm:
`tag5 (A5 9)` over six constructors was 0. Silent in both compilers, and
the field-arm tag chain (`cg_build_app_nat_dispatch`), which rebases each
level's tags, never had it.

`cg_build_nat_dispatch_from` carries `base`, the tag a zero scrutinee
stands for at its level (0 at the outer entry, one past the previous arm's
tag in a succ law). An arm whose tag is past its base is reached through one
more level whose zero slot is the catch-all (or 0), the same shape as the
outer shift but over the unshifted arms, so arm bodies keep their tag hints.
A dispatch without a gap compiles byte for byte as it did. The bootstrap's
`_build_nat_dispatch.dispatch` takes the same `base`.

A named nat catch-all over a gapped dispatch (`| 0 → a | 2 → b | k → …`)
is refused as `unbound name`, as it already was at a leading gap: the
catch-all binds the predecessor at the level where it fires, and a gap level
has no such binding to give. A randomized sweep (types of up to six
constructors of arity 0–4, random arm subsets, unnamed, named and absent
catch-alls, text and nat fields, nat-literal matches over 0–6) answered
289 of 3,590 probes wrong under the divergence-31 seed and none under this
one. Tests: native `a_nat_dispatch_with_a_gap_answers_by_tag`,
bootstrap `test_a_nat_dispatch_with_a_gap_answers_by_tag`.

## `run` and `pure` are names where the bootstrap reads names

The lexer reads `run` and `pure` as keywords (`TkRun`, `TkPure`), as
upstream v1.0.0 does, and nothing after it took either as a name, so `fn run
→ run` failed in the `atom` production and `fn x → let run = x in run` in
`let_name` — thirteen of the 2026-09-27 cog warm's refusals ("Closed by
divergence 33" above). The Python lexer reads both as identifiers. Every
production that takes a name now takes these two as well
(`tok_eat_name_keyword`, under `tok_eat_ident` and the variable arm of
`parse_match_arm_pe`): parameters, lets, arm and field binders, handler arm
names, declarations. In an argument's place each is an atom, the name (`f
run x` is `(f run) x`, as the bootstrap reads it). At the head of an
expression `run e` and `pure e` keep the keyword form, which takes the whole
of `e`, wherever an expression follows (`tok_starts_expr`: an atom, a
record, `λ`, `if`, `@`, `fix`, `handle`, `_`); with nothing after it the head
is the name (`tok_bare_name_keyword`), so `run ← op x in …` binds it too.
`let` is not in that set, because a declaration starts with it: `fn x → let
run = x in run` followed by the next declaration ends at `run`. No tracked
source writes `run` or `pure` before anything but an atom, so no tracked
compile changes; only compiles that refused change.

One difference remains, and it is upstream's: a head `run f x` is `run (f
x)` here and `(run f) x` on the bootstrap, whether `run` is the builtin or a
local of that name. Tracked sources only write `run (…)` and `pure (…)`, where
the two agree. Test: native
`run_and_pure_are_names_where_the_bootstrap_reads_names`.

## `entry-kernel.gls` and `prelude-import.gls`, attributed (no divergence)

Two `tools/gls` modules were reported as failing on the self-hosted compiler
(2026-09-29): `gls/protocol/entry-kernel.gls` in the `atom` production, and
`gls/demo/prelude-import.gls` as `unbound name ``. Re-run against the
divergence-31 seed (2026-10-03, `tools/gls check <file>` cold):

- `entry-kernel.gls` checks: 74 bindings. The `atom` refusal was its domain
  constants' `()`, divergence 29.
- `prelude-import.gls` is refused by name, `Core.Option: … does not implement
  a constrained instance` (divergence 25). The cause is not a defect but the
  dialect: `COMPILER.md` §8 lists "No typeclasses (explicit dictionary
  passing)", and this compiler resolves a class method only through a
  constrained let applied to a Nat literal (`cg_infer_type_key`). Even one
  unconstrained instance does not bind its method (`class Size a { size : a
  → Nat }`, `instance Size Nat { size = λ n → 100 }`, `let s = size 3` is
  `unbound name size`). Upstream's `Core.Option`, `Core.List`, `Core.Pair`
  and `Core.Result` each declare `instance C a => C T`, which needs
  dictionary-passing instances, a feature rather than a repair. `tools/gls
  check` keeps the demo out of its default tree with that reason.

## The seed for divergences 32 and 33

One generation from the amended divergence-31 seed (blake3 `199e2f81…`,
1,342,576 bytes, 840 binds). That seed compiling this source gave this
seed: 1,383,805 bytes, 844 binds (32 adds `cg_build_nat_dispatch_from`
beside the old name, 33 adds `tok_eat_name_keyword`, `tok_starts_expr` and
`tok_bare_name_keyword`), sha256 `da78c9d8…`, blake3 `222f82b8…`, 58 s at
6.3 GB on arca. Neither divergence touches the emitter, and `Compiler.gls`
has no gapped nat dispatch of its own, so the first generation is already
the fixed point: this seed compiling the same source reproduces it byte for
byte (58 s), and so does that result (60 s). Under it the 17 pinned cogs
recompile byte-identical (`compile-cogs.sh --verify`; only
COGS-MANIFEST.json's compiler entry moves), every tracked `.gls` that
compiles alone (153) emits the same assembler text as under the previous
seed except the two new fixtures, and every cell seed built on the
self-hosted lane (`gls_backend seed --spec … --entry Fold.main`, cog cache
off) is byte-identical under either seed. No tracked body had a gapped
dispatch or a `run`/`pure` name, so none answered wrong through 32.

## A qualified type in a constructor field is one field

`parse_con_arity_go` counts a constructor's fields by taking every token at
depth 0 as an atom, and a qualified type name is several tokens: `type Step
= | Done Protocol.EntryKernel.Seq | …` declared `Done` with five fields
(`Protocol`, `.`, `EntryKernel`, `.`, `Seq`). Nothing refused it. The
constructor became a five-argument law, `Done x` an unsaturated application
that no arm matched, and a serve host answered `not a Done/Request
constructor`. The bootstrap's `_parse_atom_type` reads a qualified name as
one atom, so the two lanes disagreed only on this compiler's side; `| Done
(Protocol.EntryKernel.Seq)` was one field on both.

A `.` at depth 0 now continues the atom before it: it is not counted, and
the name segment after it is consumed with it (`con_arity_skip_segment`).
Inside parentheses nothing is counted, as before. No tracked `.gls` declares
a qualified field type, so no tracked compile changes; the nine generated
conformance and shadow-parity wrappers and `check_gls_binding.rs`'s, which
parenthesised the type while this waited, spell it unparenthesised again.
Test: native `a_qualified_constructor_field_type_is_one_field`
(`qualified_field_types.gls`: a three-segment field, a qualified field
beside a plain one, a parenthesised one beside a qualified one, and a
nullary constructor after them).

## A refusal says where

The self-hosted compiler named the production that failed, the byte its
lexer could not read, or the name it could not resolve, and no line or
column: its lexer tracks a `LexPos` and drops it when it emits a token, and
a refusal is a reference to a reserved `__glserr__.…` name that carried
nothing else. So `tools/gls locate`, the position `tools/gls check` added to
a refusal, and servitor's located compile error each compiled the source a
second time with the Python bootstrap to find one.

Now a refusal carries its position, in three parts:

- **The parser names where it stopped.** Every failure site — the twelve
  productions that answer a `__glserr__.parse.<production>` name, the
  constrained-instance refusal, the lexer's `TkErr`, and the four reads of
  a field binder that turn a nested constructor into the
  `unsupported.nested_constructor_pattern` marker — names `perr_at <name>
  <stream>`: the name with the count of tokens left in the stream it holds
  appended as a last segment (`__glserr__.parse.atom.3`). A nested-pattern
  marker is recognised by its first 49 bytes now that it carries a suffix
  (`con_field_is_nested_pattern`), and the arm it refuses is refused with
  that marker, position and all.
- **`lex_positions` answers each token's start.** It walks the source as
  `lex` does and returns the byte offset each token starts at, one per
  token, `TkEof` included. Nothing in a compile calls it.
- **The host turns a count into a line and column.** `selfhost::refuse_marked`
  splits the count off the refusal, calls `Compiler_lex_positions` on the
  same source (only after a refusal), takes the offset of token
  (count − left), and counts its line and column as the bootstrap's lexer
  does: 1-based, a column per character. An unbound or ambiguous name is
  decided in codegen, which keeps no positions, so it is located at the
  name's first mention outside comments, text literals and `use` lines —
  for a name nothing binds, a reference. A seed without `lex_positions`
  refuses as it always did, unlocated.

A refusal reads `line 2, column 14: the `atom` production could not consume
its next token`, and `gls_backend` adds the module and its file. With that,
the bootstrap compile left `tools/gls`: `check` is `gls_backend check`
alone, and `locate` is the same compile printing a refusal as
`FILE:LINE:COLUMN: error: WHAT`. `eval_client.rs`'s bootstrap diagnostic
(its keyword-renaming dialect, its trust filter over the bootstrap's report,
and the second compile) went too: the evaluator's refusal is already
located. An accepted source compiles to the same bytes as before.

**Parity, against `tools/gls locate` on the bootstrap.** Every module of the
default tree (`substrate/crates/platform/gls/`, less `servitor-surface.gls`
for its size, `prelude-import.gls`, which neither lane compiles, and
`vm-driver.gls`, which the bootstrap refuses unmutated) was mutated six
ways at seeded random points — a `$` before a token, a stray `)` before a
token, a reference in a body renamed to a name nothing binds — and each
mutant run through both lanes:

| mutation | runs | same line and column | both refuse elsewhere | bootstrap refuses, this accepts |
|---|---|---|---|---|
| an unlexable byte | 74 | 74 | 0 | 0 |
| an unbound reference | 70 | 69 | 1 | 0 |
| a stray `)` | 74 | 25 | 29 | 20 |

(One unbound mutant landed in a place both lanes accept.) The lexer and
unbound-name positions agree; the one unbound miss is a name bound in one
function and renamed away in another, located at its binder, the first
mention. A stray `)` measures the two parsers rather than the locating: this
one does not stop at the first token it cannot use. Where both refuse
elsewhere, its parser stops later: ten times further along the same line
(it took the `)` for a token it skips, as `fn class -> …` takes `class` for
the arrow and stops at the `->` after it), and eight on a later line (a
declaration's tail skipped to the next `decl`). The other eleven parsed on
past the `)` and left a name unbound, located at that name's first mention,
wherever it is. The twenty it accepts put the
`)` where this compiler does not parse types: in a type annotation, which it
skips to the `=`, or among a constructor's field types, which it only
counts. Test: native
`a_refusal_names_its_line_and_column`.

## The seed for divergences 34 and 35

One generation from the divergence-33 seed (blake3 `222f82b8…`, 1,383,805
bytes, 844 binds). That seed compiling this source gave this seed:
1,389,743 bytes, 850 binds (34 adds `con_arity_skip_segment`; 35 adds
`lex_positions`, `perr_at`, `perr_decimal`, `perr_decimal_push` and
`con_field_is_nested_pattern`, and renames `con_fields_have_nested_pattern`
and `toks_first_err` for what they now answer), sha256 `44aabe7e…`, blake3
`97e3c01b…`, 77 s at 6.2 GB on arca. `Compiler.gls` declares no qualified
constructor field and compiles without a refusal, so neither divergence
changes how it compiles itself: this seed compiling the same source
reproduces it byte for byte (generation 2, 72 s), and generation 3 is that
same seed on that same source, so the same bytes again. Under it
`cargo test -p x0k-plan-vm` is green (22 targets, lib 131, the two new
module_gate tests included; both fail on the divergence-33 seed), the 17
pinned cogs recompile byte-identical (`compile-cogs.sh --refresh-pins` moved
only COGS-MANIFEST.json's `gallowglass` block, then `--verify`), and
`tools/cell-seed check all` finds all 22 seeds in step, cold. The nine
wrapper suites divergence 34 un-parenthesised and `tools/check-gls-binding`
are green, and so is `eval_client`'s located compile error through a
rebuilt `vm_server`.

## A module's brackets balance

This compiler does not parse a type. A let's annotation is walked to its
`=` unread (`tok_skip_to_equal`), a constructor's fields are only counted
(`parse_con_arity_go`), and an alias, a record field's type, a class
member's, an effect op's and an external item's are each skipped the same
way. So a stray bracket in any of them compiled. The source-positions
parity run of divergence 35 found twenty stray-`)` mutants of the default
tree that the bootstrap, which parses types, refused and this compiler
accepted; a fresh draw of that run (74 mutants, two per module) found
nineteen: sixteen in a let's annotation or an external item's type
(`Nat → ) Nat`, `{) } NfDatum`, `) = λ …` closing a multi-line one), two
among a constructor's fields (`| JStr ) Nat`), and one in a match arm's
pattern (`| SeasonBriefRowsNil ) →`), which the arm parser stepped over.

The rule is the one every source the grammar admits already keeps: each
`(`, `{` and `[` is closed by its own closer, and no closer closes anything
else. It is checked over the whole token stream rather than over each
region this parser skips, because a stray bracket is malformed wherever it
sits and one scan covers every skipped region without a production for
each. `brackets_unbalanced_go` walks the stream with the brackets still
open (each as the stream at it, innermost first) and answers the first
closer that does not close the innermost one, or the innermost bracket left
open at the end. `parse_program` appends one binding for it after the
module's last declaration, a reference to `__glserr__.bracket.close.<tokens
left>` or `__glserr__.bracket.open.<tokens left>`. Bindings are emitted in
source order and the host reports the first refusal it finds, so a
production that failed, or a name nothing binds, is still what is reported
where there is one: every stray-`)` mutant this compiler refused before is
refused with the same words at the same line and column. The host names the
bracket from the source at its offset: `line 1, column 19: `)` closes no
bracket that is open here`, `line 1, column 12: `(` is never closed`.

This is bracket balance, not a type parser. An annotation whose brackets
balance but whose tokens are not a type (`Nat Nat → = …`, an empty
annotation) still compiles here, where the bootstrap refused it; no
mutation measured that, and nothing tracked writes one.

**Parity, against the bootstrap.** The default tree less the three modules
divergence 35 left out, a stray `)` before a seeded random token:

| draw | runs | refused by both, before | bootstrap refuses, this accepts, before | after |
|---|---|---|---|---|
| two a module | 74 | 55 | 19 | 0 |
| eight a module, another seed | 296 | 245 | 51 | 0 |

Every mutant refused before is refused with the same words at the same
place after. Of the nineteen it now refuses, seventeen are refused at the
line and column the bootstrap names; the two others are `{} ) Nat`, which
the bootstrap refuses at the `}` before the `)`, having read `{` as the
start of a record type (of the wider draw's fifty-one, fifty agree). No tracked `.gls` changes: each
of the 156 tracked `.gls` that compile alone emits the same assembler text
under the seed below as under the divergence-35 seed, and the other 31 (a
module set's members, upstream's constrained instances) are refused alone
with the same words under both. Test: native
`a_bracket_that_does_not_balance_is_refused_where_it_is` (a stray bracket
in an annotation, among a constructor's fields, in an effect row, in an
effect op's type, an annotation's `(` left open, each beside the same
source without it, and a stray `)` that a production also fails on,
reported as the production).

## The seed for divergence 36

One generation from the divergence-35 seed (blake3 `97e3c01b…`, 1,389,743
bytes, 850 binds). That seed compiling this source gave this seed:
1,396,112 bytes, 857 binds (36 adds `nn_perr_bracket_close`,
`nn_perr_bracket_open`, `is_open_bracket`, `bracket_opener`,
`brackets_left_open`, `brackets_unbalanced_go` and `brackets_refusal`),
sha256 `ce49594c…`, blake3 `151c00f4…`, 85 s on arca under a 16 GB cap.
`Compiler.gls`'s own brackets balance, so the check refuses nothing in it
and changes nothing it emits for itself: this seed compiling the same
source reproduces it byte for byte (generation 2, 85 s), and generation 3
is that same seed on that same source. Under it `cargo test -p
x0k-plan-vm` is green (22 targets, lib 132, the new module_gate test
included; it fails on the divergence-35 seed), the 17 pinned cogs
recompile byte-identical (`compile-cogs.sh --refresh-pins` moved only
COGS-MANIFEST.json's `gallowglass` block, then `--verify`),
`tools/cell-seed check all` finds all 22 seeds in step, and `tools/gls
check` passes the default tree (44 files).

## A pure entry's computation read as a value is refused

`let y = helper n in …`, where `helper` is `λ n → pure (…)`, binds `y` to
what `helper n` reduces to: the `pure` law holding one argument, a
computation still waiting for its dispatch and continuation, not the value
the `pure` carries. Only a bind (`y ← helper n in …`), `run` or a handler
produces that. This compiler skips type annotations (`tok_skip_to_equal`),
so it never sees the effect row that says `helper n` is a computation, and
nothing refused the shape. The hostile-limits lane found it (intent
`776e624e`); the minimal repro under the divergence-36 seed:

```
external mod Reaver.BPLAN { add : Nat → Nat → Nat }
let helper : Nat → Nat = λ n → pure (BPLAN.add n 1)
let via_bind : Nat → Nat = λ n → y ← helper n in pure (BPLAN.add y 10)
let via_let : Nat → Nat = λ n → let y = helper n in pure (BPLAN.add y 10)
let via_let_bare : Nat → Nat = λ n → let y = helper n in pure y
```

`run (via_bind 4)` is 15. `run (via_let 4)` was 10: `via_let` compiled to
`_2(((#pin Probe_PureLet_helper) _1))` followed by `add _2 10`, so `add` read
the law as 0. `run (via_let_bare 4)` was the law itself, which `gls_backend
eval` reports as "did not reduce to a Nat". Silent in both.

**The check (operator ruling 2026-10-04: a narrow refusal now, full effect
checking deferred).** `resolve_program` appends one refusal binding after
the module's declarations (`pure_let_refusal`), read from the declarations
as written, before any name is qualified. A `let` is refused when all of
these hold:

- its right side applies a **pure entry**: a binding of this module whose
  body, under its lambdas and any lets before it, is `pure …` (no
  parameter or let in between named `pure`), and no local in scope shadows
  the name;
- it gives the entry **exactly as many arguments as the entry has
  lambdas**, so what is bound is the computation (fewer is a function, a
  value; more is explicit CPS plumbing);
- the let's body **reads the bound name as a value**, unshadowed, in one of
  four places: `pure`'s argument, an argument of an external item (`BPLAN.add
  y 1`, qualified, or bare where no binding of the module takes the name), a
  `match` scrutinee, or an `if` condition.

It is sound in this sense: when it fires, the program reads a law where it
means a value. The first two conditions make the bound value certainly the
`pure` law holding one argument (a module-local binding wins over any
import, divergence 8, so the name is the module's entry). Each of the four
reads consumes a value: a primitive reduces its operand to a nat, and reads
a law as 0; a dispatch tests a tag no source pattern gives a law; `pure`
makes it the result a host reads as data. That last read is the one whose
soundness is a convention rather than a fact of the machine: a program
could return an unrun computation as a value on purpose, for a caller to
bind it. No tracked source does (below), and the dialect has no way to say
so in a type. A bound computation the body only runs, binds, passes on or
returns is left alone, since any of those may be meant: `let c = helper n in
y ← c in …` and `let c = helper n in c` compile as before.

**What it still misses.** It is a shape test, not effect checking:

- an entry of another module (`Lib.helper n`): this compiler compiles one
  module at a time and never sees that body;
- an effectful entry (a body that binds, handles or performs an op): its
  computation read as a value is as wrong, and not refused;
- an entry whose `pure` is under a `match` or `if` arm, or under `fix`;
- any other read: a constructor or record field, a user function's or an
  effect op's argument, an alias (`let z = y in add z 1`), a closure that
  reads it later;
- a top-level binding of a computation (`let a : Nat = helper 4`, read
  elsewhere), an instance member's body, and an entry written qualified by
  its own module's name;
- a qualified head whose last segment an `external mod` declares is taken
  for that item whatever its prefix names.

The refusal is `__glserr__.pure_let.<bytes in the binding>.<binding>.<entry>`
(the count splits a binding with `_` in it from the entry once `.` is
written `_`). Codegen keeps no positions, so the host locates the `let`
that binds the name with the entry at the head of its right side
(`selfhost::pure_let_offset`): `line 5, column 33: `let y = helper …` binds
the computation the pure entry `helper` returns, not its value, and reads
`y` as a value — bind it with `y ← helper …``. A module that binds no pure
entry is not walked. Test: native
`a_pure_entrys_computation_read_as_a_value_is_refused` (the four reads, a
qualified primitive, an entry of two parameters with lets before its `pure`
and a binding with `_` in its name, an arity-0 entry; and
`pure_let_forms.gls`, the forms that were already right, which compile and
answer as before: a bind, `run`, a named computation then bound, a partial
application, a computation returned, a plain function in a let, an
effectful helper in a let bound under a handler, a parameter that shadows
the entry's name).

**Retires when** the self-hosted compiler checks effect rows, so that
`let y = helper n` with a value read of `y` is a type error (a computation
where a value is expected) or is compiled as the bind it was meant to be.
The upstream PR is the self-hosted half only; the bootstrap has the same
silence, and its typechecker would be where effect rows are checked first.

## The seed for divergence 37

One generation from the divergence-36 seed (blake3 `151c00f4…`, 1,396,112
bytes, 857 binds). That seed compiling this source gave this seed:
1,433,034 bytes, 874 binds (37 adds `nn_perr_pure_let`, `pl_first`,
`pl_shadows`, `pl_is_var`, `pl_spine_len`, `pl_tail_is_pure`,
`pl_pure_entries`, `pl_ext_items`, `pl_is_data_head`, `pl_arms_first`,
`pl_handle_arms_first`, `pl_reads`, `pl_refusal_name`, `pl_let_refusal`,
`pl_scan`, `pl_scan_decls` and `pure_let_refusal`; every other bind is
byte-identical), sha256 `00f20113…`, blake3 `7a5339fb…`, 83 s at 6.9 GB
peak on arca under a 16 GB cap. `Compiler.gls` binds no pure entry, so the
check walks none of it and changes nothing it emits for itself: this seed
compiling the same source reproduces it byte for byte (generation 2, 79 s),
and generation 3 is that same seed on that same source. Under it `cargo
test -p x0k-plan-vm` is green (25 targets, lib 156, the new module_gate
test included), `compile-cogs.sh --verify` before the refresh failed only
on COGS-MANIFEST.json, `--refresh-pins` moved only its `gallowglass` block,
and `--verify` then reports "19 pinned cog artifacts verified";
`tools/cell-seed check all` finds all 23 seeds in step. Of the 195 tracked
`.gls`, 42 bind a pure entry and none is refused. The g1 bind-count gate
moves 857 → 874. The cog-cache key moves.

## Free-variable capture tests the locals first

A performance divergence, output-neutral like 14. `cg_collect_free` walks an
expression for the names a lifted law must capture: the enclosing law's
locals that the expression reads and does not bind. At every variable it
scanned `bound`, the names bound on the way down, before asking whether the
name was a local at all, and `bound` grows with the walk's depth. Every
`do` lifts its body into a continuation law and walks the rest of the body
for its captures, so a chain of n effects (`a1 ← look a0 in a2 ← look a1 in
…`) walks O(n) remaining binders at each of n levels and scans an O(n)
`bound` at each: O(n³). The attribution under intent `d7249f5d` measured
`cg_name_in_list` at k = 2.92–2.96 and 18% of a 202-effect body's 1.05 G
steps.

The variable case now tests the locals list first, which is short (the
enclosing law's captures and binders), and scans `bound` only for a name
that is a local. The shared-row case (a name resolving to a mutual group,
whose `__shared__` row is a local) is tested the same way round: `__shared__`
among the locals, then the global lookup, then `bound`. The answer is the
same for every name and the additions come in the same order: a name in
`bound` adds nothing in either branch, and a name outside it adds what it
added before. The bootstrap tests in this order too (`_collect_free`: `name
in env.locals and name not in bound`), against a set.

**Measured** (arca, dev profile, cache off; steps from `compile_profile`
with the counter, wall from the plain build, load 8–28):

| case | steps before | steps after | output |
|---|---:|---:|---|
| one-line form | 0.391 M | 0.391 M | same bytes |
| 10-line form, 2 effects | 2.76 M | 2.68 M | same bytes |
| 22-effect body | 16.4 M | 15.2 M | same bytes |
| 102-effect body | 258 M | 214 M | same bytes |
| 202-effect body | 1,055 M | 779 M (−26%) | same bytes |
| `Compiler.gls` compiling itself | 3.94 G | 3.87 G | same bytes |

What is left in the chain is quadratic, not cubic: each level still walks
the rest of the body once (`cg_cf_dispatch`, 81,609 entries at n = 202), and
the emitter's law names grow with depth (the next divergence).

**How the claim is held.** `tools/compiler-differential` compiles every
tracked `.gls` alone under the divergence-37 seed and this one: of 213, 177
emit the same bytes, 36 are refused by both (servitor's NF methodologies,
which are not Gallowglass, cog sources that need their prefix files,
modules that use a constrained instance, and modules whose `use`s the
search path does not reach), none differs. Bind by bind the
seed differs from the divergence-37 seed in `cg_cf_dispatch` alone.
`compile-cogs.sh --verify` finds all 19 pinned cog artifacts
byte-identical (only COGS-MANIFEST.json's `gallowglass` block differs), and
`tools/cell-seed check all` finds every seed in step.

**Retires when** upstream lands an equivalent change: membership against
the locals first, or a set for `bound`. The bootstrap never had the cost.

## The seed for divergence 38

One generation from the divergence-37 seed (blake3 `7a5339fb…`, 1,433,034
bytes, 874 binds). That seed compiling this source gave this seed:
1,433,360 bytes, 874 binds (`cg_cf_dispatch` changed; every other bind is
byte-identical), sha256 `504df8f9…`, blake3 `324d3cc7…`, 64 s at 6.7 GB peak
on arca. This seed compiling the same source reproduces it byte for byte
(generation 2), and `tools/compiler-differential` holds generation 3 equal
to it. Under it `cargo test -p x0k-plan` is green. The cog-cache key moves;
COGS-MANIFEST.json's `gallowglass` block, the benchmark sets' seed pin and
the cog pins move once, in the pin refresh after divergence 39.

## A do body's hint counts its depth

A performance divergence that renames laws and changes nothing else.
`cg_compile_do` names a `do`'s two laws `<hint>_do` and `<hint>_cont` and
compiles its body under the hint `<hint>_body`, so the `do` in that body
named its laws `<hint>_body_do`, the next `<hint>_body_body_do`, and a chain
of n effects emitted 2n names of O(n) bytes each. A law name is written as
a decimal nat, one `div_nat`, `mod_nat` and `bytes_concat` per digit, so the
output and the emitter's work were O(n²): in a 202-effect body 497,744 of
the 522,541 output bytes (95%) were law-name digits, and the decimal and
byte family was 48% of the compile's steps.

The body's hint now counts the nesting: `cg_do_body_hint` turns `<stem>`
into `<stem>_body_1` and `<stem>_body_<k>` into `<stem>_body_<k+1>`, so a
chain's laws are `reads_do`, `reads_cont`, `reads_body_1_do`, …,
`reads_body_21_cont`. Every name stays within a few bytes of its enclosing
binding's, and the level stays readable where laws are known only by name
(`law_profile`, the step trace, `compile_profile`'s per-law counts). A
single `do` keeps its names (`prog_do`, `prog_cont`); laws lifted out of its
body are `<hint>_body_1_…` where they were `<hint>_body_…`. A name is
metadata: the laws, their arities and bodies are what they were.

**Measured** (arca, dev profile, cache off; steps from `compile_profile`
with the counter, against divergence 38):

| case | steps before | steps after | output bytes before | after |
|---|---:|---:|---:|---:|
| one-line form | 0.391 M | 0.391 M | 137 | 137 |
| 10-line form, 2 effects | 2.68 M | 2.68 M | 998 | 1,008 |
| 22-effect body | 15.2 M | 10.7 M | 9,393 | 4,601 |
| 102-effect body | 214 M | 100 M | 141,127 | 21,009 |
| 202-effect body | 779 M | 324 M | 522,541 | 41,909 |

With divergence 38 the 202-effect body falls from 1.05 G steps to 0.32 G.
What is left is the per-level walk of the rest of the body
(`cg_collect_free`, `cg_body_uses_self`), quadratic in the chain's length.

**How the claim is held.** Law names change, so byte-identical output is
not the test. `tools/compiler-differential --ignore-law-names` compiles
every tracked `.gls` under the divergence-38 seed and this one and blanks
each law's name field before comparing: of 213, 177 are the same in every
other byte (19 of them differ in names), 36 are refused by both, none
differs. The same comparison over the pinned cog artifacts, after the pin
refresh (`--cog-artifacts`), holds the cogs. Compiler.gls binds no `do`,
so the compiler's own laws keep their names; bind by bind the seed differs
from the divergence-38 seed in `cg_compile_do` and the seven laws it adds.
Jets bind by the compiler's law names, which do not move
(`jets::j1_every_jet_binds`). The evaluator's frozen vectors hold bundles
compiled once and kept as inputs (`differ --freeze-bundles` never rewrites
a record, and `z1_z2_the_frozen_corpus_holds` drives the stored bundle), so
c02's `prog_do` and every other frozen name stay as they are.

**Retires when** upstream bounds the body's hint. The bootstrap grows it by
`_body` and is not changed: it only locates errors now.

## The seed for divergence 39

From the divergence-38 seed (blake3 `324d3cc7…`, 1,433,360 bytes, 874
binds). That seed compiling this source gave generation 1, 1,437,748 bytes
and 881 binds (39 adds `nn_body_mark`, `cg_is_digit_byte`,
`cg_trailing_digits`, `cg_read_decimal`, `cg_decimal_name`, `cg_low_bytes`
and `cg_do_body_hint`, and changes `cg_compile_do`). Compiler.gls binds no
`do`, so generation 1 already names its laws the new way: generation 2,
compiled by generation 1, is the same bytes, and generation 3 again. This
is generation 2: sha256 `d83b356a…`, blake3 `5410e329…`, about 130 s at
6.8 GB peak on arca. The g1 bind-count gate moves 874 → 881. The cog-cache
key, the cog pins and the bench seed pin move in the stack's one pin
refresh.

## A law name spells its number as it reads

A naming fix: the laws, their arities and bodies are unchanged.
`cg_b_decimal` writes a number into a law name, and it placed the least
significant digit at the name's first byte, so `cg_b_decimal 12` was the
bytes `21` although its comment said `12`. It names a nat dispatch's lifted
laws (`cg_build_nat_dispatch`: an arm body's `<hint>_<tag>`, a level's
`<hint>_succ_<idx>`), so a match with more than ten arms named its succ laws
`pick_succ_9`, `pick_succ_01`, `pick_succ_11`, `pick_succ_21`: index 10 read
as 1 and 12 as 21, and an arm body's lifted law under tag 12 read as tag 21.
The bootstrap writes these names with Python's `str` and was never wrong.

`cg_b_decimal` now writes the most significant digit first, the way
`cg_decimal_name` (added by divergence 39 for the do-body counter) already
did. That made the two the same function, so `cg_decimal_name` is gone and
`cg_do_body_hint` calls `cg_b_decimal`; `cg_b_decimal_go`, the reversed
loop, is gone with it. The do-body names were right before and are the same
bytes now.

**How the claim is held.** `selfhost::module_gate::a_law_name_spells_its_number_as_it_reads`
compiles a thirteen-arm match and finds `pick_succ_10` … `pick_succ_12` and no
`pick_succ_01` or `pick_succ_21`; under the divergence-39 seed it fails on the
reversed names. `tools/compiler-differential --ignore-law-names` against the
divergence-39 seed: 177 the same, 36 refused by both, none differs, and the fixed point holds (generation 3 = generation 2 = this seed). Byte for byte: 213 modules, 177 the same in every byte, 36 refused by both, none differs: no tracked module has a nat dispatch of more than ten arms, so the corpus does not move and a program that has one (the test's) does. Compiler.gls
has no nat dispatch of more than ten arms, so its own laws keep their names;
the jets bind (`jets::j1_every_jet_binds`, `rj1_every_reader_jet_binds`) and
the frozen vectors hold their stored bundles (`z1_z2_the_frozen_corpus_holds`).

**Retires when** upstream writes the digits in order.

## The seed for divergence 40

One generation from the divergence-39 seed (blake3 `5410e329…`, 1,437,748
bytes, 881 binds). That seed compiling this source gave this seed:
1,436,747 bytes and 879 binds (`cg_b_decimal_go` and `cg_decimal_name` are
gone, `cg_b_decimal` and `cg_do_body_hint` changed), sha256 `4409549b…`,
blake3 `49f647d4…`, 124 s at 6.7 GB peak on arca. This seed compiling the
same source reproduces it byte for byte (generation 2). The g1 bind-count
gate moves 881 → 879. The cog-cache key, the cog pins and the bench seed
pin move in the stack's one pin refresh.

## A do chain's free names are found once

A performance divergence; the output is the same bytes. `cg_compile_do`
finds the locals a `do` captures by walking its rhs and its body
(`cg_collect_free`), and the body of the k-th `do` in a chain is the rest of
the chain. Every level walked everything below it, so a chain of n effects
walked O(n²) nodes: in a 202-effect body, after divergences 38 and 39,
`cg_cf_dispatch` was entered 81,609 times (about four nodes per level times
n²/2), and the laws whose steps grew as n² (the walk's dispatch, its
`expr_tag` tests, its `assoc_has` local tests and the lambdas they lift)
were 255 M of the compile's 324 M steps (`compile_profile`, c102 against
c202, every law with a step exponent of 1.6 or more).

A chain's free names are now found once, bottom-up. `cg_do_chain_free`
walks each rhs and the tail once and builds, outermost first, the names
free in each `do`'s body: free (xk ← rk in b) = free rk ∪ (free b − xk).
The sets hold every free name, local or not, because a level's locals are
not known until the level above has chosen its captures; each level
intersects its set with its own locals, which is what the walk's locals test
did. The walk is one walker with two variable cases (`cg_cf_dispatch` takes
the case as a parameter): `cg_cf_var_local` for `cg_collect_free`, as
before, and `cg_cf_var_any` for `cg_raw_free`. A body that is itself a `do`
is compiled by `cg_compile_do_link` with the rest of the table instead of
through `ce`, which would build the table again; `ce` would only have
cleared `top_of_law` on the way in, and that is done there too. The
captured locals come out in the locals' order, as before, so the slots and
the emitted text do not move. A mutual member among a body's free names
still captures the shared row (`cg_any_mutual_free`), as the walk's second
case did.

What is not linear yet: a `let` between two effects. A nested `let` lifts
its body into a law and finds its captures with `cg_free_vars`, a walk of
the rest of the body, and the `do` after it starts a new chain. A body that
alternates effects and lets is still quadratic in its number of lets
(intent 92e443f1).

**Measured** (arca, dev profile, cache off; steps from `compile_profile`
with the counter, against divergence 40):

| case | steps before | steps after | output bytes |
|---|---:|---:|---:|
| one-line form | 0.391 M | 0.391 M | 137 |
| 10-line form, 2 effects | 2.685 M | 2.679 M | 1,008 |
| 22-effect body | 10.67 M | 8.02 M | 4,601 |
| 102-effect body | 100.1 M | 36.9 M | 21,009 |
| 202-effect body | 323.7 M | 72.5 M | 41,909 |

From 102 to 202 effects the steps now grow as n^0.99, against n^1.71
before; no law among the heaviest grows faster than n^1.05. The output of
every case has the same blake3 as before.

**How the claim is held.** `tools/compiler-differential --old <divergence-40
seed> --new <this seed>`: 213 modules, 177 the same in every byte, 36 refused by both, none differs. This seed compiling its own source
gives itself (generation 2 = generation 1), and again (generation 3).

**Retires when** upstream computes a do chain's free sets once, or makes
the walk's membership tests cheap enough that a re-walk does not matter.

## The seed for divergence 41

One generation from the divergence-40 seed (blake3 `49f647d4…`, 1,436,747
bytes, 879 binds). That seed compiling this source gave this seed:
1,456,868 bytes and 886 binds (seven added: `cg_cf_var_local`,
`cg_cf_var_any`, `cg_raw_free`, `cg_remove_name`, `cg_any_mutual_free`,
`cg_do_chain_free`, `cg_compile_do_link`), sha256 `735567fd…`, blake3
`bd1de9a3…`, 105 s at 6.9 GB peak on arca. Compiler.gls binds no `do`, so
generation 1 is already the fixed point: this seed compiling the same source
reproduces it byte for byte, twice. The g1 bind-count gate moves 879 → 886.
The cog-cache key, the cog pins and the bench seed pin move in the stack's
one pin refresh.

## A pattern's constructor that no declaration names is refused

**42 — a match on a constructor nothing declares compiled, and answered.** A
pattern's constructor needs its tag at compile time, and the tag comes from
the constructor table: the module's own `type` declarations and those of
the modules it uses (divergence 17). Twelve places in the match codegen
look a pattern's constructor up there, and each read "not in the table" as
tag 0. So a match whose constructors nothing declared compiled without a
word, every arm at tag 0, and answered by whichever arm the dispatch
reached first. The REPL showed it: a fresh compiler handed a session's
form but none of its declarations compiled
`match big { | Circle r → r | Square w → add w w }` with no `Shape` in
scope. A misspelt constructor compiled the same way.

`cg_compile_match` now asks first. `cg_unknown_arm_con` walks the arms and
answers the first constructor the table does not hold, by the same lookup
the twelve sites use (`cg_contab_lookup_safe`, its short-tail fallback
included), and a match that names one compiles to a reference under the
unbound marker, `__glserr__.unbound.<name>`, as an unbound name in an
expression already does (divergence 10). The text refuses to load and
`selfhost::refuse_marked` says `unbound name \`Circle\``, with a line and
column. The twelve lookups keep their `None → 0` arm; no match reaches
them with an unknown constructor now.

**What relied on it.** One tracked module:
`substrate/cells/servitor/kernel/kernel.gls` declared
`type Delegation = Delegation Nat Nat` and `type Request = Request Nat Nat
Nat Delegation`, with no bar before the constructor. The parser reads a
`type` whose right side does not begin with a bar as declaring no
constructors, so neither was in the table, and the kernel's
`| Delegation task budget →` matched only because an unknown constructor
was tag 0, which is the right tag for a type with one constructor. Both
are now written with the bar (operator's choice, 2026-10-09, over teaching
the compiler the bar-less form). The kernel's output is what it was plus
the two constructor laws it never bound, `Kernel_Delegation` and
`Kernel_Request`; every other byte is the same.

**How the claim is held.** `tools/compiler-differential --old
<divergence-41 seed> --new <this seed>`: 215 modules, 178 the same in every
byte, 36 refused by both, one differs, the kernel above, which the old seed
compiled and the new one refused until its types were written with the
bar. This seed compiling its own source gives itself (generation 2 =
generation 1), and again (generation 3), and holds no reference under the
marker: the compiler names no constructor it does not declare. The failing
test is `x0k-repl-session`'s
`a_match_on_a_constructor_no_declaration_names_is_refused`
(`tests/compile.rs`): on the divergence-41 seed the compile answered
`Ok("a")`; on this one it is refused naming `Circle`.

**What this does not do.** A `type` written without the bar still declares
no constructor and says nothing about it; a pattern on it is refused by
this divergence, a construction by divergence 10, so it cannot be used
silently, but the declaration itself is not refused.

**Retires when** upstream refuses a pattern whose constructor its table
does not hold, or resolves patterns in a scope pass as the bootstrap does.

## The seed for divergence 42

One generation from the divergence-41 seed (blake3 `bd1de9a3…`, 1,456,868
bytes, 886 binds). That seed compiling this source gave this seed:
1,459,103 bytes and 887 binds (one added: `cg_unknown_arm_con`), sha256
`c61cc7ee…`, blake3 `1f99b44b…`, 76 s on arca. Nothing in Compiler.gls
matches on a constructor it does not declare, so generation 1 is already
the fixed point: this seed compiling the same source reproduces it byte for
byte, twice. The g1 bind-count gate moves 886 → 887. The cog-cache key, the
cog pins and the bench seed pin move in this stack's one pin refresh.

## A record update or a constructor match on a function is refused

**43 — `f { x = 1 }` updated the function `f`, and answered garbage.** The
grammar reads a brace after an atom as a record update of that atom (spec
06, `RecordUpdate ← AtomExpr '{' RecordInit… '}'`), and `parse_app_go_pe`
applies it to the application spine read so far. So `get_x { x = 7, y = 9 }`
is not `get_x` applied to a record: it is an update of `get_x`, desugared to
a one-arm constructor match on `get_x`. With no type check, a match on a
function compiled and answered a law where a number was meant (measured on
the divergence-42 seed: a non-data `Pin`; `get_x ({ x = 7, y = 9 })`
answers 7). The grammar is upstream's and stays; the silent case is
refused.

`cg_compile_match` now asks, after the unknown-constructor check of
divergence 42, whether a constructor match's scrutinee names a function:
`cg_match_on_function` answers the name when the scrutinee is a variable no
local binds and `cg_function_arity` finds a global bound to a law of arity
one or more (its short-tail fallback included, as `cg_op_tag_lookup`). Such
a match compiles to a reference under `__glserr__.update_fn.<name>`, and
`selfhost::refuse_marked` says "`get_x` is a function, and `get_x { … }`
reads it as a record to update (or a `match` on it does) — to pass it a
record, write `get_x ({ … })`", at the `get_x {` it finds with
`update_offset`. A user's `match get_x { … }` is refused the same way, which
is right: it can only answer garbage too.

**What it does not refuse.** A scrutinee that is not a bare variable (an
application `f a { … }` is an update of what `f a` returns, which may be a
record), a local that shadows a function's name, and a function a local
binds (a parameter holding a lambda) all compile as before: deciding them
needs types.

**How the claim is held.** `selfhost::module_gate::a_record_update_of_a_function_is_refused`
(x0k-plan): on the divergence-42 seed both `get_x { … }` and `match get_x
{ … }` compiled; on this one each is refused with its line and column, and
`record_update.gls` (a call with the record in parentheses, an update of a
record a binding and a parameter hold, a parameter named like a function)
answers 7, 3, 5, 4 under both seeds. `tools/compiler-differential --old
<divergence-42 seed>`: 219 modules, 183 the same in every byte, 36 refused
by both, none differ; no tracked module relied on the old reading.

**Retires when** upstream refuses a record update whose base is a function,
or a type checker does.

## The seed for divergence 43

One generation from the divergence-42 seed (blake3 `1f99b44b…`, 1,459,103
bytes, 887 binds). That seed compiling this source gave this seed:
1,462,171 bytes and 890 binds (three added: the `update_fn` marker,
`cg_function_arity` and `cg_match_on_function`), sha256 `81b04d9d…`, blake3
`72c93163…`, 483 s on arca under load. Nothing in Compiler.gls matches on a
function, so generation 1 is already the fixed point: this seed compiling
the same source reproduces it byte for byte (generation 2, 373 s), and
again (generation 3, from the differential). The g1 bind-count gate moves
887 → 890. Every pinned servitor cog recompiles byte for byte
(`compile-cogs.sh --verify` differed only in `COGS-MANIFEST.json`'s
gallowglass block), and `--refresh-pins` moved only that block; the bench
seed pin moves with it.

## A handler resumes and forwards with its own dispatch whatever the tag

**44 — a deep arm or a forward after a handler's first tag handed the
computation a broken dispatch.** `cg_build_dispatch_law` builds the deep
resume `k_open(dispatch_current)` and the forward body
`dp tag arg (_forward_k k_open dispatch_fn_base)` from `dispatch_fn_base`,
the law's self-reference `N(0)` applied to its captures.
`cg_build_op_dispatch_chain` places every arm after the first tag, and the
forward for every tag past the last arm, inside lambda-lifted succ-laws whose
captures are slots `1..env_arity`, never slot 0, so there `N(0)` is the
succ-law. The resume or the forward went through, and the computation's
NEXT operation reached that broken dispatch: `tell` (tag 1) performed twice
under one `tell` arm answered a law, not 10; one handler with arms for `tell`
and `ask`, the computation performing both, a law, not 15; a third operation
forwarded from inside the cascade, then two more, a law, not 115 (measured on
the divergence-43 seed). `ask` (tag 0, the cascade's zero level) twice was
right, and nested handlers each handling one operation were right, because a
forwarded layer reinstalls the inner dispatch; that is why it went unseen.

The dispatch is now bound once, in a `let` slot at the law's root
(`(1 dispatch_fn_root body)`, slot `n_cap + 5`), where `N(0)` is the law; the
resume and forward expressions name that slot, and every succ-law captures it
with the rest of the environment (the cascade's `env_arity` is the slot's
index). The empty-arms forwarder keeps `N(0)`: it has no cascade.

**How the claim is held.** `selfhost::module_gate::a_handler_resumes_and_forwards_with_its_own_dispatch`
(x0k-plan, `handlers.gls`): red on the divergence-43 seed in exactly the three
cases above (wanting 10, 15 and 115), green on this one, with the cases that
already answered (one arm, an outer handler, the host's stop and its
resumption: 7, 15, 1, 1, 15) unchanged. `tools/compiler-differential --old
<divergence-43 seed>`: 220 modules, 181 the same in every byte, 36 refused by
both, 3 differ, and all three are self-host fixtures that compile handlers
(`handlers.gls`, `pure_let_forms.gls`, `run_pure_names.gls`), each in the one
binding that holds a handler and only there: the dispatch law gains the root
`let` binding `_5` to `_0`, and its two dispatch references read `_5`. No
cell, servitor module or platform library compiles a handler.

**Retires when** upstream binds the dispatch where its succ-laws can see it.
The same defect is in upstream's bootstrap codegen, inferred from the
byte-identical output; an upstream report is drafted, not sent (operator,
2026-10-11).

## The seed for divergence 44

One generation from the divergence-43 seed (blake3 `72c93163…`, 1,462,171
bytes, 890 binds). That seed compiling this source gave this seed:
1,462,332 bytes and 890 binds (none added), sha256 `168fdec7…`, blake3
`0a92a3a3…`, 99 s on arca. Compiler.gls compiles no handler, so generation 1
is already the fixed point: this seed compiling the same source reproduces it
byte for byte (generation 2, 100 s), and again (generation 3, from the
differential). The g1 bind-count gate stays at 890. `compile-cogs.sh --verify`
differed only in `COGS-MANIFEST.json`'s gallowglass block, which
`--refresh-pins` moved; no cog artifact moved. The bench seed and
compiler-self input pins move with the seed.

## Run refuses an operation no handler answers

**45 — `run` answered `Pin 0` for an operation nothing handled.** `run comp`
is `comp(_null_dispatch, _id_open)`. A handler passes every tag it does not
name to its parent dispatch, and under `run` the outermost parent is
`_null_dispatch`, which dropped its three arguments and answered `Pin 0`. So
an operation that escaped every handler, because none was written or the one
written names another operation, was answered with a value the program read
on as if it had been answered: `run (x <- ask 1 in pure x)` evaluated to
`Pin 0`, and so did a `tell` passed through a handler naming only `ask`, and
an operation with tag 10 (measured on the divergence-44 seed).

`_null_dispatch` now refuses the reduction. Its body is `(<66> name)`, where
`name` is the text `run: no handler answers the operation with tag ` followed
by the tag's decimal digits, built at run time by `_run_digits` and its
successor arm `_run_digits_more`: each digit, least significant first,
shifts the text up a byte and takes the low byte, since a name nat's low byte
is its first character. Every evaluator refuses a BPLAN op it does not know
and prints its name, so the run ends, on the x0k-plan VM, with
`bplan: unknown op "run: no handler answers the operation with tag 10" (nat …)`.
A tag is the operation's index in `eff` declaration order across the program.
It is an evaluator refusal, not a `Throw`, so no `Try` inside the program
turns a missing handler back into a value. The BPLAN name table moves ahead
of the CPS constants, with `Mod` added, because a top-level name must be
bound before it is read.

**How the claim is held.** `selfhost::module_gate::run_refuses_an_operation_no_handler_answers_naming_its_tag`
(x0k-plan, `run_unhandled.gls`): red on the divergence-44 seed in exactly the
three cases above (each answered `Pin 0`), green on this one, each refusal
naming its tag (0, 1, 10); a run whose every operation is answered gives 110
on both. `tools/compiler-differential --old
<divergence-44 seed>`: 221 modules, 181 the same in every byte, 36 refused by
both, 4 differ, and all four are self-host fixtures that call `run`
(`handlers.gls`, `pure_let_forms.gls`, `run_pure_names.gls`,
`run_unhandled.gls`), each only in the bindings that call it, and there only
in `_null_dispatch`: with that law masked the outputs are equal byte for byte.
No cell, servitor module or platform library calls `run`.

**Retires when** upstream's `run` refuses an operation no handler answers.
Upstream's bootstrap answers 0 there (read from `_NULL_DISPATCH`, not run);
an upstream report is drafted, not sent (operator, 2026-10-11).

## The seed for divergence 45

One generation from the divergence-44 seed (blake3 `0a92a3a3…`, 1,462,332
bytes, 890 binds). That seed compiling this source gave this seed:
1,464,623 bytes and 898 binds, sha256 `9550c6d0…`, blake3 `bc634efa…`, 116 s
on arca. The eight binds added are `nn_bplan_Mod`, the two BPLAN-call
builders (`cps_bplan_call`, `cps_bplan2`), `_run_digits` and
`_run_digits_more` with their names, and the refusal's text. Compiler.gls
never calls `run`, so generation 1 is already the fixed point: this seed
compiling the same source reproduces it byte for byte (generation 2, 101 s).
The g1 bind-count gate moves to 898. `compile-cogs.sh --verify` differed only
in `COGS-MANIFEST.json`'s gallowglass block, which `--refresh-pins` moved; no
cog artifact moved. The bench seed and compiler-self input pins move with the
seed.

## An eff block may name its namer

**46 — `eff namer/Name { … }`.** An effect declaration names its interface by
a bare identifier, so two authors' `Fs` interfaces are spelled alike, and a
host that matches a program's declared interfaces against what it installs
has nothing in the source to tell them apart. A module that calls an
interface someone else defines restates it (`eff Fs { read : … }`), and only
the restating module knows whose it means.

A block may now write that author before the name, separated by `/`:
`eff x0k/Fs { read : Nat → Nat }`. The namer is an identifier, as the name
is. The lexer reads `/` as its own token, `TkSlash`; before this a `/` was an
unknown byte, a `TkErr`, which the compiler refuses (divergence 10), so no
source that compiled before is read differently. `parse_eff_name` reads the
optional `namer /` ahead of the name, and `DEff` carries it beside the
operations as `DEff name (MkPair namer ops)`, the namer 0 where none is
written; the Pair keeps `DEff` binary, as `DLet` is, against the mixed-arity
dispatch hazard. Nothing else reads the namer: operations are tagged and
qualified (`Module.Name`) exactly as before, so a qualified block compiles to
the same laws as an unqualified one. What the namer means is the host's to
say; this commit only carries it out of the source.

The Python bootstrap reads the same syntax: its lexer spells a lone `/` as
`÷`, so `_parse_eff_decl` takes `<identifier> ÷` ahead of the name into
`DeclEff.namer` (`None` when none is written).

**How the claim is held.** `selfhost::module_gate::an_eff_block_names_its_namer_and_one_that_writes_none_is_its_modules`
(x0k-plan, `eff_namer.gls`): the module's signature reads `(x0k, Fs, [read])`
and `(Probe.EffNamer, Own, [note])` (x0k reads a block that writes no namer as its module's own), with `read` tag 0 and `note` tag 1.
`tests/bootstrap/test_parser.py::test_eff_decl_names_its_namer`: the
bootstrap reads `eff x0k/Fs { read : Nat → Nat }` as namer `x0k`, name `Fs`.
`tools/compiler-differential --old <divergence-45 seed>`: 223 modules, 185 the
same in every byte, 37 refused by both, and one differs: `eff_namer.gls`,
which the divergence-45 seed refuses and this one compiles.

**Retires when** upstream's `eff` declaration can say whose interface it is,
in this spelling or another.

## The seed for divergence 46

One generation from the divergence-45 seed (blake3 `bc634efa…`, 1,464,623
bytes, 898 binds). That seed compiling this source gave this seed: 1,467,962
bytes and 900 binds, sha256 `4ea709b3…`, blake3 `86532400…`, 142 s on arca.
The two binds added are `parse_eff_name` and the `TkSlash` constructor. This seed compiling
the same source reproduces it byte for byte (generation 2, 157 s), so it is
the fixed point. The g1 bind-count gate moves to 900.

## Codegen's SCC pass indexes its tables

**47 — a performance divergence; the output is the same bytes.** `cg_pass3`
orders a module's top-level lets by `cg_tarjan_scc` and then emits them in
source order, and both halves kept their tables as association lists. Tarjan's
index and lowlink tables (`ts_idx`, `ts_low`) took every insert through
`assoc_insert`, which filters the whole list first; the outer loop asked
`assoc_has` of the index list once per vertex; each visit looked its edges up
in the graph list; and the on-stack test scanned the stack. The emit walk then
looked each let up in the fq → SCC list, which holds the last SCC first, and
tested its representative against the list of SCCs already emitted. On a
module of N independent lets each of those is a scan over everything visited
so far, N(N+1)/2 entries: at N = 2,001, 2,003,001 `assoc_has` entries in
Tarjan, and 2,003,001 `assoc_lookup` and 2,003,001 `cg_name_in_list`
entries in the emit walk (a scratch probe that runs `cg_tarjan_scc` alone
and then the whole of `compile_program`, on the divergence-46 seed).

The tables are now `NameMap`s (divergence 28). `TState` holds the index,
lowlink and on-stack tables as `NameMap Nat`, set on entry and, for on-stack,
cleared as each SCC pops (`ts_mark_off`); `ts_update_low` rewrites the
lowlink only when the candidate is smaller, the one case where `min` changed
it. `cg_tarjan_scc` indexes the graph once (`cg_graph_index`, each vertex
bound to its first entry's edges, as `assoc_lookup` read the list), and
`cg_fq_to_scc_members` builds a `NameMap (List Nat)` where a later SCC's entry
replaces an earlier one's, as the newest-first list answered. `emitted` is a
`NameMap Nat`. Vertices are visited in the same order, edges in the same
order, and SCCs come out in the same order and the same lex-sorted members,
so the emitted text does not move.

**Measured** (4-core container under other agents' builds, dev profile,
cache off; steps from `compile_profile --prefix` with the counter, divergence
46's seed against this one; every point's `asm_blake3` is the same under
both):

| case | steps before | steps after | codegen before | codegen after |
|---|---:|---:|---:|---:|
| 2,001 independent lets, ¼ (19,702 B) | 240.9 M | 119.3 M | 167.8 M | 46.1 M |
| ½ (39,450 B) | 784.9 M | 239.2 M | 639.4 M | 93.7 M |
| whole (78,930 B) | 2,725.9 M | 480.7 M | 2,434.8 M | 189.5 M |
| sci `Fold`, 1⁄16 (10,998 B) | 121.8 M | 119.8 M | 20.7 M | 18.8 M |
| ⅛ (21,830 B) | 312.3 M | 291.2 M | 59.3 M | 38.2 M |
| ¼ (43,758 B) | 888.4 M | 806.1 M | 327.9 M | 245.6 M |
| ½ (88,013 B) | 1,924.7 M | 1,625.5 M | 783.5 M | 484.3 M |
| whole (176,188 B) | 6,022.1 M | 5,068.1 M | 3,464.4 M | 2,510.3 M |

On the independent lets the whole compile now grows as bytes^1.00 (1.75
before) and codegen as bytes^1.02 (1.93); `cg_tarjan_scc` alone takes
37.7 M steps at 667 lets and 116.6 M at 2,001 (187.3 M and 1,619.9 M
before), n^1.03 against n^1.96, and the emit walk's `assoc_lookup` and
`cg_name_in_list` entries fall to 4,740 and 0. On the sci fold the whole
compile fits k = 1.28 (1.34 before) and codegen 1.67 (1.82); the full module
takes 205 s where it took 303 s. (The full point reports `refused`, as before:
a single-module compile does not load `Cursor`.)

What is not linear yet: the sci fold's codegen window still holds 7.8 M
`assoc_remove` entries (9.0 M before), growing as bytes^1.53. They are not
Tarjan's own. A probe window around a first `cg_tarjan_scc` on that fold
counts them, because that call first forces the graph's lazily built edge
lists and the resolved bodies behind them; a second call on the same, now
forced, graph is Tarjan alone, and takes 101.0 M steps with 743
`assoc_remove` entries where it took 817.8 M with 1,200,948. What the first
call spends beyond that is 2,368.0 M steps under either seed. They are the
resolver's import filters, re-run as references are looked up; divergence 48
removes them.

**How the claim is held.** `tools/compiler-differential --old <divergence-46
seed>` over every tracked module but `Compiler.gls`, in two passes (the six
over 95 KB one at a time, for memory): 229 modules, 189 the same in every
byte, 40 refused by both, none differs. Every cell's `Fold` is among the
same, `servitor-surface.gls` and the triage and intent folds with them; the
sci fold, which compiled alone refuses for want of `Cursor` under both
seeds, gives the same assembler text at every prefix in the table. A
broken Tarjan can pass it: a seed whose `ts_mark_off` leaves popped vertices
marked on the stack emitted the same bytes as this one for the world,
calendar and settlement folds and all 21 self-host and gallowglass test
fixtures. Such a Tarjan leaves a vertex that names an earlier, finished SCC
on the stack and out of every SCC, and `cg_pass3_go` compiles a let with no
SCC entry as a singleton, which is what a singleton SCC compiles to; only a
mutual group shows it. Two module-gate tests hold the grouping now (x0k-plan,
`self-host.md` after the module gate):
`a_mutual_group_after_a_finished_one_compiles_whole` (`scc_groups.gls`:
groups that call lets already compiled, and lets that follow a group), which
that seed refuses (`line 14, column 47: unbound name odd`: `even` was
compiled alone), and `the_scc_pass_groups_every_graph_by_its_components`,
`cg_tarjan_scc` against reachability over 300 generated graphs, which that
seed fails at its third (`[[0], [], [0, 1]]`: vertex 2 in no group). This seed
compiling its own source gives itself (below), and `cargo test -p x0k-plan
--lib` passes on it (216 passed, 15 ignored), the g1 bind-count gate among
them, which read 903 against 900 until the count moved.

**Retires when** upstream's codegen keeps its SCC tables in maps.

## The seed for divergence 47

One generation from the divergence-46 seed (blake3 `86532400…`, 1,467,962
bytes, 900 binds). That seed compiling this source gave this seed: 1,471,085
bytes and 903 binds, sha256 `8f4ac5b5…`, blake3 `b21e65af…`, 182 s at 6.95 GB
peak. Four binds are added (`ts_on`, `ts_nat`, `ts_mark_off`,
`cg_graph_index`) and one removed (`ts_set_low`, folded into
`ts_update_low`). This seed compiling the same source reproduces it byte for
byte (generation 2, 160 s at 6.87 GB), so it is the fixed point. The g1
bind-count gate moves to 903, and the compiler-self benchmark set's seed and
source pins move with the seed. `COGS-MANIFEST.json`'s gallowglass block
still names the divergence-46 seed: `compile-cogs.sh` was not run with this
one, so it moves at the next `--refresh-pins`.

## The resolver's table and the globals list prepend what they do not hold

**48 — a performance divergence; the output is the same bytes.** Two tables
were built with `assoc_insert`, which puts the new entry in front of
`assoc_remove key` over the old list. That removal is lazy: each insert
leaves a filter over every older entry, and a walk down the list runs each
filter it passes. The scope resolver's bare → FQ table (`sr_collect_globals`,
then `sr_add_import_one` for each name a `use` imports) and codegen's
globals list (`globals_insert`) were both built so. A scratch compiler whose
`assoc_insert` call sites each called their own copy named the sites, on
the sci cell's `Fold` (176,188 B) under the divergence-47 seed: the import
filters took 7,795,143 `assoc_remove` entries (1,862.3 M steps) in the window
that forces the resolved bodies and the dependency graph, after the table
was already walked whole once: the 27 imported names sit in front of all
1,184 local entries, and their filters ran again as references looked names
up;
the local entries' own filters took 701,520 (167.5 M) and the imports' first
pass 451,206 (107.7 M); and the globals list's took 1,388,221 (330.6 M) in
emit and decode, where its scans run. That is the 2,368.0 M steps divergence
47 found behind `cg_tarjan_scc`'s first call, and the `assoc_remove` entries
(k ≈ 1.53) left in codegen's window.

Each table now prepends where the removal could change nothing. Every reader
of the resolver's table answers the first entry for a key (`assoc_lookup`)
or drops every entry for it (`assoc_remove`, an import two `use`s claim), so
a newer entry hides an older one as the removal did, and the table is built
with `Cons` (an import is added only when the lookup found no entry, so its
removal never had anything to remove). The globals list is scanned for the
last match as well as the first (`cg_find_first_fq_for_law_go`), so an older
entry must still go: `globals_insert` asks the by-name index, which holds a
key exactly when the list does, and prepends when it does not, removing only
for a key bound again. The lists hold the same entries in the same order as
before wherever a reader can tell, so the emitted text does not move.

**Measured** (4-core container under other agents' work, dev profile, cache
off; steps from a scratch probe that runs the phases in windows that each
force one thing first: parse, the resolver's table, the resolved bodies and
the dependency graph, `cg_tarjan_scc` on the forced graph, `compile_program`,
and emit with the host's decode; the divergence-47 seed against this one; the
assembler text is the same under both at every point):

| sci `Fold` | steps before | steps after | resolver table | bodies + graph | emit + decode | wall before | wall after |
|---|---:|---:|---:|---:|---:|---:|---:|
| ¼ (43,758 B) | 864.6 M | 578.4 M | 73.2 M → 3.1 M | 205.4 M → 34.0 M | 390.4 M → 345.6 M | 35 s | 27 s |
| ½ (88,013 B) | 1,743.2 M | 1,179.4 M | 138.5 M → 4.9 M | 410.7 M → 72.0 M | 801.2 M → 709.5 M | 72 s | 55 s |
| whole (176,188 B) | 5,295.4 M | 2,410.8 M | 329.9 M → 8.6 M | 2,371.7 M → 187.9 M | 1,832.2 M → 1,452.6 M | 230 s | 115 s |

Parse (404.7 M), `cg_tarjan_scc` (101.1 M) and `compile_program` (255.8 M)
at the whole fold are the same under both. The whole compile now fits k ≈
1.02 over these three points (1.30 before), and emit with decode k ≈ 1.03,
which is linear (its heaviest law is still `mod_nat_wild_succ`, 1.5 M
entries at the whole fold). What is not linear yet: the bodies and
graph window still grows as bytes^1.38 over the top half; 60.5 M of its
187.9 M steps are `assoc_lookup` (280,257 entries), the resolver's table
among the lists it walks, not attributed further.

**How the claim is held.** `tools/compiler-differential --old <divergence-47 seed>` over every tracked module but `Compiler.gls`, in two passes (the six over 95 KB one at a time, for memory): 230 modules, 190 the same in every byte, 40 refused by both, none differs. Every cell's `Fold` is among the same but sci's, which
compiled alone refuses for want of `Cursor` under both seeds and gives the
same assembler text at every point in the table; `servitor-surface.gls` and
`scc_groups.gls` are among the same too. This seed compiling its own source
gives itself (below), and `cargo test -p x0k-plan --lib` passes on it (218
passed, 15 ignored), the g1 bind-count gate among them at 903, unmoved: the
change adds no binding.

**Retires when** upstream's resolver keeps its table in a map, or its
association lists stop filtering on insert.

## The seed for divergence 48

One generation from the divergence-47 seed (blake3 `b21e65af…`, 1,471,085
bytes, 903 binds). That seed compiling this source gave this seed: 1,471,548
bytes and 903 binds, sha256 `4f13d647…`, blake3 `b1fc8017…`, 152 s at 6.88 GB
peak (182 s for the divergence-47 generation). This seed compiling the same
source reproduces it byte for byte (generation 2, 150 s at 6.75 GB), so it is
the fixed point. The compiler-self benchmark set's seed and source pins move
with the seed. `COGS-MANIFEST.json`'s gallowglass block still names the
divergence-46 seed, as it did for 47: `compile-cogs.sh` was not run.

**49 — a binder spelled like a later let is no dependency on it.**
`cg_build_dep_graph` drew an edge from a let to every candidate whose FQ or
short tail appeared anywhere in its body, as an `EVar`, whatever bound it.
A lambda parameter, a `let`, a do-bind, a match arm's variable or a fix's
parameter spelled like a later top-level let was read as a reference to that
let. When the later let reaches back to the earlier one through the calls
it makes, the false edge closes a cycle, and `cg_tarjan_scc` returns the two
as one mutual group. `cg_pass3` compiles a group where its first member
stands in the source, so every let defined between the first member and the
others is not yet bound when the others compile, and the compile is refused
with an unbound name for one of those lets. The refusal is located at that
let's first occurrence in the source, which is its own definition, so it
reads as though the definition itself were wrong.

The minimal pair, refused under the divergence-48 seed:

    let first = λ last → last
    let helper = λ n → n
    let last = λ n → first (helper n)

`unbound name helper`: `first`'s parameter `last` drew the edge first → last,
`last` calls `first`, so {first, last} compiled at line 1, before `helper`.
Rename the parameter and it compiles. The trigger cell's fold met it at
scale: `with_missed`'s parameter is named `fired`, `fired` reaches
`with_missed` through `fired_at` and `fired_after`, so the four compiled as
one group at `with_missed`, and every helper `fired`, `fired_at` or
`fired_after` called had to stand above `with_missed`. Moving `clock_failed`
just before `fired` was refused as `unbound name clock_failed` at its own
definition; renaming `with_missed`'s parameter, alone, made that order
compile.

The graph now reads `cg_raw_free`, the walk that already knows every binder
(and that reads handler op-arm bodies, which the old one-walk collector
skipped), so a body's edges are exactly the names free in it. That walk
replaces divergence 14's name collector, whose three laws go. A module
whose bodies shadow no later let has the same graph, the same groups and
the same bytes; a module that does now compiles each falsely joined let on
its own.

What stays as it was: `cg_pass3` emits in source order, so a let must still
follow the lets it references outside its own mutual group (spec 02 §2.3
says groups are emitted in topological order; the self-hosted compiler and
the bootstrap both emit at the first member's source position). A genuine
mutual group's members' other dependencies must stand above its first
member. Divergence 52 lifts both: groups are now emitted in dependency
order.

**50 — a lifted lambda captures the self of the let that holds it.** A
lambda inside a law's body is lifted to a law of its own
(`cg_compile_lam_lifted`), whose slot 0 is itself, not the enclosing law.
The lifted law's environment carried no self (`None`) and captured only the
enclosing locals, so a call to the enclosing let inside the lambda fell to
the globals, where the let being compiled is not yet bound, and was refused
as unbound:

    type Step = | Done Nat | Request Nat (Nat → Step)
    let paged = λ n acc → Request n (λ v → paged v acc)

`unbound name paged`. Wrapped in a match arm it compiled, because an arm's
lifted law takes the self as a parameter (`cg_make_pred_succ_law`), and the
lambda inside then captured it as a local; context-assembler's briefing
worked around it that way. The lifted lambda now exposes the enclosing self,
slot 0 where it is lifted, under its FQ and its short tail before it
collects its captures — `cg_compile_fix`'s idiom — so the body captures it
when it names it free. A self name the enclosing law already binds as a
local keeps that binding, and a lambda that does not name the let captures
exactly what it captured before.

**How the two are held.** `x0k-plan`'s `selfhost::module_gate`:
`a_binder_that_shadows_a_later_let_is_no_dependency_on_it` (a parameter, a
`let` and a match arm each shadowing a later let, with the helper it calls
between) and `a_lifted_lambda_calls_the_let_that_holds_it` (a continuation
calling its let with a free local beside it, and through a further lambda).
Both were refused under the divergence-48 seed, `unbound name helper` and
`unbound name count`, and answer under this one. `tools/compiler-differential
--old <divergence-48 seed>` over every tracked module: 252 modules, 208 the
same in every byte, 42 refused by both, 2 differ, none timed out, and the
fixed point holds. The two that differ are divergence 49's falsely joined
groups, and nothing else in them moves: the trigger cell's `Fold`
(`with_missed`, `fired_after`, `fired_at`, `fired`, joined by
`with_missed`'s parameter `fired`) and `Editing.SummonRouting` (`ready`,
`fresh`, `invalid_choice`, `choose`, `route`, joined by `ready`'s parameter
`route`), each now compiled let by let. No tracked module had a lifted
lambda calling its let, since every one was refused.

**Retires when** upstream's dependency graph reads free names and its lifted
lambdas capture the enclosing self.

## The seed for divergences 49 and 50

One generation from the divergence-48 seed (blake3 `b1fc8017…`, 1,471,548
bytes, 903 binds). That seed compiling this source gave this seed: 1,446,286
bytes and 902 binds, sha256 `089be8a2…`, blake3 `ba06b416…`, 77 s. This seed
compiling the same source reproduces it byte for byte (generation 2, 70 s),
so it is the fixed point. Compared bind by bind with the divergence-48 seed,
it differs in exactly the binds the two divergences edit, add or remove:
`cg_deps_for_body` and `cg_compile_lam_lifted` changed;
`cg_lam_capture_self` and `cg_bind_slot0_unless_local` added;
`cg_var_names`, `cg_vn_dispatch` and `cg_vn_arms` removed. `Compiler.gls`
shadows no later let with a binder that closes a cycle and no lifted lambda
in it names its let, so its own compile is otherwise unchanged. The
benchmark set's seed and source pins move with the seed; its baselines were
not re-recorded. `COGS-MANIFEST.json`'s gallowglass block still names the
divergence-46 seed: `compile-cogs.sh` was not run.

## A let whose name the module already defines is refused

**51.** Two lets of one name, or a let named like one of the module's
constructors, bind the same `Module.name`, and the compiler took neither as
an error. Pass 3 compiled the first let a walk over the source reached and
passed over the second, which never reached the output; a let against a
constructor emitted two `#bind`s of the one symbol, and a use named
whichever was bound when the use compiled:

    type T = | Foo | Bar
    let main = Foo
    let Foo = 1

answered 0, the constructor, and with `main` moved below the let, 1. Which
definition a use names turned on the order bindings are emitted in, and
divergence 52 changes that order, so this refusal comes first: the operator
allowed forward references on the condition that two definitions of one
name stay refused. The bootstrap's `scope.py` refuses both shapes
(`duplicate definition of 'f'`).

Pass 3 now walks the declarations once before it compiles anything
(`cg_duplicate_refusals`), starting from every constructor's FQ
(`cg_con_fqs`), and binds each let whose FQ is already defined to a
reference under the new `__glserr__.duplicate` marker, prepended so it is
the first refusal in the text. The host names it with both places, the
second definition first: ``line 3, column 5: `f` is defined twice, first at
line 1, column 5`` (`selfhost::definitions` finds a line-initial `let`, a
constructor after a `|` in a `type` declaration, and a record type's own
name, since codegen keeps no positions). A let the parser already refused
is named `__glserr__`, one per refused declaration, and is passed over, so
its own refusal is the one reported. A let named like an external item
(`Reaver.BPLAN.add`) or an effect operation (`Module.Eff.op`) is no
duplicate: those bind under their own prefix, the resolver reads a bare use
as the module's let, and the order of emission cannot change that. A let
over a class method is no duplicate either, as in the bootstrap: a class
declaration binds no value. Two constructors of one name are not refused
here; pass 1 binds every constructor before any let, so the order this
work changes never reaches them.

Two tracked modules defined a name twice, each a copy of a constant: the
intent cell's fold (`k_to`, in `#advance-facts` as well as earlier) and the
triage cell's fold (`v_answered`, in `#program-effect` as well). The second
copy, which never reached the output, is deleted from each chapter; each
module compiles under the new seed to exactly the bytes the old seed gave
it, so no cell's seed moves.

**How it is held.** `x0k-plan`'s `selfhost::module_gate`:
`a_name_defined_twice_is_refused_naming_both_places` (a let twice with a
use between, a let against a constructor, a let against a record type) and
`a_let_named_like_an_external_item_or_an_operation_is_no_duplicate`. The
first compiled all three sources under the divergence-50 seed and refuses
each, naming both places, under this one. `tools/compiler-differential
--old <divergence-50 seed>` over every tracked module, with the two
duplicates deleted: 254 modules, 212 the same in every byte, 42 refused by
both (each with the same refusal as before), none differ, none timed out,
and the fixed point holds. Before the deletion the two folds were the only
modules that differed, refused for their duplicates.

**Retires when** upstream's codegen refuses a duplicate top-level name.

## The seed for divergence 51

One generation from the divergence-50 seed (blake3 `ba06b416…`, 1,446,286
bytes, 902 binds). That seed compiling this source gave this seed:
1,450,736 bytes and 906 binds, sha256 `3b74d2fb…`, blake3 `dea2ac12…`,
76 s. This seed compiling the same source reproduces it byte for byte
(generation 2, 75 s), so it is the fixed point. It adds four binds:
`nn___glserr___duplicate`, `cg_con_fqs_go`, `cg_con_fqs` and
`cg_duplicate_refusals`, and `cg_pass3` changes. The benchmark set's seed
and source pins move with the seed; its baselines were not re-recorded.
`COGS-MANIFEST.json`'s gallowglass block still names the divergence-46
seed: `compile-cogs.sh` was not run.

## Binding groups are emitted in dependency order

**52.** Spec 02 §2.3 says the groups Tarjan's algorithm finds are emitted in
topological order, so that every definition's dependencies are pinned when
it compiles. `cg_pass3` walked the source and compiled each group where its
first member stood, so a let could only call lets above it or inside its own
group:

    let a = λ x → b x
    let b = λ y → y

was refused `unbound name` for `b`, and so was every let a mutual group's
members called that stood below the group's first member (`even` and `odd`
calling a `mark` defined after them: ``unbound name `mark` ``). Authors
ordered their files by hand around it.

The walk is the same; what it does at a group changed. `cg_emit_deps`, given
the reached let, looks up its group, and if no member has been emitted,
marks it, emits first every group its members depend on that is not yet
emitted (the same call, depth first, so each comes out after its own
dependencies: a topological order of the groups Tarjan found), and then
compiles the group (`cg_compile_group`, the one-group compile the walk's
two branches used to inline). A group compiled ahead of its place is passed
over when the walk reaches it, as a group already emitted always was. A
forward-emitted singleton compiles its own declaration
(`cg_decl_index`, the first declaration of the name, which is the one the
walk would have reached). A module whose lets only call lets above them, or
inside their own group, finds every dependency already emitted, so the walk
emits exactly what it did, in the same order, and its bytes do not move.

What stays: a use names the same definition whatever the order. The
resolver reads a bare name as the module's own let before codegen runs
(a let named like an external item or an effect operation is the let, above
it or below), and a name defined twice is refused before any let compiles
(divergence 51), which is the condition the operator set for allowing
forward references. A name no let binds is refused as before, located at
its first reference, even when the let holding it compiles ahead of its
place. An instance's members still compile where the instance stands: the
dependency graph holds lets only, so a let an instance member calls must
stand above the instance.

**How it is held.** `x0k-plan`'s `selfhost::module_gate`:
`a_let_calls_a_let_defined_below_it` (a chain of three forward calls under a
value let, and a bare use above a let named like an external item),
`a_mutual_group_calls_a_let_defined_below_it`, and
`a_forward_reference_binds_nothing_the_module_does_not_define_once` (an
unbound name in a forward-emitted let is refused at its own place, and a
forward reference to a name defined twice is refused for the duplicate).
Under the divergence-51 seed the first two were refused (``unbound name
`Probe_Forward_first` ``, ``line 4, column 37: unbound name `mark` ``) and the
third's unbound case named `second` (``line 1, column 21``); under the
divergence-50 seed its duplicate case was ``unbound name `Probe_Unbound_f` ``.
`tools/compiler-differential --old <divergence-51 seed>` over every tracked
module: 254 modules, 212 the same in every byte, 42 refused by both (each
with the same refusal as before), none newly compiled, none differ, none
timed out, and the fixed point holds. No tracked module was refused only for
a forward reference.

**Retires when** upstream's codegen emits groups in dependency order.

## The seed for divergence 52

One generation from the divergence-51 seed (blake3 `dea2ac12…`, 1,450,736
bytes, 906 binds). That seed compiling this source gave this seed:
1,456,585 bytes and 911 binds, sha256 `b026c7bc…`, blake3 `464c1342…`,
116 s. This seed compiling the same source reproduces it byte for byte
(generation 2, 114 s), so it is the fixed point. Compared bind by bind with
the divergence-51 seed, it differs in exactly the binds this divergence
edits or adds: `cg_pass3` and `cg_pass3_go` changed; `cg_decl_index_go`,
`cg_decl_index`, `cg_group_deps`, `cg_compile_group` and `cg_emit_deps`
added. The benchmark set's seed and source pins move with the seed; its
baselines were not re-recorded. `COGS-MANIFEST.json`'s gallowglass block
still names the divergence-46 seed: `compile-cogs.sh` was not run.
