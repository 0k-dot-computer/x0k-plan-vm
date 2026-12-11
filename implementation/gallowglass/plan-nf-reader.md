# Reading a PLAN normal form from inside the language

```turtle folio:document
implementation:gallowglass\/plan-nf-reader a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Reading a PLAN normal form, a value of nats and applications only, from inside the language, where a Gallowglass match cannot." ;
    x0k:concerns "gallowglass", "plan", "prelude", "normal-form", "reflect", "literate", "tangle" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:gallowglass\/fixed-point,
        implementation:gallowglass\/corpus-prelude-jets,
        implementation:servitor\/methodology-view,
        implementation:servitor\/rite-templates ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/core/plan-nf.gls"}'^^rdf:JSON .
```

A PLAN normal form is a value built only of nats and applications: a
constructor is a nat tag applied to its fields, a list is a chain of cons
cells, a string is the bare nat of its UTF-8 bytes. The host writes such
values (`x0k:implementation/servitor/methodology-view` writes a method
graph this way, with tags `0x6d00` and up) and the store keeps their
canonical dump. The store edge hands a program the value itself.

A Gallowglass type cannot match that value. Its tags are large nats, a
method node has nine fields, and the compiler's `match` reads constructors
of at most two. So the value is read the way `Core.Fixed` reads a
coefficient (`x0k:implementation/gallowglass/fixed-point`): with `reflect`,
PLAN's own eliminator, one application at a time. `Core.PlanNf` is that
reader, and nothing more: it knows spines, fields, nats and strings. What a
tag means belongs to the program that reads the form.

## The eliminator and refusal

`reflect p l a z m v` forces `v` and answers `p` applied to a pin's
interior, `l` applied to a law's three parts, `a f x` for an application,
`z` for the nat zero, or `m` applied to the predecessor of any other nat.
A normal form holds no pins or laws, so those arms refuse.

A refusal is a value no engine will run, as in `Core.Fixed`: a pin whose
interior is an application, carrying the code of the check that failed.

<a name="chunk-plan-nf-externals"></a><sub>`substrate/crates/platform/gls/core/plan-nf.gls` · `#plan-nf-externals`</sub>

```gallowglass {#plan-nf-externals file="substrate/crates/platform/gls/core/plan-nf.gls"}
use Core.Text.Jet { text_of_nat }

external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  eq  : Nat → Nat → Nat
}

external mod Core.PLAN {
  pin     : Nat → Nat
  reflect : Nat → Nat → Nat → Nat → Nat → Nat → Nat
}

type PlanNfRefusal =
  | PlanNfRefused Nat

-- 1 not a nat, 2 not an application, 3 another constructor,
-- 4 a pin or a law, 5 a form this reader's caller does not know.
let pnf_refuse : Nat → Nat
  = λ why → (Core.PLAN.pin (PlanNfRefused why)) why
```

## Nats, applications and spines

`pnf_nat` answers a nat as itself. `pnf_is_app` tells an application from a
nat. `pnf_fun` and `pnf_arg` take one application apart.

<a name="chunk-plan-nf-parts"></a><sub>`substrate/crates/platform/gls/core/plan-nf.gls` · `#plan-nf-parts`</sub>

```gallowglass {#plan-nf-parts file="substrate/crates/platform/gls/core/plan-nf.gls"}
let pnf_nat : Nat → Nat
  = λ v → Core.PLAN.reflect (pnf_refuse 4) (pnf_refuse 4) (pnf_refuse 1)
            0 (λ p → Reaver.BPLAN.add p 1) v

let pnf_is_app : Nat → Nat
  = λ v → Core.PLAN.reflect (pnf_refuse 4) (pnf_refuse 4) (λ f x → 1)
            0 (λ p → 0) v

let pnf_fun : Nat → Nat
  = λ v → Core.PLAN.reflect (pnf_refuse 4) (pnf_refuse 4) (λ f x → f)
            (pnf_refuse 2) (pnf_refuse 2) v

let pnf_arg : Nat → Nat
  = λ v → Core.PLAN.reflect (pnf_refuse 4) (pnf_refuse 4) (λ f x → x)
            (pnf_refuse 2) (pnf_refuse 2) v
```

A constructor is a spine: its tag at the head, its fields applied in
order. `pnf_is tag arity v` answers 1 when `v` is exactly that
constructor. `pnf_ctor` answers `v` itself when it is, and refuses
otherwise, so a reader checks a value once and reads its fields from the
checked value. `pnf_field arity k v` is field `k`, counted from zero: the
last field is the outermost argument, so field `k` sits `arity - 1 - k`
applications in.

<a name="chunk-plan-nf-spines"></a><sub>`substrate/crates/platform/gls/core/plan-nf.gls` · `#plan-nf-spines`</sub>

```gallowglass {#plan-nf-spines file="substrate/crates/platform/gls/core/plan-nf.gls"}
let pnf_head : Nat → Nat
  = λ v → if (pnf_is_app v) then pnf_head (pnf_fun v) else pnf_nat v

let pnf_arity : Nat → Nat
  = λ v → if (pnf_is_app v) then Reaver.BPLAN.add 1 (pnf_arity (pnf_fun v)) else 0

let pnf_is : Nat → Nat → Nat → Nat
  = λ tag arity v →
      if (Reaver.BPLAN.eq (pnf_arity v) arity)
      then Reaver.BPLAN.eq (pnf_head v) tag
      else 0

let pnf_ctor : Nat → Nat → Nat → Nat
  = λ tag arity v → if (pnf_is tag arity v) then v else pnf_refuse 3

let pnf_drop : Nat → Nat → Nat
  = λ count v → match count {
      | 0 → v
      | rest → pnf_drop rest (pnf_fun v)
    }

let pnf_field : Nat → Nat → Nat → Nat
  = λ arity k v →
      pnf_arg (pnf_drop (Reaver.BPLAN.sub (Reaver.BPLAN.sub arity 1) k) v)
```

## Strings

A normal-form string is the nat of its UTF-8 bytes, little-endian, the
way `str_nat` writes it. As a `Text` it is that nat with its byte length,
which `text_of_nat` counts. A string whose last byte is zero has no such
nat, and none is written.

<a name="chunk-plan-nf-text"></a><sub>`substrate/crates/platform/gls/core/plan-nf.gls` · `#plan-nf-text`</sub>

```gallowglass {#plan-nf-text file="substrate/crates/platform/gls/core/plan-nf.gls"}
let pnf_text : Nat → Text
  = λ v → text_of_nat (pnf_nat v)
```
