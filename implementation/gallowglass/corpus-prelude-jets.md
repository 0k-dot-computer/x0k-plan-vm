# Equality and ordering that survive a real identifier

```turtle folio:document
implementation:gallowglass\/corpus-prelude-jets a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Text and nat equality and ordering that cost a step per byte instead of a step per unit of the value: the Core.Nat.Jet and Core.Text.Jet laws the runtime jets." ;
    x0k:concerns "gallowglass", "prelude", "text", "ordering", "equality", "jets" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:gallowglass\/prelude-import,
        implementation:gallowglass\/corpus-prelude-values ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/core/nat/jet.gls"}'^^rdf:JSON .
```

Fifteen modules in this repository define `text_eq`. Upstream's prelude
ships one, and since the compile unit became a module set
(`prelude-import.md`) every one of those fifteen can reach it. None of
them should use it.

`Core.Text.text_eq` compares two texts by comparing their content nats
with `Core.Nat.nat_eq`, and `nat_eq` is **simultaneous predecessor
descent** — one step per unit of the value. A text's content nat is its
bytes read as a little-endian integer, so comparing two three-byte texts
is six and a half million steps. Measured, on identical strings:

| bytes | `tools/gls eval` | `gls_backend eval --spec` |
|---|---|---|
| 1 — `"a"`, content nat 97 | 1 | 1 |
| 2 — `"ab"`, 25 185 | `RecursionError` | 1, in 0.10 s |
| 3 — `"abc"`, 6 513 249 | `RecursionError` | `evaluator work stack exceeded` |

Two lanes, two different walls, the same verdict: the prelude's equality
is unusable at the width of the shortest key the corpus actually writes
(`why`, `low`, `job` — three bytes). This is why fifteen modules rolled
their own, and it was not written down anywhere until
`glspilot-a-survey.md` §3.1 measured the Python half of that table.

The corpus's own copies get it right, all fifteen the same way: compare
`(text_len, text_nat)` with `Reaver.BPLAN.eq`, the native jet, in
constant time. This document is that comparison written once, together
with the ordering the prelude does not have at all — upstream ships
`Eq Text` and no `Ord Text`, while `entry-kernel.gls` and two cell folds
each carry their own byte-wise ladder.

Two modules come out of it, because they answer two questions. **`Core.Nat.Jet`**
is truth and number comparison over the jet surface; **`Core.Text.Jet`**
is text equality, byte access and lexicographic order over the same
surface plus `Core.Text.Prim`.

## The carried example

Two identifiers the work loop actually names:

```
text_eq "reconciler" "reconciler"   → 1
text_lt "prioritization" "triage"   → 1
```

Ten bytes and fourteen. The first is the case that blows up today; the
second is a question the prelude cannot express at all.

## Why these are not `Core.Text` and `Core.Nat`

Because those names are taken, and a corpus module cannot take them
back. The module search path is `X0K_GLS_MODULE_PATH`, then the lane's
own prelude, then the repo's `gls/` — so a file at `gls/core/text.gls`
would resolve to nothing, ever: upstream's `Core/Text.gls` is found
first and wins silently. Naming these `.Jet` is not decoration. It says
which arithmetic they ride, and it keeps the two spellings visibly
distinct in a file that might import both.

## Nat-truth, and why it stays

Every predicate below returns the nat 1 or 0 rather than `Bool`. That is
the corpus's convention (`calendar-writes.gls:2-3`, "booleans are Nat 1
and 0") and it is also, measured, upstream's *representation* —
`Core/Bool.gls:1-5` says `False = 0`, `True = 1`, and `if` dispatches on
that builtin natively. So the two truths are one encoding with two
spellings in the type language, and nothing here has to move if the
operator later decides the signatures should say `Bool`
(`glspilot-a-survey.md` §4 lays out that decision; it is not this
module's to make).

<a name="chunk-nat-jet-externals"></a><sub>`substrate/crates/platform/gls/core/nat/jet.gls` · `#nat-jet-externals`</sub>

```gallowglass {#nat-jet-externals file="substrate/crates/platform/gls/core/nat/jet.gls"}
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  mul : Nat → Nat → Nat
  div : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
  bex : Nat → Nat
}
```

The three combinators the corpus spells `band` / `bor` / `not1`, in
forty-five separate definitions across the tree:

<a name="chunk-nat-jet-truth"></a><sub>`substrate/crates/platform/gls/core/nat/jet.gls` · `#nat-jet-truth`</sub>

```gallowglass {#nat-jet-truth file="substrate/crates/platform/gls/core/nat/jet.gls"}
let band : Nat → Nat → {} Nat
  = λ a b → if (Reaver.BPLAN.eq a 1) then b else 0

let bor : Nat → Nat → {} Nat
  = λ a b → if (Reaver.BPLAN.eq a 1) then 1 else b

let bnot : Nat → {} Nat
  = λ a → if (Reaver.BPLAN.eq a 1) then 0 else 1
```

## Comparison without descent

`Reaver.BPLAN` gives `eq` and nothing else in the comparison line — no
`lt`, no `le`. The corpus derives the rest from **saturating
subtraction**: `sub a b` bottoms out at zero, so `sub b a` is non-zero
exactly when `b` exceeds `a`. Both derived tests are one subtraction and
one equality, constant time, where `Core.Nat.nat_lt` would descend.

The corpus's own attempts at this are worth naming, because two of them
are wrong. `sci/cell`'s `geq a b` answers 0 when `a` equals `b`, which
makes it `gt` under a `geq` name; `triage`'s `ngt` is built on top of
that one. The polarity below is the arithmetic, not the incumbent:

<a name="chunk-nat-jet-compare"></a><sub>`substrate/crates/platform/gls/core/nat/jet.gls` · `#nat-jet-compare`</sub>

```gallowglass {#nat-jet-compare file="substrate/crates/platform/gls/core/nat/jet.gls"}
let nat_eq : Nat → Nat → {} Nat
  = λ a b → Reaver.BPLAN.eq a b

let nat_ne : Nat → Nat → {} Nat
  = λ a b → bnot (Reaver.BPLAN.eq a b)

-- Saturating `sub`: `sub a b` is 0 exactly when a ≤ b.
let nat_le : Nat → Nat → {} Nat
  = λ a b → Reaver.BPLAN.eq (Reaver.BPLAN.sub a b) 0

-- …and non-zero exactly when the subtrahend is the smaller one.
let nat_lt : Nat → Nat → {} Nat
  = λ a b → bnot (Reaver.BPLAN.eq (Reaver.BPLAN.sub b a) 0)

let nat_ge : Nat → Nat → {} Nat
  = λ a b → nat_le b a

let nat_gt : Nat → Nat → {} Nat
  = λ a b → nat_lt b a
```

Selection and the remainder the op table omits. `Reaver.BPLAN` leaves
`mod` out deliberately — `mod` is a reserved word in the surface syntax —
and tells callers to compute it; two folds do, under the name `nmod`:

<a name="chunk-nat-jet-arith"></a><sub>`substrate/crates/platform/gls/core/nat/jet.gls` · `#nat-jet-arith`</sub>

```gallowglass {#nat-jet-arith file="substrate/crates/platform/gls/core/nat/jet.gls"}
let nat_min : Nat → Nat → {} Nat
  = λ a b → if (nat_le a b) then a else b

let nat_max : Nat → Nat → {} Nat
  = λ a b → if (nat_le a b) then b else a

let nat_mod : Nat → Nat → {} Nat
  = λ n d → Reaver.BPLAN.sub n (Reaver.BPLAN.mul d (Reaver.BPLAN.div n d))

let nat_pow2 : Nat → {} Nat
  = λ n → Reaver.BPLAN.bex n
```

## Text, as the machine holds it

A `Text` is a raw PLAN application of two nats: the byte length and the
content read little-endian. `Core.Text.Prim` is the only door to those
two fields, and it is a genuine primitive on both lanes — the header
that claimed otherwise was stale, and four folds that use it compile
natively today (`arity-bound-attribution.md` part 2).

<a name="chunk-text-jet-imports"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-imports`</sub>

```gallowglass {#text-jet-imports file="substrate/crates/platform/gls/core/text/jet.gls"}
use Core.Nat.Jet { band, bnot, nat_lt }

external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  mul : Nat → Nat → Nat
  div : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
  lsh : Nat → Nat → Nat
  rsh : Nat → Nat → Nat
}

external mod Core.Text.Prim {
  mk_text  : Nat → Nat → Text
  text_len : Text → Nat
  text_nat : Text → Nat
}
```

The two field readers get the names upstream gives them, `text_length`
and `text_content`, and **not** the names the primitives have. That is
not taste. A top-level `let text_len` beside an `external mod` member
called `text_len` is refused *inside* the module — the Python lane says
`ambiguous name 'text_len' (could be: Core.Text.Prim.text_len,
M.text_len)` — but it is **not** refused across an export: the importing
module binds the wrapper, the wrapper's body resolves to itself, and the
call recurses forever. The native lane answers correctly. So the same
name spelled twice is a silent lane divergence, and the only defence
today is not spelling it twice.

<a name="chunk-text-jet-fields"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-fields`</sub>

```gallowglass {#text-jet-fields file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_length : Text → {} Nat
  = λ t → Core.Text.Prim.text_len t

let text_content : Text → {} Nat
  = λ t → Core.Text.Prim.text_nat t

let text_is_empty : Text → {} Nat
  = λ t → Reaver.BPLAN.eq (Core.Text.Prim.text_len t) 0
```

## The equality

Both fields, both compared with the jet. Length first: two texts of
different length cannot be equal, and the length is the cheaper nat.

<a name="chunk-text-jet-eq"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-eq`</sub>

```gallowglass {#text-jet-eq file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_eq : Text → Text → {} Nat
  = λ s t →
      band (Reaver.BPLAN.eq (Core.Text.Prim.text_len s) (Core.Text.Prim.text_len t))
           (Reaver.BPLAN.eq (Core.Text.Prim.text_nat s) (Core.Text.Prim.text_nat t))

let text_ne : Text → Text → {} Nat
  = λ s t → bnot (text_eq s t)
```

Comparing the content nats is sound because `text_nat` is injective on
byte strings of equal length — it *is* the byte string, read as a
number. The length guard is what makes the pair injective outright: two
texts with the same content nat but different lengths differ by trailing
zero bytes, and the guard rejects them.

## Bytes, and the ladder over them

Byte *i* of a content nat is the value shifted right by eight *i* bits,
minus everything above it shifted back into place — the corpus's own
`byte_at`, which two modules define identically:

<a name="chunk-text-jet-bytes"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-bytes`</sub>

```gallowglass {#text-jet-bytes file="substrate/crates/platform/gls/core/text/jet.gls"}
let nat_byte_at : Nat → Nat → {} Nat
  = λ n i →
      Reaver.BPLAN.sub
        (Reaver.BPLAN.rsh n (Reaver.BPLAN.mul 8 i))
        (Reaver.BPLAN.lsh (Reaver.BPLAN.rsh n (Reaver.BPLAN.mul 8 (Reaver.BPLAN.add i 1))) 8)

let byte_at : Text → Nat → {} Nat
  = λ t i → nat_byte_at (Core.Text.Prim.text_nat t) i
```

A content nat that has lost its length — one that crossed the host seam
as a bare interned key, which is how every `Json` string arrives — can
be counted back into one, and re-clothed as a `Text`. This is the
corpus's `str_len` and `text_of`, five copies each:

<a name="chunk-text-jet-of-nat"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-of-nat`</sub>

```gallowglass {#text-jet-of-nat file="substrate/crates/platform/gls/core/text/jet.gls"}
let nat_bytes : Nat → {} Nat
  = λ n → match n {
      | 0 → 0
      | _ → Reaver.BPLAN.add 1 (nat_bytes (Reaver.BPLAN.div n 256))
    }

let text_of_nat : Nat → {} Text
  = λ n → Core.Text.Prim.mk_text (nat_bytes n) n

-- The text `text_of_nat` cannot make: one whose byte length exceeds the
-- width of its content nat — a trailing NUL. Nothing in the corpus wants
-- such a text; the boundary check on `key`'s injectivity does, and a
-- boundary you cannot construct is a boundary you cannot test.
let text_of_parts : Nat → Nat → {} Text
  = λ len content → Core.Text.Prim.mk_text len content
```

`nat_bytes` recurses once per byte, not once per unit — the division is
the jet, so the descent the prelude pays for is exactly the one this
module refuses to pay.

Concatenation shifts the second text past the first, which is the same
arithmetic upstream's `text_concat` does with `Core.Nat.mul` and a
`pow2` built from unary descent:

<a name="chunk-text-jet-concat"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-concat`</sub>

```gallowglass {#text-jet-concat file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_concat : Text → Text → {} Text
  = λ s t →
      Core.Text.Prim.mk_text
        (Reaver.BPLAN.add (Core.Text.Prim.text_len s) (Core.Text.Prim.text_len t))
        (Reaver.BPLAN.add
          (Core.Text.Prim.text_nat s)
          (Reaver.BPLAN.lsh (Core.Text.Prim.text_nat t)
                            (Reaver.BPLAN.mul 8 (Core.Text.Prim.text_len s))))
```

## Prefixes at byte boundaries

A bound product named subject.output belongs to the declared subject input.
The prefix operation counts bytes until the delimiter; it neither compares
the packed natural by predecessor descent nor rebuilds an accumulating string.
One shift cuts the prefix after the scan. Its declared byte length is retained,
so embedded and trailing zero bytes remain part of the name. An absent
delimiter returns the original text; an empty prefix is an empty Text.

<a name="chunk-text-jet-prefix"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-prefix`</sub>

```gallowglass {#text-jet-prefix file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_prefix_bytes : Nat → Text → {} Text
  = λ count t →
      if (Reaver.BPLAN.eq (Reaver.BPLAN.sub (Core.Text.Prim.text_len t) count) 0)
      then t
      else (let content = Core.Text.Prim.text_nat t in
        let shift = Reaver.BPLAN.mul 8 count in
        Core.Text.Prim.mk_text count
          (Reaver.BPLAN.sub content (Reaver.BPLAN.lsh (Reaver.BPLAN.rsh content shift) shift)))

let text_before_byte_at : Nat → Text → Nat → {} Text
  = λ separator t position →
      if (Reaver.BPLAN.eq (Reaver.BPLAN.sub (Core.Text.Prim.text_len t) position) 0)
      then t
      else if (Reaver.BPLAN.eq (byte_at t position) separator)
      then text_prefix_bytes position t
      else text_before_byte_at separator t (Reaver.BPLAN.add position 1)

let text_before_byte : Nat → Text → {} Text
  = λ separator t → text_before_byte_at separator t 0
```

## Suffixes after the last byte delimiter

Class names use their last colon-delimited component. The reverse scan counts
from the declared Text length, uses the shared byte lookup, and shifts the
suffix payload once at the cut. Byte lookup retains its current evaluator
cost; this operation introduces no size cap or private string representation. An absent delimiter returns the original
Text. A trailing delimiter yields empty text; embedded and trailing zero bytes
remain significant. The worker's cursor is clamped to the declared length.

<a name="chunk-text-jet-suffix"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-suffix`</sub>

```gallowglass {#text-jet-suffix file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_after_last_byte_at : Nat → Text → Nat → {} Text
  = λ separator t cursor →
      let size = Core.Text.Prim.text_len t in
      let position = if (nat_lt size cursor) then size else cursor in
      if (Reaver.BPLAN.eq position 0) then t
      else let index = Reaver.BPLAN.sub position 1 in
        if (Reaver.BPLAN.eq (byte_at t index) separator) then
          Core.Text.Prim.mk_text (Reaver.BPLAN.sub size position)
            (Reaver.BPLAN.rsh (Core.Text.Prim.text_nat t) (Reaver.BPLAN.mul 8 position))
        else text_after_last_byte_at separator t index

let text_after_last_byte : Nat → Text → {} Text
  = λ separator t → text_after_last_byte_at separator t (Core.Text.Prim.text_len t)
```

## Decimal spelling is not byte recovery

A criterion numbered 12 needs the text "12". `text_of_nat 12` instead
recovers a single byte whose value is 12; changing that function to print
numbers would corrupt every interned key its callers recover. `text_decimal`
spells a natural number in base ten, with no sign or leading zeroes, and
spells zero as "0".

The worker takes a remaining magnitude and the byte length and content of
the suffix already collected. One division yields both the next magnitude
and its last digit. Prepending that digit shifts the suffix by exactly one
byte. The worker is tail-recursive and constructs one Text at the end; it
does not build and concatenate a new Text at every level. It takes one step
per decimal digit, rather than descending once per unit of the magnitude.
The Nat arithmetic retains its ordinary resource bounds; this formatter
introduces no fixed-width conversion or separate size cap.

<a name="chunk-text-jet-decimal"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-decimal`</sub>

```gallowglass {#text-jet-decimal file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_decimal_digits : Nat → Nat → Nat → {} Text
  = λ number len suffix →
      let next = Reaver.BPLAN.div number 10 in
      let digit = Reaver.BPLAN.sub number (Reaver.BPLAN.mul next 10) in
      let content = Reaver.BPLAN.add (Reaver.BPLAN.add 48 digit) (Reaver.BPLAN.lsh suffix 8) in
      let size = Reaver.BPLAN.add len 1 in
      if (Reaver.BPLAN.eq next 0) then Core.Text.Prim.mk_text size content
      else text_decimal_digits next size content

let text_decimal : Nat → {} Text
  = λ number → text_decimal_digits number 0 0
```

## Ordering

Lexicographic, byte by byte from index zero, shorter-is-less on a
prefix — the ordering `entry-kernel.gls:132` already sorts the entry
spine by. The comparison answers a three-way code rather than a
predicate, because the three predicates the corpus wants are all
derivable from it and computing it twice would not be:

<a name="chunk-text-jet-cmp"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-cmp`</sub>

```gallowglass {#text-jet-cmp file="substrate/crates/platform/gls/core/text/jet.gls"}
-- 0 = s precedes t, 1 = equal, 2 = t precedes s. Deliberately NOT
-- Nat-truth: 1 means equal here, and reading it as `true` is wrong.
let text_cmp_go : Nat → Nat → Nat → Nat → Nat → {} Nat
  = λ i ls lt cs ct →
      if (Reaver.BPLAN.eq i ls) then (if (Reaver.BPLAN.eq i lt) then 1 else 0)
      else if (Reaver.BPLAN.eq i lt) then 2
      else if (Reaver.BPLAN.eq (nat_byte_at cs i) (nat_byte_at ct i))
        then text_cmp_go (Reaver.BPLAN.add i 1) ls lt cs ct
      else if (nat_lt (nat_byte_at cs i) (nat_byte_at ct i)) then 0
      else 2

let text_cmp : Text → Text → {} Nat
  = λ s t →
      text_cmp_go 0
        (Core.Text.Prim.text_len s) (Core.Text.Prim.text_len t)
        (Core.Text.Prim.text_nat s) (Core.Text.Prim.text_nat t)
```

The ladder recurses once per byte compared, and it stops at the first
difference — so ordering two identifiers costs their common prefix, not
their value. The four predicates fall out:

<a name="chunk-text-jet-order"></a><sub>`substrate/crates/platform/gls/core/text/jet.gls` · `#text-jet-order`</sub>

```gallowglass {#text-jet-order file="substrate/crates/platform/gls/core/text/jet.gls"}
let text_lt : Text → Text → {} Nat
  = λ s t → Reaver.BPLAN.eq (text_cmp s t) 0

let text_gt : Text → Text → {} Nat
  = λ s t → Reaver.BPLAN.eq (text_cmp s t) 2

let text_le : Text → Text → {} Nat
  = λ s t → bnot (text_gt s t)

let text_ge : Text → Text → {} Nat
  = λ s t → bnot (text_lt s t)
```

## What this buys, and what it does not

It buys equality and order that work on the identifiers the corpus
writes, on both lanes, at constant or byte-length cost. Every claim in
this document is executed by `corpus-prelude-tests.md`, which pins the
answers on both lanes so a divergence reds rather than drifts.

It does not make upstream's `Core.Text` usable. `text_concat`,
`show_nat` and the `Show`/`Debug` instances over there still descend
through `Core.Nat`, and a module that imports one of them inherits the
wall this one steps around. Fixing that is a change to the prelude's
arithmetic in a tracked upstream tree — a different problem, in a
different repository.
