# Finding a word in a text

```turtle folio:document
implementation:gallowglass\/core-text-search a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Core.Text.Search: lower_ascii folds a text's ASCII capitals to lower case and contains_bytes says whether one text occurs in another, as two total laws over text-as-nat that the runtime jets." ;
    x0k:concerns "gallowglass", "plan", "prelude", "text", "search", "jets", "literate", "tangle" ;
    x0k:motivatedBy intent:1453acf8-22fa-f08b-d3fa-2f577bd9a04c ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:plan-vm\/jets,
        implementation:gallowglass\/corpus-prelude-jets,
        implementation:gallowglass\/core-text-prefix ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/core/text/search.gls"}'^^rdf:JSON .
```

Bob remembers a word, not an id, and asks the intent cell to `find` it.
The cell answers every seed and intent whose title or description holds
the word, whatever its case (`x0k:implementation/intent/lit/fold`,
"`find`"). That is two operations on every text in the plan: fold the
capitals to lower case, and look for one text inside another. Written in
the fold, each was a walk over the text's bytes that divided or multiplied
the whole text once per byte, so a call cost the square of each text's
length, and the plan holds thousands of texts, some over ten kilobytes.

This module is those two operations as laws, in the prelude, so the
runtime can jet them. Which texts to search, and that a search ignores
case, stay with the caller; the laws are only the byte work.

```text
lower_ascii "Warm-Main"                         -- "warm-main"
contains_bytes "lanes hit main's warm cache" "warm"   -- 1
contains_bytes "lanes hit main's warm cache" "cold"   -- 0
```

## The contract

- **`lower_ascii t`** is `t` with each byte from `A` to `Z` raised by 32
  to its lower-case letter, every other byte as it was. Bytes past ASCII
  are left alone, so a UTF-8 text stays well formed and keeps its
  non-ASCII capitals.
- **`contains_bytes hay needle`** is 1 when the bytes of `needle` occur, in
  order and adjacent, somewhere in the bytes of `hay`, and 0 otherwise.
  The empty needle occurs in every text.
- **Total.** Neither refuses.
- **A text is its bytes up to its last non-zero one.** A nat does not
  record trailing zero bytes, so neither text can end in one; a zero byte
  inside a text is a byte like any other.

Both laws read a text a byte at a time through `nat_byte_at`, which the
runtime already jets, so a host that has not armed this module's jets still
pays a few steps a byte. The one whole-text operation per byte left is
measuring a text: `nat_bytes` divides it down a byte at a time, which is
quadratic in machine words but costs the evaluator one step a byte.

`contains_bytes` tries each offset of the hay from the lowest, and at each one
compares the needle's bytes in order until one differs; `last` is the
highest offset at which the needle still fits.

<a name="chunk-search-law"></a><sub>`#search-law`</sub>

```gallowglass {#search-law}
use Core.Nat.Jet { nat_eq, nat_lt }
use Core.Text.Jet { nat_bytes, nat_byte_at }

external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
  sub : Nat → Nat → Nat
  div : Nat → Nat → Nat
  mul : Nat → Nat → Nat
  lsh : Nat → Nat → Nat
}

let matches_at : Nat → Nat → Nat → Nat → Nat → {} Nat
  = λ hay needle at j m →
      if (nat_eq j m) then 1
      else if (nat_eq (nat_byte_at hay (Reaver.BPLAN.add at j)) (nat_byte_at needle j))
        then matches_at hay needle at (Reaver.BPLAN.add j 1) m
      else 0

let contains_from : Nat → Nat → Nat → Nat → Nat → {} Nat
  = λ hay needle at last m →
      if (matches_at hay needle at 0 m) then 1
      else if (nat_eq at last) then 0
      else contains_from hay needle (Reaver.BPLAN.add at 1) last m

let contains_bytes : Nat → Nat → {} Nat
  = λ hay needle →
      let n = nat_bytes hay in
      let m = nat_bytes needle in
      if (nat_lt n m) then 0 else contains_from hay needle 0 (Reaver.BPLAN.sub n m) m
```

`lower_ascii` builds its answer by halves: the lowered low half, plus the
lowered high half shifted above it. Building it a byte at a time onto an
accumulator would add into a value as long as the text at every byte; by
halves, each byte is touched once per level, and there are `log n` levels.

<a name="chunk-search-law-2"></a><sub>`#search-law` · continues</sub>

```gallowglass {#search-law}

let lower_ascii_byte : Nat → {} Nat
  = λ b →
      if (nat_lt b 65) then b
      else if (nat_lt 90 b) then b
      else Reaver.BPLAN.add b 32

let lower_ascii_span : Nat → Nat → Nat → {} Nat
  = λ t at len →
      if (nat_eq len 0) then 0
      else if (nat_eq len 1) then lower_ascii_byte (nat_byte_at t at)
      else let half = Reaver.BPLAN.div len 2 in
        Reaver.BPLAN.add (lower_ascii_span t at half)
          (Reaver.BPLAN.lsh (lower_ascii_span t (Reaver.BPLAN.add at half) (Reaver.BPLAN.sub len half))
                            (Reaver.BPLAN.mul 8 half))

let lower_ascii : Nat → {} Nat
  = λ t → lower_ascii_span t 0 (nat_bytes t)
```

It is a module of its own so no existing module's source, and so no
pinned cog's closure, changes.

## What the machine runs instead

The runtime jets both laws (`x0k:implementation/plan-vm/jets`,
"Searching a text"): `lower_ascii` maps the text's bytes once, and
`contains_bytes` scans the hay's bytes for the needle's, each in time linear in
the hay. The gate there holds each jet to its law over the edges the
contract names: the empty text, the empty needle, a needle longer than
the hay, a match at either end, a zero byte inside a text, and bytes past
ASCII. A body that calls them costs one step a call however long the
text, which is the bound the intent cell's suite holds `find` to.
