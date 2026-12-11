# SPEC.txt, annotated: what the rules decide and what they leave open

```turtle folio:document
implementation:plan-vm\/spec-commentary a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "PLAN's specification read against its own claim to be complete: the gaps ranked by what they change for a durable-execution substrate (pin identity first, then cost, the primitive layer, effects and divergence), then every rule of `SPEC.txt` in order with each adjudication glossed beside the rule it governs, and the rulings no rule governs grouped under the gap they fall in." ;
    x0k:concerns "plan", "specification", "conformance", "adjudication", "identity", "cost" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:2ed3a997-b7c5-332d-4aee-87e09b211d6a ;
    x0k:cites implementation:plan-vm\/adjudications,
        implementation:plan-vm\/contract,
        wiki:plan-plunder .
```

`upstream/SPEC.txt` is PLAN's specification: a page of rules in a one-off
pseudocode, then prose. The prose says "These rules constitute a complete
specification." This page reads the rules against that claim, using the
record of every disagreement between our evaluator and the reference
engines ([adjudications](adjudications.md "x0k:implementation/plan-vm/adjudications")).

Part 1 ranks what the specification leaves undecided by how much each gap
matters. Part 2 walks the rules in order and puts each ruling beside the
rule it governs. Part 3 holds the rulings that no rule governs, grouped by
the gap they fall in. A gloss here is a summary. The ruling, its evidence
and its vector stay in the ledger, which is the only home for them; a new
ledger row gets its gloss here in the same change.

Rule ids (E1, S2 and so on) are the contract's
(`contract.md` § "Traceability: every rule in `SPEC.txt`"). The engines
are reaver (Sol's Haskell evaluator, whose `Plan.hs` is the reference for
the primitive layer), marduk (Gallowglass's Python evaluator), legacy
(`bplan.py`, retired) and plan-vm (ours, the `x0k-plan` crate).

The ledger holds 42 rows under 36 numbers. D-004 and D-005 were never
written, and a code comment that cites a D-005 points at nothing (D-035
records it).

## Part 1: what the specification leaves open, ranked

Every language specification leaves details undefined; one that left none
would be an implementation. The useful question is which gaps change
something a program, or another machine, can observe. PLAN sets a high bar
for itself here. Its prose says PLAN replaces JSON and IPLD, with values
distributed across the network by content addressing. x0k relies on a value
replaying bit-exact on any assembly. Measured against those uses, the gaps
rank as follows.

### 1. Identity: a pin has no specified name

The prose promises content addressing. The rules contain no hash, no byte
encoding, and nothing on how far a pin's interior is reduced before it is
named. Each engine filled the gap its own way:

| Engine | Hash | Taken over |
|---|---|---|
| reaver | SHA-256 | the printed value; printing forces the pin's whole interior (D-031) |
| Gallowglass, plan-vm | BLAKE3-256 | the seed bytes of the constructed form (D-022); Gallowglass's bootstrap falls back to SHA-256, with a warning, when `blake3` is missing (`bootstrap/pin.py`) |
| xocore's native runtime | CRC32, an integrity check and not an identity | heap objects as persisted ([[plan-plunder]]) |

Two engines that agree on every reduction can therefore give the same value
different names. Content addressing, deduplication, jet matching by pin id
and sharing values between machines all key on the name, so this gap
reaches every use of PLAN that crosses a machine.

What x0k decided: two codecs with two identities. The data codec, which
journals hash, names the reduced form; the seed codec names the constructed
form (D-022). A pin whose interior is a redex cannot be built by evaluation,
and its bytes are refused at decode (D-034). A `<1>`-headed spine that the
seed format cannot tell apart from a law is refused at save (D-035). A seed
whose evaluation fails loads as a typed error, never a value (D-027). The
price is disagreement with reaver on every pin that holds a redex.

### 2. Cost: the rules fix sharing and nothing else

SPEC.txt says more about cost than most specifications do. `o#x` overwrites
a node in place, so a redex reached from k places is reduced once. An
engine that ignores this is not just slower. Ours re-reduced per reference,
and lexing cost about seven times more per token, compounding as k to the
depth (D-019).

Beyond sharing the rules are silent. There is no unit of cost, no algorithm
or bound for any primitive, and no statement about resources. Nats are
unbounded and machines are not, so running out of a resource becomes part
of what a program means. A shift past a machine word answers where the
answer is certain and refuses the rest as a resource (D-036); reaver
answers some of the same shifts and exhausts its heap on others. The rules
also hold a deliberate non-terminating rule, `E[<>] = E[<>]`, so no engine
can promise termination (D-012a).

The consequence: a program can be portable in its answer and not in its
time or memory, which in practice is not portable. Replay under a step or
memory budget agrees across engines only if cost is specified. Sol's 2026
notes reach the same conclusion, that each primitive's algorithm and
asymptotic cost belong in the specification ([[plan-plunder]], § "Design
directions in Sol's notes").

What x0k decided: in-place update whose state ends at a segment boundary,
so each segment opened from the same capture performs the same reductions
(D-022(b)); an evaluation memo bounded by liveness (D-021); a resource
refusal is a typed error, never an answer (D-036); and a cost column for
every primitive (`contract.md` § "Every primitive's contract: answer,
edges, cost").

### 3. The primitive layer: what programs call is not in the rules

SPEC.txt has nats and three core operations behind `<0>`. Arithmetic,
comparison, bit operations, `Trace`, `Force`, `Hd`, and law and pin
construction by name all live in BPLAN, upstream's opcode 66. Host
operations live in RPLAN, opcode 82. Neither is in SPEC.txt. Reaver's
`Plan.hs` defines BPLAN by Haskell pattern matching and inherits GHC's
behaviour wherever it says nothing. Every compiled Gallowglass program
depends on this layer, so "frozen" covers less than programs rely on.

Most BPLAN rows resolved once read against `Plan.hs` (D-002, D-008, D-013,
D-028, D-030). Two are cases `Plan.hs` does not decide either. Division by
zero crashes reaver's host with an exception no PLAN program can catch;
it was ruled ambiguous, and plan-vm answers 0 as marduk and legacy do
(D-029). `Force` was weak head here and deep in reaver; it was ruled deep
(D-037). x0k's own extension to the layer, decimal fixed point, left it
for Gallowglass laws with jets (D-020, D-026, D-033).

### 4. Effects: outside by design

The rules define a pure evaluator. Every way a program touches the world is
outside SPEC.txt: XPLAN's system calls in the native runtime, RPLAN in
reaver. So whether a program that does I/O is deterministic is not a
property of PLAN at all. One row lands here: our opcode 82 answered 0 to
every request, so a clock read returned an invented number; it now refuses
(D-018).

x0k's answer is architectural, not a ruling. An effect is a calling
convention between a host and an ordinary PLAN value, and the journal
records its result (`architecture:gallowglass-substrate`, § "Effect and
resumption semantics are conventions above the specification").

### 5. "Unmatched patterns diverge"

The prose says an unmatched pattern diverges. Divergence is
non-termination, which no caller can observe, so an engine may report it
as an error instead; marduk does, and D-012a and D-014 grant the licence.
Every engine therefore chooses, case by case, between looping, refusing
and answering. Answering is the one wrong choice, and it recurred: a
dropped argument or an invented value returned with no signal (D-001b,
D-006, D-008, D-014, D-018). x0k's rule is to refuse with a typed error.

### 6. The copies of the frozen text disagree

The tree carries three copies of the specification from the same upstream
commit, and they differ in one rule. `SPEC.txt` writes L1 as
`Line(1 v b) = Ev; Eb; Iei#Rnev; L(i+1)neb`. `SPEC-1c.txt` and
`SPEC-2c.txt` write `Line(1 v b) = Ev; Iie#Rnev; L(i+1)neb`: the same
step without `Eb;`. The argument order of `I` follows each copy's own
notation, but the missing `Eb;` is a difference in what the rule does. No
row has adjudicated it. The contract checks its rules against `SPEC.txt`
alone, and D-001's check that "four copies agree verbatim" covered the
S rules only.

### What was not a gap

Most rows were not gaps. The rule was clear and an engine misread it, and
upstream's engines did so too: marduk passes a law's name where the rule
it quotes in its own docstring passes the arity (D-010, D-023), and it drops
the `+1` from law arity (D-009, D-024). Ours did it more often (D-001b,
D-003, D-006, D-007, D-014, D-015, D-019). The core reduction rules held
up: reaver agrees with plan-vm on all 25 corpus vectors it can express
(D-000c). Several later disagreements were printers, not evaluators
(D-032).

| What decides | Rows | Count |
|---|---|---|
| `SPEC.txt`, and an engine misread it | D-001, D-001a, D-001b, D-003, D-006, D-007, D-009, D-010, D-012a, D-014, D-015, D-019, D-023, D-024, D-032 | 15 |
| `Plan.hs`, for the primitive layer | D-002, D-008, D-013, D-025, D-028, D-030 | 6 |
| nothing: primitives and extensions | D-018, D-020, D-026, D-029, D-033, D-036, D-037 | 7 |
| nothing: identity, codecs and seeds | D-011, D-022, D-027, D-031, D-034, D-035 | 6 |
| nothing: the machine's resources | D-021 | 1 |
| no semantic question: evidence and harness | D-000, D-000b, D-000c, D-000d, D-012, D-016, D-017 | 7 |

## Part 2: the rules, annotated

Each group quotes its rules verbatim from `SPEC.txt`, says what they do,
and glosses every ruling the group governs. Statuses are `ruled` unless a
gloss says otherwise.

### E: evaluate to weak head

```
E[o:(f x)] = Ef; Ho(Af)
E[<>]      = E[<>]
E[o]       = o
```

An application evaluates its head, then asks H what to do given the head's
remaining arity. A hole loops forever. Anything else, a pin included, is
already a value.

- **E1, D-003.** A stuck application, one whose head's arity is not 1
  after evaluation, comes back untouched; its argument is not forced.
  Legacy and plan-vm forced it, and marduk was right. The difference is
  visible in the result, not only in the cost, and 18 of the fuzz lane's 28
  divergences came from it (D-000b).
- **E1, D-016.** A depth vector that nested through arguments stopped being
  deep once D-003 stopped forcing them. It now nests through the head. A
  stale expectation, not a regression.
- **E1 and E3, D-032.** Every engine leaves a stuck argument and a pin's
  interior unforced. The apparent disagreements came from printers that
  force what they print. Comparisons now meet at deep normal form, and the
  depth E stops at is checked only through vectors that answer a nat.
- **E2, D-012a.** A specification with a deliberately non-terminating rule
  cannot make "a tail loop is refused" a conformance property. That
  contract was deleted, not repaired.
- **E2, D-014.** We had no hole value, so a self-referential `let` returned
  its own de Bruijn index as a literal. The rule says the reduction never
  completes. marduk reports the loop as an error; plan-vm now refuses.
- **E3, D-007.** plan-vm normalized inside pins. The rule returns a pin as
  itself. Fixed.

### A: arity

```
A(f x)     = Af-1
A{a m b}   = a
A<{a m b}> = a
A@         = 0
A<i>       = 1
```

Arity is how many more arguments a value takes before it runs. Application
subtracts one, floored at zero. A law's arity is its `a`, pinned or not. A
nat's is 0, and any other pin's is 1. No ruling governs this group
directly, but A2 fixes `a` as the arity field, and that decides D-010
under C2.

### C: the eliminator

```
Cp____<i>     = p i
C_l___{a m b} = l a m b
C__a__(x e)   = a x e
C___z_0       = z
C____m(o:@)   = m (o-1)
```

One eliminator with five handlers, chosen by the shape of the value: pin,
law, application, zero, successor. S3 reaches it.

- **C2, D-010 and D-023.** marduk hands the law handler the name before the
  arity, contradicting the rule in its own docstring. The rule decides
  `l a m b`, and vector v18 is frozen at the arity.

### N: coerce to a nat

```
N[x:@] = x
N[_]   = 0
```

Anything that is not a nat counts as 0.

- **D-002.** Legacy unwrapped a pin around a nat. `Plan.hs`, and N one
  layer down, coerce it to 0. The unwrap was a bootstrap compiler's fossil
  and is gone.

### H: run when saturated

```
Ho1 = o#Xoo; Eo
Hoa = o
```

At arity 1 the spine is saturated: execute it, overwrite the node with the
result, and evaluate that. At any other arity, return the node unchanged.
`o#` is the only place cost enters the rules, because it makes reduction
shared.

- **H1, D-019.** Our machine built new values in place of updating, so a
  redex reached k times was reduced k times, which compounds exponentially.
  Fixed with a memo.
- **H1, D-021** (`closed`). That memo held everything it saw, about 70
  times reaver's memory on the compiler's own source. Closed by a memo
  bounded by liveness.
- **H1, D-022(b).** In-place update may not change identity: constructor
  fields are written once and the result is kept beside them. Update state
  ends at a segment boundary, so cost repeats per segment.
- **H2.** See D-003 under E.

### J: build a law

```
Jamb = Eb; Baa0bb; {a m b}
```

Build a law of arity `a`, name `m` and body `b`, after evaluating the body
and running the `let` pre-pass over it.

- **D-009 and D-024.** S2 hands J `Na+1`; marduk passed `Na`. The rule
  decides, and vector v29 is frozen at arity 3.

### I: index the environment

```
I[e x, 0] = x
I[e x, n] = Ie(n-1)
I[_, _]   = 0
```

Count back from the end of the environment. No ruling governs this group.
I3 is the contract's one uncovered rule, believed unreachable from
well-formed reduction and not demonstrated to be.

### R: instantiate a law body

```
Rne(b:@) | b<=n = Ie(n-b)
Rne(0 f x)      = Ef; Ex; (Rnef Rnex)
Rne(0 x)        = Ex; x
Rnex            = x
```

A nat no larger than `n` is a variable. `(0 f x)` builds an application,
`(0 x)` quotes `x`, and anything else is a constant.

- **R2, D-015.** The rule constructs an application; it does not run one.
  Ours ran each application as soon as its spine saturated, so instantiating
  a body executed branches the program had not chosen.

### S: the core dispatcher

```
S0(0 i)           = Ei; <i>
S0(1 a m b)       = Ea; J(Na+1)mb
S0(2 p l a z m o) = Eo; Cplazmo
```

The dispatcher behind `<0>`, with three inner operations: pin, law and
eliminate. Only `S0` is defined, so `<0>` is the only core opcode.

- **D-001, D-001a, D-001b.** Legacy treated `<0>`, `<1>` and `<2>` as
  outer opcodes for pin, law and eliminate. The rules have one outer opcode
  dispatching on an inner one, and both engines that carry the
  specification reject the legacy form. Nothing on the live compile path
  emits it, so it was deleted, not kept as a mode (D-001a). After the
  switch, plan-vm still quietly mis-evaluated the specification's form
  (D-001b). Fixed.
- **D-006.** plan-vm dropped any surplus arguments to `S0`. It now refuses.
- **S1, D-031.** (a) The BPLAN `Pin` shortcut beside the core path was
  deleted with D-028's `Law` shortcut. (b) S1 takes a pin's interior to
  weak head and no further, while reaver forces it fully because it hashes
  the printed value. Ruled ambiguous, with no change; identity is D-022's.
- **S1, D-034.** S1 evaluates `i` before wrapping it, so no evaluation
  builds a pin whose interior is a redex. Bytes that describe one are
  refused at decode.
- **S2, D-028.** The BPLAN twin of S2; see Part 3.
- **D-035.** Under these rules `(<1> n a b)` has no meaning. The seed
  format, written in the legacy reading where `<1>` builds a law, gives it
  a law's bytes. Saving one is refused.

### B: allocate `let` slots

```
Baneb(1 _ k) = Ek; B[a,n+1,(e <>),b,k]
Banebx       = Laneb
```

Before a body runs, each `let` adds a slot to the environment holding a
hole.

- **B1, D-014.** See E2. Without a hole value there was nothing for the
  slot to hold.

### L: fill `let` slots

```
Line(1 v b) = Ev; Eb; Iei#Rnev; L(i+1)neb
Linex       = Rnex
```

Fill each slot in place with its instantiated value, which ties
self-reference into a knot. The other two copies of the specification
write L1 without `Eb;` (Part 1, gap 6).

- **D-014.** The knot is what a self-referential `let` relies on.

### X: execute a saturated spine

```
X[<o:@> x, e]   = Ex; Sox
X[f x, e]       = Xfe
X[{a m b}, e]   = Baaebb
X[<{a m b}>, e] = Baaebb
```

Walk the spine to its head. A pinned nat `o` hands its argument to `So`; a
law, pinned or bare, runs its body. Only `S0` exists, so a pinned nat other
than 0 has no rule here. Upstream's extensions attach at exactly this
point: `<66>` is BPLAN and `<82>` is RPLAN (Part 3).

- **D-034 and D-032.** No X rule executes a pin holding an application,
  which is the first of D-034's reasons for refusing such pins.

### The prose conventions

- **"The F rule is what drives the system."** No rule named F appears in
  any copy. E is the whole evaluator, and none of the rules evaluates deep.
  Deep normal form is a read-back (D-032), and BPLAN `Force` is the one
  deep operation (D-037).
- **"Unmatched patterns diverge."** Part 1, gap 5.
- **"o#x mutates o in place."** H1, and Part 1, gap 2.
- **"Subtraction on natural numbers is truncating."** Used by A1 and C5. No
  ruling.

## Part 3: rulings no rule governs

### BPLAN, opcode 66

- **D-002.** Arithmetic coerces a pin to 0, as `Plan.hs` does.
- **D-008.** Every named operation takes an exact argument count. Dropping
  the surplus was the silent-answer shape again.
- **D-013.** `Trace` evaluates the value it prints. All three references
  agreed against us.
- **D-020, D-026, D-033.** Decimal fixed point began as an x0k extension of
  opcode 66 (D-020) and was frozen there (D-026). It is now a Gallowglass
  prelude module, `Core.Fixed`, accelerated by jets keyed on its laws' pin
  ids; opcode 66 has no `Fixed` names (D-033). Both earlier rows are
  superseded.
- **D-025, D-028.** A shortcut for a bare-nat `Law` spine dropped the `+1`
  and evaluated nothing. It is deleted, and `Plan.hs`'s rule applies: three
  fields forced, arity `a+1`. D-025 is superseded by D-028.
- **D-029.** Division and modulus by zero are ambiguous. plan-vm answers 0.
- **D-030.** `Hd` returns the head of the whole spine, as reaver and marduk
  do, not one application level.
- **D-036.** A shift count past a machine word: `Rsh x c` and `Lsh 0 c`
  answer 0; `Lsh x c` with `x` above 0, and `Bex c`, refuse as a resource.
- **D-037.** `Force` normalizes its whole argument, refusing where any part
  refuses, as reaver does.

### RPLAN, opcode 82

- **D-018.** Host operations (`Input`, `Output`, `Warn`, `ReadFile`,
  `Print`, `Stamp`, `Now`) refuse as unimplemented, matching marduk. A stub
  that answered 0 let a program compute with an invented clock.

### Codecs and seeds

- **D-011.** Three round-trip tests were parity gates in disguise. Our
  seeds keep sharing that legacy loses, which follows from D-003. The
  behaviour was right and the tests were rewritten under the ruling.
- **D-022(a).** Two codecs, two identities: reduced form for journals,
  constructed form for seeds and pin ids. Part 1, gap 1.
- **D-027.** A load whose evaluation fails answers the evaluation's own
  error.
- **D-031(b), D-034, D-035.** See S in Part 2.

### The machine's resources

- **D-019, D-021, D-036.** See H in Part 2, and Part 1, gap 2.

### Evidence and harness rows

These record runs and corrections, not readings of the rules.

- **D-000.** Legacy and marduk agree on 16 of 23 vectors: weak-head
  reduction, de Bruijn law bodies and BPLAN arithmetic.
- **D-000b.** The fuzz lane is saturated at this pin. All 28 minimized
  divergences trace to D-003, D-001b and D-002. Saturated is not the same
  claim as conformant.
- **D-000c.** Reaver agrees with plan-vm on all 25 corpus vectors it can
  express, refusals included.
- **D-000d.** Six of six compiler bindings our reader loaded trace
  identically under reaver.
- **D-012.** The contract suite still contracted for legacy. Its ten
  failures mapped onto rulings already made, and its one hang became
  D-012a.
- **D-016.** See E1 in Part 2.
- **D-017.** The compiler appeared to emit only `@boot`. The probe had
  passed source bytes without their length pair; the evaluator was fine.
  Reaver reproduced the vendored `Compiler.plan` byte for byte.
