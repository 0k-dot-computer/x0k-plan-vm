
# x0k-plan's public surface

```turtle folio:document
architecture:plan-vm-public-surface a x0k:Architecture ;
    x0k:status "accepted" ;
    x0k:summary "x0k-plan promises three interfaces of its own, the seed format, the embedding API and the vm_server protocol, held by its conformance suite. Its one extension point is a program's effect answered by resuming it: a journal, edges and grants are what an embedder builds there. It is one runtime behind x0k's one semantic host interface, which PLAN, wasm and native implementations share through runtime-specific adapters; the machine's PLAN adapter, which drives it and adapts edges, belongs to the machine's runtime, not to the evaluator. Durability is the journal's; a PLAN snapshot is an acceleration. Nothing x0k-specific is a dependency; what ships and when is x0k:publication/x0k-plan-vm." ;
    x0k:concerns "plan", "interfaces", "versioning", "evaluator", "embedding", "edges", "host-interface", "publication" ;
    x0k:motivatedBy architecture:publication-is-the-shipping-unit,
        design:publish-a-region-as-a-repository,
        intent:91bbea7d-b791-4fd7-8088-d2b667aae1c1 ;
    x0k:mentions architecture:gallowglass-substrate,
        architecture:machine-of-cogs,
        architecture:malleable-runtime,
        architecture:cell-substrate,
        architecture:operation-surface,
        architecture:core-and-edges,
        architecture:execution-journal,
        architecture:effect-identity,
        architecture:graded-introspection,
        architecture:observability-timeline,
        publication:x0k-folio,
        publication:x0k-plan-vm .
```

## Brief

x0k-plan, the PLAN runtime, is published on its own
(`x0k:publication/x0k-plan-vm`), ahead of and apart from Servitor. This
decision fixes what that publication promises.

The runtime promises three interfaces of its own, each versioned: the
**seed format** (how a PLAN value becomes bytes and a content address),
the **embedding API** (how a program in the same process runs the
evaluator as a library) and the **`vm_server` protocol** (how a host in
any language drives the VM process). Its conformance suite is how anyone
checks them.

It stays a plain library with one place to extend it. A PLAN program
reaches the world only by asking: it stops with an effect, and whoever
embeds the evaluator answers by resuming it. Recording each effect and
its answer is a journal, choosing a handler by the effect's tag is an
edge, and checking an effect before answering it is a grant. So a user
who wants any of these builds them on that seam, and x0k's machine is
one such user with no access the others lack.

The runtime is **one implementation behind x0k's one semantic host
interface**: the same host edges, operation contracts, authority limits
and state semantics that wasm and native implementations also serve,
each through an adapter of its own (`malleable-runtime` §4,
`cell-substrate` §3, `operation-surface` §5). The machine's PLAN adapter
and its one codec implement that interface over
the embedding API or the protocol, and they belong to the machine's runtime
(`machine-of-cogs` §5), not to the evaluator: x0k-plan promises nothing about
them. Anything
x0k-specific (timeline rows, the cell journal, capability grants) sits
behind interfaces as one implementation, so the runtime builds with no x0k
crate.

## Context

`gallowglass-substrate` owns PLAN evaluation and its calling conventions.
`core-and-edges` owns the shared semantic host interface. `cell-substrate` makes
Gallowglass/PLAN the default cell implementation while permitting WASM cells.
The evaluator can therefore remain a standalone component without owning session
policy, permission storage or the runtime-independent cog lifecycle.

A common semantic interface does not require a common binary calling convention.
PLAN value tables and WASM memories stay behind their adapters. Recovery and
introspection capabilities are declared explicitly; the shared interface does
not imply equivalent stack capture or identical fuel accounting.

## Decision

### Three interfaces of the runtime's own, each versioned

1. **The seed format.** This covers the byte encoding of PLAN values,
   pins content-addressed with BLAKE3 over their seed bytes, and the
   decode rules, including the refusals: non-canonical forms, and a pin
   whose interior is a redex (D-034). A seed written by one release
   reads in every later release of the same major version.
2. **The embedding API.** An evaluator instance that a program in the
   same process links: compile, run, resume, snapshot and restore, budgets
   and the jet registry. Budgets, jet mode and jets belong to the instance,
   so two evaluators in one process never share them. A run ends with a
   value, with an **effect** (a tag, an argument and the continuation that
   receives the answer), or with a suspension when its budget is spent.
   The embedder resumes an effect's continuation with the answer and a
   suspension's with a fresh budget. An effect snapshots and restores; a
   budget suspension proceeds in its process and refuses to snapshot.
3. **The `vm_server` protocol.** These are the line-protocol verbs
   (`compile`, `start`, `resume`, `snapshot`/`restore`, `shutdown` and
   any verb added after them), with values as the data codec's flat
   tables. The handshake carries a protocol version together with the
   VM's build and machine configuration (build, jet registry, jet mode).
   So a client knows what it is talking to, and a stale binary cannot
   silently answer for a fresh one. A verb's typed failures, budget
   exhaustion among them, are part of the protocol, not error strings.

`vm_server` is the embedding API behind a line protocol, for a host in
another language or another process. It also answers what it can say about
the evaluations it holds: its grade, evaluation at a cut and the effects it
retains (`graded-introspection`). The library holds no such record; an
embedder that wants one keeps it.

### The effect is the one extension point

An effect and its resumption are the only way a running program meets
anything outside the evaluator, so they are the only seam the evaluator
offers. Everything that touches the world is built there by the embedder.
Recording each effect and its answer, in order, is a journal; choosing a
handler by tag is an edge; checking an effect against what the program may
do before answering is a grant; resuming suspensions under budgets is a
scheduler. None of these needs a hook beyond the seam, and adding one never
changes the evaluator. The machine's PLAN adapter (`machine-of-cogs` §5) is
one embedder, linking the evaluator or driving `vm_server`, and has no access
another embedder lacks. The publication carries a worked example that adds a
journal and two edges.

Durable execution uses the shared journal and effect contract through an
adapter, whether the adapter links the evaluator or drives `vm_server`. The
embedding API's stability and a session's durability are separate properties.

### The host interface is shared; the machine's PLAN adapter drives x0k-plan

The host interface (which edges exist, what each operation promises,
what authority a cog holds, how its progress is recorded) is not
x0k-plan's to define. It is the one semantic interface wasm and native
implementations also serve, and its home is the decisions named in the
Brief.

The PLAN adapter is the machine's (`machine-of-cogs` §5). It owns
embedding the evaluator, linked or through its protocol, translating
PLAN values through its one codec (the data constructors NF spells values
with, whose library ships with the compiler), and adapting capability calls
to the evaluator's effects. The flat value tables and dumps of the
`vm_server` protocol are that protocol's own wire, never the host contract's
values (`core-and-edges`, § Shared host contract). Generic
admission, effect recording, child relationships and durability
enforcement follow the shared host owners. A host can include PLAN
support without WASM, and WASM support without PLAN. The evaluator does
not depend back on the host assembly or REPL. Versioned PLAN-specific
edge encodings and conformance checks remain adapter contracts; their
packaging is distinct from the semantic host interface.

### Durability belongs to the journal

A cog's progress is its journal (`execution-journal`); replay
from the journal is what recovers it, under every runtime. PLAN can
also snapshot the continuation of a program suspended at an effect as a
value (`snapshot`/`restore` in the embedding API and the protocol), and
the PLAN adapter uses that to resume without replaying from the start. A
run suspended because its budget ran out is the evaluator's stacks and
not a value: it proceeds in its process and does not snapshot, so an
embedder that must outlive its process snapshots the last effect. That is an acceleration, never a
requirement of the host interface: an adapter without snapshots must provide supported explicit-state restoration
or verified replay using retained observations. It declares its introspection
grade (`graded-introspection`) and refuses unsupported recovery, rather than
rerunning unrecorded effects or claiming arbitrary stack restoration.

### x0k is one implementation behind them

- **Observability.** The VM emits `vm_segment` and `vm_trace` as plain
  `tracing` events with a documented field schema. x0k's subscriber
  (in `x0k-env`) turns them into timeline rows. The runtime depends on
  `tracing`, never on x0k core, and the rows x0k writes are unchanged.
- **The journal.** The machine's PLAN adapter records each cog it drives through
  a journal interface: append at the head under a lease, read by
  position, range and kind, list cogs, verify the chain. A
  plain-file implementation is the default. `x0k-cell-journal` is one
  implementation.
- **Grants.** The adapter binds an edge only after a verifier admits
  it. x0k's capability system is one verifier; a local-trust profile,
  for a single owner on their own machine, is another.

A publication build therefore needs no x0k crate. The repository built
from a clean clone runs its tests with ordinary tools and no Python.

### The compiler ships with the runtime

The tracked Gallowglass fork (`third-party/gallowglass`, base plus
named divergences, `FORK.md`) and its compiler seed are part of the
runtime's published surface, with the divergence record and its
provenance. Each divergence still records the condition that would
retire it, and the fork is still offered upstream; nothing published
depends on upstream accepting it.

### The literate source is canonical, outside x0k too

The x0k-plan chapters are the source; the Rust is tangled from them.
The published repository carries both, so a user builds it with
ordinary tools and never needs folio. A contributor changes a chapter
and re-tangles with `x0k-tangle` from a named `x0k-folio` release,
the one x0k tool a contribution needs, and the repository's CI refuses
committed code that differs from a fresh tangle. What ships, on which
surface, for whom, under which licence, and in which releases is the
publication's to say (`x0k:publication/x0k-plan-vm`), not this
decision's.

## Rationale

- **The dependency runs one way.** Servitor depends on the runtime,
  and the runtime knows nothing of Servitor. Publishing them together
  would tie a nearly stable runtime to a host that is still being
  rewritten as Gallowglass bodies and edges.
- **One seam keeps the evaluator small.** A journal, edges, grants and
  scheduling are each a way of answering effects, so none of them has to
  live in the evaluator, and an outside user can build any of them with the
  same power x0k's machine has. A library with hooks per feature would grow
  a hook for every feature someone wanted.
- **Promise only what is the runtime's.** The host interface is shared
  with wasm and native implementations, and x0k defers committing
  exclusively to either runtime. Publishing it as x0k-plan's interface
  would make it PLAN's to change; shipping the PLAN adapter with the
  machine keeps it answerable to the shared semantics.
- **The seed format and the protocol are where PLAN is distinctive:**
  a frozen, tiny semantics in which code, data, running state and
  snapshots are one kind of value, so a saved program means the same
  thing on any conforming implementation, indefinitely. The
  conformance suite (a frozen contract corpus, three independent
  oracles, a written adjudication record) is what makes that claim
  checkable.

## Consequences

### Positive

- An outside user can run PLAN programs in process or drive the VM from
  any language without adopting x0k, and can add a journal or edges of
  their own on the effect seam. The machine's runtime brings x0k's
  edges, journal and grant verifier, built on these three interfaces.
- x0k core and the machine's runtime can change without an x0k-plan
  release, as long as the three interfaces hold.
- Choosing wasm or native for a component stays open: its edges and
  operation contracts are the same ones the machine's PLAN adapter serves.
- Servitor's publication, which comes later and separately, builds on the
  machine's runtime, which has a fixed foundation in these interfaces.

### Negative

- The seed format, the embedding API and the protocol now carry
  compatibility obligations. A breaking change needs a major version and a migration
  story.
- The fork is ours to carry indefinitely, including every base bump.
- The journal and grant interfaces add an indirection where x0k had a
  direct dependency.
- Until adapter parity is proven, "the same host interface" is a
  semantic claim the wasm and native implementations still have to
  meet, not a tested one.

## Related Decisions

- `x0k:architecture/gallowglass-substrate`: the VM process, its
  protocol, edges and `vm_host`; the held compiler and its divergence
  discipline. Its upstream-posture clause says the fork ships in the
  publication.
- `x0k:architecture/malleable-runtime` §4, `x0k:architecture/cell-substrate`
  §3, `x0k:architecture/operation-surface` §5: the one semantic host
  interface the machine's PLAN adapter serves.
- `x0k:architecture/machine-of-cogs`: the machine whose runtime holds the
  PLAN adapter, the journal, edges and grants.
- `x0k:publication/x0k-plan-vm`: what ships, for whom, and in which
  releases.
- `x0k:architecture/publication-is-the-shipping-unit` and
  `x0k:design/publish-a-region-as-a-repository`: the mechanism that
  publication uses.
- `x0k:architecture/core-and-edges`, `x0k:architecture/effect-identity`,
  `x0k:architecture/execution-journal`: what an edge is, how it
  recovers, and where progress is recorded.
- `x0k:architecture/graded-introspection`,
  `x0k:architecture/observability-timeline`: what the `tracing` events
  feed, and how a runtime without snapshots still answers.
