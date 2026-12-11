# Fixed point on a machine with one number type

```turtle folio:document
implementation:gallowglass\/fixed-point a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Signed bounded-decimal fixed point as ordinary PLAN data, so arithmetic that must give the same bytes under every evaluator schedule has no floating point in it; the Core.Fixed laws the runtime jets." ;
    x0k:concerns "gallowglass", "plan", "numerics", "fixed-point", "literate", "tangle" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:plan-vm\/jets,
        implementation:gallowglass\/fold,
        implementation:malleable-runtime\/seasons-glance,
        implementation:malleable-runtime\/plan-surface ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/lib/fixed-point.gls"}'^^rdf:JSON .
```

PLAN has exactly one core numeric type: the arbitrary-precision natural
`Nat`. The ordering fold needs a different contract. Its values can cross
zero, its estimates carry `[low, high]` pairs, and the same refit must emit
the same bytes under every evaluator schedule. IEEE-754 is therefore the
wrong extension even before portability enters the argument: its arithmetic
is not associative, while the fold's parallel reduction order is an
implementation choice that must not become record identity.

The central idea is a bounded decimal coefficient carried as ordinary PLAN
data. `(0 sign magnitude scale)` denotes the signed coefficient divided by
`10^scale`. The operations are laws over nats, in the prelude module
`Core.Fixed`; they keep the scale fixed and refuse rather than saturate or
wrap when an `i128` intermediate exceeds its range. Every
result is consequently a spine of nats that the existing canonical codec
already knows how to hash. Intervals need no privileged representation: a
pair of these values composes and compares directly.

The older Q32 mathematics remains below this kernel. It provides logarithms
and exponentials over unbounded naturals, including the carried example
`ln 25 · (1.5 − 3.0) = −4.8283137`. It is useful numerical machinery, but it
does not carry a declared scale or an overflow boundary and is not the value
contract a fitted derivation records.

## The contract

The module is a collection of numeric primitives, not a numeric tower. Its
record-facing type is `Fixed`: a signed `i128` coefficient and an explicit
decimal scale from 0 through 38. Construction, add, subtract, multiply,
divide, comparison, min and max are laws; the evaluator can run them faster
through jets keyed by their pin ids, which canary mode holds to the laws
(`x0k:implementation/plan-vm/jets`). Binary operations require
equal scales and preserve that scale; multiply and divide truncate toward
zero. Scale mismatch, division by zero, malformed data and checked overflow
all refuse evaluation.

It performs no IO, reads no clock, allocates no state, and declares no
effects. Refusal is `Abort`-shaped VM failure, not an effect a caller can
forget to declare. The Q32 layer is separate: a `Nat` `v` denotes
`v / 2^32`, with series results accurate to roughly `1e-9`. Its error is
dominated by series truncation rather than representation drift.

## Native ops, not Peano loops

The bootstrap dialect has no ambient standard library, and the prelude's
`Core.Nat` arithmetic is Peano recursion. The evaluator therefore carries
native operations behind BPLAN's named-op gateway, bound as
`Reaver.BPLAN.<lower>`. Everything in this chapter is built from those
operations; nothing is added to BPLAN.

The Q32 layer runs jetless, like every conformance lane. The bounded
decimal laws have jets, which a host registers only when it asks for them
(`x0k:implementation/plan-vm/jets`, "Fixed point").

<a name="chunk-external-ops"></a><sub>`#external-ops`</sub>

```gallowglass {#external-ops}
external mod Reaver.BPLAN {
  eq  : Nat → Nat → Nat
  cmp : Nat → Nat → Nat
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  mul : Nat → Nat → Nat
  div : Nat → Nat → Nat
  lsh : Nat → Nat → Nat
  rsh : Nat → Nat → Nat
}
```

## The bounded decimal value

`Fixed` is the canonical `(0 sign magnitude scale)` spine: a sign bit, the
coefficient's magnitude, and the decimal scale. It is a module of its own,
`Core.Fixed`, beside the corpus's other prelude modules, because its laws are
the unit the evaluator accelerates. A jet is keyed by a law's pin id, and a
module with one path and one name gives each law one id wherever it is
compiled (`x0k:implementation/plan-vm/jets`, "Fixed point").

Until 2026-09-27 these operations were not laws. They were eight named
primitives inside the evaluator, behind BPLAN's opcode 66, and this file only
spelled the calls. No other engine had them, so no other engine could check
them (D-020). They are now written here, over nats, with the BPLAN arithmetic
every engine has. The evaluator no longer knows the names (D-033).

<a name="chunk-fixed-externals"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-externals`</sub>

```gallowglass {#fixed-externals file="substrate/crates/platform/gls/core/fixed.gls"}
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  mul : Nat → Nat → Nat
  div : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
  cmp : Nat → Nat → Nat
  bex : Nat → Nat
}

external mod Core.PLAN {
  pin     : Nat → Nat
  reflect : Nat → Nat → Nat → Nat → Nat → Nat → Nat
}

type Fixed =
  | MkFixed Nat Nat Nat   -- sign, coefficient magnitude, decimal scale
```

**Refusal is a value no engine will run.** The primitives returned a typed
`EvalError`. A law has no error type to return, so it does what the machine
already refuses: it applies a pin whose interior is an application.
`SPEC.txt`'s `X` has no rule for that, and all three engines the differ runs
refuse it (corpus vector v41). The refused pin carries a code, so a refusal
says which check failed when someone reads the value that caused it:

<a name="chunk-fixed-refuse"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-refuse`</sub>

```gallowglass {#fixed-refuse file="substrate/crates/platform/gls/core/fixed.gls"}
type FixedRefusal =
  | FixedRefused Nat

-- 1 malformed argument, 2 scales differ, 3 division by zero,
-- 4 intermediate past i128, 5 result past i128.
let fixed_refuse : Nat → Fixed
  = λ why → (Core.PLAN.pin (FixedRefused why)) why
```

**Taking a value apart.** The bootstrap compiler's `match` reads
constructors of at most two fields, and `Fixed` has three. So the spine is
taken apart with `reflect`, PLAN's own eliminator, one application at a time.
Anything that is not a nat-headed spine of exactly three is refused, the way
the primitives refused data that was not canonical:

<a name="chunk-fixed-with"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-with`</sub>

```gallowglass {#fixed-with file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_with : Fixed → (Nat → Nat → Nat → Fixed) → Fixed
  = λ v k →
      Core.PLAN.reflect (fixed_refuse 1) (fixed_refuse 1)
        (λ f3 c →
          Core.PLAN.reflect (fixed_refuse 1) (fixed_refuse 1)
            (λ f2 m →
              Core.PLAN.reflect (fixed_refuse 1) (fixed_refuse 1)
                (λ f1 s →
                  Core.PLAN.reflect (fixed_refuse 1) (fixed_refuse 1) (fixed_refuse 1)
                    (k s m c) (fixed_refuse 1) f1)
                (fixed_refuse 1) (fixed_refuse 1) f2)
            (fixed_refuse 1) (fixed_refuse 1) f3)
        (fixed_refuse 1) (fixed_refuse 1) v
```

**The `i128` boundary, in nats.** A coefficient is a sign and a magnitude, so
the `i128` range is a bound on the magnitude that depends on the sign:
`2^127 − 1` for a non-negative value, `2^127` for a negative one. A value is
canonical when its sign is 0 or 1, its scale is at most 38, its magnitude is
inside that bound, and it is not negative zero:

<a name="chunk-fixed-bounds"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-bounds`</sub>

```gallowglass {#fixed-bounds file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_bound : Nat → Nat
  = λ sign → Reaver.BPLAN.sub (Reaver.BPLAN.bex 127) (Reaver.BPLAN.eq sign 0)

-- 1 when `m` is past what `sign` admits.
let fixed_past : Nat → Nat → Nat
  = λ sign m → Reaver.BPLAN.eq (Reaver.BPLAN.cmp m (fixed_bound sign)) 2

let fixed_pow10 : Nat → Nat
  = λ c → match c {
      | 0 → 1
      | p → Reaver.BPLAN.mul 10 (fixed_pow10 p)
    }

let fixed_ok : Nat → Nat → Nat → Nat
  = λ s m c →
      if (Reaver.BPLAN.eq (Reaver.BPLAN.cmp s 2) 0)
      then (if (Reaver.BPLAN.eq (Reaver.BPLAN.cmp c 39) 0)
            then (if (fixed_past s m)
                  then 0
                  else (if (Reaver.BPLAN.eq (Reaver.BPLAN.add (Reaver.BPLAN.eq s 1)
                                                             (Reaver.BPLAN.eq m 0)) 2)
                        then 0
                        else 1))
            else 0)
      else 0
```

**Building a result.** A law body is lazy, so `MkFixed s (add a b) c` would
hold the addition as an unevaluated application, and a value whose field is
a thunk is a different graph from one whose field is the nat. That matters
twice: canonical bytes are taken from the graph, and the jet canary compares
graphs. So every field is reduced before the value is built. The trick is
the eliminator's own: matching `n + 1` hands the nat arm its predecessor,
which is `n`, already a nat. A result is also where the bound is checked, and
where a zero loses its sign:

<a name="chunk-fixed-build"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-build`</sub>

```gallowglass {#fixed-build file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_build : Nat → Nat → Nat → Fixed
  = λ s m c → match (Reaver.BPLAN.add 1 s) {
      | 0 → fixed_refuse 1
      | fs → match (Reaver.BPLAN.add 1 m) {
               | 0 → fixed_refuse 1
               | fm → match (Reaver.BPLAN.add 1 c) {
                        | 0 → fixed_refuse 1
                        | fc → MkFixed fs fm fc
                      }
             }
    }

let fixed_result : Nat → Nat → Nat → Fixed
  = λ s m c →
      if (Reaver.BPLAN.eq m 0)
      then fixed_build 0 0 c
      else (if (fixed_past s m) then fixed_refuse 5 else fixed_build s m c)

let fixed_xor : Nat → Nat → Nat
  = λ a b → if (Reaver.BPLAN.eq a b) then 0 else 1
```

**Construction and the scale rule.** Every operation checks both operands
and their shared scale before it computes, and only then forces the result
it was handed, so a refused operation never runs its arithmetic:

<a name="chunk-fixed-construct"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-construct`</sub>

```gallowglass {#fixed-construct file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_guard : Nat → Nat → Nat → Nat → Nat → Nat → Fixed → Fixed
  = λ sa ma ca sb mb cb r →
      if (fixed_ok sa ma ca)
      then (if (fixed_ok sb mb cb)
            then (if (Reaver.BPLAN.eq ca cb) then r else fixed_refuse 2)
            else fixed_refuse 1)
      else fixed_refuse 1

let fixed_point : Nat → Nat → Nat → Fixed
  = λ sign magnitude scale →
      if (fixed_ok sign magnitude scale)
      then fixed_build sign magnitude scale
      else fixed_refuse 1
```

**Add and subtract** are sign-and-magnitude: equal signs add magnitudes;
unequal signs subtract the smaller from the larger and keep the larger's
sign. The result is exact, so checking it against the bound afterwards is
the same test as a checked `i128` add. Subtract flips the second operand's
sign, and leaves a zero alone:

<a name="chunk-fixed-add"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-add`</sub>

```gallowglass {#fixed-add file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_add_go : Nat → Nat → Nat → Nat → Nat → Fixed
  = λ sa ma sb mb c →
      if (Reaver.BPLAN.eq sa sb)
      then fixed_result sa (Reaver.BPLAN.add ma mb) c
      else (if (Reaver.BPLAN.eq (Reaver.BPLAN.cmp ma mb) 0)
            then fixed_result sb (Reaver.BPLAN.sub mb ma) c
            else fixed_result sa (Reaver.BPLAN.sub ma mb) c)

let fixed_point_add : Fixed → Fixed → Fixed
  = λ a b → fixed_with a (λ sa ma ca → fixed_with b (λ sb mb cb →
      fixed_guard sa ma ca sb mb cb (fixed_add_go sa ma sb mb ca)))

let fixed_point_sub : Fixed → Fixed → Fixed
  = λ a b → fixed_with a (λ sa ma ca → fixed_with b (λ sb mb cb →
      fixed_guard sa ma ca sb mb cb
        (fixed_add_go sa ma (if (Reaver.BPLAN.eq mb 0) then 0 else fixed_xor sb 1) mb ca)))
```

**Multiply and divide** keep the primitives' stricter rule: the
intermediate must fit `i128`, not only the result. Multiply computes
`(a·b) / 10^scale`, and the product `a·b` is what is bounded. Divide computes
`(a·10^scale) / b`, and the scaled dividend is. Both quotients are of
magnitudes, so they truncate toward zero, and the sign is the operands'
exclusive or. That rule is stricter than an unbounded temporary checked only
at the end, and it is what makes the operation exactly reproducible by any
bounded implementation — the jets are one:

<a name="chunk-fixed-mul-div"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-mul-div`</sub>

```gallowglass {#fixed-mul-div file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_mul_go : Nat → Nat → Nat → Fixed
  = λ s p c →
      if (fixed_past s p)
      then fixed_refuse 4
      else fixed_result s (Reaver.BPLAN.div p (fixed_pow10 c)) c

let fixed_point_mul : Fixed → Fixed → Fixed
  = λ a b → fixed_with a (λ sa ma ca → fixed_with b (λ sb mb cb →
      fixed_guard sa ma ca sb mb cb
        (fixed_mul_go (fixed_xor sa sb) (Reaver.BPLAN.mul ma mb) ca)))

let fixed_div_go : Nat → Nat → Nat → Nat → Nat → Fixed
  = λ sa n sb mb c →
      if (Reaver.BPLAN.eq mb 0)
      then fixed_refuse 3
      else (if (fixed_past sa n)
            then fixed_refuse 4
            else fixed_result (fixed_xor sa sb) (Reaver.BPLAN.div n mb) c)

let fixed_point_div : Fixed → Fixed → Fixed
  = λ a b → fixed_with a (λ sa ma ca → fixed_with b (λ sb mb cb →
      fixed_guard sa ma ca sb mb cb
        (fixed_div_go sa (Reaver.BPLAN.mul ma (fixed_pow10 ca)) sb mb ca)))
```

**Order.** Compare answers 0, 1 or 2 over the signed coefficients. Min and
max hand back one of their arguments, the left one on a tie:

<a name="chunk-fixed-order"></a><sub>`substrate/crates/platform/gls/core/fixed.gls` · `#fixed-order`</sub>

```gallowglass {#fixed-order file="substrate/crates/platform/gls/core/fixed.gls"}
let fixed_cmp_go : Nat → Nat → Nat → Nat → Nat
  = λ sa ma sb mb →
      if (Reaver.BPLAN.eq sa sb)
      then (if (Reaver.BPLAN.eq sa 0)
            then Reaver.BPLAN.cmp ma mb
            else Reaver.BPLAN.cmp mb ma)
      else (if (Reaver.BPLAN.eq sa 0) then 2 else 0)

-- 0 = less, 1 = equal, 2 = greater.
let fixed_point_cmp : Fixed → Fixed → Nat
  = λ a b → fixed_with a (λ sa ma ca → fixed_with b (λ sb mb cb →
      fixed_guard sa ma ca sb mb cb (fixed_cmp_go sa ma sb mb)))

let fixed_point_min : Fixed → Fixed → Fixed
  = λ a b → if (Reaver.BPLAN.eq (fixed_point_cmp a b) 2) then b else a

let fixed_point_max : Fixed → Fixed → Fixed
  = λ a b → if (Reaver.BPLAN.eq (fixed_point_cmp a b) 0) then b else a

-- Executable bridge witness: 0.6 * 0.5 equals 0.3 at scale 9.
let fixed_point_carried_equal : Nat
  = fixed_point_cmp
      (fixed_point_mul (fixed_point 0 600000000 9)
                       (fixed_point 0 500000000 9))
      (fixed_point 0 300000000 9)
```

This is scaled fixed point rather than rational arithmetic. A rational keeps
every operation exact, but repeated multiplication in survival chains and
AND-joins multiplies denominators too; normalization cost and byte size grow
with the derivation's history. `Fixed` instead holds both constant and makes
the loss explicit: one truncation toward zero at each multiply or divide.

## The Q32 unsigned base

Scaling by `2^32` makes multiplication a shift after a multiply and
division a shift before one. Both truncate toward zero, and both are
exact otherwise: the intermediate `a · b` is allowed to be a 128-bit
quantity because `Nat` cannot overflow, so the usual fixed-point
question of where to put the scale never arises.

<a name="chunk-q32-base"></a><sub>`#q32-base`</sub>

```gallowglass {#q32-base}
-- Q32: the nat v denotes v / 2^32.
let one : Nat = 4294967296

let fmul : Nat → Nat → Nat = λ a b → BPLAN.rsh (BPLAN.mul a b) 32
let fdiv : Nat → Nat → Nat = λ a b → BPLAN.div (BPLAN.lsh a 32) b
let frecip : Nat → Nat = λ a → BPLAN.div (BPLAN.lsh 1 64) a
let fromnat : Nat → Nat = λ n → BPLAN.lsh n 32
```

## Exponential

`exp` is the Taylor series, accumulated by the recurrence
`t_i = t_{i−1} · x / i` so no term is ever recomputed. The loop
terminates two ways: after a fixed number of terms, and — usually
first — when a term truncates to zero, which at Q32 happens by
`i ≈ 10` for arguments near one. Thirty is a ceiling, not a count.

The shape of this chunk is load-bearing rather than stylistic. The
inner `match` on the freshly computed term is what forces it; the
succ arm rebinds it from the predecessor so both uses downstream are
re-reads of one value. Written the obvious way, with a `let`, this
function does not terminate. That hazard is the subject of its own
section below.

<a name="chunk-exp-terms"></a><sub>`#exp-terms`</sub>

```gallowglass {#exp-terms}
let exp_terms : Nat → Nat → Nat → Nat → Nat
  = λ term i limit x → match (BPLAN.eq i limit) {
      | 0 → match (BPLAN.div (fmul term x) i) {
              | 0 → 0
              | p → BPLAN.add (BPLAN.add 1 p)
                              (exp_terms (BPLAN.add 1 p) (BPLAN.add i 1) limit x)
            }
      | _ → 0
    }

let exp_q32 : Nat → Nat = λ x → BPLAN.add one (exp_terms one 1 30 x)
```

## Logarithm

A Taylor series for `ln` converges usably only near one, so the
argument is reduced first: halve until it lands in `[1, 2)`, counting
the halvings, and recover `ln v = k · ln 2 + ln m`. Halving is `rsh`,
the comparison is `cmp`, and `ln 2` is a literal — the reduction costs
one match per bit of exponent.

On the reduced interval the series of choice is not `ln(1+z)`, which
converges painfully at `m → 2`, but `ln m = 2 · atanh z` with
`z = (m−1)/(m+1)`. That substitution caps `|z|` at `1/3` over the
whole interval, so twenty-four odd-power terms reach full Q32
precision at the far end where `ln(1+z)` would still be crawling.

<a name="chunk-ln-terms"></a><sub>`#ln-terms`</sub>

```gallowglass {#ln-terms}
let ln_terms : Nat → Nat → Nat → Nat → Nat
  = λ zpow k limit z2 → match (BPLAN.eq k limit) {
      | 0 → match (fmul zpow z2) {
              | 0 → 0
              | p → BPLAN.add (BPLAN.div (BPLAN.add 1 p) (BPLAN.add (BPLAN.mul 2 k) 1))
                              (ln_terms (BPLAN.add 1 p) (BPLAN.add k 1) limit z2)
            }
      | _ → 0
    }
```

`ln_unit` holds the series to its interval; it is correct only for
`m` in `[1, 2)` and is not exported as a general logarithm.

<a name="chunk-ln-unit"></a><sub>`#ln-unit`</sub>

```gallowglass {#ln-unit}
-- ln m = 2 * atanh((m-1)/(m+1)), valid for m in [1, 2).
let ln_unit : Nat → Nat
  = λ m → match (fdiv (BPLAN.sub m one) (BPLAN.add m one)) {
      | 0 → 0
      | q → match (BPLAN.add 1 q) {
              | 0 → 0
              | z → BPLAN.mul 2 (BPLAN.add z (ln_terms z 1 24 (fmul z z)))
            }
    }
```

The reduction walks down to the interval and pays `ln 2` per step.
`ln_q32` is defined for arguments at or above one; below one the
result is negative and the caller wants `ln (1/v)` under a sign,
which the signed layer supplies.

<a name="chunk-ln-reduce"></a><sub>`#ln-reduce`</sub>

```gallowglass {#ln-reduce}
let ln2 : Nat = 2977044472

let ln_go : Nat → Nat → Nat
  = λ m k → match (BPLAN.cmp m 8589934592) {
      | 0 → BPLAN.add (BPLAN.mul k ln2) (ln_unit m)
      | _ → match (BPLAN.rsh m 1) {
              | 0 → 0
              | p → ln_go (BPLAN.add 1 p) (BPLAN.add k 1)
            }
    }

let ln_q32 : Nat → Nat = λ v → ln_go v 0
```

Negative powers follow directly, and are the reason `ln` exists here
at all: `x^-c = 1 / e^(c · ln x)`. No Newton iteration, no table.

<a name="chunk-pow-neg"></a><sub>`#pow-neg`</sub>

```gallowglass {#pow-neg}
-- x^(-c) for x >= 1 and c >= 0, both Q32.
let fpow_neg : Nat → Nat → Nat
  = λ x c → frecip (exp_q32 (fmul c (ln_q32 x)))
```

## Signed values, without a branch

Now the sign. The obvious move is a tagged pair — a constructor
carrying a sign bit and a magnitude — and that is the shape the
specification names. It is also the slow one, because every operation
must destructure both operands and case-analyze the sign pair, and
destructuring is what this evaluator is bad at.

The alternative stores `x` as `x + K` for a large constant `K` and
keeps it a bare `Nat`. Addition and subtraction become one primitive
each. Comparison needs nothing at all, because the offset preserves
order. And crucially, `sub` saturating at zero means an expression
like `sub p q` already *is* the conditional "`p − q` if positive,
else nothing" — pair it with `sub q p` and exactly one of the two is
non-zero, which selects a sign with no branch anywhere.

`K = 2^63` leaves both halves of the range far wider than Q32
magnitudes reach.

<a name="chunk-biased-core"></a><sub>`#biased-core`</sub>

```gallowglass {#biased-core}
-- Biased (excess-K): the nat a denotes (a - K) / 2^32.
let kbias : Nat = 9223372036854775808

let bx_q32 : Nat → Nat = λ v → BPLAN.add kbias v
let bx_nat : Nat → Nat = λ n → BPLAN.add kbias (BPLAN.lsh n 32)
let bx_neg : Nat → Nat = λ a → BPLAN.sub (BPLAN.lsh kbias 1) a
let bx_add : Nat → Nat → Nat = λ a b → BPLAN.sub (BPLAN.add a b) kbias
let bx_sub : Nat → Nat → Nat = λ a b → BPLAN.sub (BPLAN.add a kbias) b
let bx_cmp : Nat → Nat → Nat = λ a b → BPLAN.cmp a b
```

Multiplication is where the encoding has to earn its place, since the
bias does not distribute over a product. Expanding
`(a−K)(b−K) = ab − K(a+b) + K²` gives two non-negative quantities
`P = ab + K²` and `Q = K(a+b)` whose difference is the signed product.
Which of `P` and `Q` is larger is the sign, and the saturating
differences read it off without asking: one is the magnitude, the
other is zero. The `rsh` lands on that magnitude, so truncation is
toward zero for both signs.

Three multiplies where the tagged encoding needs one — and still the
faster of the two, because bignum multiplies at this scale cost far
less than the constructor traffic they replace.

<a name="chunk-biased-mul"></a><sub>`#biased-mul`</sub>

```gallowglass {#biased-mul}
-- xy = ab - K(a+b) + K^2 = P - Q; exactly one saturating difference survives.
let bx_mul : Nat → Nat → Nat
  = λ a b → BPLAN.sub
      (BPLAN.add kbias
        (BPLAN.rsh (BPLAN.sub (BPLAN.add (BPLAN.mul a b) (BPLAN.mul kbias kbias))
                              (BPLAN.mul kbias (BPLAN.add a b))) 32))
      (BPLAN.rsh (BPLAN.sub (BPLAN.mul kbias (BPLAN.add a b))
                            (BPLAN.add (BPLAN.mul a b) (BPLAN.mul kbias kbias))) 32)
```

Division needs magnitudes and a sign separately. Both come out
branchless too: `sub a K` and `sub K a` sum to `|x|` because one of
them is zero, and `eq (cmp a K) 0` is a clean `0`/`1` sign bit. The
quotient is then added or subtracted according to whether the bits
differ, again by multiplying by a selector rather than branching on
it. This is the grungiest expression in the library and it is written
inline rather than factored because the shared subexpressions have no
names worth reading.

<a name="chunk-biased-div"></a><sub>`#biased-div`</sub>

```gallowglass {#biased-div}
let bx_div : Nat → Nat → Nat
  = λ a b → BPLAN.sub
      (BPLAN.add kbias
        (BPLAN.mul (BPLAN.div (BPLAN.lsh (BPLAN.add (BPLAN.sub a kbias) (BPLAN.sub kbias a)) 32)
                              (BPLAN.add (BPLAN.sub b kbias) (BPLAN.sub kbias b)))
                   (BPLAN.sub 1 (BPLAN.eq (BPLAN.add (BPLAN.eq (BPLAN.cmp a kbias) 0)
                                                     (BPLAN.eq (BPLAN.cmp b kbias) 0)) 1))))
      (BPLAN.mul (BPLAN.div (BPLAN.lsh (BPLAN.add (BPLAN.sub a kbias) (BPLAN.sub kbias a)) 32)
                            (BPLAN.add (BPLAN.sub b kbias) (BPLAN.sub kbias b)))
                 (BPLAN.eq (BPLAN.add (BPLAN.eq (BPLAN.cmp a kbias) 0)
                                      (BPLAN.eq (BPLAN.cmp b kbias) 0)) 1))
```

Clamping is the same trick once more, and worth naming because
bounded quantities are most of what callers actually want: saturating
subtraction gives `max` and `min` directly, so a clamp costs four
primitives and no match.

<a name="chunk-biased-clamp"></a><sub>`#biased-clamp`</sub>

```gallowglass {#biased-clamp}
let bx_max : Nat → Nat → Nat = λ a b → BPLAN.add b (BPLAN.sub a b)
let bx_min : Nat → Nat → Nat = λ a b → BPLAN.sub a (BPLAN.sub a b)
let bx_clamp : Nat → Nat → Nat → Nat
  = λ lo hi x → bx_min (bx_max x lo) hi
```

## The tagged alternative

The sign-magnitude encoding the specification describes is here too,
because one condition earns it: when signed values are **stored or
displayed as structured data**, `MkQ32Fix` is self-describing and a
biased integer is an opaque offset that every reader must decode. For
anything that stays inside a computation, prefer the biased form.

One invariant carries the whole type. Every value is built by `fx`,
which canonicalizes `−0` to `+0` *and* forces the magnitude by
matching it, so no `Q32Fix` ever carries an unevaluated field.

<a name="chunk-fix-type"></a><sub>`#fix-type`</sub>

```gallowglass {#fix-type}
type Q32Fix =
  | MkQ32Fix Nat Nat       -- sign: 0 non-negative, 1 negative; magnitude Q32

-- The one constructor: canonicalizes -0 and forces the magnitude.
let fx : Nat → Nat → Q32Fix
  = λ s m → match m {
      | 0 → MkQ32Fix 0 0
      | p → MkQ32Fix s (BPLAN.add 1 p)
    }

let fx_q32 : Nat → Q32Fix = λ m → fx 0 m
let fx_nat : Nat → Q32Fix = λ n → fx 0 (BPLAN.lsh n 32)
let xor1 : Nat → Nat → Nat = λ x y → match (BPLAN.eq x y) { | 0 → 1 | _ → 0 }
```

Addition is the only operation with real content: like signs add
magnitudes, unlike signs subtract the smaller from the larger and
inherit the larger's sign. Everything the biased encoding got for
free — the sign decision, the ordering — is a match here, and that
is precisely the 3.8× the measurements below report.

<a name="chunk-fix-add"></a><sub>`#fix-add`</sub>

```gallowglass {#fix-add}
let fx_neg : Q32Fix → Q32Fix
  = λ a → match a { | MkQ32Fix s m → fx (BPLAN.sub 1 s) m }

let fx_add : Q32Fix → Q32Fix → Q32Fix
  = λ a b → match a { | MkQ32Fix sa ma → match b { | MkQ32Fix sb mb →
      match (BPLAN.eq sa sb) {
        | 0 → match (BPLAN.cmp ma mb) {
                | 0 → fx sb (BPLAN.sub mb ma)
                | _ → fx sa (BPLAN.sub ma mb)
              }
        | _ → fx sa (BPLAN.add ma mb)
      } } }

let fx_sub : Q32Fix → Q32Fix → Q32Fix = λ a b → fx_add a (fx_neg b)
```

Multiply and divide are the easy direction — XOR the sign bits, work
on magnitudes — and comparison is a two-level dispatch on the sign
pair. This is plumbing; it is here because the type would be unusable
without it.

<a name="chunk-fix-rest"></a><sub>`#fix-rest`</sub>

```gallowglass {#fix-rest}
let fx_mul : Q32Fix → Q32Fix → Q32Fix
  = λ a b → match a { | MkQ32Fix sa ma → match b { | MkQ32Fix sb mb →
      fx (xor1 sa sb) (BPLAN.rsh (BPLAN.mul ma mb) 32) } }

let fx_div : Q32Fix → Q32Fix → Q32Fix
  = λ a b → match a { | MkQ32Fix sa ma → match b { | MkQ32Fix sb mb →
      fx (xor1 sa sb) (BPLAN.div (BPLAN.lsh ma 32) mb) } }

-- 0 = a < b, 1 = a == b, 2 = a > b
let fx_cmp : Q32Fix → Q32Fix → Nat
  = λ a b → match a { | MkQ32Fix sa ma → match b { | MkQ32Fix sb mb →
      match (BPLAN.eq sa sb) {
        | 0 → match sa { | 0 → 2 | _ → 0 }
        | _ → match sa { | 0 → BPLAN.cmp ma mb | _ → BPLAN.cmp mb ma }
      } } }

-- Sign in bit 64, magnitude below: one nat a host can read back.
let fx_enc : Q32Fix → Nat
  = λ a → match a { | MkQ32Fix s m → BPLAN.add (BPLAN.lsh s 64) m }
```

## The carried example, both ways

`ln 25 · (1.5 − 3.0)` in each encoding. The two bindings are the
library's agreement test: they compute the same real number through
disjoint machinery and must produce the same Q32 magnitude, or one of
the encodings is wrong.

<a name="chunk-carried-example"></a><sub>`#carried-example`</sub>

```gallowglass {#carried-example}
let carried_bx : Nat
  = bx_mul (bx_q32 (ln_q32 (fromnat 25)))
           (bx_sub (bx_q32 6442450944) (bx_q32 12884901888))

let carried_fx : Nat
  = fx_enc (fx_mul (fx_q32 (ln_q32 (fromnat 25)))
                   (fx_sub (fx_q32 6442450944) (fx_q32 12884901888)))
```

`carried_bx` reduces to `9223372016117326223`, which is `K` less
`20737449585`, or `−4.8283137346`. `carried_fx` reduces to
`18446744094447001201` — sign bit set, magnitude `20737449585`. The
magnitudes agree exactly, and the value is right to `2.7e-9` against
`ln 25 · (−1.5) = −4.8283137373`.

## Three hazards this library was built by hitting

The dialect's type checker accepts all three of the following. Each
costs a debugging pass, none is written down anywhere else, and all
three are consequences of the same fact: Gallowglass compiles to a
graph-reduction machine whose calling convention leaks in specific
places.

**No sharing across substitution.** PLAN substitutes values into law
bodies; it does not share them. A `let` bound to an expression used
twice duplicates the *expression*, so an accumulator threaded through
a recursion doubles at every level and a thirty-term series becomes
`2^30` reductions. The fix is the eager-arm idiom `seasons-glance`
records: `match` on the freshly computed value to force it once, then
rebuild it from the bound predecessor, and both uses downstream are
re-reads. Every series in this document is written that way, and each
was written the other way first — `exp_terms` with a `let` exhausts
the evaluator's million-entry work stack.

**Build ADT values by application.** A constructor value is an
application spine, not an atom. Producing one by calling a function is
safe; the next hazard is what happens when you do not.

**Never bind a bare ADT constant at top level if a law body will
reference it.** This is the sharp one. Write

```
let d_lo : Q32Fix = fx_q32 4294967296
let f : Nat → Q32Fix = λ n → match n { | 0 → d_hi | _ → d_lo }
```

and `f 2` diverges while `f 0` is fine. The compiled value of `d_lo`
is an `App` spine containing *small* nats — the constructor tag and
the sign bit are both `0` — and PLAN's `kal` reads a small nat in a
law body as a de Bruijn slot (`vendor/plan/spec/Plan.hs:37`,
`kal n e (N b) | b<=n = e !! (n-b)`), where slot zero is the law
itself. Splicing that spine into a law body turns the constructor tag
into a self-reference and the value applies itself forever. A `Nat`
constant escapes because its value exceeds any arity and `kal` leaves
it alone; an application escapes because the pinned law is opaque.
The rule is to make such constants nullary functions —
`let d_lo : Nat → Q32Fix = λ u → fx_q32 4294967296`, called as `d_lo 0`.
This library exports no ADT constants for exactly this reason.

## What it costs

Measured on the Rust evaluator (`x0k-plan`), dev profile, jetless,
by differencing a 20-iteration and a 200-iteration run of the same
loop so process startup and compilation cancel:

- A bare `Nat` match — an `Elim` and nothing else — costs **3.75 µs**.
- A clamped affine update over these primitives — a handful of
  multiplies, a subtraction crossing zero, a clamp, and one `exp` —
  costs **0.72 ms** in the biased encoding and **2.72 ms** on `Q32Fix`.
  Both call the same `exp`, so that cost is common-mode and cancels:
  the ~2.0 ms gap is the constructor destructuring alone.

The second measurement sits awkwardly beside the ~100 µs per compiled
match that `plan-surface` reports for the seasons-glance cell. The two
are consistent if a bare `Elim` and a constructor destructure differ
by an order of magnitude — the ~2.0 ms spread over roughly thirty
destructures puts the latter near 70 µs, and `seasons-glance` walks
`Json` and `Line` constructors rather than bare nats. That is
**inference from two measurements, not attribution**: separating match
dispatch from constructor allocation and BPLAN name decoding needs
per-op counters the evaluator does not emit. Before that number
carries a design decision, it wants instrumenting.

## What is not here

No trigonometry, no arbitrary roots, no general `x^y` for signed or
fractional bases, and no `atan2`. Each is reachable by the same
series-plus-reduction shape and none has had a caller.

`ln_q32` is defined only at or above one, and `fpow_neg` only for a
base at or above one; both restrictions are the reduction's, not the
representation's, and both are lifted by wrapping the reciprocal under
a sign at the call site rather than by widening these functions.

Most importantly, no scheduler. Spaced-repetition arithmetic — the
workload that motivated this library and the reason `exp` and negative
powers are here at all — is a *consumer* of these primitives and
belongs in a cell with its own state, weights, and journal. A
primitives collection that knows what a review grade is has stopped
being a primitives collection.

The open question is the one the cost section names. Everything here
is shaped by the belief that a `match` is expensive and a bignum
multiply is cheap, which is why `bx_mul` spends three multiplies to
avoid one branch. That belief rests on two end-to-end timings and a
microbenchmark. It is almost certainly true in direction and it is
not yet measured in decomposition — and a library whose entire design
argument is a performance claim should eventually be able to point at
the counter that proves it.
