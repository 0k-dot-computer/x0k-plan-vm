# Embedding the evaluator: a run ends with a value or an effect

```turtle folio:document
implementation:plan-vm\/embedding a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The embedding API of x0k-plan: a program compiled to its entry, started on an Evaluator and run to a value, to an effect (a tag, an argument and the continuation that receives the answer) or to a suspension where its budget ran out; the embedder answers an effect by resuming it and a suspension by proceeding under a fresh budget, and an effect snapshots to seed bytes and restores from them. The effect is the one seam, so a journal, edges and grants are code an embedder writes around it." ;
    x0k:concerns "plan", "embedding", "evaluator", "effects", "continuations", "snapshot" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/vm-server ;
    x0k:constrainedBy architecture:plan-vm-public-surface ;
    x0k:motivatedBy intent:78a25a9a-1a1f-bc20-f621-caca026aa012 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/embed.rs" .
```

A program that links this crate wants to run a PLAN program and answer
what it asks for. Until now the only code that did that was `vm_server`,
behind a line protocol, and a Rust program in the same process had to
read the server's source to learn how a run is stepped.

The whole interface is one loop. A run ends in one of three ways: with a
**value**, and the program is finished; with an **effect**, which is a
tag saying what is asked, an argument, and the continuation that receives
the answer; or with a **suspension**, when the evaluator's budget ran out
before either. The embedder answers an effect by resuming it, lets a
suspension proceed under a fresh budget, and the run goes on to its next
end. Alice runs a program that asks one question:

```text
let mut evaluator = Evaluator::new();
let program = Program::compile(&mut evaluator, &mut compiler, source, "Echo", "prog")?;
match evaluator.start(&program, None)? {
    Outcome::Effect(request) => {
        // request.tag == program.tag("turn"), request.arg is the question
        evaluator.resume(&request, nat_u(42))?   // Outcome::Value(42)
    }
    Outcome::Value(value) => ...
    Outcome::Suspended(suspension) => {
        evaluator.set_step_allowance(100_000);
        evaluator.proceed(suspension)?         // the next end, whichever it is
    }
}
```

Nothing else reaches outside the evaluator, so nothing else needs a hook.
Writing each effect and its answer down in order is a journal. Choosing
a handler by tag is an edge. Checking an effect against what the program
may do before answering it is a grant. Each is a few lines around
`resume`, and none of them is in this crate's evaluator
(`x0k:architecture/plan-vm-public-surface`, "The effect is the one
extension point").

## The contract

- **`Program::compile`** compiles one entry of a Gallowglass source and
  keeps the signature the compiler emitted beside it: each interface the
  source declares, by pin, and the operation each effect tag names
  (`Program::signature`, `Program::effect`). `Program::from_bundle` takes a
  bundle built elsewhere, with the signature it was compiled with.
- **`Evaluator::start`** runs the entry, on an argument if it takes one,
  to its first end. **`Evaluator::resume`** hands an effect its answer and
  runs to the next. Both charge the evaluator's budgets and use its jets
  (`x0k:implementation/plan-vm/machine`, "An evaluator owns its budgets
  and its jets").
- **A value and an effect's argument are data**: both are in normal form
  when the embedder sees them.
- **An effect can be resumed more than once.** It is a value, and
  resuming it changes nothing in it, so an embedder can try an answer,
  look at what follows, and resume the same effect with another. Whether
  the program's effects make sense answered twice is the embedder's
  question.
- **An effect snapshots to seed bytes** and restores from them on any
  evaluator, in this process or a later one. The bytes hold the
  continuation, so a restored effect resumes without the program.
- **A spent budget is a suspension, not a refusal.** The run stops
  between two machine steps and keeps where it stood
  (`x0k:implementation/plan-vm/machine`, "A run that pauses where its
  budget ran out"). `Evaluator::proceed` goes on with it under whatever
  budget the evaluator then has, and reaches the end the unbounded run
  would have reached. A suspension proceeds once: it is the machine's
  stacks, not a value, and `Suspension::snapshot` refuses with
  `NoSnapshot` rather than write bytes that would not restore. An
  embedder that must survive its process snapshots the last effect
  instead, and loses the work since.
- **Every other failure is an error** and ends the run: a refusing
  primitive, a hole, the work-stack bound.

## The shape of a driven program

A cog's entry takes two functions after its own arguments: a reifier,
which turns an effect the program performs into data, and a root
continuation, which wraps the final value. With the compiler's drive
preamble those build `Effect tag arg k` and `Value v`, constructors
0 and 1. Running the entry to weak head therefore stops at one of the two
(`x0k:implementation/plan-vm/vm-server` steps the same values behind its
protocol).

<a name="chunk-embed-imports"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-imports`</sub>

```rust {#embed-imports}
//! The embedding API: run a compiled program on an [`Evaluator`] to a value
//! or an effect, and resume an effect with its answer.
//!
//! `@generated` from `corpora/x0k/implementation/plan-vm/embedding.md`.

use crate::codec::split_bundle;
use crate::eval::{force, resume_paused, run_pausable, EvalError, Evaluator, Paused, Ran};
use crate::seed::{load_seed_with_mode, save_seed, SeedLoadMode};
use crate::selfhost::CogCompiler;
use crate::signature::{Interface, Signature};
use crate::value::{app, get_nat, nat_big, nat_u, pin, str_nat, Val, V};

/// The constructors of the drive preamble's `Drive` type.
const EFFECT: u64 = 0;
const VALUE: u64 = 1;

fn refused(context: &'static str, detail: impl Into<String>) -> EvalError {
    EvalError::InvalidInput { context, detail: detail.into() }
}
```

<a name="chunk-embed-program"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-program`</sub>

```rust {#embed-program}
/// A compiled program: its entry, the two functions a driven entry takes,
/// and the signature that names each effect tag's interface and operation.
#[derive(Clone)]
pub struct Program {
    entry: V,
    reify: V,
    kroot: V,
    signature: Signature,
}

impl Program {
    /// Compile `entry` of `source`, a Gallowglass module named `module`,
    /// under `evaluator`'s budgets and jets.
    pub fn compile(
        evaluator: &mut Evaluator,
        compiler: &mut CogCompiler,
        source: &str,
        module: &str,
        entry: &str,
    ) -> Result<Program, EvalError> {
        Program::compile_using(evaluator, compiler, source, module, entry, &[])
    }

    /// Compile `entry` of `source`, which uses the modules `uses` (its
    /// whole closure, by name and text, each after the ones it uses), so
    /// the program carries their laws.
    pub fn compile_using(
        evaluator: &mut Evaluator,
        compiler: &mut CogCompiler,
        source: &str,
        module: &str,
        entry: &str,
        uses: &[(&str, &str)],
    ) -> Result<Program, EvalError> {
        evaluator.with(|| {
            let mut compiled = compiler.entries_in_set(source, module, &[entry], uses)?;
            let compiled = compiled.remove(entry).ok_or(EvalError::InternalInvariant("a compiled entry went missing"))?;
            Program::from_bundle(&compiled.value()?, compiled.signature.clone())
        })
    }

    /// A program from a bundle `(entry reify kroot)` and the signature it
    /// was compiled with.
    pub fn from_bundle(bundle: &V, signature: Signature) -> Result<Program, EvalError> {
        let (entry, reify, kroot) = split_bundle(bundle)?;
        Ok(Program { entry, reify, kroot, signature })
    }

    /// A program from its three parts, with no interfaces known.
    pub fn from_parts(entry: V, reify: V, kroot: V) -> Program {
        Program { entry, reify, kroot, signature: Signature::default() }
    }

    /// This program given `arg` before its own arguments: its entry applied
    /// to it, its signature kept. A host hands a program a value no input can
    /// carry this way, as the carrier is handed the fold it serves.
    pub fn applied(self, arg: V) -> Program {
        Program { entry: app(self.entry, arg), ..self }
    }

    /// The program's entry, before its reifier and root continuation.
    pub fn entry(&self) -> &V {
        &self.entry
    }

    /// The function that turns an effect the program performs into data.
    pub fn reify(&self) -> &V {
        &self.reify
    }

    /// The term that runs the entry on `lead`, its own arguments in order:
    /// evaluated to weak head, it stops at `Effect` or `Value`.
    pub fn call(&self, lead: &[V]) -> V {
        let entry = lead.iter().fold(self.entry.clone(), |call, arg| app(call, arg.clone()));
        app(app(entry, self.reify.clone()), self.kroot.clone())
    }

    /// The tag an effect carries for the first operation named `op`.
    pub fn tag(&self, op: &str) -> Option<u64> {
        self.signature.tag(op)
    }
}
```

## Which interface an effect belongs to

A tag says which operation an effect is, but not which interface: two
`eff` blocks may each declare a `wait`. An embedder that routes an effect to
the handler of an interface needs the interface too, and names it by pin,
because the pin is what a handler is installed for (`core-and-edges` §5).
The compiler emits both beside the law, from the declarations it parsed:
the signature lists each `eff` block as an interface, and tag *n* is the
*n*-th operation counted across them (`signature.md`). Nothing here reads
the source text. A program built from parts knows no interfaces, and an
embedder that runs one routes its tags from a table of its own.

<a name="chunk-embed-effects"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-effects`</sub>

```rust {#embed-effects}
impl Program {
    /// The signature the compiler emitted beside the program's law.
    pub fn signature(&self) -> &Signature {
        &self.signature
    }

    /// The interface and operation effect tag `tag` names.
    pub fn effect(&self, tag: u64) -> Option<(&Interface, &str)> {
        self.signature.effect(tag)
    }
}
```

## Where a program stops, unread

Under the three ends is a smaller layer, and `vm_server` stands on it
too. A program evaluated to weak head has stopped at `Effect tag arg k`
(an effect) or `Value v` (a value), and `stop_of` reads which, without
evaluating anything: the fields come back as the program left them. An
embedder uses this layer when it wants to choose how much of an argument
it reads. The server does: it writes an argument out through the data
codec, which refuses one past its wire bounds by count before normalizing
all of it.

`Effect` is a stop at the `Effect` constructor. It builds the term a resume evaluates
(`answered`), and the value a snapshot writes (`held`), and reads itself
back from that value (`from_held`). Running the terms is the caller's:
`force` them, or `run_pausable` them, under whatever evaluator is in
place.

<a name="chunk-embed-stop"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-stop`</sub>

```rust {#embed-stop}
/// Where a program at weak head stopped, its fields as the program left
/// them.
pub enum Stop {
    Effect(Effect),
    Value(V),
}

/// A stop at an effect: what is asked, unread, and where the answer goes.
#[derive(Clone)]
pub struct Effect {
    tag: V,
    arg: V,
    /// The continuation with the reifier already applied.
    continuation: V,
    reify: V,
}

impl Effect {
    /// The effect tag, as the program left it.
    pub fn tag(&self) -> &V {
        &self.tag
    }

    /// The operation's argument, as the program left it.
    pub fn arg(&self) -> &V {
        &self.arg
    }

    /// The reifier the program was run with, which the next stop of the
    /// resumed run is read with.
    pub fn reify(&self) -> &V {
        &self.reify
    }

    /// The term that hands the effect `answer`: evaluated to weak head,
    /// it stops at the program's next `Effect` or `Value`.
    pub fn answered(&self, answer: V) -> V {
        app(self.continuation.clone(), answer)
    }

    /// The effect as one value, `Effect tag arg k` with the reifier
    /// applied to `k`: what a snapshot writes as a seed.
    pub fn held(&self) -> V {
        app(app(app(nat_u(EFFECT), self.tag.clone()), self.arg.clone()), self.continuation.clone())
    }

    /// The effect a [`held`](Effect::held) value is, or a refusal.
    pub fn from_held(held: &V) -> Result<Effect, EvalError> {
        let (ctor, fields) = spine(held)?;
        let (EFFECT, [tag, arg, continuation]) = (ctor, fields.as_slice()) else {
            return Err(refused("held effect", "the value does not hold Effect(tag, arg, k)"));
        };
        let Val::App(_, reify) = &**continuation else {
            return Err(refused("held effect", "the continuation does not hold its reifier"));
        };
        Ok(Effect { tag: tag.clone(), arg: arg.clone(), continuation: continuation.clone(), reify: reify.clone() })
    }
}

/// The constructor a weak-head value is an application of, and its fields,
/// read without evaluating anything.
fn spine(value: &V) -> Result<(u64, Vec<V>), EvalError> {
    let mut fields = Vec::new();
    let mut at = value;
    loop {
        match &**at {
            Val::App(f, x) => {
                fields.push(x.clone());
                at = f;
            }
            Val::Nat(_) => {
                let ctor = get_nat(at);
                let ctor = u64::try_from(&ctor)
                    .map_err(|_| refused("driven program", format!("constructor {ctor} is not Effect or Value")))?;
                fields.reverse();
                return Ok((ctor, fields));
            }
            other => return Err(refused("driven program", format!("a run stopped at {other:?}, not a constructor"))),
        }
    }
}

/// Read where `head`, a program at weak head run with `reify`, stopped.
pub fn stop_of(head: &V, reify: &V) -> Result<Stop, EvalError> {
    let (ctor, fields) = spine(head)?;
    match (ctor, fields.as_slice()) {
        (EFFECT, [tag, arg, k]) => Ok(Stop::Effect(Effect {
            tag: tag.clone(),
            arg: arg.clone(),
            continuation: app(k.clone(), reify.clone()),
            reify: reify.clone(),
        })),
        (VALUE, [value]) => Ok(Stop::Value(value.clone())),
        (ctor, fields) => Err(refused(
            "driven program",
            format!("a run stopped at constructor {ctor} of {} fields, neither Effect nor Value", fields.len()),
        )),
    }
}
```

## A run's three ends

Reaching an end takes two reductions. The first runs the program to weak
head, which stops at `Effect` or `Value` and leaves their fields as the
program built them, possibly unevaluated. The second normalizes what the
embedder will read: an effect's tag and argument, or the final value. It
is BPLAN's `Force`, which evaluates all of a value on the machine's own
stack. The continuation is not normalized. It holds whatever the program
has yet to do, and forcing that would run work the program might never
ask for.

Either reduction can run out of budget, so a suspension remembers which
one it is in and what the second will be read as.

<a name="chunk-embed-outcome"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-outcome`</sub>

```rust {#embed-outcome}
/// How a run ended.
pub enum Outcome {
    /// The program finished with this value, in normal form.
    Value(V),
    /// The program performs an effect and waits for the answer.
    Effect(Request),
    /// The evaluator's budget ran out first. [`Evaluator::proceed`] goes on.
    Suspended(Suspension),
}

/// A run stopped by a budget, between two machine steps.
pub struct Suspension {
    paused: Paused,
    then: Then,
}

impl Suspension {
    /// The limit the run met: which budget, and what it was.
    pub fn limit(&self) -> &EvalError {
        self.paused.limit()
    }

    /// Always the refusal: a suspension is the machine's stacks, and their
    /// frames have no seed. The signature is the one a snapshot would have.
    pub fn snapshot(&self) -> Result<Vec<u8>, NoSnapshot> {
        Err(NoSnapshot)
    }
}

/// Why a [`Suspension`] has no snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoSnapshot;

impl std::fmt::Display for NoSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a budget suspension is the machine's stacks, whose frames have no seed; proceed with it, or \
            snapshot the run's last effect")
    }
}

impl std::error::Error for NoSnapshot {}

/// What the paused reduction's answer is, once it has one.
enum Then {
    /// The program at weak head: `Effect` or `Value`.
    Head { reify: V },
    /// An effect's tag and argument in normal form, for this stop.
    Effect(Effect),
    /// The final value in normal form.
    Value,
}

/// The effect a run ended with: what the program asks for, and where the
/// answer goes.
#[derive(Clone)]
pub struct Request {
    /// Which effect operation is asked ([`Program::tag`]).
    pub tag: u64,
    /// The operation's argument, in normal form.
    pub arg: V,
    /// The stop this is, its tag and argument now read.
    effect: Effect,
}

/// `value` in normal form, as one reduction: BPLAN's `Force`.
pub fn normal(value: V) -> V {
    app(pin(nat_u(66)), app(nat_big(str_nat("Force")), value))
}

/// The program reached weak head, or paused on the way.
fn at_head(ran: Ran, reify: V) -> Result<Outcome, EvalError> {
    let head = match ran {
        Ran::Paused(paused) => return Ok(Outcome::Suspended(Suspension { paused, then: Then::Head { reify } })),
        Ran::Done(head) => head,
    };
    match stop_of(&head, &reify)? {
        Stop::Effect(effect) => {
            let read = app(app(nat_u(EFFECT), effect.tag.clone()), effect.arg.clone());
            at_data(run_pausable(normal(read))?, Then::Effect(effect))
        }
        Stop::Value(value) => at_data(run_pausable(normal(app(nat_u(VALUE), value)))?, Then::Value),
    }
}

/// What the embedder reads is in normal form, or its reduction paused.
fn at_data(ran: Ran, then: Then) -> Result<Outcome, EvalError> {
    let data = match ran {
        Ran::Paused(paused) => return Ok(Outcome::Suspended(Suspension { paused, then })),
        Ran::Done(data) => data,
    };
    let (_, fields) = spine(&data)?;
    match (then, fields.as_slice()) {
        (Then::Effect(effect), [tag, arg]) => Request::read(Effect { tag: tag.clone(), arg: arg.clone(), ..effect }),
        (Then::Value, [value]) => Ok(Outcome::Value(value.clone())),
        _ => Err(EvalError::InternalInvariant("a normalized end lost its fields")),
    }
}

impl Evaluator {
    /// Run `program` from its entry, on `arg` if the entry takes one, to
    /// its first end.
    pub fn start(&mut self, program: &Program, arg: Option<V>) -> Result<Outcome, EvalError> {
        let call = program.call(arg.as_slice());
        self.with(|| at_head(run_pausable(call)?, program.reify.clone()))
    }

    /// Answer the effect `request` with `answer` and run to the next end.
    /// The effect is unchanged and can be resumed again.
    pub fn resume(&mut self, request: &Request, answer: V) -> Result<Outcome, EvalError> {
        let call = request.effect.answered(answer);
        self.with(|| at_head(run_pausable(call)?, request.effect.reify.clone()))
    }

    /// Go on with a suspended run under the budgets this evaluator now
    /// has, to its next end.
    pub fn proceed(&mut self, suspension: Suspension) -> Result<Outcome, EvalError> {
        self.with(|| {
            let ran = resume_paused(suspension.paused)?;
            match suspension.then {
                Then::Head { reify } => at_head(ran, reify),
                then => at_data(ran, then),
            }
        })
    }
}
```

## An effect outlives its process

An effect's snapshot is the seed of the value `Effect tag arg k`, with
the reifier already applied to `k`. The seed format is this crate's first
promise, so a snapshot written by one release restores in every later
release of the same major version. Restoring reads the reifier back out
of the continuation, which is why it needs no program.

<a name="chunk-embed-snapshot"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-snapshot`</sub>

```rust {#embed-snapshot}
impl Request {
    /// An effect from a stop whose tag and argument are in normal form.
    fn read(effect: Effect) -> Result<Outcome, EvalError> {
        let tag = get_nat(&effect.tag);
        let tag = u64::try_from(&tag)
            .map_err(|_| refused("driven program", format!("effect tag {tag} is past a word")))?;
        Ok(Outcome::Effect(Request { tag, arg: effect.arg.clone(), effect }))
    }

    /// The effect as seed bytes: everything a later resume needs.
    pub fn snapshot(&self) -> Result<Vec<u8>, EvalError> {
        save_seed(&self.effect.held())
    }

    /// The effect `bytes` snapshot, or a refusal if they are not one. A
    /// snapshot a [`Request`] wrote holds its tag and argument in normal
    /// form; one written from an unread stop is normalized here.
    pub fn restore(bytes: &[u8]) -> Result<Request, EvalError> {
        let effect = Effect::from_held(&load_seed_with_mode(bytes, SeedLoadMode::Preserving)?)?;
        let read = force(normal(app(app(nat_u(EFFECT), effect.tag.clone()), effect.arg.clone())))?;
        let (_, fields) = spine(&read)?;
        let [tag, arg] = fields.as_slice() else {
            return Err(EvalError::InternalInvariant("a normalized effect lost its fields"));
        };
        match Request::read(Effect { tag: tag.clone(), arg: arg.clone(), ..effect })? {
            Outcome::Effect(request) => Ok(request),
            _ => Err(EvalError::InternalInvariant("an effect read as no effect")),
        }
    }
}
```

<a name="chunk-embed-module"></a><sub>[`src/embed.rs`](../../crates/x0k-plan/src/embed.rs) · `#embed-module` · assembles [embed-imports](#chunk-embed-imports) · [embed-program](#chunk-embed-program) · [embed-effects](#chunk-embed-effects) · [embed-stop](#chunk-embed-stop) · [embed-outcome](#chunk-embed-outcome) · [embed-snapshot](#chunk-embed-snapshot)</sub>

```rust {#embed-module}
<<embed-imports>>

<<embed-program>>

<<embed-effects>>

<<embed-stop>>

<<embed-outcome>>

<<embed-snapshot>>
```

## The gate

The test compiles a program that asks twice and adds the answers, and
drives it the ways the contract names: straight through, resumed twice
from one effect, across a snapshot, and in slices of a few steps, where
every slice ends in a suspension until the run reaches the end the
unbounded run reached.

<a name="chunk-embed-test"></a><sub>[`tests/embedding.rs`](../../crates/x0k-plan/tests/embedding.rs) · `#embed-test`</sub>

```rust {#embed-test file=tests/embedding.rs}
//! The embedding API end to end: start, resume, snapshot and restore, and
//! a budget, on a program that asks twice.
//!
//! `@generated` from `corpora/x0k/implementation/plan-vm/embedding.md`.

// The program compiles through the host's shared cog cache: rung 2
// (`rung-2` in Cargo.toml).
#![cfg(feature = "rung-2")]

use x0k_plan::embed::{NoSnapshot, Outcome, Program, Request};
use x0k_plan::eval::{EvalError, Evaluator};
use x0k_plan::selfhost::{source_root, CogCache, CogCompiler};
use x0k_plan::signature::interface_pin;
use x0k_plan::value::{app, nat_big, nat_u, pin, str_nat, val_eq, V};

const ADDS_TWO_ANSWERS: &str = "\
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
}

eff Agent {
  turn : Nat -> Nat
}

let prog : Nat -> Nat
  = fn start ->
    first <- turn start in
    second <- turn first in
    pure (Reaver.BPLAN.add first second)
";

fn compiled(evaluator: &mut Evaluator) -> Program {
    compile(evaluator, ADDS_TWO_ANSWERS, "Embedding.Adds")
}

fn compile(evaluator: &mut Evaluator, source: &str, module: &str) -> Program {
    let seed = std::fs::read(source_root().join("third-party/gallowglass/compiler/dist/Compiler.plan"))
        .expect("the tracked compiler seed");
    let mut compiler = CogCompiler::new(seed, CogCache::shared());
    Program::compile(evaluator, &mut compiler, source, module, "prog").expect("the program compiles")
}

fn request(outcome: Outcome) -> Request {
    match outcome {
        Outcome::Effect(request) => request,
        Outcome::Value(value) => panic!("the run finished with {value:?} where it should ask"),
        Outcome::Suspended(suspension) => panic!("the run met {:?} where it should ask", suspension.limit()),
    }
}

fn value(outcome: Outcome) -> V {
    match outcome {
        Outcome::Value(value) => value,
        Outcome::Effect(request) => panic!("the run asks for {:?} where it should finish", request.arg),
        Outcome::Suspended(suspension) => panic!("the run met {:?} where it should finish", suspension.limit()),
    }
}

/// Let a run proceed `slice` steps at a time to its next end, counting the
/// suspensions on the way.
fn in_slices(evaluator: &mut Evaluator, slice: u64, mut outcome: Outcome, suspensions: &mut u64) -> Outcome {
    while let Outcome::Suspended(suspension) = outcome {
        assert!(matches!(suspension.limit(), EvalError::ResourceLimit { .. }));
        *suspensions += 1;
        evaluator.set_step_allowance(slice);
        outcome = evaluator.proceed(suspension).expect("a suspended run proceeds");
    }
    outcome
}

#[test]
fn a_program_is_run_by_answering_what_it_asks() {
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    let ask = program.tag("turn").expect("the source declares turn");

    let first = request(evaluator.start(&program, Some(nat_u(5))).unwrap());
    assert_eq!(first.tag, ask);
    assert!(val_eq(&first.arg, &nat_u(5)), "the first question is the argument");
    let second = request(evaluator.resume(&first, nat_u(10)).unwrap());
    assert!(val_eq(&second.arg, &nat_u(10)), "the second question is the first answer");
    assert!(val_eq(&value(evaluator.resume(&second, nat_u(32)).unwrap()), &nat_u(42)));

    // One effect, two answers: the effect is a value.
    assert!(val_eq(&value(evaluator.resume(&second, nat_u(1)).unwrap()), &nat_u(11)));
    let other = request(evaluator.resume(&first, nat_u(100)).unwrap());
    assert!(val_eq(&other.arg, &nat_u(100)));
}

#[test]
fn an_effect_restores_from_its_snapshot_on_another_evaluator() {
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    let first = request(evaluator.start(&program, Some(nat_u(5))).unwrap());
    let second = request(evaluator.resume(&first, nat_u(10)).unwrap());
    let bytes = second.snapshot().unwrap();

    let mut later = Evaluator::new();
    let restored = Request::restore(&bytes).unwrap();
    assert_eq!(restored.tag, second.tag);
    assert!(val_eq(&restored.arg, &nat_u(10)));
    assert!(val_eq(&value(later.resume(&restored, nat_u(32)).unwrap()), &nat_u(42)));
    assert!(Request::restore(&bytes[..bytes.len() / 2]).is_err(), "half a snapshot is refused");
}

#[test]
fn a_suspension_refuses_to_snapshot_and_still_proceeds() {
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    evaluator.set_step_allowance(1);
    let Outcome::Suspended(suspension) = evaluator.start(&program, Some(nat_u(5))).unwrap() else {
        panic!("one step does not reach the first effect")
    };
    assert_eq!(suspension.snapshot(), Err(NoSnapshot));
    let mut suspensions = 1;
    let outcome = in_slices(&mut evaluator, 1_000_000, Outcome::Suspended(suspension), &mut suspensions);
    // The refusal took nothing from the suspension: it reaches the effect.
    request(outcome);
}

#[test]
fn a_run_in_slices_reaches_the_ends_the_whole_run_reaches() {
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    for slice in [1, 2, 5, 17] {
        let mut suspensions = 0;
        evaluator.set_step_allowance(slice);
        let started = evaluator.start(&program, Some(nat_u(5))).unwrap();
        let first = request(in_slices(&mut evaluator, slice, started, &mut suspensions));
        assert!(val_eq(&first.arg, &nat_u(5)), "slices of {slice}");
        evaluator.set_step_allowance(slice);
        let resumed = evaluator.resume(&first, nat_u(10)).unwrap();
        let second = request(in_slices(&mut evaluator, slice, resumed, &mut suspensions));
        evaluator.set_step_allowance(slice);
        let resumed = evaluator.resume(&second, nat_u(32)).unwrap();
        let finished = value(in_slices(&mut evaluator, slice, resumed, &mut suspensions));
        assert!(val_eq(&finished, &nat_u(42)), "slices of {slice}");
        assert!(suspensions > 3, "slices of {slice} suspended {suspensions} times");
    }
}

#[test]
fn an_effect_argument_and_a_value_arrive_in_normal_form() {
    // The program asks with its argument as it was given: a stuck
    // application holding an addition nothing has evaluated. Weak head
    // leaves the addition alone; the embedder reads it done.
    let sum = app(pin(nat_u(66)), app(app(nat_big(str_nat("Add")), nat_u(1)), nat_u(2)));
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    let first = request(evaluator.start(&program, Some(app(nat_u(9), sum.clone()))).unwrap());
    assert!(val_eq(&first.arg, &app(nat_u(9), nat_u(3))), "{:?}", first.arg);
    // And the final value: the second answer comes back inside the sum.
    let second = request(evaluator.resume(&first, nat_u(40)).unwrap());
    let finished = value(evaluator.resume(&second, sum).unwrap());
    assert!(val_eq(&finished, &nat_u(43)), "{finished:?}");
}

/// Two interfaces, the second's operations listed on one line.
const TWO_INTERFACES: &str = "\
eff State s {
  get : Unit -> s  -- the state
  put : s -> Unit
}

eff x0k/Machine { wait : List Nat -> Nat  check : List Nat -> List Nat }

let prog : Nat -> Nat
  = fn start -> pure start
";

#[test]
fn each_tag_names_its_interface_by_pin_and_its_operation() {
    let mut evaluator = Evaluator::new();
    let program = compiled(&mut evaluator);
    let turn = program.tag("turn").expect("the source declares turn");
    let (agent, op) = program.effect(turn).expect("the tag names an interface");
    assert_eq!((agent.name.as_str(), op), ("Agent", "turn"));
    assert_eq!(agent.pin, interface_pin("Embedding.Adds", "Agent", &["turn"]).unwrap(), "the module's own Agent, by its lineage");
    let two = compile(&mut evaluator, TWO_INTERFACES, "Embedding.Two");
    let effects: Vec<(u64, &str, &str)> =
        two.signature().effects().map(|(tag, interface, op)| (tag, interface.name.as_str(), op)).collect();
    assert_eq!(effects, [(0, "State", "get"), (1, "State", "put"), (2, "Machine", "wait"), (3, "Machine", "check")]);
    assert_eq!(two.effect(3).map(|(interface, _)| interface.pin.clone()),
        Some(interface_pin("x0k", "Machine", &["issue", "wait", "withdraw", "check"]).unwrap()),
        "a block naming two of the machine's operations is the machine's interface, by lineage");
    assert_eq!(two.effect(4), None, "no fifth operation");
}
```

## A journal and two edges, worked

Everything that touches the world is built at the effect. This example
builds three such things in a hundred lines, with nothing from the crate
but the API above: two **edges** (a clock and a store), chosen by the
effect's tag; and a **journal**, the list of each effect and its answer
in order.

The journal is what makes a run repeatable. Bob runs the program once:
the clock and the store each answer once, and the journal holds two
rows. He runs it again over that journal, and no edge answers anything:
each effect is answered from its row, after checking that the program
performed what the row says it performed. He then cuts the journal to its
first row, as a crash between the two effects would have left it, and runs
a third time: the clock's answer is replayed, the store answers for real,
and the program finishes with the value it would have had.

<a name="chunk-embed-example"></a><sub>[`examples/journal_and_edges.rs`](../../crates/x0k-plan/examples/journal_and_edges.rs) · `#embed-example`</sub>

```rust {#embed-example file=examples/journal_and_edges.rs}
//! A journal and two edges, built on the embedding API and nothing else.
//!
//! `cargo run -p x0k-plan --example journal_and_edges`
//!
//! `@generated` from `corpora/x0k/implementation/plan-vm/embedding.md`.

use std::collections::BTreeMap;
use x0k_plan::embed::{Outcome, Program, Request};
use x0k_plan::eval::{EvalError, Evaluator};
use x0k_plan::seed::{load_seed, save_seed};
use x0k_plan::selfhost::{source_root, CogCache, CogCompiler};
use x0k_plan::value::{get_nat, nat_u, val_eq, V};

/// Reads the clock, stores the time plus its argument, answers what the
/// store said.
const SOURCE: &str = "\
external mod Reaver.BPLAN {
  add : Nat → Nat → Nat
}

eff World {
  clock : Nat -> Nat
  store : Nat -> Nat
}

let prog : Nat -> Nat
  = fn n ->
    time <- clock 0 in
    slot <- store (Reaver.BPLAN.add time n) in
    pure slot
";

/// An edge: something outside the program that answers one operation.
type Edge = Box<dyn FnMut(&V) -> V>;

/// The edges an embedder offers, by the tag an effect carries.
struct Edges {
    by_tag: BTreeMap<u64, Edge>,
    answered: u64,
}

impl Edges {
    fn new() -> Self {
        Edges { by_tag: BTreeMap::new(), answered: 0 }
    }

    /// Offer `edge` for the operation `op` of `program`.
    fn offer(&mut self, program: &Program, op: &str, edge: Edge) {
        let tag = program.tag(op).unwrap_or_else(|| panic!("the program declares no operation {op}"));
        self.by_tag.insert(tag, edge);
    }

    /// Answer an effect, or refuse one no edge was offered for. Refusing
    /// here is where a grant would be checked.
    fn answer(&mut self, request: &Request) -> Result<V, String> {
        let edge = self.by_tag.get_mut(&request.tag).ok_or(format!("no edge for tag {}", request.tag))?;
        self.answered += 1;
        Ok(edge(&request.arg))
    }
}

/// One effect and its answer, as seed bytes: what a journal keeps.
struct Row {
    tag: u64,
    arg: Vec<u8>,
    answer: Vec<u8>,
}

/// Run `program` on `arg`, answering each effect from `journal` while it
/// has a row for it and from `edges` after, and recording what the edges
/// answer.
fn run(
    evaluator: &mut Evaluator,
    program: &Program,
    arg: V,
    journal: &mut Vec<Row>,
    edges: &mut Edges,
) -> Result<V, String> {
    let refused = |error: EvalError| format!("{error:?}");
    let mut outcome = evaluator.start(program, Some(arg)).map_err(refused)?;
    let mut at = 0;
    loop {
        let request = match outcome {
            Outcome::Value(value) => return Ok(value),
            Outcome::Effect(request) => request,
            // This example sets no budget. One that did would give the
            // run more and call `evaluator.proceed(suspension)` here.
            Outcome::Suspended(suspension) => return Err(format!("the run met {:?}", suspension.limit())),
        };
        let arg_bytes = save_seed(&request.arg).map_err(refused)?;
        let answer = match journal.get(at) {
            // Replay: the program must perform what it performed before.
            Some(row) if row.tag == request.tag && row.arg == arg_bytes => load_seed(&row.answer).map_err(refused)?,
            Some(row) => return Err(format!("effect {at} is tag {} where the journal has tag {}", request.tag, row.tag)),
            None => {
                let answer = edges.answer(&request)?;
                journal.push(Row { tag: request.tag, arg: arg_bytes, answer: save_seed(&answer).map_err(refused)? });
                answer
            }
        };
        at += 1;
        outcome = evaluator.resume(&request, answer).map_err(refused)?;
    }
}

/// A clock that reads 1000 and a store that answers how much it holds.
fn world(program: &Program, stored: std::rc::Rc<std::cell::RefCell<Vec<u64>>>) -> Edges {
    let mut edges = Edges::new();
    edges.offer(program, "clock", Box::new(|_| nat_u(1000)));
    edges.offer(
        program,
        "store",
        Box::new(move |value| {
            let mut stored = stored.borrow_mut();
            stored.push(u64::try_from(&get_nat(value)).expect("a small number"));
            nat_u(stored.len() as u64)
        }),
    );
    edges
}

pub fn main() {
    let seed = std::fs::read(source_root().join("third-party/gallowglass/compiler/dist/Compiler.plan"))
        .expect("the tracked compiler seed");
    let mut compiler = CogCompiler::new(seed, CogCache::shared());
    let mut evaluator = Evaluator::new();
    let program =
        Program::compile(&mut evaluator, &mut compiler, SOURCE, "Example.World", "prog").expect("the program compiles");
    let stored = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));

    // A first run asks both edges and journals both answers.
    let mut journal = Vec::new();
    let mut edges = world(&program, stored.clone());
    let first = run(&mut evaluator, &program, nat_u(7), &mut journal, &mut edges).expect("the first run finishes");
    assert!(val_eq(&first, &nat_u(1)));
    assert_eq!((journal.len(), edges.answered, stored.borrow().clone()), (2, 2, vec![1007]));

    // A second run over the journal asks no edge and answers the same.
    let mut silent = Edges::new();
    let replayed = run(&mut evaluator, &program, nat_u(7), &mut journal, &mut silent).expect("the replay finishes");
    assert!(val_eq(&replayed, &first));
    assert_eq!((silent.answered, stored.borrow().len()), (0, 1));

    // A run that crashed after the clock: its answer is replayed, and the
    // store answers for real.
    journal.truncate(1);
    let mut edges = world(&program, stored.clone());
    let recovered = run(&mut evaluator, &program, nat_u(7), &mut journal, &mut edges).expect("the recovery finishes");
    assert!(val_eq(&recovered, &nat_u(2)));
    assert_eq!((journal.len(), edges.answered, stored.borrow().clone()), (2, 1, vec![1007, 1007]));

    // A different argument asks a different question: the journal refuses.
    let mut silent = Edges::new();
    let diverged = run(&mut evaluator, &program, nat_u(8), &mut journal, &mut silent);
    assert!(diverged.is_err(), "a journal answers only the run it recorded");

    println!("first run: {first:?}; replayed: {replayed:?}; recovered: {recovered:?}");
}
```

The gate runs the example as a test, so the page and the code cannot
part.

<a name="chunk-embed-example-test"></a><sub>[`tests/embedding_example.rs`](../../crates/x0k-plan/tests/embedding_example.rs) · `#embed-example-test`</sub>

```rust {#embed-example-test file=tests/embedding_example.rs}
//! Runs the worked example of `embedding.md`.
//!
//! `@generated` from `corpora/x0k/implementation/plan-vm/embedding.md`.

#[path = "../examples/journal_and_edges.rs"]
mod journal_and_edges;

#[test]
fn the_worked_example_runs() {
    journal_and_edges::main();
}
```

## What this does not do

A suspension lives in its process. It is the machine's stacks, which hold
frames no seed can write, so it does not snapshot and cannot move to
another evaluator's thread. The API also keeps no record of what it ran: an
embedder that wants a journal writes one around `resume`, and
`vm_server`, which answers what it retained, is one that did.
