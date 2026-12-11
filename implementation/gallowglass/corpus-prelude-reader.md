# Reading text: JSON and marker lines in Gallowglass

```turtle folio:document
implementation:gallowglass\/corpus-prelude-reader a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Core.Read: JSON and marker lines read out of text into Core.Nf values, with the position it stopped at when it cannot." ;
    x0k:concerns "gallowglass", "prelude", "json", "nf", "text", "parsing" ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:cites implementation:gallowglass\/corpus-prelude-values,
        implementation:gallowglass\/corpus-prelude-jets,
        implementation:plan-vm\/cell-data ;
    folio:tangleRoots '{"gallowglass":"substrate/crates/platform/gls/core/read.gls"}'^^rdf:JSON .
```

A body that asks a model gets prose back. Two shapes recur in what
Servitor reads out of that prose: a **marker line** — the last line that
begins `SERVITOR-SURVEY:`, whose rest is a word or a JSON value — and a
**judge report**, a JSON object the model may have fenced or narrated
around. The bodies that read them read the text themselves, and
`Core.Read` is their reader. It turns text into
`Core.Nf` values — the `NfDatum` a methodology already reads a record in
(`x0k:implementation/gallowglass/corpus-prelude-values`) — and answers
where it stopped when it cannot.

## What it reads, and what it refuses

The value model is the host's. A JSON value maps to the `NfDatum` a host
would hand a body for the same JSON:

| JSON | `NfDatum` |
|---|---|
| `null` | `NfNull` |
| `true` / `false` | `NfBool 1` / `NfBool 0` |
| a non-negative integer | `NfNat n` |
| a negative integer | `NfNegative n`, the magnitude (`-0` is `NfNat 0`) |
| a number with a fraction or an exponent | `NfNumber`, its source text (`-2.5e3` reads `NfNumber "-2.5e3"`) |
| a string | `NfText`, its bytes UTF-8, every escape decoded |
| an array | `NfList`, items in order |
| an object | `NfObject`, fields in document order |

A number that is not an integer is kept as the bytes it was written in,
so a body that never looks at it — a judge's `"confidence": 0.8` beside
the verdict it reads — is untouched by it, and a body that does look
decides what the text means. Nothing rounds it on the way.

Two things are refused, each at the byte where the reader stopped:

- **Nesting 64 deep.** The host refuses the same value on the way in
  (`MAX_DATA_DEPTH`, `x0k:implementation/plan-vm/cell-data`), so a reader
  that accepted it would answer what no host could carry. The limit also
  bounds the reader's own recursion: each level is a few evaluator
  frames, never one per item — arrays and objects are read into an
  accumulator and reversed once.
- **Anything JSON does not allow** — a control byte inside a string, an
  unpaired surrogate escape, a missing separator, a `.` or an exponent
  with no digit after it (refused where the digit was owed), trailing
  bytes after a whole read.

A duplicated object key reads as `serde_json` reads it: the last copy
wins. The object keeps one field per key, at its last copy's place, so
`nf_lookup` answers what `serde_json` would. A leading zero is accepted
(`007` is 7), where `serde_json` refuses it.

The blanks a reply is trimmed of — around a marker's payload, around a
judge's fenced object — are the ones Rust's `str::trim` removes: the
ASCII blanks and every Unicode `White_Space` code point, written in
UTF-8. Whitespace *between* JSON tokens is JSON's own four bytes.

## Result types

<a name="chunk-read-imports"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-imports`</sub>

```gallowglass {#read-imports file="substrate/crates/platform/gls/core/read.gls"}
use Core.Nat.Jet { nat_lt, nat_mod }
use Core.Text.Jet { nat_byte_at }
use Core.Nf { NfDatum, NfItems, NfFields, NfPair, NfNull, NfText, NfNat, NfList, NfObject, NfBool, NfNegative, NfNumber, NfNoItems, NfItem, NfNoFields, NfField, nf_tag, nf_is_empty, nf_first, nf_rest, nf_no_fields, nf_head_field, nf_tail_fields, nf_key, nf_holds }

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

A read either holds a value or names the byte offset it stopped at. A
marker search either found its payload or did not.

<a name="chunk-read-types"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-types`</sub>

```gallowglass {#read-types file="substrate/crates/platform/gls/core/read.gls"}
type JsonRead =
  | JsonRead NfDatum
  | JsonRefused Nat

type Marked =
  | Unmarked
  | Marked Text

type ValueAt =
  | ValueAt NfDatum Nat
  | ValueFailed Nat

type NatAt =
  | NatAt Nat Nat
  | NatFailed Nat

type TextAt =
  | TextAt Text Nat
  | TextFailed Nat

type Buf =
  | Buf Nat Nat
```

`ValueAt`, `NatAt` and `TextAt` are one step of the reader: what it read
and the offset after it. `Buf` is a string being built, its byte count
and its little-endian content, which is what `mk_text` takes.

<a name="chunk-read-accessors"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-accessors`</sub>

```gallowglass {#read-accessors file="substrate/crates/platform/gls/core/read.gls"}
let json_read_ok : JsonRead → {} Nat
  = λ result → match result { | JsonRead _ → 1 | _ → 0 }

let json_read_value : JsonRead → {} NfDatum
  = λ result → match result { | JsonRead value → value | _ → NfNull }

let json_refused_at : JsonRead → {} Nat
  = λ result → match result { | JsonRefused pos → pos | _ → 0 }

let found_ok : Marked → {} Nat
  = λ found → match found { | Marked _ → 1 | Unmarked → 0 }

let found_text : Marked → {} Text
  = λ found → match found { | Marked txt → txt | Unmarked → "" }
```

## Bytes

A text is a byte count and a little-endian nat. The reader addresses it
by offset; a read past the end answers 256, which no byte is.

<a name="chunk-read-bytes"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-bytes`</sub>

```gallowglass {#read-bytes file="substrate/crates/platform/gls/core/read.gls"}
let rd_len : Text → {} Nat
  = λ src → Core.Text.Prim.text_len src

let rd_at : Text → Nat → {} Nat
  = λ src pos →
      if (nat_lt pos (rd_len src))
      then nat_byte_at (Core.Text.Prim.text_nat src) pos
      else 256

let rd_low : Nat → Nat → {} Nat
  = λ value count →
      Reaver.BPLAN.sub value
        (Reaver.BPLAN.lsh (Reaver.BPLAN.rsh value (Reaver.BPLAN.mul 8 count)) (Reaver.BPLAN.mul 8 count))

let rd_bytes_at : Text → Nat → Nat → {} Nat
  = λ src pos count →
      rd_low (Reaver.BPLAN.rsh (Core.Text.Prim.text_nat src) (Reaver.BPLAN.mul 8 pos)) count

let rd_slice : Text → Nat → Nat → {} Text
  = λ src lo upto →
      Core.Text.Prim.mk_text (Reaver.BPLAN.sub upto lo)
        (rd_bytes_at src lo (Reaver.BPLAN.sub upto lo))

let rd_word : Text → Nat → Nat → Nat → {} Nat
  = λ src pos count word →
      if (nat_lt (rd_len src) (Reaver.BPLAN.add pos count))
      then 0
      else Reaver.BPLAN.eq (rd_bytes_at src pos count) word

let rd_is_space : Nat → {} Nat
  = λ byte →
      if (Reaver.BPLAN.eq byte 32) then 1
      else if (Reaver.BPLAN.eq byte 10) then 1
      else if (Reaver.BPLAN.eq byte 13) then 1
      else Reaver.BPLAN.eq byte 9

let rd_is_blank : Nat → {} Nat
  = λ byte →
      if (rd_is_space byte) then 1
      else if (Reaver.BPLAN.eq byte 11) then 1
      else Reaver.BPLAN.eq byte 12

-- the third byte of a blank that starts E2 80: U+2000..200A, 2028, 2029, 202F
let rd_blank_e280 : Nat → {} Nat
  = λ byte →
      if (nat_lt byte 128) then 0
      else if (nat_lt byte 139) then 3
      else if (Reaver.BPLAN.eq byte 168) then 3
      else if (Reaver.BPLAN.eq byte 169) then 3
      else if (Reaver.BPLAN.eq byte 175) then 3
      else 0

-- how many bytes the blank at `pos` is written in, 0 when none starts there:
-- an ASCII blank, U+0085 and U+00A0 (C2 85, C2 A0), U+1680 (E1 9A 80),
-- the E2 blanks above and U+205F (E2 81 9F), U+3000 (E3 80 80)
let rd_blank_width : Text → Nat → {} Nat
  = λ src pos →
      if (rd_is_blank (rd_at src pos)) then 1
      else if (Reaver.BPLAN.eq (rd_at src pos) 194)
      then (if (Reaver.BPLAN.eq (rd_at src (Reaver.BPLAN.add pos 1)) 133) then 2
            else if (Reaver.BPLAN.eq (rd_at src (Reaver.BPLAN.add pos 1)) 160) then 2
            else 0)
      else if (Reaver.BPLAN.eq (rd_at src pos) 225)
      then (if (rd_word src pos 3 8428257) then 3 else 0)
      else if (Reaver.BPLAN.eq (rd_at src pos) 226)
      then (if (Reaver.BPLAN.eq (rd_at src (Reaver.BPLAN.add pos 1)) 128)
            then rd_blank_e280 (rd_at src (Reaver.BPLAN.add pos 2))
            else if (rd_word src pos 3 10453474) then 3
            else 0)
      else if (Reaver.BPLAN.eq (rd_at src pos) 227)
      then (if (rd_word src pos 3 8421603) then 3 else 0)
      else 0

-- how many bytes the blank that ends at `stop` is written in, never
-- reaching below `pos`; 0 when none ends there
let rd_blank_before : Text → Nat → Nat → {} Nat
  = λ src pos stop →
      if (rd_is_blank (rd_at src (Reaver.BPLAN.sub stop 1))) then 1
      else if (nat_lt stop (Reaver.BPLAN.add pos 2)) then 0
      else if (Reaver.BPLAN.eq (rd_blank_width src (Reaver.BPLAN.sub stop 2)) 2) then 2
      else if (nat_lt stop (Reaver.BPLAN.add pos 3)) then 0
      else if (Reaver.BPLAN.eq (rd_blank_width src (Reaver.BPLAN.sub stop 3)) 3) then 3
      else 0

let rd_is_digit : Nat → {} Nat
  = λ byte → if (nat_lt byte 48) then 0 else nat_lt byte 58

let rd_skip : Text → Nat → {} Nat
  = λ src pos →
      if (rd_is_space (rd_at src pos)) then rd_skip src (Reaver.BPLAN.add pos 1) else pos

let rd_trim_start : Text → Nat → Nat → {} Nat
  = λ src pos stop →
      if (nat_lt pos stop) then rd_trim_past src pos stop (rd_blank_width src pos) else stop

-- a blank that would run past `stop` is not trimmed
let rd_trim_past : Text → Nat → Nat → Nat → {} Nat
  = λ src pos stop width →
      if (Reaver.BPLAN.eq width 0) then pos
      else if (nat_lt stop (Reaver.BPLAN.add pos width)) then pos
      else rd_trim_start src (Reaver.BPLAN.add pos width) stop

let rd_trim_end : Text → Nat → Nat → {} Nat
  = λ src pos stop →
      if (nat_lt pos stop) then rd_trim_back src pos stop (rd_blank_before src pos stop) else pos

let rd_trim_back : Text → Nat → Nat → Nat → {} Nat
  = λ src pos stop width →
      if (Reaver.BPLAN.eq width 0) then stop else rd_trim_end src pos (Reaver.BPLAN.sub stop width)

let rd_trimmed : Text → Nat → Nat → {} Text
  = λ src pos stop →
      rd_slice src (rd_trim_start src pos stop) (rd_trim_end src (rd_trim_start src pos stop) stop)

let rd_trim_all : Text → {} Text
  = λ src → rd_trimmed src 0 (rd_len src)
```

## Strings

A string's bytes are appended to a `Buf`. An escape is one byte, or a
`\u` code point written out as UTF-8; a high surrogate must be followed
by its low half.

<a name="chunk-read-strings"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-strings`</sub>

```gallowglass {#read-strings file="substrate/crates/platform/gls/core/read.gls"}
let rd_put : Buf → Nat → {} Buf
  = λ buf byte → match buf {
      | Buf count content →
          Buf (Reaver.BPLAN.add count 1)
              (Reaver.BPLAN.add content (Reaver.BPLAN.lsh byte (Reaver.BPLAN.mul 8 count)))
    }

let rd_buf_text : Buf → {} Text
  = λ buf → match buf { | Buf count content → Core.Text.Prim.mk_text count content }

let rd_tail6 : Nat → Nat → {} Nat
  = λ code shift → Reaver.BPLAN.add 128 (nat_mod (Reaver.BPLAN.div code shift) 64)

let rd_put_utf8 : Buf → Nat → {} Buf
  = λ buf code →
      if (nat_lt code 128) then rd_put buf code
      else if (nat_lt code 2048)
      then rd_put (rd_put buf (Reaver.BPLAN.add 192 (Reaver.BPLAN.div code 64))) (rd_tail6 code 1)
      else if (nat_lt code 65536)
      then rd_put (rd_put (rd_put buf (Reaver.BPLAN.add 224 (Reaver.BPLAN.div code 4096)))
                          (rd_tail6 code 64)) (rd_tail6 code 1)
      else rd_put (rd_put (rd_put (rd_put buf (Reaver.BPLAN.add 240 (Reaver.BPLAN.div code 262144)))
                                  (rd_tail6 code 4096)) (rd_tail6 code 64)) (rd_tail6 code 1)

let rd_simple_escape : Nat → {} Nat
  = λ byte →
      if (Reaver.BPLAN.eq byte 34) then 34
      else if (Reaver.BPLAN.eq byte 92) then 92
      else if (Reaver.BPLAN.eq byte 47) then 47
      else if (Reaver.BPLAN.eq byte 98) then 8
      else if (Reaver.BPLAN.eq byte 102) then 12
      else if (Reaver.BPLAN.eq byte 110) then 10
      else if (Reaver.BPLAN.eq byte 114) then 13
      else if (Reaver.BPLAN.eq byte 116) then 9
      else 256

let rd_hex_digit : Nat → {} Nat
  = λ byte →
      if (rd_is_digit byte) then Reaver.BPLAN.sub byte 48
      else if (nat_lt byte 65) then 16
      else if (nat_lt byte 71) then Reaver.BPLAN.sub byte 55
      else if (nat_lt byte 97) then 16
      else if (nat_lt byte 103) then Reaver.BPLAN.sub byte 87
      else 16

let rd_hex_go : Text → Nat → Nat → Nat → {} Nat
  = λ src pos left acc →
      if (Reaver.BPLAN.eq left 0) then acc
      else if (Reaver.BPLAN.eq (rd_hex_digit (rd_at src pos)) 16) then 1114112
      else rd_hex_go src (Reaver.BPLAN.add pos 1) (Reaver.BPLAN.sub left 1)
             (Reaver.BPLAN.add (Reaver.BPLAN.mul acc 16) (rd_hex_digit (rd_at src pos)))

-- 1114112 (0x110000, past every code point) when the four bytes are not hex
let rd_hex4 : Text → Nat → {} Nat
  = λ src pos → rd_hex_go src pos 4 0

let rd_is_high : Nat → {} Nat
  = λ code → if (nat_lt code 55296) then 0 else nat_lt code 56320

let rd_is_low : Nat → {} Nat
  = λ code → if (nat_lt code 56320) then 0 else nat_lt code 57344

let rd_pair_code : Nat → Nat → {} Nat
  = λ high low →
      Reaver.BPLAN.add 65536
        (Reaver.BPLAN.add (Reaver.BPLAN.mul (Reaver.BPLAN.sub high 55296) 1024) (Reaver.BPLAN.sub low 56320))

let rd_string_go : Text → Nat → Buf → {} TextAt
  = λ src pos buf →
      if (Reaver.BPLAN.eq (rd_at src pos) 34) then TextAt (rd_buf_text buf) (Reaver.BPLAN.add pos 1)
      else if (Reaver.BPLAN.eq (rd_at src pos) 92) then rd_escape src (Reaver.BPLAN.add pos 1) buf
      else if (nat_lt (rd_at src pos) 32) then TextFailed pos
      else if (Reaver.BPLAN.eq (rd_at src pos) 256) then TextFailed pos
      else rd_string_go src (Reaver.BPLAN.add pos 1) (rd_put buf (rd_at src pos))

let rd_escape : Text → Nat → Buf → {} TextAt
  = λ src pos buf →
      if (Reaver.BPLAN.eq (rd_at src pos) 117) then rd_unicode src (Reaver.BPLAN.add pos 1) buf (rd_hex4 src (Reaver.BPLAN.add pos 1))
      else if (Reaver.BPLAN.eq (rd_simple_escape (rd_at src pos)) 256) then TextFailed pos
      else rd_string_go src (Reaver.BPLAN.add pos 1) (rd_put buf (rd_simple_escape (rd_at src pos)))

-- `pos` is the first hex digit; `code` is what the four digits say
let rd_unicode : Text → Nat → Buf → Nat → {} TextAt
  = λ src pos buf code →
      if (Reaver.BPLAN.eq code 1114112) then TextFailed pos
      else if (rd_is_low code) then TextFailed pos
      else if (rd_is_high code) then rd_surrogate src (Reaver.BPLAN.add pos 4) buf code
      else rd_string_go src (Reaver.BPLAN.add pos 4) (rd_put_utf8 buf code)

-- `pos` is just past the high half, where `\u` and the low half must be
let rd_surrogate : Text → Nat → Buf → Nat → {} TextAt
  = λ src pos buf high →
      if (rd_word src pos 2 30044)
      then (if (rd_is_low (rd_hex4 src (Reaver.BPLAN.add pos 2)))
            then rd_string_go src (Reaver.BPLAN.add pos 6) (rd_put_utf8 buf (rd_pair_code high (rd_hex4 src (Reaver.BPLAN.add pos 2))))
            else TextFailed pos)
      else TextFailed pos
```

## Values

`rd_value` reads one value at `pos` (whitespace first) at nesting `depth`,
the root being 0. Its arms are the table above.

The reader's mutually recursive functions (a value, an array, an object)
never call one another from inside a constructor `match` arm: they ask the
step accessors below and branch with `if`. A call to a sibling of a
recursive group from a field-bearing arm is miscompiled by both compilers
today (the arm's handler drops the group's shared capture; the Gallowglass
papercuts list carries the repro), and the accessors keep the reader off it.

<a name="chunk-read-values"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-values`</sub>

```gallowglass {#read-values file="substrate/crates/platform/gls/core/read.gls"}
let rd_step_ok : ValueAt → {} Nat
  = λ step → match step { | ValueAt _ _ → 1 | ValueFailed _ → 0 }

let rd_step_value : ValueAt → {} NfDatum
  = λ step → match step { | ValueAt value _ → value | ValueFailed _ → NfNull }

let rd_step_next : ValueAt → {} Nat
  = λ step → match step { | ValueAt _ next → next | ValueFailed pos → pos }

let rd_text_ok : TextAt → {} Nat
  = λ step → match step { | TextAt _ _ → 1 | TextFailed _ → 0 }

let rd_text_text : TextAt → {} Text
  = λ step → match step { | TextAt txt _ → txt | TextFailed _ → "" }

let rd_text_next : TextAt → {} Nat
  = λ step → match step { | TextAt _ next → next | TextFailed pos → pos }

let rd_digits : Text → Nat → Nat → Nat → {} NatAt
  = λ src pos acc seen →
      if (rd_is_digit (rd_at src pos))
      then rd_digits src (Reaver.BPLAN.add pos 1)
             (Reaver.BPLAN.add (Reaver.BPLAN.mul acc 10) (Reaver.BPLAN.sub (rd_at src pos) 48))
             (Reaver.BPLAN.add seen 1)
      else if (Reaver.BPLAN.eq seen 0) then NatFailed pos
      else NatAt acc pos

let rd_digit_end : Text → Nat → {} Nat
  = λ src pos →
      if (rd_is_digit (rd_at src pos)) then rd_digit_end src (Reaver.BPLAN.add pos 1) else pos

-- a `.`, `e` or `E` after an integer's digits makes it a number with a fraction or an exponent
let rd_is_real : Nat → {} Nat
  = λ byte →
      if (Reaver.BPLAN.eq byte 46) then 1
      else if (Reaver.BPLAN.eq byte 101) then 1
      else Reaver.BPLAN.eq byte 69

-- at least one digit is owed at `pos`; `NatAt 0 end` past them
let rd_owed_digits : Text → Nat → {} NatAt
  = λ src pos →
      if (Reaver.BPLAN.eq (rd_digit_end src pos) pos) then NatFailed pos
      else NatAt 0 (rd_digit_end src pos)

let rd_fraction : Text → Nat → {} NatAt
  = λ src pos →
      if (Reaver.BPLAN.eq (rd_at src pos) 46) then rd_owed_digits src (Reaver.BPLAN.add pos 1)
      else NatAt 0 pos

-- past an exponent's optional sign
let rd_exponent_sign : Text → Nat → {} Nat
  = λ src pos →
      if (Reaver.BPLAN.eq (rd_at src pos) 43) then Reaver.BPLAN.add pos 1
      else if (Reaver.BPLAN.eq (rd_at src pos) 45) then Reaver.BPLAN.add pos 1
      else pos

let rd_exponent : Text → Nat → {} NatAt
  = λ src pos →
      if (Reaver.BPLAN.eq (rd_at src pos) 101) then rd_owed_digits src (rd_exponent_sign src (Reaver.BPLAN.add pos 1))
      else if (Reaver.BPLAN.eq (rd_at src pos) 69) then rd_owed_digits src (rd_exponent_sign src (Reaver.BPLAN.add pos 1))
      else NatAt 0 pos

let rd_real_end : Text → Nat → NatAt → {} ValueAt
  = λ src start step → match step {
      | NatAt _ pos → ValueAt (NfNumber (rd_slice src start pos)) pos
      | NatFailed pos → ValueFailed pos
    }

let rd_real : Text → Nat → NatAt → {} ValueAt
  = λ src start step → match step {
      | NatAt _ pos → rd_real_end src start (rd_exponent src pos)
      | NatFailed pos → ValueFailed pos
    }

let rd_integer : Nat → Nat → {} NfDatum
  = λ negative value →
      if (Reaver.BPLAN.eq negative 0) then NfNat value
      else if (Reaver.BPLAN.eq value 0) then NfNat 0
      else NfNegative value

let rd_number_after : Text → Nat → Nat → NatAt → {} ValueAt
  = λ src start digits step → match step {
      | NatAt value pos →
          if (rd_is_real (rd_at src pos)) then rd_real src start (rd_fraction src pos)
          else ValueAt (rd_integer (nat_lt start digits) value) pos
      | NatFailed pos → ValueFailed pos
    }

-- `start` is the number's first byte (its `-` when it has one), `digits` its first digit
let rd_number : Text → Nat → Nat → {} ValueAt
  = λ src start digits → rd_number_after src start digits (rd_digits src digits 0 0)

let rd_text_value : TextAt → {} ValueAt
  = λ step → match step {
      | TextAt txt pos → ValueAt (NfText txt) pos
      | TextFailed pos → ValueFailed pos
    }

let rd_literal : Text → Nat → Nat → Nat → NfDatum → {} ValueAt
  = λ src pos count word value →
      if (rd_word src pos count word) then ValueAt value (Reaver.BPLAN.add pos count) else ValueFailed pos

let rd_reverse_items : NfItems → NfItems → {} NfItems
  = λ items acc →
      if (nf_is_empty items) then acc else rd_reverse_items (nf_rest items) (NfItem (nf_first items) acc)

-- `fields` newest first; a field whose key a later copy already holds is dropped
let rd_last_fields : NfFields → NfFields → {} NfFields
  = λ fields acc →
      if (nf_no_fields fields) then acc
      else if (nf_holds (nf_key (nf_head_field fields)) acc) then rd_last_fields (nf_tail_fields fields) acc
      else rd_last_fields (nf_tail_fields fields) (NfField (nf_head_field fields) acc)

let rd_value : Text → Nat → Nat → {} ValueAt
  = λ src start depth → rd_value_at src (rd_skip src start) depth

let rd_value_at : Text → Nat → Nat → {} ValueAt
  = λ src pos depth →
      if (nat_lt 63 depth) then ValueFailed pos
      else if (Reaver.BPLAN.eq (rd_at src pos) 123) then rd_object_open src (Reaver.BPLAN.add pos 1) depth
      else if (Reaver.BPLAN.eq (rd_at src pos) 91) then rd_array_open src (Reaver.BPLAN.add pos 1) depth
      else if (Reaver.BPLAN.eq (rd_at src pos) 34) then rd_text_value (rd_string_go src (Reaver.BPLAN.add pos 1) (Buf 0 0))
      else if (Reaver.BPLAN.eq (rd_at src pos) 116) then rd_literal src pos 4 1702195828 (NfBool 1)
      else if (Reaver.BPLAN.eq (rd_at src pos) 102) then rd_literal src pos 5 435728179558 (NfBool 0)
      else if (Reaver.BPLAN.eq (rd_at src pos) 110) then rd_literal src pos 4 1819047278 NfNull
      else if (Reaver.BPLAN.eq (rd_at src pos) 45) then rd_number src pos (Reaver.BPLAN.add pos 1)
      else rd_number src pos pos

let rd_array_open : Text → Nat → Nat → {} ValueAt
  = λ src start depth →
      if (Reaver.BPLAN.eq (rd_at src (rd_skip src start)) 93)
      then ValueAt (NfList NfNoItems) (Reaver.BPLAN.add (rd_skip src start) 1)
      else rd_array_items src start depth NfNoItems

let rd_array_items : Text → Nat → Nat → NfItems → {} ValueAt
  = λ src pos depth items → rd_array_after src depth items (rd_value src pos (Reaver.BPLAN.add depth 1))

let rd_array_after : Text → Nat → NfItems → ValueAt → {} ValueAt
  = λ src depth items step →
      if (rd_step_ok step)
      then rd_array_sep src (rd_skip src (rd_step_next step)) depth (NfItem (rd_step_value step) items)
      else step

let rd_array_sep : Text → Nat → Nat → NfItems → {} ValueAt
  = λ src pos depth items →
      if (Reaver.BPLAN.eq (rd_at src pos) 44) then rd_array_items src (Reaver.BPLAN.add pos 1) depth items
      else if (Reaver.BPLAN.eq (rd_at src pos) 93)
      then ValueAt (NfList (rd_reverse_items items NfNoItems)) (Reaver.BPLAN.add pos 1)
      else ValueFailed pos

let rd_object_open : Text → Nat → Nat → {} ValueAt
  = λ src start depth →
      if (Reaver.BPLAN.eq (rd_at src (rd_skip src start)) 125)
      then ValueAt (NfObject NfNoFields) (Reaver.BPLAN.add (rd_skip src start) 1)
      else rd_object_field src (rd_skip src start) depth NfNoFields

let rd_object_field : Text → Nat → Nat → NfFields → {} ValueAt
  = λ src pos depth fields →
      if (Reaver.BPLAN.eq (rd_at src pos) 34)
      then rd_object_key src depth fields (rd_string_go src (Reaver.BPLAN.add pos 1) (Buf 0 0))
      else ValueFailed pos

let rd_object_key : Text → Nat → NfFields → TextAt → {} ValueAt
  = λ src depth fields step →
      if (rd_text_ok step)
      then rd_object_colon src (rd_skip src (rd_text_next step)) depth fields (rd_text_text step)
      else ValueFailed (rd_text_next step)

let rd_object_colon : Text → Nat → Nat → NfFields → Text → {} ValueAt
  = λ src pos depth fields key →
      if (Reaver.BPLAN.eq (rd_at src pos) 58)
      then rd_object_value src depth fields key (rd_value src (Reaver.BPLAN.add pos 1) (Reaver.BPLAN.add depth 1))
      else ValueFailed pos

let rd_object_value : Text → Nat → NfFields → Text → ValueAt → {} ValueAt
  = λ src depth fields key step →
      if (rd_step_ok step)
      then rd_object_sep src (rd_skip src (rd_step_next step)) depth (NfField (NfPair key (rd_step_value step)) fields)
      else step

let rd_object_sep : Text → Nat → Nat → NfFields → {} ValueAt
  = λ src pos depth fields →
      if (Reaver.BPLAN.eq (rd_at src pos) 44)
      then rd_object_field src (rd_skip src (Reaver.BPLAN.add pos 1)) depth fields
      else if (Reaver.BPLAN.eq (rd_at src pos) 125)
      then ValueAt (NfObject (rd_last_fields fields NfNoFields)) (Reaver.BPLAN.add pos 1)
      else ValueFailed pos
```

## The readers

`json_read` reads a whole text as one value, whitespace allowed around
it; `json_read_from` does the same from an offset to the end.

JSON is only the text a model, a tool or a face spells a value in
(`x0k:architecture/servitor-as-cell` §10): a body reads it once, here, and
passes on the value, never the text; the value is checked against its
operation's declared shape where it crosses. `json_of_nf`
(`Core.Json.Object`) gives the same value as `Core.Json`, the constructors
`x0k-datum-plan` spells a Datum in.

<a name="chunk-read-json"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-json`</sub>

```gallowglass {#read-json file="substrate/crates/platform/gls/core/read.gls"}
let rd_finish : Text → ValueAt → {} JsonRead
  = λ src step → match step {
      | ValueAt value next →
          if (Reaver.BPLAN.eq (rd_skip src next) (rd_len src)) then JsonRead value else JsonRefused (rd_skip src next)
      | ValueFailed pos → JsonRefused pos
    }

let json_read_from : Text → Nat → {} JsonRead
  = λ src pos → rd_finish src (rd_value src pos 0)

let json_read : Text → {} JsonRead
  = λ src → json_read_from src 0
```

`rd_find` and `rd_find_back` are the reader's scans for one byte: the first
`byte` at or after `pos` and below `stop` (or `stop`), and the position just
past the last `byte` below `stop` and not below `pos` (or `pos`). A line
feed's `rd_find_back` is where the line ending at `stop` starts. Both are
jetted, so a body that looks at the end of a long text does not walk it a
byte at a time.

<a name="chunk-read-scan"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-scan`</sub>

```gallowglass {#read-scan file="substrate/crates/platform/gls/core/read.gls"}
let rd_find : Nat → Text → Nat → Nat → {} Nat
  = λ byte src pos stop →
      if (nat_lt pos stop)
      then (if (Reaver.BPLAN.eq (rd_at src pos) byte) then pos
            else rd_find byte src (Reaver.BPLAN.add pos 1) stop)
      else stop

let rd_find_back : Nat → Text → Nat → Nat → {} Nat
  = λ byte src pos stop →
      if (nat_lt pos stop)
      then (if (Reaver.BPLAN.eq (rd_at src (Reaver.BPLAN.sub stop 1)) byte) then stop
            else rd_find_back byte src pos (Reaver.BPLAN.sub stop 1))
      else pos
```

`marker_payload` finds the survey's shape: the LAST line whose first
non-blank bytes are the marker, and the rest of that line, trimmed.
`SERVITOR-SURVEY: reused` answers `Marked "reused"`; the caller decides
what a word means and reads anything else with `json_read`.

<a name="chunk-read-marker"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-marker`</sub>

```gallowglass {#read-marker file="substrate/crates/platform/gls/core/read.gls"}
let rd_line_end : Text → Nat → {} Nat
  = λ src pos →
      if (nat_lt pos (rd_len src))
      then (if (Reaver.BPLAN.eq (rd_at src pos) 10) then pos else rd_line_end src (Reaver.BPLAN.add pos 1))
      else rd_len src

let rd_marker_check : Text → Text → Nat → Nat → Marked → {} Marked
  = λ src marker pos stop found →
      if (nat_lt stop (Reaver.BPLAN.add pos (rd_len marker))) then found
      else if (Reaver.BPLAN.eq (rd_bytes_at src pos (rd_len marker)) (Core.Text.Prim.text_nat marker))
      then Marked (rd_trimmed src (Reaver.BPLAN.add pos (rd_len marker)) stop)
      else found

let rd_marker_go : Text → Text → Nat → Marked → {} Marked
  = λ src marker pos found →
      if (nat_lt (rd_len src) pos) then found
      else rd_marker_go src marker (Reaver.BPLAN.add (rd_line_end src pos) 1)
             (rd_marker_check src marker (rd_trim_start src pos (rd_line_end src pos)) (rd_line_end src pos) found)

let marker_payload : Text → Text → {} Marked
  = λ src marker → rd_marker_go src marker 0 Unmarked
```

`json_last_object` finds the judge's shape. Models fence their JSON and
narrate before it, so the text is trimmed, its leading `` ```json `` or
`` ``` `` fences and trailing `` ``` `` fences stripped, and then the
reader tries each `{` from the right and keeps the first whose suffix
reads whole. Only the LAST top-level object can satisfy that, and a
nested one never does, because its suffix still carries its parent's
closing bytes. Nothing found, it reads the whole stripped text. The value
it answers is read once and passed on, as `json_read`'s is.

<a name="chunk-read-last-object"></a><sub>`substrate/crates/platform/gls/core/read.gls` · `#read-last-object`</sub>

```gallowglass {#read-last-object file="substrate/crates/platform/gls/core/read.gls"}
let rd_strip_prefix : Text → Nat → Nat → {} Text
  = λ src count word →
      if (rd_word src 0 count word) then rd_strip_prefix (rd_slice src count (rd_len src)) count word else src

let rd_strip_suffix : Text → Nat → Nat → {} Text
  = λ src count word →
      if (nat_lt (rd_len src) count) then src
      else if (rd_word src (Reaver.BPLAN.sub (rd_len src) count) count word)
      then rd_strip_suffix (rd_slice src 0 (Reaver.BPLAN.sub (rd_len src) count)) count word
      else src

-- the json fence (7 bytes) and the bare fence (3 bytes), little-endian
let rd_unfenced : Text → {} Text
  = λ src →
      rd_trim_all (rd_strip_suffix (rd_strip_prefix (rd_strip_prefix (rd_trim_all src) 7 31084788934795360) 3 6316128) 3 6316128)

let rd_last_pick : Text → Nat → JsonRead → {} JsonRead
  = λ src pos result → if (json_read_ok result) then result else rd_last_from src pos

let rd_last_from : Text → Nat → {} JsonRead
  = λ src upto →
      if (Reaver.BPLAN.eq upto 0) then json_read src
      else if (Reaver.BPLAN.eq (rd_at src (Reaver.BPLAN.sub upto 1)) 123)
      then rd_last_pick src (Reaver.BPLAN.sub upto 1) (json_read_from src (Reaver.BPLAN.sub upto 1))
      else rd_last_from src (Reaver.BPLAN.sub upto 1)

let json_last_object : Text → {} JsonRead
  = λ src → rd_last_from (rd_unfenced src) (rd_len (rd_unfenced src))
```

## Who reads with it

- The work loop's survey body (`work_loop_sense_survey`,
  `x0k:implementation/servitor/standing-cargo`) reads
  `marker_payload summary "SERVITOR-SURVEY:"`, then `json_read` on the
  payload unless it is `reused`, and the `SERVITOR-PROPOSALS:` section the
  same way; the `sensed` observation hands it the returned text unread.
- The judgment method's reading (`judgment_read`, `methodologies/judgment-read.gls`)
  and the critic method's report (`critic_report`, `methodologies/critic.gls`)
  read `json_last_object` on a reply.

The checks are `substrate/crates/platform/gls/demo/read-tests.gls`
(`x0k-plan`'s `gls_reader` test runs each through the self-hosted
compiler and requires 1).

The checks run through the self-hosted compiler; each reduces to 1. Their markers
are neutral (`REPORT-SURVEY:`): `marker_payload` takes its marker as an
argument, and what the checks hold is the reading, not any one caller's reply.

<a name="chunk-read-tests"></a><sub>`substrate/crates/platform/gls/demo/read-tests.gls` · `#read-tests`</sub>

```gallowglass {#read-tests file="substrate/crates/platform/gls/demo/read-tests.gls"}
use Core.Text.Jet { text_eq }
use Core.Nf { NfDatum, NfItems, nf_tag, nf_nat, nf_bool, nf_text, nf_number, nf_fields, nf_field_count, nf_get, nf_get_nat, nf_get_text, nf_get_items, nf_length, nf_count, nf_first }
use Core.Read { JsonRead, Marked, json_read, json_read_from, json_read_ok, json_read_value, json_refused_at, marker_payload, found_ok, found_text, json_last_object }

external mod Reaver.BPLAN {
  eq : Nat → Nat → Nat
}

let value_of : Text → {} NfDatum
  = λ src → json_read_value (json_read src)

let survey_text : Text
  = "Survey follows.\nREPORT-SURVEY: {\"generated_at\": \"2026-09-29T00:00:00Z\", \"entries\": [{\"rank\": 1, \"statement\": \"s\"}, {\"rank\": 2}], \"below_the_line\": {\"count\": 3, \"rule\": \"r\"}}\nREPORT-PROPOSALS: []"

let judge_text : Text
  = "Here is my verdict.\n```json\n{\"verdict\": \"reject\", \"gaps\": [{\"gap\": \"no test\", \"severity\": \"blocking\"}]}\n```"

let t_null : Nat = Reaver.BPLAN.eq (nf_tag (value_of " null ")) 0
let t_true : Nat = nf_bool (value_of "true")
let t_false : Nat = Reaver.BPLAN.eq (nf_tag (value_of "false")) 5
let t_nat : Nat = Reaver.BPLAN.eq (nf_nat (value_of "  4096 ")) 4096
let t_negative : Nat = Reaver.BPLAN.eq (nf_tag (value_of "-7")) 6
let t_minus_zero : Nat = Reaver.BPLAN.eq (nf_tag (value_of "-0")) 2
let t_fraction : Nat = text_eq (nf_number (value_of "1.5")) "1.5"
let t_exponent : Nat = text_eq (nf_number (value_of " -2.5E+3 ")) "-2.5E+3"
let t_number_tag : Nat = Reaver.BPLAN.eq (nf_tag (value_of "1e-3")) 7
let t_real_negative_zero : Nat = text_eq (nf_number (value_of "-0.0")) "-0.0"
let t_bare_dot_refused : Nat = Reaver.BPLAN.eq (json_refused_at (json_read "1.")) 2
let t_bare_exponent_refused : Nat = Reaver.BPLAN.eq (json_refused_at (json_read "1e+")) 3
let t_leading_dot_refused : Nat = Reaver.BPLAN.eq (json_read_ok (json_read ".5")) 0
let t_last_key_wins : Nat = Reaver.BPLAN.eq (nf_get_nat "a" (value_of "{\"a\": 1, \"b\": 2, \"a\": 3}")) 3
let t_last_key_once : Nat = Reaver.BPLAN.eq (nf_field_count (nf_fields (value_of "{\"a\": 1, \"b\": 2, \"a\": 3}"))) 2
let t_escapes : Nat = text_eq (nf_text (value_of "\"a\\n\\\"\\u00e9\\ud83d\\ude00/\\/\"")) "a\n\"é😀//"
let t_lone_surrogate_refused : Nat = Reaver.BPLAN.eq (json_read_ok (json_read "\"\\ud83d\"")) 0
let t_control_refused : Nat = Reaver.BPLAN.eq (json_read_ok (json_read "\"a\tb\"")) 0
let t_array : Nat = Reaver.BPLAN.eq (nf_length (value_of "[1, [2, 3], {}, \"x\"]")) 4
let t_array_order : Nat = Reaver.BPLAN.eq (nf_nat (nf_first (nf_get_items "a" (value_of "{\"a\": [7, 8]}")))) 7
let t_empty_array : Nat = Reaver.BPLAN.eq (nf_length (value_of "[ ]")) 0
let t_object : Nat = Reaver.BPLAN.eq (nf_get_nat "b" (value_of "{\"a\": 1, \"b\": 22}")) 22
let t_object_text : Nat = text_eq (nf_get_text "name" (value_of "{ \"name\" : \"x y\" }")) "x y"
let t_empty_object : Nat = Reaver.BPLAN.eq (nf_tag (value_of "{}")) 4
let t_trailing_refused : Nat = Reaver.BPLAN.eq (json_refused_at (json_read "{} x")) 3
let t_missing_comma_refused : Nat = Reaver.BPLAN.eq (json_read_ok (json_read "[1 2]")) 0
let t_depth_63_read : Nat = json_read_ok (json_read "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]")
let t_depth_64_refused : Nat = Reaver.BPLAN.eq (json_read_ok (json_read "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]")) 0
let t_from : Nat = Reaver.BPLAN.eq (nf_length (json_read_value (json_read_from "xx [1]" 2))) 1
let t_marker_last : Nat = text_eq (found_text (marker_payload "prose\n  REPORT-SURVEY:  {\"a\":1} \nREPORT-SURVEY: reused\r\ntrailing prose" "REPORT-SURVEY:")) "reused"
let t_marker_missing : Nat = Reaver.BPLAN.eq (found_ok (marker_payload "no marker here" "REPORT-SURVEY:")) 0
let t_survey_rank : Nat = Reaver.BPLAN.eq (nf_get_nat "rank" (nf_first (nf_get_items "entries" (value_of (found_text (marker_payload survey_text "REPORT-SURVEY:")))))) 1
let t_survey_count : Nat = Reaver.BPLAN.eq (nf_get_nat "count" (nf_get "below_the_line" (value_of (found_text (marker_payload survey_text "REPORT-SURVEY:"))))) 3
let t_judge_verdict : Nat = text_eq (nf_get_text "verdict" (json_read_value (json_last_object judge_text))) "reject"
let t_judge_gaps : Nat = Reaver.BPLAN.eq (nf_count (nf_get_items "gaps" (json_read_value (json_last_object judge_text)))) 1
let t_judge_narrated : Nat = text_eq (nf_get_text "verdict" (json_read_value (json_last_object "I weighed {this} first. {\"verdict\": \"accept\", \"gaps\": [{\"gap\": \"g\"}]}"))) "accept"
let t_judge_none : Nat = Reaver.BPLAN.eq (json_read_ok (json_last_object "no json at all")) 0
let t_judge_fraction : Nat = text_eq (nf_get_text "verdict" (json_read_value (json_last_object "Weighed. {\"verdict\": \"accept\", \"confidence\": 0.8, \"cost\": 1e-3}"))) "accept"
let t_judge_unicode_blanks : Nat = text_eq (nf_get_text "verdict" (json_read_value (json_last_object "　{\"verdict\": \"reject\"}  "))) "reject"
let t_marker_unicode_blanks : Nat = text_eq (found_text (marker_payload " REPORT-SURVEY: reused　\n" "REPORT-SURVEY:")) "reused"
```
