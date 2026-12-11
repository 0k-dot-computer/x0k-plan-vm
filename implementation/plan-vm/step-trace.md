# The step trace: a reduction, one step at a time

```turtle folio:document
implementation:plan-vm\/step-trace a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "An opt-in, clock-free trace of the PLAN machine: an embedder installs a sink, and each machine step reports the SPEC rule it carries out, the node it works on, that node's links and shape, and what a node became when it was updated in place, within bounds on steps and nodes. Compiled out entirely without the step-trace feature." ;
    x0k:concerns "plan", "introspection", "evaluator", "graph-reduction", "figures" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/recorder ;
    x0k:constrainedBy architecture:graded-introspection,
        architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:f7549152-e6d6-b94c-7634-9d119d0db045 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/trace.rs" .
```

A figure that animates a PLAN reduction has to show the machine's own steps,
or it shows a story about them. `SPEC.txt` describes evaluation as a graph
morphed in place: `E` walks an application, `X` executes it, and `o#x`
overwrites the node `o` with its result. The machine in
`x0k:implementation/plan-vm/machine` reaches the same answers through an
explicit work stack, with no in-place writes at all. The step trace is the
seam between the two: each step the machine takes becomes one small event
named after the SPEC rule it carries out, about nodes numbered for the
figure, so a guest can draw the graph and replay its rewrites.

The central idea is that the trace observes frames, not values. Every step
of the machine pops one frame off its work stack, and the frame already
says which rule is running and on what. The trace reads that frame before
it runs, numbers the nodes it names, and hands an event to a sink the
embedder installed. Nothing in the machine's arithmetic changes, and a
build without the feature has no trace at all.

The carried example is `(K 7 8)`, where `K` is the law `{2 K 1}`: two
arguments, named `K`, whose body returns the first. Its reduction is seven
steps, and the last is the one a figure exists to show: the application
node turns into `7` in place.

## The contract

- **Opt-in and compiled out.** The trace is the `step-trace` feature, off
  by default. Without it the module does not exist and the machine's loop
  has neither hook; with it and no sink installed, a run reads one
  thread-local slot when it starts and tests one local per step.
- **No dependency, no clock.** The module uses `std` alone and reads no
  time, so it builds for `wasm32-unknown-unknown`, where a figure's guest
  runs. The evaluator core keeps its zero-x0k-dependency property.
- **One event per step.** Each step the machine takes reports its rule
  (`Arm`), the node it works on, that node's shape, whether a jet fired,
  and, for SPEC's `o#x`, what the node became and why.
- **Nodes are numbers.** A node is numbered the first time the trace meets
  it and announced once, with its kind, a short label and its links, before
  the step that first refers to it. Step 0 announces the input graph. A
  number is never an address and never reused: the trace holds every node
  it numbered, so no address in its table can be freed and handed to
  another node.
- **Bounded.** A trace reports at most its step bound of steps and its node
  bound of nodes, and says which bound cut it short. The bounds limit
  reporting; the run itself goes on, and an embedder that wants it stopped
  sets a step budget as for any run.
- **What it does not see.** Only the outermost run inside the traced
  closure is traced. A run the jet seam opens inside a step (a jet's
  argument forcing, a canary's reference run) is part of that step. Law
  plans are off while a trace is installed, so a law call is the `X`, `B`
  and `R` steps of its body rather than one step that builds the whole
  body; the two forms answer alike (`machine`, "Compiled law plans").

## What a step says

The rules are SPEC's, and each frame of the machine's work stack carries
out exactly one of them. `E` evaluates a node. `H` is the step after an
application's head is evaluated: `Ho1` executes, `Hoa` returns the
application. `X` executes a saturated application. `B`, `L` and `R` open a
law body, fill one of its lets, and run one expression of it. An `R` step
also names which of the body's forms it met, because that is the part of a
law a reader learns first. SPEC's `R` has four: a number from 0 to `n`
refers to the environment (0 the law itself, then the arguments, then the
lets), `(0 f x)` applies, `(0 x)` quotes, and anything else stands for
itself. The fifth form a body is taught with, the let `(1 v b)`, is not
`R`'s: `B` opens the lets at the top of a body and `L` fills each one, and
a `(1 v b)` anywhere else is, to `R`, a value standing for itself. An apply
shows as two `R` steps, the one that takes `(0 f x)` apart and the one that
builds `(Rnef Rnex)` once both halves are run. The core
opcode `<0>` is `S0`, with its inner tag; a case split, whether `S0` tag 2
or BPLAN's `Elim`, continues in `C`. Opcode `<66>` is `BPLAN` with the
primitive it names. The one step that is not a SPEC rule's frame is the
update, SPEC's `o#x`: the machine remembers what an application evaluated
to when the evaluation finishes, and that is where the trace reports the
node becoming its result.

<a name="chunk-trace-arms"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-arms`</sub>

```rust {#trace-arms}
//! The step trace: one small event per machine step, for a figure that
//! animates a real reduction (`corpora/x0k/implementation/plan-vm/step-trace.md`).
//! Compiled only with the `step-trace` feature; it reads no clock.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::eval::{jet_fire_count, law_plans, prim_named, remaining_over, set_law_plans, Remaining, Waiting, Work, K};
use crate::value::{Nat, Val, V};

/// The SPEC rule a step carries out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    /// `E`: evaluate a node.
    E,
    /// `H`: an application whose head is evaluated; `Ho1` executes it, `Hoa` returns it.
    H,
    /// `X`: execute a saturated application.
    X,
    /// `B`: open a law body and its lets.
    B,
    /// `L`: fill one let.
    L,
    /// `R`: run one law-body expression against the environment, by its form.
    R { form: BodyForm },
    /// `C`: split a forced scrutinee into its case.
    C,
    /// `S0`: the core opcode `<0>`, by inner tag: 0 pin, 1 law, 2 case.
    S0 { tag: u8 },
    /// Opcode `<66>` and the primitive it names: `"?"` before the name is read.
    Bplan { prim: &'static str },
    /// `o#x`: an evaluated application takes its result in place.
    Update,
}

/// The form of law-body expression an `R` step met, by SPEC's `R` clauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyForm {
    /// `Rne(b:@) | b<=n`: the environment's `b`; 0 is the law itself.
    Ref(u32),
    /// `Rne(0 f x)`: apply, taken apart or, once both halves ran, built.
    Apply,
    /// `Rne(0 x)`: quote.
    Quote,
    /// `Rnex = x`: anything else stands for itself.
    Literal,
}

impl Arm {
    /// The rule's name as SPEC writes it.
    pub fn rule(&self) -> &'static str {
        match self {
            Arm::E => "E",
            Arm::H => "H",
            Arm::X => "X",
            Arm::B => "B",
            Arm::L => "L",
            Arm::R { .. } => "R",
            Arm::C => "C",
            Arm::S0 { .. } => "S0",
            Arm::Bplan { .. } => "BPLAN",
            Arm::Update => "#",
        }
    }
}
```

A node is announced once and referred to by number afterwards, so a step
event stays a few words wide. Its links are the values it holds, in SPEC's
order: an application's function and argument, a law's name and body, a
pin's inside. A link to a node past the node bound says so rather than
pointing nowhere.

<a name="chunk-trace-nodes"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-nodes`</sub>

```rust {#trace-nodes}
/// A node's number in one trace: dense from 0, never reused, never an address.
pub type NodeId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Nat,
    Pin,
    Law,
    App,
    Hole,
}

/// One edge out of a node: an app's function and argument, a law's name
/// and body, a pin's inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    None,
    Node(NodeId),
    /// A node past the node bound, which has no number.
    Beyond,
}

/// A node the trace has numbered, announced once, before the first step
/// that refers to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracedNode {
    pub id: NodeId,
    /// 0 for the input graph, else the step that first refers to it.
    pub step: u64,
    pub kind: NodeKind,
    pub label: Label,
    pub links: [Link; 2],
}
```

A step names its node and, when that node is an application, its shape:
the arity of the head at the bottom of its spine, how many arguments the
spine holds, and whether it holds exactly that many, which is when `E`
hands it to `X`. An `X` step that runs an application nobody built as a
node (a case branch applied to its field) has a shape and no node.

The update keeps the node's number and carries what it now reads as, with
the rule that decided it: `X` when `E` met a saturated application, `H`
when it met one whose head had to be evaluated first. The result is often
a node with a number of its own, as `7` is in the example; the update does
not merge the two, exactly as SPEC's `o#x` copies `x` into `o` and leaves
`x` where it was.

<a name="chunk-trace-steps"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-steps`</sub>

```rust {#trace-steps}
/// An application's shape: its head's arity, how many arguments it holds,
/// and whether it holds exactly that many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub head_arity: u64,
    pub args: u64,
    pub saturated: bool,
}

/// What a node holds after SPEC's `o#x`: it keeps its number and reads as
/// this from the step on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Became {
    pub kind: NodeKind,
    pub label: Label,
    pub links: [Link; 2],
    /// `X` for a saturated application, `H` for one whose head was evaluated.
    pub reason: Arm,
}

/// One machine step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 1, 2, 3, … across the whole trace.
    pub step: u64,
    pub arm: Arm,
    /// A jet fired during this step.
    pub jet: bool,
    /// The node the step works on, when it has one with a number.
    pub node: Option<NodeId>,
    pub shape: Option<Shape>,
    pub became: Option<Became>,
}
```

## Installing a sink

The embedder hands `traced` a sink, the bounds and a closure that runs the
machine, and gets back the closure's answer, its sink and a summary. The
sink lives in a thread-local slot for the closure's duration, because the
machine is entered through a dozen functions and an `Evaluator`, and
threading a parameter through all of them would put the trace into every
build. It goes in by value and comes back by value, so the slot owns it
outright and needs no borrowed lifetime; that is what `'static` buys.
The slot is the calling thread's, and the events are plain Rust values
handed to the sink's methods, so a wasm guest implements `StepSink` itself
and calls `traced` around `Evaluator::run` on its own thread: there is no
wire format and nothing to serialize.

<a name="chunk-trace-install"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-install`</sub>

```rust {#trace-install}
/// Where a trace's events go. A node arrives before the first step that
/// refers to it.
pub trait StepSink {
    fn node(&mut self, node: &TracedNode);
    fn step(&mut self, step: &Step);
}

/// How much a trace reports. They do not bound the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub steps: u64,
    pub nodes: u32,
}

impl Default for Bounds {
    /// A figure's size.
    fn default() -> Self {
        Bounds { steps: 500, nodes: 200 }
    }
}

/// What a trace reported, and whether a bound cut it short.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub steps: u64,
    pub nodes: u32,
    pub steps_truncated: bool,
    pub nodes_truncated: bool,
}

/// A traced closure's answer, the sink handed back, and what was reported.
pub struct Traced<S, R> {
    pub result: R,
    pub sink: S,
    pub summary: Summary,
}

/// A sink the slot can hand back as the type it was installed as.
trait AnySink: StepSink {
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
}

impl<S: StepSink + 'static> AnySink for S {
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}
```

`traced` puts back what it found, on return and on unwind alike: a trace
installed outside it, and the law-plan setting it turned off.

<a name="chunk-trace-traced"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-traced`</sub>

```rust {#trace-traced}
thread_local! {
    /// The installed trace, while no run holds it.
    static INSTALLED: RefCell<Option<Box<Trace>>> = const { RefCell::new(None) };
}

/// Run `run` with `sink` receiving the outermost machine run's steps.
pub fn traced<S: StepSink + 'static, R>(sink: S, bounds: Bounds, run: impl FnOnce() -> R) -> Traced<S, R> {
    struct Restore {
        outer: Option<Box<Trace>>,
        plans: bool,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            let outer = self.outer.take();
            INSTALLED.with(|slot| *slot.borrow_mut() = outer);
            set_law_plans(self.plans);
        }
    }
    let outer = INSTALLED.with(|slot| slot.replace(Some(Box::new(Trace::new(Box::new(sink), bounds)))));
    let restore = Restore { outer, plans: law_plans() };
    set_law_plans(false);
    let result = run();
    let ours = INSTALLED.with(|slot| slot.borrow_mut().take());
    drop(restore);
    // PANIC-JUSTIFIED: every run that takes the trace puts it back when it ends (`Tracer`'s drop).
    let Some(trace) = ours else { unreachable!("the installed trace is back in its slot") };
    let Trace { sink, summary, .. } = *trace;
    // PANIC-JUSTIFIED: the slot's sink is the `S` this call installed.
    let Ok(sink) = sink.into_any().downcast::<S>() else { unreachable!("the sink comes back as its own type") };
    Traced { result, sink: *sink, summary }
}
```

## Taking the trace

A run takes the trace out of the slot when it starts and puts it back when
it ends, which is what keeps the jet seam's nested runs out of it: while
the outer run holds it, the slot is empty. Taking it is the machine's first
hook. The first run to take it announces the input graph as step 0, from
the frames it was handed.

<a name="chunk-trace-take"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-take`</sub>

```rust {#trace-take}
/// The trace, held by the run that took it and put back when that run ends.
pub(crate) struct Tracer(Option<Box<Trace>>);

impl Tracer {
    /// The installed trace, unless none is installed or an outer run holds it.
    pub(crate) fn take(work: &[Work]) -> Option<Tracer> {
        let mut trace = INSTALLED.with(|slot| slot.borrow_mut().take())?;
        if trace.summary.steps == 0 && trace.held.is_empty() {
            for frame in work {
                trace.input(frame);
            }
        }
        Some(Tracer(Some(trace)))
    }
}

impl Drop for Tracer {
    fn drop(&mut self) {
        if let Some(mut trace) = self.0.take() {
            trace.deliver();
            INSTALLED.with(|slot| *slot.borrow_mut() = Some(trace));
        }
    }
}

/// The machine's per-step hook: the frame about to run, and the value stack it will read.
#[inline]
pub(crate) fn trace_step(tracer: &mut Option<Tracer>, frame: &Work, vals: &[V]) {
    if let Some(Tracer(Some(trace))) = tracer {
        trace.step(frame, vals);
    }
}
```

## Numbering nodes

The trace's state is a table from address to number and the nodes
themselves, by number. Holding every numbered node is the whole of the
no-aliasing argument: an address in the table belongs to a node the trace
keeps alive, so it cannot be freed and reused for another. The cost is the
node bound's worth of nodes kept past their time, which a figure's bound
makes small. It can change which memo keys the machine still finds alive,
and so how often it remembers, but not what it answers.

<a name="chunk-trace-state"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-state`</sub>

```rust {#trace-state}
/// One installed trace.
struct Trace {
    sink: Box<dyn AnySink>,
    bounds: Bounds,
    ids: HashMap<*const Val, NodeId>,
    /// Every numbered node, by number, held so no address in `ids` is reused.
    held: Vec<V>,
    /// Numbered, not yet announced.
    unannounced: VecDeque<NodeId>,
    summary: Summary,
    /// The last step built, and the jet fire count when it began; delivered
    /// when the next step begins or the run ends, so its jet flag is known.
    pending: Option<(Step, u64)>,
    /// The application the last `E` found saturated, which the next `X` runs.
    executing: Option<NodeId>,
    /// Why each application `E` met will take its result.
    reasons: HashMap<NodeId, Arm>,
}
```

A node is numbered when something refers to it and announced when its
own links are numbered, breadth first, so the bound spends itself on the
nodes nearest what the figure is looking at. A node's announcement can
name numbers whose own announcements follow it in the same burst.

<a name="chunk-trace-number"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-number`</sub>

```rust {#trace-number}
impl Trace {
    fn new(sink: Box<dyn AnySink>, bounds: Bounds) -> Trace {
        Trace {
            sink,
            bounds,
            ids: HashMap::new(),
            held: Vec::new(),
            unannounced: VecDeque::new(),
            summary: Summary::default(),
            pending: None,
            executing: None,
            reasons: HashMap::new(),
        }
    }

    /// `v`'s number, numbering it if it is new and the bound allows.
    fn number(&mut self, v: &V) -> Link {
        if let Some(&id) = self.ids.get(&Rc::as_ptr(v)) {
            return Link::Node(id);
        }
        if self.held.len() >= self.bounds.nodes as usize {
            self.summary.nodes_truncated = true;
            return Link::Beyond;
        }
        let id = self.held.len() as NodeId;
        self.ids.insert(Rc::as_ptr(v), id);
        self.held.push(v.clone());
        self.unannounced.push_back(id);
        self.summary.nodes = id + 1;
        Link::Node(id)
    }

    fn links(&mut self, v: &Val) -> [Link; 2] {
        match v {
            Val::App(first, second) | Val::Law { name: first, body: second, .. } => {
                [self.number(first), self.number(second)]
            }
            Val::Pin { inner, .. } => [self.number(inner), Link::None],
            Val::Nat(_) | Val::Hol => [Link::None, Link::None],
        }
    }

    /// Announce every numbered node not yet announced, and what it links to.
    fn announce(&mut self) {
        while let Some(id) = self.unannounced.pop_front() {
            let Some(v) = self.held.get(id as usize).cloned() else { continue };
            let links = self.links(&v);
            let node = TracedNode { id, step: self.summary.steps, kind: kind(&v), label: node_label(&v), links };
            self.sink.node(&node);
        }
    }

    /// `v`'s number, announcing whatever numbering it needed.
    fn see(&mut self, v: &V) -> Option<NodeId> {
        let link = self.number(v);
        self.announce();
        match link {
            Link::Node(id) => Some(id),
            Link::None | Link::Beyond => None,
        }
    }

    /// Step 0: what a run starts from.
    fn input(&mut self, frame: &Work) {
        match frame {
            Work::Eval { v, .. } => {
                self.see(v);
            }
            Work::Apply { f, x } | Work::Exec { f, x } => {
                self.see(f);
                self.see(x);
            }
            _ => {}
        }
    }
}
```

## Reading a frame

Each frame names its rule by its variant, and its node either in a field or
on top of the value stack, where a continuation finds the value it
continues with. Most of the table is that lookup. Three rows need a word.
An `X` frame holds the application's function and argument, not the node:
the trace remembers which node the `E` just before it found saturated. A
`BPLAN` gateway reads its primitive's name off the spine on the stack, so a
name still being evaluated reads `"?"` until its own step names it. And the
update's node is the key the machine is about to remember, which a run of
remember frames holds weakly; a key nothing holds any more was never shown
and has nothing to report.

<a name="chunk-trace-read-frame"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-read-frame`</sub>

```rust {#trace-read-frame}
/// The rule `frame` carries out and the node it works on.
fn frame_arm(frame: &Work, top: Option<&V>) -> Option<(Arm, Option<V>)> {
    let top = top.cloned();
    Some(match frame {
        Work::Eval { v, .. } => (Arm::E, Some(v.clone())),
        Work::Apply { .. } => (Arm::H, None),
        Work::Exec { .. } => (Arm::X, None),
        Work::Judge { body, .. } => (Arm::B, Some(body.clone())),
        Work::Kal { n, body, .. } => (Arm::R { form: body_form(body, *n) }, Some(body.clone())),
        Work::BMatch(elim) => (Arm::C, Some(elim.o.clone())),
        #[cfg(feature = "observability")]
        Work::LawExit => return None,
        Work::K(k) => match k {
            K::AppDone { orig, .. } => (Arm::H, Some(orig.clone())),
            K::EvalResult { .. } => (Arm::H, top),
            K::Op0 => (Arm::S0 { tag: core_tag(top.as_deref()) }, top),
            K::CorePin => (Arm::S0 { tag: 0 }, top),
            K::CoreLaw { .. } => (Arm::S0 { tag: 1 }, top),
            K::Op66 => (Arm::Bplan { prim: spine_prim(top.as_deref()) }, top),
            K::BplanName { .. } | K::BplanNameQuoted { .. } => (Arm::Bplan { prim: spine_prim(top.as_deref()) }, top),
            K::Prim(frame) => (Arm::Bplan { prim: frame.name }, top),
            K::Deep(_) => (Arm::Bplan { prim: "Force" }, None),
            K::Caught { .. } => (Arm::Bplan { prim: "Try" }, top),
            K::Throw => (Arm::Bplan { prim: "Throw" }, top),
            K::JetRetry(_) => (Arm::X, None),
            K::BMatchScrut(_) => (Arm::C, top),
            K::ApplyNext { .. } => (Arm::C, None),
            K::JudgeLet(_) => (Arm::L, top),
            K::KalApp => (Arm::R { form: BodyForm::Apply }, None),
            K::Memo { key, .. } => (Arm::Update, Some(key.clone())),
            K::Memos(run) => match run.waiting.last() {
                Some(Waiting::Key { key, .. }) => (Arm::Update, key.upgrade()),
                _ => (Arm::Update, None),
            },
        },
    })
}

/// Which of `R`'s clauses `body` meets, under an environment of `n + 1`.
fn body_form(body: &Val, n: usize) -> BodyForm {
    let zero = |v: &Val| matches!(v, Val::Nat(z) if z.is_zero());
    match body {
        Val::Nat(b) => match b.to_usize() {
            Some(b) if b <= n => BodyForm::Ref(u32::try_from(b).unwrap_or(u32::MAX)),
            _ => BodyForm::Literal,
        },
        Val::App(f, _) if matches!(&**f, Val::App(ff, _) if zero(ff)) => BodyForm::Apply,
        Val::App(f, _) if zero(f) => BodyForm::Quote,
        _ => BodyForm::Literal,
    }
}

/// The head at the bottom of `v`'s application spine.
fn spine_head(v: &Val) -> &Val {
    let mut head = v;
    while let Val::App(f, _) = head {
        head = f;
    }
    head
}

/// The inner tag of a `<0>` spine; 255 for one no rule takes.
fn core_tag(spine: Option<&Val>) -> u8 {
    match spine.map(spine_head) {
        Some(Val::Nat(n)) => n.small().map_or(u8::MAX, |tag| tag.min(255) as u8),
        _ => u8::MAX,
    }
}

/// The primitive a `<66>` spine, or its evaluated name, names.
fn spine_prim(spine: Option<&Val>) -> &'static str {
    match spine.map(spine_head) {
        Some(Val::Nat(n)) => prim_named(n).unwrap_or("?"),
        _ => "?",
    }
}
```

## Building a step

A step first delivers the one before it. Delivery waits a step because a
jet fires inside the `X` step's own arm, and the step after is the first
place that can see the jet fire count moved; the run's end delivers the
last one. Past the step bound nothing is built, and the trace only notes
that it was cut.

<a name="chunk-trace-step"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-step`</sub>

```rust {#trace-step}
impl Trace {
    fn deliver(&mut self) {
        if let Some((mut step, fires)) = self.pending.take() {
            step.jet = jet_fire_count() > fires;
            self.sink.step(&step);
        }
    }

    fn step(&mut self, frame: &Work, vals: &[V]) {
        self.deliver();
        let executing = self.executing.take();
        if self.summary.steps >= self.bounds.steps {
            self.summary.steps_truncated = true;
            return;
        }
        let top = vals.last();
        let Some((arm, subject)) = frame_arm(frame, top) else { return };
        self.summary.steps += 1;
        let node = subject.as_ref().and_then(|v| self.see(v));
        let (node, shape) = match frame {
            Work::Exec { f, .. } => (executing, Some(node_shape(f, 1))),
            Work::Apply { f, .. } => (None, Some(node_shape(f, 1))),
            _ => (node, subject.as_ref().filter(|_| arm != Arm::Update).map(|v| node_shape(v, 0))),
        };
        if let (Arm::E, Some(id), Some(Val::App(..)), Some(shape)) = (arm, node, subject.as_deref(), shape) {
            self.reasons.insert(id, if shape.saturated { Arm::X } else { Arm::H });
            if shape.saturated {
                self.executing = Some(id);
            }
        }
        let became = match (arm, node, subject, top) {
            (Arm::Update, Some(id), Some(key), Some(result)) if !Rc::ptr_eq(&key, result) => {
                let links = self.links(result);
                self.announce();
                let reason = self.reasons.remove(&id).unwrap_or(Arm::E);
                Some(Became { kind: kind(result), label: node_label(result), links, reason })
            }
            _ => None,
        };
        let step = Step { step: self.summary.steps, arm, jet: false, node, shape, became };
        self.pending = Some((step, jet_fire_count()));
    }
}
```

## Labels and shapes

A label is what a figure prints inside a node, so it is short and it
allocates nothing: thirty-two bytes inline, ending in `…` when the value
had more to say. A natural prints as its decimal, or as quoted text when
two or more bytes spell a name, as `"Elim"` does; a single byte reads as a
number, since a figure about arithmetic shows `75` far more often than it
means `K`. A law prints as SPEC's braces with its arity and name, `{2 K}`,
a pin as angle brackets around its inside, and an application as its
spine, two levels deep: `({2 K} 7 8)`. The rest is byte-shuffling.

<a name="chunk-trace-labels"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-labels`</sub>

```rust {#trace-labels}
/// The longest label, in bytes.
pub const LABEL_CAP: usize = 32;

/// A node's short text: at most [`LABEL_CAP`] bytes of UTF-8, held inline.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Label {
    len: u8,
    bytes: [u8; LABEL_CAP],
}

impl Label {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

const ELLIPSIS: &str = "…";
/// Arguments of a spine a label shows before eliding the application.
const SPINE_SHOWN: usize = 8;

/// A label being written: whatever does not fit, with room for the ellipsis, is cut.
struct Writer {
    label: Label,
    full: bool,
}

impl Writer {
    fn put(&mut self, s: &str) {
        if self.full {
            return;
        }
        let at = self.label.len as usize;
        let mut take = s.len().min(LABEL_CAP - ELLIPSIS.len() - at);
        while !s.is_char_boundary(take) {
            take -= 1;
        }
        self.label.bytes[at..at + take].copy_from_slice(&s.as_bytes()[..take]);
        self.label.len += take as u8;
        self.full = take < s.len();
    }

    fn finish(mut self) -> Label {
        if self.full {
            let at = self.label.len as usize;
            self.label.bytes[at..at + ELLIPSIS.len()].copy_from_slice(ELLIPSIS.as_bytes());
            self.label.len += ELLIPSIS.len() as u8;
        }
        self.label
    }

    fn nat(&mut self, n: &Nat, law_name: bool) {
        match name_text(n, if law_name { 1 } else { 2 }) {
            Some(text) if law_name => self.put(&text),
            Some(text) => {
                self.put("\"");
                self.put(&text);
                self.put("\"");
            }
            None => match n.small() {
                Some(small) => self.put(&small.to_string()),
                None => self.put(&format!("{}-bit", n.bits())),
            },
        }
    }

    fn value(&mut self, v: &Val, depth: u32) {
        if self.full {
            return;
        }
        match v {
            Val::Nat(n) => self.nat(n, false),
            Val::Law { arity, name, .. } => {
                self.put(&format!("{{{arity} "));
                match &**name {
                    Val::Nat(n) => self.nat(n, true),
                    _ => self.put("?"),
                }
                self.put("}");
            }
            Val::Pin { inner, .. } if depth < 2 => {
                self.put("<");
                self.value(inner, depth + 1);
                self.put(">");
            }
            Val::Pin { .. } => self.put("<…>"),
            Val::App(..) => {
                let mut args = Vec::new();
                let mut head = v;
                while let Val::App(f, x) = head {
                    if depth >= 2 || args.len() == SPINE_SHOWN {
                        return self.put("(…)");
                    }
                    args.push(x);
                    head = f;
                }
                self.put("(");
                self.value(head, depth + 1);
                for x in args.iter().rev() {
                    self.put(" ");
                    self.value(x, depth + 1);
                }
                self.put(")");
            }
            Val::Hol => self.put("<>"),
        }
    }
}

/// `n` as text, when at least `shortest` bytes spell a name: printable
/// ASCII, the first a letter.
fn name_text(n: &Nat, shortest: usize) -> Option<String> {
    if n.bits() > 8 * LABEL_CAP as u64 {
        return None;
    }
    let bytes = n.to_bytes_le();
    let spells = bytes.len() >= shortest
        && bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.iter().all(u8::is_ascii_graphic);
    spells.then(|| bytes.iter().map(|&b| char::from(b)).collect())
}

fn node_label(v: &Val) -> Label {
    let mut writer = Writer { label: Label { len: 0, bytes: [0; LABEL_CAP] }, full: false };
    writer.value(v, 0);
    writer.finish()
}

fn kind(v: &Val) -> NodeKind {
    match v {
        Val::Nat(_) => NodeKind::Nat,
        Val::Pin { .. } => NodeKind::Pin,
        Val::Law { .. } => NodeKind::Law,
        Val::App(..) => NodeKind::App,
        Val::Hol => NodeKind::Hole,
    }
}

/// The shape of `v` applied to `more` further arguments.
fn node_shape(v: &Val, more: u64) -> Shape {
    let mut args = more;
    let mut head = v;
    while let Val::App(f, _) = head {
        args += 1;
        head = f;
    }
    let head_arity = match remaining_over(head, 0) {
        Remaining::Small(arity) => arity,
        Remaining::Big(_) => u64::MAX,
    };
    Shape { head_arity, args, saturated: args > 0 && args == head_arity }
}
```

## Replaying a trace

A figure that a reader scrubs needs the graph as it read at any step, not
only as the events arrive. `Film` is the sink that keeps every event of one
trace, and `graph_at` replays them: the nodes announced by a step, each as
the latest update by then left it. Node numbers are dense from 0, so the
graph is a vector indexed by number, and node 0 is the run's input. Replay
is a pass over the film, a few hundred events at a figure's bounds, so a
figure can call it for every frame and keep no graph of its own.

<a name="chunk-trace-replay"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-replay`</sub>

```rust {#trace-replay}
/// Every event of one trace, kept so the graph can be read at any step.
#[derive(Clone, Debug, Default)]
pub struct Film {
    pub nodes: Vec<TracedNode>,
    pub steps: Vec<Step>,
}

impl StepSink for Film {
    fn node(&mut self, node: &TracedNode) {
        self.nodes.push(*node);
    }
    fn step(&mut self, step: &Step) {
        self.steps.push(*step);
    }
}

/// A traced node as it reads at some step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeView {
    pub kind: NodeKind,
    pub label: Label,
    pub links: [Link; 2],
}
```

An update applies from its step on, and a node announced by a later step is
absent before it: the graph at step 0 is the input graph exactly.

<a name="chunk-trace-replay-2"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-replay` · continues</sub>

```rust {#trace-replay}

impl Film {
    /// The graph after `step` steps (0 is the input graph), indexed by node
    /// number; `None` for a node not yet announced.
    pub fn graph_at(&self, step: u64) -> Vec<Option<NodeView>> {
        let size = self.nodes.iter().map(|n| n.id as usize + 1).max().unwrap_or(0);
        let mut graph = vec![None; size];
        for node in self.nodes.iter().filter(|n| n.step <= step) {
            graph[node.id as usize] = Some(NodeView { kind: node.kind, label: node.label, links: node.links });
        }
        for s in self.steps.iter().take_while(|s| s.step <= step) {
            if let (Some(id), Some(became)) = (s.node, s.became) {
                if let Some(slot) = graph.get_mut(id as usize) {
                    *slot = Some(NodeView { kind: became.kind, label: became.label, links: became.links });
                }
            }
        }
        graph
    }
}
```

A graph is not a tree: after updates, and in any value that shares, one
node is reached along several paths. A figure that draws a tree reads the
graph from a root, depth first and function before argument, and draws a
node's first reach as the node and every later reach as a ghost of it, with
no children, which is how sharing stays visible without drawing a node
twice. `expand` says which nodes to open, so a figure that draws a law as a
single box can leave its name and body closed. A link past the node bound
has no number and is not followed.

<a name="chunk-trace-replay-3"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-replay` · continues</sub>

```rust {#trace-replay}

/// A graph read from a root as a tree: entry `i` is a node and whether it is
/// a ghost (a later reach of a node already drawn); `children[i]` are its
/// entries in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unfolded {
    pub entries: Vec<(NodeId, bool)>,
    pub children: Vec<Vec<usize>>,
}

/// Read `graph` from `root` as a tree, opening the nodes `expand` accepts.
pub fn unfold(graph: &[Option<NodeView>], root: NodeId, expand: impl Fn(&NodeView) -> bool) -> Unfolded {
    let mut tree = Unfolded::default();
    let mut drawn = vec![false; graph.len()];
    let mut pending = vec![(root, None::<usize>)];
    while let Some((id, parent)) = pending.pop() {
        let Some(Some(view)) = graph.get(id as usize) else { continue };
        let ghost = std::mem::replace(&mut drawn[id as usize], true);
        let entry = tree.entries.len();
        tree.entries.push((id, ghost));
        tree.children.push(Vec::new());
        if let Some(parent) = parent {
            tree.children[parent].push(entry);
        }
        if !ghost && expand(view) {
            for link in view.links.iter().rev() {
                if let Link::Node(child) = link {
                    pending.push((*child, Some(entry)));
                }
            }
        }
    }
    tree
}
```

## What the tests pin

The example is the first test, whole: the seven nodes of step 0 with their
labels and links, the seven steps by rule, the saturated shape `E` sees,
the `X` that runs node 0, the `R` that reads argument 1, and node 0
becoming `7` because of `X`. A one-let law pins the body forms in order:
`B`, the let's quote, `L`, then the apply taken apart, its two references
and the apply built. The rest
pin the bounds (each cuts the report, says so, and leaves the answer
alone), the jet flag on the step a jet fired in, and that `traced` leaves
the thread as it found it. Replay is pinned on the same example: the input
graph at step 0, node 0 unchanged through step 6 and reading `7` from step
7. On several terms the replayed root at the last step reads as the run's
result, which is replay agreeing with the machine. Unfolding a shared node
draws it once and ghosts its second reach.

<a name="chunk-trace-tests"></a><sub>[`src/trace.rs`](../../crates/x0k-plan/src/trace.rs) · `#trace-tests`</sub>

```rust {#trace-tests}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{force, Evaluator, JetMode};
    use crate::value::{app, law, nat_u, pin};
    use num_bigint::BigUint;

    /// `{2 K 1}`: two arguments, answers the first.
    fn k() -> V {
        law(BigUint::from(2u32), nat_u(u64::from(b'K')), nat_u(1))
    }

    fn is_nat(v: &V, n: u64) -> bool {
        matches!(&**v, Val::Nat(m) if m.small() == Some(n))
    }

    #[test]
    fn k_7_8_turns_into_7_in_place() {
        let term = app(app(k(), nat_u(7)), nat_u(8));
        let traced = traced(Film::default(), Bounds::default(), || force(term));
        assert!(traced.result.as_ref().is_ok_and(|v| is_nat(v, 7)));
        let film = traced.sink;
        let graph: Vec<(NodeId, u64, NodeKind, &str, [Link; 2])> =
            film.nodes.iter().map(|n| (n.id, n.step, n.kind, n.label.as_str(), n.links)).collect();
        use Link::{Node, None as No};
        assert_eq!(
            graph,
            [
                (0, 0, NodeKind::App, "({2 K} 7 8)", [Node(1), Node(2)]),
                (1, 0, NodeKind::App, "({2 K} 7)", [Node(3), Node(4)]),
                (2, 0, NodeKind::Nat, "8", [No, No]),
                (3, 0, NodeKind::Law, "{2 K}", [Node(5), Node(6)]),
                (4, 0, NodeKind::Nat, "7", [No, No]),
                (5, 0, NodeKind::Nat, "75", [No, No]),
                (6, 0, NodeKind::Nat, "1", [No, No]),
            ]
        );
        let arms: Vec<Arm> = film.steps.iter().map(|s| s.arm).collect();
        let r = Arm::R { form: BodyForm::Ref(1) };
        assert_eq!(arms, [Arm::E, Arm::X, Arm::B, r, Arm::H, Arm::E, Arm::Update]);
        let nodes: Vec<Option<NodeId>> = film.steps.iter().map(|s| s.node).collect();
        assert_eq!(nodes, [Some(0), Some(0), Some(6), Some(6), Some(4), Some(4), Some(0)]);
        assert_eq!(film.steps[0].shape, Some(Shape { head_arity: 2, args: 2, saturated: true }));
        let became = film.steps[6].became.expect("node 0 takes its result");
        assert_eq!((became.kind, became.label.as_str(), became.links, became.reason), (NodeKind::Nat, "7", [No, No], Arm::X));
        assert!(film.steps.iter().all(|s| !s.jet));
        assert_eq!(film.steps.iter().map(|s| s.step).collect::<Vec<_>>(), (1..=7).collect::<Vec<_>>());
        assert_eq!(traced.summary, Summary { steps: 7, nodes: 7, steps_truncated: false, nodes_truncated: false });
    }

    #[test]
    fn an_r_step_names_the_body_form_it_met() {
        // `{1 L (1 (0 9) (0 2 1))}`: let 2 = quote 9, then apply it to the argument.
        let let9 = app(app(nat_u(1), app(nat_u(0), nat_u(9))), app(app(nat_u(0), nat_u(2)), nat_u(1)));
        let term = app(law(BigUint::from(1u32), nat_u(u64::from(b'L')), let9), nat_u(3));
        let traced = traced(Film::default(), Bounds::default(), || force(term));
        assert!(traced.result.as_ref().is_ok_and(|v| crate::value::val_eq(v, &app(nat_u(9), nat_u(3)))));
        let body: Vec<Arm> = traced.sink.steps.iter().map(|s| s.arm).filter(|a| matches!(a, Arm::B | Arm::L | Arm::R { .. })).collect();
        use BodyForm::{Apply, Quote, Ref};
        assert_eq!(
            body,
            [Arm::B, Arm::R { form: Quote }, Arm::L, Arm::R { form: Apply }, Arm::R { form: Ref(2) }, Arm::R { form: Ref(1) }, Arm::R { form: Apply }]
        );
    }

    /// `K (K (… (K 1 0) …) n-1) n`: about six steps a layer.
    fn nested(layers: u64) -> V {
        (0..layers).fold(nat_u(1), |inner, i| app(app(k(), inner), nat_u(i)))
    }

    #[test]
    fn each_bound_cuts_the_report_says_so_and_leaves_the_answer_alone() {
        let traced = traced(Film::default(), Bounds { steps: 5, nodes: 3 }, || force(nested(20)));
        assert!(traced.result.as_ref().is_ok_and(|v| is_nat(v, 1)));
        assert_eq!(traced.summary, Summary { steps: 5, nodes: 3, steps_truncated: true, nodes_truncated: true });
        assert_eq!(traced.sink.steps.len(), 5);
        assert_eq!(traced.sink.nodes.iter().map(|n| n.id).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(traced.sink.nodes.iter().any(|n| n.links.contains(&Link::Beyond)));
    }

    #[test]
    fn within_its_bounds_a_trace_reports_every_step_once() {
        let traced = traced(Film::default(), Bounds { steps: 10_000, nodes: 10_000 }, || force(nested(20)));
        assert!(!traced.summary.steps_truncated && !traced.summary.nodes_truncated);
        let film = traced.sink;
        assert_eq!(film.steps.len() as u64, traced.summary.steps);
        assert!(film.steps.len() > 100);
        let ids: Vec<NodeId> = film.nodes.iter().map(|n| n.id).collect();
        assert_eq!(ids, (0..ids.len() as NodeId).collect::<Vec<_>>(), "numbered densely, each announced once");
        assert_eq!(film.steps.iter().filter(|s| s.became.is_some()).count(), 20, "every application takes its result");
    }

    #[test]
    fn a_jet_fire_marks_its_step() {
        fn seventy_seven(_args: &[V]) -> Option<V> {
            Some(nat_u(77))
        }
        let mut jetted = Evaluator::new();
        jetted.register_jet_law(&k(), seventy_seven).expect("K is a law");
        jetted.set_jet_mode(JetMode::On);
        let term = app(app(pin(k()), nat_u(7)), nat_u(8));
        let traced = traced(Film::default(), Bounds::default(), || jetted.run(term));
        assert!(traced.result.as_ref().is_ok_and(|v| is_nat(v, 77)));
        let fired: Vec<Arm> = traced.sink.steps.iter().filter(|s| s.jet).map(|s| s.arm).collect();
        assert_eq!(fired, [Arm::X]);
    }

    #[test]
    fn traced_leaves_the_thread_as_it_found_it() {
        let plans = law_plans();
        let _ = traced(Film::default(), Bounds::default(), || force(app(app(k(), nat_u(7)), nat_u(8))));
        assert_eq!(law_plans(), plans);
        assert!(INSTALLED.with(|slot| slot.borrow().is_none()));
    }

    #[test]
    fn replay_reads_the_graph_at_any_step() {
        let film = traced(Film::default(), Bounds::default(), || force(app(app(k(), nat_u(7)), nat_u(8)))).sink;
        let root = |step: u64| film.graph_at(step)[0].map(|v| (v.kind, v.label.as_str().to_string()));
        let start = film.graph_at(0);
        assert_eq!(start.iter().flatten().count(), 7);
        assert_eq!(root(7), Some((NodeKind::Nat, "7".to_string())));
        assert_eq!(root(6), Some((NodeKind::App, "({2 K} 7 8)".to_string())));
        assert_eq!(film.graph_at(0), start);
    }

    #[test]
    fn the_replayed_root_reads_as_the_result() {
        let identity = law(BigUint::from(1u32), nat_u(u64::from(b'I')), nat_u(1));
        for term in [app(app(k(), nat_u(7)), nat_u(8)), nested(4), app(identity, nat_u(5))] {
            let traced = traced(Film::default(), Bounds::default(), || force(term));
            let result = traced.result.expect("the term reduces");
            let last = traced.sink.steps.last().map_or(0, |s| s.step);
            let root = traced.sink.graph_at(last)[0].expect("node 0 is the input");
            assert_eq!(root.label, node_label(&result));
        }
    }

    #[test]
    fn unfolding_draws_a_shared_node_once_and_ghosts_the_rest() {
        use Link::{Node, None as No};
        let view = |kind, links| Some(NodeView { kind, label: node_label(&nat_u(0)), links });
        let graph = vec![
            view(NodeKind::App, [Node(1), Node(1)]),
            view(NodeKind::App, [Node(2), Node(3)]),
            view(NodeKind::Nat, [No, No]),
            view(NodeKind::Nat, [No, No]),
        ];
        let tree = unfold(&graph, 0, |_| true);
        assert_eq!(tree.entries, [(0, false), (1, false), (2, false), (3, false), (1, true)]);
        assert_eq!(tree.children, [vec![1, 4], vec![2, 3], vec![], vec![], vec![]]);
        assert_eq!(unfold(&graph, 0, |v| v.kind != NodeKind::App).entries, [(0, false)]);
    }
}
```

## What is open

The trace numbers what it meets, so a figure's graph is the part of the
heap the reduction touched within the node bound, not the whole heap; a
node first met past the bound stays unnumbered for the rest of the trace,
even where a later step works on it. The update reports the node's new
contents and keeps the result's own number apart, which is SPEC's copy
semantics; a figure that wants to draw sharing instead joins the two by
the became-event's label and links. And the trace sees one run: a jet's
interior is a single `X` step marked as a jet, which is honest about what
ran and silent about what the jet stood in for.
