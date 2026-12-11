
# Jets for the gallowglass compiler

```turtle folio:document
implementation:plan-vm\/jets a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The first jets: native replacements for the compiler's quadratic helpers, each checked to change nothing but time." ;
    x0k:concerns "plan", "gallowglass", "jets", "performance", "self-hosting" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/assembler ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/jets.rs" .
```

`machine.md` builds the jet *seam* — content-keyed registry, empty by
default, canary mode that fails loudly on disagreement. It contains no jets.
This chapter is the first ones, and they exist for one measured reason.

## The measurement that demanded them

Phase 5 runs `Compiler.main` on this evaluator. It cannot, and the blocker is
not a defect:

| input | `Compiler_nat_byte_len` |
|---|---|
| 1,046 B | 0.44 s |
| 2,108 B | 2.04 s |
| 4,273 B | 8.45 s |
| 8,577 B | 37.15 s |

Doubling the input quadruples the time. The law is
`nat_byte_len(n) = if n == 0 then 0 else 1 + nat_byte_len(n >> 8)`, and each
shift on a k-byte bignat costs O(k), so the sum over k = n…0 is **O(n²)**.
`Compiler.gls` is 514,178 bytes; extrapolating 8.5 KB → 514 KB is ~3,600× of
37 s, roughly **37 hours for this one helper**. Reaver's own jetless figure
for the same work is 2,634 s, so the quadratic belongs to the algorithm as
written in PLAN, not to us.

That is what a jet is for, and it is the only honest reason to add one: the
law stays the specification, the jet is a faster way to get the same answer.

## Keyed by content, resolved by name

`register_jet` takes a BLAKE3 pin id, which is what makes a jet unable to
fire on a law it was not written for. But an id pasted into source is a
number nobody can check, and it goes stale silently when the vendor pin
moves.

So registration **resolves the id from the loaded module**: give it the
environment `assembler.md` produced, and it computes each pin id from the
law actually present. Content-keying is preserved — the id still comes from
the bytes — while the source names a binding a reader can look up. It
registers through `register_jet_law`, which records the law's name and arity
beside its id, so the seam can rule out every other pin without deriving its
id (`x0k:implementation/plan-vm/machine`, "Jets").

If a vendor bump changes a law's *shape*, the name still resolves and the jet
still registers, so the id check alone would not save us. **The canary is
what saves us**, and `jets.rs` is only trustworthy run behind it at least
once per pin. That is stated here rather than assumed, because the seam's own
"fails safe" note is about a *missing* law, not a *changed* one.

<a name="chunk-jets-impl"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jets-impl`</sub>

```rust {#jets-impl}
//! @generated from corpora/x0k/implementation/plan-vm/jets.md
//!
//! Concrete jets for `Compiler.plan` and for `Core.Fixed`'s fixed-point
//! laws. The seam, registry and canary live in `machine.md`; this is the
//! acceleration itself.

use crate::assembler::Env;
use crate::eval::{register_jet_law, JetFn};
use crate::value::{app, nat_big, nat_u, FixedPoint, Val, V};
use num_bigint::BigUint;

/// `nat_byte_len(n)` — how many bytes the nat occupies, with zero being
/// zero bytes rather than one. That edge is the law's, not this jet's:
/// its `Elim` scrutinee is `nat_eq(n, 0)`, whose true branch returns the
/// constant 0.
fn jet_nat_byte_len(args: &[V]) -> Option<V> {
    let [a] = args else { return None };
    let Val::Nat(n) = &**a else { return None };
    let bytes = if *n == BigUint::ZERO {
        0u64
    } else {
        n.bits().div_ceil(8)
    };
    Some(nat_big(BigUint::from(bytes)))
}
```

## The second jet, and the argument that has not been evaluated yet

`machine.md`'s per-law counter says where a self-host compile actually
goes, and the answer is one law. Compiling `servitor/kernel/kernel.gls`
charges 79.2 M machine steps; `lte`, `lte_wild_succ` and
`lte_wild_pred_wild_succ` — the three lambda-lifted pieces of one
`Compiler.gls` definition — take **62%** of them. The law is

```text
let lte : Nat → Nat → Bool
  = λ m n → match m { | 0 → True | j → match n { | 0 → False | k → lte j k } }
```

— unary decrement on two values PLAN already holds as machine integers.
The counter prices one Peano level at 66 steps, and the lexer asks
`lte 0x30 b` of every source byte, so that one test costs ~3,200 steps
where a bignat compare costs one.

Jetting it is not, however, just a table row, and the reason is the
first jet: in a jetted kernel compile `Compiler_nat_byte_len` fires
**218 times** while the counter records the law being *entered* 19,863
times. The seam is fine — the recursion goes through the pin, because a
law's self-reference `_0` binds the pin the caller applied. What fails is
the jet: PLAN passes arguments unevaluated, so `jet_nat_byte_len` is
handed the thunk `(#pin Compiler_shift_right) n 8`, its `Val::Nat` match
misses, and it declines. A jet for this compiler is worth nothing unless
it evaluates what it was given.

The fix belongs at the seam, not in the jet: `try_jet` normalizes a
registered law's arguments before offering them, on the running
segment's own memo table (`machine.md`): a nested run shares the
segment's table, nothing past the segment, and its steps are charged to
the run that met the call, as the law's own forcing of the argument would
be (the ruling of 2026-10-04). Doing it inside the jet
instead — a `force` per argument, which re-enters the machine while the
memo is borrowed and so gets a table of its own — was measured at more
than 100× *slower* than the interpreted law, because that memo is the
difference between a 4-second kernel compile and a ten-minute one. With
values in hand each jet is the compare it always wanted to be:

<a name="chunk-jet-lte"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jet-lte`</sub>

```rust {#jet-lte}
/// `lte(m, n)` — `m <= n`, the compiler's unary comparison, answered by
/// one bignat compare instead of `min(m, n)` Peano levels. `True` is 1
/// and `False` is 0, which is what the law's own `Elim` arms return.
///
/// An argument that is not a nat declines: the law's `Elim` has arms for
/// pins, laws and applications, and this jet speaks for none of them.
///
/// Guard ratchet: the law is `Compiler_lte` (`Compiler.gls`, "lte: m <=
/// n?"); the tests are `j3_comparison_jets_agree_on_the_edges` (canary
/// agreement, including the arm where an argument is not a nat) and
/// `jets_emit_the_same_bytes_as_the_interpreter` (byte-identical cog
/// emission with the jet on).
fn jet_lte(args: &[V]) -> Option<V> {
    let [m, n] = args else { return None };
    let (Val::Nat(m), Val::Nat(n)) = (&**m, &**n) else {
        return None;
    };
    Some(nat_u(u64::from(m <= n)))
}
```

`nat_eq` is the same shape and the same argument, at a further 5% of the
compile, so it takes the same jet with the equality test — and the same
asymmetry, because its zero arm still eliminates on `n`:

<a name="chunk-jet-nat-eq"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jet-nat-eq`</sub>

```rust {#jet-nat-eq}
/// `nat_eq(m, n)` — equality on nats, the same shape and the same
/// decline rule as `jet_lte`.
///
/// Guard ratchet: the law is `Compiler_nat_eq` (`Compiler.gls`, "nat_eq:
/// m == n?"); the tests are `j3_comparison_jets_agree_on_the_edges` and
/// `jets_emit_the_same_bytes_as_the_interpreter`.
fn jet_nat_eq(args: &[V]) -> Option<V> {
    let [m, n] = args else { return None };
    let (Val::Nat(m), Val::Nat(n)) = (&**m, &**n) else {
        return None;
    };
    Some(nat_u(u64::from(m == n)))
}
```

`byte_at` is the lexer's only way to read its source, and the law reads
byte `i` by shifting the whole source right by `8 i` bits and taking the
result mod 256 — a shift, a divide, a multiply and a subtract, each the
length of the source, for every byte it looks at. Lexing is quadratic in
the source's length on that alone: 28 of the 108 seconds a 143 KB module
takes to compile. The bytes are already in the bignat's words, and a
word-aligned byte never straddles two of them, so the jet reads the one
word that holds it.

A byte past the end is 0, because that is what the law's shift leaves, and
that holds however far past: the law shifts by `mul 8 i`, and a right
shift by a count past a machine word answers 0 (contract clause P3, D-036),
so the jet answers 0 for an index whose bit offset does not fit a word.
The one index it leaves to the law is one so wide that `mul 8 i` itself
would pass the width bound, which the law refuses and the jet must not
answer:

<a name="chunk-jet-byte-at"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jet-byte-at`</sub>

```rust {#jet-byte-at}
/// `byte_at(content, i)` — byte `i` of a little-endian byte string, read
/// where it sits. A byte past the end is 0, which is what the law's shift
/// leaves, at any index: a bit offset `8 i` past a word is past every
/// natural. An index within four bits of the width bound declines, since
/// the law's `mul 8 i` refuses there. An argument that is not a nat
/// declines.
///
/// Guard ratchet: the law is `Compiler_byte_at` (`Compiler.gls`,
/// "byte_at: extract byte at index i"); the tests are
/// `j6_byte_at_agrees_on_the_edges` and
/// `jets_emit_the_same_bytes_as_the_interpreter`.
fn jet_byte_at(args: &[V]) -> Option<V> {
    let [content, idx] = args else { return None };
    let (Val::Nat(content), Val::Nat(idx)) = (&**content, &**idx) else {
        return None;
    };
    let Some(bit) = idx.small().and_then(|index| index.checked_mul(8)) else {
        return (idx.bits().saturating_add(4) <= crate::eval::nat_width_limit()).then(|| nat_u(0));
    };
    let word = match content.small() {
        Some(word) => u32::try_from(bit).ok().and_then(|b| word.checked_shr(b)).unwrap_or(0),
        None => usize::try_from(bit / 64)
            .ok()
            .and_then(|k| content.big().iter_u64_digits().nth(k))
            .map_or(0, |word| word >> (bit % 64)),
    };
    Some(nat_u(word & 0xFF))
}
```

<a name="chunk-jets-registry"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jets-registry`</sub>

```rust {#jets-registry}
/// The jets this chapter provides, by the `#bind` name of the law each one
/// replaces. Extending the table is the whole of adding a jet.
pub const COMPILER_JETS: &[(&str, JetFn)] = &[
    ("Compiler_nat_byte_len", jet_nat_byte_len),
    ("Compiler_lte", jet_lte),
    ("Compiler_nat_eq", jet_nat_eq),
    ("Compiler_byte_at", jet_byte_at),
];

/// What `register_for_module` did, so a caller can assert on it rather than
/// trust it. A jet whose binding is absent is **reported, not skipped** — a
/// silent skip is how an accelerated run quietly becomes an unaccelerated
/// one and gets read as a performance result.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Registered {
    pub bound: Vec<String>,
    pub missing: Vec<String>,
}

/// Register this chapter's jets against a module loaded by `assembler.md`,
/// deriving each pin id from the law actually present.
pub fn register_for_module(env: &Env) -> Registered {
    register_table(env, COMPILER_JETS)
}

/// Register a table of jets against a loaded module, each by the `#bind`
/// name of its law.
fn register_table(env: &Env, table: &[(&str, JetFn)]) -> Registered {
    let mut out = Registered::default();
    for (name, jet) in table {
        match env.get(*name).map(bound_law) {
            None => out.missing.push((*name).to_string()),
            Some(law) => {
                // The compiler calls these as `(#pin Law)`, and the seam
                // fires on a saturated *pinned* law, so the identity that
                // matters is the pin's.
                match register_jet_law(law, *jet) {
                    Ok(id) => {
                        if let Some(args) = jet_args(name) {
                            crate::eval::set_jet_args(&id, args);
                        }
                        out.bound.push((*name).to_string());
                    }
                    Err(_) => out.missing.push((*name).to_string()),
                }
            }
        }
    }
    out
}

/// The law a binding holds. The compiler builds a few laws already pinned,
/// as it does a text's two field readers, and binds the pin; the identity a
/// jet is keyed by is that pin's, so the law is read inside it.
fn bound_law(bound: &V) -> &V {
    match &**bound {
        Val::Pin { inner, .. } => inner,
        _ => bound,
    }
}
```

## Shared text byte access

`Core.Text.Jet.nat_byte_at` specifies the same little-endian byte projection
as the compiler's byte lookup. Without a runtime registration, a body scanning
Text repeatedly shifts its packed natural and reconstructs the masked suffix.
The shared law remains the definition; the existing allocation-free byte
lookup is also registered against this law's own content identity. The
law's two shifts answer 0 past a word as the compiler's one does (contract
P3), so the same lookup answers for both. It changes no
value representation, source pin, language primitive or size limit. A missing
or changed law runs interpreted, with ordinary resource limits intact.

The complete `text_after_last_byte` law is registered too. A no-delimiter
64 KiB text otherwise exceeds the evaluator's depth budget despite byte access
being accelerated. The runtime scan materializes the bounded bytes once and
selects the suffix with their explicit length, retaining trailing NULs and raw
UTF-8 bytes. It allocates no packed natural per scanned byte. The byte law and
suffix law retain separate content identities and equivalence gates. Non-byte
separators, malformed Text and values over the existing transport text bound
are declined; their interpretation and resource refusal remain the law's.
Neither evaluator depth nor accepted text limits are raised.

`nat_bytes` counts the bytes a natural occupies, none for zero, and every
`text_of_nat` asks it. Its law recurses once a byte, dividing the whole
natural by 256 each time: O(n²) words for an `n`-word natural, and an
evaluator frame a byte. The compiler's `nat_byte_len` jet answers the same
count from the stored bit length, so that jet is registered against this
law's pin too, one implementation for both laws. It declines a value that is
not a natural, which the law then answers. The invariant is the other text
jets': `nat_bytes` armed answers exactly what `nat_bytes` interpreted
answers, for zero, one byte, a long natural and a natural whose top byte is
high (`tj5`).

<a name="chunk-text-byte-registry"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#text-byte-registry`</sub>

```rust {#text-byte-registry}
/// Core.Text's law shifts by both 8*i and 8*(i+1). Each shift past a word
/// leaves 0, so its byte is the compiler's byte at every index.
fn jet_text_byte_at(args: &[V]) -> Option<V> {
    jet_byte_at(args)
}

/// The complete suffix scan, with one bounded byte materialization instead
/// of an evaluator frame per scanned byte. Malformed/out-of-domain Text
/// remains the law's to interpret; explicit length retains trailing NULs.
fn jet_text_after_last_byte(args: &[V]) -> Option<V> {
    let [separator,text] = args else { return None };
    let Val::Nat(separator) = &**separator else { return None };
    let separator=u8::try_from(separator.small()?).ok()?;
    let Val::App(length,_) = &**text else { return None };
    let Val::Nat(length) = &**length else { return None };
    if length.to_usize()? > crate::codec::MAX_TEXT_BYTES { return None; }
    let bytes=reader_text(text)?;
    Some(match bytes.iter().rposition(|byte|*byte==separator) {
        None=>text.clone(),
        Some(position)=>reader_text_value(&bytes[position+1..]),
    })
}

/// Shared Text byte projection, using the law's own pin and arity.
pub const TEXT_JETS: &[(&str, JetFn)] = &[
    ("Core_Text_Jet_nat_byte_at", jet_text_byte_at),
    ("Core_Text_Jet_text_after_last_byte", jet_text_after_last_byte),
    ("Core_Text_Jet_nat_bytes", jet_nat_byte_len),
    ("Core_Text_Prim_text_len", jet_text_len),
    ("Core_Text_Prim_text_nat", jet_text_nat),
];
```

## What they bought, and what they did not

Every cog servitor compiles. Steps come from the `observability` build,
which is the only one that counts them; seconds from a default
`--release` build on a shared box, so read the steps and treat the
seconds as indicative:

| cog | source | steps jetless | steps jetted | s jetless | s jetted |
|---|---|---|---|---|---|
| `kernel.gls` | 2,271 B | 79.2 M | 23.6 M | 4.37 | 3.77 |
| `strategies.gls` | 9,764 B | 578.6 M | 196.7 M | 33.59 | 18.31 |
| `expression.gls` | 14,800 B | 1,307.8 M | 395.5 M | 83.90 | 38.32 |

Wall clock moves less than steps do — 2.2x on the largest cog against
3.3x the reduction — because the seam pays for what it removed: it
normalizes a registered law's arguments and reads a pin id on every
saturated application of one. Extrapolating the jetted expression figure
at n^1.5 puts a self-compile of `Compiler.gls` (514,178 B) near two
hours, where the jetless projection is closer to five.

Each pair emits the same assembler, byte for byte — 6,544, 30,606 and
42,792 bytes — which is the claim that matters and the one the gate
below actually holds.

What they did **not** buy is the shape of the curve. Reduction here
costs about **n^1.5** in source size, and it still does: the
kernel-to-expression ratio is 16.5× the steps for 6.5× the bytes
jetless, 16.8× for the same 6.5× jetted. The three comparison laws were
62% of a kernel compile and 59% of an expression compile — a flat share,
which is exactly what a constant factor looks like, and why removing it
divides the cost by 3.3 without touching the exponent. The laws whose
share *grows* are the ones to attribute next: `cg_short_after_dot_go`
(n^1.78) and `cg_hv_dispatch` (n^1.88), both in the compiler's own code
generator, are 11.6% and 7.5% of a jetted expression compile against
6.8% and 3.7% of a jetted kernel one.

## Fixed point: the law is the definition, the jet is the speed

Decimal fixed point began as eight named operations inside the evaluator:
`Fixed`, `FixedAdd` and six more, behind BPLAN's opcode 66 (D-020). That put
a numeric type the spec does not have into the one component every engine
has to agree on. No other engine could run a program that used it — reaver
answered `no primop "B" "Fixed"`, and `Plan.hs` has no BPLAN at all — so the
operations' only definition was this crate's Rust, and nothing independent
could check it.

They are laws now. `Core.Fixed` (`x0k:implementation/gallowglass/fixed-point`)
defines construction, add, subtract, multiply, divide, compare, min and max
over nats with `Reaver.BPLAN`'s ordinary arithmetic, and refuses exactly where
the primitives refused. Opcode 66 no longer knows the names (D-033). Any
engine that runs BPLAN runs the laws, and the jets below are this engine's
faster way to the same answer — the same bargain as the compiler's jets, with
the canary holding it.

Each jet reads the canonical spine `(0 sign magnitude scale)` through
`FixedPoint`, the machine chapter's decoder, and computes in `i128`. It
**declines** on anything the law would refuse: a malformed argument, a
scale mismatch, a zero divisor, an intermediate past `i128`. The law then runs
and refuses in its own words. A decline is also what a field that has not
been reduced gets. The seam hands a jet its arguments at WHNF, so a spine
whose fields are still thunks is not readable as a `FixedPoint`, and the law
answers it — slower, and the same. Values the laws build never have that
shape: `fixed_build` hands each field over already reduced.

<a name="chunk-fixed-point-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#fixed-point-jets`</sub>

```rust {#fixed-point-jets}
/// The two operands of a binary fixed-point law, when the law would accept
/// them: both canonical, one scale. `None` is every refusal the law makes
/// before it computes, so the jet declines exactly where the law refuses.
fn fixed_operands(args: &[V]) -> Option<(FixedPoint, FixedPoint)> {
    let [a, b] = args else { return None };
    let (a, b) = (FixedPoint::from_value(a)?, FixedPoint::from_value(b)?);
    (a.scale() == b.scale()).then_some((a, b))
}

/// `fixed_point sign magnitude scale`: the constructor. It refuses what
/// `FixedPoint::from_parts` refuses, so the jet asks that and declines.
fn jet_fixed_point(args: &[V]) -> Option<V> {
    let [s, m, c] = args else { return None };
    let (Val::Nat(s), Val::Nat(m), Val::Nat(c)) = (&**s, &**m, &**c) else {
        return None;
    };
    let fixed = FixedPoint::from_parts(
        u8::try_from(s.small()?).ok()?,
        u128::try_from(m.big()).ok()?,
        u32::try_from(c.small()?).ok()?,
    )?;
    Some(fixed.to_value())
}
```

The four arithmetic jets differ only in the `i128` expression, and each one
is checked where the law checks. Multiply refuses when the product of the
coefficients leaves `i128`, before the scale divides it back out; divide
refuses when the dividend scaled up does. Rust's `/` truncates toward zero,
as the laws' sign-and-magnitude quotients do:

<a name="chunk-fixed-point-arith-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#fixed-point-arith-jets`</sub>

```rust {#fixed-point-arith-jets}
/// A binary fixed-point jet: the checked coefficient operation, at the
/// operands' shared scale. `None` from `op` is a refusal of the law's.
fn fixed_binary(args: &[V], op: fn(i128, i128, i128) -> Option<i128>) -> Option<V> {
    let (a, b) = fixed_operands(args)?;
    let factor = 10_i128.checked_pow(a.scale())?;
    let coefficient = op(a.coefficient(), b.coefficient(), factor)?;
    Some(FixedPoint::new(coefficient, a.scale())?.to_value())
}

fn jet_fixed_add(args: &[V]) -> Option<V> {
    fixed_binary(args, |a, b, _| a.checked_add(b))
}

fn jet_fixed_sub(args: &[V]) -> Option<V> {
    fixed_binary(args, |a, b, _| a.checked_sub(b))
}

fn jet_fixed_mul(args: &[V]) -> Option<V> {
    fixed_binary(args, |a, b, factor| a.checked_mul(b)?.checked_div(factor))
}

fn jet_fixed_div(args: &[V]) -> Option<V> {
    fixed_binary(args, |a, b, factor| {
        if b == 0 {
            return None;
        }
        a.checked_mul(factor)?.checked_div(b)
    })
}
```

Compare answers `0`, `1` or `2`. Min and max answer one of their
arguments, and the jet hands back that argument itself, as the law's
`if … then b else a` does, rather than a copy rebuilt from its digits:

<a name="chunk-fixed-point-order-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#fixed-point-order-jets`</sub>

```rust {#fixed-point-order-jets}
/// Signed order over the shared scale: 0 less, 1 equal, 2 greater.
fn fixed_order(args: &[V]) -> Option<std::cmp::Ordering> {
    let (a, b) = fixed_operands(args)?;
    Some(a.coefficient().cmp(&b.coefficient()))
}

fn jet_fixed_cmp(args: &[V]) -> Option<V> {
    Some(nat_u(match fixed_order(args)? {
        std::cmp::Ordering::Less => 0,
        std::cmp::Ordering::Equal => 1,
        std::cmp::Ordering::Greater => 2,
    }))
}

/// `min a b` is `a` unless `a` is greater; `max a b` is `a` unless `a` is
/// less — ties keep the left argument, as the laws do.
fn jet_fixed_min(args: &[V]) -> Option<V> {
    let pick = usize::from(fixed_order(args)? == std::cmp::Ordering::Greater);
    Some(args[pick].clone())
}

fn jet_fixed_max(args: &[V]) -> Option<V> {
    let pick = usize::from(fixed_order(args)? == std::cmp::Ordering::Less);
    Some(args[pick].clone())
}
```

The table is keyed the way the compiler's is, by `#bind` name, and resolved
against a loaded `Core.Fixed` module, so each id is derived from the law
actually present. Where bodies run, the table is armed with `Core.Read`'s
(see *Armed where bodies run*, below); a conformance lane registers nothing,
and there the laws run jetless:

<a name="chunk-fixed-point-registry"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#fixed-point-registry`</sub>

```rust {#fixed-point-registry}
/// `Core.Fixed`'s jets, by the `#bind` name of the law each one replaces.
pub const FIXED_POINT_JETS: &[(&str, JetFn)] = &[
    ("Core_Fixed_fixed_point", jet_fixed_point),
    ("Core_Fixed_fixed_point_add", jet_fixed_add),
    ("Core_Fixed_fixed_point_sub", jet_fixed_sub),
    ("Core_Fixed_fixed_point_mul", jet_fixed_mul),
    ("Core_Fixed_fixed_point_div", jet_fixed_div),
    ("Core_Fixed_fixed_point_cmp", jet_fixed_cmp),
    ("Core_Fixed_fixed_point_min", jet_fixed_min),
    ("Core_Fixed_fixed_point_max", jet_fixed_max),
];

/// Register `Core.Fixed`'s jets against a loaded module, the way
/// `register_for_module` registers the compiler's.
pub fn register_fixed_point_for_module(env: &Env) -> Registered {
    register_table(env, FIXED_POINT_JETS)
}
```

## The gate

A jet is a claim that native and interpreted agree. Canary mode checks that
claim on every firing, so the gate is: run the corpus of inputs in `Canary`,
and require the fire counter to move. **Both halves matter** — a canary run
that fires zero times is green and proves nothing, which is the failure mode
this file is most likely to have.

The counter the gate reads is **per pin**, and that is not a detail. A
total is satisfied by one jet firing three times, so a table of three
jets can go green with two of them dead — the same green a registry that
never fired would fail to produce, arriving by a different route.
`jet_fire_count_for` asks the question the gate means: did *this* law's
jet fire.

Two of the tests below fire nothing on purpose. The seam normalizes a
registered law's arguments, which makes an accelerated application strict
where the law is not, and `try_jet`'s answer to that is to decline
whenever normalization fails. `lte 0 ⊥` is where the answer is checked,
because the law's zero arm returns `True` without looking at its second
argument: a ⊥ that errors and a ⊥ that loops must both come back `True`,
with the counter unmoved.

<a name="chunk-jets-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jets-gate`</sub>

```rust {#jets-gate}
#[cfg(test)]
mod gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{
        apply, clear_jets, force, jet_fire_count, jet_fire_count_for, set_jet_mode, JetMode,
    };
    use crate::seed::compute_pin_id;
    use crate::value::{app, law, pin, str_nat};
    use std::rc::Rc;

    fn compiler_env() -> Env {
        let path = crate::selfhost::source_root()
            .join("third-party")
            .join("gallowglass/compiler/dist/Compiler.plan");
        load_module(&std::fs::read_to_string(path).expect("Compiler.plan")).expect("load")
    }

    #[test]
    fn j1_every_jet_binds() {
        clear_jets();
        let env = compiler_env();
        let reg = register_for_module(&env);
        assert!(
            reg.missing.is_empty(),
            "jets did not bind: {:?} — a jet that silently fails to register turns an accelerated run into an unaccelerated one",
            reg.missing
        );
        assert_eq!(reg.bound.len(), COMPILER_JETS.len());
        clear_jets();
    }

    #[test]
    fn j2_canary_agrees_and_actually_fires() {
        clear_jets();
        let env = compiler_env();
        let reg = register_for_module(&env);
        assert!(reg.missing.is_empty());
        set_jet_mode(JetMode::Canary);

        let law = pin(env.get("Compiler_nat_byte_len").expect("bound").clone());
        // Inputs chosen to cross the interesting edges: zero, one byte, a
        // byte boundary either side, and a value with an interior zero byte
        // (0x00FF00 would end a naive loop early).
        let cases: &[BigUint] = &[
            BigUint::ZERO,
            BigUint::from(1u32),
            BigUint::from(255u32),
            BigUint::from(256u32),
            BigUint::from(0x00FF00u32),
            BigUint::from(0xFFFFFFu32),
            BigUint::from(1u32) << 64u32,
        ];
        for n in cases {
            let out = apply(law.clone(), nat_big(n.clone()))
                .and_then(force)
                .unwrap_or_else(|e| panic!("canary failed on {n}: {e}"));
            let got = match &*out {
                Val::Nat(v) => v.clone(),
                other => panic!("{n}: expected a nat, got {other:?}"),
            };
            let want = if *n == BigUint::ZERO {
                BigUint::ZERO
            } else {
                BigUint::from(n.bits().div_ceil(8))
            };
            assert_eq!(got, want, "nat_byte_len({n})");
        }

        // Without this the assertions above pass on a registry that never
        // fired, and "canary green" would mean "the interpreter is
        // self-consistent".
        assert!(
            jet_fire_count() >= cases.len() as u64,
            "canary was green but the jet fired {} times for {} cases",
            jet_fire_count(),
            cases.len()
        );
        clear_jets();
    }

    /// The comparison jets, checked where a compare is decided: the zero
    /// arms, either side of equality, across a bignat limb boundary, and
    /// the argument that is not a nat at all.
    ///
    /// Canary mode is what makes this a check rather than a restatement:
    /// every firing runs the interpreted law underneath and refuses on
    /// disagreement. The non-nat case is here because it is the one input
    /// class the jets answer by *declining*, and a decline that silently
    /// became an answer would be a wrong answer.
    #[test]
    fn j3_comparison_jets_agree_on_the_edges() {
        clear_jets();
        let env = compiler_env();
        assert!(register_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::Canary);

        let lte = pin(env.get("Compiler_lte").expect("bound").clone());
        let nat_eq = pin(env.get("Compiler_nat_eq").expect("bound").clone());
        let big = BigUint::from(1u32) << 64u32;
        let cases: &[(u32, u32)] = &[(0, 0), (0, 7), (7, 0), (7, 7), (7, 8), (8, 7), (255, 256)];

        let before = jet_fire_count();
        for (m, n) in cases {
            let got = binary(&lte, nat_u(u64::from(*m)), nat_u(u64::from(*n)));
            assert_eq!(got, BigUint::from(u32::from(m <= n)), "lte({m}, {n})");
            let got = binary(&nat_eq, nat_u(u64::from(*m)), nat_u(u64::from(*n)));
            assert_eq!(got, BigUint::from(u32::from(m == n)), "nat_eq({m}, {n})");
        }
        let fired = jet_fire_count() - before;
        assert!(
            fired >= 2 * cases.len() as u64,
            "canary was green but the comparison jets fired {fired} times"
        );

        // A bignat pair, with the canary off — 2^64 Peano levels is not a
        // reference run, it is a resource-limit error, and that is the
        // point: these jets do not only answer faster, they answer
        // comparisons the law as written cannot reach.
        set_jet_mode(JetMode::On);
        assert_eq!(
            binary(&lte, nat_big(big.clone()), nat_big(&big + 1u32)),
            BigUint::from(1u32),
            "lte(2^64, 2^64 + 1)"
        );
        assert_eq!(
            binary(&nat_eq, nat_big(big.clone()), nat_big(big.clone())),
            BigUint::from(1u32),
            "nat_eq(2^64, 2^64)"
        );

        // Not a nat: the jets decline and the interpreted law answers, so
        // the fire counter must not move.
        let held = jet_fire_count();
        let not_a_nat = pin(env.get("Compiler_MkPair").expect("bound").clone());
        let out = apply(lte.clone(), not_a_nat)
            .and_then(|f| apply(f, nat_u(3)))
            .and_then(force)
            .expect("lte on a non-nat still evaluates");
        assert!(!matches!(&*out, Val::Nat(_)), "expected the law's own answer");
        assert_eq!(jet_fire_count(), held, "a jet fired on an argument it cannot read");
        clear_jets();
    }

    /// `byte_at`, checked where a byte is found: in a word-sized string and
    /// a bignat one, either side of each word boundary, the last byte, past
    /// the end, an index no word holds, and a string that is not a nat.
    #[test]
    fn j6_byte_at_agrees_on_the_edges() {
        clear_jets();
        let env = compiler_env();
        assert!(register_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::Canary);

        let byte_at = pin(env.get("Compiler_byte_at").expect("bound").clone());
        // Bytes 1..=20, little-endian: three words, the last one partial.
        let content = (1u32..=20).rev().fold(BigUint::ZERO, |acc, b| (acc << 8u32) + b);
        let before = jet_fire_count();
        let mut asked = 0u64;
        // The last index, 2^61 - 1, is the last whose bit offset fits a word:
        // the law shifts by 2^64 - 8 and leaves 0.
        for i in [0u64, 1, 7, 8, 9, 15, 16, 19, 20, 21, 64, (1 << 61) - 1] {
            let want = if i < 20 { i + 1 } else { 0 };
            assert_eq!(binary(&byte_at, nat_big(content.clone()), nat_u(i)), BigUint::from(want), "byte_at(1..=20, {i})");
            asked += 1;
        }
        for (word, i, want) in [(0u64, 0u64, 0u64), (0xABCD, 0, 0xCD), (0xABCD, 1, 0xAB), (0xABCD, 2, 0), (u64::MAX, 7, 0xFF), (u64::MAX, 8, 0)] {
            assert_eq!(binary(&byte_at, nat_u(word), nat_u(i)), BigUint::from(want), "byte_at({word:#x}, {i})");
            asked += 1;
        }
        let fired = jet_fire_count() - before;
        assert!(fired >= asked, "canary was green but byte_at fired {fired} times for {asked} cases");

        // An index whose bit offset is past a word: the law's `Rsh` answers
        // 0 there (contract P3, D-036), and so does the jet, which the
        // canary holds to the law at each.
        set_jet_mode(JetMode::Canary);
        for idx in [nat_u(1 << 61), nat_u(u64::MAX), nat_big(BigUint::from(1u32) << 70u32)] {
            let held = jet_fire_count();
            assert_eq!(binary(&byte_at, nat_big(content.clone()), idx.clone()), BigUint::ZERO, "byte_at(1..=20, {idx:?})");
            assert!(jet_fire_count() > held, "byte_at at {idx:?} was the law's alone");
        }

        // Not a nat: the jet declines, whatever the law then answers.
        let held = jet_fire_count();
        let not_a_nat = pin(env.get("Compiler_MkPair").expect("bound").clone());
        let _ = apply(byte_at.clone(), not_a_nat).and_then(|f| apply(f, nat_u(3))).and_then(force);
        assert_eq!(jet_fire_count(), held, "a jet fired on an argument it cannot read");
        clear_jets();
    }

    /// `try_jet`'s `Err(_) => Ok(None)` is the whole safety argument for
    /// normalizing at the seam, and it is the one path the tests above
    /// never take: they decline inside the jet, on a value it cannot
    /// read, not inside the seam, on an argument that will not evaluate.
    ///
    /// `lte 0 ⊥` decides it. The law's zero arm returns `True` without
    /// ever scrutinising its second argument, so the interpreted answer
    /// exists; the seam, which is strict in both, must find ⊥ and give the
    /// law its thunk back rather than propagate the error. `Val::Hol` is
    /// the ⊥ this machine can build: `E[<>] = E[<>]` is refused rather
    /// than run, so normalizing it fails immediately.
    #[test]
    fn j4_an_argument_that_errors_declines_the_jet() {
        clear_jets();
        let env = compiler_env();
        assert!(register_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::On);

        let lte_id = jet_pin_id(&env, "Compiler_lte");
        let lte = pin(env.get("Compiler_lte").expect("bound").clone());
        let before = jet_fire_count_for(&lte_id);

        let out = apply(lte, nat_u(0))
            .and_then(|f| apply(f, Rc::new(Val::Hol)))
            .and_then(force)
            .expect("lte 0 ⊥ answers: the law's zero arm never looks at ⊥");
        assert_eq!(
            nat_of(&out),
            BigUint::from(1u32),
            "the interpreted law's True, unchanged by a jet that had to decline"
        );
        assert_eq!(
            jet_fire_count_for(&lte_id),
            before,
            "the jet answered an application one of whose arguments does not evaluate"
        );
        clear_jets();
    }

    /// The other ⊥, and the one the seam had no answer for. An argument
    /// that *errors* declines on its own; an argument that *diverges*
    /// never comes back, so the seam would hang where the law answered —
    /// a jet that turns an answer into a non-answer, which is a semantic
    /// change wearing a performance change's clothes.
    ///
    /// `JET_ARG_STEP_BUDGET` is what closes it, and this test is the
    /// budget's: without it there is no red, only a run that never ends.
    #[test]
    fn j5_an_argument_that_diverges_declines_the_jet() {
        clear_jets();
        let env = compiler_env();
        assert!(register_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::On);

        // `λ x → self x`: arity 1, body `(0 0 1)` — the self slot applied
        // to the argument slot. A tail call, so it loops in bounded space
        // instead of exhausting the work stack, which is what makes it a
        // divergence rather than one more error.
        let looping = law(
            BigUint::from(1u32),
            nat_big(str_nat("loop")),
            app(app(nat_u(0), nat_u(0)), nat_u(1)),
        );
        let bottom = app(looping, nat_u(0));

        let lte_id = jet_pin_id(&env, "Compiler_lte");
        let lte = pin(env.get("Compiler_lte").expect("bound").clone());
        let before = jet_fire_count_for(&lte_id);

        let out = apply(lte, nat_u(0))
            .and_then(|f| apply(f, bottom))
            .and_then(force)
            .expect("lte 0 ⊥ answers: the law's zero arm never looks at ⊥");
        assert_eq!(
            nat_of(&out),
            BigUint::from(1u32),
            "the interpreted law's True, unchanged by a jet that had to decline"
        );
        assert_eq!(
            jet_fire_count_for(&lte_id),
            before,
            "the jet answered an application one of whose arguments does not terminate"
        );
        clear_jets();
    }

    /// Acceleration that changes a byte is the failure this chapter exists
    /// to prevent, so the jets are held to the interpreter's own emission
    /// of a real cog rather than to a golden that would go red whenever
    /// `Compiler.gls` moves.
    ///
    /// The two kernel proofs share one process-local measurement of that
    /// immutable source. They assert byte equality and their own counters
    /// independently; the shared fixture returns observations, never a verdict.
    ///
    /// Guard ratchet: this is the linked test named by every jet in
    /// `COMPILER_JETS`. It asserts each one fired **on its own pin**,
    /// because a byte-identity check over a registry that never fires is
    /// green and proves nothing — and a check against the total is green
    /// while two of three jets are dead.
    ///
    /// Under `observability` it also holds the per-law profiler's caption
    /// honest. A row counts a law's call: building its body, reducing what
    /// the body built, and, for a jetted law, the runs its seam opens — so
    /// `law_step_counts` covers the machine and `law_steps_unattributed` is
    /// the top-level glue outside every law
    /// (`x0k:implementation/plan-vm/machine`). A change that quietly dropped
    /// a frame early again would leave the caption in `law_profile`'s output
    /// saying something false, and this is what would go red.
    /// Immutable observations from one real jetless/jetted kernel workload.
    /// Each proof checks its own claim against these results, not a cached verdict.
    ///
    /// The workload is Servitor's kernel, which only an x0k checkout holds
    /// (`x0k-checkout` in Cargo.toml).
    #[cfg(feature = "x0k-checkout")]
    struct CompilerJetMeasure {
        jetless_assembler: Vec<u8>,
        jetted_assembler: Vec<u8>,
        fired: u64,
        per_jet: Vec<(&'static str, u64)>,
        pins: usize,
        seeds: u64,
        #[cfg(feature = "observability")]
        law_profile: ((u64, u64), (u64, u64)),
    }

    #[cfg(feature = "x0k-checkout")]
    fn compiler_jet_measure() -> &'static CompilerJetMeasure {
        static MEASURE: std::sync::OnceLock<CompilerJetMeasure> = std::sync::OnceLock::new();
        MEASURE.get_or_init(|| {
            let source = std::fs::read_to_string(cog("servitor/kernel/kernel.gls")).expect("kernel");
            clear_jets();
            let env = compiler_env();
            #[cfg(feature = "observability")]
            crate::eval::reset_law_steps();
            let jetless = crate::selfhost::compile_module(&env, &source, "Servitor.Kernel")
                .expect("jetless kernel compile");
            #[cfg(feature = "observability")]
            let jetless_profile = law_profile_totals();

            clear_jets();
            let env = compiler_env();
            assert!(register_for_module(&env).missing.is_empty());
            set_jet_mode(JetMode::On);
            let pins = distinct_pins(&env);
            let before = jet_fire_count();
            crate::seed::reset_save_seed_calls();
            #[cfg(feature = "observability")]
            crate::eval::reset_law_steps();
            let jetted = crate::selfhost::compile_module(&env, &source, "Servitor.Kernel")
                .expect("jetted kernel compile");
            // Read thread-local workload counters before deriving diagnostic
            // pin ids or clearing the registry.
            let seeds = crate::seed::save_seed_calls();
            let fired = jet_fire_count() - before;
            #[cfg(feature = "observability")]
            let jetted_profile = law_profile_totals();
            let per_jet = jet_pin_ids(&env).into_iter()
                .map(|(name, id)| (name, jet_fire_count_for(&id))).collect();
            clear_jets();
            CompilerJetMeasure {
                jetless_assembler: jetless.assembler,
                jetted_assembler: jetted.assembler,
                fired, per_jet, pins, seeds,
                #[cfg(feature = "observability")]
                law_profile: (jetless_profile, jetted_profile),
            }
        })
    }

    #[cfg(feature = "x0k-checkout")]
    #[test]
    fn jets_emit_the_same_bytes_as_the_interpreter() {
        let measured = compiler_jet_measure();
        assert_eq!(
            measured.jetted_assembler, measured.jetless_assembler,
            "the accelerated compile emitted different assembler than the interpreted one"
        );
        for (name, fires) in &measured.per_jet {
            assert!(
                *fires > 0,
                "{name} never fired in the jetted compile ({} fires in all, by jet: {:?})",
                measured.fired, measured.per_jet,
            );
        }

        #[cfg(feature = "observability")]
        {
            let ((jetless_loose, jetless_rows), (jetted_loose, jetted_rows)) = measured.law_profile;
            assert!(
                jetted_loose * 100 < jetted_rows && jetless_loose * 100 < jetless_rows,
                "rows {jetless_rows}/{jetted_rows} against unattributed \
                 {jetless_loose}/{jetted_loose} (jetless/jetted): a percent or more of the \
                 machine is charged to no law, so the rows no longer say where a compile \
                 spends itself"
            );
        }
    }

    /// Apply a two-argument pinned law and read its nat answer.
    fn binary(law: &V, m: V, n: V) -> BigUint {
        let out = apply(law.clone(), m)
            .and_then(|f| apply(f, n))
            .and_then(force)
            .expect("comparison law evaluates");
        nat_of(&out)
    }

    /// A value that has to be a nat.
    fn nat_of(v: &V) -> BigUint {
        match &**v {
            Val::Nat(n) => n.to_biguint(),
            other => panic!("expected a nat, got {other:?}"),
        }
    }

    /// The pin id one jet registers under — `register_for_module`'s own
    /// derivation, re-run so a test can ask the fire counter about a
    /// single law.
    fn jet_pin_id(env: &Env, name: &str) -> String {
        let law = env
            .get(name)
            .unwrap_or_else(|| panic!("{name} is bound in the compiler module"));
        compute_pin_id(&pin(law.clone())).expect("pin id")
    }

    /// The profiler's two halves for the window just measured: steps
    /// charged to no law, and steps summed over every row.
    #[cfg(feature = "observability")]
    fn law_profile_totals() -> (u64, u64) {
        let rows = crate::eval::law_step_counts()
            .iter()
            .map(|(_, steps, _)| steps)
            .sum();
        (crate::eval::law_steps_unattributed(), rows)
    }

    /// Every jet's pin id, paired with the `#bind` name it came from.
    #[cfg(feature = "x0k-checkout")]
    fn jet_pin_ids(env: &Env) -> Vec<(&'static str, String)> {
        COMPILER_JETS
            .iter()
            .map(|(name, _)| (*name, jet_pin_id(env, name)))
            .collect()
    }

    /// A cog source, by its path under the repo root.
    #[cfg(feature = "x0k-checkout")]
    fn cog(relative: &str) -> std::path::PathBuf {
        crate::selfhost::source_root()
            .join("substrate/cells")
            .join(relative)
    }

    /// Registry lookup uses cached content identity. Across the real kernel
    /// workload, serializing pin identity is bounded by distinct pin nodes,
    /// not by the number of saturated law applications. The paired emission
    /// proof shares this same measured compile; each test keeps its own
    /// byte-equality and non-vacuity assertions.
    #[cfg(feature = "x0k-checkout")]
    #[test]
    fn jets_pin_id_is_computed_once_per_pin_node() {
        let measured = compiler_jet_measure();
        assert_eq!(
            measured.jetted_assembler, measured.jetless_assembler,
            "the accelerated compile emitted different assembler than the interpreted one"
        );
        assert!(
            measured.fired > 0,
            "the jetted compile fired no jet, so the bound below proves nothing"
        );
        assert!(
            measured.seeds <= measured.pins as u64,
            "save_seed ran {} times against {} distinct pins in the compiler: \
             the pin id is being derived per application, not per pin node",
            measured.seeds, measured.pins,
        );
    }

    /// Pin nodes reachable from a loaded module, counted by identity — the
    /// ceiling on how many times a correct implementation serializes.
    #[cfg(feature = "x0k-checkout")]
    fn distinct_pins(env: &Env) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut pins = std::collections::HashSet::new();
        let mut stack: Vec<V> = env.values().cloned().collect();
        while let Some(v) = stack.pop() {
            if !seen.insert(std::rc::Rc::as_ptr(&v)) {
                continue;
            }
            match &*v {
                Val::Pin { inner, .. } => {
                    pins.insert(std::rc::Rc::as_ptr(&v));
                    stack.push(inner.clone());
                }
                Val::App(f, x) => {
                    stack.push(f.clone());
                    stack.push(x.clone());
                }
                Val::Law { name, body, .. } => {
                    stack.push(name.clone());
                    stack.push(body.clone());
                }
                _ => {}
            }
        }
        pins.len()
    }
}
```

## The fixed-point gate

The laws took over the four clauses the evaluator's contract used to state
about the primitives (F1–F4, now retired from `contract.md`), and these tests
hold the laws to them — in canary mode, so every firing also runs the law and
refuses on any disagreement. The module is compiled here from the tangled
`Core.Fixed` source by the self-hosted compiler, so a change to either the
source or the compiler is measured against the jets the next time this runs.

- **F1, the value.** `(0 sign magnitude scale)`, an `i128` coefficient,
  scale at most 38, no negative zero. The constructor refuses the rest.
- **F2, one scale.** Binary operations need equal scales and keep them;
  multiply and divide truncate toward zero.
- **F3, refusal.** Scale mismatch, a zero divisor, malformed data, invalid
  construction and an `i128` intermediate overflow all refuse. Nothing
  saturates or wraps. On each of them the jet declines and the law refuses.
- **F4, bytes.** The same derivation gives the same canonical bytes on every
  run and on every thread.

<a name="chunk-fixed-point-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#fixed-point-gate`</sub>

```rust {#fixed-point-gate}
#[cfg(test)]
mod fixed_point_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::codec::canonical_data_bytes;
    use crate::eval::{apply, clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::seed::compute_pin_id;
    use crate::value::{app, pin, FixedPoint};

    /// `Core.Fixed`, compiled from its tangled source by the self-hosted
    /// compiler, as Plan Assembler text: text crosses threads, a loaded
    /// module does not.
    fn fixed_assembler() -> String {
        let root = crate::selfhost::source_root()
            .to_path_buf();
        let source = std::fs::read_to_string(
            root.join("substrate/crates/platform/gls/core/fixed.gls"),
        )
        .expect("Core.Fixed source");
        let compiler = load_module(
            &std::fs::read_to_string(
                root.join("third-party/gallowglass/compiler/dist/Compiler.plan"),
            )
            .expect("Compiler.plan"),
        )
        .expect("the compiler loads");
        let compiled = crate::selfhost::compile_module(&compiler, &source, "Core.Fixed")
            .expect("Core.Fixed compiles");
        String::from_utf8(compiled.assembler).expect("assembler is text")
    }

    thread_local! {
        static ASSEMBLER: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
    }

    /// The loaded module, compiled once per thread.
    fn fixed_env() -> Env {
        ASSEMBLER.with(|text| load_module(text.get_or_init(fixed_assembler)))
            .expect("Core.Fixed loads")
    }

    fn law(env: &Env, name: &str) -> V {
        pin(env
            .get(&format!("Core_Fixed_{name}"))
            .unwrap_or_else(|| panic!("Core.Fixed binds {name}"))
            .clone())
    }

    fn call(env: &Env, name: &str, args: &[V]) -> Result<V, crate::eval::EvalError> {
        let mut out = law(env, name);
        for arg in args {
            out = apply(out, arg.clone())?;
        }
        force(out)
    }

    fn fx(coefficient: i128, scale: u32) -> V {
        FixedPoint::new(coefficient, scale).expect("a valid literal").to_value()
    }

    fn read(value: Result<V, crate::eval::EvalError>) -> FixedPoint {
        let value = value.expect("the law answers");
        FixedPoint::from_value(&value).expect("the answer is canonical fixed-point data")
    }

    fn fires(env: &Env, name: &str) -> u64 {
        let law = env.get(&format!("Core_Fixed_{name}")).expect("bound");
        jet_fire_count_for(&compute_pin_id(&pin(law.clone())).expect("pin id"))
    }

    #[test]
    fn fx1_every_fixed_point_jet_binds() {
        clear_jets();
        let reg = register_fixed_point_for_module(&fixed_env());
        assert!(reg.missing.is_empty(), "jets did not bind: {:?}", reg.missing);
        assert_eq!(reg.bound.len(), FIXED_POINT_JETS.len());
        clear_jets();
    }

    /// F1 and F2, under the canary, with every jet required to fire on its
    /// own pin: a green run over a registry that never fired proves nothing.
    #[test]
    fn fx2_the_laws_and_their_jets_agree_on_arithmetic_and_order() {
        clear_jets();
        let env = fixed_env();
        assert!(register_fixed_point_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::Canary);

        let (six, four, five) = (fx(600_000_000, 9), fx(400_000_000, 9), fx(500_000_000, 9));
        let at = |c| FixedPoint::new(c, 9).unwrap();
        assert_eq!(read(call(&env, "fixed_point_add", &[six.clone(), four.clone()])), at(1_000_000_000));
        assert_eq!(read(call(&env, "fixed_point_sub", &[four.clone(), six.clone()])), at(-200_000_000));
        assert_eq!(read(call(&env, "fixed_point_mul", &[six.clone(), five.clone()])), at(300_000_000));
        assert_eq!(read(call(&env, "fixed_point_div", &[six.clone(), five.clone()])), at(1_200_000_000));
        let cmp = call(&env, "fixed_point_cmp", &[four.clone(), six.clone()]).unwrap();
        assert_eq!(crate::value::get_nat(&cmp), BigUint::ZERO);
        assert_eq!(read(call(&env, "fixed_point_min", &[six.clone(), four.clone()])), at(400_000_000));
        assert_eq!(read(call(&env, "fixed_point_max", &[six.clone(), four.clone()])), at(600_000_000));

        // Signs, truncation toward zero, and the i128 edges.
        let at0 = |c| FixedPoint::new(c, 0).unwrap();
        assert_eq!(read(call(&env, "fixed_point_mul", &[fx(-7, 1), fx(3, 1)])), FixedPoint::new(-2, 1).unwrap());
        assert_eq!(read(call(&env, "fixed_point_div", &[fx(-7, 0), fx(2, 0)])), at0(-3));
        assert_eq!(read(call(&env, "fixed_point_sub", &[fx(3, 0), fx(3, 0)])), at0(0));
        assert_eq!(read(call(&env, "fixed_point_add", &[fx(i128::MIN + 1, 0), fx(-1, 0)])), at0(i128::MIN));
        assert_eq!(read(call(&env, "fixed_point_add", &[fx(i128::MAX - 1, 0), fx(1, 0)])), at0(i128::MAX));
        let min = call(&env, "fixed_point", &[nat_u(1), nat_big(BigUint::from(1u32) << 127u32), nat_u(0)]);
        assert_eq!(read(min), at0(i128::MIN));

        // Intervals are pairs: the overlap of [0.4, 0.6] and [0.55, 0.8].
        let low = read(call(&env, "fixed_point_max", &[four, fx(550_000_000, 9)]));
        let high = read(call(&env, "fixed_point_min", &[six, fx(800_000_000, 9)]));
        assert!(low <= high, "[lo, hi] pairs compose as intervals");

        for (name, _) in FIXED_POINT_JETS {
            let short = name.trim_start_matches("Core_Fixed_");
            assert!(fires(&env, short) > 0, "{name} never fired under the canary");
        }
        clear_jets();
    }

    /// F3: every refusal is the law's. The jet declines — its fire counter
    /// does not move — and the law refuses.
    #[test]
    fn fx3_refusals_are_the_laws_and_the_jets_decline_them() {
        clear_jets();
        let env = fixed_env();
        assert!(register_fixed_point_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::Canary);

        let max = fx(i128::MAX, 0);
        let min = fx(i128::MIN, 0);
        let refused: &[(&str, Vec<V>)] = &[
            ("fixed_point_add", vec![max.clone(), fx(1, 0)]),
            ("fixed_point_mul", vec![max.clone(), fx(2, 0)]),
            ("fixed_point_sub", vec![min.clone(), fx(1, 0)]),
            ("fixed_point_div", vec![min, fx(-1, 0)]),
            ("fixed_point_add", vec![fx(10, 1), fx(100, 2)]),
            ("fixed_point_div", vec![fx(10, 1), fx(0, 1)]),
            ("fixed_point_cmp", vec![fx(1, 0), nat_u(7)]),
            ("fixed_point_min", vec![fx(1, 0), fx(1, 3)]),
            ("fixed_point", vec![nat_u(0), nat_u(1), nat_u(39)]),
            ("fixed_point", vec![nat_u(1), nat_u(0), nat_u(9)]),
            ("fixed_point", vec![nat_u(2), nat_u(1), nat_u(0)]),
            ("fixed_point", vec![nat_u(0), nat_big(BigUint::from(1u32) << 127u32), nat_u(0)]),
        ];
        for (name, args) in refused {
            let before = fires(&env, name);
            assert!(call(&env, name, args).is_err(), "{name} {args:?} should refuse");
            assert_eq!(fires(&env, name), before, "{name}'s jet answered what its law refuses");
        }
        // A non-canonical operand the law refuses: negative zero, built by hand.
        let negative_zero = app(app(app(nat_u(0), nat_u(1)), nat_u(0)), nat_u(0));
        assert!(call(&env, "fixed_point_add", &[negative_zero, fx(1, 0)]).is_err());
        clear_jets();
    }

    /// The one derivation F4 is stated over: a point and a width, and the
    /// interval around the point, as canonical bytes. Jetted, so the
    /// thread's own registry answers.
    fn derivation_bytes() -> Vec<u8> {
        let env = fixed_env();
        clear_jets();
        assert!(register_fixed_point_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::On);
        let point = call(&env, "fixed_point_mul", &[fx(800_000_000, 9), fx(750_000_000, 9)]).unwrap();
        let width = fx(50_000_000, 9);
        let low = call(&env, "fixed_point_sub", &[point.clone(), width.clone()]).unwrap();
        let high = call(&env, "fixed_point_add", &[point.clone(), width]).unwrap();
        clear_jets();
        canonical_data_bytes(&app(app(app(nat_u(9), point), low), high)).unwrap()
    }

    /// F4, and the laws' bytes against the jets' bytes: the jetless run is
    /// the reference.
    #[test]
    fn fx4_bytes_do_not_depend_on_runs_threads_or_jets() {
        let env = fixed_env();
        clear_jets();
        let point = call(&env, "fixed_point_mul", &[fx(800_000_000, 9), fx(750_000_000, 9)]).unwrap();
        let width = fx(50_000_000, 9);
        let low = call(&env, "fixed_point_sub", &[point.clone(), width.clone()]).unwrap();
        let high = call(&env, "fixed_point_add", &[point.clone(), width]).unwrap();
        let jetless = canonical_data_bytes(&app(app(app(nat_u(9), point), low), high)).unwrap();

        let expected = derivation_bytes();
        assert_eq!(expected, jetless, "the jets changed the derivation's bytes");
        for _ in 0..8 {
            assert_eq!(derivation_bytes(), expected);
        }
        ASSEMBLER.with(|text| {
            let text = text.get_or_init(fixed_assembler).clone();
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    let text = text.clone();
                    std::thread::spawn(move || {
                        ASSEMBLER.with(|mine| mine.set(text).expect("a fresh thread"));
                        derivation_bytes()
                    })
                })
                .collect();
            for worker in workers {
                assert_eq!(worker.join().expect("the worker did not panic"), expected);
            }
        });
    }
}
```

## The reader: `Core.Read`'s JSON and marker jets

`Core.Read` (`x0k:implementation/gallowglass/corpus-prelude-reader`) reads a
model's reply in Gallowglass: a JSON value, the payload after a marker line,
and the last JSON object in a fenced or prose-wrapped reply. Its definition
is the specification of what a body may read, and interpreted it is too slow
to run on a real reply. It reads a byte by shifting the whole text's content
nat, so a read is quadratic in the reply's length. Measured on arca with the
evaluator of 777afdd8 and no jets (load 25–40):

| Input | Bytes | Interpreted | Jetted |
|---|---|---|---|
| a 20-campaign survey, `marker_payload` for its marker line | 15,310 | 2.44–2.72 s, 60.3 M steps | 0.84 ms, 23 steps |
| that survey's payload, `json_read` | 13,590 | 3.62 s, 73.9 M steps | 13–17 ms, 13 k steps |
| a judge report ending in a fenced verdict, `json_last_object` | 4,059 | 0.20–0.30 s, 11.4 M steps | 7.5 ms, 1.8 k steps |
| a 1 MiB JSON document, `json_read` | 1,048,685 | killed by the kernel's OOM killer at 98 GB resident | 98–129 ms |

The jetted times include forcing the answer to data. The interpreted 1 MiB
read is not merely slow: each byte it reads is a shift of the whole content
nat, and the segment's sharing table keeps the shifted copies, so it grew
until the machine ran out of memory. Peak resident size, in a process whose
loaded module set alone is 35 MB: the survey marker 1.29 GB interpreted and
36 MB jetted, its payload 1.59 GB and 36 MB, the judge report 84 MB and
36 MB, the 1 MiB document 74 MB jetted. The seam adds nothing here: it
normalizes a jet's arguments into the segment's sharing table, and a text
argument is already data, so no argument is remembered.

Three laws carry the reading, and each gets a jet. `json_read_from` is the
parser; `json_read` is `json_read_from src 0`, so its jet fires inside it.
`marker_payload` is the line scan. `json_last_object` is the unfencing plus
the backward scan for the last `{` a value parses from to the end. Each jet
is a transliteration of its law's rules, not a JSON library: a library's
refusals and positions are its own, and the answer this jet gives must be
the value the law builds, refusal position included. So it reads what the
law reads — a leading zero is accepted (`007` is 7), a number with a
fraction or an exponent is kept as its source bytes (`NfNumber`), a raw
byte of 128 or more is copied without UTF-8 validation, a repeated key
keeps only its last copy, at that copy's place, and a trim removes the
UTF-8 Unicode blanks the law's `rd_blank_width` names — and it refuses
where the law refuses. That means a value nested past depth 63, a `.` or
an exponent with no digit after it (where the digit was owed), a control
byte or the end of the text inside a string,
an unknown escape, a `\u` that is not four hex digits, a lone low surrogate,
a high surrogate without its low half, and anything but whitespace after the
value.

A text is `(len content)`, and the jet reads its first `len` bytes, zero
where the content nat is shorter. It declines, leaving the law to answer, on
anything that is not a text, on a text whose content nat has more bytes than
its length (only the law says what such a value reads as), and on a start
position that does not fit a machine word.

<a name="chunk-reader-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#reader-jets`</sub>

```rust {#reader-jets}
/// A text argument as its bytes: `(len content)`, the content zero-extended
/// to `len`. `None` for anything else, and for a content nat longer than
/// its length.
fn reader_text(value: &V) -> Option<Vec<u8>> {
    let Val::App(len, content) = &**value else { return None };
    let (Val::Nat(len), Val::Nat(content)) = (&**len, &**content) else { return None };
    let len = len.to_usize()?;
    let mut bytes = content.to_bytes_le();
    if bytes == [0] {
        bytes.clear();
    }
    if bytes.len() > len {
        return None;
    }
    bytes.resize(len, 0);
    Some(bytes)
}

fn reader_text_value(bytes: &[u8]) -> V {
    app(nat_u(bytes.len() as u64), nat_big(BigUint::from_bytes_le(bytes)))
}

fn reader_ctor(tag: u64, fields: Vec<V>) -> V {
    fields.into_iter().fold(nat_u(tag), app)
}

/// The byte at `pos`, or 256 past the end — `rd_at`.
struct Reading<'a> {
    src: &'a [u8],
}

enum ReadStep {
    At(V, usize),
    Failed(usize),
}

impl Reading<'_> {
    fn at(&self, pos: usize) -> u16 {
        self.src.get(pos).map_or(256, |&b| u16::from(b))
    }

    fn word(&self, pos: usize, word: &[u8]) -> bool {
        self.src.get(pos..pos.saturating_add(word.len())) == Some(word)
    }

    fn skip(&self, mut pos: usize) -> usize {
        while matches!(self.at(pos), 32 | 10 | 13 | 9) {
            pos += 1;
        }
        pos
    }

    fn value(&self, start: usize, depth: usize) -> ReadStep {
        let pos = self.skip(start);
        if depth > 63 {
            return ReadStep::Failed(pos);
        }
        match self.at(pos) {
            123 => self.object(pos + 1, depth),
            91 => self.array(pos + 1, depth),
            34 => match self.string(pos + 1) {
                Ok((text, next)) => ReadStep::At(reader_ctor(1, vec![reader_text_value(&text)]), next),
                Err(at) => ReadStep::Failed(at),
            },
            116 => self.literal(pos, b"true", reader_ctor(5, vec![nat_u(1)])),
            102 => self.literal(pos, b"false", reader_ctor(5, vec![nat_u(0)])),
            110 => self.literal(pos, b"null", nat_u(0)),
            45 => self.number(pos, pos + 1),
            _ => self.number(pos, pos),
        }
    }

    /// `rd_number`: `start` is the number's first byte (its `-`), `digits`
    /// its first digit. An integer is `NfNat`/`NfNegative`; with a `.`, `e`
    /// or `E` after the digits it is `NfNumber` over its source bytes.
    fn number(&self, start: usize, digits: usize) -> ReadStep {
        let end = self.digit_end(digits);
        if end == digits {
            return ReadStep::Failed(digits);
        }
        if !matches!(self.at(end), 46 | 101 | 69) {
            let Some(value) = BigUint::parse_bytes(&self.src[digits..end], 10) else {
                return ReadStep::Failed(end);
            };
            let datum = if start == digits {
                reader_ctor(2, vec![nat_big(value)])
            } else if value == BigUint::ZERO {
                reader_ctor(2, vec![nat_u(0)])
            } else {
                reader_ctor(6, vec![nat_big(value)])
            };
            return ReadStep::At(datum, end);
        }
        let mut end = end;
        if self.at(end) == 46 {
            let owed = end + 1;
            end = self.digit_end(owed);
            if end == owed {
                return ReadStep::Failed(owed);
            }
        }
        if matches!(self.at(end), 101 | 69) {
            let owed = if matches!(self.at(end + 1), 43 | 45) { end + 2 } else { end + 1 };
            end = self.digit_end(owed);
            if end == owed {
                return ReadStep::Failed(owed);
            }
        }
        ReadStep::At(reader_ctor(7, vec![reader_text_value(&self.src[start..end])]), end)
    }

    fn digit_end(&self, mut pos: usize) -> usize {
        while matches!(self.at(pos), 48..=57) {
            pos += 1;
        }
        pos
    }

    fn literal(&self, pos: usize, word: &[u8], value: V) -> ReadStep {
        if self.word(pos, word) {
            ReadStep::At(value, pos + word.len())
        } else {
            ReadStep::Failed(pos)
        }
    }

    fn hex4(&self, pos: usize) -> u32 {
        let mut code = 0u32;
        for offset in 0..4 {
            let digit = match self.at(pos + offset) {
                b @ 48..=57 => b - 48,
                b @ 65..=70 => b - 55,
                b @ 97..=102 => b - 87,
                _ => return 0x11_0000,
            };
            code = code * 16 + u32::from(digit);
        }
        code
    }

    fn put_utf8(buf: &mut Vec<u8>, code: u32) {
        let tail = |shift: u32| (128 + (code >> shift) % 64) as u8;
        if code < 128 {
            buf.push(code as u8);
        } else if code < 2048 {
            buf.extend([(192 + code / 64) as u8, tail(0)]);
        } else if code < 65536 {
            buf.extend([(224 + code / 4096) as u8, tail(6), tail(0)]);
        } else {
            buf.extend([(240 + code / 262_144) as u8, tail(12), tail(6), tail(0)]);
        }
    }

    /// `rd_string_go` from the byte after the opening quote: the text and
    /// the position after the closing quote, or where it failed.
    fn string(&self, mut pos: usize) -> Result<(Vec<u8>, usize), usize> {
        let mut buf = Vec::new();
        loop {
            match self.at(pos) {
                34 => return Ok((buf, pos + 1)),
                92 => {
                    pos += 1;
                    let escaped = match self.at(pos) {
                        117 => {
                            let first = pos + 1;
                            let code = self.hex4(first);
                            if code == 0x11_0000 || (0xDC00..0xE000).contains(&code) {
                                return Err(first);
                            }
                            if (0xD800..0xDC00).contains(&code) {
                                let low_at = first + 4;
                                if !self.word(low_at, b"\\u") {
                                    return Err(low_at);
                                }
                                let low = self.hex4(low_at + 2);
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(low_at);
                                }
                                Self::put_utf8(&mut buf, 65536 + (code - 0xD800) * 1024 + (low - 0xDC00));
                                pos = low_at + 6;
                            } else {
                                Self::put_utf8(&mut buf, code);
                                pos = first + 4;
                            }
                            continue;
                        }
                        34 => 34,
                        92 => 92,
                        47 => 47,
                        98 => 8,
                        102 => 12,
                        110 => 10,
                        114 => 13,
                        116 => 9,
                        _ => return Err(pos),
                    };
                    buf.push(escaped);
                    pos += 1;
                }
                byte if byte < 32 || byte == 256 => return Err(pos),
                byte => {
                    buf.push(byte as u8);
                    pos += 1;
                }
            }
        }
    }

    fn array(&self, start: usize, depth: usize) -> ReadStep {
        let open = self.skip(start);
        if self.at(open) == 93 {
            return ReadStep::At(reader_ctor(3, vec![nat_u(0)]), open + 1);
        }
        let mut items = Vec::new();
        let mut pos = start;
        loop {
            match self.value(pos, depth + 1) {
                ReadStep::Failed(at) => return ReadStep::Failed(at),
                ReadStep::At(item, next) => {
                    items.push(item);
                    let sep = self.skip(next);
                    match self.at(sep) {
                        44 => pos = sep + 1,
                        93 => {
                            let list = items
                                .into_iter()
                                .rev()
                                .fold(nat_u(0), |rest, item| reader_ctor(1, vec![item, rest]));
                            return ReadStep::At(reader_ctor(3, vec![list]), sep + 1);
                        }
                        _ => return ReadStep::Failed(sep),
                    }
                }
            }
        }
    }

    fn object(&self, start: usize, depth: usize) -> ReadStep {
        let mut pos = self.skip(start);
        if self.at(pos) == 125 {
            return ReadStep::At(reader_ctor(4, vec![nat_u(0)]), pos + 1);
        }
        let mut fields = Vec::new();
        loop {
            if self.at(pos) != 34 {
                return ReadStep::Failed(pos);
            }
            let (key, next) = match self.string(pos + 1) {
                Ok(key) => key,
                Err(at) => return ReadStep::Failed(at),
            };
            let colon = self.skip(next);
            if self.at(colon) != 58 {
                return ReadStep::Failed(colon);
            }
            let (value, next) = match self.value(colon + 1, depth + 1) {
                ReadStep::At(value, next) => (value, next),
                failed => return failed,
            };
            fields.push((key, value));
            let sep = self.skip(next);
            match self.at(sep) {
                44 => pos = self.skip(sep + 1),
                125 => {
                    // `rd_last_fields`: a key's last copy wins, at its place.
                    let mut kept = std::collections::HashSet::new();
                    let fields = fields
                        .into_iter()
                        .rev()
                        .filter(|(key, _)| kept.insert(key.clone()))
                        .fold(nat_u(0), |rest, (key, value)| {
                            let field = reader_ctor(0, vec![reader_text_value(&key), value]);
                            reader_ctor(1, vec![field, rest])
                        });
                    return ReadStep::At(reader_ctor(4, vec![fields]), sep + 1);
                }
                _ => return ReadStep::Failed(sep),
            }
        }
    }

    /// `json_read_from`: `JsonRead value` when a value starts at `pos` and
    /// only whitespace follows it, otherwise `JsonRefused` where reading
    /// stopped.
    fn json_from(&self, pos: usize) -> V {
        match self.value(pos, 0) {
            ReadStep::At(value, next) => {
                let end = self.skip(next);
                if end == self.src.len() {
                    reader_ctor(0, vec![value])
                } else {
                    reader_ctor(1, vec![nat_u(end as u64)])
                }
            }
            ReadStep::Failed(at) => reader_ctor(1, vec![nat_u(at as u64)]),
        }
    }
}

/// `rd_blank_width`: the bytes the blank at `pos` is written in, 0 when
/// none starts there — an ASCII blank, or a Unicode `White_Space` code point
/// in UTF-8.
fn reader_blank_width(src: &[u8], pos: usize) -> usize {
    let at = |offset: usize| src.get(pos + offset).copied();
    match (at(0), at(1), at(2)) {
        (Some(32 | 10 | 13 | 9 | 11 | 12), _, _) => 1,
        (Some(0xC2), Some(0x85 | 0xA0), _) => 2,
        (Some(0xE1), Some(0x9A), Some(0x80))
        | (Some(0xE2), Some(0x80), Some(0x80..=0x8A | 0xA8 | 0xA9 | 0xAF))
        | (Some(0xE2), Some(0x81), Some(0x9F))
        | (Some(0xE3), Some(0x80), Some(0x80)) => 3,
        _ => 0,
    }
}

/// `rd_trimmed` over the whole slice: without its leading and trailing
/// blanks. A blank is trimmed only whole, inside the slice.
fn reader_trim(src: &[u8]) -> &[u8] {
    let mut start = 0;
    loop {
        let width = reader_blank_width(src, start);
        if width == 0 || start + width > src.len() {
            break;
        }
        start += width;
    }
    let mut end = src.len();
    while start < end {
        let width = if reader_blank_width(src, end - 1) == 1 {
            1
        } else if end >= start + 2 && reader_blank_width(src, end - 2) == 2 {
            2
        } else if end >= start + 3 && reader_blank_width(src, end - 3) == 3 {
            3
        } else {
            0
        };
        if width == 0 {
            break;
        }
        end -= width;
    }
    &src[start..end]
}

/// `rd_trim_start` within a line: where its first non-blank byte is.
fn reader_trim_start(line: &[u8]) -> usize {
    line.len() - reader_trim_head(line).len()
}

fn reader_trim_head(line: &[u8]) -> &[u8] {
    let mut start = 0;
    loop {
        let width = reader_blank_width(line, start);
        if width == 0 || start + width > line.len() {
            return &line[start..];
        }
        start += width;
    }
}

/// `json_read_from src pos`.
fn jet_json_read_from(args: &[V]) -> Option<V> {
    let [src, pos] = args else { return None };
    let src = reader_text(src)?;
    let Val::Nat(pos) = &**pos else { return None };
    let pos = pos.to_usize()?;
    Some(Reading { src: &src }.json_from(pos))
}

/// `marker_payload src marker`: the trimmed rest of the last line whose
/// blank-trimmed start is the marker, as `Marked`, or `Unmarked`.
fn jet_marker_payload(args: &[V]) -> Option<V> {
    let [src, marker] = args else { return None };
    let (src, marker) = (reader_text(src)?, reader_text(marker)?);
    let mut found = None;
    let mut pos = 0usize;
    while pos <= src.len() {
        let end = src[pos..].iter().position(|&b| b == 10).map_or(src.len(), |at| pos + at);
        let line = &src[pos..end];
        let start = reader_trim_start(line);
        if line[start..].starts_with(&marker) {
            found = Some(reader_trim(&line[start + marker.len()..]).to_vec());
        }
        pos = end + 1;
    }
    Some(match found {
        Some(payload) => reader_ctor(1, vec![reader_text_value(&payload)]),
        None => nat_u(0),
    })
}

/// A scan's byte and bounds, as the laws take them. A byte past 255 matches
/// the law's reading past the end of the text (`rd_at` answers 256 there),
/// which only the law knows how to walk, so the jet declines it.
fn scan_args(args: &[V]) -> Option<(u8, Vec<u8>, usize, usize)> {
    let [byte, src, pos, stop] = args else { return None };
    let small = |value: &V| match &**value { Val::Nat(n) => n.to_usize(), _ => None };
    Some((u8::try_from(small(byte)?).ok()?, reader_text(src)?, small(pos)?, small(stop)?))
}

/// `rd_find byte src pos stop`: the first `byte` in `[pos, stop)`, or `stop`.
fn jet_rd_find(args: &[V]) -> Option<V> {
    let (byte, src, pos, stop) = scan_args(args)?;
    let end = stop.min(src.len());
    let found = (pos < end).then(|| src[pos..end].iter().position(|&b| b == byte).map(|at| pos + at)).flatten();
    Some(nat_u(found.unwrap_or(stop) as u64))
}

/// `rd_find_back byte src pos stop`: just past the last `byte` in
/// `[pos, stop)`, or `pos`.
fn jet_rd_find_back(args: &[V]) -> Option<V> {
    let (byte, src, pos, stop) = scan_args(args)?;
    let end = stop.min(src.len());
    let found = (pos < end).then(|| src[pos..end].iter().rposition(|&b| b == byte).map(|at| pos + at + 1)).flatten();
    Some(nat_u(found.unwrap_or(pos) as u64))
}

/// `json_last_object src`: unfence the reply, then read from the last `{`
/// a value parses from to the end; with none, read the whole reply.
fn jet_json_last_object(args: &[V]) -> Option<V> {
    let [src] = args else { return None };
    let src = reader_text(src)?;
    let mut text = reader_trim(&src);
    while text.starts_with(b"```json") {
        text = &text[7..];
    }
    while text.starts_with(b"```") {
        text = &text[3..];
    }
    while text.ends_with(b"```") {
        text = &text[..text.len() - 3];
    }
    let text = reader_trim(text);
    let reading = Reading { src: text };
    for open in (0..text.len()).rev().filter(|&at| text[at] == 123) {
        let read = reading.json_from(open);
        if matches!(&*read, Val::App(tag, _) if matches!(&**tag, Val::Nat(n) if *n == BigUint::ZERO)) {
            return Some(read);
        }
    }
    Some(reading.json_from(0))
}

/// `Core.Read`'s jets, by the `#bind` name of the law each one replaces.
pub const READER_JETS: &[(&str, JetFn)] = &[
    ("Core_Read_json_read_from", jet_json_read_from),
    ("Core_Read_marker_payload", jet_marker_payload),
    ("Core_Read_rd_find", jet_rd_find),
    ("Core_Read_rd_find_back", jet_rd_find_back),
    ("Core_Read_json_last_object", jet_json_last_object),
];

/// Register `Core.Read`'s jets against a loaded module set that holds it.
pub fn register_reader_for_module(env: &Env) -> Registered {
    register_table(env, READER_JETS)
}
```

The gate compiles `Core.Read` from its tangled source with the modules it
uses and reads every input twice: once with jets off, by the law, and once
with them on, each jet required to fire on its own pin. The two answers are
compared as data, after the codec has forced them. Canary mode cannot make
this comparison: it compares the jet's value with the law's weak-head form,
and the law's answer is a constructor over fields not yet reduced, so a
canary run reports a divergence where the data agree. The inputs are the reader's own
edge cases written out, and a seeded generator's JSON with random
whitespace, each also mutated by a byte flip, a deletion and a truncation,
so most generated inputs are refused somewhere in the middle and the
refusal position is compared too.

<a name="chunk-reader-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#reader-gate`</sub>

```rust {#reader-gate}
#[cfg(test)]
mod reader_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::codec::dump_data;
    use crate::eval::{apply, clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::seed::compute_pin_id;
    use crate::selfhost::{CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Read` and what it uses, compiled in dependency order as one
    /// Plan Assembler text.
    fn reader_assembler() -> String {
        let root = crate::selfhost::source_root()
            .to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan"))
            .expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, text, nf, reader) =
            (read("nat/jet.gls"), read("text/jet.gls"), read("nf.gls"), read("read.gls"));
        // Each module: its name, its source, and the modules it imports.
        type ModuleSet<'a> = [(&'a str, &'a str, Vec<(&'a str, &'a str)>); 4];
        let set: ModuleSet = [
            ("Core.Nat.Jet", &nat, vec![]),
            ("Core.Text.Jet", &text, vec![("Core.Nat.Jet", &nat)]),
            ("Core.Nf", &nf, vec![("Core.Text.Jet", &text)]),
            ("Core.Read", &reader,
             vec![("Core.Nat.Jet", &nat), ("Core.Text.Jet", &text), ("Core.Nf", &nf)]),
        ];
        let mut out = String::new();
        for (module, source, uses) in set {
            let assembled = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            out.push_str(std::str::from_utf8(&assembled).expect("assembler is text"));
            out.push('\n');
        }
        out
    }

    thread_local! {
        static ASSEMBLER: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
    }

    pub(super) fn reader_env() -> Env {
        ASSEMBLER.with(|text| load_module(text.get_or_init(reader_assembler)))
            .expect("Core.Read loads")
    }

    fn text(bytes: &[u8]) -> V {
        reader_text_value(bytes)
    }

    fn read_with(mode: JetMode, env: &Env, name: &str, args: &[V]) -> serde_json::Value {
        set_jet_mode(mode);
        let mut out = pin(env.get(&format!("Core_Read_{name}")).expect("bound").clone());
        for arg in args {
            out = apply(out, arg.clone()).expect("applies");
        }
        let answer = force(out).and_then(|value| dump_data(&value));
        set_jet_mode(JetMode::Off);
        answer.unwrap_or_else(|error| panic!("{name} fails: {error}"))
    }

    /// The law's answer and the jet's, as data; they must be the same.
    fn call(env: &Env, name: &str, args: &[V]) -> serde_json::Value {
        let law = read_with(JetMode::Off, env, name, args);
        let jet = read_with(JetMode::On, env, name, args);
        assert_eq!(jet, law, "{name} jet and law disagree on {args:?}");
        law
    }

    fn fires(env: &Env, name: &str) -> u64 {
        let law = env.get(&format!("Core_Read_{name}")).expect("bound");
        jet_fire_count_for(&compute_pin_id(&pin(law.clone())).expect("pin id"))
    }

    /// The reader's edges, each a JSON text.
    const EDGES: &[&str] = &[
        "", " ", "null", "true", "false", "tru", "nul", "fals", "0", "007", "-0", "-", "-12",
        "1.5", "1e3", "2E9", "-1.0", "123456789012345678901234567890", "\"\"", "\"a\\\"b\"",
        "\"\\u00e9\\u4e2d\\ud83d\\ude00\"", "\"\\ud83d\"", "\"\\ud83dx\"", "\"\\ude00\"",
        "\"\\u12\"", "\"\\uZZZZ\"", "\"\\q\"", "\"tab\there\"", "\"open", "\"\\", "[]", "[ ]",
        "[1,]", "[,1]", "[1 2]", "[1,[2,[3]]]", "{}", "{ }", "{\"a\":1,\"a\":2}", "{\"a\" 1}",
        "{a:1}", "{\"a\":1,}", "{\"a\":1 \"b\":2}", "{\"k\":[true,false,null,\"x\",-3,{}]}",
        "0.5", "-0.0", "1.", "1.e3", ".5", "-.5", "1e", "1e+", "1E-", "1e+07", "-12.5E-3", "01.5",
        "1.5.2", "1e3e3", "[0.1,-2e2,3]", "{\"c\":0.8,\"d\":1e-3}", "{\"a\":1,\"b\":2,\"a\":3}",
        "{\"a\":{\"x\":1,\"x\":2},\"a\":[]}",
        "  {\"a\" : [ 1 , 2 ] }  \n", "1 2", "[] x", "{}}", "\u{1}", "\"caf\u{e9}\"",
        "\"\u{7f}\"", "[\"a\",{\"b\":{\"c\":[]}}]",
    ];

    fn nested(depth: usize) -> String {
        format!("{}0{}", "[".repeat(depth), "]".repeat(depth))
    }

    /// splitmix64, so every run reads the same inputs.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    fn space(r: &mut Rng, out: &mut String) {
        for _ in 0..r.below(3) {
            out.push([' ', '\n', '\t', '\r'][r.below(4) as usize]);
        }
    }

    fn generated(r: &mut Rng, depth: u32, out: &mut String) {
        space(r, out);
        match if depth > 3 { r.below(5) } else { r.below(7) } {
            0 => out.push_str(["null", "true", "false"][r.below(3) as usize]),
            1 => out.push_str(&r.below(100_000).to_string()),
            2 => out.push_str(&format!("-{}", r.below(1000))),
            3 | 4 => {
                out.push('"');
                for _ in 0..r.below(6) {
                    match r.below(8) {
                        0 => out.push_str("\\n"),
                        1 => out.push_str("\\u00e9"),
                        2 => out.push_str("\\\""),
                        3 => out.push('\u{e9}'),
                        _ => out.push((b'a' + r.below(26) as u8) as char),
                    }
                }
                out.push('"');
            }
            5 => {
                out.push('[');
                for i in 0..r.below(4) {
                    if i > 0 {
                        out.push(',');
                    }
                    generated(r, depth + 1, out);
                }
                space(r, out);
                out.push(']');
            }
            _ => {
                out.push('{');
                for i in 0..r.below(4) {
                    if i > 0 {
                        out.push(',');
                    }
                    space(r, out);
                    out.push_str(&format!("\"k{}\"", r.below(3)));
                    space(r, out);
                    out.push(':');
                    generated(r, depth + 1, out);
                }
                space(r, out);
                out.push('}');
            }
        }
        space(r, out);
    }

    fn mutations(r: &mut Rng, valid: &str) -> Vec<Vec<u8>> {
        let bytes = valid.as_bytes().to_vec();
        let mut out = vec![bytes.clone()];
        if !bytes.is_empty() {
            let at = r.below(bytes.len() as u64) as usize;
            let mut flipped = bytes.clone();
            flipped[at] = b"{}[]\",:.e-0\\ \x01"[r.below(14) as usize];
            out.push(flipped);
            let mut deleted = bytes.clone();
            deleted.remove(at);
            out.push(deleted);
            out.push(bytes[..at].to_vec());
        }
        out
    }

    #[test]
    fn rj1_every_reader_jet_binds() {
        clear_jets();
        let reg = register_reader_for_module(&reader_env());
        assert!(reg.missing.is_empty(), "jets did not bind: {:?}", reg.missing);
        assert_eq!(reg.bound.len(), READER_JETS.len());
        clear_jets();
    }

    /// Every edge, the depth bound on both sides, and generated and mutated
    /// JSON, through `json_read` under the canary.
    #[test]
    fn rj2_the_json_jet_agrees_with_the_law() {
        clear_jets();
        let env = reader_env();
        assert!(register_reader_for_module(&env).missing.is_empty());
        let mut inputs: Vec<Vec<u8>> = EDGES.iter().map(|edge| edge.as_bytes().to_vec()).collect();
        inputs.extend([63, 64, 65].map(|depth| nested(depth).into_bytes()));
        inputs.push(format!("{}1{}", "{\"a\":".repeat(64), "}".repeat(64)).into_bytes());
        inputs.push(vec![b'"', 0x80, 0xff, b'"']);
        let mut r = Rng(0x5eed);
        for _ in 0..60 {
            let mut valid = String::new();
            generated(&mut r, 0, &mut valid);
            inputs.extend(mutations(&mut r, &valid));
        }
        let mut refused = 0;
        for input in &inputs {
            call(&env, "json_read", &[text(input)]);
            let answer = jet_json_read_from(&[text(input), nat_u(0)]).expect("a text");
            refused += usize::from(matches!(&*answer, Val::App(tag, _) if matches!(&**tag, Val::Nat(n) if n.small() == Some(1))));
        }
        let (fired, count) = (fires(&env, "json_read_from"), inputs.len() as u64);
        clear_jets();
        assert_eq!(fired, count, "every read fired the jet");
        assert!(refused > 40 && refused < inputs.len() - 40, "{refused} of {} refused", inputs.len());
    }

    /// The marker scan and the last-object read, on replies shaped like the
    /// ones they read.
    #[test]
    fn rj3_the_marker_and_last_object_jets_agree_with_the_law() {
        clear_jets();
        let env = reader_env();
        assert!(register_reader_for_module(&env).missing.is_empty());
        let replies: &[&str] = &[
            "", "no marker here", "REPORT-SURVEY: {\"a\":1}", "x\n  REPORT-SURVEY:  reused \t\n",
            "REPORT-SURVEY: first\nREPORT-SURVEY: second\n", "REPORT-SURVEY:", "REPORT-SURV",
            "a\r\nREPORT-SURVEY: [1]\r\nb", "\u{b}\u{c}REPORT-SURVEY: v\n\n", "pre REPORT-SURVEY: no\n",
            "\u{3000}\u{a0}REPORT-SURVEY:\u{2003}reused\u{85}\u{2029}\n", "\u{1680}REPORT-SURVEY: x\u{205f}",
            "\u{2000}\u{200a}\u{202f}REPORT-SURVEY:\u{200b}w",
        ];
        for reply in replies {
            call(&env, "marker_payload", &[text(reply.as_bytes()), text(b"REPORT-SURVEY:")]);
        }
        let reports: &[&str] = &[
            "", "{}", "prose {braces} then {\"verdict\": \"pass\"}", "```json\n{\"a\": 1}\n```",
            "``````json{\"a\":1}``````", "nothing parses {here", "{\"a\":1} trailing words",
            "outer {\"x\": {\"y\": 2}}", "[1,2]", "  ```\n{\"k\": [true]}\n```  ",
            "\u{3000}{\"verdict\": \"accept\", \"confidence\": 0.8}\u{a0}\u{2029}",
            "\u{a0}```json\n{\"v\": 1e-3}\n```\u{2003}",
            "{\"verdict\": \"accept\", \"verdict\": \"reject\"}",
        ];
        for report in reports {
            call(&env, "json_last_object", &[text(report.as_bytes())]);
        }
        let fired = (fires(&env, "marker_payload"), fires(&env, "json_last_object"));
        clear_jets();
        assert_eq!(fired, (replies.len() as u64, reports.len() as u64));
    }

    /// The byte scans, at every bound: empty and inverted ranges, a stop past
    /// the text, a byte absent, at either end, repeated, and inside a
    /// multi-byte character's bytes.
    #[test]
    fn rj4_the_byte_scans_agree_with_the_law() {
        clear_jets();
        let env = reader_env();
        assert!(register_reader_for_module(&env).missing.is_empty());
        let texts: &[&str] = &["", "\n", "a\nb\n", "\n\nx", "no feed", "caf\u{e9}\n\u{2014}:\n", "::a:b"];
        let mut calls = 0;
        for src in texts {
            let len = src.len() as u64;
            for byte in [10u64, 58, 0xe2, 0x94] {
                for (pos, stop) in [(0, len), (0, 0), (1, len), (len, len), (2, 1), (0, len + 3), (1, len.saturating_sub(1))] {
                    let args = [nat_u(byte), text(src.as_bytes()), nat_u(pos), nat_u(stop)];
                    call(&env, "rd_find", &args);
                    call(&env, "rd_find_back", &args);
                    calls += 1;
                }
            }
        }
        let fired = (fires(&env, "rd_find"), fires(&env, "rd_find_back"));
        clear_jets();
        assert_eq!(fired, (calls, calls));
    }
}
```

## Shared text byte gate

The byte projection is checked under Canary against the independently compiled
shared law, with the counter for that exact pin required to move. A second
check arms the production runtime registry and applies a suffix scan as a
bundle holds it, so a registry entry that binds but never fires fails. The complete scan uses the same equivalence gate as Core.Read: interpret and
accelerate separately, force every data field through the codec, compare both
observations, and require exactly one suffix-jet fire per accelerated case.
The general Canary compares raw weak-head structure and cannot equate a lazy
Text constructor with its materialized bytes; changing evaluation strictness
would change the language. The original false-divergence is retained as evidence.
The complete scan has independent fully forced data comparisons over short byte/length
boundaries, and runtime coverage up to the existing one-MiB text limit. The
byte jet is exercised explicitly because a whole-scan jet bypasses it. Wide
text is scanned under the ordinary evaluator budget; a cap is not the fix.

<a name="chunk-text-byte-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#text-byte-gate`</sub>

```rust {#text-byte-gate}
#[cfg(test)]
mod text_gate {
    use super::*;
    use crate::eval::{apply, clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::value::pin;

    fn number(value: V) -> BigUint {
        match &*force(value).expect("byte projection reduces") {
            Val::Nat(value) => value.big().clone(), _ => panic!("byte projection is a natural"),
        }
    }

    #[test]
    fn tj3_pin_derivation_cache_names_the_selected_binding_recipe() {
        let old = crate::selfhost::CogCache::key(b"seed", "program", "Runtime.Jets", "#pins");
        let first = runtime_pin_cache_key(b"seed", "program", &["reader"]);
        let extended = runtime_pin_cache_key(b"seed", "program", &["reader", "byte"]);
        assert_ne!(first, old, "a previous derivation has no selected-binding identity");
        assert_ne!(first, extended, "a newly selected law requires a new derivation");
        assert_eq!(extended, runtime_pin_cache_key(b"seed", "program", &["reader", "byte"]));
        assert_ne!(extended, runtime_pin_cache_key(b"seed", "changed program", &["reader", "byte"]));
        assert_ne!(extended, runtime_pin_cache_key(b"other seed", "program", &["reader", "byte"]));
    }

    #[test]
    fn tj1_shared_byte_access_agrees_at_every_boundary_and_fires() {
        clear_jets();
        let env = super::reader_gate::reader_env();
        let registered = register_table(&env, TEXT_JETS);
        assert!(registered.missing.is_empty(), "{:?}", registered.missing);
        assert_eq!(registered.bound.len(), TEXT_JETS.len());
        let law = pin(env.get("Core_Text_Jet_nat_byte_at").expect("shared law").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        set_jet_mode(JetMode::Canary);
        let mut cases = 0;
        for bytes in [vec![], vec![0], vec![255; 9], (0..96).map(|n| n as u8).collect(),
            (0..65536).map(|n| ((n * 137 + 19) % 256) as u8).collect()] {
            let content = nat_big(BigUint::from_bytes_le(&bytes));
            for index in [0usize,1,7,8,9,15,16,31,32,63,64,95,96,65534,65535,65536,65537] {
                let want = BigUint::from(bytes.get(index).copied().unwrap_or(0));
                let value = apply(law.clone(),content.clone()).and_then(|f|apply(f,nat_u(index as u64))).unwrap();
                assert_eq!(number(value),want,"size={} index={index}",bytes.len()); cases += 1;
            }
        }
        assert_eq!(jet_fire_count_for(&id),cases,"a canary that never fired proves nothing");
        // Indices whose shifts are past a word: both shifts leave 0
        // (contract P3), and the canary holds the jet to the law at each.
        for index in [nat_u(u64::MAX), nat_u(u64::MAX / 8), nat_big(BigUint::from(1u32)<<70u32)] {
            let before=jet_fire_count_for(&id);
            let value = apply(law.clone(),nat_u(0xABCD)).and_then(|f|apply(f,index.clone())).unwrap();
            assert_eq!(number(value),BigUint::ZERO,"{index:?}");
            assert_eq!(jet_fire_count_for(&id),before+1,"a byte past a word is still the jet's");
        }
        assert!(jet_text_byte_at(&[pin(env.get("Core_Text_Jet_text_eq").unwrap().clone()),nat_u(0)]).is_none());
        assert!(jet_text_byte_at(&[nat_u(0),pin(env.get("Core_Text_Jet_text_eq").unwrap().clone())]).is_none());
        clear_jets();
    }

    #[test]
    fn tj4_suffix_scan_differential_preserves_bytes_lengths_and_decline_domain() {
        clear_jets();
        let env=super::reader_gate::reader_env();
        let registered=register_table(&env,TEXT_JETS);
        assert!(registered.missing.is_empty(),"{:?}",registered.missing);
        let law=pin(env.get("Core_Text_Jet_text_after_last_byte").unwrap().clone());
        let id=crate::seed::compute_pin_id(&law).unwrap();
        // Text is a lazy data constructor. As with Core.Read, compare the
        // complete codec observation, not Canary's raw weak-head structure.
        let read=|mode,separator: V,text: V| {
            set_jet_mode(mode);
            let result=apply(law.clone(),separator).and_then(|f|apply(f,text))
                .and_then(force).and_then(|v|crate::codec::dump_data(&v)).unwrap();
            set_jet_mode(JetMode::Off);
            result
        };
        let mut cases=0;
        for bytes in [vec![],vec![0],vec![255;9],b"scope:made:".to_vec(),
            b"scope:a\0b\0".to_vec(),"λ:雪".as_bytes().to_vec(),(0..32).collect()] {
            for separator in [0u8,58,255,187] {
                let expected=bytes.iter().rposition(|byte|*byte==separator)
                    .map_or(bytes.as_slice(),|position|&bytes[position+1..]);
                let before=jet_fire_count_for(&id);
                let interpreted=read(JetMode::Off,nat_u(separator as u64),reader_text_value(&bytes));
                let accelerated=read(JetMode::On,nat_u(separator as u64),reader_text_value(&bytes));
                assert_eq!(accelerated,interpreted,"separator={separator} bytes={bytes:?}");
                assert_eq!(accelerated,crate::codec::dump_data(&reader_text_value(expected)).unwrap());
                assert_eq!(jet_fire_count_for(&id),before+1,"each accelerated observation must fire");
                cases+=1;
            }
        }
        assert_eq!(cases,28);
        assert_eq!(jet_fire_count_for(&id),cases,"differential jet must fire on every supported boundary");
        for separator in [nat_u(256),nat_u(u64::MAX),nat_big(BigUint::from(1u32)<<70)] {
            let before=jet_fire_count_for(&id);
            let run=|mode| {set_jet_mode(mode);crate::codec::dump_data(
                &apply(law.clone(),separator.clone()).and_then(|f|apply(f,reader_text_value(b"a:b")))
                    .and_then(force).unwrap()).unwrap()};
            assert_eq!(run(JetMode::Off),run(JetMode::On));
            assert_eq!(jet_fire_count_for(&id),before,"unsupported separator must run the law");
        }
        for text in [nat_u(0),app(nat_u(0),nat_u(1)),
            app(nat_u(crate::codec::MAX_TEXT_BYTES as u64+1),nat_u(0))] {
            assert!(jet_text_after_last_byte(&[nat_u(58),text]).is_none());
        }
        assert!(jet_text_after_last_byte(&[law.clone(),reader_text_value(b"a:b")]).is_none());
        assert!(jet_text_after_last_byte(&[nat_u(58)]).is_none());
        clear_jets();
    }

    #[test]
    fn tj2_runtime_text_scan_and_byte_access_fire_as_a_bundle_holds_them() {
        clear_jets();
        let root = crate::selfhost::source_root();
        let env = super::reader_gate::reader_env();
        let armed = arm_runtime_jets(&root).expect("runtime jets arm");
        assert!(armed.missing.is_empty(),"{:?}",armed.missing);
        assert!(armed.bound.iter().any(|name|name=="Core_Text_Jet_nat_byte_at"));
        let byte = pin(as_a_bundle_holds_it(env.get("Core_Text_Jet_nat_byte_at").unwrap()).unwrap());
        let id = crate::seed::compute_pin_id(&byte).unwrap();
        let suffix = pin(as_a_bundle_holds_it(env.get("Core_Text_Jet_text_after_last_byte").unwrap()).unwrap());
        let suffix_id=crate::seed::compute_pin_id(&suffix).unwrap();
        for bytes in [b"scope:maker:Made".to_vec(),b"scope:maker:".to_vec(),
            b"scope:a\0b\0".to_vec(), vec![b'a';16384], vec![b'a';65536],
            vec![b'a';crate::codec::MAX_TEXT_BYTES]] {
            let expected = bytes.iter().rposition(|b|*b==b':').map_or(bytes.as_slice(),|i|&bytes[i+1..]);
            let before=jet_fire_count_for(&suffix_id);
            let result=apply(suffix.clone(),nat_u(58)).and_then(|f|apply(f,reader_text_value(&bytes))).unwrap();
            assert_eq!(crate::codec::dump_data(&force(result).unwrap()).unwrap(),
                crate::codec::dump_data(&reader_text_value(expected)).unwrap());
            assert_eq!(jet_fire_count_for(&suffix_id),before+1,"runtime suffix registration must fire");
            // Whole-scan acceleration bypasses byte projection; prove that
            // the separately armed byte law still fires on its own boundary.
            let before=jet_fire_count_for(&id);
            let projected=apply(byte.clone(),nat_big(BigUint::from_bytes_le(&bytes)))
                .and_then(|f|apply(f,nat_u(0))).unwrap();
            assert_eq!(number(projected),BigUint::from(bytes.first().copied().unwrap_or(0)));
            assert_eq!(jet_fire_count_for(&id),before+1);
        }
        clear_jets();
    }

    /// The bytes a natural written as `bytes`, least significant first,
    /// occupies: up to its last nonzero byte.
    fn occupied(bytes: &[u8]) -> u64 {
        bytes.iter().rposition(|byte| *byte != 0).map_or(0, |last| last as u64 + 1)
    }

    #[test]
    fn tj5_nat_bytes_agrees_with_its_law_at_every_edge_and_fires_as_a_bundle_holds_it() {
        clear_jets();
        let env = super::reader_gate::reader_env();
        let registered = register_table(&env, TEXT_JETS);
        assert!(registered.missing.is_empty(), "{:?}", registered.missing);
        let law = pin(env.get("Core_Text_Jet_nat_bytes").expect("shared law").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        set_jet_mode(JetMode::Canary);
        let long: Vec<u8> = (0..4096).map(|n| ((n * 137 + 19) % 256) as u8).collect();
        let mut cases = 0;
        for bytes in [vec![], vec![0], vec![1], vec![255], vec![0, 1], vec![7, 0, 0], vec![255; 8],
            vec![0, 0, 0, 0, 0, 0, 0, 0, 1], vec![255; 9], vec![0x80; 17], long.clone(),
            long.iter().copied().chain([0xFF]).collect()] {
            let value = apply(law.clone(), nat_big(BigUint::from_bytes_le(&bytes))).unwrap();
            assert_eq!(number(value), BigUint::from(occupied(&bytes)), "{} bytes", bytes.len());
            cases += 1;
        }
        assert_eq!(jet_fire_count_for(&id), cases, "a canary that never fired proves nothing");
        assert!(jet_nat_byte_len(&[law.clone()]).is_none(), "a value that is not a nat is the law's");
        clear_jets();

        let armed = arm_runtime_jets(&crate::selfhost::source_root()).expect("runtime jets arm");
        assert!(armed.missing.is_empty(), "{:?}", armed.missing);
        let held = pin(as_a_bundle_holds_it(env.get("Core_Text_Jet_nat_bytes").unwrap()).unwrap());
        let held_id = crate::seed::compute_pin_id(&held).unwrap();
        let value = apply(held, nat_big(BigUint::from(1u32) << 32768u32)).unwrap();
        assert_eq!(number(value), BigUint::from(4097u32));
        assert_eq!(jet_fire_count_for(&held_id), 1, "the runtime registration fires");
        clear_jets();
    }
}
```

## Armed where bodies run

The compiler's jets are armed by the compile that needs them
(`selfhost::compiler_environment`). `Core.Read`'s, `Core.Fixed`'s and shared Text byte access are for
bodies, so they are armed by whatever runs bodies: `vm_server` when it starts,
each rust-host site that forces a body in process, on the thread that
forces it, and the machine's PLAN adapter, in each instance's own evaluator
before every run (`x0k:implementation/platform/runtime-plan`, "One run"), so
that every REPL session, `x0k-run` program and cell cog is jetted. The
registry and the mode are per thread, or per evaluator where an evaluator
swaps its own in, and so is this: the first call arms it, and every later
call is a flag read.

A jet binds to a law's pin, and the pin is the law's content. Arming therefore
compiles the modules that hold the jetted laws — their closure, from the
checkout's own sources, through the shared cog cache, so after the first
compile anywhere it is a cache read and a load — and registers against those
laws. A body that `use`s `Core.Read` is compiled with the same closure
(`CogCompiler::entries_in_set`), under the same keys, so its laws are the same
laws. A body that copied the reader's text and changed a byte has other laws;
its reads run interpreted, correctly and slowly.

The same laws are the same pins. A pin id is the hash of the pinned value's
structural-canonical seed, which depends on the value alone, so a law loaded
from Plan Assembler text and the same law come back from the cog cache
through the codec's dump hash alike, though the two share subterms
differently. When pin ids were taken over the Preserving seed, which shares
**by pointer**, they did not: the reader's jets bound and never fired in a
body, and a 15 KB survey reply took 5.2 s through `vm_server`. Arming still
registers each law as a bundle holds it (pinned, dumped and loaded back) and
as it was loaded, and the two now give one id.

That derivation is the expensive half of arming: dumping `json_last_object`'s
closure alone took 130 ms, and the four laws measured 250 ms together, against
13 ms for the modules' texts out of the cache and 27 ms to load them. Every
`vm_server` and every rust-host thread that forces a body arms once, so the
derived registrations — pin id, law name, arity — are remembered in the cog
cache under the modules' joined text and the ordered selected-binding recipe,
and a later arming reads them back and loads nothing. Selecting another law
must derive another pin list even when its module was already a dependency.
The cache stores identities, never native function pointers.

That was still not enough, because a body does not call the reader through a
pin. The compiler pins a reference within a module and emits a reference into
another module as a bare symbol, so the body's `marker_payload reply marker`
applies the law itself, and the machine consulted the registry only when a
pinned law saturated. The machine now asks for a bare law too, as its pin
(`try_bare_jet`, in `machine.md`). With both, the same 15 KB reply — marker
scan and the payload's JSON read — answers through `vm_server` in 69 ms,
the table load and the answer's dump included.

The mode is `On`. A compile inside a thread that arming has turned on puts the
mode back when it is done, rather than switching jets off under the bodies.

### The keyed map

`Core.Map` (`x0k:implementation/gallowglass/core-map`) is a persistent
trie from nat keys to values, written as laws, and its three entries are
jetted: `map_put`, `map_get` and `map_has`. A lookup in the law is a dozen
levels of several applications each; the jet is one loop over the same
nodes. Each jet takes the turns the chapter defines (31 bits of the key's
residue modulo 2^31 - 1, then the key's own bits) and reads or builds the
constructors the laws build: `0` for the empty map, `(1 key value)` for a
leaf and `(2 left right)` for a fork.

A jet declines when a place on its path is not one of those three, which
is what an unevaluated side of a fork looks like: its head is a law, not
a tag. The law then answers that call, forcing what it needs. A jet never
forces anything and never looks at a value it stores or returns.

The seam is told as much (`x0k:implementation/plan-vm/machine`,
`JetArg`). The map is forced before the jet reads it under the run's own
budget, with no guard: the law matches on the map first on every path, so
that work is the law's, and a map still being built by a long loop when
its first lookup arrives is built once. Under the seam's guard each such
lookup spent a million steps, declined, and left the law to build the map
again, which made a cell's read ten times slower armed than unarmed. The
value put and the absent answer are handed over untouched, since neither
the law nor the jet reads them.

<a name="chunk-map-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#map-jets`</sub>

```rust {#map-jets}
/// The turns a key takes for its mix before it takes its own bits.
const MAP_MIX_WIDTH: u64 = 31;
/// The modulus of a key's mix, 2^31 - 1.
const MAP_MIX_PRIME: u64 = 2_147_483_647;

/// A place in a `Core.Map` trie, read without forcing it.
enum MapPlace<'a> {
    Empty,
    Leaf(&'a BigUint, &'a V),
    Fork(&'a V, &'a V),
}

/// The place `map` is, or `None` when it is not yet one of the three.
fn map_place(map: &V) -> Option<MapPlace<'_>> {
    match &**map {
        Val::Nat(tag) if tag.is_zero() => Some(MapPlace::Empty),
        Val::App(with_first, second) => {
            let Val::App(tag, first) = &**with_first else { return None };
            let Val::Nat(tag) = &**tag else { return None };
            match (tag.small()?, &**first) {
                (1, Val::Nat(key)) => Some(MapPlace::Leaf(key.big(), second)),
                (2, _) => Some(MapPlace::Fork(first, second)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A key's mix: its residue modulo [`MAP_MIX_PRIME`].
fn map_mix(key: &BigUint) -> u64 {
    u64::try_from(key % MAP_MIX_PRIME).expect("a residue below 2^31")
}

/// Whether `key`, whose mix is `mix`, turns right at `depth`.
fn map_turn(key: &BigUint, mix: u64, depth: u64) -> bool {
    if depth < MAP_MIX_WIDTH { (mix >> depth) & 1 == 1 } else { key.bit(depth - MAP_MIX_WIDTH) }
}

fn map_leaf(key: &V, value: &V) -> V {
    app(app(nat_u(1), key.clone()), value.clone())
}

fn map_fork(left: V, right: V) -> V {
    app(app(nat_u(2), left), right)
}

/// The value at the place `key` leads to in `map`, or `None` when it
/// leads to no leaf holding it; the outer `None` declines.
fn map_find<'a>(key: &BigUint, map: &'a V) -> Option<Option<&'a V>> {
    let (mix, mut depth, mut at) = (map_mix(key), 0, map);
    loop {
        match map_place(at)? {
            MapPlace::Empty => return Some(None),
            MapPlace::Leaf(held, value) => return Some((held == key).then_some(value)),
            MapPlace::Fork(left, right) => {
                at = if map_turn(key, mix, depth) { right } else { left };
                depth += 1;
            }
        }
    }
}

/// `map_get key absent map`.
fn jet_map_get(args: &[V]) -> Option<V> {
    let [key, absent, map] = args else { return None };
    let Val::Nat(key) = &**key else { return None };
    Some(map_find(key.big(), map)?.unwrap_or(absent).clone())
}

/// `map_has key map`.
fn jet_map_has(args: &[V]) -> Option<V> {
    let [key, map] = args else { return None };
    let Val::Nat(key) = &**key else { return None };
    Some(nat_u(u64::from(map_find(key.big(), map)?.is_some())))
}

/// `map_put key value map`: the forks on the key's path are built anew,
/// and every side off it is shared with `map`.
fn jet_map_put(args: &[V]) -> Option<V> {
    let [key_value, value, map] = args else { return None };
    let Val::Nat(key) = &**key_value else { return None };
    let (key, mix) = (key.big(), map_mix(key.big()));
    // Each fork passed on the way down: whether the key turned right, and
    // the side it did not take.
    let mut passed: Vec<(bool, &V)> = Vec::new();
    let (mut depth, mut at) = (0, map);
    let mut built = loop {
        match map_place(at)? {
            MapPlace::Empty => break map_leaf(key_value, value),
            MapPlace::Leaf(held, _) if held == key => break map_leaf(key_value, value),
            MapPlace::Leaf(held, _) => {
                // Two keys in one place: forks with one empty side for as
                // long as their turns agree, then a fork that parts them.
                let (held_mix, mut agreed) = (map_mix(held), Vec::new());
                let parted = loop {
                    let (new, old) = (map_turn(key, mix, depth), map_turn(held, held_mix, depth));
                    if new != old {
                        let leaf = map_leaf(key_value, value);
                        break if new { map_fork(at.clone(), leaf) } else { map_fork(leaf, at.clone()) };
                    }
                    agreed.push(new);
                    depth += 1;
                };
                break agreed.into_iter().rev().fold(parted, |below, right|
                    if right { map_fork(nat_u(0), below) } else { map_fork(below, nat_u(0)) });
            }
            MapPlace::Fork(left, right) => {
                let turned = map_turn(key, mix, depth);
                passed.push((turned, if turned { left } else { right }));
                at = if turned { right } else { left };
                depth += 1;
            }
        }
    };
    for (turned, other) in passed.into_iter().rev() {
        built = if turned { map_fork(other.clone(), built) } else { map_fork(built, other.clone()) };
    }
    Some(built)
}

/// How the seam treats the arguments of the jets that do not want every
/// argument evaluated under its guard, by `#bind` name. A map entry's law
/// matches on the map before anything else, so the map is forced as the
/// law would force it, however long that takes; the value put, and the
/// value to answer when a key is absent, are never read. A `Core.Nat.Jet`
/// law, and a text's half, forces every argument it has before it answers,
/// except that `band` and `bor` hand their second on unread. `blake3`
/// forces its length and its content at every length; `out_string` forces
/// the nat it writes and then what was written before it.
fn jet_args(bind: &str) -> Option<&'static [crate::eval::JetArg]> {
    use crate::eval::JetArg::{Forced, Guarded, Untouched};
    match bind {
        "Core_Map_map_put" | "Core_Map_map_get" => Some(&[Guarded, Untouched, Forced]),
        "Core_Map_map_has" | "Core_Json_lookup" | "Core_Json_holds" | "Core_Json_field" | "Core_Json_has"
        | "Core_Json_str_field" | "Core_Json_num_field" | "Core_Json_bool_field" => Some(&[Guarded, Forced]),
        "Core_Hash_blake3" | "Core_Json_Text_out_string" => Some(&[Forced, Forced]),
        "Core_Nat_Jet_band" | "Core_Nat_Jet_bor" => Some(&[Forced, Untouched]),
        "Core_Nat_Jet_bnot" | "Core_Nat_Jet_nat_pow2" | "Core_Text_Prim_text_len" | "Core_Text_Prim_text_nat" => Some(&[Forced]),
        name if name.starts_with("Core_Nat_Jet_") => Some(&[Forced, Forced]),
        _ => None,
    }
}

/// `Core.Map`'s entries, by the `#bind` names of their laws.
pub const MAP_JETS: &[(&str, JetFn)] = &[
    ("Core_Map_map_put", jet_map_put),
    ("Core_Map_map_get", jet_map_get),
    ("Core_Map_map_has", jet_map_has),
];
```

The gate compiles `Core.Map` from its source and holds each jet to its
law. The keys are chosen to reach every branch: small ones, two whose
residues are equal so they part only after the 31 mixed turns, keys wider
than a word, and a replaced key. Every prefix of the puts is compared as
data under both modes, each lookup of a present and an absent key agrees,
the jets fire, the same keys put in another order build the same map, and
a map with a side that is still an unevaluated put is declined and
answered by the law.

<a name="chunk-map-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#map-gate`</sub>

```rust {#map-gate}
#[cfg(test)]
mod map_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::codec::dump_data;
    use crate::eval::{apply, clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Map` and what it uses, as one Plan Assembler text.
    fn map_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, map) = (read("nat/jet.gls"), read("map.gls"));
        let mut program = String::new();
        for (module, source, uses) in [("Core.Nat.Jet", &nat, vec![]), ("Core.Map", &map, vec![("Core.Nat.Jet", nat.as_str())])] {
            let text = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &text, module).expect("joins");
        }
        load_module(&program).expect("Core.Map loads")
    }

    fn law(env: &Env, name: &str) -> V {
        pin(env.get(&format!("Core_Map_{name}")).unwrap_or_else(|| panic!("{name} is bound")).clone())
    }

    /// `name` applied to `args` under `mode`, forced to weak head.
    fn run(env: &Env, mode: JetMode, name: &str, args: &[V]) -> V {
        set_jet_mode(mode);
        let applied = args.iter().fold(law(env, name), |f, arg| apply(f, arg.clone()).expect("applies"));
        let answer = force(applied).unwrap_or_else(|error| panic!("{name} reduces: {error}"));
        set_jet_mode(JetMode::Off);
        answer
    }

    fn data(value: &V) -> serde_json::Value {
        dump_data(value).expect("a map of nats is data")
    }

    fn keys() -> Vec<BigUint> {
        let prime = BigUint::from(MAP_MIX_PRIME);
        let wide = BigUint::from_bytes_le(b"0b96af13-e167-4fb0-a3cd-10241f6505e4");
        vec![BigUint::from(7u8), BigUint::from(300u16), BigUint::ZERO, prime.clone(), &prime * 2u8 + 7u8,
            (&prime << 40u32) + 7u8, wide.clone(), &wide + 1u8, BigUint::from(u64::MAX), BigUint::from(7u8)]
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn mp1_each_jet_answers_as_its_law_does_and_fires() {
        clear_jets();
        let env = map_env();
        let registered = register_table(&env, MAP_JETS);
        assert!(registered.missing.is_empty(), "{:?}", registered.missing);
        let fired = |name: &str| jet_fire_count_for(&crate::seed::compute_pin_id(&law(&env, name)).unwrap());
        let (mut by_law, mut by_jet) = (nat_u(0), nat_u(0));
        let absent = nat_u(999_999);
        for (round, key) in keys().iter().enumerate() {
            let (key, value) = (nat_big(key.clone()), nat_u(1000 + round as u64));
            by_law = run(&env, JetMode::Off, "map_put", &[key.clone(), value.clone(), by_law]);
            by_jet = run(&env, JetMode::On, "map_put", &[key, value, by_jet]);
            assert_eq!(data(&by_jet), data(&by_law), "after put {round}");
            for probe in keys().iter().chain([&BigUint::from(8u8), &(BigUint::from(MAP_MIX_PRIME) + 7u8)]) {
                let probe = nat_big(probe.clone());
                for (name, args) in [("map_get", vec![probe.clone(), absent.clone(), by_jet.clone()]),
                    ("map_has", vec![probe.clone(), by_jet.clone()])] {
                    assert_eq!(data(&run(&env, JetMode::On, name, &args)), data(&run(&env, JetMode::Off, name, &args)),
                        "{name} {args:?}");
                }
            }
        }
        let held = run(&env, JetMode::On, "map_get", &[nat_u(7), absent.clone(), by_jet.clone()]);
        assert_eq!(data(&held), data(&nat_u(1009)), "the last put of a key is the one held");
        let (puts, gets, has) = (fired("map_put"), fired("map_get"), fired("map_has"));
        assert_eq!(puts, keys().len() as u64, "every put on evaluated data is the jet's");
        assert!(gets > 100 && has > 100, "a canary that never fired proves nothing: {gets} {has}");
        clear_jets();
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn mp2_the_shape_is_the_keys_alone_and_an_unevaluated_side_is_the_laws() {
        clear_jets();
        let env = map_env();
        assert!(register_table(&env, MAP_JETS).missing.is_empty());
        let put_all = |order: &[usize]| order.iter().fold(nat_u(0), |map, at| {
            let key = &keys()[*at];
            run(&env, JetMode::On, "map_put", &[nat_big(key.clone()), nat_big(key + 1u8), map])
        });
        let forward: Vec<usize> = (0..9).collect();
        let backward: Vec<usize> = (0..9).rev().collect();
        assert_eq!(data(&put_all(&forward)), data(&put_all(&backward)), "the order of puts leaves no trace");

        // A fork whose right side is a put not yet performed: no tag heads
        // it, so the jets decline and the law forces it.
        let pending = apply(apply(apply(law(&env, "map_put"), nat_u(5)).unwrap(), nat_u(50)).unwrap(), nat_u(0)).unwrap();
        let lazy = map_fork(nat_u(0), pending);
        assert!(jet_map_get(&[nat_u(5), nat_u(0), lazy.clone()]).is_none(), "5 turns right first, into the pending put");
        let found = run(&env, JetMode::On, "map_get", &[nat_u(5), nat_u(0), lazy]);
        assert_eq!(data(&found), data(&nat_u(50)));
        assert!(jet_map_put(&[app(nat_u(1), nat_u(2)), nat_u(0), nat_u(0)]).is_none(), "a key that is no nat is the law's");
        clear_jets();
    }

    /// A map that is still a long unevaluated build when its first lookup
    /// arrives is forced once, by the seam, and the lookup is the jet's:
    /// under the seam's guard the build was abandoned at a million steps
    /// and done again by the law, at every lookup. The value put is handed
    /// over as it is, never evaluated.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn mp4_a_map_still_being_built_is_forced_once_and_a_value_is_never_read() {
        clear_jets();
        let env = map_env();
        assert!(register_table(&env, MAP_JETS).missing.is_empty());
        let worker = law(&env, "map_put_at");
        let put_by_law = |key: u64, value: V, map: V| [nat_u(key), nat_u(map_mix(&BigUint::from(key))), nat_u(0), value, map]
            .into_iter().fold(worker.clone(), app);
        // The map looked in is itself the answer of a slow lookup: a small
        // evaluated map, held as a value in a large one whose every layer is
        // the unjetted worker applied and not yet reduced. Forcing it costs
        // the laws' steps, more than the seam's guard allows.
        let small = run(&env, JetMode::On, "map_put", &[nat_u(7), nat_u(70), nat_u(0)]);
        let slow = (0..12_000u64).fold(put_by_law(5, small, nat_u(0)),
            |map, n| put_by_law(1_000 + n * 2_654_435_761 % 1_000_003, nat_u(n), map));
        let get = law(&env, "map_get");
        let fired = || jet_fire_count_for(&crate::seed::compute_pin_id(&get).unwrap());
        let map = [nat_u(5), nat_u(0), slow].into_iter().fold(get.clone(), app);
        set_jet_mode(JetMode::On);
        let segment = crate::eval::Segment::open();
        let before = (fired(), crate::eval::segment_steps());
        let found = force([nat_u(7), nat_u(0), map].into_iter().fold(get.clone(), app)).expect("the lookup reduces");
        let spent = crate::eval::segment_steps() - before.1;
        drop(segment);
        set_jet_mode(JetMode::Off);
        assert_eq!(data(&found), data(&nat_u(70)));
        assert!(spent > 1_000_000, "forcing the map took longer than the seam's guard: {spent}");
        assert_eq!(fired(), before.0 + 1, "the lookup is the jet's, however long its map took to arrive");

        let unread = put_by_law(1, nat_u(2), nat_u(0));
        let leaf = run(&env, JetMode::On, "map_put", &[nat_u(9), unread.clone(), nat_u(0)]);
        let Val::App(_, held) = &*leaf else { panic!("a leaf: {leaf:?}") };
        assert!(std::rc::Rc::ptr_eq(held, &unread), "the value put is the value held, unevaluated");
        clear_jets();
    }

    /// The time to index 3,500 uuid-sized keys and read each twice, by the
    /// laws and by the jets. Printed, not asserted:
    ///   cargo test -p x0k-plan --lib map_gate -- --ignored --nocapture
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    #[ignore = "a timing, run alone"]
    fn mp3_cost_of_an_index_by_law_and_by_jet() {
        clear_jets();
        let env = map_env();
        assert!(register_table(&env, MAP_JETS).missing.is_empty());
        let keys: Vec<V> = (0..3500u32).map(|n| nat_big(BigUint::from_bytes_le(
            format!("{:08x}-e167-4fb0-a3cd-{:012x}", n.wrapping_mul(2_654_435_761), n).as_bytes()))).collect();
        // One pin of each law, as a compiled body holds it: a pin made per
        // call would be hashed per call, and that would be what is timed.
        let (put, get) = (law(&env, "map_put"), law(&env, "map_get"));
        let call = |law: &V, args: [&V; 3]| {
            force(args.into_iter().fold(law.clone(), |f, arg| apply(f, arg.clone()).expect("applies"))).expect("reduces")
        };
        for mode in [JetMode::Off, JetMode::On] {
            set_jet_mode(mode);
            let at = std::time::Instant::now();
            let map = keys.iter().fold(nat_u(0), |map, key| call(&put, [key, key, &map]));
            // The laws leave a put's forks unevaluated; reading every key
            // once is what builds them, so it is counted with the build.
            let absent = nat_u(0);
            let first: Vec<V> = keys.iter().map(|key| call(&get, [key, &absent, &map])).collect();
            let built = at.elapsed();
            let at = std::time::Instant::now();
            let again: Vec<V> = keys.iter().chain(&keys).map(|key| call(&get, [key, &absent, &map])).collect();
            let read = at.elapsed();
            set_jet_mode(JetMode::Off);
            assert!(first.iter().zip(&keys).all(|(found, key)| data(found) == data(key)));
            assert_eq!(again.len(), 2 * keys.len());
            eprintln!("map of {} keys, jets {mode:?}: built and first read in {built:?}, {} more reads in {read:?}",
                keys.len(), again.len());
        }
        clear_jets();
    }
}
```

### The content hash

`Core.Hash`'s `blake3` (`x0k:implementation/gallowglass/core-hash`) is
BLAKE3 written as laws over nats, with exclusive-or done a bit at a time
because the machine has no bitwise operator. It is the definition of the
digest a program computes, and it costs on the order of a second a
kilobyte to reduce. The jet answers with the runtime's own BLAKE3 over
the same bytes: the first `len` bytes of the content nat from its low
end, zero-filled where the nat is shorter and cut where it is longer, as
the law reads them. An input longer than a text may be is declined.
`text_blake3` calls `blake3` and needs no jet of its own.

`blake3`'s two arguments are `Forced` (`jet_args`): the machine that is
running evaluates them, however many steps that takes, and then the jet
answers. The law forces both on every path, the content even when the
length is 0, because the last block it compresses is read out of the
content. So evaluating them first adds no strictness, and the seam's guard
has nothing to bound. Under the guard, content that cost more than a
million steps to evaluate, such as a text a law wrote, declined the jet,
and the law then hashed it at about fifty million steps a kilobyte.
`sha256` is different: its law reads no byte of an empty message, so
`sha256 0 ⊥` answers, and its content stays under the guard.

`sha256` is jetted the same way, over the same reading of its bytes, and
answers with the runtime's own SHA-256. Its law is no cheaper than
`blake3`'s: one 64-byte block is about nineteen million machine steps
with no jet armed, the better part of a second on the debug build, so a fold that names a
message by SHA-256 of a short text, as a trigger's fire does, spent that
on every fire. The jet answers the same message in seven steps.

<a name="chunk-hash-jet"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#hash-jet`</sub>

```rust {#hash-jet}
/// The low `len` bytes of a content nat, zero-filled past its end, as
/// `Core.Hash`'s laws read them; `None` for a length no text may have.
fn hashed_bytes(len: &V, content: &V) -> Option<Vec<u8>> {
    let (Val::Nat(len), Val::Nat(content)) = (&**len, &**content) else { return None };
    let len = len.to_usize().filter(|len| *len <= crate::codec::MAX_TEXT_BYTES)?;
    let mut bytes = content.to_bytes_le();
    bytes.resize(len, 0);
    Some(bytes)
}

/// `blake3 len content`: the digest of the content nat's low `len` bytes,
/// as a nat whose low bytes are the digest's.
fn jet_blake3(args: &[V]) -> Option<V> {
    let [len, content] = args else { return None };
    let bytes = hashed_bytes(len, content)?;
    Some(nat_big(BigUint::from_bytes_le(blake3::hash(&bytes).as_bytes())))
}

/// `sha256 len content`: SHA-256 of the content nat's low `len` bytes, as
/// a nat whose low bytes are the digest's.
fn jet_sha256(args: &[V]) -> Option<V> {
    use sha2::Digest;
    let [len, content] = args else { return None };
    let bytes = hashed_bytes(len, content)?;
    Some(nat_big(BigUint::from_bytes_le(&sha2::Sha256::digest(&bytes))))
}

/// `Core.Hash`'s entries, by the `#bind` names of their laws.
pub const HASH_JETS: &[(&str, JetFn)] = &[("Core_Hash_blake3", jet_blake3), ("Core_Hash_sha256", jet_sha256)];
```

<a name="chunk-hash-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#hash-gate`</sub>

```rust {#hash-gate}
#[cfg(test)]
mod hash_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{
        apply, clear_jets, force, jet_fire_count_for, set_jet_mode, set_step_allowance, step_allowance, JetMode,
    };
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Hash` and what it uses, as one Plan Assembler text.
    fn hash_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, hash) = (read("nat/jet.gls"), read("hash.gls"));
        let mut program = String::new();
        for (module, source, uses) in [("Core.Nat.Jet", &nat, vec![]), ("Core.Hash", &hash, vec![("Core.Nat.Jet", nat.as_str())])] {
            let text = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &text, module).expect("joins");
        }
        load_module(&program).expect("Core.Hash loads")
    }

    fn hex(digest: &V) -> String {
        let Val::Nat(digest) = &**digest else { panic!("a digest is a nat: {digest:?}") };
        let mut bytes = digest.to_bytes_le();
        bytes.resize(32, 0);
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn bh1_the_law_is_blake3_at_every_boundary_and_the_jet_is_the_law() {
        clear_jets();
        let env = hash_env();
        assert!(register_table(&env, HASH_JETS).missing.is_empty());
        let law = pin(env.get("Core_Hash_blake3").expect("blake3 is bound").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        let digest = |mode, bytes: &[u8], len: usize| {
            set_jet_mode(mode);
            let asked = [nat_u(len as u64), nat_big(BigUint::from_bytes_le(bytes))].into_iter().fold(law.clone(), app);
            let answer = force(asked).expect("blake3 reduces");
            set_jet_mode(JetMode::Off);
            hex(&answer)
        };
        assert_eq!(digest(JetMode::Off, b"abc", 3), "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
            "the published digest of abc, by the law alone");
        // The empty input; a block's edge; a chunk's edge; a tree of two
        // chunks and one of three, the last ragged.
        let mut fired = 0;
        for len in [0usize, 1, 64, 65, 1024, 1025, 2049] {
            let bytes: Vec<u8> = (0..len).map(|n| (n * 31 + 7) as u8).collect();
            let expected = blake3::hash(&bytes).to_hex().to_string();
            assert_eq!(digest(JetMode::Off, &bytes, len), expected, "the law at {len} bytes");
            assert_eq!(digest(JetMode::On, &bytes, len), expected, "the jet at {len} bytes");
            fired += 1;
        }
        assert_eq!(jet_fire_count_for(&id), fired, "a canary that never fired proves nothing");
        // Bytes past the length are not hashed, and a short nat ends in zeros.
        let long = [b"abc".as_slice(), &[9; 40]].concat();
        for mode in [JetMode::Off, JetMode::On] {
            assert_eq!(digest(mode, &long, 3), digest(JetMode::Off, b"abc", 3), "{mode:?}");
            assert_eq!(digest(mode, b"abc", 5), blake3::hash(b"abc\0\0").to_hex().to_string(), "{mode:?}");
        }
        assert!(jet_blake3(&[nat_big(BigUint::from(1u8) << 80u32), nat_u(0)]).is_none(), "a length no text has");
        clear_jets();
    }

    /// SHA-256's law at a block's edges and past one block, held to the
    /// published digest of `abc`; the jet gives each the law's answer, and
    /// answers a trigger fire's identity in a few machine steps where the
    /// law spends a block's millions.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn bh2_the_law_is_sha256_at_every_block_edge_and_the_jet_answers_a_fire_id_in_a_few_steps() {
        clear_jets();
        let env = hash_env();
        assert!(register_table(&env, HASH_JETS).missing.is_empty());
        let law = pin(env.get("Core_Hash_sha256").expect("sha256 is bound").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        // The digest, and the machine steps its run took.
        let digest = |mode, bytes: &[u8], len: usize| {
            const ALLOWANCE: u64 = u64::MAX - 1;
            set_jet_mode(mode);
            set_step_allowance(ALLOWANCE);
            let asked = [nat_u(len as u64), nat_big(BigUint::from_bytes_le(bytes))].into_iter().fold(law.clone(), app);
            let answer = force(asked).expect("sha256 reduces");
            let steps = ALLOWANCE - step_allowance();
            set_step_allowance(u64::MAX);
            set_jet_mode(JetMode::Off);
            (hex(&answer), steps)
        };
        let sha = |bytes: &[u8]| {
            use sha2::Digest;
            sha2::Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>()
        };
        assert_eq!(digest(JetMode::Off, b"abc", 3).0, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "the published digest of abc, by the law alone");
        // The empty input; the longest message one block pads; the shortest
        // that pads into a second block; a whole block of message.
        let mut fired = 0;
        for len in [0usize, 55, 56, 64] {
            let bytes: Vec<u8> = (0..len).map(|n| (n * 31 + 7) as u8).collect();
            assert_eq!(digest(JetMode::Off, &bytes, len).0, sha(&bytes), "the law at {len} bytes");
            assert_eq!(digest(JetMode::On, &bytes, len).0, sha(&bytes), "the jet at {len} bytes");
            fired += 1;
        }
        assert_eq!(jet_fire_count_for(&id), fired, "a canary that never fired proves nothing");
        // Bytes past the length are not hashed, and a short nat ends in zeros.
        let long = [b"abc".as_slice(), &[9; 40]].concat();
        for mode in [JetMode::Off, JetMode::On] {
            assert_eq!(digest(mode, &long, 3).0, sha(b"abc"), "{mode:?}");
            assert_eq!(digest(mode, b"abc", 5).0, sha(b"abc\0\0"), "{mode:?}");
        }
        // A fire's identity, as the trigger cell names its message by it.
        let identity = b"x0k-trigger-fire\nbounded\n4105173600000";
        let (by_law, law_steps) = digest(JetMode::Off, identity, identity.len());
        let (by_jet, jet_steps) = digest(JetMode::On, identity, identity.len());
        assert_eq!(by_jet, by_law, "the jet is the law");
        assert!(jet_steps <= 16 && law_steps > 10_000 * jet_steps.max(1),
            "the jet answers in a few steps where the law spends a block's: {jet_steps} jetted, {law_steps} by the law");
        assert!(jet_sha256(&[nat_big(BigUint::from(1u8) << 80u32), nat_u(0)]).is_none(), "a length no text has");
        clear_jets();
    }

    /// Content that costs more than the seam's guard to evaluate is still
    /// hashed by the jet, and the call costs what the content cost and a
    /// handful of steps more: the machine evaluates `blake3`'s arguments on
    /// its own stack, as its law would, and nothing is evaluated twice.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn bh3_content_past_the_guard_is_hashed_by_the_jet_at_the_contents_own_cost() {
        clear_jets();
        let env = hash_env();
        assert!(register_table(&env, HASH_JETS).missing.is_empty());
        let law = |name: &str| pin(env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone());
        let (blake, and) = (law("Core_Hash_blake3"), law("Core_Hash_hash_and"));
        let id = crate::seed::compute_pin_id(&blake).unwrap();
        let ones = |bits: u32| (BigUint::from(1u8) << bits) - 1u8;
        // Content a law computes: the bitwise and of two nats, a bit at a time.
        let content = |bits: u32| [nat_big(ones(bits)), nat_big(ones(bits))].into_iter().fold(and.clone(), app);
        // The value, and the machine steps its run took.
        let run = |mode, asked: V| {
            const ALLOWANCE: u64 = u64::MAX - 1;
            set_jet_mode(mode);
            set_step_allowance(ALLOWANCE);
            let answer = force(asked).expect("reduces");
            let steps = ALLOWANCE - step_allowance();
            set_step_allowance(u64::MAX);
            set_jet_mode(JetMode::Off);
            (answer, steps)
        };
        // The fewest bits, doubling, whose content costs a fifth past the guard.
        let mut bits = 1 << 10;
        let content_steps = loop {
            let (_, steps) = run(JetMode::Off, content(bits));
            if steps > crate::eval::JET_ARG_STEP_BUDGET / 5 * 6 {
                break steps;
            }
            bits *= 2;
        };
        let len = 5usize;
        let before = jet_fire_count_for(&id);
        let (digest, steps) = run(JetMode::On, [nat_u(len as u64), content(bits)].into_iter().fold(blake.clone(), app));
        let mut bytes = ones(bits).to_bytes_le();
        bytes.resize(len, 0);
        assert_eq!(hex(&digest), blake3::hash(&bytes).to_hex().to_string());
        assert_eq!(jet_fire_count_for(&id), before + 1, "the jet hashed content that cost {content_steps} steps");
        assert!(steps <= content_steps + 1_000, "the call cost {steps} steps; its content cost {content_steps}");
        clear_jets();
    }

    /// What lets the seam evaluate `blake3`'s arguments unguarded: its law
    /// forces both on every path, so with either one ⊥ it refuses at every
    /// length, armed or not. `sha256`'s law reads no byte of an empty
    /// message, so `sha256 0 ⊥` answers; its content stays under the guard,
    /// which declines, and the law answers the empty message's digest.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn bh4_blake3s_law_forces_both_arguments_and_sha256s_leaves_an_empty_messages_content() {
        clear_jets();
        let env = hash_env();
        let law = |name: &str| pin(env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone());
        let (blake, sha256) = (law("Core_Hash_blake3"), law("Core_Hash_sha256"));
        let bottom = || std::rc::Rc::new(Val::Hol);
        let ask = |law: &V, len: V, content: V| force(app(app(law.clone(), len), content));
        let refuses_with_bottom = |mode| {
            set_jet_mode(mode);
            for len in [0u64, 5, 1025] {
                assert!(ask(&blake, nat_u(len), bottom()).is_err(), "blake3 {len} ⊥ answered, {mode:?}");
            }
            assert!(ask(&blake, bottom(), nat_u(7)).is_err(), "blake3 ⊥ 7 answered, {mode:?}");
            set_jet_mode(JetMode::Off);
        };
        refuses_with_bottom(JetMode::Off);
        let empty = blake3::hash(b"").to_hex().to_string();
        assert_eq!(hex(&ask(&blake, nat_u(0), nat_u(0)).expect("the empty message")), empty);
        let by_law = ask(&sha256, nat_u(0), bottom()).expect("sha256 0 ⊥ answers by the law");
        assert!(register_table(&env, HASH_JETS).missing.is_empty());
        refuses_with_bottom(JetMode::On);
        let id = crate::seed::compute_pin_id(&sha256).unwrap();
        let before = jet_fire_count_for(&id);
        set_jet_mode(JetMode::On);
        let armed = ask(&sha256, nat_u(0), bottom()).expect("sha256 0 ⊥ answers armed");
        set_jet_mode(JetMode::Off);
        assert_eq!(hex(&armed), hex(&by_law));
        assert_eq!(jet_fire_count_for(&id), before, "the guard declined the jet on ⊥, and the law answered");
        clear_jets();
    }
}
```

### Reading a field

Every cell reads its rows through `Core.Json`'s `field`, `has` and the
typed readers over them, and each of those is one of two scans of an
object's entries: `lookup`, which answers the first value under a key,
and `holds`, which answers whether there is one. A row of ten fields read
five times is fifty steps of the law's match, pair by pair. Those two
scans are jetted; the readers over them call the jetted law and are left
as they are. The sequence is forced as the law forces it and the key is
read under the guard, since an empty object never looks at its key. A
scan stops, as the law's does, at the end of the sequence or at an entry
that is not a pair, and declines when an entry or a key on its way is not
yet data.

### A value a program built

A `Core.Json` value a Gallowglass program builds is not data at weak head.
Each constructor is a law that applies its tag to its own arguments, in
order (`JSeqCons` is `λ a b → 7 a b`), and a program applies that law. So
an object it built is a law applied to its fields, all the way down, until
something forces each cell. Its weak head is the tag applied to those same
fields: one step of the law, which forces nothing and evaluates nothing.
So the readers and the writer read a saturated application of a constructor
law, pinned or bare, as that data (`constructor_view`). A law is a
constructor when its body is a nat applied to its arguments `1..n`, in
order, the nat quoted when it would name an argument. It is checked on the
law's body each time, a walk of two nodes per field. An application of any
other law is still a call not yet made, which the next section reads.

<a name="chunk-constructor-view"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#constructor-view`</sub>

```rust {#constructor-view}
/// The tag and fields of `v` when it is a saturated application of a
/// constructor law: a law, pinned or bare, whose body applies a nat to the
/// law's own arguments in order. Its weak head is that nat applied to these
/// fields, so a reader takes it as that data without forcing anything.
fn constructor_view(v: &V) -> Option<(u64, Vec<&V>)> {
    let mut fields = Vec::new();
    let mut cur = v;
    while let Val::App(f, x) = &**cur {
        fields.push(x);
        cur = f;
    }
    fields.reverse();
    let law = match &**cur {
        Val::Pin { inner, .. } => inner,
        Val::Law { .. } => cur,
        _ => return None,
    };
    let Val::Law { arity, body, .. } = &**law else { return None };
    let arity = usize::try_from(arity).ok().filter(|arity| *arity == fields.len() && *arity > 0)?;
    let mut applied = body;
    for argument in (1..=arity).rev() {
        let Val::App(f, x) = &**applied else { return None };
        let Val::App(zero, inner) = &**f else { return None };
        if !matches!(&**zero, Val::Nat(n) if n.small() == Some(0))
            || !matches!(&**x, Val::Nat(n) if n.small() == Some(argument as u64)) {
            return None;
        }
        applied = inner;
    }
    let tag = match &**applied {
        Val::Nat(tag) => tag.small().filter(|tag| *tag > arity as u64)?,
        Val::App(zero, quoted) if matches!(&**zero, Val::Nat(n) if n.small() == Some(0)) => match &**quoted {
            Val::Nat(tag) => tag.small()?,
            _ => return None,
        },
        _ => return None,
    };
    Some((tag, fields))
}
```

### A call on the way

A program builds most objects with calls: `put k v rest` and `obj_set`
are laws, and a key may be computed. A cell that is still a call has no
data until it is evaluated. Its law evaluates it on the way to the key, so
the read has the machine do that work, and then reads on (`json_two`).
- A reader asks only for a cell its law forces on the same path: each
  spine cell up to the key, each entry, each key it compares, and, for a
  typed reader whose law matches on it, the value it found. It never asks
  for another value, or for a cell past the match.
- The jet answers that it needs the cell. The machine that is running
  evaluates it to weak head on its own stack, as it evaluates a forced
  argument, and makes the same application again. That attempt knows the
  cell's weak head and resumes its scan where it stopped
  (`x0k:implementation/plan-vm/machine`, "Jets: acceleration that must
  prove it changes nothing").
- Each attempt goes at least one cell further, so a read ends. A read's
  cost is linear in its path, however long the chain of puts.
- A weak head is also kept in a cache the next read of the same live value
  consults, so the next read finds those cells evaluated. The cache is
  never a source of truth: a miss, an eviction, or a capacity of nothing
  only means the machine evaluates the cell again.

The steps are the law's own work, done in the law's order, so an error or a
divergence on the path is the one the law meets, and nothing off the path
is touched.

### The JSON writer

`Core.Json.Text`'s `json_text`
(`x0k:implementation/gallowglass/core-json-text`) writes a `Core.Json`
value as compact JSON text. The law appends by shifting everything
written so far; the jet pushes bytes onto a buffer. It writes what the
law writes: an object's entries in their own order, `\"`, `\\` and
`\u00XX` for the bytes JSON reserves and every other byte as it is,
`null` for a value that cannot stand where it stands. It reads only
data, a constructor law applied to its fields included. A constructor it
does not know, a field that is not yet a nat, or a
part of the value still a call declines, and the law writes it.

<a name="chunk-json-text-jet"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#json-text-jet`</sub>

```rust {#json-text-jet}
/// A `Core.Json` value's constructor and fields, when it is data and one
/// of the eleven constructors at its declared arity.
fn json_ctor(v: &V) -> Option<(u64, [Option<&V>; 2])> {
    let data = match &**v {
        Val::Nat(tag) => Some((tag, [None, None])),
        Val::App(f, x) => match &**f {
            Val::Nat(tag) => Some((tag, [Some(x), None])),
            Val::App(g, y) => match &**g {
                Val::Nat(tag) => Some((tag, [Some(y), Some(x)])),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let (tag, fields) = match data {
        Some((tag, fields)) => (tag.small()?, fields),
        // A constructor law applied to its fields is that data.
        None => {
            let (tag, built) = constructor_view(v)?;
            match built.as_slice() {
                [only] => (tag, [Some(*only), None]),
                [first, second] => (tag, [Some(*first), Some(*second)]),
                _ => return None,
            }
        }
    };
    let arity = fields.iter().flatten().count();
    let declared = match tag {
        0 | 6 => 0,
        1..=5 | 9 | 10 => 1,
        7 | 8 => 2,
        _ => return None,
    };
    (arity == declared).then_some((tag, fields))
}

/// The nat a field holds, when it is one already.
fn json_nat(field: Option<&V>) -> Option<&BigUint> {
    match &**field? {
        Val::Nat(n) => Some(n.big()),
        _ => None,
    }
}

/// A nat's bytes as `nat_bytes` counts them: none for zero.
fn json_bytes(n: &BigUint) -> Vec<u8> {
    if n.bits() == 0 { Vec::new() } else { n.to_bytes_le() }
}

fn write_json_string(n: &BigUint, out: &mut Vec<u8>) {
    out.push(b'"');
    for byte in json_bytes(n) {
        match byte {
            b'"' => out.extend(b"\\\""),
            b'\\' => out.extend(b"\\\\"),
            0..=31 => out.extend(format!("\\u00{byte:02x}").bytes()),
            _ => out.push(byte),
        }
    }
    out.push(b'"');
}

/// The nesting past which the jet leaves a value to the law.
const JSON_TEXT_DEPTH: usize = 256;

/// Write `v` as `json_text`'s law does, or decline.
fn write_json(v: &V, out: &mut Vec<u8>, depth: usize) -> Option<()> {
    if depth > JSON_TEXT_DEPTH {
        return None;
    }
    let (tag, [first, _]) = json_ctor(v)?;
    match tag {
        1 => out.extend(if json_nat(first)?.bits() == 0 { &b"false"[..] } else { b"true" }),
        2 => out.extend(json_nat(first)?.to_string().bytes()),
        9 => {
            out.push(b'-');
            out.extend(json_nat(first)?.to_string().bytes());
        }
        10 => out.extend(json_bytes(json_nat(first)?)),
        3 => write_json_string(json_nat(first)?, out),
        4 | 5 => {
            out.push(if tag == 4 { b'[' } else { b'{' });
            let (mut rest, mut written) = (first?, false);
            // A sequence ends at whatever is not a cons, as `seq_is_nil` says.
            while let (7, [Some(head), Some(tail)]) = json_ctor(rest)? {
                if written {
                    out.push(b',');
                }
                if tag == 4 {
                    write_json(head, out, depth + 1)?;
                } else {
                    // An entry that is no pair has the empty key and null.
                    match json_ctor(head)? {
                        (8, [key, Some(value)]) => {
                            write_json_string(json_nat(key)?, out);
                            out.push(b':');
                            write_json(value, out, depth + 1)?;
                        }
                        _ => out.extend(b"\"\":null"),
                    }
                }
                (rest, written) = (tail, true);
            }
            out.push(if tag == 4 { b']' } else { b'}' });
        }
        _ => out.extend(b"null"),
    }
    Some(())
}

/// `json_text value`.
fn jet_json_text(args: &[V]) -> Option<V> {
    let [value] = args else { return None };
    let mut out = Vec::new();
    write_json(value, &mut out, 0)?;
    Some(reader_text_value(&out))
}

/// The two fields of `v` as the constructor `tag`: `Some(Some)` when it is
/// that constructor, as data or as a constructor application, `Some(None)`
/// when it is other data, and `None` when it is not yet data.
fn two_of(tag: u64, v: &V) -> Option<Option<(V, V)>> {
    if let Val::App(f, second) = &**v {
        if let Val::App(head, first) = &**f {
            if matches!(&**head, Val::Nat(n) if n.small() == Some(tag)) {
                return Some(Some((first.clone(), second.clone())));
            }
        }
    }
    if let Some((held, fields)) = constructor_view(v) {
        return Some(match fields.as_slice() {
            [first, second] if held == tag => Some(((*first).clone(), (*second).clone())),
            _ => None,
        });
    }
    crate::eval::is_weak_head_data(v).then_some(None)
}

/// The one field of `v` as the one-field constructor `tag`, as [`two_of`].
fn one_of(tag: u64, v: &V) -> Option<Option<V>> {
    if let Val::App(head, field) = &**v {
        if matches!(&**head, Val::Nat(n) if n.small() == Some(tag)) {
            return Some(Some(field.clone()));
        }
    }
    if let Some((held, fields)) = constructor_view(v) {
        return Some(match fields.as_slice() {
            [field] if held == tag => Some((*field).clone()),
            _ => None,
        });
    }
    crate::eval::is_weak_head_data(v).then_some(None)
}

/// One step along a `Core.Json` sequence or into a pair, as [`two_of`] reads
/// it. A cell that is still a call is read at its weak head when the machine
/// has evaluated it for this read or the shared cache remembers it, and is
/// otherwise asked of the machine (`None`): the application is made again
/// once it is evaluated. A scan reads only the cells its law forces on the
/// same path, so it asks for nothing the law would not force.
fn json_two(tag: u64, v: &V) -> Option<Option<(V, V)>> {
    two_of(tag, v).or_else(|| two_of(tag, &crate::eval::jet_cell_weak_head(v)?))
}

/// The one field of a one-field constructor, as [`json_two`] reads it.
fn json_one(tag: u64, v: &V) -> Option<Option<V>> {
    one_of(tag, v).or_else(|| one_of(tag, &crate::eval::jet_cell_weak_head(v)?))
}

/// A pair's key as the nat it is, read as [`json_two`] reads a cell.
fn json_key(held: &V) -> Option<V> {
    match &**held {
        Val::Nat(_) => Some(held.clone()),
        _ => crate::eval::jet_cell_weak_head(held).filter(|head| matches!(&**head, Val::Nat(_))),
    }
}

/// One spine cell of a sequence: the key, value and rest of its pair,
/// `Some(None)` when the sequence ends or the entry is no pair, and `None`
/// when a cell on the way is not yet data.
fn json_entry(rest: &V) -> Option<Option<(V, V, V)>> {
    let Some((entry, tail)) = json_two(7, rest)? else { return Some(None) };
    let Some((held, value)) = json_two(8, &entry)? else { return Some(None) };
    Some(Some((json_key(&held)?, value, tail)))
}

thread_local! {
    /// How many spine cells this thread's scans have visited, a measure of a
    /// read's cost: a read made again resumes, so a read through a chain
    /// visits each cell of its path about once.
    static SCANNED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many spine cells this thread's scans have visited.
pub fn json_cells_scanned() -> u64 {
    SCANNED.with(|scanned| scanned.get())
}

/// The value `lookup key entries` finds: the first pair's whose key is
/// `key`, scanning until the sequence ends or an entry is no pair. The
/// outer `None` declines. A scan made again for the same read resumes at the
/// spine cell it stopped at, since every cell before it was read.
fn json_find(key: &BigUint, entries: &V) -> Option<Option<V>> {
    let mut rest = crate::eval::jet_scan_resume().unwrap_or_else(|| entries.clone());
    loop {
        SCANNED.with(|scanned| scanned.set(scanned.get().saturating_add(1)));
        let Some(step) = json_entry(&rest) else {
            crate::eval::jet_scan_reached(&rest);
            return None;
        };
        let Some((held, value, tail)) = step else { return Some(None) };
        if matches!(&*held, Val::Nat(held) if held.big() == key) {
            crate::eval::jet_scan_reached(&rest);
            return Some(Some(value));
        }
        rest = tail;
    }
}

/// `lookup key entries`: the value, or `JNull`.
fn jet_json_lookup(args: &[V]) -> Option<V> {
    let [key, entries] = args else { return None };
    let Val::Nat(key) = &**key else { return None };
    Some(json_find(key.big(), entries)?.unwrap_or_else(|| nat_u(0)))
}

/// `holds key entries`: whether a pair holds the key.
fn jet_json_holds(args: &[V]) -> Option<V> {
    let [key, entries] = args else { return None };
    let Val::Nat(key) = &**key else { return None };
    Some(nat_u(u64::from(json_find(key.big(), entries)?.is_some())))
}

/// What `field key value` finds: the value under `key` in an object's
/// entries, `Some(None)` when there is none or `value` is no object. The
/// outer `None` declines.
fn json_field(key: &V, value: &V) -> Option<Option<V>> {
    let Val::Nat(key) = &**key else { return None };
    match json_one(5, value)? {
        Some(entries) => json_find(key.big(), &entries),
        None => Some(None),
    }
}

/// `field key value`: the value under the key, or `JNull`.
fn jet_json_field(args: &[V]) -> Option<V> {
    let [key, value] = args else { return None };
    Some(json_field(key, value)?.unwrap_or_else(|| nat_u(0)))
}

/// `has key value`: whether the object holds the key.
fn jet_json_has(args: &[V]) -> Option<V> {
    let [key, value] = args else { return None };
    Some(nat_u(u64::from(json_field(key, value)?.is_some())))
}

/// A typed field reader: the payload of the field when it is the
/// constructor `tag`, and 0 when it is absent or another constructor. The
/// law matches on the value it found, so the value is read as a cell of the
/// scan's path.
fn json_typed_field(tag: u64, args: &[V]) -> Option<V> {
    let [key, value] = args else { return None };
    match json_field(key, value)? {
        Some(found) => Some(json_one(tag, &found)?.unwrap_or_else(|| nat_u(0))),
        None => Some(nat_u(0)),
    }
}

/// `str_field key value`.
fn jet_json_str_field(args: &[V]) -> Option<V> {
    json_typed_field(3, args)
}

/// `num_field key value`.
fn jet_json_num_field(args: &[V]) -> Option<V> {
    json_typed_field(2, args)
}

/// `bool_field key value`.
fn jet_json_bool_field(args: &[V]) -> Option<V> {
    json_typed_field(1, args)
}

/// `Core.Json`'s two scans and the field readers over them, by the `#bind`
/// names of their laws. A reader is three or four laws deep around its
/// scan (`str_field` is `str_of (lookup key (entries v))`), and each of
/// those costs the machine a law call, so a reader jetted only at its scan
/// still spent some five hundred steps per field. Each is one fire.
pub const JSON_JETS: &[(&str, JetFn)] = &[
    ("Core_Json_lookup", jet_json_lookup),
    ("Core_Json_holds", jet_json_holds),
    ("Core_Json_field", jet_json_field),
    ("Core_Json_has", jet_json_has),
    ("Core_Json_str_field", jet_json_str_field),
    ("Core_Json_num_field", jet_json_num_field),
    ("Core_Json_bool_field", jet_json_bool_field),
];

/// `Core.Json.Text`'s entries, by the `#bind` names of their laws.
pub const JSON_TEXT_JETS: &[(&str, JetFn)] =
    &[("Core_Json_Text_json_text", jet_json_text), ("Core_Json_Text_out_string", jet_out_string)];
```

### A string the law writes a byte at a time

The writer's jet reads only data, and a value a program builds is seldom
data all the way down. A cell's answer is a chain of `put`s whose strings
are fields it read, and the seam evaluates `json_text`'s argument only to
its weak head: the object's constructor, with every cell under it still a
call. The writer declines at the first of them.

The readers meet the same calls and ask the machine for each one in
turn, in the order their laws force them (above). The writer cannot ask
in the order it writes, because its law does not force in that order. The
law forces a sequence's whole spine first, then the entries from the last
to the first, each value before its key. It forces a number's digits only
when the text's length is read. A writer that asked in writing order could
meet a throw first that the law meets second, and its answer would be
another throw.

So a value that holds calls is the law's to walk, in the law's own order,
and the work the law does a byte at a time has a jet of its own.
`out_string n o` writes the nat `n` as a quoted, escaped string after what
`o` holds. Its law appends one byte at a time through `out_byte` and
`out_put`: about ten law calls and six hundred steps a byte, nearly all of
what a text costs. Its jet escapes the bytes in one pass and appends them
once, so a string's bytes cost the machine no steps. In an object of 24
entries built with calls, strings 13,944 bytes longer cost the law's byte
loop 7,469,664 more steps, about 540 a byte, and cost the jet none
(`jt7`).

The jet keeps the law's strictness. The law forces `n`, and then `o` to its
weak head, on every path, so both are `Forced`. It never forces `o`'s count
or bytes: each `out_put` leaves them as calls, made when the text's length
or bytes are read. So the jet answers `Out (count + len) (bytes + escaped <<
8 count)` with those operations as calls not yet made. When they are made,
they force what the law's appends force, in the same order, and answer the
same two nats.

<a name="chunk-json-string-jet"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#json-string-jet`</sub>

```rust {#json-string-jet}
/// The constructor tag of `Core.Json.Text`'s `Out`: the count of bytes
/// written, and those bytes as one nat, the first at its low end.
const OUT_TAG: u64 = 0;

/// A call of the named primitive `name` on `args`, not yet made.
fn primitive_call(name: &str, args: [V; 2]) -> V {
    let spine = args.into_iter().fold(nat_big(crate::value::str_nat(name)), app);
    app(crate::value::pin(nat_u(66)), spine)
}

/// `out_string n o`: `o` with `n` appended as a JSON string, quoted and
/// escaped as `out_byte` escapes each byte. The count and the bytes are
/// calls not yet made, as the law leaves them.
fn jet_out_string(args: &[V]) -> Option<V> {
    let [n, o] = args else { return None };
    let Val::Nat(n) = &**n else { return None };
    let Val::App(head, bytes) = &**o else { return None };
    let Val::App(tag, count) = &**head else { return None };
    if !matches!(&**tag, Val::Nat(tag) if tag.small() == Some(OUT_TAG)) {
        return None;
    }
    let mut escaped = Vec::new();
    write_json_string(n.big(), &mut escaped);
    let len = nat_u(escaped.len() as u64);
    let at = primitive_call("Mul", [nat_u(8), count.clone()]);
    let appended = primitive_call("Lsh", [nat_big(BigUint::from_bytes_le(&escaped)), at]);
    Some(reader_ctor(OUT_TAG, vec![primitive_call("Add", [count.clone(), len]),
        primitive_call("Add", [bytes.clone(), appended])]))
}
```

<a name="chunk-json-text-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#json-text-gate`</sub>

```rust {#json-text-gate}
#[cfg(test)]
mod json_text_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{apply, clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;
    use serde_json::json;

    /// `Core.Json.Text` and what it uses, as one Plan Assembler text.
    fn writer_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, text, json, writer) = (read("nat/jet.gls"), read("text/jet.gls"), read("json.gls"), read("json/text.gls"));
        let mut program = String::new();
        for (module, source, uses) in [
            ("Core.Nat.Jet", &nat, vec![]),
            ("Core.Text.Jet", &text, vec![("Core.Nat.Jet", nat.as_str())]),
            ("Core.Json", &json, vec![]),
            ("Core.Json.Text", &writer,
                vec![("Core.Nat.Jet", nat.as_str()), ("Core.Text.Jet", text.as_str()), ("Core.Json", json.as_str())]),
        ] {
            let assembled = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &assembled, module).expect("joins");
        }
        load_module(&program).expect("Core.Json.Text loads")
    }

    /// The text `json_text` answers for `value` under `mode`.
    fn written(law: &V, mode: JetMode, value: &V) -> String {
        set_jet_mode(mode);
        let text = apply(law.clone(), value.clone()).and_then(force).expect("json_text reduces");
        // A Text's parts may still be unevaluated after the law.
        let Val::App(len, content) = &*text else { panic!("a Text: {text:?}") };
        let text = app(force(len.clone()).expect("a length"), force(content.clone()).expect("a content"));
        set_jet_mode(JetMode::Off);
        String::from_utf8(reader_text(&text).expect("a Text of bytes")).expect("UTF-8")
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt1_the_jet_writes_what_the_law_writes_and_a_parser_reads_it_back() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_TEXT_JETS).missing.is_empty());
        let law = pin(env.get("Core_Json_Text_json_text").expect("json_text is bound").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        let ctor = |tag: u64, fields: Vec<V>| reader_ctor(tag, fields);
        let text = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let parsed = [
            json!(null), json!(true), json!(false), json!(0), json!(18446744073709551615u64), json!(""),
            json!("plain"), json!("a \"quoted\" \\ back\nline\ttab \u{1} ctl"), json!("ünï ✓ 日本"),
            json!([]), json!({}), json!([1, [2, [3, []]], "x", null]),
            json!({"id": "7f", "tags": [3, {"deep": {"er": [true, false]}}], "": 0}),
        ];
        let mut cases: Vec<(V, Option<serde_json::Value>)> = parsed.iter()
            .map(|value| (crate::data::json_to_plan(value, 0), Some(value.clone()))).collect();
        cases.extend([
            (ctor(9, vec![nat_u(42)]), Some(json!(-42))),
            (ctor(10, vec![text("1.5e3")]), Some(json!(1500.0))),
            (ctor(2, vec![nat_big(BigUint::from(1u8) << 200u32)]), None),
            // Not what a JSON text holds where it stands: written, never refused.
            (ctor(6, vec![]), Some(json!(null))),
            (ctor(7, vec![nat_u(0), ctor(6, vec![])]), Some(json!(null))),
            (ctor(5, vec![ctor(7, vec![ctor(2, vec![nat_u(1)]), ctor(6, vec![])])]), Some(json!({"": null}))),
            (ctor(4, vec![nat_u(0)]), Some(json!([]))),
        ]);
        for (value, expected) in &cases {
            let by_law = written(&law, JetMode::Off, value);
            let before = jet_fire_count_for(&id);
            let by_jet = written(&law, JetMode::On, value);
            assert_eq!(by_jet, by_law, "{value:?}");
            assert_eq!(jet_fire_count_for(&id), before + 1, "the jet wrote {by_jet}");
            if let Some(expected) = expected {
                let read: serde_json::Value = serde_json::from_str(&by_law)
                    .unwrap_or_else(|error| panic!("{by_law} is JSON: {error}"));
                assert_eq!(&read, expected, "{by_law}");
            }
        }
        assert_eq!(written(&law, JetMode::Off, &crate::data::json_to_plan(&json!({"b": 1, "a": [true]}), 0)).len(),
            r#"{"a":[true],"b":1}"#.len(), "compact");
        assert_eq!(written(&law, JetMode::Off, &ctor(3, vec![text("a\u{1f}\"")])), "\"a\\u001f\\\"\"");
        // A part not yet data: the jet declines and the law writes it.
        let pending = [nat_u(0), ctor(2, vec![nat_u(5)]), nat_u(0)].into_iter()
            .fold(pin(env.get("Core_Json_Text_out_go").unwrap().clone()), app);
        assert!(jet_json_text(&[ctor(4, vec![pending])]).is_none());
        assert!(jet_json_text(&[ctor(11, vec![nat_u(0)])]).is_none(), "a constructor the writer does not know");
        clear_jets();
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt2_a_field_is_found_by_the_jet_as_the_law_finds_it() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_JETS).missing.is_empty());
        let law = |name: &str| pin(env.get(&format!("Core_Json_{name}")).unwrap_or_else(|| panic!("{name}")).clone());
        let fired = |name: &str| jet_fire_count_for(&crate::seed::compute_pin_id(&law(name)).unwrap());
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let run = |mode, name: &str, args: [&V; 2]| {
            set_jet_mode(mode);
            let answer = args.into_iter().fold(law(name), |f, arg| apply(f, arg.clone()).expect("applies"));
            let answer = force(answer).and_then(|value| crate::codec::dump_data(&value)).expect("reduces to data");
            set_jet_mode(JetMode::Off);
            answer
        };
        let object = crate::data::json_to_plan(&json!({"id": "7f", "n": 3, "none": null, "tags": [1, 2]}), 0);
        let Val::App(_, entries) = &*object else { panic!("an object") };
        // A second pair under a key already held, and then an entry that is
        // no pair: the first is the one found, and the scan stops at the last.
        let odd = reader_ctor(7, vec![reader_ctor(8, vec![key("a"), reader_ctor(2, vec![nat_u(1)])]),
            reader_ctor(7, vec![reader_ctor(8, vec![key("a"), reader_ctor(2, vec![nat_u(2)])]),
            reader_ctor(7, vec![reader_ctor(2, vec![nat_u(9)]),
            reader_ctor(7, vec![reader_ctor(8, vec![key("z"), reader_ctor(2, vec![nat_u(3)])]), nat_u(6)])])])]);
        let mut asked = 0;
        for (sequence, keys) in [(entries, &["id", "n", "none", "tags", "absent", ""][..]), (&odd, &["a", "z", "q"]),
            (&nat_u(6), &["id"])] {
            for name in keys {
                for scan in ["lookup", "holds"] {
                    assert_eq!(run(JetMode::On, scan, [&key(name), sequence]), run(JetMode::Off, scan, [&key(name), sequence]),
                        "{scan} {name}");
                }
                asked += 1;
            }
        }
        assert_eq!((fired("lookup"), fired("holds")), (asked, asked), "every scan of data was the jet's");
        // The readers are jets of their own: each answers as its law does
        // over an object, a field of every constructor, an absent key, and
        // a value that is no object, in one fire that reaches no scan.
        let bare_array = crate::data::json_to_plan(&json!([1, 2]), 0);
        let typed = crate::data::json_to_plan(&json!({"s": "text", "n": 3, "b": true, "none": null, "o": {"s": "in"}}), 0);
        let scans = (fired("lookup"), fired("holds"));
        let mut read = 0;
        for reader in ["field", "has", "str_field", "num_field", "bool_field"] {
            let before = fired(reader);
            let mut cases = 0;
            for value in [&object, &typed, &bare_array, &nat_u(0), &key("not json")] {
                for name in ["id", "s", "n", "b", "none", "o", "tags", "absent", ""] {
                    assert_eq!(run(JetMode::On, reader, [&key(name), value]), run(JetMode::Off, reader, [&key(name), value]),
                        "{reader} {name} of {value:?}");
                    cases += 1;
                }
            }
            assert_eq!(fired(reader), before + cases, "{reader} fired for every case");
            read += cases;
        }
        assert!(read > 0);
        assert_eq!((fired("lookup"), fired("holds")), scans, "a reader's fire is its own, not its scan's");
        assert_eq!(run(JetMode::On, "str_field", [&key("id"), &object]), crate::codec::dump_data(&key("7f")).unwrap());
        assert_eq!(run(JetMode::On, "has", [&key("none"), &object]), crate::codec::dump_data(&nat_u(1)).unwrap());
        // An object whose entries are not yet data is the law's.
        let pending = reader_ctor(5, vec![law("lookup")]);
        assert!(jet_json_str_field(&[key("a"), pending]).is_none());
        assert!(jet_json_lookup(&[key("a"), reader_ctor(7, vec![law("lookup"), nat_u(6)])]).is_none(),
            "an entry that is not data is the law's");
        clear_jets();
    }

    /// A law is a constructor exactly when its body applies a nat to its own
    /// arguments in order, and only a saturated application of one is data.
    #[test]
    fn a_constructor_is_a_nat_applied_to_its_arguments_in_order() {
        let apply = |f: V, x: V| app(app(nat_u(0), f), x);
        let law_of = |arity: u64, body: V| crate::value::law(BigUint::from(arity), nat_u(0), body);
        let cons = pin(law_of(2, apply(apply(nat_u(7), nat_u(1)), nat_u(2))));
        let (x, y) = (nat_u(41), nat_u(42));
        let applied = app(app(cons.clone(), x.clone()), y.clone());
        let view = constructor_view(&applied).expect("a constructor application");
        assert_eq!((view.0, view.1.len()), (7, 2));
        assert!(std::rc::Rc::ptr_eq(view.1[0], &x) && std::rc::Rc::ptr_eq(view.1[1], &y), "the fields, in order");
        let bare = law_of(2, apply(apply(nat_u(7), nat_u(1)), nat_u(2)));
        assert_eq!(constructor_view(&app(app(bare, x.clone()), y.clone())).map(|(tag, _)| tag), Some(7), "bare too");
        // A tag that would name an argument is quoted.
        let quoted = pin(law_of(1, apply(app(nat_u(0), nat_u(1)), nat_u(1))));
        assert_eq!(constructor_view(&app(quoted, x.clone())).map(|(tag, _)| tag), Some(1));
        assert!(constructor_view(&app(cons.clone(), x.clone())).is_none(), "unsaturated");
        assert!(constructor_view(&app(app(app(cons, x.clone()), y.clone()), x.clone())).is_none(), "over-applied");
        let swapped = pin(law_of(2, apply(apply(nat_u(7), nat_u(2)), nat_u(1))));
        assert!(constructor_view(&app(app(swapped, x.clone()), y.clone())).is_none(), "arguments out of order");
        let unquoted = pin(law_of(1, apply(nat_u(1), nat_u(1))));
        assert!(constructor_view(&app(unquoted, x)).is_none(), "an argument in the tag's place is no tag");
    }

    /// A value a program built: `Core.Json`'s constructor laws applied to
    /// their fields, pinned as a module refers to its own and bare as one
    /// refers to another's. Every reader, both scans and the writer read it
    /// as the data it builds: each fires its jet once and answers what its
    /// law answers. A call of any other law on the way is evaluated for the
    /// read and read too.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt3_a_value_a_program_built_is_read_as_the_data_it_builds() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_JETS).missing.is_empty());
        assert!(register_table(&env, JSON_TEXT_JETS).missing.is_empty());
        let bound = |name: &str| env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone();
        let law = |name: &str| pin(bound(&format!("Core_Json_{name}")));
        let fired = |name: &str| jet_fire_count_for(&crate::seed::compute_pin_id(&law(name)).unwrap());
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let run = |mode, name: &str, args: &[&V]| {
            set_jet_mode(mode);
            let answer = args.iter().fold(law(name), |f, arg| apply(f, (*arg).clone()).expect("applies"));
            let answer = force(answer).and_then(|value| crate::codec::dump_data(&value)).expect("reduces to data");
            set_jet_mode(JetMode::Off);
            answer
        };
        let writer = pin(bound("Core_Json_Text_json_text"));
        let writer_id = crate::seed::compute_pin_id(&writer).unwrap();
        for bare in [false, true] {
            let ctor = |name: &str, fields: Vec<V>| {
                let head = bound(&format!("Core_Json_{name}"));
                fields.into_iter().fold(if bare { head } else { pin(head) }, app)
            };
            let entries = [("id", ctor("JStr", vec![key("7f")])), ("n", ctor("JNum", vec![nat_u(3)])),
                    ("b", ctor("JBool", vec![nat_u(1)])), ("none", nat_u(0)),
                    ("o", ctor("JObj", vec![ctor("JSeqCons", vec![ctor("JPair", vec![key("s"), ctor("JStr", vec![key("in")])]), nat_u(6)])]))]
                .into_iter().rev()
                .fold(nat_u(6), |rest, (k, v)| ctor("JSeqCons", vec![ctor("JPair", vec![key(k), v]), rest]));
            let object = ctor("JObj", vec![entries.clone()]);
            let names = ["id", "n", "b", "none", "o", "absent", ""];
            for scan in ["lookup", "holds"] {
                let before = fired(scan);
                for name in names {
                    assert_eq!(run(JetMode::On, scan, &[&key(name), &entries]), run(JetMode::Off, scan, &[&key(name), &entries]),
                        "{scan} {name}, bare {bare}");
                }
                assert_eq!(fired(scan), before + names.len() as u64, "{scan} fired for every read, bare {bare}");
            }
            for reader in ["field", "has", "str_field", "num_field", "bool_field"] {
                let before = fired(reader);
                for name in names {
                    assert_eq!(run(JetMode::On, reader, &[&key(name), &object]), run(JetMode::Off, reader, &[&key(name), &object]),
                        "{reader} {name}, bare {bare}");
                }
                assert_eq!(fired(reader), before + names.len() as u64, "{reader} fired for every read, bare {bare}");
            }
            let before = jet_fire_count_for(&writer_id);
            assert_eq!(written(&writer, JetMode::On, &object), written(&writer, JetMode::Off, &object), "bare {bare}");
            assert_eq!(jet_fire_count_for(&writer_id), before + 1, "the writer's jet wrote it, bare {bare}");
            // A cell that is a call of another law is no constructor: the
            // machine evaluates it for the read, and the jet answers.
            let called = [key("late"), ctor("JStr", vec![key("x")]), nat_u(6)].into_iter().fold(law("put"), app);
            let mixed = ctor("JObj", vec![ctor("JSeqCons", vec![ctor("JPair", vec![key("a"), nat_u(0)]), called])]);
            let before = fired("str_field");
            assert_eq!(run(JetMode::On, "str_field", &[&key("late"), &mixed]), run(JetMode::Off, "str_field", &[&key("late"), &mixed]));
            assert_eq!(fired("str_field"), before + 1, "a call on the way is evaluated and read, bare {bare}");
        }
        clear_jets();
    }

    /// Objects as programs build them, with calls: `put` chains, keys a law
    /// computes, and both in a constructor. Every reader and both scans fire
    /// once per read and answer what their laws answer, the machine
    /// evaluating each call on the way. A second read of the same live
    /// object finds its cells in the cache, and with the cache at nothing it
    /// answers the same, only by evaluating them again.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt4_a_call_on_the_way_is_evaluated_for_the_read_and_read() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_JETS).missing.is_empty());
        let bound = |name: &str| env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone();
        let law = |name: &str| pin(bound(&format!("Core_Json_{name}")));
        let fired = |name: &str| jet_fire_count_for(&crate::seed::compute_pin_id(&law(name)).unwrap());
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let run = |mode, name: &str, args: &[&V]| {
            set_jet_mode(mode);
            let answer = args.iter().fold(law(name), |f, arg| apply(f, (*arg).clone()).expect("applies"));
            let answer = force(answer).and_then(|value| crate::codec::dump_data(&value)).expect("reduces to data");
            set_jet_mode(JetMode::Off);
            answer
        };
        // A key a law computes: the identity law applied to it.
        let same = pin(crate::value::law(BigUint::from(1u8), nat_u(0), nat_u(1)));
        let computed = |s: &str| app(same.clone(), key(s));
        let ctor = |name: &str, fields: Vec<V>| fields.into_iter().fold(law(name), app);
        let put = |k: V, v: V, rest: V| [k, v, rest].into_iter().fold(law("put"), app);
        let entries = put(key("id"), ctor("JStr", vec![key("7f")]),
            put(computed("n"), ctor("JNum", vec![nat_u(3)]),
            ctor("JSeqCons", vec![ctor("JPair", vec![computed("b"), ctor("JBool", vec![nat_u(1)])]),
            put(key("none"), nat_u(0), nat_u(6))])));
        let object = ctor("JObj", vec![entries.clone()]);
        let names = ["id", "n", "b", "none", "absent"];
        let read_all = |cases: &mut u64| {
            for scan in ["lookup", "holds"] {
                for name in names {
                    assert_eq!(run(JetMode::On, scan, &[&key(name), &entries]), run(JetMode::Off, scan, &[&key(name), &entries]),
                        "{scan} {name}");
                    *cases += 1;
                }
            }
            for reader in ["field", "has", "str_field", "num_field", "bool_field"] {
                for name in names {
                    assert_eq!(run(JetMode::On, reader, &[&key(name), &object]), run(JetMode::Off, reader, &[&key(name), &object]),
                        "{reader} {name}");
                    *cases += 1;
                }
            }
        };
        let all = |names: &[&str]| names.iter().map(|name| fired(name)).sum::<u64>();
        let readers = ["lookup", "holds", "field", "has", "str_field", "num_field", "bool_field"];
        for capacity in [crate::eval::WEAK_HEADS_KEPT, 0] {
            crate::eval::set_weak_heads_capacity(capacity);
            let (before, forced_before) = (all(&readers), crate::eval::jet_cells_forced());
            let mut cases = 0;
            read_all(&mut cases);
            assert_eq!(all(&readers), before + cases, "every read was its jet's, capacity {capacity}");
            let first = crate::eval::jet_cells_forced() - forced_before;
            assert!(first > 0, "the calls on the way were evaluated for the reads, capacity {capacity}");
            // The same reads again over the same live values.
            let forced_before = crate::eval::jet_cells_forced();
            let mut again = 0;
            read_all(&mut again);
            assert_eq!(all(&readers), before + cases + again, "and again, capacity {capacity}");
            let second = crate::eval::jet_cells_forced() - forced_before;
            if capacity == 0 {
                assert_eq!(second, first, "with no cache the same cells are evaluated again: slower, the same answers");
            } else {
                assert_eq!(second, 0, "the cache held every cell the first reads evaluated");
            }
        }
        crate::eval::set_weak_heads_capacity(crate::eval::WEAK_HEADS_KEPT);
        clear_jets();
    }

    /// The gate: a read forces nothing its law would not. Every value but
    /// the one read and every cell past the match is ⊥, a hole that refuses
    /// when evaluated. Each read still fires its jet and answers what its law
    /// answers, which neither could if either had touched one, with the cache
    /// and with the cache at nothing.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt5_a_read_forces_nothing_its_law_would_not() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_JETS).missing.is_empty());
        let bound = |name: &str| env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone();
        let law = |name: &str| pin(bound(&format!("Core_Json_{name}")));
        let fired = |name: &str| jet_fire_count_for(&crate::seed::compute_pin_id(&law(name)).unwrap());
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let run = |mode, name: &str, args: &[&V]| {
            set_jet_mode(mode);
            let answer = args.iter().fold(law(name), |f, arg| apply(f, (*arg).clone()).expect("applies"));
            let answer = force(answer).and_then(|value| crate::codec::dump_data(&value)).expect("reduces to data");
            set_jet_mode(JetMode::Off);
            answer
        };
        let bottom = || std::rc::Rc::new(Val::Hol);
        let ctor = |name: &str, fields: Vec<V>| fields.into_iter().fold(law(name), app);
        let put = |k: V, v: V, rest: V| [k, v, rest].into_iter().fold(law("put"), app);
        // ⊥ under the keys before the one read, and ⊥ as the rest of the spine
        // past it.
        let entries = put(key("a"), bottom(), put(key("b"), bottom(),
            put(key("k"), ctor("JStr", vec![key("v")]), bottom())));
        let object = ctor("JObj", vec![entries.clone()]);
        for capacity in [crate::eval::WEAK_HEADS_KEPT, 0] {
            crate::eval::set_weak_heads_capacity(capacity);
            for (reader, value) in [("lookup", &entries), ("holds", &entries), ("field", &object), ("has", &object),
                ("str_field", &object), ("num_field", &object), ("bool_field", &object)] {
                let before = fired(reader);
                assert_eq!(run(JetMode::On, reader, &[&key("k"), value]), run(JetMode::Off, reader, &[&key("k"), value]),
                    "{reader}, capacity {capacity}");
                assert_eq!(fired(reader), before + 1, "{reader} read k through its jet, capacity {capacity}");
            }
            // Presence asks nothing of any value: `has` of a key whose value is ⊥.
            let before = fired("has");
            assert_eq!(run(JetMode::On, "has", &[&key("a"), &object]), crate::codec::dump_data(&nat_u(1)).unwrap());
            assert_eq!(fired("has"), before + 1, "capacity {capacity}");
        }
        crate::eval::set_weak_heads_capacity(crate::eval::WEAK_HEADS_KEPT);
        clear_jets();
    }

    /// A read through a chain of puts tens of thousands long ends in the
    /// running machine's stack, and its cost is linear in the chain.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt6_a_read_through_a_long_chain_of_puts_ends_on_the_machines_stack() {
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_JETS).missing.is_empty());
        let law = |name: &str| pin(env.get(&format!("Core_Json_{name}")).unwrap_or_else(|| panic!("{name}")).clone());
        let key = |n: u64| nat_big(BigUint::from(n) + (BigUint::from(1u8) << 40u32));
        let put = |k: V, v: V, rest: V| [k, v, rest].into_iter().fold(law("put"), app);
        let entries = (0..20_000u64).rev().fold(nat_u(6), |rest, n| put(key(n), nat_u(n), rest));
        let id = crate::seed::compute_pin_id(&law("lookup")).unwrap();
        let (before, forced, scanned) = (jet_fire_count_for(&id), crate::eval::jet_cells_forced(), json_cells_scanned());
        set_jet_mode(JetMode::On);
        let found = apply(law("lookup"), key(19_999)).and_then(|f| apply(f, entries)).and_then(force).expect("the last key is found");
        set_jet_mode(JetMode::Off);
        assert!(matches!(&*found, Val::Nat(n) if n.small() == Some(19_999)), "{found:?}");
        assert_eq!(jet_fire_count_for(&id), before + 1, "the read was the jet's");
        assert_eq!(crate::eval::jet_cells_forced() - forced, 19_999,
            "the machine evaluated each spine cell past the first once, for the one read");
        assert!(json_cells_scanned() - scanned <= 2 * 20_000,
            "each retry resumed where its read stopped: the scans visited the chain about once");
        clear_jets();
    }

    /// An object as a program builds one: each entry a `put`, each string a
    /// call. The writer's own jet declines it, since its cells are calls, and
    /// the law walks it; every key and every string on the way is
    /// `out_string`'s jet's. The text is the one the law writes unarmed, and a
    /// string's bytes cost no steps: the same object with strings eight times
    /// as long costs what it cost with the short ones.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt7_in_an_object_built_with_calls_a_strings_bytes_cost_no_steps() {
        const ENTRIES: u64 = 24;
        const ALLOWANCE: u64 = u64::MAX - 1;
        clear_jets();
        let env = writer_env();
        assert!(register_table(&env, JSON_TEXT_JETS).missing.is_empty());
        assert!(register_table(&env, NAT_JETS).missing.is_empty());
        register_table(&env, TEXT_JETS);
        let bound = |name: &str| env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone();
        let law = |name: &str| pin(bound(&format!("Core_Json_{name}")));
        let fired = |law: &V| jet_fire_count_for(&crate::seed::compute_pin_id(law).unwrap());
        let (writer, out_string) = (pin(bound("Core_Json_Text_json_text")), pin(bound("Core_Json_Text_out_string")));
        let out = app(app(pin(bound("Core_Json_Text_Out")), nat_u(1)), nat_u(2));
        assert_eq!(constructor_view(&out).map(|(tag, _)| tag), Some(OUT_TAG), "Out's tag");
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        // A string a law answers: the identity law applied to it.
        let same = pin(crate::value::law(BigUint::from(1u8), nat_u(0), nat_u(1)));
        // Built afresh for each run, since a call is updated in place once made.
        let object = |prose: &str| {
            let ctor = |name: &str, fields: Vec<V>| fields.into_iter().fold(law(name), app);
            let put = |k: V, v: V, rest: V| [k, v, rest].into_iter().fold(law("put"), app);
            let entries = (0..ENTRIES).rev().fold(nat_u(6), |rest, n| {
                put(key(&format!("field {n}")), ctor("JStr", vec![app(same.clone(), key(prose))]), rest)
            });
            ctor("JObj", vec![entries])
        };
        // The text written armed, held to the law's unarmed, and its steps.
        let write = |prose: &str| {
            let by_law = written(&writer, JetMode::Off, &object(prose));
            crate::eval::set_step_allowance(ALLOWANCE);
            let by_jets = written(&writer, JetMode::On, &object(prose));
            let steps = ALLOWANCE - crate::eval::step_allowance();
            crate::eval::set_step_allowance(u64::MAX);
            assert_eq!(by_jets, by_law);
            (by_jets, steps)
        };
        let line = "a \"quoted\" line\twith a tab, ünï ✓, a \\ backslash and \u{1} a control; ";
        let (writer_before, strings_before) = (fired(&writer), fired(&out_string));
        let (short, short_steps) = write(line);
        let (long, long_steps) = write(&line.repeat(8));
        let more = (long.len() - short.len()) as u64;
        assert!(long_steps <= short_steps + more / 100,
            "{more} more bytes of strings cost {} more steps: {short_steps} steps for {} bytes, {long_steps} for {}",
            long_steps.saturating_sub(short_steps), short.len(), long.len());
        let read: serde_json::Value = serde_json::from_str(&long).unwrap_or_else(|error| panic!("JSON: {error}"));
        assert_eq!(read["field 3"].as_str(), Some(line.repeat(8).as_str()));
        assert_eq!(fired(&writer), writer_before, "the writer's own jet declined a value holding calls");
        assert_eq!(fired(&out_string), strings_before + 4 * ENTRIES, "every key and every string was the jet's");
        clear_jets();
    }

    /// The order the writer's law forces a value's cells, which is why a
    /// value holding calls is the law's to walk: the whole spine, and then
    /// the entries from the last to the first. With each entry's value a
    /// throw, the law throws the last entry's.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn jt8_the_writers_law_forces_the_last_entry_first() {
        clear_jets();
        let env = writer_env();
        let bound = |name: &str| env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone();
        let law = |name: &str| pin(bound(&format!("Core_Json_{name}")));
        let key = |s: &str| nat_big(BigUint::from_bytes_le(s.as_bytes()));
        let named = |name: &str, args: Vec<V>| {
            app(pin(nat_u(66)), args.into_iter().fold(nat_big(crate::value::str_nat(name)), app))
        };
        let put = |k: V, v: V, rest: V| [k, v, rest].into_iter().fold(law("put"), app);
        let entries = put(key("a"), named("Throw", vec![nat_u(1)]), put(key("b"), named("Throw", vec![nat_u(2)]), nat_u(6)));
        let object = app(law("JObj"), entries);
        let tried = force(named("Try", vec![pin(bound("Core_Json_Text_json_text")), object])).expect("Try answers");
        let data = |v: &V| crate::codec::dump_data(v).expect("data");
        assert_eq!(data(&tried), data(&reader_ctor(1, vec![nat_u(2)])), "the law threw the last entry's value first");
    }
}
```

A law is held two ways: as a Servitor body holds it, through the codec's
dump and load out of the cog cache, and as a cell's seed or a loaded module
holds it. The two share subterms differently. A pin's id is taken over the
value's structural-canonical seed (`x0k:implementation/plan-vm/codec`, "The
canonical writer"), which depends on the value alone, so both holdings give
one id and one registration binds the jet for both. The derivation still
builds both holdings, and the test below holds that they agree.

A host that runs bodies and has no checkout cannot derive those pins: the
derivation compiles the jetted modules with the compiler seed, and on a
cold cog cache that compile takes tens of seconds. So the registrations
are also written down, in `RUNTIME_PINS`, and `arm_pinned` arms from the
table with nothing read. The table is not a second source of truth: a test
derives the registrations from the sources and fails with the table to
paste when a jetted law has changed. A jet is keyed by its law's pin, so a
body compiled against other library sources misses the table and answers
by its laws, never by a jet written for another law. A host that runs
bodies in process arms once on each thread it evaluates on, before its
first `force`; unarmed, every body is interpreted, which is what the cell
dispatcher did until it armed.

### A prefix off a text

`Core.Text.Prefix`'s `strip_prefix`
(`x0k:implementation/gallowglass/core-text-prefix`) takes a prefix off a
text when the text begins with it. The law measures the prefix a byte at
a time (`nat_bytes`), builds `256^n`, and divides the text by it twice.
The jet reads the prefix's width from its bits, masks the text's low
bytes to compare, and shifts.

<a name="chunk-prefix-jet"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#prefix-jet`</sub>

```rust {#prefix-jet}
/// `strip_prefix pre t`: `t` without its low bytes when they are `pre`,
/// and `t` otherwise.
fn jet_strip_prefix(args: &[V]) -> Option<V> {
    let [pre, text] = args else { return None };
    let (Val::Nat(prefix), Val::Nat(whole)) = (&**pre, &**text) else { return None };
    let width = crate::value::Nat::from(1u64).shl(prefix.bits().div_ceil(8) * 8);
    Some(if whole.rem(&width) == *prefix { crate::value::nat_val(whole.div(&width)) } else { text.clone() })
}

/// `Core.Text.Prefix`'s entry, by the `#bind` name of its law.
pub const PREFIX_JETS: &[(&str, JetFn)] = &[("Core_Text_Prefix_strip_prefix", jet_strip_prefix)];
```

<a name="chunk-prefix-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#prefix-gate`</sub>

```rust {#prefix-gate}
#[cfg(test)]
mod prefix_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Text.Prefix` and what it uses, as one Plan Assembler text.
    fn prefix_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, text, prefix) = (read("nat/jet.gls"), read("text/jet.gls"), read("text/prefix.gls"));
        let mut program = String::new();
        for (module, source, uses) in [
            ("Core.Nat.Jet", &nat, vec![]),
            ("Core.Text.Jet", &text, vec![("Core.Nat.Jet", nat.as_str())]),
            ("Core.Text.Prefix", &prefix, vec![("Core.Nat.Jet", nat.as_str()), ("Core.Text.Jet", text.as_str())]),
        ] {
            let assembled = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &assembled, module).expect("joins");
        }
        load_module(&program).expect("Core.Text.Prefix loads")
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn sp1_the_jet_strips_what_the_law_strips() {
        clear_jets();
        let env = prefix_env();
        assert!(register_table(&env, PREFIX_JETS).missing.is_empty());
        let law = pin(env.get("Core_Text_Prefix_strip_prefix").expect("strip_prefix is bound").clone());
        let id = crate::seed::compute_pin_id(&law).unwrap();
        let text = |bytes: &[u8]| nat_big(BigUint::from_bytes_le(bytes));
        let strip = |mode, pre: &V, whole: &V| {
            set_jet_mode(mode);
            let answer = force([pre.clone(), whole.clone()].into_iter().fold(law.clone(), app)).expect("strip_prefix reduces");
            set_jet_mode(JetMode::Off);
            answer
        };
        let bytes_of = |v: &V| match &**v { Val::Nat(n) => n.to_bytes_le(), other => panic!("a text: {other:?}") };
        // The contract's own cases, by the law alone.
        let by_law = |pre: &[u8], whole: &[u8]| bytes_of(&strip(JetMode::Off, &text(pre), &text(whole)));
        assert_eq!(by_law(b"intent:", b"intent:7f3a"), b"7f3a");
        assert_eq!(by_law(b"intent:", b"seed:0b12"), b"seed:0b12");
        assert_eq!(by_law(b"", b"anything"), b"anything", "an empty prefix");
        assert!(by_law(b"intent:", b"intent:").iter().all(|byte| *byte == 0), "the prefix itself leaves the empty text");
        assert_eq!(by_law(b"intent:", b"int"), b"int", "a text shorter than the prefix");
        // Every pairing of prefixes and texts, the jet against the law:
        // empty, one byte, a word's edge, wider than a word, a text that
        // only shares the prefix's first bytes, and one a prefix long.
        let uuid = b"intent:0b96af13-e167-4fb0-a3cd-10241f6505e4";
        let prefixes: [&[u8]; 6] = [b"", b"i", b"intent:", b"12345678", b"urn:x0k:intent:", &[255; 9]];
        let texts: [&[u8]; 9] = [b"", b"i", b"intent:", b"intent:7f3a", b"inteXt:7f3a", uuid, b"12345678", b"123456789",
            &[255; 20]];
        let mut cases = 0;
        for pre in prefixes {
            for whole in texts {
                let before = jet_fire_count_for(&id);
                let (jetted, lawful) = (strip(JetMode::On, &text(pre), &text(whole)), strip(JetMode::Off, &text(pre), &text(whole)));
                assert_eq!(bytes_of(&jetted), bytes_of(&lawful), "{pre:?} off {whole:?}");
                assert_eq!(jet_fire_count_for(&id), before + 1, "{pre:?} off {whole:?} was the jet's");
                cases += 1;
            }
        }
        assert_eq!(cases, 54);
        clear_jets();
    }
}
```

### Searching a text

`Core.Text.Search` (`x0k:implementation/gallowglass/core-text-search`)
holds the two byte operations a search over texts is made of:
`lower_ascii` folds ASCII capitals to lower case, and `contains_bytes` says
whether one text occurs in another. The laws read a byte at a time, a
few evaluator steps a byte over a text of any length. The jets read the
text's bytes once, in one step of the evaluator: `lower_ascii` maps them,
and `contains_bytes` slides the needle's bytes along the hay's. A text is a
nat, so zero has no bytes, where `to_bytes_le` would give it one.

<a name="chunk-search-jet"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#search-jet`</sub>

```rust {#search-jet}
/// A text-as-nat's bytes, low first; none for the empty text.
fn text_bytes_of(text: &crate::value::Nat) -> Vec<u8> {
    if text.is_zero() { Vec::new() } else { text.to_bytes_le() }
}

/// `lower_ascii t`: `t` with each byte `A`..=`Z` raised to its lower case.
fn jet_lower_ascii(args: &[V]) -> Option<V> {
    let [text] = args else { return None };
    let Val::Nat(nat) = &**text else { return None };
    let mut bytes = text_bytes_of(nat);
    if !bytes.iter().any(u8::is_ascii_uppercase) {
        return Some(text.clone());
    }
    bytes.make_ascii_lowercase();
    Some(nat_big(BigUint::from_bytes_le(&bytes)))
}

/// `contains_bytes hay needle`: 1 when `needle`'s bytes occur in `hay`'s, else 0.
fn jet_contains_bytes(args: &[V]) -> Option<V> {
    let [hay, needle] = args else { return None };
    let (Val::Nat(hay), Val::Nat(needle)) = (&**hay, &**needle) else { return None };
    let (hay, needle) = (text_bytes_of(hay), text_bytes_of(needle));
    let found = needle.is_empty() || hay.windows(needle.len()).any(|window| window == needle.as_slice());
    Some(nat_u(u64::from(found)))
}

/// `Core.Text.Search`'s entries, by the `#bind` names of their laws.
pub const SEARCH_JETS: &[(&str, JetFn)] = &[
    ("Core_Text_Search_lower_ascii", jet_lower_ascii),
    ("Core_Text_Search_contains_bytes", jet_contains_bytes),
];
```

The gate holds each jet to its law over every pairing of a set of texts
that walks the contract's edges, with the counter for the law's own pin
required to move on each call, and holds the law alone to the contract's
examples.

<a name="chunk-search-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#search-gate`</sub>

```rust {#search-gate}
#[cfg(test)]
mod search_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Text.Search` and what it uses, as one Plan Assembler text.
    fn search_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, text, search) = (read("nat/jet.gls"), read("text/jet.gls"), read("text/search.gls"));
        let mut program = String::new();
        for (module, source, uses) in [
            ("Core.Nat.Jet", &nat, vec![]),
            ("Core.Text.Jet", &text, vec![("Core.Nat.Jet", nat.as_str())]),
            ("Core.Text.Search", &search, vec![("Core.Nat.Jet", nat.as_str()), ("Core.Text.Jet", text.as_str())]),
        ] {
            let assembled = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &assembled, module).expect("joins");
        }
        load_module(&program).expect("Core.Text.Search loads")
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn ts1_the_jets_answer_what_the_laws_answer() {
        clear_jets();
        let env = search_env();
        assert!(register_table(&env, SEARCH_JETS).missing.is_empty());
        let law = |name: &str| pin(env.get(name).unwrap_or_else(|| panic!("{name} is bound")).clone());
        let (lower, contains) = (law("Core_Text_Search_lower_ascii"), law("Core_Text_Search_contains_bytes"));
        let (lower_id, contains_id) = (crate::seed::compute_pin_id(&lower).unwrap(), crate::seed::compute_pin_id(&contains).unwrap());
        let text = |bytes: &[u8]| nat_big(BigUint::from_bytes_le(bytes));
        let run = |mode, law: &V, args: &[V]| {
            set_jet_mode(mode);
            let answer = force(args.iter().cloned().fold(law.clone(), app)).expect("the law reduces");
            set_jet_mode(JetMode::Off);
            match &*answer { Val::Nat(n) => text_bytes_of(n), other => panic!("a nat: {other:?}") }
        };
        // The contract's own cases, by the laws alone.
        assert_eq!(run(JetMode::Off, &lower, &[text(b"Warm-Main")]), b"warm-main");
        assert_eq!(run(JetMode::Off, &contains, &[text(b"lanes hit main's warm cache"), text(b"warm")]), [1]);
        assert_eq!(run(JetMode::Off, &contains, &[text(b"lanes hit main's warm cache"), text(b"cold")]), Vec::<u8>::new());
        // Every pairing, the jet against the law: empty, one byte, a word's
        // edge, wider than a word, a match at either end, a zero byte
        // inside, capitals beside non-ASCII bytes, and all-high bytes.
        let texts: [&[u8]; 12] = [b"", b"a", b"A", b"warm", b"main", b"WARM-main", b"12345678", b"123456789",
            b"lanes hit main's WARM cache", b"a\0b", "Été ÀB".as_bytes(), &[255; 9]];
        let mut cases = 0;
        for hay in texts {
            let before = jet_fire_count_for(&lower_id);
            assert_eq!(run(JetMode::On, &lower, &[text(hay)]), run(JetMode::Off, &lower, &[text(hay)]), "lower {hay:?}");
            assert_eq!(jet_fire_count_for(&lower_id), before + 1, "lower {hay:?} was the jet's");
            for needle in texts {
                let before = jet_fire_count_for(&contains_id);
                let args = [text(hay), text(needle)];
                assert_eq!(run(JetMode::On, &contains, &args), run(JetMode::Off, &contains, &args), "{needle:?} in {hay:?}");
                assert_eq!(jet_fire_count_for(&contains_id), before + 1, "{needle:?} in {hay:?} was the jet's");
                cases += 1;
            }
        }
        assert_eq!(cases, 144);
        assert!(jet_contains_bytes(&[contains.clone(), text(b"a")]).is_none(), "a hay that is not a nat is the law's");
        assert!(jet_lower_ascii(&[lower.clone()]).is_none(), "a text that is not a nat is the law's");
        clear_jets();
    }
}
```

### Nats, and a text's two halves

Every fold compares nats, and every field it reads names its key by a
text's content: `key "id"` is `text_nat "id"`. Profiled over a plan of
2,723 intents, `Core.Nat.Jet`'s laws and the two `Core.Text.Prim` field
readers were 11–15% of every intent verb's steps. `text_nat` alone was 6–10%:
each call is an `Elim` through the BPLAN gateway, about twenty steps, and a
call that lists the plan makes a quarter of a million of them. These are
the smallest laws there are, so each jet is the law's arithmetic, computed
once.

`Core.Nat.Jet` (`x0k:implementation/gallowglass/corpus-prelude-jets`)
writes each comparison through `Reaver.BPLAN`: `nat_le a b` is
`eq (sub a b) 0`, `nat_lt` the negation of the other way round, `nat_mod n
d` is `n - d·(n/d)`. Each jet computes the law's own expression, so division
by zero answers as the law does: `n/0` is 0, and `nat_mod n 0` is `n`.
`nat_eq` and `nat_le` are the compiler's `nat_eq` and `lte` jets, registered
against these laws' pins too. `band` and `bor` read their first argument
and hand the second back unread, as the laws do. `nat_pow2 n` declines past
the width bound, so the law's refusal stands.

A text is the application of its byte length to its content nat. The
compiler builds `text_len` and `text_nat` as one law each, named
`text_field`, that eliminates its argument and answers the half it wants,
and 0 for anything that is not an application. The jets answer only a
text, the application of one nat to another, and decline anything else to
the law.

Every jet declines an argument that is not a nat (or, for a half, not a
text), so the law answers whatever a jet does not.

Over the same plan, armed, `intents` took 16% fewer steps, `dag` 15% and
`find` 11%. Two of these laws take two arguments the law forces, and in a
fold both are often calls not yet made; the seam forces each in turn
(`x0k:implementation/plan-vm/machine`), so such a call is the jet's rather
than the law's.

<a name="chunk-nat-jets"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#nat-jets`</sub>

```rust {#nat-jets}
fn nat_pair<'a>(args: &'a [V]) -> Option<(&'a crate::value::Nat, &'a crate::value::Nat)> {
    let [a, b] = args else { return None };
    let (Val::Nat(a), Val::Nat(b)) = (&**a, &**b) else { return None };
    Some((a, b))
}

/// `nat_ne a b`: 1 when they differ.
fn jet_nat_ne(args: &[V]) -> Option<V> {
    nat_pair(args).map(|(a, b)| nat_u(u64::from(a != b)))
}

/// `nat_lt a b`: 1 when `a < b`.
fn jet_nat_lt(args: &[V]) -> Option<V> {
    nat_pair(args).map(|(a, b)| nat_u(u64::from(a < b)))
}

/// `nat_ge a b`: 1 when `a >= b`.
fn jet_nat_ge(args: &[V]) -> Option<V> {
    nat_pair(args).map(|(a, b)| nat_u(u64::from(a >= b)))
}

/// `nat_gt a b`: 1 when `a > b`.
fn jet_nat_gt(args: &[V]) -> Option<V> {
    nat_pair(args).map(|(a, b)| nat_u(u64::from(a > b)))
}

/// `nat_min a b`: `a` when `a <= b`, else `b`, the very argument.
fn jet_nat_min(args: &[V]) -> Option<V> {
    let (a, b) = nat_pair(args)?;
    Some(if a <= b { args[0].clone() } else { args[1].clone() })
}

/// `nat_max a b`: `b` when `a <= b`, else `a`, the very argument.
fn jet_nat_max(args: &[V]) -> Option<V> {
    let (a, b) = nat_pair(args)?;
    Some(if a <= b { args[1].clone() } else { args[0].clone() })
}

/// `nat_mod n d`: `n - d·(n/d)`, the law's expression; `n` when `d` is 0.
fn jet_nat_mod(args: &[V]) -> Option<V> {
    let (n, d) = nat_pair(args)?;
    Some(crate::value::nat_val(n.sub_clamped(&d.mul(&n.div(d)))))
}

/// `nat_pow2 n`: `2^n`, declined past the width bound, where the law refuses.
fn jet_nat_pow2(args: &[V]) -> Option<V> {
    let [n] = args else { return None };
    let Val::Nat(n) = &**n else { return None };
    let n = n.small()?;
    (n < crate::eval::nat_width_limit()).then(|| crate::value::nat_val(crate::value::Nat::from(1u64).shl(n)))
}

/// `band a b`: `b` when `a` is 1, else 0; `b` is not read.
fn jet_band(args: &[V]) -> Option<V> {
    let [a, b] = args else { return None };
    let Val::Nat(a) = &**a else { return None };
    Some(if a.small() == Some(1) { b.clone() } else { nat_u(0) })
}

/// `bor a b`: 1 when `a` is 1, else `b`; `b` is not read.
fn jet_bor(args: &[V]) -> Option<V> {
    let [a, b] = args else { return None };
    let Val::Nat(a) = &**a else { return None };
    Some(if a.small() == Some(1) { nat_u(1) } else { b.clone() })
}

/// `bnot a`: 0 when `a` is 1, else 1.
fn jet_bnot(args: &[V]) -> Option<V> {
    let [a] = args else { return None };
    let Val::Nat(a) = &**a else { return None };
    Some(nat_u(u64::from(a.small() != Some(1))))
}

/// `Core.Nat.Jet`'s entries, by the `#bind` names of their laws.
pub const NAT_JETS: &[(&str, JetFn)] = &[
    ("Core_Nat_Jet_band", jet_band),
    ("Core_Nat_Jet_bor", jet_bor),
    ("Core_Nat_Jet_bnot", jet_bnot),
    ("Core_Nat_Jet_nat_eq", jet_nat_eq),
    ("Core_Nat_Jet_nat_ne", jet_nat_ne),
    ("Core_Nat_Jet_nat_le", jet_lte),
    ("Core_Nat_Jet_nat_lt", jet_nat_lt),
    ("Core_Nat_Jet_nat_ge", jet_nat_ge),
    ("Core_Nat_Jet_nat_gt", jet_nat_gt),
    ("Core_Nat_Jet_nat_min", jet_nat_min),
    ("Core_Nat_Jet_nat_max", jet_nat_max),
    ("Core_Nat_Jet_nat_mod", jet_nat_mod),
    ("Core_Nat_Jet_nat_pow2", jet_nat_pow2),
];

/// The half of a text `half` picks: its byte length or its content. Only
/// a text, one nat applied to another, is answered.
fn text_half(args: &[V], content: bool) -> Option<V> {
    let [text] = args else { return None };
    let Val::App(length, nat) = &**text else { return None };
    let (Val::Nat(_), Val::Nat(_)) = (&**length, &**nat) else { return None };
    Some(if content { nat.clone() } else { length.clone() })
}

/// `text_len t`: the text's byte length.
fn jet_text_len(args: &[V]) -> Option<V> {
    text_half(args, false)
}

/// `text_nat t`: the text's content nat.
fn jet_text_nat(args: &[V]) -> Option<V> {
    text_half(args, true)
}
```

The gate holds each jet to its law: every pair of a grid of nats (zero,
one, two, a word's edge either side, a nat past a word, and a large one) for
the two-argument laws, each nat alone for `bnot` and `nat_pow2`, and texts
of no bytes, one byte, a word and more for the halves, armed against
unarmed, with the jet firing on each. A value that is not a nat is the
law's, and a text half asked of a nat answers 0 by the law.

<a name="chunk-nat-gate"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#nat-gate`</sub>

```rust {#nat-gate}
#[cfg(test)]
mod nat_gate {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{clear_jets, force, jet_fire_count_for, set_jet_mode, JetMode};
    use crate::selfhost::{join_assembler, CogCache, CogCompiler};
    use crate::value::pin;

    /// `Core.Nat.Jet` and `Core.Text.Jet`, which binds the text halves, as
    /// one Plan Assembler text.
    fn nat_env() -> Env {
        let root = crate::selfhost::source_root().to_path_buf();
        let core = root.join("substrate/crates/platform/gls/core");
        let read = |path: &str| std::fs::read_to_string(core.join(path)).expect("a Core module");
        let seed = std::fs::read(root.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan");
        let mut compiler = CogCompiler::new(seed, CogCache::shared());
        let (nat, text) = (read("nat/jet.gls"), read("text/jet.gls"));
        let mut program = String::new();
        for (module, source, uses) in [("Core.Nat.Jet", &nat, vec![]), ("Core.Text.Jet", &text, vec![("Core.Nat.Jet", nat.as_str())])] {
            let assembled = compiler.assembler_in_set(source, module, &uses)
                .unwrap_or_else(|error| panic!("{module} compiles: {error}"));
            join_assembler(&mut program, &assembled, module).expect("joins");
        }
        load_module(&program).expect("Core.Nat.Jet loads")
    }

    /// `law` applied to `args`, with jets `mode`, as data.
    fn applied(mode: JetMode, law: &V, args: &[V]) -> serde_json::Value {
        set_jet_mode(mode);
        let answer = force(args.iter().cloned().fold(law.clone(), app)).expect("the law reduces");
        set_jet_mode(JetMode::Off);
        crate::codec::dump_data(&answer).expect("an answer is data")
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn ng1_each_nat_jet_answers_what_its_law_answers() {
        clear_jets();
        let env = nat_env();
        assert!(register_table(&env, NAT_JETS).missing.is_empty());
        assert!(register_table(&env, TEXT_JETS).missing.iter().all(|name| !name.starts_with("Core_Text_Prim")));
        let big = |bits: u32| nat_big(BigUint::from(1u32) << bits);
        let grid = [nat_u(0), nat_u(1), nat_u(2), nat_u(7), nat_u(u64::MAX - 1), nat_u(u64::MAX), big(64),
            nat_big((BigUint::from(1u32) << 200u32) + 12345u32)];
        let mut cases = 0;
        for (name, _) in NAT_JETS {
            let law = pin(env.get(*name).unwrap_or_else(|| panic!("{name} is bound")).clone());
            let id = crate::seed::compute_pin_id(&law).unwrap();
            let unary = matches!(*name, "Core_Nat_Jet_bnot" | "Core_Nat_Jet_nat_pow2");
            let pairs: Vec<Vec<V>> = if unary {
                grid.iter().take(6).map(|a| vec![a.clone()]).collect()
            } else {
                grid.iter().flat_map(|a| grid.iter().map(move |b| vec![a.clone(), b.clone()])).collect()
            };
            for args in pairs {
                if *name == "Core_Nat_Jet_nat_pow2" && matches!(&*args[0], Val::Nat(n) if n.small().is_none_or(|n| n > 4096)) {
                    continue;
                }
                let before = jet_fire_count_for(&id);
                let (jetted, lawful) = (applied(JetMode::On, &law, &args), applied(JetMode::Off, &law, &args));
                assert_eq!(jetted, lawful, "{name} {args:?}");
                assert_eq!(jet_fire_count_for(&id), before + 1, "{name} {args:?} was the jet's");
                cases += 1;
            }
        }
        assert_eq!(cases, 11 * 64 + 6 + 4, "every nat pair for the binary laws, and the small nats alone");
        assert!(jet_nat_ne(&[nat_u(1), app(nat_u(1), nat_u(2))]).is_none(), "a value that is not a nat is the law's");
        assert!(jet_band(&[app(nat_u(1), nat_u(2)), nat_u(1)]).is_none(), "a value that is not a nat is the law's");
        clear_jets();
    }

    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn ng2_a_texts_halves_are_what_the_field_readers_answer() {
        clear_jets();
        let env = nat_env();
        assert!(register_table(&env, TEXT_JETS).missing.iter().all(|name| !name.starts_with("Core_Text_Prim")));
        let text = |bytes: &[u8]| app(nat_u(bytes.len() as u64), nat_big(BigUint::from_bytes_le(bytes)));
        let texts = [text(b""), text(b"i"), text(b"intent/status"), text(&[0xC3; 40])];
        for name in ["Core_Text_Prim_text_len", "Core_Text_Prim_text_nat"] {
            let law = pin(bound_law(env.get(name).unwrap_or_else(|| panic!("{name} is bound"))).clone());
            let id = crate::seed::compute_pin_id(&law).unwrap();
            for t in &texts {
                let before = jet_fire_count_for(&id);
                let (jetted, lawful) = (applied(JetMode::On, &law, &[t.clone()]), applied(JetMode::Off, &law, &[t.clone()]));
                assert_eq!(jetted, lawful, "{name} {t:?}");
                assert_eq!(jet_fire_count_for(&id), before + 1, "{name} {t:?} was the jet's");
            }
            assert_eq!(applied(JetMode::On, &law, &[nat_u(7)]), applied(JetMode::Off, &law, &[nat_u(0)]), "{name} of a nat is the law's 0");
        }
        assert!(jet_text_nat(&[nat_u(7)]).is_none(), "a nat is no text: the law answers it");
        assert!(jet_text_len(&[app(app(nat_u(1), nat_u(2)), nat_u(3))]).is_none(), "nor is an application of an application");
        clear_jets();
    }

    /// A comparison whose two arguments are both calls not yet made is the
    /// jet's: the seam has the machine evaluate each in turn, and remembers
    /// what an argument came to, so the next call holding the same node
    /// finds it evaluated.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn ng3_a_jet_takes_every_forced_argument_that_is_a_call_not_yet_made() {
        clear_jets();
        let env = nat_env();
        assert!(register_table(&env, NAT_JETS).missing.is_empty());
        let law = |name: &str| pin(bound_law(env.get(name).unwrap_or_else(|| panic!("{name} is bound"))).clone());
        let (eq, modulo) = (law("Core_Nat_Jet_nat_eq"), law("Core_Nat_Jet_nat_mod"));
        let id = crate::seed::compute_pin_id(&eq).unwrap();
        let call = |n: u64| app(app(modulo.clone(), nat_u(n)), nat_u(10));
        let data = |v: &V| crate::codec::dump_data(v).expect("data");
        let shared = call(1_234_567);
        set_jet_mode(JetMode::On);
        let before = jet_fire_count_for(&id);
        let answer = force(app(app(eq.clone(), call(7)), shared.clone())).expect("nat_eq reduces");
        set_jet_mode(JetMode::Off);
        assert_eq!(data(&answer), data(&nat_u(1)), "7 mod 10 is 1234567 mod 10");
        assert_eq!(jet_fire_count_for(&id), before + 1, "both arguments were calls, and the jet answered");
        let remembered = crate::eval::jet_cell_weak_head(&shared).expect("the shared argument is remembered");
        assert_eq!(data(&remembered), data(&nat_u(7)));
        clear_jets();
    }
}
```

<a name="chunk-runtime-arming"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#runtime-arming`</sub>

```rust {#runtime-arming}
/// The modules whose laws have run-time jets, each with its table.
pub const RUNTIME_JETS: &[(&str, &[(&str, JetFn)])] = &[
    ("Core.Nat.Jet", NAT_JETS),
    ("Core.Read", READER_JETS),
    ("Core.Fixed", FIXED_POINT_JETS),
    ("Core.Text.Jet", TEXT_JETS),
    ("Core.Map", MAP_JETS),
    ("Core.Json.Text", JSON_TEXT_JETS),
    ("Core.Json", JSON_JETS),
    ("Core.Hash", HASH_JETS),
    ("Core.Text.Prefix", PREFIX_JETS),
    ("Core.Text.Search", SEARCH_JETS),
];

/// The jets of laws another crate writes in Plan Assembler, each with its
/// table. Their rows in [`RUNTIME_PINS`] are held to their texts by that
/// crate's tests, through [`derived_pins`].
pub const REPL_JETS: &[(&str, &[(&str, JetFn)])] = &[("the REPL's checked add", CHECKED_JETS)];

/// Every run-time jet, the modules' then the REPL's.
fn every_jet() -> impl Iterator<Item = &'static (&'static str, JetFn)> {
    RUNTIME_JETS.iter().chain(REPL_JETS).flat_map(|(_, table)| table.iter())
}

/// The compiled laws and selected bindings jointly identify a pin derivation.
/// A new table entry must not reuse a prior derivation that omitted its law.
fn runtime_pin_cache_key(seed: &[u8], program: &str, names: &[&str]) -> String {
    let recipe = serde_json::to_string(names).expect("binding names serialize");
    crate::selfhost::CogCache::key(seed, program, "Runtime.Jets", &format!("#pins/held-and-built/{recipe}"))
}

/// Arm the run-time jets on this thread, once, and turn jets on. The first
/// call answers what bound and what did not; a later call answers nothing,
/// and costs nothing.
///
/// It arms from [`RUNTIME_PINS`], as [`arm_pinned`] does, and reads nothing
/// of `repo`. Deriving the registrations here instead compiled the jetted
/// modules on the thread that then served requests, whenever the cog cache
/// had not seen them: tens of seconds before the first request, and a
/// thread whose evaluator had already run, so that a request's recorded
/// cost depended on whether its server's cache was cold. The derivation is
/// [`runtime_pins`], which the table is tested against.
pub fn arm_runtime_jets(_repo: &std::path::Path) -> Result<Registered, crate::eval::EvalError> {
    Ok(arm_pinned())
}

/// Every registration of a module's run-time jet, derived from the laws
/// checkout `repo`'s sources compile to; remembered in the cog cache by
/// what was compiled.
pub fn runtime_pins(repo: &std::path::Path) -> Result<Vec<HeldPin>, crate::eval::EvalError> {
    use crate::selfhost::{join_assembler, module_closure, CogCache, CogCompiler};
    let seed_path = repo.join("third-party/gallowglass/compiler/dist/Compiler.plan");
    let seed = std::fs::read(&seed_path).map_err(|error| crate::eval::EvalError::InvalidInput {
        context: "run-time jets",
        detail: format!("{}: {error}", seed_path.display()),
    })?;
    let mut compiler = CogCompiler::new(seed, CogCache::shared());
    let source: String = RUNTIME_JETS.iter().map(|(module, _)| format!("use {module}\n")).collect();
    let set = module_closure(&source, "Runtime.Jets", repo)?;
    let mut program = String::new();
    for module in &set {
        let uses: Vec<(&str, &str)> = set.iter()
            .filter(|used| module.deps.contains(&used.name))
            .map(|used| (used.name.as_str(), used.source.as_str()))
            .collect();
        let text = compiler.assembler_in_set(&module.source, &module.name, &uses)?;
        join_assembler(&mut program, &text, &module.name)?;
    }
    let cache = CogCache::shared();
    let names: Vec<&str> = RUNTIME_JETS.iter().flat_map(|(_, table)| table.iter().map(|(name, _)| *name)).collect();
    let key = runtime_pin_cache_key(compiler.seed(), &program, &names);
    let remembered = cache.get(&key)
        .and_then(|held| serde_json::from_slice::<Vec<HeldPin>>(&held.dump).ok());
    Ok(match remembered {
        Some(pins) => pins,
        None => {
            let pins = derived_pins(&program)?;
            if let Ok(bytes) = serde_json::to_vec(&pins) {
                cache.put(&key, &crate::selfhost::CachedBundle::of_bytes(bytes));
            }
            pins
        }
    })
}

/// Register each run-time jet `pins` names, and turn jets on: what bound,
/// and what `pins` did not name.
fn arm(pins: &[HeldPin]) -> Registered {
    let mut armed = Registered::default();
    for (name, jet) in every_jet() {
        let mut bound = false;
        for (_, id, law_name, arity) in pins.iter().filter(|(bind, ..)| bind == name) {
            let Val::Nat(law_name) = &*crate::value::nat_big(BigUint::from_bytes_le(law_name)) else { continue };
            crate::eval::register_jet_shaped(id.clone(), Some((law_name.clone(), BigUint::from(*arity))), *jet);
            if let Some(args) = jet_args(name) {
                crate::eval::set_jet_args(id, args);
            }
            bound = true;
        }
        if bound { armed.bound.push((*name).to_string()) } else { armed.missing.push((*name).to_string()) }
    }
    crate::eval::set_jet_mode(crate::eval::JetMode::On);
    armed
}

/// `arm_runtime_jets` for a host that runs bodies: what did not arm, worded
/// for the host to report through its own channel, or `None` when everything
/// armed (and on every later call on the thread). The host goes on either
/// way: its bodies answer by their laws.
pub fn arm_for_bodies(repo: &std::path::Path) -> Option<String> {
    match arm_runtime_jets(repo) {
        Ok(armed) if armed.missing.is_empty() => None,
        Ok(armed) => Some(format!("run-time jets did not bind: {:?}", armed.missing)),
        Err(error) => Some(format!("run-time jets not armed: {error}")),
    }
}

/// The run-time jets' registrations as the sources this crate was built
/// beside compile them: each `#bind` name, its pin id, the law's name and
/// its arity. A host with no checkout arms from these.
pub const RUNTIME_PINS: &[(&str, &str, &str, u64)] = &[
    ("Core_Nat_Jet_band", "b18cf02442c4a4f464d6b221842007b44ccde2e86a76cd06d41ff617cbcc7c10", "band", 2),
    ("Core_Nat_Jet_bor", "f544ad42913c76ca5a442703433f8224c88924a60fedd2c92c55843d96738102", "bor", 2),
    ("Core_Nat_Jet_bnot", "bf46dd8e95470f65f7cc53e9d8d2943bdb1138c0f5acaa3d795f2f95687150a6", "bnot", 1),
    ("Core_Nat_Jet_nat_eq", "3a8f2a2a13930da296bbdb1b974f120d1300f59bf236080cd4906c8731f2fcfa", "nat_eq", 2),
    ("Core_Nat_Jet_nat_ne", "b1f9e490666bd42adc0fe36174fd102a6ba0b66f0827ff0e7436d969b3965dea", "nat_ne", 2),
    ("Core_Nat_Jet_nat_le", "f0460b54d21444c13dadbcb7c228b893c5bd431d26756e19d51756deab516e54", "nat_le", 2),
    ("Core_Nat_Jet_nat_lt", "541ad1fc1c5e1cb4f19600886f1550e628f7fa044b3d7905a0225eaa609144f5", "nat_lt", 2),
    ("Core_Nat_Jet_nat_ge", "8892c46f42f699510881e666be21ae17c586ff813588558d7f25c6198d8e9bb5", "nat_ge", 2),
    ("Core_Nat_Jet_nat_gt", "a14f498170cd54fb003e6764e8fda0ad139f5028dfbcb2329a2cfbdd3e351a7a", "nat_gt", 2),
    ("Core_Nat_Jet_nat_min", "309ed11c4ebac98f61615fa7c48d5bcadfdf6eceb6c1ea05f194a5943cc70404", "nat_min", 2),
    ("Core_Nat_Jet_nat_max", "f34c344335807cccdb9befe65fd09f3e1d6eee112054761a95a0894665482f25", "nat_max", 2),
    ("Core_Nat_Jet_nat_mod", "9d4ae1a3bff490adbed267698b37a343b168f58f475feef7c17be297d0e076bb", "nat_mod", 2),
    ("Core_Nat_Jet_nat_pow2", "df53f52990cdd29a155ff8bb6f98bc26ee862a35a6853b4b87354e1d9b39886c", "nat_pow2", 1),
    ("Core_Read_json_read_from", "586a2d245a61ff3cf9d1866ed90fbe2b2880f5c68c308f38bf79a51953a40477", "json_read_from", 2),
    ("Core_Read_marker_payload", "b2734c3ae0fd58ad827a2901d407951472b80c0f8c6df140cb57642c96fffe0c", "marker_payload", 2),
    ("Core_Read_rd_find", "db258e8ab778c6d17d712b6c6e2e2c64aee3baeb913e767a5092b97a3647da26", "rd_find", 4),
    ("Core_Read_rd_find_back", "2fb80577ef4a275bd6772e852c03bb8e3742d9375c5e8840bdc2abf5d7f5e2e1", "rd_find_back", 4),
    ("Core_Read_json_last_object", "81082c4e5cf18e2ffea2ba0f93441c3f86c7e8deeb9a209f35d056f3e2c253ed", "json_last_object", 1),
    ("Core_Fixed_fixed_point", "2b8e9c199d5b4e8e17a4d444e6d131b8aee2c3fa836090921bd4d73a0bf7ec3a", "fixed_point", 3),
    ("Core_Fixed_fixed_point_add", "e68fbd507efc09606713e915820a5f7da4e631e8284103ea550bce3fbd6abac4", "fixed_point_add", 2),
    ("Core_Fixed_fixed_point_sub", "0dc20d5b210a90ca9c5224eb05e0d4f138cb901c1aa941f48a9dcb2b7aed3099", "fixed_point_sub", 2),
    ("Core_Fixed_fixed_point_mul", "6f2a899954044566e0ad7806ea188413ebfb090bf1546ffbab299ba89872437c", "fixed_point_mul", 2),
    ("Core_Fixed_fixed_point_div", "cd62518aa607327c620407e61569cac90be730dbe95f18e7c67745a9aca0967c", "fixed_point_div", 2),
    ("Core_Fixed_fixed_point_cmp", "04495bb692df04ec1df762b2f6e216e8fc0509e1023f31dffa247ec7de938853", "fixed_point_cmp", 2),
    ("Core_Fixed_fixed_point_min", "7c236147099eed89ca6faa0c7a3467f6145194263867a8b8a81d329025a70624", "fixed_point_min", 2),
    ("Core_Fixed_fixed_point_max", "491d8a1b41e9f3a5dfc48b31dd75e63d419343bad939634f6e270e011c2feb75", "fixed_point_max", 2),
    ("Core_Text_Jet_nat_byte_at", "17de9889a5979dac453925615f617240cbe5934202e36d6b7ed2fe57f46a4f9d", "nat_byte_at", 2),
    ("Core_Text_Jet_text_after_last_byte", "c1afa0b7aa409bfcaed2d6710ae62bdeb0e833af49e92af9b78015145ec8a74a", "text_after_last_byte", 2),
    ("Core_Text_Jet_nat_bytes", "698dd86dcbd7ba57d06a9f04adf0d8b2c7950e8c9b4b26dbf947ac58a335be1f", "nat_bytes", 1),
    ("Core_Text_Prim_text_len", "df51643e7aecda7e5234caee125c78a58810a25b48ef3d7d187f2570d6b02581", "text_field", 1),
    ("Core_Text_Prim_text_nat", "9d36048f9b7860ae03400d6f3e5a6cf58a49203ca7318d16912b04f7cfe4ec6e", "text_field", 1),
    ("Core_Map_map_put", "c54d5dd210e6674093292709bbc3e7395bf2adb38d09bac8b98c9ad66fa2f598", "map_put", 3),
    ("Core_Map_map_get", "203b219189a1daefce836ee5f2d0b8cfe719e4e5566f5710f19a9d42a1bb9ee7", "map_get", 3),
    ("Core_Map_map_has", "22fe61724fe02574517b559c5cce7223bc068653c638f0210610d149b5abf03e", "map_has", 2),
    ("Core_Json_Text_json_text", "33f9ec62bc25e2161b7807d19d289d967728f5e66e8b926b6f793c1afa5e21db", "json_text", 1),
    ("Core_Json_Text_out_string", "ec8cbce282884fc441ff5485c60d344d7e4ee53435dde6c39423ca30a6a334fb", "out_string", 2),
    ("Core_Json_lookup", "82e3547afc07bf9dd519b7fde7f261afccc349221100215fd75bbdfc01414e8c", "lookup", 2),
    ("Core_Json_holds", "4151dd471666267354d9fa2aec28b8bfad69507167a8544f5ffac71a5e649ad4", "holds", 2),
    ("Core_Json_field", "46e1a0ade3e9f6bafb3693d830cc1e9e6e8e414e3f1631d13f1f5fc6d25b80f5", "field", 2),
    ("Core_Json_has", "71040db287edf3d19761c6fe886a14d476edf6083932d1c3cf0b58ea0445c325", "has", 2),
    ("Core_Json_str_field", "aee29bedb0934c6230e43b71384a5854b2db88652ddc6cf804454ecd2c8b57cc", "str_field", 2),
    ("Core_Json_num_field", "3d56ccdb0031ba76e5d8b3416418e1f466eedfec814991ab4016260304c4b548", "num_field", 2),
    ("Core_Json_bool_field", "355425e11174ab5618f69db991cc2e834b894da192544f4a998fc9dfa718f1db", "bool_field", 2),
    ("Core_Hash_blake3", "6c350c8c12f6a22466d83b8d9d1a8b52f7ec23733593ca2d7a8074dcb5cbd491", "blake3", 2),
    ("Core_Hash_sha256", "d05d9645945289b83bfe27365bbeaaf0fd01631094ab38a470b0c98c32fcbf51", "sha256", 2),
    ("Core_Text_Prefix_strip_prefix", "bf74f91b40e478929b1b7ee97a71a0ccc6a408de156d73c9c62a3ea549fed067", "strip_prefix", 2),
    ("Core_Text_Search_lower_ascii", "39b38ffa224db303bcaf059a11fc7ec9888c53729eab0df041ae55ebd1a2771b", "lower_ascii", 1),
    ("Core_Text_Search_contains_bytes", "dbe3e2c52e166fa8c955beccf2dc5c7c9641af00760e2ccc61ecece3c11a5864", "contains_bytes", 2),
    ("add", "af3815a1866859fcca6762c067d0d165559826f9b4d9b3b07485a4c477b45070", "add", 2),
];

/// Arm the run-time jets on this thread, once, from [`RUNTIME_PINS`], and
/// turn jets on: no checkout, no compile, nothing read. A jet is keyed by
/// its law's pin, so a body compiled from other library sources than these
/// holds other pins and answers by its laws, as it would unarmed.
pub fn arm_pinned() -> Registered {
    if crate::eval::mark_runtime_jets_armed() {
        return Registered::default();
    }
    let pins: Vec<HeldPin> = RUNTIME_PINS.iter()
        .map(|(bind, id, law, arity)| (bind.to_string(), id.to_string(), law.as_bytes().to_vec(), *arity))
        .collect();
    arm(&pins)
}

/// [`arm_pinned`] for a host that runs bodies: what did not arm, worded for
/// the host to report, or `None` when everything armed and on every later
/// call on the thread.
pub fn arm_pinned_for_bodies() -> Option<String> {
    let armed = arm_pinned();
    (!armed.missing.is_empty()).then(|| format!("run-time jets did not bind: {:?}", armed.missing))
}

#[cfg(test)]
mod pinned_registrations {
    use super::*;

    /// The table is what the checkout derives, entry for entry; a library
    /// law that changed moves its pin, and this names the table to paste.
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: compiles through the host's shared cog cache")]
    fn the_pinned_registrations_are_what_the_sources_compile_to() {
        let derived = runtime_pins(&crate::selfhost::source_root()).expect("the run-time jets' modules compile");
        let derived: Vec<(String, String, String, u64)> = derived.into_iter()
            .map(|(bind, id, law, arity)| (bind, id, String::from_utf8(law).expect("a law's name is text"), arity))
            .collect();
        let pinned: Vec<(String, String, String, u64)> = RUNTIME_PINS.iter()
            .map(|(bind, id, law, arity)| (bind.to_string(), id.to_string(), law.to_string(), *arity)).collect();
        let table: String = derived.iter()
            .map(|(bind, id, law, arity)| format!("    ({bind:?}, {id:?}, {law:?}, {arity}),\n")).collect();
        // The REPL's rows are held to its text by its own tests.
        let repl: Vec<&str> = REPL_JETS.iter().flat_map(|(_, table)| table.iter().map(|(name, _)| *name)).collect();
        let modules: Vec<_> = pinned.iter().filter(|(bind, ..)| !repl.contains(&bind.as_str())).cloned().collect();
        assert_eq!(modules, derived, "RUNTIME_PINS in jets.md is stale; its modules' rows should read:\n{table}");
        let jets: Vec<&str> = every_jet().map(|(name, _)| *name).collect();
        for jet in &jets {
            assert!(pinned.iter().any(|(bind, ..)| bind == jet), "{jet} has a registration");
        }
        assert_eq!(pinned.len(), jets.len(), "a law has one pin, as a bundle holds it and as a seed does");
    }
}

/// One jetted law's registration: its `#bind` name, its pin id as a bundle
/// holds it, and the law's own name bytes and arity.
pub type HeldPin = (String, String, Vec<u8>, u64);

/// Load a Plan Assembler text and derive the registration of every run-time
/// jet whose law it binds.
pub fn derived_pins(program: &str) -> Result<Vec<HeldPin>, crate::eval::EvalError> {
    let env = crate::assembler::load_module(program).map_err(|error| {
        crate::eval::EvalError::InvalidInput { context: "run-time jets", detail: error.to_string() }
    })?;
    let mut pins = Vec::new();
    for (bind, _) in every_jet() {
        let Some(law) = env.get(*bind).map(bound_law) else { continue };
        // One law, the two ways a host holds it: as a bundle out of the
        // cog cache, and as a seed or a loaded module does. A pin id is
        // taken over the value's canonical seed, so both give one id.
        let mut ids = Vec::new();
        for held in [as_a_bundle_holds_it(law)?, law.clone()] {
            let Val::Law { arity, name, .. } = &*held else { continue };
            let (Val::Nat(name), Some(arity)) = (&**name, u64::try_from(arity).ok()) else { continue };
            let id = crate::seed::compute_pin_id(&crate::value::pin(held.clone()))?;
            if !ids.contains(&id) {
                pins.push(((*bind).to_string(), id.clone(), name.big().to_bytes_le(), arity));
                ids.push(id);
            }
        }
    }
    Ok(pins)
}

/// A loaded law as a bundle out of the cog cache holds it: pinned, through
/// the codec's dump and back, and unpinned again.
fn as_a_bundle_holds_it(law: &V) -> Result<V, crate::eval::EvalError> {
    let held = crate::codec::load_full(&crate::codec::dump_full(&crate::value::pin(law.clone()))?)?;
    match &*held {
        Val::Pin { inner, .. } => Ok(inner.clone()),
        _ => Err(crate::eval::EvalError::InternalInvariant("a pin came back from the codec unpinned")),
    }
}
```

## The REPL's checked add

A form's `add` is the REPL's checked one
(`x0k:implementation/platform/repl-compile`): two numbers add as the
machine adds them, an `Int` on either side gives an `Int` of the sum, and
anything else throws `add: takes Nats or Ints`. It is about ten law calls
(`Kind` of each side, `Summed`, `Number` of each, the compares), and a
program's loops add on every turn: a counting loop's turn cost 1.15e5
instructions with it, against 4.2e4 with the machine's own `Add`. With
the jet, and the seam finding it by the pin node
(`x0k:implementation/plan-vm/machine`, "Finding the jet costs a pointer
lookup"), a turn costs 4.81e4.

**What holds:** for two numbers the jet answers their sum, the law's
answer, in one step of the evaluator. Given an `Int`, or anything that is
not a number, it declines, so the `Int` sum and the throw stay the law's.
The law is the REPL's, written in Plan Assembler in `x0k-repl-session`,
and stays there; this crate holds the jet, its table (`REPL_JETS`) and its
row in [`RUNTIME_PINS`], so every host that arms the run-time jets arms
it. The REPL's tests hold the row to the law's text and the jet to the
law (`x0k:implementation/platform/repl-compile`, "The checked add's
jet"); x0k-run's `a_loop_turn_costs_under_its_bound`
(`x0k:implementation/platform/run`) holds the turn's cost.

<a name="chunk-checked-add"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#checked-add`</sub>

```rust {#checked-add}
/// `add a b`, the REPL's checked add, for two numbers: their sum. An `Int`
/// on either side, or anything else, is the law's to answer.
fn jet_checked_add(args: &[V]) -> Option<V> {
    let [a, b] = args else { return None };
    let (Val::Nat(a), Val::Nat(b)) = (&**a, &**b) else { return None };
    Some(crate::value::nat_val(a.add(b)))
}

/// The checked add's entry, by its `#bind` name in the REPL's text.
pub const CHECKED_JETS: &[(&str, JetFn)] = &[("add", jet_checked_add)];
```

## What each jet promises: its answer, its edges, its cost

The gates above hold each jet to its law. This section writes down what they
hold it to, one row per registered jet, so that a second implementation finds
the whole promise in one place: the answer, every input on which the jet
hands the application back to its law, and the cost the jet must meet.

Three rules apply to every row, and the rows do not repeat them:

- **An argument the seam cannot normalize declines.** One that errors, or one
  that spends `JET_ARG_STEP_BUDGET` steps, is handed back unforced, and the law
  answers as if no jet were registered (`machine.md`, "Jets").
- **The seam's work is the run's.** Every step the seam takes normalizing an
  argument, fired or declined, is charged to the run that met the call and
  bounded by what is left of its budget; one stopped by that budget refuses
  the run with the budget's `ResourceLimit` rather than declining. A jet's
  cost row below is what it costs past that normalization.
- **A decline is never an answer.** Where a row says *declines*, the law runs.
  If the law refuses, that refusal is the answer, and a jet that answered
  anything there would be a red under the canary. A second implementation may
  answer a declined input natively, but only with the law's answer, refusal
  included.
- **A law's resource limit is not an answer.** The contract holds modulo
  resource limits (`contract.md`), so a jet may answer where its interpreted
  law would exhaust the step budget or the work stack. `lte` on two nats near
  2^64 is the standing example.

The cost column is a bound a conforming jet meets. For a nat, `n` is its width
in machine words. For a text, `n` is its length in bytes. The interpreted
law's cost is given beside it, because that cost is why the jet exists.
*Refuses k* names `Core.Fixed`'s refusal code `k`: 1 a malformed argument,
2 scales that differ, 3 a zero divisor, 4 an intermediate past `i128`, and
5 a result past `i128`.

| jet (`#bind`) | answer | declines, and the law then | jet cost | law, interpreted | held by |
|---|---|---|---|---|---|
| `Compiler_nat_byte_len n` | the bytes `n` occupies; 0 for 0 | a non-nat: the law's `Elim` answers | O(1): the bit length is stored | O(n²): one whole-nat shift per byte | j2, emission |
| `Compiler_lte m n` | 1 when `m ≤ n`, else 0 | a non-nat on either side: the law answers | O(n): one bignat compare | O(min(m, n)) Peano levels, exponential in the width; a resource refusal near 2^64 | j3, j4, j5, emission |
| `Compiler_nat_eq m n` | 1 when `m = n`, else 0 | as `lte` | O(n) | as `lte` | j3, emission |
| `Compiler_byte_at c i` | byte `i` of `c`; 0 past its end | a non-nat; `i ≥ 2^61`, whose bit offset `8 i` is past a word: the law's `Rsh` **refuses** (contract P3, D-036 proposed) | O(1): one word read | O(n) per byte: a whole-content shift | j6, emission |
| `Core_Text_Jet_nat_byte_at n i` | byte `i` of `n` | a non-nat; `i ≥ 2^61 − 1`, where the law's second shift, `8 (i + 1)`, is past a word: the law **refuses** | O(1) | O(n) per byte | tj1, tj2 |
| `Core_Text_Jet_text_after_last_byte s t` | the suffix of `t` after its last byte `s`; `t` itself when there is none | `s ≥ 256`, which no byte equals, so the law answers `t`; `s` not a nat, which the law reads as 0; a value that is not a text, or whose content is longer than its length: the law answers; a length past `MAX_TEXT_BYTES` (1 MiB): the law answers, slowly | O(n): one materialization, one scan | O(n) byte reads, O(n²) with no byte jet armed | tj4, tj2 |
| `Core_Text_Jet_nat_bytes n` | the bytes `n` occupies; 0 for 0 | a non-nat: the law answers | O(1): the bit length is stored | O(n²): one whole-nat division per byte, and a frame per byte | tj5 |
| `Core_Text_Search_lower_ascii t` | `t` with each byte `A`–`Z` raised by 32; `t` itself when it holds none | a non-nat: the law answers | O(n): one materialization, one map | O(n) byte reads and O(n log n) words, by halves; O(n²) words to measure the text | ts1 |
| `Core_Text_Search_contains_bytes h s` | 1 when the bytes of `s` occur in those of `h`; 1 for the empty `s`; else 0 | a non-nat on either side: the law answers | O(n·m) at worst, O(n) on text: one materialization, one sliding compare | O(n·m) byte reads at worst; O(n²) words to measure the texts | ts1 |
| `Core_Fixed_fixed_point s m c` | the canonical `(0 s m c)` | everything the law refuses (refuses 1): `s > 1`, `c > 38`, a negative zero, `m` past 2^127 − 1 when positive or 2^127 when negative; and a field that is not a nat, which the law reads as 0 (N2) and answers | O(1): `i128` | O(1): nats of at most 128 bits | fx2, fx3 |
| `Core_Fixed_fixed_point_add a b`, `…_sub` | the sum or difference at the shared scale | refuses 1, 2, 5; an operand field that is not a nat, which the law reads as 0 and may answer (so for every row below) | O(1) | O(1) | fx2, fx3 |
| `Core_Fixed_fixed_point_mul a b` | the product, truncated toward zero, at the scale | refuses 1, 2; 4 when the coefficients' product leaves `i128` before the scale divides it back; 5 | O(1) | O(c): `10^c` by recursion, `c ≤ 38` | fx2, fx3 |
| `Core_Fixed_fixed_point_div a b` | the quotient, truncated toward zero | refuses 1, 2, 3; 4 when the dividend times `10^c` leaves `i128`; 5 for `i128::MIN / −1` | O(1) | O(c) | fx2, fx3 |
| `Core_Fixed_fixed_point_cmp a b` | 0, 1 or 2 for less, equal, greater | refuses 1, 2 | O(1) | O(1) | fx2, fx3 |
| `Core_Fixed_fixed_point_min a b`, `…_max` | one of its arguments, itself; a tie keeps the left | refuses 1, 2 | O(1) | O(1) | fx2, fx3 |
| `Core_Read_json_read_from src pos` | `JsonRead value`, or `JsonRefused at` where reading stopped, `at = pos` for a start past the end | a non-text; content longer than its length; `pos` past a machine word | O(n + Σ dᵢ²), `dᵢ` each integer literal's digit count: decimal to binary is schoolbook | O(n) byte reads, each a whole-text shift unjetted | reader gate |
| `Core_Read_marker_payload src m` | `Marked` with the trimmed rest of the last line that starts with `m`, else `Unmarked` | either argument not a text | O(n) | O(n) byte reads | reader gate |
| `Core_Read_rd_find b src pos stop` | the first `b` in `[pos, stop)`, else `stop` | `b > 255` (the law's past-the-end 256); a non-text; `pos` or `stop` past a word | O(n): **the whole text is materialized on every call**, whatever `stop − pos` is | O(stop − pos) byte reads | reader gate |
| `Core_Read_rd_find_back b src pos stop` | just past the last `b` in `[pos, stop)`, else `pos` | as `rd_find` | O(n), as `rd_find` | O(stop − pos) byte reads | reader gate |
| `Core_Read_json_last_object src` | the value read from the last `{` that parses to the end of the unfenced, trimmed reply, else the whole reply's read | a non-text; content longer than its length | O(min(D, 64) · n + Σ dᵢ²) for nesting depth `D`: each `{` is tried from the end until one reads, and a read fails by depth 64 | the same tries, by byte reads | reader gate |
| `add a b` (the REPL's checked add, `CHECKED` in x0k-repl-session) | `a + b` for two numbers | an `Int` (`2 n`) on either side: the law answers an `Int` of the sum; anything else: the law **throws** `add: takes Nats or Ints` | O(n): one bignat add | about ten law calls, 8e4 instructions on x0k-run | the REPL's `the_checked_adds_jet_answers_what_its_law_answers`, x0k-run's `a_loop_turn_costs_under_its_bound` |

`Compiler_byte_at` is the one row whose jet broke its edge. Until
2026-10-04 it answered 0 where its law refuses (its jet, above, and D-036).

Three of the costs are easy to get wrong:

- **Integer literals are quadratic in their digit count.** `json_read_from`
  converts each decimal literal with `num-bigint`'s schoolbook radix
  conversion: one multiply-add of the whole accumulated value per 19 digits.
  The law accumulates one digit at a time, which is no better. A
  subquadratic conversion would meet the bound, and so would this one.
- **`rd_find` is linear in the whole text, not in its window.** The jet
  reads its text argument into bytes before scanning, so a law that calls it
  repeatedly over one long text pays the text's length each time. This is
  measured and stated, not fixed here. A fix belongs with the reader's text
  representation, not in this jet.
- **`json_last_object` is linear, with a constant up to 64.** Each `{` from
  the end starts a fresh read, and the depth limit stops a read 64 levels
  down. So a byte is read at most once for each `{` that encloses it within
  64 levels. A reply nested 63 deep, with junk after it, is the worst case
  (measured below).

### Measured

`cost_probe_prints_time_against_size` (below) times the bignat primitives,
and the jets whose cost depends on their input's size, at four sizes a
factor of four apart. Each time is the least of three runs. The probe calls
each jet directly, without the seam, so a jet's figure is its own cost. The
exponent is the log of the time ratio over the log of the size ratio, so 1
is linear and 2 is quadratic.

It ran twice on arca (AMD Ryzen 9 9950X) on 2026-10-04, at a load average of
12 to 19, in the workspace's optimized dev profile, and the two runs agree
except for the scatter noted below. Each row gives the time at the largest
size and the exponent across the whole range, from the smallest size to 64
times it. The superlinear rows give the exponent of each step too.

| operation | sizes | time at the largest | exponent | bound |
|---|---|---|---|---|
| `Add` | 4,096 – 262,144 words | 175 µs | 0.86 | O(n) |
| `Sub` | 4,096 – 262,144 words | 145–175 µs | 1.04–1.24 | O(n) |
| `Inc` | 4,096 – 262,144 words | 60 µs | 0.96 | O(n) |
| `Eq`, equal operands | 4,096 – 262,144 words | 93 µs | 1.07 | O(n) |
| `Cmp`, equal operands | 4,096 – 262,144 words | 117 µs | 1.00 | O(n) |
| `Lsh x 1000` | 4,096 – 262,144 words | 93 µs | 0.99 | O(n) |
| `Rsh x 1000` | 4,096 – 262,144 words | 112 µs | 1.01 | O(n) |
| `Mul`, equal widths | 1,024 – 65,536 words | 66 ms | 1.48 (steps 1.47, 1.49, 1.47) | O(n^1.47) |
| `Div`, 2w words by w | w = 256 – 16,384 | 219 ms | 1.99 (steps 1.97, 2.00, 2.00) | O(n · m) |
| `Mod`, 2w words by w | w = 256 – 16,384 | 219 ms | 1.99 | O(n · m) |
| `nat_byte_len` jet | 4,096 – 262,144 words | under 0.1 µs | 0 | O(1) |
| `byte_at` jet, the last byte | 4,096 – 262,144 words | under 0.05 µs | 0 | O(1) |
| `lte` jet, equal operands | 4,096 – 262,144 words | 65 µs | 1.03 | O(n) |
| `text_after_last_byte` jet, no separator | 16 KiB – 1 MiB | 693 µs | 1.01 | O(n) |
| `json_read_from` jet, an array of integers | 16 KiB – 1 MiB | 36 ms | 1.00 | O(n) |
| `json_read_from` jet, one integer literal | 4,096 – 262,144 digits | 40 ms | 1.86 (steps 1.72, 1.88, 1.97) | O(d²) |
| `marker_payload` jet, the marker on the last line | 16 KiB – 1 MiB | 710 µs | 1.00 | O(n) |
| `rd_find` jet, an 8-byte window | 16 KiB – 1 MiB | 377 µs | 0.98 | O(n) |
| `json_last_object` jet, 63 deep under junk | 16 KiB – 1 MiB | 4.0 s | 1.00 | O(64 · n) |

Read the linear rows by their whole-range exponent. Above 16 Ki words their
step exponents scatter from 0.2 to 1.8, in both runs and at the same sizes. That is where an operand stops fitting in cache and each
answer is allocated on fresh pages, so the scatter is the memory system,
not the algorithm. `Mul` measures Toom-3's log₃ 5 ≈ 1.465. `Div` is
quadratic, as Knuth's algorithm D is. Decimal conversion is quadratic too,
and its step exponents approach 2 as the schoolbook term takes over.

The adversarial `json_last_object` row is linear, but each byte costs
3.8 µs, against 34 ns a byte for a plain read. At the transport's 1 MiB text
bound that is 4 s for one call. A reply a model writes does not look like
this input. A hostile reply can, so a host that reads untrusted replies
should budget for it.

<a name="chunk-jet-cost-probe"></a><sub>[`src/jets.rs`](../../crates/x0k-plan/src/jets.rs) · `#jet-cost-probe`</sub>

```rust {#jet-cost-probe}
#[cfg(test)]
mod cost_probe {
    //! Time against input size, for the contract's cost column. Ignored by
    //! default; run it alone, in this workspace's optimized dev profile:
    //!   tools/heavy bench -- cargo test -p x0k-plan --lib cost_probe -- --ignored --nocapture
    use super::*;
    use crate::eval::force;
    use crate::value::{pin, str_nat};
    use std::time::{Duration, Instant};

    /// The least of three timings: the run a loaded host disturbed least.
    fn least(mut run: impl FnMut()) -> Duration {
        (0..3)
            .map(|_| {
                let at = Instant::now();
                run();
                at.elapsed()
            })
            .min()
            .expect("three runs")
    }

    /// A pseudorandom natural of exactly `words` words (splitmix64).
    fn wide(words: usize, seed: u64) -> BigUint {
        let mut state = seed;
        let mut bytes = Vec::with_capacity(words * 8);
        for word in 0..words {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            if word + 1 == words {
                z |= 1 << 63;
            }
            bytes.extend(z.to_le_bytes());
        }
        BigUint::from_bytes_le(&bytes)
    }

    /// `(<66> (name args…))`, built afresh: a saturated application is
    /// updated in place when it is forced, so a reused one would time a read.
    fn prim(name: &str, args: &[V]) -> Duration {
        least(|| {
            let spine = args.iter().fold(nat_big(str_nat(name)), |spine, arg| app(spine, arg.clone()));
            force(app(pin(nat_u(66)), spine)).expect("the primitive answers");
        })
    }

    fn jet(jet: JetFn, args: &[V]) -> Duration {
        least(|| {
            jet(args).expect("the jet answers");
        })
    }

    /// One printed row per size, with the exponent the step from the
    /// previous size implies.
    fn series(what: &str, unit: &str, sizes: &[usize], mut time: impl FnMut(usize) -> Duration) {
        let mut last: Option<(usize, f64)> = None;
        for &size in sizes {
            let t = time(size).as_secs_f64();
            let slope = match last {
                Some((s0, t0)) => format!("{:.2}", (t / t0).ln() / (size as f64 / s0 as f64).ln()),
                None => "-".to_string(),
            };
            println!("{what:<34} {size:>9} {unit:<6} {:>14.1} us   exponent {slope}", t * 1e6);
            last = Some((size, t));
        }
    }

    #[test]
    #[ignore = "a measurement, not a check: run it alone under tools/heavy bench"]
    fn cost_probe_prints_time_against_size() {
        let n = |words: usize, seed: u64| nat_big(wide(words, seed));
        let linear = [1 << 12, 1 << 14, 1 << 16, 1 << 18];
        series("Add x y", "words", &linear, |w| prim("Add", &[n(w, 1), n(w, 2)]));
        series("Sub x y", "words", &linear, |w| prim("Sub", &[n(w, 1), n(w, 2)]));
        series("Inc x", "words", &linear, |w| prim("Inc", &[n(w, 1)]));
        series("Eq x x (equal, worst)", "words", &linear, |w| prim("Eq", &[n(w, 1), n(w, 1)]));
        series("Cmp x x (equal, worst)", "words", &linear, |w| prim("Cmp", &[n(w, 1), n(w, 1)]));
        series("Lsh x 1000", "words", &linear, |w| prim("Lsh", &[n(w, 1), nat_u(1000)]));
        series("Rsh x 1000", "words", &linear, |w| prim("Rsh", &[n(w, 1), nat_u(1000)]));
        series("Mul x y (equal widths)", "words", &[1 << 10, 1 << 12, 1 << 14, 1 << 16], |w| {
            prim("Mul", &[n(w, 1), n(w, 2)])
        });
        series("Div x y (2w by w words)", "words", &[1 << 8, 1 << 10, 1 << 12, 1 << 14], |w| {
            prim("Div", &[n(2 * w, 1), n(w, 2)])
        });
        series("Mod x y (2w by w words)", "words", &[1 << 8, 1 << 10, 1 << 12, 1 << 14], |w| {
            prim("Mod", &[n(2 * w, 1), n(w, 2)])
        });

        series("jet nat_byte_len", "words", &linear, |w| jet(jet_nat_byte_len, &[n(w, 1)]));
        series("jet byte_at (last byte)", "words", &linear, |w| {
            jet(jet_byte_at, &[n(w, 1), nat_u((w * 8 - 1) as u64)])
        });
        series("jet lte x x (equal, worst)", "words", &linear, |w| jet(jet_lte, &[n(w, 1), n(w, 1)]));

        let bytes = [1 << 14, 1 << 16, 1 << 18, 1 << 20];
        series("jet text_after_last_byte (none)", "bytes", &bytes, |len| {
            jet(jet_text_after_last_byte, &[nat_u(58), reader_text_value(&vec![b'a'; len])])
        });
        series("jet json_read_from [12345,…]", "bytes", &bytes, |len| {
            let mut text = b"[".to_vec();
            while text.len() + 7 < len {
                text.extend_from_slice(b"12345, ");
            }
            text.extend_from_slice(b"1]");
            jet(jet_json_read_from, &[reader_text_value(&text), nat_u(0)])
        });
        series("jet json_read_from (one integer)", "digits", &[1 << 12, 1 << 14, 1 << 16, 1 << 18], |digits| {
            let text: Vec<u8> = (0..digits).map(|i| b"123456789"[i % 9]).collect();
            jet(jet_json_read_from, &[reader_text_value(&text), nat_u(0)])
        });
        series("jet marker_payload (last line)", "bytes", &bytes, |len| {
            let mut text = Vec::with_capacity(len);
            while text.len() + 16 < len {
                text.extend_from_slice(b"some prose line\n");
            }
            text.extend_from_slice(b"MARK: payload");
            jet(jet_marker_payload, &[reader_text_value(&text), reader_text_value(b"MARK:")])
        });
        series("jet rd_find (window of 8 bytes)", "bytes", &bytes, |len| {
            let mut text = vec![b'a'; len];
            text[3] = b'{';
            jet(jet_rd_find, &[nat_u(u64::from(b'{')), reader_text_value(&text), nat_u(0), nat_u(8)])
        });
        series("jet json_last_object (63 deep, junk)", "bytes", &bytes, |len| {
            // 63 levels, each a wide array before the nested object, and a
            // byte after the last that no read accepts: every `{` is tried,
            // and each try reads down to the depth limit or the junk.
            let width = (len / 63 / 2).max(1);
            let mut text = Vec::with_capacity(len + 64 * 16);
            for _ in 0..63 {
                text.extend_from_slice(b"{\"p\":[");
                for _ in 0..width {
                    text.extend_from_slice(b"1,");
                }
                text.extend_from_slice(b"1],\"a\":");
            }
            text.extend_from_slice(b"x");
            jet(jet_json_last_object, &[reader_text_value(&text)])
        });
    }
}
```
