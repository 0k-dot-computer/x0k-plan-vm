# Two value models, and the only door into either

```turtle folio:document
implementation:gallowglass\/corpus-prelude-values a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The two self-describing value models a program reads data in, Json and NfDatum, given one home in Core.Json and Core.Nf with the accessors that read them." ;
    x0k:concerns "gallowglass", "prelude", "json", "nf", "accessors", "value-model" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:gallowglass\/corpus-prelude-jets,
        implementation:gallowglass\/corpus-prelude-envelope,
        implementation:gallowglass\/fold ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/core/json.gls"}'^^rdf:JSON .
```

Eighteen modules in this repository declare a self-describing value type
and the accessors to read it. Ten declare `Json`, keyed by interned nats,
and its declaration is **byte-identical in all ten** because it is not a
choice: arms 0 through 8, in that order, *are* the host's codec
(`x0k-plan/src/data.rs::json_to_plan`, `x0k:implementation/plan-vm/cell-data`).
Reordering it silently repoints every constructor in every fold. Eight
declare `NfDatum`, keyed by `Text`, and its four types are byte-identical
in all eight. Together they are 211 definitions and 916 non-blank lines
with no central home.

This document is that home. It is two modules rather than one because
they are two models: they share no code, no key type and no consumer.
`Core.Json` is what a cell fold talks to the host in; `Core.Nf` is what
a methodology reads a record in.

## The central idea: the accessors are the only door

A value module here does something the eighteen copies never had to. It
is **closed over its own constructors** — every `match` on `Json` or
`NfDatum` is inside the module that declares it, and no consumer names a
constructor in a pattern.

That is not tidiness. Measured, on the native lane, an imported
constructor matched with a field binder **silently answers wrong**:

```
use Core.Json { Json, JNull, JStr }
let nullary     : Json → {} Nat = λ v → match v { | JNull → 7  | _ → 0 }
let with_binder : Json → {} Nat = λ v → match v { | JStr n → n | _ → 0 }
```

| | `nullary JNull` | `with_binder (JStr 99)` |
|---|---|---|
| `tools/gls eval` | 7 | **99** |
| `gls_backend eval --spec` | 7 | **0** |

The fielded arm falls through to `_`. It is the third member of the
fail-open family attributed in `arity-bound-attribution.md` — an arm
whose field list comes back empty, so the arm never matches a value that
has fields. Construction across the boundary is fine; only patterns are
affected.

So the accessor surface below is a requirement, not a convenience, and
it owes two kinds of reader no copy in the corpus ever needed: a **tag**,
so a consumer can branch on shape without a pattern, and **head / tail /
empty**, so a consumer can walk a sequence without one.

## The carried example

One record, in each model. The `Json` spelling, as a cell fold would
build it:

```
{ "id": "reconciler", "rank": 3, "ok": true,
  "waiver": null, "members": ["sync", "engine"] }
```

Five fields, one of which is present and null. That last one is the
correctness surface: `nf_get` — and `field`, and every copy of both —
returns the same answer for *absent* and for *present-null*, which the
corpus survey called out as a real defect. It is the one defect this
document closes.

## Core.Json — the model the host writes

<a name="chunk-json-imports"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-imports`</sub>

```gallowglass {#json-imports file="substrate/crates/platform/gls/core/json.gls"}
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
}
```

The first nine arms retain the established codec order. Shared pure-program
inputs additionally use JSigned for a negative i64 magnitude and JFloat for
the UTF-8 JSON token of a floating number, at append-only tags 9 and 10.
These stay distinct from both unsigned integers and strings. Tags 0..8 are
the host's `json_to_plan` codec (`x0k_plan::data`) and, with `JSigned`'s 9,
`x0k-datum-plan`'s codec for a Datum: a `Json` value is a value of the one
data model every crossing carries (`x0k:architecture/servitor-as-cell` §10).
`JFloat` holds a float's JSON token where `x0k-datum-plan`'s 10 holds its
bits. `JStr` and `JPair`'s key hold a
**content nat, not a `Text`** — a string crosses the host seam as its
bytes read as an integer, with the length dropped, which is why
`Core.Text.Jet.text_of_nat` exists:

<a name="chunk-json-type"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-type`</sub>

```gallowglass {#json-type file="substrate/crates/platform/gls/core/json.gls"}
-- Tags 0..8, in this order, ARE the host's `json_to_plan` codec
-- (x0k-operations/src/operations/cell_dispatch.rs). Reordering this
-- declaration silently repoints every constructor in every fold.
type Json =
  | JNull
  | JBool Nat
  | JNum Nat
  | JStr Nat
  | JArr Json
  | JObj Json
  | JSeqNil
  | JSeqCons Json Json
  | JPair Nat Json
  | JSigned Nat
  | JFloat Nat
```

`tag` is the discriminator the copies do without, because in-file they
could match. It returns the codec's own arm number, so a consumer's
branch and the host's decoder are reading the same integer:

<a name="chunk-json-tag"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-tag`</sub>

```gallowglass {#json-tag file="substrate/crates/platform/gls/core/json.gls"}
let tag : Json → {} Nat
  = λ v → match v {
      | JNull → 0
      | JBool _ → 1
      | JNum _ → 2
      | JStr _ → 3
      | JArr _ → 4
      | JObj _ → 5
      | JSeqNil → 6
      | JSeqCons _ _ → 7
      | JPair _ _ → 8
      | JSigned _ → 9
      | JFloat _ → 10
    }
```

The unwrappers. Each answers a neutral value rather than failing, which
is what all ten copies do and what the sans-effect setting requires —
there is no `Result` here and, per `glspilot-a-survey.md` §3.2, could not
be: `Core.Result` does not compile on the native lane at all, and the
finding above says a consumer could not `match` an imported `Ok` if it did.

<a name="chunk-json-unwrap"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-unwrap`</sub>

```gallowglass {#json-unwrap file="substrate/crates/platform/gls/core/json.gls"}
-- `is_null` is the copies' `is_absent`, renamed for honesty: it answers
-- "this value is JNull", which is NOT "this key is missing". `has` is.
let is_null : Json → {} Nat
  = λ v → match v { | JNull → 1 | _ → 0 }

let str_of : Json → {} Nat
  = λ v → match v { | JStr n → n | _ → 0 }

let num_of : Json → {} Nat
  = λ v → match v { | JNum n → n | _ → 0 }

let signed_magnitude : Json → {} Nat
  = λ v → match v { | JSigned n → n | _ → 0 }

let float_token : Json → {} Nat
  = λ v → match v { | JFloat n → n | _ → 0 }

let bool_of : Json → {} Nat
  = λ v → match v { | JBool n → n | _ → 0 }

let items : Json → {} Json
  = λ v → match v { | JArr s → s | _ → JSeqNil }

let entries : Json → {} Json
  = λ v → match v { | JObj s → s | _ → JSeqNil }

let seq_of : Json → {} Json
  = λ v → match v { | JSeqCons x r → JSeqCons x r | _ → JSeqNil }
```

### Walking a sequence without a pattern

Arrays and objects are both `JSeqCons` spines, so one set of readers
serves both. A consumer that has these never needs to name `JSeqCons`:

<a name="chunk-json-seq"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-seq`</sub>

```gallowglass {#json-seq file="substrate/crates/platform/gls/core/json.gls"}
let seq_is_nil : Json → {} Nat
  = λ s → match s { | JSeqCons _ _ → 0 | _ → 1 }

let seq_head : Json → {} Json
  = λ s → match s { | JSeqCons x _ → x | _ → JNull }

let seq_tail : Json → {} Json
  = λ s → match s { | JSeqCons _ r → r | _ → JSeqNil }

let seq_len : Json → {} Nat
  = λ s → match s { | JSeqCons _ r → Reaver.BPLAN.add 1 (seq_len r) | _ → 0 }

let seq_nth : Nat → Json → {} Json
  = λ i s → match s {
      | JSeqCons x r →
          if (Reaver.BPLAN.eq i 0) then x else seq_nth (Reaver.BPLAN.sub i 1) r
      | _ → JNull
    }

let seq_cat : Json → Json → {} Json
  = λ a b → match a { | JSeqCons x r → JSeqCons x (seq_cat r b) | _ → b }

let seq_snoc : Json → Json → {} Json
  = λ s x → seq_cat s (JSeqCons x JSeqNil)

let pair_key : Json → {} Nat
  = λ p → match p { | JPair k _ → k | _ → 0 }

let pair_value : Json → {} Json
  = λ p → match p { | JPair _ v → v | _ → JNull }
```

### Looking a key up, and the question the copies cannot ask

`lookup` is the eight copies' function, unchanged. `holds` is its
sibling and is the whole of the missing-vs-null fix: it scans for the
key and answers whether it was *there*, saying nothing about the value.

<a name="chunk-json-lookup"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-lookup`</sub>

```gallowglass {#json-lookup file="substrate/crates/platform/gls/core/json.gls"}
let lookup : Nat → Json → {} Json
  = λ key es → match es {
      | JSeqCons pair rest → match pair {
          | JPair k value → if (Reaver.BPLAN.eq k key) then value else lookup key rest
          | _ → JNull
        }
      | _ → JNull
    }

-- The same scan, answering presence instead of value. `lookup` cannot
-- distinguish an absent key from one holding JNull; this can.
let holds : Nat → Json → {} Nat
  = λ key es → match es {
      | JSeqCons pair rest → match pair {
          | JPair k _ → if (Reaver.BPLAN.eq k key) then 1 else holds key rest
          | _ → 0
        }
      | _ → 0
    }
```

The field readers are `lookup` and `holds` over an object's entries,
composed with an unwrapper. Ten copies write `field` as a `match` on
`JObj`; going through `entries` gives the same answer — a non-object has
no entries, and `lookup` over the empty spine is `JNull` — in one line
instead of four:

<a name="chunk-json-fields"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-fields`</sub>

```gallowglass {#json-fields file="substrate/crates/platform/gls/core/json.gls"}
let field : Nat → Json → {} Json
  = λ key v → lookup key (entries v)

let has : Nat → Json → {} Nat
  = λ key v → holds key (entries v)

let str_field : Nat → Json → {} Nat
  = λ key v → str_of (field key v)

let num_field : Nat → Json → {} Nat
  = λ key v → num_of (field key v)

let bool_field : Nat → Json → {} Nat
  = λ key v → bool_of (field key v)

let arr_field : Nat → Json → {} Json
  = λ key v → items (field key v)

let obj_field : Nat → Json → {} Json
  = λ key v → entries (field key v)
```

`has` and `is_null` together answer all three states, and neither needs
a `Bool` and neither needs an `Option`:

| `has k v` | `is_null (field k v)` | the key is |
|---|---|---|
| 0 | 1 | absent |
| 1 | 1 | present, holding null |
| 1 | 0 | present, holding a value |

### Building

Constructor wrappers, so a consumer never names an arm — and so a future
change to the codec's arm order is a change in this file only:

<a name="chunk-json-build"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-build`</sub>

```gallowglass {#json-build file="substrate/crates/platform/gls/core/json.gls"}
let null : Json = JNull
let seq_nil : Json = JSeqNil
let str : Nat → {} Json = λ n → JStr n
let num : Nat → {} Json = λ n → JNum n
let bool : Nat → {} Json = λ n → JBool n
let arr : Json → {} Json = λ s → JArr s
let obj : Json → {} Json = λ s → JObj s
let seq_cons : Json → Json → {} Json = λ x s → JSeqCons x s
let pair : Nat → Json → {} Json = λ k v → JPair k v

let put : Nat → Json → Json → {} Json
  = λ key value rest → JSeqCons (JPair key value) rest

let put_str : Nat → Nat → Json → {} Json
  = λ key text rest → put key (JStr text) rest

let put_nat : Nat → Nat → Json → {} Json
  = λ key n rest → put key (JNum n) rest

let put_bool : Nat → Nat → Json → {} Json
  = λ key b rest → put key (JBool b) rest
```

### The update, and the copy that costs minutes

Replacing one key in place, appending it if it is new. `triage` and
`sci/cell` both carry this function, byte-identical, written as an outer
`match` on the spine and an **inner** `match` on the pair. That version
is exponential in the entry count on the Python lane — measured, on
identical inputs of one to four entries:

| entries | `ent_set` as the copies write it |
|---|---|
| 1 | 0.11 s |
| 2 | 0.62 s |
| 3 | 6.7 s |
| 4 | 78 s |

Eleven-fold per entry; a five-field object is a quarter of an hour. The
native lane answers all four instantly, so this is a lane divergence as
well as a cost. Attributed by bisection to the shape rather than to
either half: a nested match whose *recursive call sits under a
constructor* diverges; the same nesting without the constructor
(`lookup`, `holds`, above) does not, and the same constructor without
the nesting does not either.

The version below is the second of those — one `match`, with `pair_key`
doing the key test that the inner match was there for. It is instant at
six entries on both lanes, and it is the accessor discipline paying for
itself: the fix is that the module now *has* a `pair_key` to reach for.

<a name="chunk-json-update"></a><sub>`substrate/crates/platform/gls/core/json.gls` · `#json-update`</sub>

```gallowglass {#json-update file="substrate/crates/platform/gls/core/json.gls"}
-- One match, not two: the inner `match pair` the corpus copies write
-- makes this exponential in the entry count on the Python lane
-- (measured 0.11 / 0.62 / 6.7 / 78 s at one through four entries).
let ent_set : Nat → Json → Json → {} Json
  = λ key val es → match es {
      | JSeqCons head rest →
          if (Reaver.BPLAN.eq (pair_key head) key)
            then JSeqCons (JPair key val) rest
            else JSeqCons head (ent_set key val rest)
      | _ → JSeqCons (JPair key val) JSeqNil
    }

let obj_set : Nat → Json → Json → {} Json
  = λ key val v → JObj (ent_set key val (entries v))
```

## Core.Nf — the model a methodology reads

The same shape over `Text` keys. Eight arms, and a field is its own
constructor so the cons cell stays arity two — the bound is real for
`match`, and this declaration is written under it:

<a name="chunk-nf-imports"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-imports`</sub>

```gallowglass {#nf-imports file="substrate/crates/platform/gls/core/nf.gls"}
use Core.Text.Jet { text_eq }

external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
}
```

<a name="chunk-nf-type"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-type`</sub>

```gallowglass {#nf-type file="substrate/crates/platform/gls/core/nf.gls"}
-- JSON values. NfNegative holds a nonzero magnitude; the host codec rejects
-- magnitudes outside the JSON signed-integer range. NfNumber is a number
-- with a fraction or an exponent, held as its source text: nothing here
-- rounds it; the host codec carries it as a JSON number, without integer coercion.
type NfDatum =
  | NfNull
  | NfText Text
  | NfNat Nat
  | NfList NfItems
  | NfObject NfFields
  | NfBool Nat
  | NfNegative Nat
  | NfNumber Text

type NfItems =
  | NfNoItems
  | NfItem NfDatum NfItems

-- A field is its own constructor so the list stays arity two: the cons
-- cell holds one pair and a tail, and the pair holds key and value.
type NfFields =
  | NfNoFields
  | NfField NfPair NfFields

type NfPair =
  | NfPair Text NfDatum
```

The discriminator and the unwrappers, in the same order as the arms:

<a name="chunk-nf-read"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-read`</sub>

```gallowglass {#nf-read file="substrate/crates/platform/gls/core/nf.gls"}
let nf_tag : NfDatum → {} Nat
  = λ d → match d {
      | NfNull → 0
      | NfText _ → 1
      | NfNat _ → 2
      | NfList _ → 3
      | NfObject _ → 4
      | NfBool _ → 5
      | NfNegative _ → 6
      | NfNumber _ → 7
    }

let nf_is_null : NfDatum → {} Nat
  = λ d → match d { | NfNull → 1 | _ → 0 }

let nf_text : NfDatum → {} Text
  = λ d → match d { | NfText t → t | _ → "" }

let nf_nat : NfDatum → {} Nat
  = λ d → match d { | NfNat n → n | _ → 0 }

let nf_bool : NfDatum → {} Nat
  = λ d → match d { | NfBool b → b | _ → 0 }

let nf_negative : NfDatum → {} Nat
  = λ d → match d { | NfNegative magnitude → magnitude | _ → 0 }

let nf_items : NfDatum → {} NfItems
  = λ d → match d { | NfList xs → xs | _ → NfNoItems }

let nf_fields : NfDatum → {} NfFields
  = λ d → match d { | NfObject fs → fs | _ → NfNoFields }

-- The source text of a number that is not an integer (`0.8`, `-1e-3`);
-- empty for anything else.
let nf_number : NfDatum → {} Text
  = λ d → match d { | NfNumber t → t | _ → "" }
```

Walking a list, and walking a field list. Two spines, two sets of
readers, because they are different types — the price of the arity-2
bound is that `NfFields` cannot be `NfItems` of pairs:

<a name="chunk-nf-walk"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-walk`</sub>

```gallowglass {#nf-walk file="substrate/crates/platform/gls/core/nf.gls"}
let nf_is_empty : NfItems → {} Nat
  = λ xs → match xs { | NfItem _ _ → 0 | _ → 1 }

let nf_first : NfItems → {} NfDatum
  = λ xs → match xs { | NfItem x _ → x | _ → NfNull }

let nf_rest : NfItems → {} NfItems
  = λ xs → match xs { | NfItem _ r → r | _ → NfNoItems }

let nf_count : NfItems → {} Nat
  = λ xs → match xs { | NfItem _ r → Reaver.BPLAN.add 1 (nf_count r) | _ → 0 }

let nf_nth : Nat → NfItems → {} NfDatum
  = λ i xs → match xs {
      | NfItem x r →
          if (Reaver.BPLAN.eq i 0) then x else nf_nth (Reaver.BPLAN.sub i 1) r
      | _ → NfNull
    }

let nf_length : NfDatum → {} Nat
  = λ d → nf_count (nf_items d)

let nf_key : NfPair → {} Text
  = λ p → match p { | NfPair k _ → k }

let nf_value : NfPair → {} NfDatum
  = λ p → match p { | NfPair _ v → v }

let nf_no_fields : NfFields → {} Nat
  = λ fs → match fs { | NfField _ _ → 0 | _ → 1 }

let nf_head_field : NfFields → {} NfPair
  = λ fs → match fs { | NfField p _ → p | _ → NfPair "" NfNull }

let nf_tail_fields : NfFields → {} NfFields
  = λ fs → match fs { | NfField _ r → r | _ → NfNoFields }

let nf_field_count : NfFields → {} Nat
  = λ fs → match fs { | NfField _ r → Reaver.BPLAN.add 1 (nf_field_count r) | _ → 0 }
```

The lookup pair, with `text_eq` doing the deciding. This is the line that
made the whole prelude wait on `Core.Text.Jet`: the six copies of
`nf_lookup` each carry a private `nf_text_eq` beside them, and there was
no shared one that worked:

<a name="chunk-nf-lookup"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-lookup`</sub>

```gallowglass {#nf-lookup file="substrate/crates/platform/gls/core/nf.gls"}
let nf_lookup : Text → NfFields → {} NfDatum
  = λ wanted fs → match fs {
      | NfField p rest → match p {
          | NfPair name value →
              if (text_eq wanted name) then value else nf_lookup wanted rest
        }
      | _ → NfNull
    }

let nf_holds : Text → NfFields → {} Nat
  = λ wanted fs → match fs {
      | NfField p rest → match p {
          | NfPair name _ → if (text_eq wanted name) then 1 else nf_holds wanted rest
        }
      | _ → 0
    }

let nf_get : Text → NfDatum → {} NfDatum
  = λ name d → nf_lookup name (nf_fields d)

let nf_has : Text → NfDatum → {} Nat
  = λ name d → nf_holds name (nf_fields d)

let nf_get_text : Text → NfDatum → {} Text
  = λ name d → nf_text (nf_get name d)

let nf_get_nat : Text → NfDatum → {} Nat
  = λ name d → nf_nat (nf_get name d)

let nf_get_bool : Text → NfDatum → {} Nat
  = λ name d → nf_bool (nf_get name d)

let nf_get_items : Text → NfDatum → {} NfItems
  = λ name d → nf_items (nf_get name d)
```

Building. `nf_one` and `nf_two` are `nf-vocabulary.gls`'s, unchanged; the
rest are the wrappers that let a consumer build a record without naming
an arm:

<a name="chunk-nf-build"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-build`</sub>

```gallowglass {#nf-build file="substrate/crates/platform/gls/core/nf.gls"}
let nf_null : NfDatum = NfNull
let nf_nil : NfItems = NfNoItems
let nf_empty : NfFields = NfNoFields
let nf_of_text : Text → {} NfDatum = λ t → NfText t
let nf_of_nat : Nat → {} NfDatum = λ n → NfNat n
let nf_of_bool : Nat → {} NfDatum = λ b → NfBool b
let nf_list : NfItems → {} NfDatum = λ xs → NfList xs
let nf_obj : NfFields → {} NfDatum = λ fs → NfObject fs
let nf_cons : NfDatum → NfItems → {} NfItems = λ x xs → NfItem x xs
let nf_pair : Text → NfDatum → {} NfPair = λ k v → NfPair k v

let nf_put : Text → NfDatum → NfFields → {} NfFields
  = λ key value rest → NfField (NfPair key value) rest

-- A one-field object.
let nf_one : Text → NfDatum → {} NfDatum
  = λ key value → NfObject (NfField (NfPair key value) NfNoFields)

-- A two-field object, second field already paired.
let nf_two : Text → NfDatum → NfPair → {} NfDatum
  = λ key value rest →
      NfObject (NfField (NfPair key value) (NfField rest NfNoFields))
```

The update, written the same way `ent_set` is and for the same reason —
one `match`, with `nf_key` doing the key test:

<a name="chunk-nf-update"></a><sub>`substrate/crates/platform/gls/core/nf.gls` · `#nf-update`</sub>

```gallowglass {#nf-update file="substrate/crates/platform/gls/core/nf.gls"}
let nf_set : Text → NfDatum → NfFields → {} NfFields
  = λ key val fs → match fs {
      | NfField p rest →
          if (text_eq (nf_key p) key)
            then NfField (NfPair key val) rest
            else NfField p (nf_set key val rest)
      | _ → NfField (NfPair key val) NfNoFields
    }

let nf_obj_set : Text → NfDatum → NfDatum → {} NfDatum
  = λ key val d → NfObject (nf_set key val (nf_fields d))

let nf_snoc : NfItems → NfDatum → {} NfItems
  = λ xs x → match xs { | NfItem h r → NfItem h (nf_snoc r x) | _ → NfItem x NfNoItems }
```

## What is deliberately absent

**No `Option`, no `Result`.** Both would be better typing than a neutral
default. Neither is reachable: `Core.Option` and `Core.Result` do not
compile on the native lane at all, and the finding at the top of this
document says a consumer could not pattern-match an imported `Some x` if
they did. `has` / `nf_has` is what can honestly be had today, and it is
enough to answer the question the copies could not.

**No shared payload vocabulary.** 578 interned literals live in the
corpus and 464 of them are distinct; only 16 appear in three or more
files. A shared key module would be a namespace nobody shares. The five
keys that *are* shared are the envelope's, and they live with the
envelope (`corpus-prelude-envelope.md`).

**No migration.** Not one of the eighteen duplicating modules changes
here. Every one of them can now delete its model and its accessors, and
`triage` and `sci/cell` would additionally stop paying `ent_set`'s
exponential — but that sweep needs the foreign-constructor defect
respected file by file, which is its own unit.
