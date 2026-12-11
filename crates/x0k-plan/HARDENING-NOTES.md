# PLAN VM hardening inventory

## Findings and outcome

The audit found 31 explicit panic macros/calls plus hostile-reachable direct
indexing, recursive decoding, integer narrowing, unchecked offset/count
arithmetic, and attacker-controlled allocation/loop counts. All explicit panic
sites in the requested source set are gone. Wire/seed/table/value failures now
return the structured `EvalError` variants `InvalidInput`, `ResourceLimit`,
`MissingValue`, `IntegerOutOfRange`, `InvalidOpcode`, or
`InternalInvariant`.

The important adversarial changes are:

- JSON recursion is capped: the data codec at `MAX_CODEC_DEPTH` (1024), the full-value codec at `MAX_FULL_DUMP_DEPTH` (4096; its walks are iterative and the bound is what `serde_json` round-trips on a 2 MiB stack), the cell data codec at `MAX_DATA_DEPTH` (64), and `vm_server` request lines are depth-scanned against `MAX_CODEC_DEPTH + 2` before the parse (a request value may instead cross as a data-only flat table, which never nests, so a list longer than the tree bound still crosses); nat hex is canonical and
  capped at 4096 digits; table rows are capped and all indices are checked;
- seed header counts, offsets, byte products, scope references, fragment
  widths, fragment sizes, and padding are checked before use; total decoded
  items are capped at 1,000,000;
- evaluator stacks, continuation pops, environment/primitive/opcode arguments,
  depth counters, application-spine argument counts, and diagnostic counters
  cannot wrap or index unchecked;
- both served binaries translate file/stdin/wire failures into `EvalError`
  before their outer protocol/CLI boundary. CLI usage failure remains an
  intentional startup exit, not a panic;
- `vectors/hostile/` contains 21 cases and `tests/hostile.rs` walks every JSON
  case under `catch_unwind`, requiring `Err` and rejecting both `Ok` and panic.

No site required retaining a panic. Places that are unreachable by the
machine's construction still return `EvalError::InternalInvariant`; the lone
non-`Result` arity exhaustiveness fallback is marked with a
`PANIC-JUSTIFIED` proof and returns a conservative value rather than panicking.

Final validation on 2026-07-19:

- panic grep: `0` unjustified sites;
- hostile corpus: `21` JSON vectors, integration target `1 passed`;
- full crate tests: `28 passed` (`25` contract + `1` hostile + `2` jets);
- required fuzz seed/count: `767` matches, `233` both-error agreements,
  `0` divergences;
- baseline differential harness: `32 passed`, `0 failed`, including `40`
  canonical-byte and `23` seed-byte/pin-ID assertions.

## Site inventory

Line numbers describe the hardened tree. A row may group adjacent instances of
the same original hazard; every original `.unwrap()`, `.expect()`,
`unreachable!`, direct index/slice, unchecked length expression, or untrusted
integer narrowing in the requested files is represented below.

| File:line(s) | Class | Hostile-reachable? | Disposition |
|---|---|---:|---|
| `src/value.rs` (entire file) | Audit baseline | No sites found | Value constructors/equality contain no panic macro, direct index, slice, narrowing, or length arithmetic. |
| `src/codec.rs:31-48` | Giant/non-canonical nat parse and allocation | Yes | Width cap and canonical lowercase/minimal check return typed errors before `BigUint` parsing. |
| `src/codec.rs:63-139` | Recursive full-dump decode; formerly direct `arr[n]` | Yes | Depth guard, checked child accessor, and checked depth increment. |
| `src/codec.rs:74-102` | Node-id conversion/reference lookup | Yes | `as_u64` and map lookup return structured input errors. |
| `src/codec.rs:164-188` | Table allocation, root `u64 as usize` | Yes | Row cap plus `usize::try_from`; missing/out-of-range root is `Err`. |
| `src/codec.rs:189-237` | Former table-row `arr[n]` and operand `u64 as usize` | Yes | Checked field accessor, checked narrowing, backward-reference lookup. |
| `src/codec.rs:248-271` | Recursive data decode and direct slicing/indexing | Yes | Depth guard and guarded fields. |
| `src/codec.rs:298-304` | Three former `expect` calls on dump stack | No (machine invariant) | `InternalInvariant` errors preserve panic-freedom if the invariant regresses. |
| `src/seed.rs:54-63` | Bit-writer output indexing / length rounding | No (writer construction) | `div_ceil` plus guarded `get_mut`; no direct index remains. |
| `src/seed.rs:124-130` | Traversal/table growth | Indirectly | Serialization item cap prevents attacker-built values from growing work/table without bound. |
| `src/seed.rs:158-160` | Former `p1_rows[law_depth]` | No (law-depth invariant) | Guarded lookup returning `InternalInvariant`. |
| `src/seed.rs:181-214` | Seven former intern-stack `expect` calls; depth subtraction | No (work-item invariant) | Typed invariant errors and `checked_sub`. |
| `src/seed.rs:266-310` | Scope/count increments and `len() as u64` | No (serializer-owned sizes) | Checked increments and `try_from`, still error-returning if construction assumptions fail. |
| `src/seed.rs:316-350` | Bignat width arithmetic, resize length, three former atom conversion `expect`s | No (classified atoms) | Checked multiply/conversions and typed invariant errors. |
| `src/seed.rs:356-402` | Aggregate scope arithmetic, former `remap[n]`, former unreachable atom arm | No (serializer table invariant) | Checked sums/lookups/increment and typed invariant error. |
| `src/seed.rs:430-455` | Bit-reader direct index, bit-position increment, width shifts | Yes | Guarded byte lookup, checked increment, and 64-bit width cap. |
| `src/seed.rs:476-491` | Fragment size-of-size shift overflow | Yes | Refuses unary widths above 63 before shifting. |
| `src/seed.rs:501-527` | Five header slices and former `try_into().expect` | Yes | Checked start/end, guarded slice, fallible exact-array conversion. |
| `src/seed.rs:528-560` | Five `u64` counts narrowed/added; hostile allocation/loops | Yes | `try_from`, checked total, and one-million-item resource cap. |
| `src/seed.rs:563-589` | Former `offset + n`; bignat-size table length | Yes | `checked_add`/`checked_mul` and preflight truncation check. |
| `src/seed.rs:590-614` | Bignat word-count byte multiply; former two exact-slice `expect`s | Yes | Checked narrowing/product and fallible exact-array conversions. |
| `src/seed.rs:616-628` | Former one-byte `[0]` and `data[offset..]` | Yes | `first()` and guarded tail slice. |
| `src/seed.rs:629-690` | Fragment count/size loops, `u64 as usize`, scope direct indices, ignored leaf prefix | Yes | Size cap, checked narrowing/lookups, canonical leaf-prefix validation. |
| `src/seed.rs:692-703` | Trailing bits and empty scope | Yes | Non-zero padding and empty values return typed errors. |
| `src/eval.rs:108-137` | App-layer counter and former exhaustive `unreachable!` | No (loop proof) | Arbitrary-width counter; `PANIC-JUSTIFIED` proof with non-panicking conservative fallback. |
| `src/eval.rs:235-248` | Former `work.len()+vals.len()` overflow; evaluator depth | Yes | Saturating bound comparison and resource-limit variants. |
| `src/eval.rs:283-306` | Quadratic App flattening and uncounted argument growth | Yes | Linear reverse/append flattening with one-million-argument cap. |
| `src/eval.rs:315-332` | Law arity `BigUint -> usize` | Yes | Checked conversion with structured range error. |
| `src/eval.rs:354` | Former environment direct index | Yes | Shared checked `value_at` accessor. |
| `src/eval.rs:386-523` | Value-stack `expect`, three `unreachable!`, eager arg index, empty `remove(0)`, `n+1` | Indirectly | Every continuation consumes via typed checked pop/access/arithmetic. |
| `src/eval.rs:532-568` | Opcode 0/1/2/66 direct indices and six iterator `unwrap`s | Yes | Checked opcode arguments; malformed/unknown opcode is typed `Err`. |
| `src/eval.rs:580-625` | BPLAN head/tail and Pin/Law/Elim direct indices | Yes | Checked access after explicit arity validation. |
| `src/eval.rs:632-651` | Former unknown-primitive `unreachable!` | No (known-name gate) | Proven construction fallback is non-panicking; unknown names are rejected earlier. |
| `src/eval.rs:675-706` | Primitive tail/Elim/Trace/first-arg direct indices | Yes | Checked access and arity error. |
| `src/eval.rs:713-798` | `acc[i]`, `args[i]`, shift narrowing, Sz counter | Yes | Shared checked access, checked shift conversion/count, typed errors. |
| `src/eval.rs:866` | Jet fire counter addition | No practical hostile path | Saturating diagnostic counter. |
| `src/bin/vm_server.rs:82-93` | Two child-pipe `unwrap`s | No (spawn configuration invariant) | Typed invariant errors. |
| `src/bin/vm_server.rs:153-164` | Sidecar option `unwrap`; response direct index | Yes after sidecar input | Checked state and response fields. |
| `src/bin/vm_server.rs:202-214` | Resume `expect` and handle lookup | Yes (wire) | Missing compile state/handle returns typed input error. |
| `src/bin/vm_server.rs:222-253` | Tag narrowing, three Pending arg indices, handle `+1` | Yes (wire/evaluated data) | Checked conversions/access and resource-limit overflow. |
| `src/bin/vm_server.rs:274-283` | Done arg direct index | Yes | Arity check plus guarded access. |
| `src/bin/vm_server.rs:324-350` | Request JSON direct indices | Yes (stdin) | Guarded object fields; malformed requests become protocol error JSON. |
| `src/bin/vm_server.rs` `parse_request` | Request line parsed with serde_json's recursion limit off (a walked graph nests past 128) | Yes (stdin) | Linear string-aware pre-scan refuses lines nested past `MAX_CODEC_DEPTH + 2` (the data codec's bound plus the request object) with `ResourceLimit`, answered as `{"ok":false}`; `tests/hostile.rs` drives a 10,000-deep line through the binary. |
| `src/bin/gls_backend.rs:58-84` | Recursive output decode/depth `+1` | Yes (evaluated boundary data) | Typed 64-level guard and checked increment. |
| `src/bin/gls_backend.rs:89-132` | Recursive input encode, giant/noncanonical nat, `parts[0]`/`parts[1..]` | Yes (stdin) | Typed width/depth/canonical checks and guarded head/tail. |
| `src/bin/gls_backend.rs:148-204` | Done/Request indices, integer narrowing, stdout/stdin/JSON errors, request index `+1` | Yes | All paths return `EvalError`; checked access/conversion/arithmetic. |
| `src/bin/gls_backend.rs:211-239` | Eval bundle/result assumptions | Yes (file) | Shape errors return typed errors. |
| `src/bin/gls_backend.rs:242-260` | File/JSON/table input; CLI args | Yes except CLI startup | `run` returns typed errors; outer `die` is used only as the process boundary and CLI usage exit. |

## Hostile limits at ten times each bound (2026-10-04)

`tests/hostile_limits.rs` feeds every bound an input ten times past it, on
a 512 KiB thread under a wall-clock ceiling, with the suite capped at 16 GB
and no swap, and requires the typed refusal naming the bound. Unit tests
hold the bounds that are private to a binary. What each found:

| Bound | 10x case | Outcome |
|---|---|---|
| `MAX_CODEC_DEPTH` 1024 | data 10,270 deep in, 10,240 out | refused (`value JSON nesting depth`, `data-dump nesting depth`) |
| `MAX_FULL_DUMP_DEPTH` 4096 | 40,990 deep in, 40,960 out | refused, iterative both ways |
| `MAX_VALUE_NODES` 1M | 10M JSON nodes; a 10M-row table; a 3.3M-node dump | refused; `MAX_TABLE_ROWS` is shadowed (a row is at least one node) |
| `MAX_VALUE_STRING_BYTES` 16 MiB | 160 MiB string | refused |
| `MAX_NAT_HEX_DIGITS` 2 MiB | a 10 MiB nat dumped; 20 MiB of hex loaded | refused from the bit count, before the hex is written |
| `MAX_WIRE_BYTES` 32 MiB | 320 MiB line read; 320 MiB answer | refused having read the bound and 64 KiB |
| `MAX_DATA_DEPTH` 64 | 640 deep, both encoders and the decoder | refused |
| `MAX_SEQ_ITEMS` 2^20 | 10.5M items in and out | refused |
| `MAX_DATA_NODES`, `MAX_TABLE_DATA_NODES` 4M | 2^26-leaf shared values | refused by count |
| `MAX_SEED_ITEMS` 1M | header claiming 10M; a 10M-node value saved | refused before allocating |
| `DEPTH_LIMIT` 100,000 | head nested 1M deep | **hung (O(depth x spine) arity walks), fixed**: refused in ms (machine, "Arity") |
| `WORK_STACK_LIMIT` 1M | 10M-deep recursion | refused (`eval.rs` `a_non_tail_recursion_still_refuses_at_the_bound`) |
| width bound (`X0K_VM_NAT_BITS`) | Bex/Lsh/Mul/Add/Inc to 10x, default and 4096; on the server | refused before allocating; the compiler needs wider than a narrow bound |
| run step budget, step allowance | a loop costing 10x | refused at exactly the budget |
| memory allowance | a walk building 10x | refused at the step that crossed it |
| `JET_ARG_STEP_BUDGET` 1M | an argument costing 10x; one costing 100x a run's allowance | declined, the law answers; **its steps were charged to no budget (780,046 run under 7,800, charged 5), fixed 2026-10-04**: charged to the run, refused at exactly the allowance |
| `MAX_DEBUG_NODES` 4M | 2^26-leaf shared value | stops at the bound |
| `MAX_EMIT_BYTES` 64 MiB | text of 2^30 leaves | refused |
| `MAX_REQUEST_DEPTH` 8 | an 80-deep line | refused, server serves on |
| server request / execution steps | a body without end | refused at exactly the budget |
| execution memory (`limits.memory`) | a body building 10x | refused, server RSS held to the budget |
| request memory (`X0K_VM_REQUEST_MEMORY`, default 2^36) | a source nested 12,000 deep under 2^33 | refused in about 10 s, RSS at its start-up 1.4 GB; cold, warm and memo compiles count alike |
| snapshot store budget | keeping 10x its bytes | the store stays within it |
| `HANDLES_HELD` 2^16 | 655,360 unresumed starts | refused past the bound, held ones resume |
| `PROGRAMS_HELD` 32 | 320 compiles | held and remembered stay at the bound |
| `ANSWER_CAP` 64 MiB | an edge claiming 10x | **truncated to the buffer, silently; fixed**: refused (`ANSWER_PAST_CAP`) |
| gls_backend wire (64 deep, 4096 hex) | 640 deep, 40,960 digits | refused |

Not bounds this unit could hold: what a request holds live (the request
memory bound counts bytes built, and the 12,000-deep source builds 31.9 GB,
less than the large real compiles, so the default admits it). The assembler reader and `emit` recurse
natively (a 2 MiB thread overflows at 8,192 levels); no compile reaches
that, because the compiler's memory gives out first (12,000 nested source
levels compile at 14 GB).

