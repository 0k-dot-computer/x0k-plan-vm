
# The contract: what this evaluator promises, stated on its own

```turtle folio:document
implementation:plan-vm\/contract a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "What the evaluator promises, stated clause by clause from the frozen PLAN core, natural-number algebra, the codecs and the machine's own invariants, each clause projected to a test, with the frozen corpus and the on-demand oracles beside it." ;
    x0k:concerns "plan", "gallowglass", "contract", "verification", "property-tests", "hardening" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/vm-server,
        implementation:plan-vm\/codec,
        implementation:plan-vm\/adjudications ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:1a40dabf-e176-40df-9bce-a2f2b009f8ee,
        intent:8deafb84-7b06-4c72-a140-705422432e19 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "tests/contract.rs" .
```

The differential harness once held this engine byte-equal to the legacy
Python evaluator, and that was precisely its limitation as a contract.
An oracle-defined contract cannot outlive its oracle: once the Python
lane is deleted, "matches bplan.py" stops meaning anything checkable.
That day came on 2026-09-26. This chapter states what the evaluator
promises **independently** — from the frozen PLAN core, from natural-
number algebra, from the codec and seed definitions, from the machine's
own invariants — and derives a test from each clause. The clauses are
normative, and the tangled suite (`tests/contract.rs`) is their
projection. What the retired lane checked is kept as a frozen corpus
(§ "The frozen corpus"), and an independent oracle runs on demand
(§ "When the independent oracle runs"). A clause the suite cannot check
is stated with its reason; an unstated behavior is not promised.

Two register notes before the clauses. First, several laws canonize
reference *quirks* — the quoted-pin nat leak — because compiled code on
the network depends on them; a quirk
stated and tested is a contract, a quirk merely inherited is a trap.
Second, everything here holds *modulo resource limits*: the evaluator
may refuse with an error where limits bite, and the failure-taxonomy
clauses pin that refusal is always an `Err`, never a panic and never a
wrong answer.

The suite opens with the small kit the clauses share — the law-body
constructors from the machine chapter and a seeded generator for
data values (nats and application spines), splitmix64 so every case is
reproducible from the printed seed:

<a name="chunk-contract-prelude"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#contract-prelude`</sub>

```rust {#contract-prelude}
//! Contract suite: each test derives from a stated clause of
//! the contract chapter (implementation/plan-vm/contract.md). The clauses
//! are normative and oracle-independent; the differential harness is the
//! migration bridge, not the definition.

use num_bigint::BigUint;
use serde_json::{json, Value as J};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::rc::Rc;
use std::time::Instant;
use x0k_plan::codec::{
    canonical_data_bytes, decode_ctor, dump_data, dump_full, journal_hash_bytes, load_data,
    load_full, load_table, split_bundle,
};
use x0k_plan::eval::{
    apply, arity, clear_jets, force, jet_fire_count_for, nat_width_limit, register_jet_law, set_jet_mode,
    set_nat_width_limit, set_run_step_budget, EvalError, JetMode, DEFAULT_NAT_WIDTH_BITS, DEPTH_LIMIT,
};
use x0k_plan::seed::{
    compute_pin_id, load_seed, load_seed_with_mode, pin_id, save_canonical_seed, save_seed,
    SeedLoadMode,
};
use x0k_plan::value::{
    app, get_nat, law, nat_big, nat_str, nat_u, pin, str_nat, val_eq, Val, V,
};

/// `(0 x)` — quote in the law-body language.
fn quote(v: V) -> V {
    app(nat_u(0), v)
}

/// `(0 f x)` — apply in the law-body language.
fn body_apply(f: V, x: V) -> V {
    app(app(nat_u(0), f), x)
}

/// `A(P(66), ("Name" a1 … aN))` — a BPLAN named-prim call.
fn bop(name: &str, args: &[V]) -> V {
    let mut spine = nat_big(str_nat(name));
    for a in args {
        spine = app(spine, a.clone());
    }
    app(pin(nat_u(66)), spine)
}

/// splitmix64 — tiny seeded generator; every case reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A random *data* value: nats and application spines of data.
fn gen_data(rng: &mut Rng, depth: u32) -> V {
    if depth == 0 || rng.below(2) == 0 {
        nat_u(rng.below(1 << 40))
    } else {
        let n = 1 + rng.below(3);
        let mut v = nat_u(rng.below(100));
        for _ in 0..n {
            v = app(v, gen_data(rng, depth - 1));
        }
        v
    }
}

fn seed_counts(bytes: &[u8]) -> [u64; 5] {
    let mut counts = [0u64; 5];
    for (i, count) in counts.iter_mut().enumerate() {
        let start = i * 8;
        *count = u64::from_le_bytes(bytes[start..start + 8].try_into().unwrap());
    }
    counts
}

fn seed_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn seed_from_hex(encoded: &str) -> Vec<u8> {
    assert_eq!(encoded.len() % 2, 0);
    encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let digit = |byte: u8| match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                _ => panic!("non-hex seed fixture"),
            };
            (digit(pair[0]) << 4) | digit(pair[1])
        })
        .collect()
}

#[test]
fn v1_four_constructors_are_disjoint() {
    // contract.md "PLAN Reduction Semantics / Clause V1, four constructors".
    let n = nat_u(1);
    let p = pin(nat_u(1));
    let l = law(BigUint::from(1u32), nat_u(1), nat_u(1));
    let a = app(nat_u(1), nat_u(1));
    assert!(!val_eq(&n, &p));
    assert!(!val_eq(&n, &l));
    assert!(!val_eq(&n, &a));
    assert!(!val_eq(&p, &l));
    assert!(!val_eq(&p, &a));
    assert!(!val_eq(&l, &a));
    assert!(val_eq(
        &law(BigUint::from(2u32), nat_u(3), nat_u(4)),
        &law(BigUint::from(2u32), nat_u(3), nat_u(4))
    ));
}
```

## Names and nats

**Clause N1 — string/nat inverse.** Operation names are little-endian
byte encodings of UTF-8 strings; `nat_str ∘ str_nat` is the identity on
valid names, and the zero nat is the empty string.

**Clause N2 — the quoted-pin leak is law.** `get_nat` reads a plain nat
as itself, a pin of a nat as that nat (one level, exactly), and
everything else as zero. Compiled code depends on the one-level unwrap;
two levels do not unwrap, and that is deliberate.

<a name="chunk-names-and-nats"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#names-and-nats`</sub>

```rust {#names-and-nats}
#[test]
fn n1_string_nat_inverse() {
    for s in ["Add", "Law", "Inc", "IsPin", ""] {
        assert_eq!(nat_str(&str_nat(s)).as_deref(), Some(s));
    }
    assert_eq!(str_nat(""), BigUint::ZERO);
}

#[test]
fn n2_only_a_nat_is_a_nat() {
    // Renamed from `n2_quoted_pin_nat_leak_is_one_level` by D-012. `SPEC.txt`
    // is two lines: `N[x:@] = x` and `N[_] = 0`. A pin is not a nat, so it
    // reads as zero at every depth — no "one level, exactly" unwrap. D-002
    // ruled it with reaver executing, and marduk agrees: `Add(<40>, 2)` is 2.
    assert_eq!(get_nat(&nat_u(5)), BigUint::from(5u32));
    assert_eq!(get_nat(&pin(nat_u(5))), BigUint::ZERO);
    assert_eq!(get_nat(&pin(pin(nat_u(5)))), BigUint::ZERO);
    assert_eq!(
        get_nat(&law(BigUint::from(1u32), nat_u(0), nat_u(0))),
        BigUint::ZERO
    );
    assert_eq!(get_nat(&app(nat_u(1), nat_u(2))), BigUint::ZERO);
}
```

## Arity

**Clause A1 — base arities.** A bare nat has arity 0. A law (bare or
pinned) has its declared arity. A pin of a known opcode has that
opcode's table arity (Pin 1, Law 3, Elim 6, BPLAN 1, RPLAN 1); a pin of
anything else — unknown opcodes included — has arity 1, which is why an
unknown-opcode application *reduces into a clean error* instead of
silently sticking.

**Clause A2 — application decrements, floored at zero.** Each
application layer subtracts one from the head's remaining arity,
saturating at zero.

<a name="chunk-arity-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#arity-laws`</sub>

```rust {#arity-laws}
#[test]
fn a1_base_arities() {
    assert_eq!(arity(&nat_u(7)), BigUint::ZERO);
    assert_eq!(
        arity(&law(BigUint::from(4u32), nat_u(0), nat_u(0))),
        BigUint::from(4u32)
    );
    assert_eq!(
        arity(&pin(law(BigUint::from(4u32), nat_u(0), nat_u(0)))),
        BigUint::from(4u32)
    );
    // `SPEC.txt` line 11 is a single unconditional rule: `A<i> = 1`. EVERY
    // pin of a nat has arity one — there is no opcode table, because after
    // D-001 there are no opcodes 1 and 2 to have entries. `<0>` takes one
    // argument and that argument is the whole tagged spine.
    for op in [0u64, 1, 2, 66, 82, 42, 7] {
        assert_eq!(
            arity(&pin(nat_u(op))),
            BigUint::from(1u32),
            "A<{op}> must be 1"
        );
    }
}

#[test]
fn a2_application_decrements_floored() {
    let f = pin(law(BigUint::from(2u32), nat_u(0), nat_u(1)));
    assert_eq!(arity(&app(f.clone(), nat_u(9))), BigUint::from(1u32));
    let over = app(app(app(nat_u(3), nat_u(0)), nat_u(0)), nat_u(0));
    assert_eq!(arity(&over), BigUint::ZERO);
}

#[test]
fn e1_apply_obeys_saturation_boundary() {
    // contract.md "PLAN Reduction Semantics / Clause E1, apply".
    let stuck = apply(nat_u(9), nat_u(1)).unwrap();
    assert!(val_eq(&stuck, &app(nat_u(9), nat_u(1))));

    // `<0>` is the core dispatcher, not a "pin opcode": its argument is a
    // tagged spine, and `S0(0 i) = Ei; <i>` is what makes a pin (D-001).
    let executed = apply(pin(nat_u(0)), app(nat_u(0), nat_u(8))).unwrap();
    assert!(val_eq(&executed, &pin(nat_u(8))));
    // The bare nat that used to be accepted here now has no rule at all.
    assert!(apply(pin(nat_u(0)), nat_u(8)).is_err());
}

```

## Normalization

**Clause R1 — idempotence.** `force` reaches a fixed point: forcing a
normal form returns it unchanged.

**Clause R2 — identity preservation.** Stronger than R1: forcing an
*already-normal* value returns the same allocation (`Rc` identity), and
re-forcing any result is identity. This is what keeps the seed table —
which dedups by object identity — stable across evaluation, and it is a
clause, not an optimization.

**Clause R3 — full normal form.** Normalization enters pins and laws:
a law's name and body are themselves normalized.

**Clause R4 — depth is bounded, space is not the native stack.** A
value nested beyond `DEPTH_LIMIT` is refused with an error; a value
nested to tens of thousands of levels — enough to smash any native
call stack under recursion — normalizes fine. The machine's explicit
stack is thereby observable, not just an implementation note.

<a name="chunk-normalization-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#normalization-laws`</sub>

```rust {#normalization-laws}

#[test]
fn r1_r2_idempotent_and_identity_preserving() {
    let mut rng = Rng(0xC0117AC7);
    for _ in 0..500 {
        let v = gen_data(&mut rng, 3);
        let f1 = force(v.clone()).unwrap();
        let f2 = force(f1.clone()).unwrap();
        assert!(val_eq(&f1, &f2));
        assert!(Rc::ptr_eq(&f1, &f2), "re-force must be identity");
    }
    // Already-normal input comes back as the same allocation.
    let stuck = app(app(nat_u(9), nat_u(1)), nat_u(2));
    let forced = force(stuck.clone()).unwrap();
    assert!(Rc::ptr_eq(&stuck, &forced));
}

#[test]
fn r3_normalization_does_not_enter_pins_or_laws() {
    // Inverted by D-012. This clause used to read
    // `r3_full_normal_form_enters_laws` and assert that a law's name is
    // normalized. It is not, and the spec is why: `E[o] = o` for anything
    // that is not an application, so evaluation stops at the constructor
    // rather than descending through it.
    //
    // Verified against marduk on all three positions before being written
    // down, with the bare redex as the control — a probe that cannot show
    // reduction proves nothing about its absence.
    let redex = app(pin(nat_u(0)), app(nat_u(0), nat_u(5))); // (<0> (0 5)) → <5>

    // CONTROL: at the root it really does reduce.
    assert!(val_eq(&force(redex.clone()).unwrap(), &pin(nat_u(5))));

    // Inside a pin: untouched.
    let under_pin = force(pin(redex.clone())).unwrap();
    assert!(val_eq(&under_pin, &pin(redex.clone())));

    // A law's name and body: both untouched.
    let l = force(law(BigUint::from(1u32), redex.clone(), redex.clone())).unwrap();
    match &*l {
        Val::Law { name, body, .. } => {
            assert!(val_eq(name, &redex), "law name must not be normalized");
            assert!(val_eq(body, &redex), "law body must not be normalized");
        }
        other => panic!("expected law, got {other:?}"),
    }
}

#[test]
fn r4_depth_bounded_but_stack_is_explicit() {
    // The nesting direction is load-bearing, and D-012 had to correct it.
    // `E[o:(f x)] = Ef; Ho(Af)` descends into the HEAD, so only head-nesting
    // grows the depth counter. The old version nested into the ARGUMENT and
    // used to trip the guard anyway — because the pre-Spec evaluator forced a
    // stuck application's argument, which D-003 ruled it must not.
    let head_nested = |n: u64| {
        let mut v = nat_u(0);
        for i in 0..n {
            v = app(v, nat_u(i % 7 + 1));
        }
        v
    };
    // Deep enough to kill native recursion, comfortably under DEPTH_LIMIT.
    assert!(force(head_nested(90_000)).is_ok());
    // Past the limit: a clean error, not a crash.
    assert!(force(head_nested(DEPTH_LIMIT + 10)).is_err());

    // Argument-nesting is unbounded now, and that is not an oversight: the
    // spine is already in normal form, so there is nothing to descend into.
    let arg_nested = {
        let mut v = nat_u(0);
        for i in 0..(DEPTH_LIMIT + 10) {
            v = app(nat_u(i % 7 + 1), v);
        }
        v
    };
    assert!(force(arg_nested).is_ok());
}
```

## Primitive algebra

**Clause P1 — arithmetic is natural-number arithmetic.** `Add`, `Mul`
are BigUint addition and multiplication; `Sub` and `Dec` saturate at
zero; `Div` and `Mod` by zero are zero, not errors; `Inc` is successor.
Arguments are read through `get_nat` (clause N2 applies inside
arithmetic).

**Clause P2 — comparisons.** `Eq` is 1/0; `Cmp` is 0/1/2 for
less/equal/greater.

**Clause P3 — a shift answers where its answer is certain, and refuses
the rest as a resource.** `Lsh`, `Rsh` and `Bex` take any natural as a
count. A count past a machine word has a certain answer in two cases,
and both are given: `Rsh x c` is 0, because under the width bound (P7) no
natural is 2^64 bits wide, and `Lsh 0 c` is 0. `Lsh x c` with `x > 0` and
`Bex c` would be wider than any bound a host can set, and refuse with
`ResourceLimit { resource: "natural width (bits)" }`, the refusal P7
makes of `Bex 2^40`. No shift refuses with `IntegerOutOfRange` (D-036,
ruled 2026-10-04). This agrees with reaver wherever reaver answers:
`vectors/v55_rsh_count_past_word.json` holds `Rsh 5 2^64` to 0.

**Clause P4 — inspection.** `Type` is 0/1/2/3 for nat/pin/law/app;
the `Is*` predicates are its projections; `Hd` of an application is the
head of its whole spine, as `Plan.hs`'s `A f _ -> f` has it (D-030), and
anything else is its own head; `Sz` counts application layers;
`Unpin` opens a pin (0 otherwise).

**Clause P5 — the dispatch spine is strict; `Seq`/`Trace` return the
second argument.** The op-66 dispatch normalizes its whole argument
spine *before* resolving the operation name — so an erroring argument
errors the call for **every** named prim, `Trace` included; laziness at
the prim level begins only after dispatch. Given normal arguments,
`Seq` and `Trace` both return the second argument (their differing
internal eager counts are not observable through the dispatch).

**Clause P6 — every primitive takes its arity exactly.** A named prim given
more or fewer arguments than it takes refuses: `Add(1, 2, 3)` is an
error, not 3. `Plan.hs` writes each primitive as a pattern on an exact
argument list and ends the family with a catch-all that errors, and
marduk agreed (D-008, restated by D-012). Until 2026-10-04 this clause
still read "dropped in general, an error for the constructors", which
was the legacy reference's rule, while its test asserted the exact
rule. `vectors/v23_law_extra_args.json` and
`v30_bplan_extra_args.json` pin it.

**Clause P7 — no natural is built past the width bound.** A shift count
in range is not an answer in range: `Bex 2^40` is a 128 GiB natural, and
`Mul` doubles a width per step. The evaluator builds no natural wider than
its width bound (`DEFAULT_NAT_WIDTH_BITS`, 2^32 bits, unless its host sets
another), and refuses one with `ResourceLimit { resource: "natural width
(bits)" }`. `Bex`, `Lsh` and `Mul` refuse before they allocate, so the
refusal is immediate, not the end of an allocation; an answer of exactly
the bound's width is built. (A boundedness the reference does not share,
like P3's: within the bound no answer differs.) The `+1` a law's arity
takes, on the BPLAN path `Law a m b` and the core path `S0(1 a m b)`
alike, is such an answer too. A law's arity comes back out as a nat
through `Elim`'s law arm. Until 2026-10-04, `Law (2^w − 1) m b` built a
natural one bit past the bound, which this clause says no path does.

<a name="chunk-prim-algebra"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#prim-algebra`</sub>

```rust {#prim-algebra}
#[test]
fn p1_arithmetic_is_nat_algebra() {
    let n = |v: V| get_nat(&force(v).unwrap());
    let big = (BigUint::from(1u32) << 80u32) + 3u32;
    assert_eq!(
        n(bop("Add", &[nat_big(big.clone()), nat_u(4)])),
        &big + 4u32
    );
    assert_eq!(n(bop("Mul", &[nat_u(6), nat_u(7)])), BigUint::from(42u32));
    assert_eq!(n(bop("Sub", &[nat_u(3), nat_u(10)])), BigUint::ZERO);
    assert_eq!(n(bop("Dec", &[nat_u(0)])), BigUint::ZERO);
    assert_eq!(n(bop("Div", &[nat_u(7), nat_u(0)])), BigUint::ZERO);
    assert_eq!(n(bop("Mod", &[nat_u(7), nat_u(0)])), BigUint::ZERO);
    assert_eq!(n(bop("Inc", &[nat_u(41)])), BigUint::from(42u32));
    // N2 inside arithmetic: a pin is not a nat, so it reads as zero and
    // `Add(<40>, 2)` is 2, not 42 (D-002). Confirmed against marduk, and
    // against reaver in the D-002 row of the ledger.
    assert_eq!(
        n(bop("Add", &[pin(nat_u(40)), nat_u(2)])),
        BigUint::from(2u32)
    );
}

#[test]
fn p2_comparisons() {
    let n = |v: V| get_nat(&force(v).unwrap());
    assert_eq!(n(bop("Eq", &[nat_u(5), nat_u(5)])), BigUint::from(1u32));
    assert_eq!(n(bop("Eq", &[nat_u(5), nat_u(6)])), BigUint::ZERO);
    assert_eq!(n(bop("Cmp", &[nat_u(1), nat_u(2)])), BigUint::ZERO);
    assert_eq!(n(bop("Cmp", &[nat_u(2), nat_u(2)])), BigUint::from(1u32));
    assert_eq!(n(bop("Cmp", &[nat_u(3), nat_u(2)])), BigUint::from(2u32));
}

#[test]
fn p3_shifts_bounded() {
    let n = |v: V| get_nat(&force(v).unwrap());
    assert_eq!(
        n(bop("Lsh", &[nat_u(1), nat_u(10)])),
        BigUint::from(1024u32)
    );
    assert_eq!(n(bop("Bex", &[nat_u(8)])), BigUint::from(256u32));
    let huge = nat_big(BigUint::from(1u32) << 70u32);
    assert!(force(bop("Lsh", &[nat_u(1), huge])).is_err());

    // Past a word (D-036): a right shift and a left shift of zero answer
    // 0, as arithmetic says; a left shift of anything else and a power of
    // two refuse by the width bound, never as a count out of range.
    let too_wide = |v: V| matches!(force(v),
        Err(EvalError::ResourceLimit { resource: "natural width (bits)", .. }));
    let word = nat_big(BigUint::from(1u32) << 64u32);
    let big = nat_big((BigUint::from(1u32) << 80u32) + 7u32);
    let vast = nat_big(BigUint::from(1u32) << 200u32);
    for count in [&word, &vast] {
        assert_eq!(n(bop("Rsh", &[nat_u(5), count.clone()])), BigUint::ZERO);
        assert_eq!(n(bop("Rsh", &[big.clone(), count.clone()])), BigUint::ZERO);
        assert_eq!(n(bop("Rsh", &[nat_u(0), count.clone()])), BigUint::ZERO);
        assert_eq!(n(bop("Lsh", &[nat_u(0), count.clone()])), BigUint::ZERO);
        assert!(too_wide(bop("Lsh", &[nat_u(1), count.clone()])));
        assert!(too_wide(bop("Lsh", &[big.clone(), count.clone()])));
        assert!(too_wide(bop("Bex", &[count.clone()])));
    }
    assert_eq!(n(bop("Rsh", &[nat_u(5), nat_u(u64::MAX)])), BigUint::ZERO);
    assert_eq!(n(bop("Rsh", &[big, nat_u(u64::MAX)])), BigUint::ZERO);
    assert_eq!(n(bop("Lsh", &[nat_u(0), nat_u(u64::MAX)])), BigUint::ZERO);
}

#[test]
fn p7_no_natural_past_the_width_bound() {
    let width_refused = |v: V| matches!(force(v),
        Err(EvalError::ResourceLimit { resource: "natural width (bits)", .. }));
    let power = |bits: u32| nat_big(BigUint::from(1u32) << bits);
    assert_eq!(nat_width_limit(), DEFAULT_NAT_WIDTH_BITS);
    let at = Instant::now();
    assert!(width_refused(bop("Bex", &[nat_u(1 << 40)])));
    assert!(width_refused(bop("Lsh", &[nat_u(5), nat_u(1 << 40)])));
    assert!(at.elapsed().as_secs() < 5, "refused before allocating, not after: {:?}", at.elapsed());
    set_nat_width_limit(128);
    let n = |v: V| get_nat(&force(v).unwrap());
    assert_eq!(n(bop("Bex", &[nat_u(127)])), BigUint::from(1u32) << 127u32, "the bound's own width is built");
    assert!(width_refused(bop("Bex", &[nat_u(128)])));
    assert!(width_refused(bop("Mul", &[power(64), power(64)])));
    assert_eq!(n(bop("Mul", &[power(63), power(64)])), BigUint::from(1u32) << 127u32);
    assert!(width_refused(bop("Add", &[power(127), power(127)])));
    // The one-bit growths: a successor and a law's arity, at the bound's
    // edge. One below it is built; at it, both paths to a law refuse.
    let top = nat_big((BigUint::from(1u32) << 128u32) - 1u32);
    assert!(width_refused(bop("Inc", std::slice::from_ref(&top))));
    assert_eq!(n(bop("Inc", &[power(127)])), (BigUint::from(1u32) << 127u32) + 1u32);
    assert!(width_refused(bop("Law", &[top.clone(), nat_u(1), nat_u(0)])));
    let core_law = |a: V| app(pin(nat_u(0)), app(app(app(nat_u(1), a), nat_u(1)), nat_u(0)));
    assert!(width_refused(core_law(top)));
    let below = nat_big((BigUint::from(1u32) << 127u32) - 1u32);
    for built in [bop("Law", &[below.clone(), nat_u(1), nat_u(0)]), core_law(below)] {
        match &*force(built).unwrap() {
            Val::Law { arity, .. } => assert_eq!(*arity, BigUint::from(1u32) << 127u32),
            other => panic!("expected a law, got {other:?}"),
        }
    }
    set_nat_width_limit(DEFAULT_NAT_WIDTH_BITS);
}

#[test]
fn p4_inspection() {
    let n = |v: V| get_nat(&force(v).unwrap());
    assert_eq!(n(bop("Type", &[nat_u(1)])), BigUint::ZERO);
    assert_eq!(n(bop("Type", &[pin(nat_u(1))])), BigUint::from(1u32));
    // Sz counts application layers of the argument spine.
    let spine = app(app(nat_u(9), nat_u(1)), nat_u(2));
    assert_eq!(n(bop("Sz", std::slice::from_ref(&spine))), BigUint::from(2u32));
    // Hd walks the whole spine to its head, not one application level (D-030).
    let hd = force(bop("Hd", &[spine])).unwrap();
    assert!(val_eq(&hd, &nat_u(9)));
    let law_head = pin(law(BigUint::from(3u32), nat_u(0), nat_u(1)));
    let partial = app(app(law_head.clone(), nat_u(1)), nat_u(2));
    assert!(val_eq(&force(bop("Hd", &[partial])).unwrap(), &law_head));
    assert!(val_eq(&force(bop("Hd", &[nat_u(4)])).unwrap(), &nat_u(4)));
    assert_eq!(n(bop("Unpin", &[pin(nat_u(7))])), BigUint::from(7u32));
    assert_eq!(n(bop("Unpin", &[nat_u(7)])), BigUint::ZERO);
}

#[test]
fn p5_dispatch_strictness_and_second_arg() {
    // Seq and Trace both return the second argument.
    let stuck = app(app(nat_u(9), nat_u(1)), nat_u(2));
    let seq_out = force(bop("Seq", &[nat_u(1), stuck.clone()])).unwrap();
    assert!(val_eq(&seq_out, &stuck));
    let tr_out = force(bop("Trace", &[nat_u(1), nat_u(5)])).unwrap();
    assert!(val_eq(&tr_out, &nat_u(5)));
    // The dispatch spine is strict: an erroring argument errors the call
    // for EVERY named prim — Trace included.
    let boom = app(pin(nat_u(42)), nat_u(0));
    assert!(force(bop("Seq", &[boom.clone(), nat_u(1)])).is_err());
    assert!(force(bop("Trace", &[boom, nat_u(5)])).is_err());
}

#[test]
fn p6_every_prim_takes_its_arity_exactly() {
    // Renamed and inverted by D-012. There is no "extras dropped in general,
    // an error for the constructors" split: `Plan.hs` writes each named prim
    // as a pattern match on an exact argument list and ends the family with a
    // catch-all that errors, and marduk agrees — `Add(1, 2, 3)` is
    // `BPLAN op 'Add': expected 2 args, got 3`, not 3. Indexing arguments and
    // ignoring the surplus is the same silent-wrong-answer shape as D-001b
    // and D-006: a program says something the rules do not define and gets an
    // answer anyway (D-008).
    let n = |v: V| get_nat(&force(v).unwrap());
    assert!(force(bop("Add", &[nat_u(1), nat_u(2), nat_u(3)])).is_err());
    assert!(force(bop("Inc", &[nat_u(1), nat_u(9)])).is_err());
    assert!(force(bop("Hd", &[nat_u(1), nat_u(9)])).is_err());
    assert!(force(bop("Law", &[nat_u(2), nat_u(7), nat_u(9), nat_u(0)])).is_err());
    let seven_args: Vec<V> = (0..7).map(nat_u).collect();
    assert!(force(bop("Elim", &seven_args)).is_err());
    // Exact arity still works — otherwise the assertions above would pass for
    // the wrong reason, e.g. if `bop` were building an unusable spine.
    assert_eq!(n(bop("Add", &[nat_u(1), nat_u(2)])), BigUint::from(3u32));
    assert_eq!(n(bop("Inc", &[nat_u(1)])), BigUint::from(2u32));
}

#[test]
fn p1_add_mul_commutative_and_associative() {
    // contract.md "Nat Algebra Laws / Clause P1, addition and multiplication".
    let n = |v: V| get_nat(&force(v).unwrap());
    let mut rng = Rng(0xA11CE);
    for _ in 0..250 {
        let a = rng.below(1_000_000);
        let b = rng.below(1_000_000);
        let c = rng.below(1_000_000);
        assert_eq!(
            n(bop("Add", &[nat_u(a), nat_u(b)])),
            n(bop("Add", &[nat_u(b), nat_u(a)]))
        );
        assert_eq!(
            n(bop("Mul", &[nat_u(a), nat_u(b)])),
            n(bop("Mul", &[nat_u(b), nat_u(a)]))
        );

        let ab_c = bop("Add", &[bop("Add", &[nat_u(a), nat_u(b)]), nat_u(c)]);
        let a_bc = bop("Add", &[nat_u(a), bop("Add", &[nat_u(b), nat_u(c)])]);
        assert_eq!(n(ab_c), n(a_bc));

        let ab_c = bop("Mul", &[bop("Mul", &[nat_u(a), nat_u(b)]), nat_u(c)]);
        let a_bc = bop("Mul", &[nat_u(a), bop("Mul", &[nat_u(b), nat_u(c)])]);
        assert_eq!(n(ab_c), n(a_bc));
    }
}

#[test]
fn p2_saturating_subtraction_laws() {
    // contract.md "Nat Algebra Laws / Clause P2, subtraction and decrement".
    let n = |v: V| get_nat(&force(v).unwrap());
    let mut rng = Rng(0x5AB7AC7);
    for _ in 0..250 {
        let a = rng.below(1_000_000);
        let b = rng.below(1_000_000);
        let got = n(bop("Sub", &[nat_u(a), nat_u(b)]));
        let want = if b >= a {
            BigUint::ZERO
        } else {
            BigUint::from(a - b)
        };
        assert_eq!(got, want);
        assert_eq!(n(bop("Sub", &[nat_u(a), nat_u(0)])), BigUint::from(a));
        assert_eq!(n(bop("Dec", &[nat_u(a + 1)])), BigUint::from(a));
    }
}

#[test]
fn p3_div_mod_euclidean_when_divisor_nonzero() {
    // contract.md "Nat Algebra Laws / Clause P3, division and modulo".
    let n = |v: V| get_nat(&force(v).unwrap());
    let mut rng = Rng(0xD1A);
    for _ in 0..250 {
        let a = rng.below(1_000_000);
        let b = 1 + rng.below(10_000);
        let q = n(bop("Div", &[nat_u(a), nat_u(b)]));
        let r = n(bop("Mod", &[nat_u(a), nat_u(b)]));
        assert_eq!(&q * b + &r, BigUint::from(a));
        assert!(r < BigUint::from(b));
    }
}

#[test]
fn p6_type_predicates_project_type() {
    // contract.md "Nat Algebra Laws / Clause P6, inspection".
    let n = |v: V| get_nat(&force(v).unwrap());
    let samples = [
        (nat_u(1), "IsNat", 0u64),
        (pin(nat_u(1)), "IsPin", 1u64),
        (law(BigUint::from(1u32), nat_u(0), nat_u(1)), "IsLaw", 2u64),
        (app(nat_u(9), nat_u(1)), "IsApp", 3u64),
    ];
    for (value, pred, typ) in samples {
        assert_eq!(n(bop("Type", std::slice::from_ref(&value))), BigUint::from(typ));
        for name in ["IsNat", "IsPin", "IsLaw", "IsApp"] {
            let want = if name == pred { 1u32 } else { 0u32 };
            assert_eq!(
                n(bop(name, std::slice::from_ref(&value))),
                BigUint::from(want),
                "{name}"
            );
        }
    }
}
```

### Every primitive's contract: answer, edges, cost

The clauses above are stated by property. A second implementation needs
them per primitive too: what each one answers, every input on which the
answer is not the obvious one, and what each one may cost. The table
states that.

**Clause P8 — the edges are the table's.** Every edge in the table's edges
column is held by a test: a clause test in this section, a frozen vector,
or, for `Trace`'s row bound, `segment_cost`'s
`trace_is_counted_and_leaves_the_answer_alone`. An edge not listed there is
not promised.

**Clause P9 — the costs are bounds.** A conforming implementation meets
each bound in the cost column. `n` and `m` are the operands' widths in
machine words, `c` a shift count in bits, and `k` an application spine's
length. A bound says what this engine's algorithm gives. It is not the
best one known, and an implementation may do better. The bignat rows were
measured with the probe in `jets.md` ("What each jet promises").

Every primitive also obeys four rules the table does not repeat. Its arity
is exact (P6). Its dispatch spine is strict (P5). An argument it reads as a
number goes through `N`, so anything that is not a nat reads as 0 (N2). An
unknown name refuses.

| primitive | forces | answer | edges | cost |
|---|---|---|---|---|
| `Pin x` | `x` | `<x>` | none; its pin id is derived only when asked | O(1) |
| `Law a m b` | all three | `{N(a)+1 m b}` | `a` not a nat makes arity 1; an arity past the width bound refuses `ResourceLimit` (P7) | O(n) |
| `Elim p l a z m o` | `o` | the eliminator `C` on `o` | the five handlers stay unevaluated | O(1) |
| `Inc x` | `x` | `N(x) + 1` | an answer past the width bound refuses (P7) | O(n) |
| `Dec x` | `x` | `N(x) − 1`, floored at 0 | `Dec 0 = 0` | O(n) |
| `Force x` | `x` | `x` in normal form | every application's head and argument and every pin's interior is evaluated, and a refusal anywhere in `x` is the call's; a law is not entered (D-037) | the evaluation of every part of `x`, each shared part once |
| `Add x y` | both | `N(x) + N(y)` | past the width bound refuses (P7) | O(n + m) |
| `Sub x y` | both | `N(x) − N(y)`, floored at 0 | `N(y) ≥ N(x)` answers 0 | O(n + m) |
| `Mul x y` | both | `N(x) · N(y)` | refused before allocating when `bits(x) + bits(y) − 1` is past the width bound (P7) | O(N^1.47) for `N = max(n, m)`: Toom-3 at the largest sizes, Karatsuba below, schoolbook under 32 words. Never quadratic: measured 1.48 from 1,024 to 65,536 words |
| `Div x y` | both | `⌊N(x) / N(y)⌋` | `N(y) = 0` answers 0, where reaver raises a host exception (D-029, `vectors/v54_div_by_zero_is_zero.json`) | O(n · m): schoolbook long division (Knuth's algorithm D). Quadratic: measured 1.99 from 256 to 16,384 words |
| `Mod x y` | both | `N(x) mod N(y)` | `N(y) = 0` answers 0 (D-029) | O(n · m), the same division |
| `Eq x y` | both | 1 when `N(x) = N(y)`, else 0 | none | O(min(n, m)) |
| `Cmp x y` | both | 0, 1, 2 for less, equal, greater | none | O(min(n, m)) |
| `Lsh x c` | both | `N(x) · 2^N(c)` | `N(c) ≥ 2^64` refuses `IntegerOutOfRange` even for `x = 0` (P3, D-036 proposed); an answer past the width bound refuses before allocating (P7) | O(n + c / 64) |
| `Rsh x c` | both | `⌊N(x) / 2^N(c)⌋` | `N(c) ≥ 2^64` refuses `IntegerOutOfRange`, where the arithmetic answer is 0 (P3, D-036 proposed) | O(n) |
| `Bex c` | `c` | `2^N(c)` | `N(c) ≥ 2^64` refuses `IntegerOutOfRange`; `N(c) + 1` bits past the width bound refuses before allocating (P7) | O(c / 64) |
| `Type x` | `x` | 0, 1, 2, 3 for nat, pin, law, app | none | O(1) |
| `IsNat x`, `IsPin x`, `IsLaw x`, `IsApp x` | `x` | 1 or 0, `Type`'s projections | none | O(1) |
| `Hd x` | `x` | the head of `x`'s whole spine (D-030) | anything not an application is its own head | O(k) |
| `Sz x` | `x` | the number of application layers in `x`'s spine | 0 for anything not an application | O(k) |
| `Unpin x` | `x` | a pin's interior | anything not a pin answers 0 | O(1) |
| `Seq x y` | `x` | `y`, unevaluated | `x`'s refusal or divergence is the call's | the evaluation of `x` |
| `Trace x y` | `x` | `y`, unevaluated | `x` goes to the timeline, at most 64 rows of 256 bytes a segment (`machine.md`, "What `Trace` says") | the evaluation of `x`, plus one bounded row |

No primitive loops, and none allocates past its answer's size. `Force`,
`Seq` and `Trace` cost what evaluating their argument costs, and that is
the argument's cost, not theirs. `Force` is the one that goes past weak
head: it walks the whole value on the machine's own stack, so a deep value
costs steps and never native stack, and a part that diverges makes `Force`
diverge under the same step budget as any other evaluation.

<a name="chunk-prim-edges"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#prim-edges`</sub>

```rust {#prim-edges}
#[test]
fn p8_arithmetic_edges_on_bignats() {
    let n = |v: V| get_nat(&force(v).unwrap());
    let big = (BigUint::from(1u32) << 200u32) + 12345u32;
    let small = BigUint::from(1u32) << 70u32;
    // A zero divisor answers 0 at any width of the dividend (D-029), and a
    // divisor that is not a nat reads as zero (N2).
    for divisor in [nat_u(0), pin(nat_u(7))] {
        assert_eq!(n(bop("Div", &[nat_big(big.clone()), divisor.clone()])), BigUint::ZERO);
        assert_eq!(n(bop("Mod", &[nat_big(big.clone()), divisor])), BigUint::ZERO);
    }
    // A divisor wider than the dividend: quotient 0, remainder the dividend.
    assert_eq!(n(bop("Div", &[nat_big(small.clone()), nat_big(big.clone())])), BigUint::ZERO);
    assert_eq!(n(bop("Mod", &[nat_big(small.clone()), nat_big(big.clone())])), small);
    // Subtraction floors at zero on bignats in both orders, and at equality.
    assert_eq!(n(bop("Sub", &[nat_big(small.clone()), nat_big(big.clone())])), BigUint::ZERO);
    assert_eq!(n(bop("Sub", &[nat_big(big.clone()), nat_big(big.clone())])), BigUint::ZERO);
    assert_eq!(n(bop("Sub", &[nat_big(big.clone()), nat_big(small.clone())])), &big - &small);
    // `Dec` across a word boundary, and at zero.
    assert_eq!(n(bop("Dec", &[nat_big(BigUint::from(1u32) << 64u32)])), BigUint::from(u64::MAX));
    assert_eq!(n(bop("Dec", &[nat_u(0)])), BigUint::ZERO);
    // A shift past the operand's width answers 0.
    assert_eq!(n(bop("Rsh", &[nat_big(big.clone()), nat_u(201)])), BigUint::ZERO);
    // The inspection edges: a value with no spine has size 0, a value that is
    // not a pin unpins to 0, and a law's arity that is not a nat reads as 0,
    // so the law takes one argument.
    let a_law = law(BigUint::from(2u32), nat_u(1), nat_u(0));
    for leaf in [nat_u(5), pin(nat_u(5)), a_law.clone()] {
        assert_eq!(n(bop("Sz", std::slice::from_ref(&leaf))), BigUint::ZERO);
        assert!(val_eq(&force(bop("Hd", std::slice::from_ref(&leaf))).unwrap(), &leaf));
    }
    assert_eq!(n(bop("Unpin", &[a_law])), BigUint::ZERO);
    match &*force(bop("Law", &[pin(nat_u(9)), nat_u(1), nat_u(0)])).unwrap() {
        Val::Law { arity, .. } => assert_eq!(*arity, BigUint::from(1u32)),
        other => panic!("expected a law, got {other:?}"),
    }
}

#[test]
fn p8_force_normalizes_all_of_its_argument() {
    // `Force` evaluates what weak head leaves alone: a stuck application's
    // argument and a pin's interior (D-037). A refusal there is `Force`'s;
    // `vectors/v56_force_normalizes_deeply.json` holds the refusal.
    let n = |v: V| get_nat(&force(v).unwrap());
    let refusing = app(pin(nat_u(42)), nat_u(0));
    assert!(force(refusing.clone()).is_err(), "CONTROL: the argument refuses when evaluated");
    let stuck = app(nat_u(9), refusing.clone());
    assert_eq!(n(bop("Type", std::slice::from_ref(&stuck))), BigUint::from(3u32), "CONTROL: weak head leaves it alone");
    assert!(force(bop("Force", std::slice::from_ref(&stuck))).is_err());
    assert!(force(bop("Force", &[app(nat_u(9), app(nat_u(8), refusing))])).is_err(), "two levels down");

    // A redex in argument position is evaluated, and one shared by two
    // arguments answers both with the same node.
    let sum = bop("Add", &[nat_u(1), nat_u(2)]);
    let twice = app(app(nat_u(9), sum.clone()), sum);
    let normal = force(bop("Force", &[twice])).unwrap();
    assert!(val_eq(&normal, &app(app(nat_u(9), nat_u(3)), nat_u(3))), "{normal:?}");
    let Val::App(inner, right) = &*normal else { panic!("{normal:?}") };
    let Val::App(_, left) = &**inner else { panic!("{inner:?}") };
    assert!(Rc::ptr_eq(left, right), "a shared part is normalized once");

    // A value already normal is answered as the node it is, and a law is
    // data: `Force` does not look inside its body.
    let data = app(nat_u(9), app(nat_u(8), nat_u(7)));
    let refuses_when_run = app(app(nat_u(0), pin(nat_u(42))), nat_u(0));
    let law = force(bop("Law", &[nat_u(0), nat_u(1), refuses_when_run])).unwrap();
    assert!(force(app(law.clone(), nat_u(5))).is_err(), "CONTROL: the law refuses when it is run");
    let forced = force(bop("Force", std::slice::from_ref(&data))).unwrap();
    assert!(val_eq(&forced, &data));
    assert!(matches!(&*law, Val::Law { .. }), "{law:?}");
    assert!(force(bop("Force", &[app(nat_u(9), law)])).is_ok(), "a law's body is not evaluated");

    // A value a hundred thousand applications deep is walked on the
    // machine's stack, not the host's.
    let mut deep = nat_u(0);
    for _ in 0..100_000 {
        deep = app(nat_u(9), deep);
    }
    assert!(force(bop("Force", &[deep])).is_ok());
}
```

## Fixed point is not the evaluator's

Decimal fixed point was once eight named primitives behind BPLAN's opcode
66, and four clauses in this section contracted them. They are Gallowglass
laws now, `Core.Fixed` (`x0k:implementation/gallowglass/fixed-point`), with
jets that canary mode holds to them (`x0k:implementation/plan-vm/jets`, "The
fixed-point gate", which restates the four as FP1–FP4 over the laws). What
is left for this suite is the absence (D-033).

**Clause FP0 — BPLAN has no fixed-point names.** `Fixed`, `FixedAdd`,
`FixedSub`, `FixedMul`, `FixedDiv`, `FixedCmp`, `FixedMin` and `FixedMax` are
unknown BPLAN operations, refused like any other unknown name. The evaluator
holds no numeric type the spec does not have.

<a name="chunk-fixed-point-algebra"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#fixed-point-algebra`</sub>

```rust {#fixed-point-algebra}
#[test]
fn fp0_bplan_has_no_fixed_point_names() {
    let (one, two) = (
        app(app(app(nat_u(0), nat_u(0)), nat_u(1)), nat_u(0)),
        app(app(app(nat_u(0), nat_u(0)), nat_u(2)), nat_u(0)),
    );
    for name in [
        "FixedAdd", "FixedSub", "FixedMul", "FixedDiv", "FixedCmp", "FixedMin", "FixedMax",
    ] {
        assert!(
            force(bop(name, &[one.clone(), two.clone()])).is_err(),
            "BPLAN still answers {name}"
        );
    }
    assert!(force(bop("Fixed", &[nat_u(0), nat_u(15), nat_u(1)])).is_err());
    // CONTROL: the same gateway still answers a name it has.
    assert_eq!(get_nat(&force(bop("Add", &[nat_u(3), nat_u(4)])).unwrap()), BigUint::from(7u32));
}
```

## The law-body language

**Clause L1 — de Bruijn references.** In a body under `n` bindings,
nat `b ≤ n` is a reference: `b = 1` reaches the first argument, `b = n`
the last, and `b = 0` the executing law itself. A nat out of range is a
literal.

**Clause L2 — the three body forms.** `(0 f x)` applies within the
body; `(0 x)` quotes `x` against body interpretation; `(1 v k)` binds
`v` and continues in `k` with references shifted.

**Clause L3 — self-reference is the recursion slot.** Reference 0
yields the executing (pinned) law itself.

**Clause L4 — let slots exist before they are filled.** `B` opens a slot
holding a hole for every let before any bound value is built, so a let is
in scope for its own value and for its siblings'.

**Clause L5 — a let ties its knot.** `L` fills a let's slot by updating
its hole in place (`Iei#Rnev`), and every reference that captured the hole
shares the update. A reference reached later therefore sees the filled
value, never the placeholder. A forward reference reads its sibling's
value. A cycle through a value is a cycle: its weak head holds the cycle,
one turn at a time, and only its normal form fails to end. A slot that is
nothing but an alias of itself stays the hole, and evaluating it refuses
(`E[<>] = E[<>]`). No hole reaches a value as data: a weak head normal form
never holds one, so a seed loaded from a value that evaluates saves again.
The machine chapter, "A let ties its knot", says how values that cannot
be updated in place get these answers. Vectors `v49`–`v52` hold one shape
each, and `v53` is `v52` with its head a bare literal, as the fuzz lane
found it. `differ --fuzz-pure` found the cycle on 18 of 20 seeds at 4,000 cases
(2026-10-03): `({2 0 (1 (0 1 3) (0 3 1))} 0 0)` returned `((0 <>) 0)`.

<a name="chunk-law-body-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#law-body-laws`</sub>

```rust {#law-body-laws}
#[test]
fn l1_l2_references_quote_let() {
    // Identity: arity-1 law whose body is ref 1 (the argument).
    let ident = pin(law(BigUint::from(1u32), nat_u(0), nat_u(1)));
    assert!(val_eq(&force(app(ident, nat_u(7))).unwrap(), &nat_u(7)));
    // Out-of-range nat is a literal.
    let lit = pin(law(BigUint::from(1u32), nat_u(0), nat_u(9)));
    assert!(val_eq(&force(app(lit, nat_u(7))).unwrap(), &nat_u(9)));
    // Quote: (0 77) is the constant 77 even though 77 > n.
    let quoted = pin(law(BigUint::from(1u32), nat_u(0), quote(nat_u(77))));
    assert!(val_eq(&force(app(quoted, nat_u(7))).unwrap(), &nat_u(77)));
    // Let: (1 (0 5) 2) binds quoted 5; ref 2 now reaches the binding.
    let let_body = app(app(nat_u(1), quote(nat_u(5))), nat_u(2));
    let with_let = pin(law(BigUint::from(1u32), nat_u(0), let_body));
    assert!(val_eq(&force(app(with_let, nat_u(7))).unwrap(), &nat_u(5)));
    // Body-apply: double(x) = Add x x via a built spine (the jets gate's law).
    let add = nat_big(str_nat("Add"));
    let spine = body_apply(body_apply(quote(add), nat_u(1)), nat_u(1));
    let body = body_apply(quote(pin(nat_u(66))), spine);
    let double = pin(law(BigUint::from(1u32), nat_u(0), body));
    assert!(val_eq(&force(app(double, nat_u(21))).unwrap(), &nat_u(42)));
}

#[test]
fn l4_let_slots_exist_before_they_are_filled() {
    // `Baneb(1 _ k) = Ek; B[a,n+1,(e <>),b,k]` allocates a HOLE per let
    // before any bound value is computed; `L` fills them afterwards. That
    // ordering is what puts a let in scope for its own value and its
    // siblings. D-014: this used to unwind one let at a time, so a reference
    // to the current or a later slot fell out of range and `Rnex = x`
    // returned it as a literal — the de Bruijn INDEX, as data. legacy shares
    // that defect and `v36_selfref_let_leaks_index` still passes its lane.
    let let_ = |v: V, k: V| app(app(nat_u(1), v), k);
    let run = |body: V| force(app(pin(law(BigUint::from(1u32), nat_u(0), body)), nat_u(7)));

    // CONTROL: an ordinary let is unaffected — without this the refusals
    // below would also be satisfied by a machine that broke `let` outright.
    assert!(val_eq(
        &run(let_(quote(nat_u(5)), nat_u(2))).unwrap(),
        &nat_u(5)
    ));

    // Self-reference: arity 1 plus one let, so ref 2 is the slot being
    // bound. Its value is a hole, and `E[<>] = E[<>]` — refuse, never `2`.
    let err = run(let_(nat_u(2), nat_u(2))).unwrap_err();
    assert!(
        err.to_string().contains("hole encountered"),
        "expected a hole refusal, got {err}"
    );

    // Forward reference: two lets, so refs are 2 and 3. The FIRST let's
    // value reads the second's slot. Clause L5: `L` fills that hole in
    // place, so the read sees 5 (reaver and spec Plan.hs agree, `v50`).
    let forward = let_(nat_u(3), let_(quote(nat_u(5)), nat_u(2)));
    assert!(val_eq(&run(forward).unwrap(), &nat_u(5)));

    // Backward reference still resolves: the second let reads the first,
    // which `L` has already filled. This is the assertion that keeps the
    // two above from being satisfied by refusing every multi-let body.
    let backward = let_(quote(nat_u(5)), let_(nat_u(2), nat_u(3)));
    assert!(val_eq(&run(backward).unwrap(), &nat_u(5)));
}

#[test]
fn l5_a_let_ties_its_knot() {
    let let_ = |v: V, k: V| app(app(nat_u(1), v), k);
    // Arity 1: with one let, ref 2 is the let; with two, refs 2 and 3.
    let run = |body: V| force(app(pin(law(BigUint::from(1u32), nat_u(0), body)), nat_u(7)));
    // Forward read under a constructor: let a = (9 b); let b = 5; in a.
    let a = body_apply(quote(nat_u(9)), nat_u(3));
    let forward = let_(a, let_(quote(nat_u(5)), nat_u(2)));
    let nf = run(forward).unwrap();
    assert!(val_eq(&nf, &app(nat_u(9), nat_u(5))), "{nf:?}");

    // A cycle: let x = (9 x); in x. The weak head is (9 knot), with no hole
    // in it, and the knot evaluates to (9 knot') — the cycle's next turn.
    let cycle = let_(body_apply(quote(nat_u(9)), nat_u(2)), nat_u(2));
    let whnf = run(cycle.clone()).unwrap();
    let Val::App(head, knot) = &*whnf else { panic!("{whnf:?}") };
    assert!(val_eq(head, &nat_u(9)), "{whnf:?}");
    let turn = force(knot.clone()).unwrap();
    assert!(matches!(&*turn, Val::App(h, _) if val_eq(h, &nat_u(9))), "{turn:?}");
    // It saves as a seed, and the seed loads and saves again.
    let bytes = save_seed(&whnf).unwrap();
    save_seed(&load_seed(&bytes).unwrap()).unwrap();
    // Its normal form never ends; the data codec refuses it.
    assert!(dump_data(&whnf).is_err());

    // An alias-only cycle stays the hole: let x = x; in (3 x 2). The weak
    // head saves, and evaluating what stands for x refuses at the hole.
    let alias = let_(nat_u(2), body_apply(body_apply(quote(nat_u(3)), nat_u(2)), quote(nat_u(2))));
    let whnf = run(alias).unwrap();
    save_seed(&whnf).unwrap();
    let err = dump_data(&whnf).unwrap_err();
    assert!(err.to_string().contains("hole encountered"), "{err}");
}

#[test]
fn x3_a_bare_law_is_executable() {
    // `SPEC.txt` has TWO execute rules for laws — `X[{a m b}, e] = Baaebb`
    // and `X[<{a m b}>, e] = Baaebb` — and every other clause in this suite
    // reaches a law through `pin(law(..))`, so only the pinned one was ever
    // exercised here. Found by the traceability table below, which is what a
    // table is for: the cell was empty and nothing else would have said so.
    // (The bare form is reached by vectors — `v06`'s eliminator handlers are
    // unpinned laws — but a vector is not a clause.)
    let bare = law(BigUint::from(1u32), nat_u(0), nat_u(1));
    assert!(val_eq(&force(app(bare.clone(), nat_u(7))).unwrap(), &nat_u(7)));
    // Pinned and bare agree, which is the actual content of the two rules
    // being one rule with a pin in front of it.
    assert!(val_eq(
        &force(app(pin(bare), nat_u(7))).unwrap(),
        &nat_u(7)
    ));
}

#[test]
fn l3_self_reference() {
    let selfy = pin(law(BigUint::from(1u32), nat_u(0), nat_u(0)));
    let out = force(app(selfy.clone(), nat_u(7))).unwrap();
    assert!(val_eq(&out, &selfy));
}

#[test]
fn l1_argument_order_is_left_to_right() {
    // contract.md "PLAN Reduction Semantics / Clause L1, law body references".
    for (body_ref, expected) in [(1u64, 10u64), (2, 20), (3, 30)] {
        let pick = pin(law(BigUint::from(3u32), nat_u(0), nat_u(body_ref)));
        let out = force(app(app(app(pick, nat_u(10)), nat_u(20)), nat_u(30))).unwrap();
        assert!(val_eq(&out, &nat_u(expected)), "ref {body_ref}");
    }
}

```

## Constructing values

**Clause C1 — law construction: two paths, one rule.** The core
dispatcher's `S0(1 a m b) = Ea; J(Na+1)mb` and the BPLAN form
`(<66> ("Law" a m b))` build the same law. Both take
`(arity, name, body)`, both evaluate their fields, and both add one to
the arity to reserve the self-slot. The BPLAN rule is `Plan.hs`'s
`op 66 ["Law", !a, !m, !b] = L (nat a + 1) m b`. The legacy
direct-dispatch form `(<1> …)` is refused, not reinterpreted (D-001). A
pinned name nat at a BPLAN spine head *executes* (and errs) before name
resolution, identically in the references, and the suite pins that
error in kind.

Until 2026-09-26 a bare-nat `"Law"` spine took a third path, an
intercept ported from the legacy harness that kept the arity verbatim
and evaluated nothing. This clause called it deliberate. It was a side
effect of a performance routing in legacy `_bop`, and adjudication D-028
removed it. Vectors v14 and v31 hold the corrected answers, `{3 7 1}`
and `{1 3 4}`.

**Clause C2 — Pin and Elim.** Opcode 0 pins without evaluating.
Elim (opcode 2) dispatches six ways on the forced scrutinee: pin arm
gets the pin's content, law arm gets `(arity, name, body)`, app arm
gets `(fun, arg)`, zero picks the z branch, a successor applies the m
branch to the predecessor.

<a name="chunk-construction-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#construction-laws`</sub>

```rust {#construction-laws}

#[test]
fn c1_three_law_constructions() {
    let expect = |v: V, a: u64, name: u64, body: u64| {
        let nf = force(v).unwrap();
        match &*nf {
            Val::Law {
                arity,
                name: n,
                body: b,
            } => {
                assert_eq!(arity, &BigUint::from(a));
                assert!(val_eq(n, &nat_u(name)));
                assert!(val_eq(b, &nat_u(body)));
            }
            other => panic!("expected law, got {other:?}"),
        }
    };
    // The core dispatcher: `S0(1 a m b) = Ea; J(Na+1)mb`. The arity is
    // `N(a) + 1`, and `<1>` is NOT an opcode — the tag lives inside `<0>`'s
    // argument spine (D-001). marduk drops the `+1` at this very site, which
    // is D-009; reaver and the spec agree with what is asserted here.
    let core = app(
        pin(nat_u(0)),
        app(app(app(nat_u(1), nat_u(1)), nat_u(7)), nat_u(9)),
    );
    expect(core, 2, 7, 9);
    // The legacy direct-dispatch form is refused outright, not reinterpreted.
    let op1 = app(app(app(pin(nat_u(1)), nat_u(7)), nat_u(2)), nat_u(9));
    assert!(force(op1).is_err());
    // The BPLAN form: `Plan.hs` `op 66 ["Law", !a, !m, !b] = L (nat a + 1) m b`.
    // The same `+1` as the core path, and its fields are evaluated (D-028).
    expect(bop("Law", &[nat_u(2), nat_u(7), nat_u(9)]), 3, 7, 9);
    let inc = |x: V| bop("Inc", &[x]);
    expect(bop("Law", &[inc(nat_u(1)), inc(nat_u(6)), inc(nat_u(8))]), 3, 7, 9);
    // A pinned name nat at the spine head executes before name resolution
    // and has no `S` rule — an error in kind, matching the references.
    let law_pin = pin(nat_big(str_nat("Law")));
    let spine = app(app(app(law_pin, nat_u(2)), nat_u(7)), nat_u(9));
    assert!(force(app(pin(nat_u(66)), spine)).is_err());
}

#[test]
fn c2_pin_and_elim_dispatch() {
    // `S0(0 i) = Ei; <i>` — the argument IS evaluated, then wrapped. What
    // is not touched is the interior afterwards (R3). D-001 moved the tag
    // inside the spine; a bare `<0> 5` now has no rule.
    let pinned = force(app(pin(nat_u(0)), app(nat_u(0), nat_u(5)))).unwrap();
    assert!(val_eq(&pinned, &pin(nat_u(5))));
    assert!(force(app(pin(nat_u(0)), nat_u(5))).is_err());
    // Elim: handlers chosen so each arm's selection is observable.
    // Per L1, body nat 1 reaches the FIRST argument of each handler.
    let ident = pin(law(BigUint::from(1u32), nat_u(0), nat_u(1)));
    let take_fun = pin(law(BigUint::from(2u32), nat_u(0), nat_u(1)));
    let take_arity = pin(law(BigUint::from(3u32), nat_u(0), nat_u(1)));
    // Spec form: the whole `2 p l a z m o` spine is `<0>`'s single argument.
    let elim = |o: V| {
        let mut v = nat_u(2);
        for h in [
            ident.clone(),      // p: pin content
            take_arity.clone(), // l: (arity, name, body) → arity
            take_fun.clone(),   // a: (fun, arg) → fun
            nat_u(99),          // z
            ident.clone(),      // m: predecessor
        ] {
            v = app(v, h);
        }
        force(app(pin(nat_u(0)), app(v, o))).unwrap()
    };
    assert!(val_eq(&elim(pin(nat_u(5))), &nat_u(5)));
    assert!(val_eq(
        &elim(law(BigUint::from(4u32), nat_u(1), nat_u(2))),
        &nat_u(4)
    ));
    assert!(val_eq(&elim(app(nat_u(8), nat_u(9))), &nat_u(8)));
    assert!(val_eq(&elim(nat_u(0)), &nat_u(99)));
    assert!(val_eq(&elim(nat_u(6)), &nat_u(5)));
}
```

## Codec laws

**Clause D1 — dump/load inverse on data.** For any value whose normal
form is data (nats and constructor spines), `load_data ∘ dump_data`
returns that normal form. On a value already in normal form this is
structural identity. In the other direction, `dump_data ∘ load_data` is
the identity on every dump `load_data` accepts, so a stored dump
re-encodes to the same bytes.

The data codec names the reduced form (clause U1): `dump_data` forces at
every node, so what comes back is the value with every redex inside it
reduced. That differs from the value handed in exactly when `force` left
a redex inside it. `force` stops at weak head normal form (D-007), and a
spine headed by a bare nat is already there, so its arguments stay as
they were constructed: `(0 (<66> ("Bex" 0)))` dumps as `(0 1)` and loads
as `(0 1)`. `val_eq` reads constructed form (U1's obligation 2) and tells
the two apart. Two constructed forms of one data value therefore share
one dump. That is the data codec's canonical form, not a second encoding.
The loader's own output is always in normal form, because it builds only
nat-headed spines, so the round trip that starts from bytes is exact.
`differ --fuzz-pure` minimized to the five vectors below. Its law used to
compare the load with `force`'s result, which assumed `force` normalized
fully. That was true before D-007.

**Clause D2 — canonical bytes are the compact dump.** The journal
preimage is exactly the data dump serialized as compact JSON; the
journal hash is the stated algorithm over those bytes, hex-encoded.

**Clause D3 — non-data is rejected.** Dumping a normal form containing
a law or pin is an error; journals never hash programs.

**Clause D4 — the table transport is closed under its own rule.**
`load_table` accepts only backward references; a forward or self
reference is an error, which is what makes single-pass loading sound.

<a name="chunk-codec-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#codec-laws`</sub>

```rust {#codec-laws}
#[test]
fn d1_d2_dump_load_inverse_and_canonical_bytes() {
    let mut rng = Rng(0xD1D2);
    for _ in 0..500 {
        let v = force(gen_data(&mut rng, 3)).unwrap();
        let dump = dump_data(&v).unwrap();
        let loaded = load_data(&dump).unwrap();
        assert!(val_eq(&loaded, &v));
        assert_eq!(dump_data(&loaded).unwrap(), dump, "dump ∘ load is the identity on dumps");
        let bytes = canonical_data_bytes(&v).unwrap();
        assert_eq!(bytes, serde_json::to_vec(&dump).unwrap());
        let b3 = journal_hash_bytes(&bytes, "blake3").unwrap();
        let sh = journal_hash_bytes(&bytes, "sha256").unwrap();
        assert_eq!(b3.len(), 64);
        assert_eq!(sh.len(), 64);
        assert_ne!(b3, sh);
        assert!(journal_hash_bytes(&bytes, "md5").is_err());
    }
}

/// Clause D1's named vectors: the five shapes `differ --fuzz-pure` minimized
/// to (seeds 1-17). Each is a nat-headed spine whose argument is
/// a redex `force` leaves in place: a named primitive called through `<66>`,
/// or a saturated law. Each pair is (constructed form, the dump of its
/// reduced form).
#[test]
fn d1_round_trip_returns_the_reduced_form() {
    let vectors = [
        // (0 (<66> ("IsPin" 4)))  →  (0 0)
        (
            json!(["a", ["n", "0"], ["a", ["p", ["n", "42"]], ["a", ["n", "6e69507349"], ["n", "4"]]]]),
            json!(["a", ["n", "0"], ["n", "0"]]),
        ),
        // (0 (<66> ("Bex" 0)))  →  (0 1)
        (
            json!(["a", ["n", "0"], ["a", ["p", ["n", "42"]], ["a", ["n", "786542"], ["n", "0"]]]]),
            json!(["a", ["n", "0"], ["n", "1"]]),
        ),
        // (3 (<66> ("Add" 1 9)))  →  (3 10)
        (
            json!(["a", ["n", "3"], ["a", ["p", ["n", "42"]], ["a", ["a", ["n", "646441"], ["n", "1"]], ["n", "9"]]]]),
            json!(["a", ["n", "3"], ["n", "a"]]),
        ),
        // (0 ({1 3 3} 0))  →  (0 3): a saturated arity-1 law
        (
            json!(["a", ["n", "0"], ["a", ["l", "1", ["n", "3"], ["n", "3"]], ["n", "0"]]]),
            json!(["a", ["n", "0"], ["n", "3"]]),
        ),
        // (0 ({2 0 (0 0)} 0 0))  →  (0 0): a saturated arity-2 law
        (
            json!(["a", ["n", "0"], ["a", ["a", ["l", "2", ["n", "0"], ["a", ["n", "0"], ["n", "0"]]], ["n", "0"]], ["n", "0"]]]),
            json!(["a", ["n", "0"], ["n", "0"]]),
        ),
    ];
    for (constructed, reduced) in vectors {
        let v = force(load_full(&constructed).unwrap()).unwrap();
        let dump = dump_data(&v).unwrap();
        assert_eq!(dump, reduced, "{constructed}: the dump reads through the redex");
        let loaded = load_data(&dump).unwrap();
        assert!(
            !val_eq(&loaded, &v),
            "{constructed}: force left the redex in place, so the constructed form differs"
        );
        // The load is data, so it is its own normal form: forcing it is
        // identity (R2) and dumping it again gives the same bytes.
        assert!(Rc::ptr_eq(&force(loaded.clone()).unwrap(), &loaded), "{constructed}");
        assert_eq!(dump_data(&loaded).unwrap(), dump, "{constructed}");
        assert_eq!(canonical_data_bytes(&loaded).unwrap(), canonical_data_bytes(&v).unwrap());
    }
}

#[test]
fn d3_non_data_rejected() {
    assert!(dump_data(&pin(nat_u(1))).is_err());
    assert!(dump_data(&law(BigUint::from(1u32), nat_u(0), nat_u(0))).is_err());
}

#[test]
fn d4_table_transport_backward_only() {
    let fwd = json!({"table": [["a", 0, 1], ["n", "5"]], "root": 0});
    assert!(load_table(&fwd).is_err());
    let selfref = json!({"table": [["a", 0, 0]], "root": 0});
    assert!(load_table(&selfref).is_err());
    let ok = json!({"table": [["n", "5"], ["n", "2"], ["a", 0, 1]], "root": 2});
    assert!(val_eq(&load_table(&ok).unwrap(), &app(nat_u(5), nat_u(2))));
}

#[test]
fn d1_full_dump_rejects_cycles_forward_refs_and_depth() {
    // contract.md "Codec Laws / Clause D1, full dump".
    assert!(load_full(&json!(["r", 0])).is_err());
    assert!(load_full(&json!(["a!", 0, ["r", 0], ["n", "1"]])).is_err());
    assert!(load_full(&json!(["a!", 1, ["n", "1"], ["r", 1]])).is_err());

    // Derived from the ceiling rather than restated: a fixture that names its
    // own number stops testing the guard the moment the guard moves, and this
    // one did — it was 520 against a ceiling of 512. The full dump has its
    // own ceiling since it nests along a program's pinned calls (codec
    // chapter, "The full dump nests along pins").
    let mut deep = json!(["n", "0"]);
    for _ in 0..(x0k_plan::codec::MAX_FULL_DUMP_DEPTH + 8) {
        deep = json!(["p", deep]);
    }
    assert!(load_full(&deep).is_err());
    x0k_plan::datum::dismantle_dump_value(deep);
}

#[test]
fn d3_nat_hex_canonical_forms() {
    // contract.md "Codec Laws / Clause D3, canonical JSON".
    for bad in [
        json!(["n", ""]),
        json!(["n", "00"]),
        json!(["n", "0f"]),
        json!(["n", "F"]),
        json!(["n", "0x10"]),
        json!(["n", "-1"]),
        json!(["n", "1", "extra"]),
        json!(["z", "1"]),
    ] {
        assert!(load_data(&bad).is_err(), "{bad}");
    }
    assert!(val_eq(&load_data(&json!(["n", "0"])).unwrap(), &nat_u(0)));
    assert!(val_eq(&load_data(&json!(["n", "10"])).unwrap(), &nat_u(16)));
}

#[test]
fn d5_decode_ctor_reads_data_spines() {
    // contract.md "Codec Laws / Clause D5, constructor decoding".
    let value = app(app(nat_u(7), nat_u(11)), app(nat_u(0), nat_u(1)));
    let (tag, args) = decode_ctor(&value).unwrap();
    assert_eq!(tag, BigUint::from(7u32));
    assert_eq!(args.len(), 2);
    assert!(val_eq(&args[0], &nat_u(11)));
    assert!(val_eq(&args[1], &app(nat_u(0), nat_u(1))));
    assert!(decode_ctor(&app(pin(nat_u(0)), nat_u(1))).is_err());
}

```

## Seed laws

**Clause S1 — data round-trips.** For data values (pins permitted in
*argument* positions of bare-nat-headed spines, never as executable
heads), and for bare pins and laws whose contents are data,
`load_seed ∘ save_seed` is structural identity: the constructor
templates the saver plants are exactly what load-time evaluation
undoes. A value like `A(P(9), 4)` is outside this clause — it is not
data at all (an arity-1 pin at the head *executes*, and errs), and
loading refuses it with that error (clause S6). A value whose head *executes successfully* is outside it too,
and less visibly: the default load returns the normal form, with no
error to mark the substitution. Clause S5 states that case and its
remedy.

**Clause S2 — the pin id is the hash of the bytes.** `compute_pin_id`
is deterministic, 64 hex chars (BLAKE3-256), and distinguishes
distinct values.

**Clause S3 — equal values have equal canonical bytes.** The
structural-canonical writer, `save_canonical_seed`, depends only on the
value: two values equal under `val_eq` serialize to the same bytes however
each was built — sharing a subtree by reference, spelling it once per
occurrence, or loaded from a dump with whatever sharing the dump recorded.
Pin ids are taken over those bytes, so a program built along two paths has
one pin. The Preserving writer, `save_seed`, promises no such thing: it
dedups by object identity, so it records the heap, and its bytes for one
value may differ with sharing (including the reference's per-law-depth
pin-row artifact, documented in the codec chapter). The clause is checked
three ways per value: as built, spelled as a tree with no sharing, and with
every equal subtree shared. `vectors/v57_one_value_shared.json` and
`v58_one_value_spelled_twice.json` freeze one value both ways: two
Preserving seeds, one canonical seed, one pin.

**Clause S4 — preserving load is a byte fixpoint.** For any seed emitted by
this serializer, `save_seed(load_seed_with_mode(seed, Preserving)) == seed`.
The loaded graph reuses the `Rc` allocated for every referenced scope row,
including a compiled law referenced from multiple call sites. Normalizing is
still the default and its established bytes remain the reference anchor.

<a name="chunk-seed-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#seed-laws`</sub>

```rust {#seed-laws}

#[test]
fn s1_seed_round_trips_structurally() {
    let mut rng = Rng(0x5EED);
    for _ in 0..300 {
        let v = force(gen_data(&mut rng, 3)).unwrap();
        let bytes = save_seed(&v).unwrap();
        assert!(val_eq(&load_seed(&bytes).unwrap(), &v), "data round-trip");
    }
    for v in [
        pin(nat_u(5)),
        law(BigUint::from(2u32), nat_u(7), nat_u(1)),
        pin(law(BigUint::from(1u32), nat_u(3), nat_u(1))),
        // A pin in an ARGUMENT position of a bare-nat-headed spine is data.
        app(app(nat_u(9), pin(nat_u(5))), nat_u(4)),
    ] {
        let bytes = save_seed(&v).unwrap();
        assert!(val_eq(&load_seed(&bytes).unwrap(), &v), "{v:?}");
    }
}

#[test]
fn s2_pin_id_shape_and_discrimination() {
    let a = compute_pin_id(&nat_u(1)).unwrap();
    let b = compute_pin_id(&nat_u(1)).unwrap();
    let c = compute_pin_id(&nat_u(2)).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(a.len(), 64);
    assert!(a.bytes().all(|ch| ch.is_ascii_hexdigit()));
}

#[test]
fn s1_seed_header_counts_and_padding() {
    // contract.md "Seed-Format Laws / Clause S1, framing".
    let n = save_seed(&nat_u(42)).unwrap();
    assert_eq!(n.len() % 8, 0);
    assert_eq!(seed_counts(&n), [0, 0, 0, 1, 0]);

    let w = save_seed(&nat_u(300)).unwrap();
    assert_eq!(w.len() % 8, 0);
    assert_eq!(seed_counts(&w), [0, 0, 1, 0, 0]);

    let b = save_seed(&nat_big(BigUint::from(1u32) << 80u32)).unwrap();
    assert_eq!(b.len() % 8, 0);
    assert_eq!(seed_counts(&b), [0, 1, 0, 0, 0]);

    let p = save_seed(&pin(nat_u(7))).unwrap();
    assert_eq!(p.len() % 8, 0);
    assert_eq!(seed_counts(&p), [1, 0, 0, 1, 1]);
}

#[test]
fn s2_seed_loader_refuses_bad_framing_and_bounds() {
    // contract.md "Seed-Format Laws / Clause S2, atom and scope bounds".
    assert!(load_seed(&[0u8; 39]).is_err());
    assert!(load_seed(&[0u8; 41]).is_err());

    let mut huge_size = Vec::new();
    for count in [0u64, 1, 0, 0, 0] {
        huge_size.extend_from_slice(&count.to_le_bytes());
    }
    huge_size.extend_from_slice(&u64::MAX.to_le_bytes());
    assert!(load_seed(&huge_size).is_err());
}

#[test]
fn s3_seed_loader_rejects_nonzero_trailing_padding() {
    // contract.md "Seed-Format Laws / Clause S3, fragment encoding".
    let mut bytes = save_seed(&pin(nat_u(7))).unwrap();
    let last = bytes.last_mut().unwrap();
    *last |= 0b1000_0000;
    assert!(load_seed(&bytes).is_err());
}

#[test]
fn s5_pin_id_is_blake3_of_seed_bytes() {
    // contract.md "Seed-Format Laws / Clause S5, pin id".
    let value = law(BigUint::from(2u32), nat_u(7), app(nat_u(0), nat_u(1)));
    let bytes = save_seed(&value).unwrap();
    let expected = blake3::hash(&bytes).to_hex().to_string();
    assert_eq!(compute_pin_id(&value).unwrap(), expected);
}

/// The value spelled as a tree: every occurrence of a subtree is its own
/// allocation.
fn unshared(v: &V) -> V {
    match &**v {
        Val::Nat(n) => nat_big(n.to_biguint()),
        Val::Pin { inner, .. } => pin(unshared(inner)),
        Val::Law { arity, name, body } => law(arity.clone(), unshared(name), unshared(body)),
        Val::App(f, x) => app(unshared(f), unshared(x)),
        Val::Hol => v.clone(),
    }
}

/// The value with every equal subtree shared: one allocation per distinct
/// subtree, found by `val_eq` against those already built.
fn hash_consed(v: &V, built: &mut Vec<V>) -> V {
    let node = match &**v {
        Val::Nat(n) => nat_big(n.to_biguint()),
        Val::Pin { inner, .. } => pin(hash_consed(inner, built)),
        Val::Law { arity, name, body } => {
            let name = hash_consed(name, built);
            law(arity.clone(), name, hash_consed(body, built))
        }
        Val::App(f, x) => {
            let f = hash_consed(f, built);
            app(f, hash_consed(x, built))
        }
        Val::Hol => return v.clone(),
    };
    if let Some(existing) = built.iter().find(|b| val_eq(b, &node)) {
        return existing.clone();
    }
    built.push(node.clone());
    node
}

/// Data whose subtrees repeat: few distinct leaves and heads, so equal
/// subtrees recur as separate allocations.
fn gen_repeating(rng: &mut Rng, depth: u32) -> V {
    if depth == 0 || rng.below(3) == 0 {
        nat_u(rng.below(3))
    } else if rng.below(4) == 0 {
        pin(gen_repeating(rng, depth - 1))
    } else {
        app(app(nat_u(rng.below(2)), gen_repeating(rng, depth - 1)), gen_repeating(rng, depth - 1))
    }
}

/// Clause S3 for one value: as built, as a tree, and fully shared.
fn assert_one_seed(v: &V) {
    let spellings = [v.clone(), unshared(v), hash_consed(v, &mut Vec::new())];
    let seeds: Vec<J> =
        spellings.iter().map(|s| observed(save_canonical_seed(s).map(|b| seed_hex(&b)))).collect();
    for (spelling, seed) in spellings.iter().zip(&seeds) {
        assert!(val_eq(spelling, v), "a spelling is the same value");
        assert_eq!(seed, &seeds[0], "{v:?}");
    }
    if seeds[0].is_string() {
        let ids: Vec<String> = spellings.iter().map(|s| compute_pin_id(s).unwrap()).collect();
        assert!(ids.iter().all(|id| id == &ids[0]), "{v:?}");
    }
}

#[test]
fn s3_equal_values_have_equal_seed_bytes() {
    // contract.md "Seed laws / Clause S3".
    let shared = app(app(nat_u(7), nat_u(300)), pin(nat_u(5)));
    let inner = law(BigUint::from(1u32), nat_u(3), nat_u(1));
    let body = body_apply(shared.clone(), shared.clone());
    let mut values = vec![
        // Data reaching one subtree twice.
        app(app(nat_u(9), shared.clone()), shared.clone()),
        // A law whose body repeats a subexpression, bare and pinned.
        law(BigUint::from(2u32), nat_u(7), body.clone()),
        pin(law(BigUint::from(1u32), nat_u(3), body.clone())),
        // A law holding one nested law twice.
        law(BigUint::from(2u32), nat_u(7), body_apply(quote(inner.clone()), quote(inner.clone()))),
        // One law at two nesting depths.
        app(app(nat_u(9), inner.clone()), law(BigUint::from(1u32), nat_u(8), quote(inner.clone()))),
    ];
    let mut rng = Rng(0x5EED_C0A5);
    values.extend((0..200).map(|_| gen_repeating(&mut rng, 5)));
    values.extend((0..100).map(|_| force(gen_data(&mut rng, 4)).unwrap()));
    for v in &values {
        assert_one_seed(v);
    }
    // Every value vector of the corpus, loaded with its dump's sharing.
    let mut corpus = 0usize;
    for entry in fs::read_dir(vectors_dir()).expect("vectors dir").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let vector = read_deep_json(&path);
        if vector["kind"] != "value" {
            continue;
        }
        if let Ok(v) = load_full(&vector["value"]) {
            assert_one_seed(&v);
            corpus += 1;
        }
    }
    // CONTROL: the corpus walk saw the corpus.
    assert!(corpus > 40, "{corpus} value vectors");
    // The frozen pair: one value, two Preserving seeds, one canonical seed.
    let record = |name: &str| read_deep_json(&vectors_dir().join(format!("frozen/{name}.json")))["expect"].clone();
    let (shared, twice) = (record("v57_one_value_shared"), record("v58_one_value_spelled_twice"));
    assert_ne!(shared["seed"], twice["seed"], "the Preserving writer records the sharing");
    assert_eq!(shared["canonical_seed"], twice["canonical_seed"]);
    assert_eq!(shared["pin_id"], twice["pin_id"]);
    assert!(shared["pin_id"].is_string(), "{shared}");
}

```

The preserving corpus is intentionally outside `vectors/*.json`, which the
differential harness sends to the reference evaluator. Its full-dump value has
one compiled-law-shaped node referenced twice, and it records both the
preserving seed and the default normalizing result as Rust-owned goldens:

<a name="chunk-preserving-shared-law-vector"></a><sub>[`vectors/ours/preserving_shared_law.json`](../../crates/x0k-plan/vectors/ours/preserving_shared_law.json) · `#preserving-shared-law-vector`</sub>

```json {#preserving-shared-law-vector file="vectors/ours/preserving_shared_law.json"}
{
  "kind": "preserving_seed",
  "comment": "Rust-only seed-load contract: one compiled law is shared by two call sites; the reference evaluator has no preserving mode.",
  "value": [
    "a!", 2,
    ["a!", 1, ["n", "63"], ["l!", 0, "1", ["n", "72616873"], ["n", "1"]]],
    ["r", 0]
  ],
  "seed_hex": "01000000000000000000000000000000010000000000000002000000000000000600000000000000736861720000000063017239f6f4a9171f00000000000000",
  "default_anchor": {
    "existing_vector": "v22_seed_law_dedup.json",
    "normalizing_resave_hex": "0100000000000000000000000000000000000000000000000300000000000000090000000000000001006e3231f6f4f851a254d4e14e0000"
  }
}
```

The first two tests pin the new identity contract directly. The third proves
that omitting the mode still selects the old normalizing path on an existing
parity vector and holds it to a pre-change byte golden:

<a name="chunk-preserving-seed-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#preserving-seed-laws`</sub>

```rust {#preserving-seed-laws}
fn preserving_fixture() -> J {
    serde_json::from_str(include_str!("../vectors/ours/preserving_shared_law.json")).unwrap()
}

#[test]
fn preserving_roundtrip_fixpoint() {
    let fixture = preserving_fixture();
    let value = load_full(&fixture["value"]).unwrap();
    let encoded = save_seed(&value).unwrap();
    let loaded = load_seed_with_mode(&encoded, SeedLoadMode::Preserving).unwrap();
    let reencoded = save_seed(&loaded).unwrap();
    assert_eq!(reencoded, encoded);
    let Val::App(inner, right) = &*loaded else {
        panic!("preserving fixture root changed shape");
    };
    let Val::App(_, left) = &**inner else {
        panic!("preserving fixture inner application changed shape");
    };
    assert!(
        Rc::ptr_eq(left, right),
        "shared law was reconstructed twice"
    );
    assert_eq!(seed_hex(&encoded), fixture["seed_hex"].as_str().unwrap());
}

#[test]
fn preserving_default_untouched() {
    let fixture = preserving_fixture();
    let vector: J =
        serde_json::from_str(include_str!("../vectors/v22_seed_law_dedup.json")).unwrap();
    assert_eq!(
        fixture["default_anchor"]["existing_vector"],
        "v22_seed_law_dedup.json"
    );
    let encoded = save_seed(&load_full(&vector["value"]).unwrap()).unwrap();
    let implicit = save_seed(&load_seed(&encoded).unwrap()).unwrap();
    let explicit =
        save_seed(&load_seed_with_mode(&encoded, SeedLoadMode::Normalizing).unwrap()).unwrap();
    assert_eq!(implicit, explicit);
    assert_eq!(
        seed_hex(&implicit),
        fixture["default_anchor"]["normalizing_resave_hex"]
            .as_str()
            .unwrap()
    );
}
```

### A bundle is a redex, so the mode is not a preference

For most values the two modes differ only in sharing. For a *compile bundle*
they differ in what the value is. The transport packs three compiled values as
`A(A(entry, reify), kroot)`, and `entry` is a law of arity one — so the bundle
is a saturated application, a redex by construction. Normalizing load reduces
it, because normalization cannot reduce only the constructor spines the saver
planted; it reduces everything. What comes back is the program's output rather
than the program.

That reduction is what the record until now called law-arity mangling. On
`Servitor.Methodology/build_then_express` the inner application fires to a
nat, `split_bundle` reports "bundle inner not an App", and the arities look
lost. They are not: the seed bytes carry every arity exactly, and the
preserving load returns the bundle structurally unchanged. Measured across
the eight pinned cog artifacts, normalizing load changes the value in all
eight and only that one fails loudly — the other seven still destructure as a
bundle, with an `entry` that is no longer the entry. The loud case was the
lucky one, which is why one defect stood for a class.

The vector reproduces that class at a size whose goldens fit on the page: a
three-law bundle in the transport's shape, arities 1/3/2 as the real
artifacts carry them, with an entry law whose body quotes a nat so its
reduction is visible at a glance.

<a name="chunk-seed-arity-bundle-vector"></a><sub>[`vectors/ours/seed_arity_bundle.json`](../../crates/x0k-plan/vectors/ours/seed_arity_bundle.json) · `#seed-arity-bundle-vector`</sub>

```json {#seed-arity-bundle-vector file="vectors/ours/seed_arity_bundle.json"}
{
  "kind": "preserving_seed",
  "comment": "Rust-only seed-load contract: the gls transport bundle A(A(entry, reify), kroot) is a saturated redex, so normalizing load runs it instead of loading it (the 2026-07-19 'law-arity mangling' report). Entry quotes 7, so the reduced inner node is that nat.",
  "value": [
    "a",
    ["a",
      ["l", "1", ["n", "7972746e65"], ["a", ["n", "0"], ["n", "7"]]],
      ["l", "3", ["n", "7966696572"], ["n", "1"]]
    ],
    ["l", "2", ["n", "746f6f726b"], ["n", "1"]]
  ],
  "seed_hex": "01000000000000000000000000000000030000000000000005000000000000000d00000000000000656e74727900000072656966790000006b726f6f74000000010007030242b29a39dc2457b3e8cf4fb6d074282367624c0100000000000000",
  "normalizing_resave_hex": "010000000000000000000000000000000100000000000000030000000000000005000000000000006b726f6f74000000070102e2ece8f4a74400000000000000"
}
```

**Clause S5 — a saturated spine survives only a preserving load.** For a value
containing a live redex, `save_seed` then `load_seed_with_mode(…, Preserving)`
is structural identity and a byte fixpoint. The same bytes through the default
normalizing load yield the redex's normal form — a different value, returned
without error. Durable-value callers take `Preserving`; the reference-parity
lane keeps the default.

<a name="chunk-seed-arity-laws"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#seed-arity-laws`</sub>

```rust {#seed-arity-laws}
fn seed_arity_fixture() -> J {
    serde_json::from_str(include_str!("../vectors/ours/seed_arity_bundle.json")).unwrap()
}

/// The three bundle members' law arities, or `None` if the bundle no longer
/// destructures into three laws.
fn bundle_law_arities(bundle: &V) -> Option<[BigUint; 3]> {
    let (entry, reify, kroot) = split_bundle(bundle).ok()?;
    let law_arity = |v: &V| match &**v {
        Val::Law { arity, .. } => Some(arity.clone()),
        _ => None,
    };
    Some([law_arity(&entry)?, law_arity(&reify)?, law_arity(&kroot)?])
}

#[test]
fn seed_arity_preserving_load_returns_the_bundle() {
    let fixture = seed_arity_fixture();
    let bundle = load_full(&fixture["value"]).unwrap();
    assert_eq!(
        bundle_law_arities(&bundle),
        Some([1u32.into(), 3u32.into(), 2u32.into()]),
        "fixture is not the transport bundle shape"
    );
    let encoded = save_seed(&bundle).unwrap();
    assert_eq!(seed_hex(&encoded), fixture["seed_hex"].as_str().unwrap());

    let loaded = load_seed_with_mode(&encoded, SeedLoadMode::Preserving).unwrap();
    assert!(val_eq(&loaded, &bundle), "preserving load changed the bundle");
    assert_eq!(save_seed(&loaded).unwrap(), encoded, "not a byte fixpoint");
    assert_eq!(
        bundle_law_arities(&loaded),
        Some([1u32.into(), 3u32.into(), 2u32.into()])
    );
}

#[test]
fn seed_arity_normalizing_load_reduces_the_bundle() {
    let fixture = seed_arity_fixture();
    let bundle = load_full(&fixture["value"]).unwrap();
    let encoded = save_seed(&bundle).unwrap();

    // No error: the default load succeeds and hands back the normal form.
    let loaded = load_seed(&encoded).unwrap();
    assert!(!val_eq(&loaded, &bundle));
    let Val::App(inner, _) = &*loaded else {
        panic!("normalizing load changed the root shape");
    };
    // `entry` fired against `reify`; its body quoted 7, so that is the inner.
    assert!(val_eq(inner, &nat_u(7)));
    assert!(bundle_law_arities(&loaded).is_none());
    assert!(split_bundle(&loaded).is_err());
    assert_eq!(
        seed_hex(&save_seed(&loaded).unwrap()),
        fixture["normalizing_resave_hex"].as_str().unwrap()
    );
}
```

### A load whose evaluation fails is an error

> **Adjudication D-027: ruled, accepted by the operator on 2026-09-26.**

S5 is the case where evaluating a loaded template *succeeds* and hands back
something other than what was saved. This is the other case: the evaluation
fails. The bytes decode, the scope walk builds the constructor template, and
forcing it errs, because the saved value is a refused spine
(`v23_law_extra_args`, a bare `Law` with a fourth argument), a strict
primitive handed an unknown opcode (`v35_trace_forces_first_arg`), or
`A(P(9), 4)` from clause S1.

Until 2026-09-26 the normalizing load answered such a seed with the raw
template, as the reference's `seed.py` does, and no clause said so. The two
loaders then disagreed on it, and on nothing else: legacy's fallback kept its
pins as `(P(0) x)` applications, this one kept built `Pin` nodes. The frozen
record's `resave` field pinned this loader's side of a choice nobody had made.
The fallback is a value no evaluation produced. A caller that loads a seed to
run it cannot tell it from a value that loaded, and a caller that saves it
again writes a seed for something the original seed never meant.

**Clause S6 — a failed load is the evaluation's error.** If evaluating a
seed's decoded template fails, `load_seed` returns that evaluation's
`EvalError`, the same kind `force` returns on the value that was saved, and
no value. Preserving load evaluates nothing, so it still returns the template,
and S4's byte fixpoint still holds on these seeds.

**S6's exception, by name: the save refusal (D-035).** A value holding an
application spine headed by the pin `<1>` with three or more arguments has
no seed. `save_seed` and `compute_pin_id` refuse it with
`EvalError::PinOneSpine`, so there are no bytes for S6 to load. The format
writes the law `{a n b}` as exactly the spine `(<1> n a b)`, and under D-001
the two are different values. If the spine were written, its bytes would
load as the law, and the spine would load as a value it is not. The refusal
holds wherever the spine sits: at the root, held unforced as an argument,
inside a pin, or inside a suspension. A law still saves to the bytes it
always saved to. A `<1>` spine of one or two arguments is not the exception.
Its bytes are its own, and S6 holds on it as on any refusing value.

The frozen corpus records it. Each value vector whose seed's evaluation errs
has a `resave` observation of that error's kind, where it used to hold the
bytes of the saved fallback: seven of them, `v23`, `v28`, `v30`, `v34`, `v35`,
`v36` and `v38`. `v33`, `(<1> 5 2 1)`, is the exception: its `seed`, `pin_id`
and `resave` observations are the save refusal, `PinOneSpine`. Until D-035
they held the bytes and id of the law `{2 5 1}`, and its seed loaded as that
law.

<a name="chunk-seed-failed-load"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#seed-failed-load`</sub>

```rust {#seed-failed-load}
/// A seed whose evaluation fails does not load, and says why in the same
/// words `force` does; the preserving load, which evaluates nothing, still
/// returns the template byte for byte.
#[test]
fn s6_a_failed_load_is_the_evaluations_error() {
    let refused = |value: J| -> V { load_full(&value).expect("the vector decodes") };
    let v23: J = serde_json::from_str(include_str!("../vectors/v23_law_extra_args.json")).unwrap();
    let v35: J =
        serde_json::from_str(include_str!("../vectors/v35_trace_forces_first_arg.json")).unwrap();
    for (value, kind) in [
        (refused(v23["value"].clone()), "InvalidInput: evaluator"),
        (refused(v35["value"].clone()), "UnknownOuterOpcode: 42"),
        (app(pin(nat_u(9)), nat_u(4)), "UnknownOuterOpcode: 9"),
    ] {
        let evaluated = force(value.clone()).expect_err("the value is refused");
        assert_eq!(error_kind(&evaluated), kind);
        let bytes = save_seed(&value).unwrap();
        let loaded = load_seed(&bytes).expect_err("a refused value must not load");
        assert_eq!(error_kind(&loaded), kind, "{value:?}");
        let kept = load_seed_with_mode(&bytes, SeedLoadMode::Preserving).unwrap();
        assert_eq!(save_seed(&kept).unwrap(), bytes, "preserving is still a fixpoint");
    }
}
```

The exception's test holds the refusal on v33 and `(<1> 2 3 0)` wherever
they sit, and holds the controls beside them. v33's seed and pin id from
before the ruling are the law `{2 5 1}`'s, unchanged, and those bytes load
as that law in both modes. A spine of one or two arguments still saves, and
S6 holds on it:

<a name="chunk-pin-one-spine-refused"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#pin-one-spine-refused`</sub>

```rust {#pin-one-spine-refused}
/// D-035: a `<1>` spine of three or more arguments has no seed. Saving it
/// and naming it are refused by kind, wherever it sits; the law the format
/// would have written it as still saves to the bytes it always did.
#[test]
fn s6_exception_a_pin_one_spine_is_refused_at_save() {
    let spine = |n: u64, a: u64, b: u64| app(app(app(pin(nat_u(1)), nat_u(n)), nat_u(a)), nat_u(b));
    // A durable `Pending(tag, arg, k)` holding `held` in its argument and its
    // continuation: the value `vm_server`'s `snapshot` writes.
    let suspension = |held: V| app(app(app(nat_u(0), nat_u(1)), held.clone()), app(nat_u(0), held));
    let v33: J =
        serde_json::from_str(include_str!("../vectors/v33_legacy_outer_opcode_refused.json")).unwrap();
    let v33 = load_full(&v33["value"]).expect("v33 decodes");
    let held_pin = pin(app(nat_u(0), spine(2, 3, 0)));
    let refused = [
        ("v33 (<1> 5 2 1)", v33.clone()),
        ("(<1> 2 3 0)", spine(2, 3, 0)),
        ("(<1> 2 3 0 0)", app(spine(2, 3, 0), nat_u(0))),
        ("held unforced", app(nat_u(0), spine(2, 3, 0))),
        ("inside a pin", held_pin.clone()),
        ("a pin's own interior", pin(spine(2, 3, 0))),
        ("inside a law body", law(BigUint::from(1u32), nat_u(0), quote(spine(2, 3, 0)))),
        ("inside a suspension", suspension(spine(2, 3, 0))),
        ("v33 inside a suspension", suspension(v33.clone())),
    ];
    for (what, value) in &refused {
        let saved = save_seed(value).expect_err(what);
        assert_eq!(error_kind(&saved), "PinOneSpine", "{what}: {saved}");
        assert!(saved.to_string().contains("D-035"), "{what}: {saved}");
        let named = compute_pin_id(value).expect_err(what);
        assert_eq!(error_kind(&named), "PinOneSpine", "{what}: {named}");
    }
    let named = pin_id(&held_pin).expect_err("a pin holding the spine has no id");
    assert_eq!(error_kind(&named), "PinOneSpine");
    for value in [&v33, &spine(2, 3, 0)] {
        let evaluated = force(value.clone()).expect_err("the spine is refused when forced");
        assert_eq!(error_kind(&evaluated), "UnknownOuterOpcode: 1");
    }

    // The law the format would have written v33 as: the same bytes and the
    // same id as before the ruling, and those bytes mean the law alone.
    let v33_law = law(BigUint::from(2u32), nat_u(5), nat_u(1));
    let law_seed = "010000000000000000000000000000000000000000000000030000000000000004000000000000000105023259f6f400";
    let bytes = save_seed(&v33_law).unwrap();
    assert_eq!(seed_hex(&bytes), law_seed);
    assert_eq!(
        compute_pin_id(&v33_law).unwrap(),
        "b32266bce0184df943179e068caa0de7e11c9c712d02173078fae9bd98a87999"
    );
    for mode in [SeedLoadMode::Normalizing, SeedLoadMode::Preserving] {
        let loaded = load_seed_with_mode(&bytes, mode).unwrap();
        assert!(val_eq(&loaded, &v33_law), "{mode:?}: {loaded:?}");
    }
    for value in [law(BigUint::from(3u32), nat_u(2), nat_u(0)), pin(v33_law.clone())] {
        save_seed(&value).unwrap();
        compute_pin_id(&value).unwrap();
    }

    // One or two arguments: bytes of its own, and S6 as for any refusing value.
    let short = [
        app(pin(nat_u(1)), nat_u(2)),
        app(app(pin(nat_u(1)), nat_u(2)), nat_u(3)),
    ];
    for value in &short {
        let bytes = save_seed(value).unwrap();
        let evaluated = force(value.clone()).expect_err("refused when forced");
        let loaded = load_seed(&bytes).expect_err("a refused value must not load");
        assert_eq!(error_kind(&loaded), error_kind(&evaluated), "{value:?}");
        let kept = load_seed_with_mode(&bytes, SeedLoadMode::Preserving).unwrap();
        assert!(val_eq(&kept, value), "{value:?}: preserving load is the value");
        assert_eq!(save_seed(&kept).unwrap(), bytes, "{value:?}: not a byte fixpoint");
        let held = app(nat_u(0), value.clone());
        let held_bytes = save_seed(&held).unwrap();
        assert!(val_eq(&load_seed(&held_bytes).unwrap(), &held), "{value:?} held unforced");
    }
}
```

### A pin whose interior is a redex does not decode

> **Adjudication D-034: ruled, accepted by the operator on 2026-10-03.**

A **redex** is a spine whose head `h` has `n` arguments and
`1 ≤ A(h) ≤ n`. `SPEC.txt`'s `X` has no rule for executing a pin that holds
one, and `S0(0 i) = Ei; <i>` evaluates `i` before it wraps it, so no
evaluation builds one. Only bytes can describe one. Until 2026-10-03 every
decoder built it, and the machine refused it at execution
(`_bexec: bad pin content`), after it had been stored and hashed.
`vm_server`'s `restore` takes a client's inline seed bytes into its
snapshot store, so a malformed pin could be stored and hashed into
snapshots before anything ran it.

**Clause S7 — a pinned redex is refused at decode.** `load_full` (tree and
DAG forms), `load_table`, and `load_seed` in both modes refuse a pin whose
interior is a redex with `EvalError::RedexPin`, which names the head. The
refusal holds wherever the pin sits, at the root or inside a law. An
interior in weak head normal form (a partial application, `A(h) > n`, or
a stuck head) decodes, and so does a redex nested in its arguments: that
is the depth `E` leaves a pin's interior at (D-032), and evaluation
produces such pins. Nothing is reduced to make bytes admissible, because a
pin's id is the hash of its constructed form (D-022). A decode refusal is
a typed error, never a value (D-027).

The refused cases are `v27` (`<(<0> 7)>`, a pinned nat of arity 1 applied
to one argument) and `v45` (`<({2 0 1} {1 0 0xb6} 0)>`, a law of arity 2
applied to two), each in every transport, including the seed bytes that
`save_seed` wrote for them before the ruling. The admitted cases are
`v41` to `v44`, and three shapes built by hand. This is x0k's ruling, not
agreement with an engine. reaver and `Plan.hs` load `v45` and answer 182,
because each holds a pin's interior as a thunk and forces it at execution,
which goes beyond what `SPEC.txt` says.

<a name="chunk-pinned-redex-refused"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#pinned-redex-refused`</sub>

```rust {#pinned-redex-refused}
/// A full dump in tree form as `load_table`'s post-order table.
fn tree_to_table(node: &J) -> J {
    fn row(node: &J, rows: &mut Vec<J>) -> usize {
        let arr = node.as_array().expect("a tree node");
        let made = match arr[0].as_str().expect("a tag") {
            "n" => json!(["n", arr[1]]),
            "a" => {
                let (f, x) = (row(&arr[1], rows), row(&arr[2], rows));
                json!(["a", f, x])
            }
            "p" => {
                let inner = row(&arr[1], rows);
                json!(["p", inner])
            }
            "l" => {
                let (name, body) = (row(&arr[2], rows), row(&arr[3], rows));
                json!(["l", arr[1], name, body])
            }
            other => panic!("not a tree node: {other}"),
        };
        rows.push(made);
        rows.len() - 1
    }
    let mut rows = Vec::new();
    let root = row(node, &mut rows);
    json!({ "table": rows, "root": root })
}

/// Every decoder refuses a pinned redex, by kind, in every transport; the
/// WHNF interiors evaluation produces decode, and round-trip through a seed.
#[test]
fn s7_a_pinned_redex_is_refused_at_decode() {
    let vector = |text: &str| -> J { serde_json::from_str::<J>(text).unwrap()["value"].clone() };
    let refuses = |result: Result<V, EvalError>, kind: &str, what: &str| match result {
        Ok(v) => panic!("{what}: decoded a pinned redex: {v:?}"),
        Err(e) => assert_eq!(error_kind(&e), kind, "{what}: {e}"),
    };
    // The seed bytes `save_seed` wrote for each vector before D-034: the
    // stored form such a pin had, which a snapshot store could hold.
    let refused = [
        (
            "v27",
            vector(include_str!("../vectors/v27_pin_interior.json")),
            "RedexPin: a pinned nat",
            "01000000000000000000000000000000000000000000000002000000000000000300000000000000000732af48000000",
        ),
        (
            "v45",
            vector(include_str!("../vectors/v45_pinned_redex_executed.json")),
            "RedexPin: a law",
            "01000000000000000000000000000000000000000000000005000000000000000b00000000000000010002b6056274f9138756d4e12633db45e8fe0200000000",
        ),
    ];
    for (name, value, kind, seed) in &refused {
        refuses(load_full(value), kind, &format!("{name} load_full"));
        refuses(load_table(&tree_to_table(value)), kind, &format!("{name} load_table"));
        let bytes = seed_from_hex(seed);
        refuses(load_seed(&bytes), kind, &format!("{name} load_seed"));
        refuses(
            load_seed_with_mode(&bytes, SeedLoadMode::Preserving),
            kind,
            &format!("{name} preserving load"),
        );
    }
    // The DAG form, and a pinned redex inside a law body: the check is on
    // every pin, not on the root.
    let dag: J = json!(["p!", 0, ["a!", 1, ["p!", 2, ["n", "0"]], ["n", "7"]]]);
    refuses(load_full(&dag), "RedexPin: a pinned nat", "DAG load_full");
    let in_law: J = json!(["l", "1", ["n", "0"], ["a", ["n", "0"], refused[0].1.clone()]]);
    refuses(load_full(&in_law), "RedexPin: a pinned nat", "inside a law");

    // Admitted: what evaluation produces. v41 pins a stuck head; v42 to v44
    // carry v41's refusing term below a pin's interior or in a stuck
    // argument, where neither decoding nor `E` reaches it.
    let k2 = json!(["l", "2", ["n", "0"], ["n", "1"]]);
    let admitted = [
        vector(include_str!("../vectors/v41_bad_pinned_app_refused.json")),
        vector(include_str!("../vectors/v42_stuck_arg_not_forced.json")),
        vector(include_str!("../vectors/v43_pin_interior_whnf_only.json")),
        vector(include_str!("../vectors/v44_pin_literal_interior_not_forced.json")),
        // A partial application: a law of arity 2 given one argument.
        json!(["p", ["a", k2, ["n", "5"]]]),
        // A stuck head: a nat applied to anything.
        json!(["p", ["a", ["a", ["n", "0"], ["n", "1"]], ["n", "2"]]]),
        // A redex in the interior's argument, not at its head.
        json!(["p", ["a", ["n", "0"], ["a", ["p", ["n", "0"]], ["n", "7"]]]]),
    ];
    for value in &admitted {
        let decoded = load_full(value).unwrap_or_else(|e| panic!("{value}: {e}"));
        let tabled = load_table(&tree_to_table(value)).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert!(val_eq(&decoded, &tabled), "{value}: the two transports differ");
        let bytes = save_seed(&decoded).unwrap();
        let kept = load_seed_with_mode(&bytes, SeedLoadMode::Preserving)
            .unwrap_or_else(|e| panic!("{value}: preserving load: {e}"));
        assert_eq!(save_seed(&kept).unwrap(), bytes, "{value}: not a byte fixpoint");
    }
}
```

The hole the ruling closes was at `vm_server`'s `restore`. It verified that a
client's inline bytes hash to the snapshot's name, kept them in the store, and
only then decoded them. It now decodes first, so a refused seed is never kept:

<a name="chunk-pinned-redex-restore"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#pinned-redex-restore`</sub>

```rust {#pinned-redex-restore}
/// A durable `Pending` holding v27's pin, built in Rust because no decoder
/// will build it: `restore` refuses its bytes and keeps nothing.
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn s7_restore_refuses_a_pinned_redex_and_keeps_nothing() {
    let store = tempfile::tempdir().unwrap();
    let mut server = SuspensionServer::spawn_keeping(Some(store.path()));
    let redex_pin = pin(app(pin(nat_u(0)), nat_u(7)));
    let pending = app(app(app(nat_u(0), nat_u(0)), redex_pin), app(nat_u(0), nat_u(0)));
    let bytes = save_seed(&pending).unwrap();
    let name = format!("blake3:{}", blake3::hash(&bytes).to_hex());
    let refused = server.answer(&json!({"op": "restore", "snapshot": name, "seed": seed_hex(&bytes)}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["error"].as_str().unwrap().contains("D-034"), "{refused}");
    let kept = fs::read_dir(store.path()).unwrap().count();
    assert_eq!(kept, 0, "a refused snapshot was kept");
}
```

## Failure taxonomy

**Clause F1 — errors, never panics.** On any input value, evaluation
returns `Ok` or `Err(EvalError)`; on any input *bytes*, the loaders do
the same. Unknown opcodes, malformed BPLAN spines, arity underflows in
prims, exceeded limits, hostile seed headers — all are `Err`. (The
adversarial no-panic sweep at fuzz scale lives in the differ's pure
lane; here the named cases are pinned, including two crafted seeds
that once reached real overflow panics: a bignat word count whose byte
size overflows `usize`, and a fragment size-of-size flood past 63 zero
bits.)

The clause is enforced structurally rather than by review: `src/` holds
**no** `expect`, `unwrap`, `unreachable!`, or `panic!` at all. What were
once machine-invariant panic sites — post-order stack balance, Elim's
six-argument unpacking, size-class-guarded casts, length-guarded
`try_into` after an exact-length `take`, saturation-guaranteed indexing
in opcode dispatch and the body interpreter — are guarded lookups
returning `EvalError::InternalInvariant`, so a regressed invariant
degrades to an error rather than unwinding into the host. The two
remaining unreachable branches take a benign value instead of panicking
and are marked `PANIC-JUSTIFIED` with the argument that reaches them. A
new panicking construct anywhere in `src/` is a contract violation on
sight; that is a grep, not a judgement call.

**Clause F2 — divergence is refused in kind.** A tail-recursive loop —
which this machine *could* run forever in constant space — is refused
at the work-stack limit, because the reference refuses it too and a
program that only terminates on one engine is a portability bug waiting
to be discovered by a third implementer.

<a name="chunk-failure-taxonomy"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#failure-taxonomy`</sub>

```rust {#failure-taxonomy}

#[test]
fn f1_named_failures_are_errors() {
    for bad in [
        app(pin(nat_u(42)), nat_u(0)), // unknown opcode
        app(pin(nat_u(66)), nat_u(0)), // empty-name BPLAN dispatch
        bop("Frob", &[nat_u(1)]),      // unknown prim name
        bop("Add", &[nat_u(1)]),       // arity underflow
    ] {
        assert!(force(bad).is_err());
    }
}

#[test]
fn f1_hostile_seed_bytes_error_cleanly() {
    // Bignat word count whose byte size overflows: header says one
    // bignat of u64::MAX words.
    let mut evil = Vec::new();
    for count in [0u64, 1, 0, 0, 0] {
        evil.extend_from_slice(&count.to_le_bytes());
    }
    evil.extend_from_slice(&u64::MAX.to_le_bytes());
    assert!(load_seed(&evil).is_err());
    // Fragment size-of-size flood: one hole in scope, one fragment,
    // then 128 zero bits — the unary prefix must be refused, not shifted.
    let mut flood = Vec::new();
    for count in [1u64, 0, 0, 0, 1] {
        flood.extend_from_slice(&count.to_le_bytes());
    }
    flood.extend_from_slice(&[0u8; 16]);
    assert!(load_seed(&flood).is_err());
}

#[test]
fn f2_tail_recursion_runs_in_constant_space() {
    // This clause used to read `f2_tail_loop_refused`, and asserted that
    // `loop(x) = self x` ERRORS. That contract was false, and D-012 retired
    // it by executing the other two evaluators on the identical term:
    // reaver — PLAN proper, frozen and canonical — runs it forever, and so
    // does marduk. Only legacy "refuses", and only with CPython's
    // `RecursionError`, which is the very imitation machine.md says is gone.
    // Our own pre-Spec refusal was an artifact of the anti-TCO frame design,
    // never a semantic property. PLAN is Turing-complete and `SPEC.txt`'s own
    // `E[<>] = E[<>]` is a deliberate non-terminating rule; an evaluator that
    // refused tail loops would be the one disobeying.
    //
    // What IS true, and is what Phase 3b actually bought, is this: a
    // TERMINATING tail recursion runs in constant space. Phase 5 —
    // Compiler.main on our evaluator — depends on it, and until now nothing
    // tested it but a hand-read RSS measurement recorded in prose.
    //
    // count(n) = S0(2 p:0 l:0 a:0 z:0 m:self o:n) — the eliminator's succ
    // arm applies `m` to n-1, so `m = self` IS the tail call, and the zero
    // arm returns the literal 0. In an arity-1 law body a bare `0` is the
    // self reference and a bare `1` is the argument, so every literal has to
    // be quoted.
    let r_self = nat_u(0);
    let r_arg = nat_u(1);
    let lit = |n: u64| quote(nat_u(n));
    // `succ` is the m handler: `self` makes the call recursive, any other
    // value makes it stop after exactly one step.
    let counter = |succ: V| {
        let spine = body_apply(
            body_apply(
                body_apply(
                    body_apply(
                        body_apply(body_apply(lit(2), lit(0)), lit(0)),
                        lit(0),
                    ),
                    lit(0),
                ),
                succ,
            ),
            r_arg.clone(),
        );
        pin(law(
            BigUint::from(1u32),
            nat_u(0),
            body_apply(quote(pin(nat_u(0))), spine),
        ))
    };

    // Comfortably past DEPTH_LIMIT: a tail call must not grow value depth,
    // and 250_000 frames would have been fatal before the FrameEnd deletion.
    let deep = DEPTH_LIMIT + 150_000;
    let out = force(app(counter(r_self.clone()), nat_u(deep)))
        .expect("tail recursion must not exhaust anything");
    assert!(val_eq(&out, &nat_u(0)), "expected 0, got {out:?}");

    // The assertion above is vacuous-SHAPED on its own: the zero arm returns
    // 0 and 0 is the expected answer, so an evaluator that collapsed to the
    // zero arm on the FIRST step would also pass it. This is the
    // discriminator. Replacing `self` with a literal leaves the succ arm as a
    // stuck application, and its argument shows exactly one decrement has
    // happened — which proves the succ arm is what fires for a non-zero
    // scrutinee, so reaching 0 above required walking the whole way down.
    let one_step = force(app(counter(lit(5)), nat_u(deep))).expect("one step must not error");
    assert!(
        val_eq(&one_step, &app(nat_u(5), nat_u(deep - 1))),
        "expected the succ arm to fire once and decrement, got {one_step:?}"
    );
}

#[test]
fn m4_generated_public_boundaries_do_not_panic() {
    // contract.md "Machine Invariants / Clause M4, public no-panic boundary".
    let mut rng = Rng(0xB0A11D);
    for _ in 0..200 {
        let v = gen_data(&mut rng, 4);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _ = force(v.clone());
            let _ = dump_data(&v);
            let _ = canonical_data_bytes(&v);
            let _ = save_seed(&v).and_then(|bytes| load_seed(&bytes));
            let _ = compute_pin_id(&v);
            let _ = decode_ctor(&v);
        }));
        assert!(outcome.is_ok(), "public value boundary panicked");

        let blob_len = rng.below(160) as usize;
        let blob: Vec<u8> = (0..blob_len).map(|_| rng.below(256) as u8).collect();
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _ = load_seed(&blob);
        }));
        assert!(outcome.is_ok(), "public byte boundary panicked");
    }
}
```

## Durable host suspensions

The evaluator protocol exposes a compiled continuation through a process-local
handle, but the handle is not the suspension. A `snapshot` binds the compiled
reifying dispatch into that open continuation and seed-encodes the resulting
ordinary `Pending(tag, arg, k_closed)` PLAN value, naming it `blake3:<hex>` of
those bytes. A `restore` reverses only that host convention: it proves the
bytes hash to the name, loads the seed, recovers the reifying dispatch from
`k_closed`, and gives the value a new process-local handle. No constructor or
reduction rule participates beyond its existing meaning. A snapshot is asked
`inline` to carry its bytes on the wire; otherwise the server keeps them in its
snapshot store (`X0K_VM_SNAPSHOTS`), and a restore names the snapshot alone.

The executable oracle is a program this chapter carries: the fixture below,
tangled to `tests/fixtures/protocol-fixture.gls` and compiled by `vm_server`
itself, from source, by the self-hosted compiler and the compiler seed the
repository holds, as any client's source is compiled. Nothing pins it, so a
first compile takes seconds and the shared cog cache answers every later one.
Its entry `fan_out` runs two tasks and merges the first acceptable result.
Those are three effects, which give a shallow suspension at the first task,
whose continuation still holds the compiled program, and a deep one at the
merge, after a pure selection over a list built from what the two tasks
answered. Every clause that drives a server here — the suspensions, S7's
restore, and the protocol and budget clauses below — drives this program, so
a clone of the published repository checks them exactly as x0k does. The
fixture's other entry, `converge`, is the frozen corpus's cog `c09`
(§ "The frozen corpus"): an effect that answers with a list of steps, and a
recursive law that performs one effect per step.

Until 2026-10-04 the oracle was Servitor's pinned `Strategies.fanout_ab` cog,
which only an x0k checkout holds, and these clauses ran only there. The
fixture keeps that cog's shape, which is everything the clauses observe: two
effect operations called three times in the same order, the same first-order
argument (a pair of task numbers), the same scripted answers (a result with
an acceptability flag, twice, then a number), and the same selection, a
recursive law over a two-element list the program constructs. Its names are
its own, so its compiled size is too (re-pinned below).

<a name="chunk-protocol-fixture"></a><sub>[`tests/fixtures/protocol-fixture.gls`](../../crates/x0k-plan/tests/fixtures/protocol-fixture.gls) · `#protocol-fixture`</sub>

```gallowglass {#protocol-fixture file="tests/fixtures/protocol-fixture.gls"}
eff Plan  { plan_steps : Nat → Steps }
eff Apply { keep_ref : Nat → Nat  drop_ref : Nat → Nat  add_ref : Nat → Nat }
eff Fan   { run_task : Nat → Outcome  merge_ref : Nat → Nat }

type Step =
  | Keep Nat
  | Drop Nat
  | Add Nat
  | Stop

type Steps =
  | SNil
  | SCons Step Steps

type Drive =
  | Pending Nat Nat Nat
  | Done Nat

let _reify : Nat → Nat → Nat → {} Drive
  = fn tag arg k → Pending tag arg k

let _kroot : Nat → Nat → {} Drive
  = fn d v → Done v

let apply_steps : Steps → {Apply | r} Nat
  = fix fn self → fn steps → match steps {
      | SNil          → pure 0
      | SCons st rest → match st {
          | Keep rr → (k1 ← keep_ref rr in self rest)
          | Drop rr → (k2 ← drop_ref rr in self rest)
          | Add rr  → (k3 ← add_ref rr in self rest)
          | Stop    → pure 0
        }
    }

let converge : Nat → {Plan, Apply | r} Nat
  = fn frontier → (
      ss ← plan_steps frontier in
      apply_steps ss
    )

type Outcome =
  | Outcome Nat Nat        -- result ⊕ acceptability flag (1 = acceptable)

type Candidate =
  | Candidate Nat Nat

type Candidates =
  | CNil
  | CCons Candidate Candidates

type Choice =
  | NoChoice
  | Chose Nat

let first_ok : Candidates → {} Choice
  = fix fn self → fn cs → match cs {
      | CNil → NoChoice
      | CCons c rest → match c {
          | Candidate result ok → match ok {
              | 0 → self rest
              | _ → Chose result
            }
        }
    }

type TaskPair =
  | TaskPair Nat Nat

let fan_out : TaskPair → {Fan | r} Nat
  = fn pair → match pair {
      | TaskPair task_a task_b → (
          ra ← run_task task_a in
          rb ← run_task task_b in
          match ra {
            | Outcome result_a ok_a →
                match rb {
                  | Outcome result_b ok_b →
                      match (first_ok
                               (CCons (Candidate result_a ok_a)
                                 (CCons (Candidate result_b ok_b) CNil))) {
                        | NoChoice     → pure 0
                        | Chose winner → merge_ref winner
                      }
                }
          }
        )
    }
```

These helpers construct only the program's first-order input and scripted
results:

<a name="chunk-suspension-fixture"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-fixture`</sub>

```rust {#suspension-fixture}
fn suspension_data_nat(n: u64) -> J {
    json!(["n", format!("{n:x}")])
}

fn suspension_ctor(tag: u64, args: &[J]) -> J {
    args.iter().fold(suspension_data_nat(tag), |head, arg| {
        json!(["a", head, arg])
    })
}

/// A data value as the request table vm_server loads: `["n", hex]` and
/// `["a", f, x]` rows, each child before its parent, the root last.
fn suspension_table(value: &J) -> J {
    fn push(value: &J, rows: &mut Vec<J>) -> usize {
        if value[0] == "a" {
            let (head, arg) = (push(&value[1], rows), push(&value[2], rows));
            rows.push(json!(["a", head, arg]));
        } else {
            rows.push(value.clone());
        }
        rows.len() - 1
    }
    let mut rows = Vec::new();
    let root = push(value, &mut rows);
    json!({"table": rows, "root": root})
}

/// The fixture's source, its entry's argument and the scripted answers to
/// its three effects: a rejected result, an accepted one, and the merge.
fn suspension_fixture() -> (String, J, Vec<J>) {
    let source = fs::read_to_string(
        manifest_dir().join("tests/fixtures/protocol-fixture.gls"),
    )
    .unwrap();
    let arg = suspension_table(&suspension_ctor(0, &[suspension_data_nat(10), suspension_data_nat(20)]));
    let results = [
        suspension_ctor(0, &[suspension_data_nat(101), suspension_data_nat(0)]),
        suspension_ctor(0, &[suspension_data_nat(202), suspension_data_nat(1)]),
        suspension_data_nat(777),
    ]
    .iter()
    .map(suspension_table)
    .collect();
    (source, arg, results)
}
```

A test process owns one server child and speaks the public line protocol:

<a name="chunk-suspension-server"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-server`</sub>

```rust {#suspension-server}
struct SuspensionServer {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl SuspensionServer {
    fn spawn() -> Self {
        Self::spawn_keeping(None)
    }

    /// A server whose snapshots are kept under `store` (none when `None`).
    fn spawn_keeping(store: Option<&std::path::Path>) -> Self {
        Self::spawn_budgeted(store, None)
    }

    /// A server whose snapshot store holds at most `budget` bytes.
    fn spawn_budgeted(store: Option<&std::path::Path>, budget: Option<u64>) -> Self {
        Self::spawn_with(store, budget, None)
    }

    /// A server whose reduction memo is kept under `memo` (vm-server,
    /// "Remembering a pure reduction"); every other server's is off, so no
    /// clause reads or fills the host's.
    fn spawn_remembering(memo: &std::path::Path) -> Self {
        Self::spawn_with(None, None, Some(memo))
    }

    fn spawn_with(store: Option<&std::path::Path>, budget: Option<u64>, memo: Option<&std::path::Path>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vm_server"));
        if let Some(budget) = budget {
            command.env("X0K_VM_SNAPSHOTS_BUDGET", budget.to_string());
        }
        command.env("X0K_VM_MEMO", memo.map_or("off".into(), |dir| dir.as_os_str().to_owned()));
        // The compiler seed is the one this checkout holds, whatever the
        // environment names: vm_server finds it from `SERVITOR_ROOT` when that
        // is set, and from its own checkout otherwise.
        let mut child = command
            .env_remove("SERVITOR_ROOT")
            .env("X0K_VM_SNAPSHOTS", store.map_or("off".into(), |dir| dir.as_os_str().to_owned()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
        }
    }

    fn call(&mut self, request: &J) -> J {
        let response = self.answer(request);
        assert_eq!(
            response.get("ok").and_then(J::as_bool),
            Some(true),
            "{response}"
        );
        response
    }

    fn answer(&mut self, request: &J) -> J {
        serde_json::to_writer(&mut self.stdin, request).unwrap();
        self.stdin.write_all(b"\n").unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        assert_ne!(self.stdout.read_line(&mut line).unwrap(), 0);
        serde_json::from_str(line.trim_end()).unwrap()
    }
}

impl Drop for SuspensionServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
```

The comparison retains exactly the journal-visible boundary: a Pending's
numeric operation tag and compact `dump_data` argument bytes, or a Done's
compact final-value bytes. Handles and protocol metadata cannot influence the
oracle:

<a name="chunk-suspension-boundaries"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-boundaries`</sub>

```rust {#suspension-boundaries}
#[derive(Debug, PartialEq)]
enum SuspensionBoundary {
    Pending(u64, Vec<u8>),
    Done(Vec<u8>),
}

fn suspension_boundary(response: &J) -> SuspensionBoundary {
    match response.get("status").and_then(J::as_str) {
        Some("pending") => SuspensionBoundary::Pending(
            response.get("tag").and_then(J::as_u64).unwrap(),
            serde_json::to_vec(response.get("arg").unwrap()).unwrap(),
        ),
        Some("done") => {
            SuspensionBoundary::Done(serde_json::to_vec(response.get("value").unwrap()).unwrap())
        }
        status => panic!("unexpected suspension response status {status:?}"),
    }
}

fn suspension_compile_start(server: &mut SuspensionServer, source: &str, arg: &J) -> J {
    server.call(&json!({
        "op": "compile", "source": source, "module": "Fixture", "entry": "fan_out"
    }));
    server.call(&json!({"op": "start", "arg": arg}))
}

fn suspension_continue(
    server: &mut SuspensionServer,
    mut pending: J,
    results: &[J],
) -> Vec<SuspensionBoundary> {
    let mut boundaries = Vec::new();
    for result in results {
        pending = server.call(&json!({"op": "resume", "k": pending["k"], "result": result}));
        boundaries.push(suspension_boundary(&pending));
    }
    boundaries
}
```

The first oracle compares every boundary after the captured Pending against a
separate uninterrupted process. The import process is genuinely fresh and is
never compiled; only the seed and the first scripted result enter it:

<a name="chunk-suspension-roundtrip-identical"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-roundtrip-identical`</sub>

```rust {#suspension-roundtrip-identical}
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn suspension_roundtrip_identical() {
    let (source, arg, results) = suspension_fixture();

    let mut uninterrupted = SuspensionServer::spawn();
    let reference_pending = suspension_compile_start(&mut uninterrupted, &source, &arg);
    let reference = suspension_continue(&mut uninterrupted, reference_pending, &results);

    let mut exporter = SuspensionServer::spawn();
    let captured = suspension_compile_start(&mut exporter, &source, &arg);
    let exported = exporter.call(&json!({"op": "snapshot", "k": captured["k"], "inline": true}));

    let mut imported = SuspensionServer::spawn();
    let imported_pending = imported.call(&json!({
        "op": "restore", "snapshot": exported["snapshot"], "seed": exported["seed"]
    }));
    assert_eq!(
        suspension_boundary(&captured),
        suspension_boundary(&imported_pending)
    );
    let resumed = suspension_continue(&mut imported, imported_pending, &results);
    assert_eq!(resumed, reference);
}
```

The second oracle asks the identity-sensitive question directly at both
depths. It compares repeated exports from one heap, then imports into a fresh
heap and exports again. Any difference is a codec failure, not something the
host protocol may normalize away:

<a name="chunk-suspension-seed-stable"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-seed-stable`</sub>

```rust {#suspension-seed-stable}
fn suspension_seed_difference(before: &str, after: &str) -> String {
    let differing_digit = before
        .bytes()
        .zip(after.bytes())
        .position(|(left, right)| left != right);
    match differing_digit {
        Some(digit) => {
            let byte = digit / 2;
            format!(
                "byte {byte}: {} -> {}",
                &before[byte * 2..byte * 2 + 2],
                &after[byte * 2..byte * 2 + 2]
            )
        }
        None => format!(
            "common prefix {} bytes, then length differs",
            before.len() / 2
        ),
    }
}

#[derive(Debug)]
struct SuspensionSeedObservation {
    stable: bool,
    before_bytes: u64,
    after_bytes: u64,
    before_nodes: u64,
    after_nodes: u64,
    before_hash: String,
    after_hash: String,
    difference: String,
    export_us: u128,
    import_us: u128,
}

fn suspension_seed_check(
    server: &mut SuspensionServer,
    pending: &J,
) -> SuspensionSeedObservation {
    let export_started = Instant::now();
    let first = server.call(&json!({"op": "snapshot", "k": pending["k"], "inline": true}));
    let export_us = export_started.elapsed().as_micros();
    let second = server.call(&json!({"op": "snapshot", "k": pending["k"], "inline": true}));
    assert_eq!(first["seed"], second["seed"]);
    assert_eq!(first["snapshot"], second["snapshot"]);

    let mut fresh = SuspensionServer::spawn();
    let import_started = Instant::now();
    let imported = fresh.call(&json!({
        "op": "restore", "snapshot": first["snapshot"], "seed": first["seed"]
    }));
    let import_us = import_started.elapsed().as_micros();
    let roundtrip = fresh.call(&json!({"op": "snapshot", "k": imported["k"], "inline": true}));
    let first_bytes = seed_from_hex(first["seed"].as_str().unwrap());
    let roundtrip_bytes = seed_from_hex(roundtrip["seed"].as_str().unwrap());
    let stable = first["seed"] == roundtrip["seed"] && first["snapshot"] == roundtrip["snapshot"];
    let difference = if stable {
        "bytes identical".to_string()
    } else {
        suspension_seed_difference(
            first["seed"].as_str().unwrap(),
            roundtrip["seed"].as_str().unwrap(),
        )
    };
    SuspensionSeedObservation {
        stable,
        before_bytes: first["bytes"].as_u64().unwrap(),
        after_bytes: roundtrip["bytes"].as_u64().unwrap(),
        before_nodes: seed_counts(&first_bytes)[4],
        after_nodes: seed_counts(&roundtrip_bytes)[4],
        before_hash: first["snapshot"].as_str().unwrap().to_string(),
        after_hash: roundtrip["snapshot"].as_str().unwrap().to_string(),
        difference,
        export_us,
        import_us,
    }
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn preserving_sharing_reconstructed() {
    let (source, arg, _) = suspension_fixture();
    let mut server = SuspensionServer::spawn();
    let shallow = suspension_compile_start(&mut server, &source, &arg);
    let observation = suspension_seed_check(&mut server, &shallow);
    // The node count is the sharing; the bytes also move with the law names
    // the compiler writes, as a do chain's did when its body hint began to
    // count its depth.
    assert_eq!(observation.before_nodes, 355, "compiled-law sharing changed: {observation:?}");
    assert_eq!(
        (observation.before_bytes, observation.before_nodes),
        (1_472, 355),
        "compiled-law sharing fixture changed: {observation:?}"
    );
    assert_eq!(
        (observation.after_bytes, observation.after_nodes),
        (observation.before_bytes, observation.before_nodes),
        "preserving load changed compiled-law sharing: {observation:?}"
    );
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn suspension_seed_stable() {
    let (source, arg, results) = suspension_fixture();
    let mut server = SuspensionServer::spawn();
    let shallow = suspension_compile_start(&mut server, &source, &arg);
    let shallow_observation = suspension_seed_check(&mut server, &shallow);

    let middle = server.call(&json!({"op": "resume", "k": shallow["k"], "result": results[0]}));
    let deep = server.call(&json!({"op": "resume", "k": middle["k"], "result": results[1]}));
    let deep_observation = suspension_seed_check(&mut server, &deep);

    for observation in [&shallow_observation, &deep_observation] {
        assert!(
            observation.stable,
            "suspension seed changed: {observation:?}"
        );
        assert_eq!(observation.before_bytes, observation.after_bytes);
        assert_eq!(observation.before_nodes, observation.after_nodes);
        assert_eq!(observation.before_hash, observation.after_hash);
        assert_eq!(observation.difference, "bytes identical");
    }
    assert_eq!(shallow_observation.before_nodes, 355, "compiled-law sharing changed: {shallow_observation:?}");
    assert_eq!(
        (
            shallow_observation.before_bytes,
            shallow_observation.before_nodes
        ),
        (1_472, 355)
    );
    assert_eq!(deep_observation.before_bytes, 152);
    assert!(shallow_observation.export_us > 0 && shallow_observation.import_us > 0);
    assert!(deep_observation.export_us > 0 && deep_observation.import_us > 0);
}
```

A snapshot outlives the server that took it. Here the first server stops
after a snapshot of the middle suspension, and a second server, which never
compiled anything and shares only the snapshot store, restores it by name and
answers every later boundary the uninterrupted run answered. The store holds
bytes that must hash to their name: a changed file, or a name nothing was kept
under, is refused by name and the server keeps serving. The host that meets
either refusal replays instead, because a snapshot is a cache
(`x0k:architecture/execution-journal` §3):

<a name="chunk-suspension-snapshot-survives"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-snapshot-survives`</sub>

```rust {#suspension-snapshot-survives}
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn a_snapshot_survives_the_server_that_took_it() {
    let (source, arg, results) = suspension_fixture();
    let store = tempfile::tempdir().unwrap();

    let mut uninterrupted = SuspensionServer::spawn();
    let reference_pending = suspension_compile_start(&mut uninterrupted, &source, &arg);
    let reference = suspension_continue(&mut uninterrupted, reference_pending, &results);

    let mut first = SuspensionServer::spawn_keeping(Some(store.path()));
    let shallow = suspension_compile_start(&mut first, &source, &arg);
    let middle = first.call(&json!({"op": "resume", "k": shallow["k"], "result": results[0]}));
    let taken = first.call(&json!({"op": "snapshot", "k": middle["k"]}));
    assert_eq!(taken["stored"], true, "{taken}");
    assert!(taken.get("seed").is_none(), "a stored snapshot crosses by name: {taken}");
    drop(first);

    let mut second = SuspensionServer::spawn_keeping(Some(store.path()));
    let restored = second.call(&json!({"op": "restore", "snapshot": taken["snapshot"]}));
    assert_eq!(suspension_boundary(&restored), reference[0]);
    let resumed = suspension_continue(&mut second, restored, &results[1..]);
    assert_eq!(resumed, reference[1..]);

    let name = taken["snapshot"].as_str().unwrap();
    let kept = store.path().join(format!("{}.seed", name.trim_start_matches("blake3:")));
    let mut bytes = fs::read(&kept).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&kept, &bytes).unwrap();
    let changed = second.answer(&json!({"op": "restore", "snapshot": name}));
    assert_eq!(changed["ok"], false);
    assert!(changed["error"].as_str().unwrap().contains("does not verify"), "{changed}");

    let absent = format!("blake3:{}", "0".repeat(64));
    let missing = second.answer(&json!({"op": "restore", "snapshot": absent}));
    assert!(missing["error"].as_str().unwrap().contains("is absent"), "{missing}");
    let alive = second.answer(&json!({"op": "snapshot", "k": 999_999}));
    assert!(alive["error"].as_str().unwrap().contains("unknown continuation handle"), "{alive}");
}
```

The store has a budget, `X0K_VM_SNAPSHOTS_BUDGET` bytes. Keeping a snapshot
past it removes the least recently used others until the rest fit under
seven eighths of it, and a restore counts as a use. Learning the store's size
takes a listing and a stat of every file in it, so a server takes one at its
first new snapshot and again only when what it has kept since would pass the
budget; the eighth left free is what its next keeps fill before another.
Here the budget holds any two of the three
suspensions of the fixture's run but not all three. The shallow snapshot is
restored after the middle one is taken, so taking the deep one removes the
middle one: its restore is refused as absent (the host would replay), the
server keeps serving, the other two still restore, and the store's files stay
within the budget:

<a name="chunk-suspension-snapshot-budget"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-snapshot-budget`</sub>

```rust {#suspension-snapshot-budget}
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn the_snapshot_store_keeps_to_its_budget_and_drops_the_least_recently_used() {
    let (source, arg, results) = suspension_fixture();
    let mut probe = SuspensionServer::spawn();
    let mut pending = suspension_compile_start(&mut probe, &source, &arg);
    let mut sizes = Vec::new();
    for result in &results[..2] {
        sizes.push(probe.call(&json!({"op": "snapshot", "k": pending["k"], "inline": true}))["bytes"].as_u64().unwrap());
        pending = probe.call(&json!({"op": "resume", "k": pending["k"], "result": result}));
    }
    sizes.push(probe.call(&json!({"op": "snapshot", "k": pending["k"], "inline": true}))["bytes"].as_u64().unwrap());
    let budget = sizes.iter().sum::<u64>() - 1;

    let store = tempfile::tempdir().unwrap();
    let mut server = SuspensionServer::spawn_budgeted(Some(store.path()), Some(budget));
    let shallow = suspension_compile_start(&mut server, &source, &arg);
    let first = server.call(&json!({"op": "snapshot", "k": shallow["k"]}));
    let middle = server.call(&json!({"op": "resume", "k": shallow["k"], "result": results[0]}));
    let second = server.call(&json!({"op": "snapshot", "k": middle["k"]}));
    std::thread::sleep(std::time::Duration::from_millis(20));
    server.call(&json!({"op": "restore", "snapshot": first["snapshot"]}));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let deep = server.call(&json!({"op": "resume", "k": middle["k"], "result": results[1]}));
    let third = server.call(&json!({"op": "snapshot", "k": deep["k"]}));
    assert_eq!(third["stored"], true, "{third}");

    let dropped = server.answer(&json!({"op": "restore", "snapshot": second["snapshot"]}));
    assert!(dropped["error"].as_str().unwrap().contains("is absent"), "{dropped}");
    for kept in [&first, &third] {
        server.call(&json!({"op": "restore", "snapshot": kept["snapshot"]}));
    }
    let held: u64 = fs::read_dir(store.path())
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    assert!(held <= budget, "{held} bytes kept over a budget of {budget}");
}
```

Many executions share one server, each under an id its caller assigns (V2).
Two executions of one installed program, named by its content address, run
interleaved and each answers every boundary a run of its own answers, with
its id on every answer. A resume that names the other execution is refused
and leaves the handle resumable; releasing one execution lets its
suspensions go and leaves the other's:

<a name="chunk-suspension-executions-share-a-server"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#suspension-executions-share-a-server`</sub>

```rust {#suspension-executions-share-a-server}
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn executions_run_interleaved_on_one_server_each_under_its_own_id() {
    let (source, arg, results) = suspension_fixture();
    let other_arg = suspension_table(&suspension_ctor(0, &[suspension_data_nat(30), suspension_data_nat(40)]));
    let alone = |arg: &J| {
        let mut server = SuspensionServer::spawn();
        let first = suspension_compile_start(&mut server, &source, arg);
        let mut boundaries = vec![suspension_boundary(&first)];
        boundaries.extend(suspension_continue(&mut server, first, &results));
        boundaries
    };
    let (reference_a, reference_b) = (alone(&arg), alone(&other_arg));

    let mut server = SuspensionServer::spawn();
    let program = server.call(&json!({
        "op": "compile", "source": source, "module": "Fixture", "entry": "fan_out"
    }))["program"].clone();
    server.call(&json!({"op": "compile", "source": "eff Agent {\n  turn : Nat -> Nat\n}\n\nlet prog : Nat -> Nat\n  = fn budget -> c0 <- turn budget in pure c0\n", "module": "Other", "entry": "prog"}));
    let mut a = server.call(&json!({"op": "start", "program": program, "arg": arg, "execution": "exec-a"}));
    let mut b = server.call(&json!({"op": "start", "program": program, "arg": other_arg, "execution": "exec-b"}));
    let (mut seen_a, mut seen_b) = (vec![suspension_boundary(&a)], vec![suspension_boundary(&b)]);

    let crossed = server.answer(&json!({"op": "resume", "k": a["k"], "result": results[0], "execution": "exec-b"}));
    assert!(crossed["error"].as_str().unwrap().contains("belongs to execution"), "{crossed}");
    for result in &results {
        b = server.call(&json!({"op": "resume", "k": b["k"], "result": result, "execution": "exec-b"}));
        assert_eq!(b["execution"], "exec-b", "{b}");
        seen_b.push(suspension_boundary(&b));
        if seen_a.len() < results.len() {
            a = server.call(&json!({"op": "resume", "k": a["k"], "result": results[seen_a.len() - 1]}));
            assert_eq!(a["execution"], "exec-a", "{a}");
            seen_a.push(suspension_boundary(&a));
        }
    }
    assert_eq!(seen_b, reference_b);
    assert_eq!(seen_a[..], reference_a[..results.len()]);

    let restarted = server.call(&json!({"op": "start", "program": program, "arg": other_arg, "execution": "exec-b"}));
    let released = server.call(&json!({"op": "release", "execution": "exec-a"}));
    assert_eq!(released["released"], 1, "{released}");
    let gone = server.answer(&json!({"op": "resume", "k": a["k"], "result": results[results.len() - 1]}));
    assert!(gone["error"].as_str().unwrap().contains("unknown continuation handle"), "{gone}");
    server.call(&json!({"op": "resume", "k": restarted["k"], "result": results[0], "execution": "exec-b"}));
}
```

Both suspension depths now assert seed identity across a fresh process. The
shallow point retains the compiled graph it started with rather than accepting
a normalized replacement, which is evidence that a suspension can be treated as
an identity-stable value; it reopens the corresponding `gallowglass-substrate`
open question, and this chapter reports the finding without revising the
architecture decision.

The fixture's graph is 1,472 bytes / 355 nodes at the shallow point, and the
deep point's 152. They are what the self-hosted compiler writes for this
fixture, and they move with the compiler seed and the fixture's text, which
is why the assertion names the fixture in its failure message: it is a
tripwire for a compilation that changed, not a constant with meaning of its
own. The node count is the sharing and is asserted on its own; the bytes
also move with the law names the compiler writes, which add bytes and no
nodes. The clauses they sit in ask the same questions of any compiled program:
that a preserving load keeps the shallow graph's sharing node for node, and
that both depths are byte-stable across a fresh process.

Servitor's `Strategies.fanout_ab`, the oracle until 2026-10-04, was 1,520 /
355 and 152: as many nodes, and a deep point of the same size, with
longer names in its laws. It was 1,824 / 473 and 144 while its pinned bundle was the
Python bootstrap's, dumped from an in-memory graph and keyed by address; the
native self-host's dumper keys node identity by *content*, so a subterm the
Plan Assembler text spells twice is written once, and the same program
serializes smaller.

## The protocol

The line protocol is the runtime's second promised interface
(`x0k:architecture/plan-vm-public-surface`), written down in
`x0k:implementation/plan-vm/vm-server`. Its clauses are checked here
against a real server, over the same line the suspension clauses use.

**Clause W1: a server says who it is.** A `hello` is answered with the
protocol and its version, the crate version, the server's build digest,
and the machine configuration its counts hold under: the evaluator build,
the jet registry and the jet mode. The build digest is the library's own,
so a client built from one tree can tell a server built from it from any
other. A server that is never sent `hello` serves exactly as it did
before the handshake existed: every other clause in this suite is such a
client.

**Clause W2: a version the server does not speak is refused by kind.** A
`hello` naming another version is answered `ok: false` with a
`protocol_mismatch` failure carrying the version the server speaks, and
the server goes on serving.

**Clause W3: every refusal is typed.** Every `ok: false` answer carries a
`failure` whose `kind` is one of the protocol's, beside an `error` text
that reads as it always did.

The B clauses hold the execution budgets of
`x0k:implementation/plan-vm/vm-server`, "Budgets", the same way.

<a name="chunk-protocol-clauses"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#protocol-clauses`</sub>

```rust {#protocol-clauses}
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn w1_a_server_says_who_it_is() {
    use x0k_plan::protocol::{check_hello, hello, Expectation, PROTOCOL_VERSION};
    let (source, arg, _) = suspension_fixture();
    let mut server = SuspensionServer::spawn();
    let answer = server.call(&hello());
    let identity = check_hello(&answer, &Expectation::this_build()).expect("a server of this build");
    assert_eq!(identity.version, PROTOCOL_VERSION);
    assert_eq!(identity.build, x0k_plan::selfhost::evaluator_build());
    assert_eq!(identity.package, env!("CARGO_PKG_VERSION"));
    for field in ["jet_registry", "jet_mode"] {
        assert!(answer["machine"][field].as_str().is_some_and(|value| !value.is_empty()), "{answer}");
    }
    let unsaid = suspension_compile_start(&mut SuspensionServer::spawn(), &source, &arg);
    let said = suspension_compile_start(&mut server, &source, &arg);
    assert_eq!(suspension_boundary(&said), suspension_boundary(&unsaid));
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn w2_another_version_is_refused_by_kind() {
    use x0k_plan::protocol::PROTOCOL_VERSION;
    let mut server = SuspensionServer::spawn();
    let refused = server.answer(&json!({"op": "hello", "version": PROTOCOL_VERSION + 1}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["failure"]["kind"], "protocol_mismatch", "{refused}");
    assert_eq!(refused["failure"]["speaks"], PROTOCOL_VERSION, "{refused}");
    server.call(&json!({"op": "hello", "version": PROTOCOL_VERSION}));
}

/// The retained grade (`x0k:implementation/plan-vm/recorder`): the server
/// keeps a row per request, and a failure of a bound surfaces the ring as
/// it stood, which stays readable after later requests.
#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn w3r_the_server_retains_its_recent_requests_and_a_failure_surfaces_them() {
    let mut server = SuspensionServer::spawn();
    server.call(&json!({"op": "hello", "version": x0k_plan::protocol::PROTOCOL_VERSION}));
    let refused = server.answer(&json!({"op": "start"}));
    assert_eq!(refused["failure"]["kind"], "invalid_input", "{refused}");
    let quiet = server.call(&json!({"op": "retained"}));
    assert_eq!(quiet["columns"][1], "op", "{quiet}");
    let ops = |said: &J, table: &str| said.pointer(table).and_then(J::as_array).map(|rows|
        rows.iter().map(|row| (row[1].as_str().unwrap_or("").to_string(), row[3].as_str().unwrap_or("").to_string()))
            .collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!(ops(&quiet, "/rows"), [("hello".into(), "ok".into()), ("start".into(), "invalid_input".into())]);
    assert!(quiet["surfaced"].is_null(), "a request the server would not accept is no trigger: {quiet}");

    let bound = server.answer(&json!({"op": "resume", "k": 0, "result": [[[[[[[[[[0]]]]]]]]]]}));
    assert_eq!(bound["failure"]["kind"], "resource_limit", "{bound}");
    server.call(&json!({"op": "hello", "version": x0k_plan::protocol::PROTOCOL_VERSION}));
    let said = server.call(&json!({"op": "retained"}));
    assert_eq!((&said["surfaced"]["trigger"], &said["surfaced"]["request"]), (&json!("resource_limit"), &json!(4)), "{said}");
    let surfaced = ops(&said, "/surfaced/rows");
    assert_eq!(surfaced.len(), 4, "what led up to the failure, ending with it: {said}");
    assert_eq!(surfaced[3].1, "resource_limit");
    assert_eq!(ops(&said, "/rows").len(), 5, "the ring went on past it: {said}");
    assert!(said["bytes"].as_u64().unwrap() <= said["budget"].as_u64().unwrap(), "{said}");
    assert!(said["captures"]["budget"].as_u64().is_some_and(|budget| budget > 0),
        "the snapshot store's budget is reported beside the ring's: {said}");
    assert_eq!(said["laws"]["columns"][0], "law", "{said}");
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn w3_every_refusal_is_typed() {
    let mut server = SuspensionServer::spawn();
    for (request, kind, error) in [
        (json!({"op": "frob"}), "invalid_input", "unknown op \"frob\""),
        (json!({"op": "evaluate"}), "invalid_input", "evaluate without result"),
        (json!({"op": "resume", "result": {"table": [["n", "0"]], "root": 0}}), "invalid_input", "resume without k"),
        (json!({"op": "snapshot", "k": 999_999}), "invalid_input", "unknown continuation handle 999999"),
        (json!({"op": "start"}), "invalid_input", "received before compile"),
        (json!({"op": "resume", "k": 0, "result": [[[[[[[[[[0]]]]]]]]]]}), "resource_limit", "request nesting depth"),
    ] {
        let refused = server.answer(&request);
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["failure"]["kind"], kind, "{request} -> {refused}");
        assert!(refused["error"].as_str().unwrap().contains(error), "{refused}");
    }
}
```

**Clause B1: an execution's step budget is enforced, and its exhaustion
is typed.** A `start` with `limits: {"steps": n}` spends at most `n`
steps. One step short of what its first segment costs, it is answered
`ok: false` with a `budget_exhausted` failure of the execution's scope,
naming the budget and what was consumed, and not resumable, because a
start holds nothing. With exactly the cost it reaches the boundary an
unbudgeted start reaches, with nothing remaining. A limit the server does
not enforce is refused, not ignored.

**Clause B2: an exhausted resume stays resumable with a new budget.** A
`resume` its budget stops leaves its suspension held, names the handle in
the failure, and a resume of the same handle with a larger budget reaches
the boundary an unbudgeted resume reaches, at the same cost.

**Clause B3: a budget never changes what a segment costs.** A run under a
budget answers every boundary an unbudgeted run answers, each request
spending the same steps (`graded-introspection` §4). What remains is the
budget less what was spent, carried across suspensions to the resumes
that name no budget of their own, and a run granted one step less than its
whole cost is stopped at its last segment, by the execution's budget.

<a name="chunk-budget-clauses"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#budget-clauses`</sub>

```rust {#budget-clauses}
fn steps_spent(answer: &J) -> u64 {
    answer["spent"]["steps"].as_u64().unwrap_or_else(|| panic!("no steps spent in {answer}"))
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn b1_an_execution_step_budget_is_enforced_and_its_exhaustion_typed() {
    let (source, arg, _) = suspension_fixture();
    let mut server = SuspensionServer::spawn();
    let unbudgeted = suspension_compile_start(&mut server, &source, &arg);
    let cost = steps_spent(&unbudgeted);
    assert!(cost > 1, "{unbudgeted}");

    let short = server.answer(&json!({"op": "start", "arg": arg, "execution": "short",
        "limits": {"steps": cost - 1}}));
    assert_eq!(short["ok"], false, "{short}");
    let failure = &short["failure"];
    assert_eq!(failure["kind"], "budget_exhausted", "{short}");
    assert_eq!(failure["resource"], "steps", "{short}");
    assert_eq!(failure["scope"], "execution", "{short}");
    assert_eq!((failure["budget"].as_u64(), failure["consumed"].as_u64()), (Some(cost - 1), Some(cost - 1)));
    assert_eq!(failure["resumable"], false, "{short}");
    assert_eq!(failure["execution"], "short", "{short}");

    let exact = server.call(&json!({"op": "start", "arg": arg, "limits": {"steps": cost}}));
    assert_eq!(suspension_boundary(&exact), suspension_boundary(&unbudgeted));
    assert_eq!((steps_spent(&exact), exact["remaining"]["steps"].as_u64()), (cost, Some(0)));

    let refused = server.answer(&json!({"op": "start", "arg": arg, "limits": {"heap": 1}}));
    assert_eq!(refused["failure"]["kind"], "invalid_input", "{refused}");
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn b2_an_exhausted_resume_stays_resumable_with_a_new_budget() {
    let (source, arg, results) = suspension_fixture();
    let mut reference = SuspensionServer::spawn();
    let first = suspension_compile_start(&mut reference, &source, &arg);
    let expected = reference.call(&json!({"op": "resume", "k": first["k"], "result": results[0]}));
    let cost = steps_spent(&expected);
    assert!(cost > 1, "{expected}");

    let mut server = SuspensionServer::spawn();
    let pending = suspension_compile_start(&mut server, &source, &arg);
    let short = server.answer(&json!({"op": "resume", "k": pending["k"], "result": results[0],
        "limits": {"steps": cost / 2}}));
    let failure = &short["failure"];
    assert_eq!(failure["kind"], "budget_exhausted", "{short}");
    assert_eq!(failure["scope"], "execution", "{short}");
    assert_eq!(failure["consumed"].as_u64(), Some(cost / 2), "{short}");
    assert_eq!((failure["resumable"].as_bool(), &failure["k"]), (Some(true), &pending["k"]), "{short}");

    let resumed = server.call(&json!({"op": "resume", "k": pending["k"], "result": results[0],
        "limits": {"steps": cost}}));
    assert_eq!(suspension_boundary(&resumed), suspension_boundary(&expected));
    assert_eq!(steps_spent(&resumed), cost, "the stopped attempt left nothing behind");
    let spent = server.answer(&json!({"op": "resume", "k": pending["k"], "result": results[0]}));
    assert!(spent["error"].as_str().unwrap().contains("unknown continuation handle"), "{spent}");
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn b3_a_budget_never_changes_what_a_segment_costs() {
    let (source, arg, results) = suspension_fixture();
    let run = |limit: Option<u64>| {
        let mut server = SuspensionServer::spawn();
        server.call(&json!({"op": "compile", "source": source, "module": "Fixture", "entry": "fan_out"}));
        let mut answer = server.answer(&json!({"op": "start", "arg": arg,
            "limits": limit.map(|steps| json!({"steps": steps}))}));
        let mut answers = vec![answer.clone()];
        for result in &results {
            if answer["ok"] != true {
                break;
            }
            answer = server.answer(&json!({"op": "resume", "k": answer["k"], "result": result}));
            answers.push(answer.clone());
        }
        answers
    };
    let free = run(None);
    assert!(free.iter().all(|answer| answer["ok"] == true && answer.get("remaining").is_none()));
    let costs: Vec<u64> = free.iter().map(steps_spent).collect();
    let whole: u64 = costs.iter().sum();

    let budgeted = run(Some(whole));
    let mut left = whole;
    for ((budgeted, free), cost) in budgeted.iter().zip(&free).zip(&costs) {
        assert_eq!(suspension_boundary(budgeted), suspension_boundary(free));
        assert_eq!(steps_spent(budgeted), *cost, "{budgeted}");
        left -= cost;
        assert_eq!(budgeted["remaining"]["steps"].as_u64(), Some(left), "{budgeted}");
    }

    let short = run(Some(whole - 1));
    let (stopped, ran) = short.split_last().unwrap();
    assert_eq!(ran.len(), costs.len() - 1, "every segment but the last ran");
    assert_eq!(stopped["failure"]["kind"], "budget_exhausted", "{stopped}");
    assert_eq!(stopped["failure"]["scope"], "execution", "{stopped}");
    assert_eq!(stopped["failure"]["budget"].as_u64(), Some(costs[costs.len() - 1] - 1), "{stopped}");
}
```

**Clause B4: an execution's memory budget is enforced, its exhaustion is
typed, and a stopped resume stays resumable.** A `start` with `limits:
{"memory": m}` lets the machine build at most `m` bytes for it, counted as
the machine counts them (`x0k:implementation/plan-vm/machine`, "The value
model"). One byte short of what its first segment builds, it is answered
`ok: false` with a `budget_exhausted` failure whose `resource` is
`memory`, of the execution's scope, naming the budget and what was built
when it stopped: the whole segment's building, since the step that
crossed the budget was its last. With exactly what it builds it reaches
the boundary an unbudgeted start reaches, with no memory remaining. A
`resume` its memory budget stops leaves its suspension held, and a resume
of the handle granted more reaches the unbudgeted boundary, building and
spending what the unbudgeted resume does.

**Clause B5: the memory a segment builds is the same number every run.**
Two servers driving one execution answer each request with the same
`spent.memory`, and a server that has already run the execution, its
caches warm, builds the same bytes for the start again. Run under a
memory budget of the whole execution's building, every request spends
what it spends with none, and what remains is the budget less what was
built, carried across suspensions.

<a name="chunk-memory-budget-clauses"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#memory-budget-clauses`</sub>

```rust {#memory-budget-clauses}
fn memory_built(answer: &J) -> u64 {
    answer["spent"]["memory"].as_u64().unwrap_or_else(|| panic!("no memory spent in {answer}"))
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn b4_an_execution_memory_budget_is_enforced_and_its_exhaustion_typed() {
    let (source, arg, results) = suspension_fixture();
    let mut server = SuspensionServer::spawn();
    let unbudgeted = suspension_compile_start(&mut server, &source, &arg);
    let built = memory_built(&unbudgeted);
    assert!(built > 0, "{unbudgeted}");

    let short = server.answer(&json!({"op": "start", "arg": arg, "execution": "short",
        "limits": {"memory": built - 1}}));
    assert_eq!(short["ok"], false, "{short}");
    let failure = &short["failure"];
    assert_eq!(failure["kind"], "budget_exhausted", "{short}");
    assert_eq!(failure["resource"], "memory", "{short}");
    assert_eq!(failure["scope"], "execution", "{short}");
    assert_eq!((failure["budget"].as_u64(), failure["consumed"].as_u64()), (Some(built - 1), Some(built)));
    assert_eq!(failure["resumable"], false, "{short}");
    assert!(short["error"].as_str().unwrap().contains("memory budget"), "{short}");

    let exact = server.call(&json!({"op": "start", "arg": arg, "limits": {"memory": built}}));
    assert_eq!(suspension_boundary(&exact), suspension_boundary(&unbudgeted));
    assert_eq!((memory_built(&exact), exact["remaining"]["memory"].as_u64()), (built, Some(0)));
    assert!(exact["remaining"].get("steps").is_none(), "only the budgeted resource remains: {exact}");

    let mut reference = SuspensionServer::spawn();
    let first = suspension_compile_start(&mut reference, &source, &arg);
    let expected = reference.call(&json!({"op": "resume", "k": first["k"], "result": results[0]}));
    let cost = memory_built(&expected);
    let pending = suspension_compile_start(&mut server, &source, &arg);
    let stopped = server.answer(&json!({"op": "resume", "k": pending["k"], "result": results[0],
        "limits": {"memory": cost / 2}}));
    assert_eq!(stopped["failure"]["resource"], "memory", "{stopped}");
    assert_eq!((stopped["failure"]["resumable"].as_bool(), &stopped["failure"]["k"]), (Some(true), &pending["k"]));
    let resumed = server.call(&json!({"op": "resume", "k": pending["k"], "result": results[0],
        "limits": {"memory": cost}}));
    assert_eq!(suspension_boundary(&resumed), suspension_boundary(&expected));
    assert_eq!(memory_built(&resumed), cost, "the stopped attempt left nothing behind");
    assert_eq!(steps_spent(&resumed), steps_spent(&expected));
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn b5_the_memory_a_segment_builds_is_the_same_every_run() {
    let (source, arg, results) = suspension_fixture();
    let run = |server: &mut SuspensionServer, limit: Option<u64>| {
        server.call(&json!({"op": "compile", "source": source, "module": "Fixture", "entry": "fan_out"}));
        let mut answer = server.answer(&json!({"op": "start", "arg": arg,
            "limits": limit.map(|memory| json!({"memory": memory}))}));
        let mut answers = vec![answer.clone()];
        for result in &results {
            if answer["ok"] != true {
                break;
            }
            answer = server.answer(&json!({"op": "resume", "k": answer["k"], "result": result}));
            answers.push(answer.clone());
        }
        answers
    };
    let mut warm = SuspensionServer::spawn();
    let first = run(&mut warm, None);
    let second = run(&mut SuspensionServer::spawn(), None);
    assert!(first.iter().all(|answer| answer["ok"] == true && answer.get("remaining").is_none()));
    let built: Vec<u64> = first.iter().map(memory_built).collect();
    assert!(built.iter().all(|&bytes| bytes > 0), "{built:?}");
    assert_eq!(second.iter().map(memory_built).collect::<Vec<_>>(), built, "two servers, one count");
    let again = run(&mut warm, None);
    assert_eq!(memory_built(&again[0]), built[0], "a warm server builds what a cold one does");

    let whole: u64 = built.iter().sum();
    let budgeted = run(&mut SuspensionServer::spawn(), Some(whole));
    let mut left = whole;
    for ((budgeted, free), bytes) in budgeted.iter().zip(&first).zip(&built) {
        assert_eq!(suspension_boundary(budgeted), suspension_boundary(free));
        assert_eq!((memory_built(budgeted), steps_spent(budgeted)), (*bytes, steps_spent(free)), "{budgeted}");
        left -= bytes;
        assert_eq!(budgeted["remaining"]["memory"].as_u64(), Some(left), "{budgeted}");
    }
}
```

**Clause B6: a jet never lets a budgeted run do more work than the
budget.** Every step the machine takes normalizing a jetted call's
arguments is charged to the run that met the call, fired or declined
(`x0k:implementation/plan-vm/machine`, "Every run has a step budget"). So
a step budget smaller than what one argument's normalization costs refuses
the run with the machine's typed step-budget refusal, `ResourceLimit {
resource: "run step budget" }` naming the budget, which `vm_server`
answers as `budget_exhausted` (B1) — though everything the machine charges
outside that normalization fits the budget, which is the run a machine
that charged the seam nothing answered. The same budget with jets off
refuses too: a jet is never the difference between a refusal and an
answer the budget did not pay for.

<a name="chunk-jet-budget-clause"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#jet-budget-clause`</sub>

```rust {#jet-budget-clause}
/// `count n`: a tail loop down to 0, about a dozen steps a level.
fn count_down() -> V {
    let lit = |n: u64| quote(nat_u(n));
    let mut spine = lit(2);
    for _ in 0..4 {
        spine = body_apply(spine, lit(0));
    }
    let spine = body_apply(body_apply(spine, nat_u(0)), nat_u(1));
    pin(law(BigUint::from(1u32), nat_big(str_nat("count")), body_apply(quote(pin(nat_u(0))), spine)))
}

/// The steps forcing `v` takes, read off the step allowance.
fn steps_to_force(v: V) -> u64 {
    x0k_plan::eval::set_step_allowance(u64::MAX - 1);
    force(v).expect("an unbudgeted run answers");
    let spent = (u64::MAX - 1) - x0k_plan::eval::step_allowance();
    x0k_plan::eval::set_step_allowance(u64::MAX);
    spent
}

#[test]
fn b6_a_jets_argument_work_is_charged_to_the_step_budget() {
    fn echo(args: &[V]) -> Option<V> {
        args.first().cloned()
    }
    clear_jets();
    // `id x = x`, and a jet that agrees with it.
    let id = law(BigUint::from(1u32), nat_big(str_nat("id")), nat_u(1));
    let jet = register_jet_law(&id, echo).unwrap();
    let argument = || app(count_down(), nat_u(2_000));
    let call = || app(pin(id.clone()), argument());

    let normalizing = steps_to_force(argument());
    set_jet_mode(JetMode::On);
    let charged = steps_to_force(call());
    assert_eq!(jet_fire_count_for(&jet), 1, "the jet fired");
    assert!(charged >= normalizing, "the argument's {normalizing} steps are in the {charged} charged");

    let budget = normalizing / 2;
    assert!(charged - normalizing < budget, "outside the seam the call fits the budget");
    set_run_step_budget(budget);
    for (mode, what) in [(JetMode::On, "jetted"), (JetMode::Off, "jetless")] {
        set_jet_mode(mode);
        match force(call()) {
            Err(EvalError::ResourceLimit { resource: "run step budget", limit }) => {
                assert_eq!(limit, budget, "{what}: the run's own budget refused it")
            }
            other => panic!("{what}: a budget under the argument's cost answered {other:?}"),
        }
    }
    assert_eq!(jet_fire_count_for(&jet), 1, "the budgeted call never fired the jet");
    set_run_step_budget(u64::MAX);
    clear_jets();
}
```

**Clause W4: a client from before the handshake is served as before.** A
version-0 client sends no `hello` and no `limits`, and reads only the
fields the unversioned protocol answered. Driven through compile, start,
every resume, a stored snapshot restored in a fresh server, a refused
request and shutdown, every answer carries exactly the fields that client
read, with the types it read them as, once the additive fields (`spent`,
`remaining`, `failure`) are set aside, and a refusal's `error` reads word
for word as it did. The additive fields are safe to add because no client
in the tree rejects a field it does not know: the rust-host step parser,
`vm_host`'s and the drive launcher's all pick the fields they read
(`the_old_step_parser_reads_a_new_answer` in
`x0k:implementation/servitor/rust-host` runs the parser the live stack's
client carries).

<a name="chunk-old-client-clause"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#old-client-clause`</sub>

```rust {#old-client-clause}
/// An answer as a version-0 client sees it: its field names, with the
/// additive ones set aside.
fn old_fields(answer: &J) -> Vec<String> {
    let mut names: Vec<String> = answer.as_object().unwrap().keys()
        .filter(|name| !matches!(name.as_str(), "spent" | "remaining" | "failure"))
        .cloned().collect();
    names.sort();
    names
}

fn assert_old_boundary(answer: &J) {
    match answer["status"].as_str() {
        Some("pending") => {
            assert_eq!(old_fields(answer), ["arg", "k", "ok", "status", "tag"], "{answer}");
            assert!(answer["tag"].is_u64() && answer["k"].is_u64(), "{answer}");
            load_table(&answer["arg"]).expect("the argument is a value table");
        }
        Some("done") => {
            assert_eq!(old_fields(answer), ["ok", "status", "value"], "{answer}");
            load_table(&answer["value"]).expect("the value is a value table");
        }
        other => panic!("not a boundary: {other:?} in {answer}"),
    }
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn w4_an_old_client_is_served_as_before() {
    let (source, arg, results) = suspension_fixture();
    let store = tempfile::tempdir().unwrap();
    let mut server = SuspensionServer::spawn_keeping(Some(store.path()));
    let compiled = server.call(&json!({
        "op": "compile", "source": source, "module": "Fixture", "entry": "fan_out"
    }));
    // `recipe` too when the source was compiled here rather than pinned, as before.
    let mut fields = old_fields(&compiled);
    fields.retain(|name| name != "recipe");
    assert_eq!(fields, ["ok", "op_tags", "program"], "{compiled}");
    assert!(compiled["op_tags"].is_object(), "{compiled}");

    // The old client sends `budget: null` and no execution.
    let mut answer = server.call(&json!({"op": "start", "budget": null, "arg": arg}));
    assert_old_boundary(&answer);
    let taken = server.call(&json!({"op": "snapshot", "k": answer["k"]}));
    assert_eq!(old_fields(&taken), ["bytes", "ok", "snapshot", "stored"], "{taken}");
    let inline = server.call(&json!({"op": "snapshot", "k": answer["k"], "inline": true}));
    assert_eq!(old_fields(&inline), ["bytes", "ok", "seed", "snapshot", "stored"], "{inline}");
    for result in &results {
        answer = server.call(&json!({"op": "resume", "k": answer["k"], "result": result}));
        assert_old_boundary(&answer);
    }
    assert_eq!(answer["status"], "done");

    let refused = server.answer(&json!({"op": "resume", "k": 999_999, "result": results[0]}));
    assert_eq!(old_fields(&refused), ["error", "ok"], "{refused}");
    assert_eq!(refused["error"], "resume request: unknown continuation handle 999999");
    let unknown = server.answer(&json!({"op": "frob"}));
    assert_eq!(unknown["error"], "unknown op \"frob\"");

    let mut fresh = SuspensionServer::spawn_keeping(Some(store.path()));
    let restored = fresh.call(&json!({"op": "restore", "snapshot": taken["snapshot"]}));
    assert_old_boundary(&restored);
    let bye = fresh.call(&json!({"op": "shutdown"}));
    assert_eq!((old_fields(&bye), &bye["status"]), (vec!["ok".to_string(), "status".to_string()], &json!("bye")));
    assert_eq!(fresh.child.wait().unwrap().code(), Some(0), "shutdown ends the server");
}
```

The K clauses hold the reduction memo of
`x0k:implementation/plan-vm/vm-server`, "Remembering a pure reduction". A
`start` that asks `memo: true` is answered from the memo when the memo
holds the program on the value, and the answer must be the one the run
gives. They drive a second fixture, compiled from source like the first:
`sum_of`, a pure entry that sums a list, and `turn_sum`, which asks its
host about the sum before it answers. Each server here keeps its memo in
a scratch directory, and every other server in this suite runs with its
memo off.

<a name="chunk-memo-fixture"></a><sub>[`tests/fixtures/memo-fixture.gls`](../../crates/x0k-plan/tests/fixtures/memo-fixture.gls) · `#memo-fixture`</sub>

```gallowglass {#memo-fixture file="tests/fixtures/memo-fixture.gls"}
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
}

eff Agent { turn : Nat → Nat }

type Nats =
  | NNil
  | NCons Nat Nats

let total : Nats → Nat
  = fix fn self → fn ns → match ns {
      | NNil → 0
      | NCons n rest → Reaver.BPLAN.add n (self rest)
    }

let sum_of : Nats → {Agent | r} Nat
  = fn ns → pure (total ns)

let turn_sum : Nats → {Agent | r} Nat
  = fn ns → (answer ← turn (total ns) in pure answer)
```

**Clause K1: a remembered start answers and costs what a start does, cold
and warm.** A server with a memo names `reduction_memo` in its hello, and
one without names nothing. A remembered start answers, field for field,
what a plain start of the same program on the same value answers, both
when it runs and stores the entry and when a later request, in the same
server or another, is answered from it. Under an execution and a budget
the two agree on `remaining` as well. The entry records what the start
spent, and a hit is the entry: an entry rewritten whole, with another
value and another cost, is answered with that value at that cost.

**Clause K2: a budget refuses a remembered start as it refuses the run.**
A remembered start under a step or memory budget one short of what its
reduction spends, exactly what it spends, one more, and half of each,
answers what a plain start under the same budget answers, the
`budget_exhausted` failure included, with the memo warm. An exhausted
start remembers nothing.

**Clause K3: only a pure reduction is remembered.** A remembered start
that reaches an effect answers its pending boundary and stores nothing,
and neither does the resume that finishes it, so a second remembered
start reaches the effect again. A remembered start the memo could not
key, one with no `arg` or with a `budget`, or a `memo` that is not a
boolean, is refused as `invalid_input`.

**Clause K4: a corrupt entry is dropped, never served.** An entry with a
flipped bit in its value, a recorded cost changed, or only half its
bytes, is not served: the start runs and answers what it answered first,
and stores the entry again, whole.

<a name="chunk-memo-clauses"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#memo-clauses`</sub>

```rust {#memo-clauses}
fn memo_fixture() -> String {
    fs::read_to_string(manifest_dir().join("tests/fixtures/memo-fixture.gls")).unwrap()
}

/// The list `1, 2, …, n` as a request table.
fn memo_input(n: u64) -> J {
    let list = (1..=n).rev().fold(suspension_data_nat(0), |rest, item| {
        suspension_ctor(1, &[suspension_data_nat(item), rest])
    });
    suspension_table(&list)
}

/// A server with its memo under `memo` (off when `None`), the fixture's
/// `entry` compiled, and that program's identity.
fn memo_server(memo: Option<&std::path::Path>, entry: &str) -> (SuspensionServer, J) {
    let mut server = match memo {
        Some(dir) => SuspensionServer::spawn_remembering(dir),
        None => SuspensionServer::spawn(),
    };
    let compiled = server.call(&json!({"op": "compile", "source": memo_fixture(), "module": "Memo", "entry": entry}));
    (server, compiled["program"].clone())
}

/// The entries a memo directory holds.
fn memo_entries(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map(|listing| listing.map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "memo")).collect())
        .unwrap_or_default();
    entries.sort();
    entries
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn k1_a_remembered_start_answers_and_costs_what_a_start_does_cold_and_warm() {
    use x0k_plan::memo::Entry;
    use x0k_plan::protocol::{check_hello, hello, Expectation, REDUCTION_MEMO};
    let input = memo_input(40);
    let store = tempfile::tempdir().unwrap();
    let (mut plain_server, _) = memo_server(None, "sum_of");
    let plain = plain_server.call(&json!({"op": "start", "arg": input}));
    assert_eq!(plain["value"], json!({"table": [["n", "334"]], "root": 0}), "1 + 2 + … + 40: {plain}");
    let named = |server: &mut SuspensionServer| {
        check_hello(&server.call(&hello()), &Expectation::this_build()).unwrap().can(REDUCTION_MEMO)
    };
    assert!(!named(&mut plain_server), "a server with no memo names none");

    let (mut cold, program) = memo_server(Some(store.path()), "sum_of");
    assert!(named(&mut cold));
    let remembered = json!({"op": "start", "program": program, "arg": input, "memo": true});
    assert_eq!(cold.call(&remembered), plain, "a cold remembered start is a start");
    let entries = memo_entries(store.path());
    assert_eq!(entries.len(), 1, "one pure reduction, one entry");
    assert_eq!(cold.call(&remembered), plain, "warm, in the server that stored it");
    let (mut warm, _) = memo_server(Some(store.path()), "sum_of");
    assert_eq!(warm.call(&remembered), plain, "warm, in another server");

    let limits = json!({"steps": steps_spent(&plain) + 10, "memory": memory_built(&plain) + 10});
    let budgeted = |memo: bool| json!({"op": "start", "arg": input, "execution": "e1", "limits": limits, "memo": memo});
    let expected = plain_server.call(&budgeted(false));
    assert_eq!(expected["remaining"], json!({"steps": 10, "memory": 10}), "{expected}");
    assert_eq!(warm.call(&budgeted(true)), expected, "under an execution and a budget");

    let mut entry = Entry::decode(&fs::read(&entries[0]).unwrap()).unwrap();
    assert_eq!((entry.cost.steps, entry.cost.memory), (steps_spent(&plain), memory_built(&plain)),
        "the entry records what the start spent");
    entry.value = save_seed(&nat_u(999)).unwrap();
    entry.cost.steps += 1;
    fs::write(&entries[0], entry.encode()).unwrap();
    let told = memo_server(Some(store.path()), "sum_of").0.call(&remembered);
    assert_eq!(told["value"], json!({"table": [["n", "3e7"]], "root": 0}), "a hit answers the entry: {told}");
    assert_eq!((steps_spent(&told), memory_built(&told)), (steps_spent(&plain) + 1, memory_built(&plain)),
        "and is charged the entry's cost");
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn k2_a_budget_refuses_a_remembered_start_as_it_refuses_the_run() {
    let input = memo_input(40);
    let store = tempfile::tempdir().unwrap();
    let (mut plain, _) = memo_server(None, "sum_of");
    let free = plain.call(&json!({"op": "start", "arg": input}));
    let (steps, built) = (steps_spent(&free), memory_built(&free));

    let (mut server, _) = memo_server(Some(store.path()), "sum_of");
    let short = server.answer(&json!({"op": "start", "arg": input, "memo": true, "limits": {"steps": steps - 1}}));
    assert_eq!(short["failure"]["kind"], "budget_exhausted", "{short}");
    assert!(memo_entries(store.path()).is_empty(), "an exhausted start is not remembered");
    server.call(&json!({"op": "start", "arg": input, "memo": true}));
    assert_eq!(memo_entries(store.path()).len(), 1);

    for limits in [
        json!({"steps": steps - 1}), json!({"steps": steps}), json!({"steps": steps + 1}),
        json!({"memory": built - 1}), json!({"memory": built}), json!({"memory": built + 1}),
        json!({"steps": steps / 2, "memory": built / 2}),
    ] {
        let request = |memo: bool| json!({"op": "start", "arg": input, "execution": "x", "limits": limits, "memo": memo});
        assert_eq!(server.answer(&request(true)), plain.answer(&request(false)), "under {limits}");
    }
    assert_eq!(memo_entries(store.path()).len(), 1);
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn k3_only_a_pure_reduction_is_remembered() {
    let input = memo_input(40);
    let store = tempfile::tempdir().unwrap();
    let (mut server, _) = memo_server(Some(store.path()), "turn_sum");
    let pending = server.call(&json!({"op": "start", "arg": input, "memo": true}));
    assert_eq!(pending["status"], "pending", "{pending}");
    assert!(memo_entries(store.path()).is_empty(), "a start that reached an effect is not remembered");
    let done = server.call(&json!({"op": "resume", "k": pending["k"], "result": suspension_table(&suspension_data_nat(5))}));
    assert_eq!(done["status"], "done", "{done}");
    assert!(memo_entries(store.path()).is_empty(), "nor is the resume that finished it");
    let again = server.call(&json!({"op": "start", "arg": input, "memo": true}));
    assert_eq!(suspension_boundary(&again), suspension_boundary(&pending), "a second start reaches the effect again");

    for refused in [
        json!({"op": "start", "memo": true}),
        json!({"op": "start", "arg": input, "budget": 3, "memo": true}),
        json!({"op": "start", "arg": input, "memo": 1}),
    ] {
        let answer = server.answer(&refused);
        assert_eq!(answer["failure"]["kind"], "invalid_input", "{refused} -> {answer}");
    }
    assert!(memo_entries(store.path()).is_empty());
}

#[test]
#[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: runs vm_server as a process")]
fn k4_a_corrupt_entry_is_dropped_never_served() {
    let input = memo_input(40);
    let store = tempfile::tempdir().unwrap();
    let remembered = json!({"op": "start", "arg": input, "memo": true});
    let first = memo_server(Some(store.path()), "sum_of").0.call(&remembered);
    let entry = memo_entries(store.path()).pop().expect("remembered");
    let whole = fs::read(&entry).unwrap();
    let mut flipped = whole.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let mut recosted = whole.clone();
    let at = recosted.windows(8).position(|window| window == b"\"steps\":").unwrap() + 8;
    recosted[at] = if recosted[at] == b'1' { b'2' } else { b'1' };
    for (how, bytes) in [
        ("a flipped bit in the value", flipped),
        ("a recorded cost changed", recosted),
        ("a torn write", whole[..whole.len() / 2].to_vec()),
    ] {
        fs::write(&entry, &bytes).unwrap();
        let answer = memo_server(Some(store.path()), "sum_of").0.call(&remembered);
        assert_eq!(answer, first, "{how}: answered by the run");
        assert_eq!(fs::read(&entry).unwrap(), whole, "{how}: dropped, and stored again whole");
    }
}
```

## Identity under update

> **Adjudication D-022: ruled, accepted by the operator on 2026-09-26.**
> Today's engine satisfies these clauses, and their vectors pass on it.
> They gate the in-place-update unit (intent `adc356f3`): an engine that
> updates reduced nodes in place must pass the same vectors unchanged.

The substrate decision has the evaluator update reduced nodes in place, as
`SPEC.txt`'s `o#x` describes (`gallowglass-substrate`, "The evaluator
executes compiled laws and updates in place"). It leaves one question open,
and this section settles it: what an update may do to a value whose identity
has already been taken, or will be taken later.

The question is sharp because sharing crosses every boundary at which
identity is taken. Carry one value through the section:

    T = (<{1 "i" 1}> 4)             -- a redex: the identity law applied to 4
    V = (7 (<0> (0 (9 T))) T)       -- T referenced twice

Forcing the inner redex runs `S0(0 i) = Ei; <i>`. `(9 T)` is already in weak
head normal form, so the pin wraps it as it stands, and the pin's interior
now holds the same node `T` that `V`'s last argument holds. Now force `T`
through that outside reference. An engine that implements `o#x` literally
overwrites the node with `4`, inside the pin as well. The pin's meaning has
not changed, but its seed bytes have, and with them the id memoized on the
pin node, every seed that contains the pin, and every host cache keyed on
those bytes.

Sharing crosses a boundary by three routes, and each has a vector below:

- `S0` wraps a weak-head value whose sub-terms are referenced elsewhere
  (`i01`).
- A value is hashed, and then a sharing path forces one of its sub-terms.
  The journal's data codec forces at every node, so writing a journal entry
  is such a path (`i02`).
- A host keeps an evaluated seed across dispatches (`cell-dispatch`'s load
  cache), and every call to a law shares that law body's quoted constants
  (`i03`).

Five readers take identity from a value: the seed interner (by `Rc`
identity and structure), the pin-id memo on `Val::Pin`, the data codec
whose bytes the journal hashes, `val_eq`, and the jet seam, which keys on
pin ids.

### What the references do

The references disagree, which is the kind of case the substrate decision
reserves for adjudication in the artifact. `SPEC.txt` defines no hash; its
prose promises only "content addressing". Its `S0` makes a pin at weak head
normal form, and so do upstream's `spec/Plan.hs` (`P !Val`), marduk
(`core.py`: "Pin items reduce to WHNF, not full normal form") and reaver's
constructor (`op 0 [N 0, !n] = mkPin n`). From there they part:

- **reaver** is the only reference that computes a content hash. `mkPin`
  hashes `canonize` of the value lazily. Printing it forces every Haskell
  thunk, and reaver has no representation for a redex other than a thunk,
  so its hash is taken over the **normal form**. Pin equality is hash
  equality, and a pin whose contents diverge has no hash.
- **planvm-amd64** normalizes a pin's contents when it makes the pin
  (`MkPin: FORCE`) and copies the result into a frozen heap. Its own manual
  calls this the old behaviour: "In the new PLAN standard, pins are *not*
  guaranteed to be normalized." Its hash field is zero.
- **marduk** updates cells in place and hashes nothing. Its updates are
  visible through a pin's contents.
- **gallowglass**, whose `pin.py` defines the PinId this chapter reproduces,
  hashes the seed serialization of the structure as it is given, with no
  evaluation (`07-seed-format.md` §10). Its own prose contradicts itself:
  `04-plan-encoding.md` says a pin's content "is always in normal form",
  while `SPEC.md` says it is reduced to WHNF.

The ledger row D-022 carries the file-and-line citations.

### The ruling

**Clause U1: two codecs, two identities.** The data codec takes identity
over the **reduced** form. `dump_data` forces at every node, so its bytes,
which are the journal's preimage, are those of the normal form, and nothing
an update does can change them. The seed codec takes identity over the
**constructed** form: the graph as its constructors built it, redexes
included. This covers seed bytes, the pin id, the pin-id memo, and every
host cache keyed on seed bytes. `<(9 T)>` and `<(9 4)>` are different pins
with different ids, and the data codec writes the same bytes for `(9 T)` and
`(9 4)`.

**Clause U2: no update reaches an identity reader.** Reduction may update a
node in place, but never the fields an identity reader reads. For every
value, the seed bytes, pin id, `val_eq` verdict and data-codec bytes are the
same whether a shared redex inside it is forced before the value is hashed,
after it, or between two hashes, and by whatever route. A pin's memoized id
therefore cannot go stale. Pin contents are neither normalized nor frozen
when the pin is made. Normalizing would contradict `S0(0 i) = Ei; <i>`, and
it would turn `v44_pin_literal_interior_not_forced`'s value into an error.
(`v27_pin_interior` showed this first; since D-034 its pin, whose interior
is itself a redex, does not decode at all, clause S7.)

**Clause U3: update state ends with its segment.** A segment is the
evaluation between two journaled boundaries. Some nodes are shared beyond
one segment: anything reachable from a load-cached seed, a loaded pin, a
law body a host keeps, or any other value a host hands to more than one
segment. Such a node carries no reduction state from one segment into the
next, so each segment that opens from the same capture performs the same
reductions. Within a segment, a redex is reduced once for all of its
references.

Constructed form, rather than reaver's normal form, for four reasons. It is
**total**: every value has a seed and an id, including a pin around a term
that diverges or errs (`v44`), which a normal-form hash cannot name. The
seed codec **transports programs and suspensions**, and those are redexes by
construction (the compile bundle of clause S5, a durable suspension's
continuation), so their normal form is their output rather than themselves.
It is **what the id already is**: `pin.py` hashes the structure as given,
and every PinId on the network is such a hash. And a hash of the normal
form costs a full normalization, where a hash of the constructed form costs
a walk. What this gives up is agreement with reaver on pins that hold
redexes. Reaver equates `<(9 T)>` with `<(9 4)>`; this artifact does not.
For a value already in normal form the two agree, because its constructed
form is its normal form.

The **engine obligations** follow, and the in-place unit inherits them:

1. **Write-once constructor fields.** `o#x` records a node's result beside
   its constructor fields, as an indirection or result slot, and never
   rewrites the fields themselves. An engine may overwrite destructively
   only where it can show that no identity reader can reach the node
   afterwards. U2's vectors test the observable half of this.
2. **Identity readers read constructor form.** `intern`/`save_seed`,
   `compute_pin_id`, the `pin_id` memo, `val_eq` and the jet seam's key
   ignore result slots. `dump_data` may follow them, because its answer is
   the normal form either way.
3. **No normalizing or freezing at pin time.** `S0` stays at weak head
   normal form, and nothing extra happens at hash time.
4. **A segment boundary the engine can see.** The engine exposes a boundary
   that hosts mark at every journaled edge. The contract's `segment` bracket
   below is where it binds. At the boundary, update state on nodes shared
   beyond the segment becomes invisible, whether by an epoch stamp checked
   on read, an undo log, or a segment-local overlay for captured nodes. The
   choice of mechanism is the engine's, and U3's counters are the test.
5. **Retire the thread-local sharing cache.** It does not meet U3 as it
   stands: the memo in `eval.rs` outlives every call, so an entry keyed on a
   node that a host keeps alive (a load-cached seed's law body) answers the
   next segment's reduction. D-022 records the measurement. The ADR already
   has in-place update replace this cache, and in doing so the replacement
   must not inherit the cross-segment reach.

The three vectors live beside the corpus in `vectors/identity/`, where the
assembler's round-trip test and the corpus snapshot do not sweep them. Each
is a `"kind": "value"` file, so the differential harness can still be
pointed at the directory with `--vectors`. That run cross-checks each
vector's seed bytes against the reference `save_seed`. Each vector carries
its goldens under `"identity"`.

<a name="chunk-identity-vector-i01"></a><sub>[`vectors/identity/i01_pin_interior_forced_elsewhere.json`](../../crates/x0k-plan/vectors/identity/i01_pin_interior_forced_elsewhere.json) · `#identity-vector-i01`</sub>

```json {#identity-vector-i01 file="vectors/identity/i01_pin_interior_forced_elsewhere.json"}
{
  "kind": "value",
  "comment": "D-022 (ruled, operator, 2026-09-26). V = (7 (<0> (0 (9 T))) T), T = (<{1 i 1}> 4) shared. S0 wraps (9 T) at WHNF, so the pin's interior holds the node V's last argument holds. Forcing T through that outside reference must change neither the pin's id nor any seed bytes; the reduced twin <(9 4)> is a different pin.",
  "value": ["a",
    ["a", ["n", "7"],
      ["a", ["p", ["n", "0"]],
        ["a", ["n", "0"],
          ["a", ["n", "9"],
            ["a!", 1, ["p", ["l", "1", ["n", "69"], ["n", "1"]]], ["n", "4"]]]]]],
    ["r", 1]],
  "identity": {
    "reduced_twin": ["p", ["a", ["n", "9"], ["n", "4"]]],
    "pin_id": "0fcf52d94657f0587a33387e94f8a855df39776d8bd9c06b1b2e08065e9bf4e0",
    "pin_seed_hex": "0100000000000000000000000000000000000000000000000400000000000000080000000000000009016904a2ece9f22544331955b80000",
    "value_seed_hex": "01000000000000000000000000000000000000000000000006000000000000000c00000000000000070009016904a2448acb4c6a12aedc9cad74ef1b42e30600",
    "reduced_twin_pin_id": "1292e9c0d75da2c2a210622640497fbacf16e1c1108eaeb662af44c6c9d78fdf",
    "interior_data": "[\"a\",[\"n\",\"9\"],[\"n\",\"4\"]]"
  }
}
```

<a name="chunk-identity-vector-i02"></a><sub>[`vectors/identity/i02_hash_across_sharing_path.json`](../../crates/x0k-plan/vectors/identity/i02_hash_across_sharing_path.json) · `#identity-vector-i02`</sub>

```json {#identity-vector-i02 file="vectors/identity/i02_hash_across_sharing_path.json"}
{
  "kind": "value",
  "comment": "D-022 (ruled, operator, 2026-09-26). W = (5 T (<0> (0 (3 T)))), T = (<{1 i 1}> 4) shared by the data head (5 T) and the pin interior. Journaling the head forces T: seed bytes and pin id taken before it, after it, or only after it must agree; the journal bytes are the normal form's.",
  "value": ["a",
    ["a", ["n", "5"],
      ["a!", 1, ["p", ["l", "1", ["n", "69"], ["n", "1"]]], ["n", "4"]]],
    ["a", ["p", ["n", "0"]],
      ["a", ["n", "0"],
        ["a", ["n", "3"], ["r", 1]]]]],
  "identity": {
    "value_seed_hex": "01000000000000000000000000000000000000000000000006000000000000000c00000000000000050169040003a2fc89c52c4275939185a565ebeb42db0800",
    "pin_id": "ac54294a471fe2a5097240a4193e20940a3e14a572a7e02b5b8fac66374ad1a2",
    "journal_bytes": "[\"a\",[\"n\",\"5\"],[\"n\",\"4\"]]",
    "journal_blake3": "7fa9cfbd954221650b2724288e768361f2778e7e3b47f3ff2e0175bb2b9e5e68"
  }
}
```

<a name="chunk-identity-vector-i03"></a><sub>[`vectors/identity/i03_load_cached_seed_applied_twice.json`](../../crates/x0k-plan/vectors/identity/i03_load_cached_seed_applied_twice.json) · `#identity-vector-i03`</sub>

```json {#identity-vector-i03 file="vectors/identity/i03_load_cached_seed_applied_twice.json"}
{
  "kind": "value",
  "comment": "D-022 (ruled, operator, 2026-09-26). F = <{1 f (0 (0 7 (0 C)) 1)}>, C = (<{1 i 1}> 4): a law whose body quotes a redex, so every call returns (7 C x) with the SAME C node. A host keeps force(load_seed(bytes)) and applies it in two segments, journaling each result (which forces C). Results, journal hashes, the cached value's seed and id, and the count of C's reductions per segment must be identical.",
  "value": ["p", ["l", "1", ["n", "66"],
    ["a",
      ["a", ["n", "0"],
        ["a",
          ["a", ["n", "0"], ["n", "7"]],
          ["a", ["n", "0"],
            ["a", ["p", ["l", "1", ["n", "69"], ["n", "1"]]], ["n", "4"]]]]],
      ["n", "1"]]]],
  "identity": {
    "argument": ["n", "a"],
    "counted_law": ["l", "1", ["n", "69"], ["n", "1"]],
    "seed_hex": "01000000000000000000000000000000000000000000000006000000000000001000000000000000016600076904625c0ac35cea708790ede674f13b42e3e0299c83b414ac000000",
    "pin_id": "9704b6b8da1d057626ce860a74c132807909b86590595f81c7075080a8d93b5f",
    "journal_bytes": "[\"a\",[\"a\",[\"n\",\"7\"],[\"n\",\"4\"]],[\"n\",\"a\"]]",
    "journal_blake3": "d20ee315a528d8c5cc50649de6150677280c3fe3ddc6ef2cfaa025cb1732b2d3"
  }
}
```

The tests share a loader, two small destructurers, and the segment bracket.
Today the bracket is empty, because today's engine writes no update state
into nodes. Obligation 4 is the in-place unit's to bind here, and only the
bracket's body changes when it does:

<a name="chunk-identity-kit"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#identity-kit`</sub>

```rust {#identity-kit}
fn identity_vector(text: &str) -> (J, V) {
    let fixture: J = serde_json::from_str(text).unwrap();
    let value = load_full(&fixture["value"]).unwrap();
    (fixture, value)
}

fn golden<'a>(fixture: &'a J, key: &str) -> &'a str {
    fixture["identity"][key]
        .as_str()
        .unwrap_or_else(|| panic!("identity golden {key} missing"))
}

/// `(f x)` as its two halves.
fn app_parts(v: &V) -> (V, V) {
    match &**v {
        Val::App(f, x) => (f.clone(), x.clone()),
        other => panic!("expected an application, got {other:?}"),
    }
}

fn pin_interior(v: &V) -> V {
    match &**v {
        Val::Pin { inner, .. } => inner.clone(),
        other => panic!("expected a pin, got {other:?}"),
    }
}

/// One reduction segment: the evaluation between two journaled
/// boundaries. The engine's segment boundary binds here (D-022,
/// obligation 4); U3 holds whatever binds it to the same counts.
fn segment<R>(body: impl FnOnce() -> R) -> R {
    body()
}
```

U1 and U2 on `i01`. The first test makes the premise observable, because a
probe that cannot show sharing crossing the pin proves nothing about what
an update does there. It then forces `T` by two outside routes: directly,
and as the argument of a law that returns it. After that it asks every
seed-side reader again. The memo and a fresh derivation have to agree,
which is the check a stale memo fails:

<a name="chunk-identity-u2-pin"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#identity-u2-pin`</sub>

```rust {#identity-u2-pin}
#[test]
fn u2_pin_survives_forcing_through_another_reference() {
    let (fixture, v) = identity_vector(include_str!(
        "../vectors/identity/i01_pin_interior_forced_elsewhere.json"
    ));
    let (head, t) = app_parts(&v);
    let (_, pin_redex) = app_parts(&head);
    let p = force(pin_redex).unwrap();
    let (_, t_inside) = app_parts(&pin_interior(&p));
    assert!(Rc::ptr_eq(&t_inside, &t), "sharing did not cross the pin");

    let id_before = pin_id(&p).unwrap().to_string(); // fills the memo
    let pin_seed_before = seed_hex(&save_seed(&p).unwrap());
    let value_seed_before = seed_hex(&save_seed(&v).unwrap());

    let (ident, _) = app_parts(&t);
    assert!(val_eq(&force(t.clone()).unwrap(), &nat_u(4)));
    let routed = apply(ident, t.clone()).unwrap();
    assert!(val_eq(&force(routed).unwrap(), &nat_u(4)));

    assert_eq!(pin_id(&p).unwrap(), id_before, "the memoized id moved");
    assert_eq!(compute_pin_id(&p).unwrap(), id_before, "the memo went stale");
    assert_eq!(seed_hex(&save_seed(&p).unwrap()), pin_seed_before);
    assert_eq!(seed_hex(&save_seed(&v).unwrap()), value_seed_before);
    assert_eq!(id_before, golden(&fixture, "pin_id"));
    assert_eq!(pin_seed_before, golden(&fixture, "pin_seed_hex"));
    assert_eq!(value_seed_before, golden(&fixture, "value_seed_hex"));
}

#[test]
fn u1_seed_identity_is_the_constructed_form() {
    let (fixture, v) = identity_vector(include_str!(
        "../vectors/identity/i01_pin_interior_forced_elsewhere.json"
    ));
    let (head, t) = app_parts(&v);
    let (_, pin_redex) = app_parts(&head);
    let p = force(pin_redex).unwrap();
    let twin = load_full(&fixture["identity"]["reduced_twin"]).unwrap();
    let twin_id = compute_pin_id(&twin).unwrap();
    assert_eq!(twin_id, golden(&fixture, "reduced_twin_pin_id"));
    assert_ne!(compute_pin_id(&p).unwrap(), twin_id);
    force(t).unwrap();
    assert_ne!(compute_pin_id(&p).unwrap(), twin_id, "reduction renamed the pin");
    assert!(!val_eq(&p, &twin));

    // The data codec reads the reduced form, so the two interiors agree.
    let data = |v: &V| String::from_utf8(canonical_data_bytes(v).unwrap()).unwrap();
    assert_eq!(data(&pin_interior(&p)), golden(&fixture, "interior_data"));
    assert_eq!(data(&pin_interior(&twin)), golden(&fixture, "interior_data"));
}
```

U2 on `i02`, in both orders. Hashing, then journaling, then hashing again
catches an update that rewrites a hashed value. Journaling first on a fresh
load, before the pin even exists, catches the subtler engine. That engine
never touches a hashed value, but it lets `S0` wrap a node that has already
been overwritten, so the pin is born with the reduced form's bytes:

<a name="chunk-identity-u2-sharing-path"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#identity-u2-sharing-path`</sub>

```rust {#identity-u2-sharing-path}
/// Seed bytes of the whole value, and the id of the pin its `S0` redex makes.
fn i02_names(w: &V, pin_redex: &V) -> (String, String) {
    let p = force(pin_redex.clone()).unwrap();
    let id = pin_id(&p).unwrap().to_string();
    (seed_hex(&save_seed(w).unwrap()), id)
}

/// The journal path: the data head's canonical bytes and their hash.
fn i02_journal(data_head: &V) -> (String, String) {
    let bytes = canonical_data_bytes(data_head).unwrap();
    let hash = journal_hash_bytes(&bytes, "blake3").unwrap();
    (String::from_utf8(bytes).unwrap(), hash)
}

#[test]
fn u2_hash_before_and_after_a_sharing_path() {
    let text = include_str!("../vectors/identity/i02_hash_across_sharing_path.json");
    let (fixture, w) = identity_vector(text);
    let expect_names = (
        golden(&fixture, "value_seed_hex").to_string(),
        golden(&fixture, "pin_id").to_string(),
    );
    let expect_journal = (
        golden(&fixture, "journal_bytes").to_string(),
        golden(&fixture, "journal_blake3").to_string(),
    );

    let (data_head, pin_redex) = app_parts(&w);
    assert_eq!(i02_names(&w, &pin_redex), expect_names, "hashed first");
    assert_eq!(i02_journal(&data_head), expect_journal);
    assert_eq!(i02_names(&w, &pin_redex), expect_names, "hashed again");
    assert_eq!(i02_journal(&data_head), expect_journal);

    let (_, fresh) = identity_vector(text);
    let (data_head, pin_redex) = app_parts(&fresh);
    assert_eq!(i02_journal(&data_head), expect_journal);
    assert_eq!(i02_names(&fresh, &pin_redex), expect_names, "journaled first");
}
```

U3 on `i03`. The host path is `cell-dispatch`'s: decode the bytes and force
the root once, keep the value, and hand it to every later dispatch with the
same bytes. Each dispatch applies the program and journals the result, and
journaling forces the quoted constant, the node that the kept law body and
both results share. A jet on the constant's head counts that constant's
reductions, which is how D-019 counted them. The same count in both
segments shows that the second segment did its own reduction rather than
inheriting the first's.

Today's engine passes this because of the constant's size, not by design.
The constant costs fewer steps than the sharing cache's admission threshold,
so the cache never remembers it. A constant nested ten deep is remembered,
and its later segments count `0`. D-022 records that measurement as the
reason for obligation 5:

<a name="chunk-identity-u3-load-cache"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#identity-u3-load-cache`</sub>

```rust {#identity-u3-load-cache}
fn identity_jet(args: &[V]) -> Option<V> {
    args.first().cloned()
}

/// The quoted constant inside a result `(7 C x)`.
fn quoted_constant(result: &V) -> V {
    let (head, _) = app_parts(result);
    app_parts(&head).1
}

#[test]
fn u3_load_cached_seed_applied_twice() {
    let (fixture, program) = identity_vector(include_str!(
        "../vectors/identity/i03_load_cached_seed_applied_twice.json"
    ));
    let bytes = save_seed(&program).unwrap();
    assert_eq!(seed_hex(&bytes), golden(&fixture, "seed_hex"));
    let cached = force(load_seed(&bytes).unwrap()).unwrap();
    let cached_id = pin_id(&cached).unwrap().to_string();
    let cached_seed = seed_hex(&save_seed(&cached).unwrap());
    assert_eq!(cached_id, golden(&fixture, "pin_id"));

    clear_jets();
    let counted_law = load_full(&fixture["identity"]["counted_law"]).unwrap();
    let counted = register_jet_law(&counted_law, identity_jet).unwrap();
    set_jet_mode(JetMode::On);
    let arg = load_full(&fixture["identity"]["argument"]).unwrap();
    let dispatch = || {
        segment(|| {
            let fired = jet_fire_count_for(&counted);
            let result = apply(cached.clone(), arg.clone()).unwrap();
            let (journal, hash) = i02_journal(&result);
            let reductions = jet_fire_count_for(&counted) - fired;
            (result, journal, hash, reductions)
        })
    };
    let (r1, journal1, hash1, reductions1) = dispatch();
    let (r2, journal2, hash2, reductions2) = dispatch();
    clear_jets();

    assert!(Rc::ptr_eq(&quoted_constant(&r1), &quoted_constant(&r2)));
    assert_eq!((reductions1, reductions2), (1, 1), "a segment inherited a reduction");
    assert_eq!((&journal1, &hash1), (&journal2, &hash2));
    assert_eq!(journal1, golden(&fixture, "journal_bytes"));
    assert_eq!(hash1, golden(&fixture, "journal_blake3"));
    assert!(val_eq(&r1, &r2));
    assert_eq!(save_seed(&r1).unwrap(), save_seed(&r2).unwrap());

    assert_eq!(pin_id(&cached).unwrap(), cached_id);
    assert_eq!(compute_pin_id(&cached).unwrap(), cached_id);
    assert_eq!(seed_hex(&save_seed(&cached).unwrap()), cached_seed);
    let reloaded = force(load_seed(&bytes).unwrap()).unwrap();
    assert_eq!(seed_hex(&save_seed(&reloaded).unwrap()), cached_seed);
}
```

## The frozen corpus

The clauses above are stated from first principles. The corpus in
`vectors/*.json` came from the other direction: its 37 value vectors and 9
effectful cog programs were written to catch this engine disagreeing with
gallowglass's Python `bevaluate`, and for two months the differential harness
held each one to that reference. For a value vector it compared the normal
form, the canonical bytes of a data normal form, the seed bytes and pin id of
the vector as written, and the bytes of saving what loading that seed gives
back. For a cog it compared the full event stream through the effect protocol,
and the canonical bytes at every boundary, which are the exact preimage a
servitor journal hashes.

A value vector's record also holds its structural-canonical seed
(`canonical_seed`), and its `pin_id` is taken over those bytes (clause S3),
while `seed` and `resave` are the Preserving writer's.

The operator retired the Python lane on 2026-09-26. Its checks stay, frozen as
data rather than carried by an oracle. Every vector has a record at
`vectors/frozen/<name>.json` holding what this engine observes on it. A cog's
record also holds its compiled bundle. The bundle is the vector's input: the
nine frozen on 2026-09-26 came from the Python bootstrap compiler, a new one
comes from the self-hosted compiler (`differ --freeze-bundles`), and neither
compiler runs in this suite. Eight of those nine still hold. The ninth,
`c09_strategies_converge`, was a snapshot of Servitor's `strategies.gls`; on
2026-10-04 it was replaced by the `converge` entry of this chapter's own
fixture (§ "Durable host suspensions"), its source copied into the vector and
its bundle frozen by the self-hosted compiler, so the corpus ships nothing
compiled from another program's source. It drives the same shape: an effect
answered with a two-step list, a recursive law that performs one effect for
the first step and stops at the second, and `0`. Servitor's snapshot is still
measured, as the internal benchmark case `c09-strategies-cog` (§ "What a
benchmark is"). The records were captured
from this engine the day the lane retired. A final run of the harness against
the Python reference agreed on all 9 cogs: event streams, canonical bytes and
journal hashes. It agreed on the seed bytes of all 37 value vectors, and on the
normal form and canonical bytes of 16 of them. Each of the other 21 stops at a
disagreement that traces to a ruled adjudication, and the adjudication record
(`adjudications.md`) sorts them by vector. Where the records and the reference
differ, the records hold what this engine does, because the rulings say this
engine is right.

**Clause Z1 — the frozen corpus holds.** For every vector, what this engine
observes equals the vector's frozen record, field for field. An error is
recorded by its **kind**: the variant and its static context, never the
formatted message. Which refusal a vector hits is part of the contract, but
the wording of the refusal is not.

**Clause Z2 — the corpus and its records match one to one.** Every vector
has a record and every record has a vector, so a vector added without a
record, or a record left behind by a deleted vector, is red.

A changed observation is a semantic change. It is re-frozen deliberately:

    X0K_PLAN_VM_REBASELINE=1 cargo test -p x0k-plan --test contract z1_

The rebaseline rewrites every record's observations and keeps its bundle. Read
the diff, and run the independent oracle first (next section). A new cog
vector needs its bundle compiled once, with `differ --freeze-bundles`, before
the rebaseline can observe it.

The observations are the ones the harness made, now taken from this engine
alone. The seed fields come from a fresh load of the vector as written, so
its sharing is exactly the file's and never an artifact of evaluation. A
vector whose value does not decode is recorded as `{"load": {"error":
kind}}` and nothing else. Two do not, `v27` and `v45`, each a pin whose
interior is a redex (clause S7, D-034). A vector that decodes but has no
seed records the save refusal in its `seed`, `pin_id` and `resave` fields.
One does, `v33` (S6's exception, D-035):

<a name="chunk-frozen-corpus-observe"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#frozen-corpus-observe`</sub>

```rust {#frozen-corpus-observe}
/// The crate directory cargo runs this test from.
fn manifest_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
}

/// The corpus directory and its frozen records.
fn vectors_dir() -> PathBuf {
    manifest_dir().join("vectors")
}

/// Read JSON with serde's 128-level recursion limit off. A compiled bundle
/// nests deeper than that, and depth is a property of the program, not a
/// sign of a malformed file.
fn read_deep_json(path: &std::path::Path) -> J {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// An error's kind: its variant and static context. The formatted detail is
/// deliberately left out, because messages are free to improve.
fn error_kind(e: &EvalError) -> String {
    match e {
        EvalError::InvalidInput { context, .. } => format!("InvalidInput: {context}"),
        EvalError::ResourceLimit { resource, .. } => format!("ResourceLimit: {resource}"),
        EvalError::MissingValue { context, .. } => format!("MissingValue: {context}"),
        EvalError::IntegerOutOfRange { context, .. } => format!("IntegerOutOfRange: {context}"),
        EvalError::UnknownOuterOpcode(op) => format!("UnknownOuterOpcode: {op}"),
        EvalError::UnknownInnerOpcode(op) => format!("UnknownInnerOpcode: {op}"),
        EvalError::HoleEncountered(context) => format!("HoleEncountered: {context}"),
        EvalError::UnimplementedOpcode(op) => format!("UnimplementedOpcode: {op}"),
        EvalError::InternalInvariant(context) => format!("InternalInvariant: {context}"),
        EvalError::RedexPin { head, .. } => format!("RedexPin: {head}"),
        EvalError::PinOneSpine => "PinOneSpine".to_string(),
        EvalError::Thrown { .. } => "Thrown".to_string(),
    }
}

/// A fallible observation as JSON: the value, or `{"error": kind}`.
fn observed<T: Into<J>>(result: Result<T, EvalError>) -> J {
    match result {
        Ok(value) => value.into(),
        Err(e) => json!({ "error": error_kind(&e) }),
    }
}

/// Canonical bytes as the journal would take them. They are ASCII by
/// construction; a non-data value is refused, and the refusal is recorded.
fn canonical_text(value: &V) -> J {
    observed(canonical_data_bytes(value).map(|bytes| {
        String::from_utf8(bytes).expect("canonical bytes are ASCII")
    }))
}

/// The most steps one reduction of a value vector may take. A vector's
/// value is small; one that diverges — `v25`'s argument is `omega`, a tail
/// loop that runs in constant space — is recorded as the refusal.
const VECTOR_STEP_BUDGET: u64 = 100_000_000;

/// Everything the harness checked on a value vector.
fn observe_value_vector(node: &J) -> J {
    set_run_step_budget(VECTOR_STEP_BUDGET);
    let observation = observe_value_vector_bounded(node);
    set_run_step_budget(u64::MAX);
    observation
}

fn observe_value_vector_bounded(node: &J) -> J {
    let mut out = serde_json::Map::new();
    // A vector whose bytes do not decode is recorded as that refusal and
    // nothing else: there is no value to force, save or hash (D-034).
    if let Err(e) = load_full(node) {
        out.insert("load".into(), json!({ "error": error_kind(&e) }));
        return J::Object(out);
    }
    let fresh = || load_full(node).expect("a value vector must load");
    match force(fresh()) {
        Ok(normal_form) => {
            out.insert("nf".into(), observed(dump_full(&normal_form)));
            out.insert("canonical".into(), canonical_text(&normal_form));
        }
        Err(e) => {
            out.insert("error".into(), json!(error_kind(&e)));
        }
    }
    out.insert("seed".into(), observed(save_seed(&fresh()).map(|b| seed_hex(&b))));
    out.insert("canonical_seed".into(), observed(save_canonical_seed(&fresh()).map(|b| seed_hex(&b))));
    out.insert("pin_id".into(), observed(compute_pin_id(&fresh())));
    let resave = save_seed(&fresh())
        .and_then(|bytes| load_seed(&bytes))
        .and_then(|loaded| save_seed(&loaded));
    out.insert("resave".into(), observed(resave.map(|b| seed_hex(&b))));
    J::Object(out)
}
```

A cog is driven exactly as a host drives it. The entry is applied to its
budget and argument, then to the dispatcher and the root continuation. Each
`Pending` is answered with the vector's next scripted result, resuming the
continuation open-style, until `Done`. The observation is the event stream
and the canonical bytes at every boundary:

<a name="chunk-frozen-corpus-drive"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#frozen-corpus-drive`</sub>

```rust {#frozen-corpus-drive}
/// A scripted effect result: a bare number is a nat, anything else is
/// already in the data codec.
fn scripted(result: &J) -> Result<V, EvalError> {
    match result.as_u64() {
        Some(n) => Ok(nat_u(n)),
        None => load_data(result),
    }
}

/// Drive a compiled cog through the effect protocol over its script.
fn observe_cog_vector(vector: &J, bundle: &J) -> J {
    let failed = |stage: &str, e: EvalError| json!({ "error": format!("{stage}: {}", error_kind(&e)) });
    let (entry, reify, kroot) = match load_full(bundle).and_then(|b| split_bundle(&b)) {
        Ok(parts) => parts,
        Err(e) => return failed("bundle", e),
    };
    let mut computation = entry;
    if let Some(budget) = vector["budget"].as_u64() {
        computation = app(computation, nat_u(budget));
    }
    if let Some(arg) = vector.get("arg").filter(|a| !a.is_null()) {
        match load_data(arg) {
            Ok(arg) => computation = app(computation, arg),
            Err(e) => return failed("arg", e),
        }
    }
    let script = vector["results"].as_array().cloned().unwrap_or_default();
    let (mut events, mut canonical) = (Vec::new(), Vec::new());
    let mut current = match force(app(app(computation, reify.clone()), kroot)) {
        Ok(v) => v,
        Err(e) => return failed("start", e),
    };
    loop {
        let (tag, args) = match decode_ctor(&current) {
            Ok(split) => split,
            Err(e) => return failed("decode", e),
        };
        let boundary = match args.as_slice() {
            [_, arg, _] if tag == BigUint::ZERO => arg.clone(),
            [value] if tag == BigUint::from(1u32) => value.clone(),
            _ => return json!({ "error": format!("step: tag {tag} with {} fields", args.len()) }),
        };
        let bytes = canonical_text(&boundary);
        let Some(text) = bytes.as_str() else {
            return json!({ "error": format!("boundary {}: {bytes}", events.len()) });
        };
        let dump: J = serde_json::from_str(text).expect("canonical bytes parse");
        canonical.push(bytes.clone());
        if tag == BigUint::from(1u32) {
            events.push(json!({ "done": dump }));
            return json!({ "events": events, "canonical": canonical });
        }
        let effect = match force(args[0].clone()) {
            Ok(v) => get_nat(&v),
            Err(e) => return failed("effect tag", e),
        };
        events.push(json!({ "pending": { "tag": nat_to_json(&effect), "arg": dump } }));
        let Some(result) = script.get(events.len() - 1) else {
            return json!({ "error": "script: out of scripted results" });
        };
        let resumed = scripted(result).and_then(|r| force(app(app(args[2].clone(), reify.clone()), r)));
        current = match resumed {
            Ok(v) => v,
            Err(e) => return failed("resume", e),
        };
    }
}

/// An effect tag as the protocol prints it: a JSON number.
fn nat_to_json(n: &BigUint) -> J {
    match u64::try_from(n) {
        Ok(small) => json!(small),
        Err(_) => json!(n.to_string()),
    }
}
```

The two clauses are one test, because both walk the same directory. It
collects every failure before it reports, so one run shows all the drift at
once. The rebaseline path writes each record in a fixed layout, one field per
line, so a changed observation shows in review as a changed line:

<a name="chunk-frozen-corpus-clauses"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#frozen-corpus-clauses`</sub>

```rust {#frozen-corpus-clauses}
/// Render a frozen record: top-level fields and observation fields one per
/// line, each value compact, in a fixed order.
fn render_frozen(name: &str, kind: &str, bundle: Option<&J>, expect: &J) -> String {
    let mut out = format!("{{\n \"vector\": {},\n \"kind\": {}", json!(name), json!(kind));
    if let Some(bundle) = bundle {
        out.push_str(&format!(",\n \"bundle\": {bundle}"));
    }
    out.push_str(",\n \"expect\": {");
    let fields = expect.as_object().expect("an observation is an object");
    for (i, (key, value)) in fields.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        out.push_str(&format!("{sep}\n  {}: {value}", json!(key)));
    }
    out.push_str("\n }\n}\n");
    out
}

/// Long JSON clipped for a failure message.
fn clip(value: &J) -> String {
    let text = value.to_string();
    if text.len() <= 400 {
        text
    } else {
        format!("{}… ({} bytes)", &text[..400], text.len())
    }
}

#[test]
fn z1_z2_the_frozen_corpus_holds() {
    let rebaseline = std::env::var_os("X0K_PLAN_VM_REBASELINE").is_some();
    let frozen_dir = vectors_dir().join("frozen");
    let mut vectors: Vec<PathBuf> = fs::read_dir(vectors_dir())
        .expect("vectors dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    vectors.sort();
    let stem = |path: &PathBuf| path.file_stem().unwrap().to_string_lossy().to_string();
    let (mut failures, mut values, mut cogs) = (Vec::new(), 0usize, 0usize);
    for path in &vectors {
        let name = stem(path);
        let vector = read_deep_json(path);
        let record_path = frozen_dir.join(format!("{name}.json"));
        let record = record_path.exists().then(|| read_deep_json(&record_path));
        let bundle = record.as_ref().map(|r| &r["bundle"]).filter(|b| !b.is_null());
        let kind = vector["kind"].as_str().unwrap_or_default();
        let observation = match (kind, bundle) {
            ("value", _) => {
                values += 1;
                observe_value_vector(&vector["value"])
            }
            ("cog", Some(bundle)) => {
                cogs += 1;
                observe_cog_vector(&vector, bundle)
            }
            ("cog", None) => {
                failures.push(format!("{name}: no compiled bundle; run `differ --freeze-bundles`"));
                continue;
            }
            (other, _) => {
                failures.push(format!("{name}: unknown vector kind {other:?}"));
                continue;
            }
        };
        if rebaseline {
            fs::write(&record_path, render_frozen(&name, kind, bundle, &observation))
                .unwrap_or_else(|e| panic!("{}: {e}", record_path.display()));
            continue;
        }
        match record {
            None => failures.push(format!(
                "{name}: no frozen record; freeze it with X0K_PLAN_VM_REBASELINE=1"
            )),
            Some(record) if record["expect"] != observation => failures.push(format!(
                "{name}: the observation changed\n    frozen:   {}\n    observed: {}",
                clip(&record["expect"]),
                clip(&observation)
            )),
            Some(_) => {}
        }
    }
    // Z2: a record whose vector is gone.
    let names: Vec<String> = vectors.iter().map(stem).collect();
    for entry in fs::read_dir(&frozen_dir).expect("vectors/frozen").flatten() {
        let orphan = stem(&entry.path());
        if !names.contains(&orphan) {
            failures.push(format!("{orphan}: a frozen record with no vector"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // CONTROL: an empty directory would pass everything above.
    assert!(values > 0 && cogs > 0, "the corpus walk found {values} values, {cogs} cogs");
}

#[test]
fn z1_control_a_record_is_anchored_outside_itself() {
    // A record that merely echoed the engine would agree with any engine. This
    // one is checked against arithmetic: v01 is BPLAN `Add 3 4`.
    let record = read_deep_json(&vectors_dir().join("frozen/v01_add_bplan.json"));
    assert_eq!(record["expect"]["nf"], json!(["n", "7"]));
    assert_eq!(record["expect"]["canonical"], json!("[\"n\",\"7\"]"));
}
```

### Where marduk disagreed, before it was retired

This section records marduk's last run. reaver's expected disagreements are
listed under "When the independent oracle runs".

> **Adjudications D-023 to D-026: RULED (operator, 2026-09-26).** Each
> freezes what this engine produces on a vector where marduk answers
> differently. The frozen records already hold these values, and Z1 passes
> on them.

The last run against marduk before the freeze (2026-09-26) agreed on 33 of
the 37 value vectors. Eight of the 33 agree because both engines refuse, and
the harness counts that as agreement in kind. The other four disagree, and each
disagreement was ruled before, when marduk first joined the corpus. The
rulings found marduk at fault three times. In the fourth case the operation is
one this engine adds to BPLAN on purpose, so marduk has nothing to compare
against. The proposal is to freeze this engine's answer in all four:

| Row | Vector | marduk | frozen (this engine) | Governs | Prior ruling |
|---|---|---|---|---|---|
| D-023 | `v18_elim_law` | `5`, the name | `2`, the arity | `C_l___{a m b} = l a m b` | D-010: marduk transposes arity and name |
| D-024 | `v29_law_arity_plus_one` | a law of arity 2 | a law of arity 3 | `S0(1 a m b) = Ea; J(Na+1)mb` | D-009: marduk drops the `+1` |
| D-025, superseded by D-028 | `v31_bplan_law_arity_zero` | refuses arity 0 | a law of arity 1 | `Plan.hs` `op 66 ["Law", a, m, b] = L (nat a + 1) m b` | D-008: the same missing `+1`, on the op-66 path |
| D-026, superseded by D-033 | `v39_fixed_point_extension` | `Fixed` not implemented | `(0 0 15 1)`; refused since D-033 | none: an x0k extension | D-020: deliberate, contracted by F1–F4 |

reaver executed the first three and agrees with this engine on all of them.
D-025's row was the exception when it was written. Its "this engine" column was
copied from reaver, not run: v31 took the bare-nat `Law` intercept and answered
arity 0, and its frozen record held that. D-028 removed the intercept, and the
record now holds the arity-1 law the row describes. The ledger rows in
`adjudications.md` carry the detail.

## Traceability: every rule in `SPEC.txt`, and what covers it

The clauses above say what this evaluator does. This section says whether
they say it about **everything the specification defines** — one row per
reduction rule, so a gap is an empty cell rather than something you notice by
not noticing it.

It is data, not prose, and three tests hold it honest:

- **`t1`** re-reads the vendored `SPEC.txt` and asserts every rule below
  occurs in it verbatim (whitespace-normalized). A rule this table
  paraphrases, mistypes, or invents fails here, and so does a table left
  behind when the vendor pin moves.
- **`t2`** asserts every rule is either covered or an explicitly reasoned
  gap, never both and never neither, and that the number of gaps is exactly
  the number recorded. A new gap cannot appear quietly.
- **`t3`** asserts every clause name below actually exists in the suite, so a
  renamed test cannot leave a cell pointing at nothing.

**This table earned its place before it existed.** Building it, `E[<>]` had
no covering clause; asking why produced D-014 — no hole in `Val`, so a
self-referential `let` returned its own de Bruijn index, a wrong answer
inherited from `bplan.py` that every legacy-lane run had been green on. The
cell is filled now, by the clause that fix required.

<a name="chunk-spec-traceability"></a><sub>[`tests/contract.rs`](../../crates/x0k-plan/tests/contract.rs) · `#spec-traceability`</sub>

```rust {#spec-traceability}
/// `(rule id, the rule verbatim from SPEC.txt, clauses covering it)`.
///
/// An empty clause list means the rule is uncovered and MUST appear in
/// `SPEC_GAPS` with a reason.
const SPEC_RULES: &[(&str, &str, &[&str])] = &[
    // E — evaluate to weak head normal form.
    ("E1", "E[o:(f x)] = Ef; Ho(Af)", &["e1_apply_obeys_saturation_boundary", "r4_depth_bounded_but_stack_is_explicit"]),
    ("E2", "E[<>] = E[<>]", &["l4_let_slots_exist_before_they_are_filled"]),
    ("E3", "E[o] = o", &["r3_normalization_does_not_enter_pins_or_laws"]),
    // A — arity.
    ("A1", "A(f x) = Af-1", &["a2_application_decrements_floored"]),
    ("A2", "A{a m b} = a", &["a1_base_arities"]),
    ("A3", "A<{a m b}> = a", &["a1_base_arities"]),
    ("A4", "A@ = 0", &["a1_base_arities"]),
    ("A5", "A<i> = 1", &["a1_base_arities"]),
    // C — the five-way eliminator.
    ("C1", "Cp____<i> = p i", &["c2_pin_and_elim_dispatch"]),
    ("C2", "C_l___{a m b} = l a m b", &["c2_pin_and_elim_dispatch"]),
    ("C3", "C__a__(x e) = a x e", &["c2_pin_and_elim_dispatch"]),
    ("C4", "C___z_0 = z", &["c2_pin_and_elim_dispatch"]),
    ("C5", "C____m(o:@) = m (o-1)", &["c2_pin_and_elim_dispatch", "f2_tail_recursion_runs_in_constant_space"]),
    // N — nat coercion.
    ("N1", "N[x:@] = x", &["n2_only_a_nat_is_a_nat", "p1_arithmetic_is_nat_algebra"]),
    ("N2", "N[_] = 0", &["n2_only_a_nat_is_a_nat", "p1_arithmetic_is_nat_algebra"]),
    // H — head dispatch on remaining arity.
    ("H1", "Ho1 = o#Xoo; Eo", &["e1_apply_obeys_saturation_boundary", "l1_l2_references_quote_let", "u2_pin_survives_forcing_through_another_reference", "u3_load_cached_seed_applied_twice"]),
    ("H2", "Hoa = o", &["e1_apply_obeys_saturation_boundary"]),
    // J — law construction.
    ("J1", "Jamb = Eb; Baa0bb; {a m b}", &["c1_three_law_constructions"]),
    // I — environment indexing.
    ("I1", "I[e x, 0] = x", &["l1_argument_order_is_left_to_right"]),
    ("I2", "I[e x, n] = Ie(n-1)", &["l1_argument_order_is_left_to_right"]),
    ("I3", "I[_, _] = 0", &[]),
    // R — the law-body language.
    ("R1", "Rne(b:@) | b<=n = Ie(n-b)", &["l1_argument_order_is_left_to_right", "l3_self_reference"]),
    ("R2", "Rne(0 f x) = Ef; Ex; (Rnef Rnex)", &["l1_l2_references_quote_let"]),
    ("R3", "Rne(0 x) = Ex; x", &["l1_l2_references_quote_let"]),
    ("R4", "Rnex = x", &["l1_l2_references_quote_let"]),
    // S — the core dispatcher behind <0>.
    ("S1", "S0(0 i) = Ei; <i>", &["c2_pin_and_elim_dispatch", "e1_apply_obeys_saturation_boundary"]),
    ("S2", "S0(1 a m b) = Ea; J(Na+1)mb", &["c1_three_law_constructions"]),
    ("S3", "S0(2 p l a z m o) = Eo; Cplazmo", &["c2_pin_and_elim_dispatch", "f2_tail_recursion_runs_in_constant_space"]),
    // B — the let pre-pass that allocates holes.
    ("B1", "Baneb(1 _ k) = Ek; B[a,n+1,(e <>),b,k]", &["l4_let_slots_exist_before_they_are_filled"]),
    ("B2", "Banebx = Laneb", &["l1_l2_references_quote_let"]),
    // L — the let filler.
    ("L1", "Line(1 v b) = Ev; Eb; Iei#Rnev; L(i+1)neb", &["l1_l2_references_quote_let", "l4_let_slots_exist_before_they_are_filled", "l5_a_let_ties_its_knot"]),
    ("L2", "Linex = Rnex", &["l1_l2_references_quote_let"]),
    // X — execute a saturated spine.
    ("X1", "X[<o:@> x, e] = Ex; Sox", &["e1_apply_obeys_saturation_boundary", "c2_pin_and_elim_dispatch"]),
    ("X2", "X[f x, e] = Xfe", &["l1_argument_order_is_left_to_right"]),
    ("X3", "X[{a m b}, e] = Baaebb", &["x3_a_bare_law_is_executable"]),
    ("X4", "X[<{a m b}>, e] = Baaebb", &["l1_l2_references_quote_let", "l3_self_reference"]),
];

/// Rules with no covering clause. One entry per uncovered rule, with the
/// reason stated — an unreasoned gap is indistinguishable from an oversight.
const SPEC_GAPS: &[(&str, &str)] = &[(
    "I3",
    "Believed unreachable from well-formed reduction rather than untested: \
     R1 only reaches I with `b <= n`, so the index is in `0..=n`, and the \
     environment the Exec arm builds always has exactly `n+1` slots. That is \
     an argument, NOT a demonstration — nothing here executes the \
     fall-through, and no probe has tried to construct a value that does.",
)];

/// The vendored specification sits beside this chapter: under
/// `corpora/x0k/implementation/` in x0k, under `implementation/` in the
/// published repository.
fn spec_text() -> String {
    let root = x0k_plan::selfhost::source_root();
    let path = ["corpora/x0k/implementation", "implementation"]
        .iter()
        .map(|chapters| root.join(chapters).join("plan-vm/upstream/SPEC.txt"))
        .find(|path| path.is_file())
        .expect("vendored SPEC.txt beside the contract chapter");
    std::fs::read_to_string(path).expect("vendored SPEC.txt")
}

/// Collapse runs of whitespace, so the spec's two-column alignment does not
/// have to be reproduced character-for-character in the table above.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn t1_every_spec_rule_is_quoted_verbatim() {
    let spec = squeeze(&spec_text());
    for (id, rule, _) in SPEC_RULES {
        assert!(
            spec.contains(&squeeze(rule)),
            "{id}: {rule:?} does not occur in the vendored SPEC.txt"
        );
    }
    // CONTROL. Without this the loop above would also pass if `contains`
    // were vacuous or `spec` were somehow everything — a check that cannot
    // fail is not a check.
    assert!(
        !spec.contains(&squeeze("E[o:(f x)] = Ef; Ho(Bf)")),
        "the verbatim check cannot distinguish a wrong rule from a right one"
    );
}

#[test]
fn t2_every_spec_rule_has_a_disposition() {
    for (id, _, clauses) in SPEC_RULES {
        let gapped = SPEC_GAPS.iter().any(|(g, _)| g == id);
        assert_ne!(
            clauses.is_empty(),
            !gapped,
            "{id} must be either covered or a listed gap, never both and never neither"
        );
    }
    for (id, reason) in SPEC_GAPS {
        assert!(
            SPEC_RULES.iter().any(|(r, _, _)| r == id),
            "{id} is listed as a gap but is not a rule"
        );
        assert!(reason.len() > 40, "{id}: a gap needs a reason, not a label");
    }
    // The count is pinned so a new gap cannot appear silently. Raising it is
    // a deliberate edit that shows up in review.
    assert_eq!(SPEC_GAPS.len(), 1, "the number of uncovered rules changed");
}

#[test]
fn t3_every_named_clause_exists() {
    let source = std::fs::read_to_string(
        manifest_dir().join("tests/contract.rs"),
    )
    .expect("the tangled suite");
    for (id, _, clauses) in SPEC_RULES {
        for clause in *clauses {
            assert!(
                source.contains(&format!("fn {clause}(")),
                "{id} names {clause}, which is not a clause in this suite"
            );
        }
    }
    // CONTROL, assembled at RUNTIME. Written as a literal it fails: the
    // needle would then be in the very file being searched, so the check
    // reports "this clause exists" about its own source text. A grep whose
    // haystack contains its own needle is the same self-reference trap as an
    // instrument that measures its own output.
    let absent = format!("fn {}_{}(", "definitely", "not_a_clause");
    assert!(
        !source.contains(&absent),
        "the clause-existence check cannot fail"
    );
}
```

## When the independent oracle runs

This suite is the only check that runs on every change. It cannot see one
kind of error, though: a behavior that is wrong in a way no clause states
and no frozen record happens to exercise. For that the evaluator is compared
with one it shares no code with. The differential harness (`differ`, in this
crate) runs the corpus, or a seeded fuzz stream, through reaver, upstream's
Haskell PLAN implementation and the one `SPEC.txt` was frozen from, and
reports every normal form on which the two disagree. No Python runs in it.
Reaver replaced marduk, upstream Gallowglass's Python runtime, as the oracle
on 2026-09-26, and marduk's sidecar was deleted with it.

Where reaver and plan-vm disagree, the harness runs a third engine:
`spec/Plan.hs`, the reference interpreter in the specification's own
repository (`xocore-tech/plan` at `429816f4`, built by the flake as
`spec-oracle`). It is the tie-breaker. It runs on the vectors where the two
disagree, live or against the frozen record, and on every vector under
`--spec-oracle`. The run ends with a three-way table: plan-vm, reaver,
spec-Plan.hs, and which of the first two the third agrees with.

The tie-breaker is narrow, and the table says where it stops. `Plan.hs` has
the core's three primitives and nothing else, so it does not run BPLAN or
RPLAN. It also names its primitives by the pin's nat: `<0>` pins its
argument, and `<1>` and `<2>` are law and case. `SPEC.txt`, from the same
commit, has one dispatcher, `<0>`, and reads the primitive from its
argument's head (D-001). The two texts disagree. The harness hands a literal
`S0` call to the matching primitive, where the two readings are one rule.
Anything else is **not run**: an opcode pin outside a literal `S0` call, one
the evaluation would construct, and any pin of a nat above 2 that the
evaluation applies. `Plan.hs` also reads a value back by forcing all of it,
as reaver does. It answers deep normal forms, never `E`'s. On the corpus it
runs 18 of 46 value vectors, and 205 of a 500-value fuzz batch.

The harness is outside every default test path, the gate and CI. It is run
on demand, and it **must** be run for:

- **a change to evaluator semantics**, meaning reduction, codec or seed
  identity, the compiled-law and in-place rewrites, or a new jet's first
  registration;
- **a new D-0xx adjudication**, before it is proposed;
- **a fuzz campaign**;
- **triaging a suspected divergence**.

A performance-only change that keeps step counts identical does not need
it: the frozen corpus and the clauses already hold its results, and the
oracle would only repeat them. Any disagreement the harness finds is
adjudicated in `adjudications.md` before a record is re-frozen to match.

**Runs are evidence, not the ruling.** A ruling reads `SPEC.txt`, and it may
go past what every implementation does, the spec's own interpreter included.
The three columns say what three engines did. None of them decides. Where
the spec is silent or ambiguous, or where x0k deliberately extends it, the
ruling says so and records the choice as x0k's. It never presents that
choice as agreement with an engine, even an engine that happens to agree.
The standing choices are these:

- Decimal fixed point is Gallowglass laws over nats (`Core.Fixed`), not an
  extension of BPLAN. It was one until D-033 superseded D-020, and while it
  was, no other engine could run it.
- A zero divisor answers `0`. `SPEC.txt` has no `Div` or `Mod`, and reaver
  raises a host exception that no PLAN program can catch (D-029).
- The evaluator executes compiled laws, which the spec does not describe.
  A compiled law reaches the value its body's reading reaches
  (`gallowglass-substrate`).
- `SPEC.txt`'s `o#x` updates a node in place. What an update may do to a
  value whose identity was already taken is x0k's ruling: identity is the
  constructed form, and update state ends with its segment (D-022).

**Every comparison meets at deep normal form, and what `E` leaves is asked
with a nat (D-032, proposed).** An oracle's answer is a read-back: reaver and
`Plan.hs` print a value by demanding all of it, so a redex `E` left in a
stuck application's argument or a pin's interior comes back reduced. That is
the printer, not the evaluator. v42 to v44 ask the evaluator directly: each
holds a refusing term (v41, the control, is that term alone) where `E` must
not reach it, and eliminates the value to a nat, which no printer can force.
All three engines answer 179, 177 and 177, so none of them forces a stuck
argument or a pin's interior during evaluation. The harness therefore forces
plan-vm's live value, and a frozen record's value too, before holding an
oracle against either. The record itself keeps `E`'s answer, since clause Z1
holds plan-vm to its own depth.

Some disagreements are still expected, and each is ruled or proposed. The
zero divisor (D-029) is BPLAN, where the tie-breaker is not run. v45 is a
pin whose interior is a redex, a value only bytes can describe: plan-vm
refuses to decode it (clause S7, D-034), and reaver and `Plan.hs` force the
interior and answer 182. The differ reports v45 and v27 as ruled decode
refusals, apart from passes and failures. A live disagreement outside these
is a real one.

The last run (2026-09-27, reaver `f72fe24d`, spec-Plan.hs `429816f4`, 46
value vectors, `--spec-oracle`) is the expected shape. Live, 45 agree, 13 of
them because both engines refuse; v45 disagrees, because plan-vm refuses to
execute a pinned redex. Against the frozen records, forced, reaver disagrees
on v45 alone. The tie-breaker ran on 18 vectors and agreed with both engines
on 17, and with the forced record wherever there is one; on v45 it agrees
with reaver. No corpus vector exercised D-029 then; v54 does now (below). The records v24, v25 and v27,
which disagreed with reaver before the harness forced them, agree, and on v24
and v25 the tie-breaker agrees with the record as well. v39, which used to
disagree because reaver has no `Fixed`, now agrees in refusing: this engine
has no `Fixed` either (D-033). v46 to v48 run the fixed-point laws that
replaced it, and reaver answers them as this engine does.
Before this run a fuzz batch (seed 3, 500 values) disagreed on
eight: five zero divisors and three pin interiors. All eight apply BPLAN, so
the tie-breaker ran on none of them. On the 205 fuzz values it could run, it
agreed with both engines every time, in value or in refusing.

The run on 2026-10-04 (the same revisions, 54 value vectors,
`--spec-oracle`) added v54 to v56, the edges the primitive table found
without a vector. Live, 47 agree and 3 disagree, and they are exactly those
three. v54 disagrees by D-029's ruling: a zero divisor answers 0 here and
raises a host exception in reaver. v55 and v56 disagreed in that run, by
D-036 and D-037: plan-vm refused `Rsh 5 2^64` where reaver answers 0, and
its `Force` stopped at weak head where reaver's forces all of its
argument. Both are ruled reaver's way and implemented, and v56 is renamed
`v56_force_normalizes_deeply`. Four vectors count neither way: v25 spends plan-vm's step budget,
v27 and v45 are the ruled decode refusals, and v49 reaches reaver's heap
limit. Against the frozen records, reaver agrees on 48 and disagrees on the
same three. The tie-breaker ran on 22 vectors and agreed with both engines
on all 22. It did not run on v54 to v56, because they apply BPLAN.

An adjudication's sides are runs. Every column that names an engine's
answer is that engine run on the vector at a recorded revision — never an
answer carried over from another engine, another row, or a document. A side
nobody ran is written as not run, and a ruling does not rest on it. The
tie-breaker's not run is such a side: a vector outside what `Plan.hs`
evaluates gets no spec column, and no answer is inferred for it.

## What a benchmark is

The clauses above say what the evaluator computes. This section says what
it costs, in the one form two revisions can be compared on. A **benchmark case** is a
reduction segment (`machine.md`, "Sharing outlives the run that discovered
it") run on a fixed input, and its result is the segment's `vm_segment` row
plus what the host's counters saw around it. We do not try to make a shared
host quiet. We choose metrics the host cannot move, and we say for each one
how far it can be trusted. The driver is `compile_profile --bench`
(`self-host.md`, "Benchmarks"); the sets and the numbers below live in
`benchmarks/sets.json` beside this chapter, and the baselines beside them.

**Benchmarks do not gate landing.** The comparison runs on its own schedule
over main, in `tools/heavy`'s `bench` class (below), and reports what moved.
Nothing at landing waits on it, and nothing at landing is refused by it. A
regression it reports mints a follow-up unit, which is where the cost is
attributed and either fixed or accepted. The metric layers say how far each
number can be trusted; they are not a landing check.

**Fixed inputs.** A case names its input by repository path and by the
BLAKE3 of its bytes — a Gallowglass source, with the module name and, for a
cut, the fraction; or a vector file of this chapter's corpus — and the set
pins the compiler seed (`Compiler.plan`) the same way. The driver refuses to
run a case whose bytes differ from the pin. A moved input is re-pinned in
`sets.json` and its baseline re-recorded in the same change, and the two
results are never compared: a count taken on other input is not a
regression or an improvement of anything.

A case is x0k's own measurement, not part of the contract a clone runs, and
most cases compile sources only an x0k checkout holds. One of them,
`c09-strategies-cog`, compiles the snapshot of Servitor's `strategies.gls`
that was the corpus's `c09` until 2026-10-04. When the corpus's `c09` became
this chapter's fixture, the snapshot moved, byte for byte, to
`benchmarks/c09_strategies_converge.json` beside `sets.json`, so the case
keeps its pin and its baseline, and the corpus ships nothing compiled from
Servitor's source.

**The machine configuration a result is valid for.** VM counts hold under
one machine configuration (`graded-introspection` §4): the evaluator build,
the jet registry and the jet mode, which every `vm_segment` row names. The
build is what a comparison varies on purpose — it is the change being
measured. A different jet registry or mode is a different step space, and
the comparison calls the case *incomparable* instead of reporting a change.
The hardware layers hold, in addition, only for one CPU model and one driver
binary: a release build with `timeline` and without the law profiler, and
with the driver's counting allocator, whose own instructions are in every
run, the baseline's included. A result records the CPU model, and
instructions are compared only between results that name the same one.

**Metric layers**, from exact to merely reported:

| Layer | Metric | How it is read | Compared as |
|---|---|---|---|
| 1 | VM counts: steps, law calls, jet fires, memo hits, misses and inserts, the jet's interior steps, `Trace` calls; bytes built | the segment's `vm_segment` counts; `memory_spent` around the window | exact: any change is reported, no threshold |
| 1b | Allocations, frees, reallocations, bytes allocated | the driver's counting allocator, least and greatest over the runs | reported, no threshold: they move by a few dozen in tens of millions between runs |
| 2 | Instructions retired, user space, this thread | `perf_event_open(2)`, least of N runs, each in a fresh process; the simulator's `Ir` for the isolated set | a rise past 0.5% is reported as a regression |
| 3 | Cycles, cache misses, branch misses, CPU time | the same counters and the thread's CPU clock, best of N | reported, no threshold |
| 4 | Wall clock | best of N | reported, no threshold |

**Comparison rules.** Each rule says what the scheduled comparison reports.
None of them is checked when a change lands.

- A change to any layer-1 count is reported exactly, with its delta and no
  threshold, because the count is exact. It is not reported as a
  regression; it is reported as *unacknowledged* until the baseline holds it.
  A change that moves a count on purpose re-records the baseline in its own
  commit, so the moved number is in the diff a reviewer reads; a move the
  comparison finds first mints the follow-up unit that attributes it. The
  same holds for a case's output digest.
- Instructions retired are compared at a threshold of 0.5%. A rise past it
  is reported as a regression, and the report mints a follow-up unit; a fall
  past it is reported as an improvement; anything inside it is noise. Where
  both sides of a comparison ran under the cache simulator, its `Ir` is the
  metric instead, since a simulator cannot be loaded, and the same threshold
  applies to it. `Ir` is not exact either — two simulated runs of the world
  `Fold` quarter differed by 0.01% — for the reason allocation counts are
  not, but it is the steadier number.
- Layers 3 and 4 have no threshold. They are what a person reads when layer 2
  moves and wants to know whether it mattered.

**Why 0.5%.** Measured on arca at a load average of 15 to 33 on its 32
threads (2026-09-27), three batches of ten runs of the three small compile
cases, each run in a fresh process. The least of ten moved by at most 0.04%
from batch to batch (world `Fold` quarter 0.02%, kernel 0.02%, the `c09`
strategies cog 0.04%). Single runs spread wider: 0.03–0.05% for the first
two, and 0.36–0.41% for the strategies cog, whose runs fall into two groups
0.35% apart. Runs on threads of one process were worse, 0.77% between a
case's first run and the rest, because each inherits the allocator's state
from the one before; that is why every run is a process of its own. A
threshold of 0.5% sits above the widest single-run spread seen, so a case run
once — as the large set is — is not reported as a regression on noise, and
more than ten times above the drift of a least-of-ten. It is the operator's
working number, and the measurement supports it rather than a tighter one: a
case compared on the least of ten could take 0.1%, and the driver does not
pretend to.

**The isolated set.** A case runs under the cache simulator — Callgrind with
Cachegrind's cache model, collection toggled to the measured window — when
its simulated run fits a budget of ten minutes, and that rule, not a list,
decides which cases have the isolated layer. The simulator's cost was
measured on two cases: the world `Fold` quarter, 18.2 G instructions, ran
208 s simulated against 2.3 s natively, and the kernel cog, 7.5 G, ran 78 s
against 0.83 s — a slowdown of 90 to 94 times, or 87 to 96 M simulated
instructions a second, seed load included. `sets.json` states 80 M a
second, the conservative end, so a case fits when its native instructions
are under about 48 G, about six seconds of native reduction. Ten
minutes keeps a whole small-set recording with the simulator under half an
hour, which is what makes re-recording a baseline in the same change cheap
enough to expect. Every case in every set records its
native instructions, so the driver estimates each one's simulated cost, and
`--compare` and the result both list the cases outside the isolated set
whose estimate now fits. As the compiler gets faster, large cases move into
the isolated set, and the move is expected: it happens at the next baseline
re-record, which runs the set with `--callgrind` so the fitting case gains a
simulated baseline, and from then on its instructions are compared on `Ir`. A
large case that has become seconds long also moves to the small set, in the
same change, since it is no longer a thing that needs `tools/heavy`. A case
leaves the set the same way when its estimate grows past the budget.

**Baselines.** A baseline is a result file recorded at a stated commit on a
stated host. One under 50 KB is committed beside `sets.json`; a larger one
goes to the object store with its digest committed in its place (repository
rule 5). The small set is recorded with repeats; the large set is recorded
once, because it takes most of an hour.

**Benchmarks take no suites slot.** A `tools/heavy` slot is for work whose
answer a loaded host can change — a gate's deadlines, an oracle run — and
queueing it is what keeps those answers honest. A benchmark's thresholded
layers are the ones load cannot move, so it has no reason to hold a slot, and
holding one for the large set's hour blocked three campaigns' proofs. A
benchmark runs in `tools/heavy`'s `bench` class, which takes no slot and
never queues: it starts at once under `nice -n 19` and `ionice -c 3`, one
case at a time (the driver never runs two), so it yields to the work that
does need the host.

## The migration clause

The Python lane is retired. Until 2026-09-26 the differential harness
against gallowglass's legacy `bevaluate` was the standing bridge, and a
rust-vs-reference divergence was a red gate. The operator retired that lane
on 2026-09-26, and this document and its suite became the evaluator's
normative surface. The spec-rules table ties it to upstream's frozen core,
the frozen corpus keeps what the bridge checked, the pure fuzz lane replaces
the oracle's scale, and reaver is the on-demand independent check, with the
spec's own interpreter as its tie-breaker. marduk held reaver's role until
the same day, and was retired from it for reaver.
Deleting Python deleted the bridge, not the contract, which is the point of
this chapter.

Servitor's cell no longer pins the legacy backend: its Python host and the
Python-lane comparisons in `rust-host/src/lib.rs`'s tests were deleted on
2026-09-29.
