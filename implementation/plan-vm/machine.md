
# The machine: PLAN reduction as an explicit-stack loop

```turtle folio:document
implementation:plan-vm\/machine a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The one evaluator: PLAN reduction as a single defunctionalized explicit-stack loop, its value representation, the jet seam, and what a reduction segment reports." ;
    x0k:concerns "plan", "gallowglass", "evaluator", "graph-reduction", "defunctionalization", "differential" ;
    x0k:cites architecture:protocol-core-as-value,
        implementation:plan-vm\/codec,
        implementation:gallowglass\/fold ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/eval.rs" .
```

This is the tier's one evaluator — the engine `gallowglass-substrate`
commits every assembly to share, whose byte-compatibility invariant makes
a pinned PLAN value mean the same thing on every node. Its parity target
was, at first, deliberately narrow and deliberately real: gallowglass's
legacy Python evaluator (`dev/harness/bplan.py`, jet registry empty), the
configuration servitor's `bevaluate_server` runs. Same input value,
structurally equal normal form; identical `dump_value` bytes at every
host-visible boundary. The spec-conformance adjudications have since moved it
wherever the reference disagreed with `SPEC.txt`, the legacy lane was retired
on 2026-09-26, and the contract chapter now defines what it promises.

The load-bearing decision is the machine's shape. The reference is
mutually recursive — `bevaluate ↔ exec ↔ judge ↔ kal ↔ apply` — and a
naive port would inherit CPython's dependence on a giant native stack.
This evaluator is instead a single **defunctionalized loop**: pending
computations on a work stack, continuation frames where the Python
original would return into a caller, intermediate normal forms on a value
stack. Native stack use is O(1) regardless of the term. That freedom
creates a parity problem of its own — the machine would happily run
tail-call loops the reference dies on — and the resolution (a passthrough
frame that shadows every Python `_bexec` frame) is the one place this
port deliberately *simulates a limitation* to keep even failure in
agreement. That story is told at the exec step below.

The carried example is the fold chapter's `sum [1, 2, 3]`
(`x0k:implementation/gallowglass/fold`). Compiled, `sum` is a pinned law;
its application to the three-cons spine is what the machine sees. Watch
that one reduction thread through everything this chapter defines: arity
declares the application saturated; exec unwinds the spine and enters the
law; judge and kal run the de Bruijn body, the fold's recursion riding
the law's self-slot; each `Core.PLAN.inc` lands in the BPLAN op-66
dispatch as a named prim; and the machine leaves `6` on the value stack.

## The value model

Four constructors, immutable, shared by reference. Sharing is not an
optimization detail here — the Python evaluator preserves *object
identity* wherever a subterm is already normal, the seed codec hashes by
identity (`x0k:implementation/plan-vm/codec`), and this port must
preserve `Rc` identity in exactly the same places or seed bytes drift.

<a name="chunk-value-module"></a><sub>[`src/value.rs`](../../crates/x0k-plan/src/value.rs) · `#value-module` · assembles [value-constructors](#chunk-value-constructors) · [small-naturals](#chunk-small-naturals) · [fixed-point-value](#chunk-fixed-point-value) · [nat-access](#chunk-nat-access) · [value-equality](#chunk-value-equality) · [value-drop](#chunk-value-drop) · [value-debug](#chunk-value-debug) · [string-nats](#chunk-string-nats) · [value-drop-tests](#chunk-value-drop-tests) · [value-debug-tests](#chunk-value-debug-tests)</sub>

```rust {#value-module file="src/value.rs"}
//! PLAN values: the four constructors (Pin, Law, App, Nat).
//!
//! Mirrors gallowglass's legacy Python evaluator value model
//! (`dev/harness/plan.py`): nats are arbitrary-precision naturals, laws
//! store a nat arity plus name/body values, pins wrap one value, apps are
//! binary. Values are immutable and shared via `Rc`; the evaluator
//! preserves sharing where the Python evaluator preserves object identity.

use num_bigint::BigUint;
use std::cell::OnceCell;
use std::rc::Rc;

pub type V = Rc<Val>;

/// A pin's content identity: the BLAKE3 hex digest of its seed
/// serialization (`x0k:implementation/plan-vm/codec`).
pub type PinId = String;

pub enum Val {
    Nat(Nat),
    /// A pin, and the content identity it answers to.
    ///
    /// `id` is a memo, not a second field of the value: it holds what
    /// `seed::pin_id` derives from `inner`, and every reader of a pin —
    /// equality, the seed codec, the JSON dump — reads `inner` alone.
    /// Nothing rewrites a pin's `inner` in place: every `pin()` is a new
    /// node with an empty cell, so the memo cannot outlive the bytes it
    /// names.
    Pin { inner: V, id: OnceCell<PinId> },
    Law { arity: BigUint, name: V, body: V },
    App(V, V),
    /// `SPEC.txt`'s hole, `<>`. **Not a data constructor** — it is the
    /// placeholder `B[a,n+1,(e <>),b,k]` puts in a let's environment slot
    /// before `L` fills it, which is what lets a `let` refer to itself and to
    /// its siblings. `E[<>] = E[<>]`: evaluating one does not terminate, so
    /// this engine refuses instead (D-014).
    ///
    /// It must never reach data. Every serialization boundary rejects it
    /// explicitly rather than by a catch-all, so adding a sixth constructor
    /// later breaks the build instead of silently encoding as something.
    /// Without it, a reference to an unfilled slot fell through `Rnex = x`
    /// and returned its own de Bruijn index as a literal — a wrong answer
    /// legacy shared, and only marduk caught.
    Hol,
}

<<value-constructors>>

<<small-naturals>>

<<fixed-point-value>>

<<nat-access>>

<<value-equality>>

<<value-drop>>

<<value-debug>>

<<string-nats>>

<<value-drop-tests>>

<<value-debug-tests>>
```

Every value is built by one of the six constructors below, and each one
counts what it builds: the node's own allocation (`NODE_BYTES`, the `Rc`
box around a `Val`) and, for a natural above a word or a law's arity, the
limbs of its bignum. The count is a thread's running total of **bytes
built**, read as a difference, and it is what an execution's memory budget,
and every request's, is charged in (§ "Every run has a step budget", and
`x0k:implementation/plan-vm/vm-server`, "Budgets"). It counts what a
reduction builds, never what the allocator does with it: a node freed a
step later still counted, and the caches beside the values (a pin's
identity cell, a word's bignum, a law's compiled plan) are not values and
are not counted. So the total is the same number every time one reduction
runs under one machine configuration, as its steps are; the allocator's
own statistics are not, and are not used.

A machine cache that builds values (a law's knotted body, a pin made once
for a bare law) builds them under [`uncounted`], which gives back what they
cost: whether a cache was warm is not something a reduction's count may
depend on.

<a name="chunk-value-constructors"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-constructors`</sub>

```rust {#value-constructors}
/// What one node costs the heap: the `Rc` box, two counts and a `Val`.
pub const NODE_BYTES: u64 = (2 * std::mem::size_of::<usize>() + std::mem::size_of::<Val>()) as u64;

thread_local! {
    /// Bytes the constructors have built on this thread, ever.
    static BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[inline(always)]
fn charge(bytes: u64) {
    BUILT.with(|built| built.set(built.get().wrapping_add(bytes)));
}

/// The bytes of nodes and natural limbs built on this thread so far: read
/// as a difference around the work being measured.
#[inline]
pub fn allocated() -> u64 {
    BUILT.with(std::cell::Cell::get)
}

/// Run `fill` without charging what it builds: a machine cache's fill,
/// which a warm cache would not have built at all.
pub(crate) fn uncounted<T>(fill: impl FnOnce() -> T) -> T {
    let before = allocated();
    let filled = fill();
    BUILT.with(|built| built.set(before));
    filled
}

/// The heap bytes of a bignum's limbs, by its width.
fn limb_bytes(n: &BigUint) -> u64 {
    n.bits().div_ceil(64) * 8
}

pub fn nat_u(n: u64) -> V {
    charge(NODE_BYTES);
    Rc::new(Val::Nat(Nat::from(n)))
}

pub fn nat_big(n: BigUint) -> V {
    nat_val(Nat::from(n))
}

pub fn nat_val(n: Nat) -> V {
    charge(NODE_BYTES + n.heap_bytes());
    Rc::new(Val::Nat(n))
}

pub fn pin(v: V) -> V {
    charge(NODE_BYTES);
    Rc::new(Val::Pin {
        inner: v,
        id: OnceCell::new(),
    })
}

pub fn law(arity: BigUint, name: V, body: V) -> V {
    charge(NODE_BYTES + limb_bytes(&arity));
    Rc::new(Val::Law { arity, name, body })
}

pub fn app(f: V, x: V) -> V {
    charge(NODE_BYTES);
    Rc::new(Val::App(f, x))
}
```

### Naturals in a word

A PLAN natural is unbounded, and the reference holds every one as an
arbitrary-precision integer. Almost none needs to be. Constructor tags,
bytes, counters, arities and the short names a program dispatches on all
fit in 64 bits, and `sum [1, 2, 3]` touches nothing larger — yet a
`BigUint` holding `1` is a heap allocation beside the node that holds it,
and an `Inc` over bignums clones its argument into another before
allocating a third for the answer. Held that way, a self-host compile
spends more in the allocator than anywhere but the loop itself.

So a natural is kept in one machine word whenever it fits, and becomes a
bignum only above `u64::MAX`. The arithmetic primitives work in the word and
fall back to the bignum exactly when an operation would overflow it, so every
answer is the one the bignum arithmetic gives — this is a change of
representation, never of value. Two things keep that true. Each value has
**one** representation — every constructor normalizes, so a `Big` is never a
number that fits — which is what lets equality, ordering and hashing compare
representations directly. And the naturals' identity was never load-bearing:
the seed codec interns naturals by value rather than by node, the memo keys
applications only, and every `ptr_eq` in the machine compares a node with
the evaluation of itself.

Readers written against `BigUint` — the codecs, the host decoders, the tests
— keep working through [`Nat::big`] and `Deref`: a word-sized value makes its
bignum on that first request and keeps it in a cell beside the word, so a
value nobody asks about never allocates one.

<a name="chunk-small-naturals"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#small-naturals` · assembles [nat-representation](#chunk-nat-representation) · [nat-reading](#chunk-nat-reading) · [nat-arithmetic](#chunk-nat-arithmetic) · [nat-conversions](#chunk-nat-conversions) · [nat-comparison](#chunk-nat-comparison)</sub>

```rust {#small-naturals}
<<nat-representation>>

<<nat-reading>>

<<nat-arithmetic>>

<<nat-conversions>>

<<nat-comparison>>
```

The representation is private; the cell only ever holds the bignum of the
word beside it. It is boxed so that a word-sized natural costs the node
sixteen bytes rather than thirty-two — a `Val` stays forty bytes, as it was
with a bare `BigUint`, and the node's allocation does not grow.

<a name="chunk-nat-representation"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-representation`</sub>

```rust {#nat-representation}
/// A PLAN natural, held in one machine word whenever it fits.
///
/// Nearly every natural a program touches — a constructor tag, a byte, a
/// counter, a short name — fits in 64 bits, and a `BigUint` holding one is
/// still a heap allocation. So a word-sized value is kept inline and a
/// bignum only above `u64::MAX`. Each value therefore has exactly one
/// representation, which is what lets equality, order and hashing compare
/// representations, and every constructor below normalizes to keep it so.
///
/// A reader written against `BigUint` borrows one through [`Nat::big`] (or
/// `Deref`); a small value's bignum is made on that first request and kept
/// in the cell beside it, so a value nobody asks about never allocates one.
#[derive(Clone)]
pub struct Nat(Repr);

enum Repr {
    Small(u64, OnceCell<Box<BigUint>>),
    Big(BigUint),
}

/// A copy of a word starts with an empty cell. The bignum is the word's
/// cache, not part of the value, and copying it would allocate one for a
/// copy that may never be asked for it — `nat_of` copies every primitive's
/// arguments.
impl Clone for Repr {
    fn clone(&self) -> Repr {
        match self {
            Repr::Small(n, _) => Repr::Small(*n, OnceCell::new()),
            Repr::Big(b) => Repr::Big(b.clone()),
        }
    }
}
```

Reading a natural asks first whether it is a word. The machine's own
questions — is this tag zero, is this index in range, which primitive does
this name spell — are all answered there, without touching a bignum:

<a name="chunk-nat-reading"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-reading`</sub>

```rust {#nat-reading}
impl Nat {
    // Each use is a fresh zero with its own empty memo cell, which is the point.
    #[allow(clippy::declare_interior_mutable_const)]
    pub const ZERO: Nat = Nat(Repr::Small(0, OnceCell::new()));

    /// The value, when it fits in a word.
    #[inline]
    pub fn small(&self) -> Option<u64> {
        match &self.0 {
            Repr::Small(n, _) => Some(*n),
            Repr::Big(_) => None,
        }
    }

    /// The value as a bignum, borrowed.
    pub fn big(&self) -> &BigUint {
        match &self.0 {
            Repr::Small(n, cell) => cell.get_or_init(|| Box::new(BigUint::from(*n))),
            Repr::Big(b) => b,
        }
    }

    pub fn to_biguint(&self) -> BigUint {
        match &self.0 {
            Repr::Small(n, _) => BigUint::from(*n),
            Repr::Big(b) => b.clone(),
        }
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.small() == Some(0)
    }

    /// Bits needed to write the value; zero for zero.
    pub fn bits(&self) -> u64 {
        match &self.0 {
            Repr::Small(n, _) => u64::from(64 - n.leading_zeros()),
            Repr::Big(b) => b.bits(),
        }
    }

    /// The bytes its limbs take beside the node: none for a word, whose
    /// bignum cell is a cache and not the value.
    #[inline]
    pub fn heap_bytes(&self) -> u64 {
        match &self.0 {
            Repr::Small(..) => 0,
            Repr::Big(b) => limb_bytes(b),
        }
    }

    /// The value as `usize`, when it fits.
    pub fn to_usize(&self) -> Option<usize> {
        self.small().and_then(|n| usize::try_from(n).ok())
    }

    /// Little-endian bytes, without trailing zeros (zero is `[0]`, as
    /// `BigUint::to_bytes_le` has it).
    pub fn to_bytes_le(&self) -> Vec<u8> {
        match &self.0 {
            Repr::Small(0, _) => vec![0],
            Repr::Small(n, _) => {
                let bytes = n.to_le_bytes();
                bytes[..bytes.len() - (n.leading_zeros() / 8) as usize].to_vec()
            }
            Repr::Big(b) => b.to_bytes_le(),
        }
    }
}
```

The arithmetic the named primitives perform, each with its word path and
the bignum it falls back to. `Sub`, `Div` and `Mod` keep PLAN's totality —
clamped at zero, zero for a zero divisor — as the bignum versions did, and a
word result that overflows is recomputed as a bignum rather than wrapped:

<a name="chunk-nat-arithmetic"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-arithmetic`</sub>

```rust {#nat-arithmetic}
/// The `k` with `n == 2^k`, when `n` is a power of two.
fn power_of_two(n: &BigUint) -> Option<u64> {
    let bits = n.trailing_zeros()?;
    (n.bits() == bits + 1).then_some(bits)
}

/// The low `bits` bits of `n`.
fn low_bits(n: &BigUint, bits: u64) -> BigUint {
    let (whole, rest) = ((bits / 64) as usize, bits % 64);
    let mut words: Vec<u64> = n.iter_u64_digits().take(whole + usize::from(rest > 0)).collect();
    if rest > 0 {
        if let Some(top) = words.get_mut(whole) {
            *top &= (1u64 << rest) - 1;
        }
    }
    BigUint::new(words.into_iter().flat_map(|word| [word as u32, (word >> 32) as u32]).collect())
}

#[cfg(test)]
mod division {
    use super::*;

    /// Every shape of dividend and divisor against the general division
    /// the fast paths stand in for.
    #[test]
    fn a_fast_path_answers_what_long_division_answers() {
        let one = BigUint::from(1u8);
        let wide = |bits: u64, salt: u64| ((&one << bits) - 1u8) / (salt | 1) + salt;
        let mut dividends = vec![BigUint::from(0u8), BigUint::from(255u8), BigUint::from(u64::MAX)];
        for bits in [64, 65, 127, 128, 129, 288, 1000] {
            dividends.extend([&one << bits, (&one << bits) - 1u8, wide(bits, 3), wide(bits, 2_147_483_647)]);
        }
        let mut divisors = vec![
            BigUint::from(1u8), BigUint::from(2u8), BigUint::from(3u8), BigUint::from(10u8), BigUint::from(16u8),
            BigUint::from(256u16), BigUint::from(2_147_483_647u64), BigUint::from(1u64 << 63), BigUint::from(u64::MAX),
        ];
        for bits in [64, 65, 100, 128, 256, 288, 1001] {
            divisors.extend([&one << bits, (&one << bits) + 1u8, (&one << bits) - 1u8]);
        }
        for x in &dividends {
            for y in &divisors {
                let (nx, ny) = (Nat::from(x.clone()), Nat::from(y.clone()));
                assert_eq!(nx.div(&ny).to_biguint(), x / y, "{x} / {y}");
                assert_eq!(nx.rem(&ny).to_biguint(), x % y, "{x} % {y}");
            }
            assert!(Nat::from(x.clone()).div(&Nat::ZERO).is_zero() && Nat::from(x.clone()).rem(&Nat::ZERO).is_zero());
        }
    }
}

impl Nat {
    pub fn add(&self, other: &Nat) -> Nat {
        match (self.small(), other.small()) {
            (Some(x), Some(y)) => match x.checked_add(y) {
                Some(sum) => Nat::from(sum),
                None => Nat::from(BigUint::from(x) + y),
            },
            _ => Nat::from(self.big() + other.big()),
        }
    }

    /// `x - y`, clamped at zero.
    pub fn sub_clamped(&self, other: &Nat) -> Nat {
        if other >= self {
            return Nat::ZERO;
        }
        match (self.small(), other.small()) {
            (Some(x), Some(y)) => Nat::from(x - y),
            _ => Nat::from(self.big() - other.big()),
        }
    }

    pub fn mul(&self, other: &Nat) -> Nat {
        match (self.small(), other.small()) {
            (Some(x), Some(y)) => match x.checked_mul(y) {
                Some(product) => Nat::from(product),
                None => Nat::from(BigUint::from(x) * y),
            },
            _ => Nat::from(self.big() * other.big()),
        }
    }

    /// `x / y`, zero when `y` is zero.
    ///
    /// A bignum over a word, and anything over a power of two, never takes
    /// the general long division: text is a nat here, so reading a byte is
    /// `x / 256^i % 256`, and a keyed map mixes a key with `x % p`. Those
    /// are a shift, a mask and one pass over the digits.
    pub fn div(&self, other: &Nat) -> Nat {
        match (&self.0, &other.0) {
            (_, Repr::Small(0, _)) => Nat::ZERO,
            (Repr::Small(x, _), Repr::Small(y, _)) => Nat::from(x / y),
            (Repr::Big(x), Repr::Small(y, _)) if y.is_power_of_two() => Nat::from(x >> y.trailing_zeros()),
            (Repr::Big(x), Repr::Small(y, _)) => Nat::from(x / *y),
            (Repr::Big(x), Repr::Big(y)) => match power_of_two(y) {
                Some(bits) => Nat::from(x >> bits),
                None => Nat::from(x / y),
            },
            (Repr::Small(..), Repr::Big(_)) => Nat::from(self.big() / other.big()),
        }
    }

    /// `x % y`, zero when `y` is zero.
    pub fn rem(&self, other: &Nat) -> Nat {
        match (&self.0, &other.0) {
            (_, Repr::Small(0, _)) => Nat::ZERO,
            (Repr::Small(x, _), Repr::Small(y, _)) => Nat::from(x % y),
            (Repr::Big(x), Repr::Small(y, _)) if y.is_power_of_two() => {
                Nat::from(x.iter_u64_digits().next().unwrap_or(0) & (y - 1))
            }
            (Repr::Big(x), Repr::Small(y, _)) => Nat::from(x % *y),
            (Repr::Big(x), Repr::Big(y)) => match power_of_two(y) {
                Some(bits) => Nat::from(low_bits(x, bits)),
                None => Nat::from(x % y),
            },
            (Repr::Small(..), Repr::Big(_)) => Nat::from(self.big() % other.big()),
        }
    }

    pub fn shl(&self, by: u64) -> Nat {
        match self.small() {
            Some(0) => Nat::ZERO,
            Some(x) if by < 64 && x.leading_zeros() as u64 >= by => Nat::from(x << by),
            _ => Nat::from(self.big() << by),
        }
    }

    pub fn shr(&self, by: u64) -> Nat {
        match self.small() {
            Some(x) => Nat::from(if by >= 64 { 0 } else { x >> by }),
            None => Nat::from(self.big() >> by),
        }
    }
}
```

Every way in normalizes. Out, a natural reads as any fixed-width integer it
fits, and as a `BigUint` through `Deref`:

<a name="chunk-nat-conversions"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-conversions`</sub>

```rust {#nat-conversions}
impl From<u64> for Nat {
    #[inline]
    fn from(n: u64) -> Self {
        Nat(Repr::Small(n, OnceCell::new()))
    }
}

impl From<u32> for Nat {
    fn from(n: u32) -> Self {
        Nat::from(u64::from(n))
    }
}

impl From<BigUint> for Nat {
    fn from(n: BigUint) -> Self {
        match u64::try_from(&n) {
            Ok(small) => Nat::from(small),
            Err(_) => Nat(Repr::Big(n)),
        }
    }
}

/// A word-or-bignum read as a fixed-width integer, when it fits.
macro_rules! nat_try_into {
    ($($t:ty),*) => {$(
        impl TryFrom<&Nat> for $t {
            type Error = ();
            fn try_from(n: &Nat) -> Result<$t, ()> {
                match n.small() {
                    Some(x) => <$t>::try_from(x).map_err(|_| ()),
                    None => <$t>::try_from(n.big()).map_err(|_| ()),
                }
            }
        }
    )*};
}
nat_try_into!(u8, u32, u64, u128, usize);

impl std::ops::Deref for Nat {
    type Target = BigUint;
    fn deref(&self) -> &BigUint {
        self.big()
    }
}
```

Comparison is by representation, which the normalization makes the same as
by value: a word is below every bignum, and two of a kind compare as
themselves. `Debug` prints the number, as `BigUint` did, so an error that
quotes a value reads as it always has.

<a name="chunk-nat-comparison"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-comparison`</sub>

```rust {#nat-comparison}
impl PartialEq for Nat {
    fn eq(&self, other: &Nat) -> bool {
        match (&self.0, &other.0) {
            (Repr::Small(x, _), Repr::Small(y, _)) => x == y,
            (Repr::Big(x), Repr::Big(y)) => x == y,
            _ => false,
        }
    }
}

impl Eq for Nat {}

impl Ord for Nat {
    fn cmp(&self, other: &Nat) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (&self.0, &other.0) {
            (Repr::Small(x, _), Repr::Small(y, _)) => x.cmp(y),
            (Repr::Small(..), Repr::Big(_)) => Ordering::Less,
            (Repr::Big(_), Repr::Small(..)) => Ordering::Greater,
            (Repr::Big(x), Repr::Big(y)) => x.cmp(y),
        }
    }
}

impl PartialOrd for Nat {
    fn partial_cmp(&self, other: &Nat) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq<BigUint> for Nat {
    fn eq(&self, other: &BigUint) -> bool {
        match &self.0 {
            Repr::Small(x, _) => u64::try_from(other).is_ok_and(|y| *x == y),
            Repr::Big(x) => x == other,
        }
    }
}

impl std::hash::Hash for Nat {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match &self.0 {
            Repr::Small(x, _) => x.hash(state),
            Repr::Big(x) => x.hash(state),
        }
    }
}

impl std::fmt::Display for Nat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Repr::Small(x, _) => std::fmt::Display::fmt(x, f),
            Repr::Big(x) => std::fmt::Display::fmt(x, f),
        }
    }
}

impl std::fmt::Debug for Nat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
```

A pin is the one value with a *name*: the jet seam looks a saturated
pinned law up by its content identity, and computing that identity walks
the entire pinned subgraph, bit-packs it and hashes it
(`x0k:implementation/plan-vm/codec`). Asking per application, we
serialized the compiler's pins 3,598,430 times to compile a 2,271-byte
kernel and found a jet 218 of those times; the accelerated compile took
112.3 s where the unaccelerated one took 4.4 s, and the whole of that
difference was re-deriving names that could not have changed, because
values here are immutable. So the name lives on the node that has it, in
a `OnceCell` filled the first time anyone asks — reaver's shape
(`Types.hs:22`, `Plan.hs:294-304`), reached by measurement rather than by
reading it. The same compile now serializes 2,203 times, takes 6.6 s, and
emits the same bytes.

PLAN's four constructors stay the whole core value model. A fixed-point
number therefore crosses every existing codec as ordinary data: the spine
`(0 sign magnitude scale)` denotes `coefficient / 10^scale`, with sign and
magnitude carrying the signed coefficient. The explicit scale is part of
identity; `0.60` and `0.6` compare only after a caller deliberately chooses a
shared scale, rather than acquiring equality through an ambient coercion.

The coefficient is bounded to `i128` and the decimal scale to 38. This is a
deliberate refusal boundary. Saturation would make a large positive worth
indistinguishable from the largest representable worth, while wrapping would
reverse order, so neither is admissible for a prioritization fold. Negative
zero is likewise refused on decode and never emitted. Keeping the
representation in `App`/`Nat` rather than adding a fifth data constructor is
what preserves the PLAN core and gives fitted values canonical bytes for free:

<a name="chunk-fixed-point-value"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#fixed-point-value`</sub>

```rust {#fixed-point-value}
/// Maximum decimal scale whose `10^scale` factor fits in `i128`.
pub const FIXED_POINT_MAX_SCALE: u32 = 38;

/// A bounded decimal fixed-point number encoded as PLAN data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FixedPoint {
    coefficient: i128,
    scale: u32,
}

impl FixedPoint {
    pub fn new(coefficient: i128, scale: u32) -> Option<Self> {
        (scale <= FIXED_POINT_MAX_SCALE).then_some(Self { coefficient, scale })
    }

    pub fn from_parts(sign: u8, magnitude: u128, scale: u32) -> Option<Self> {
        if scale > FIXED_POINT_MAX_SCALE || sign > 1 || (sign == 1 && magnitude == 0) {
            return None;
        }
        let coefficient = match sign {
            0 => i128::try_from(magnitude).ok()?,
            1 if magnitude == (1u128 << 127) => i128::MIN,
            1 => -i128::try_from(magnitude).ok()?,
            _ => return None,
        };
        Self::new(coefficient, scale)
    }

    pub fn coefficient(self) -> i128 {
        self.coefficient
    }

    pub fn scale(self) -> u32 {
        self.scale
    }

    /// Canonical PLAN data: `(0 sign magnitude scale)`.
    pub fn to_value(self) -> V {
        let sign = u64::from(self.coefficient.is_negative());
        app(
            app(app(nat_u(0), nat_u(sign)), nat_big(BigUint::from(self.coefficient.unsigned_abs()))),
            nat_u(u64::from(self.scale)),
        )
    }

    pub fn from_value(v: &Val) -> Option<Self> {
        let Val::App(with_magnitude, scale) = v else { return None };
        let Val::App(with_sign, magnitude) = &**with_magnitude else { return None };
        let Val::App(tag, sign) = &**with_sign else { return None };
        if !matches!(&**tag, Val::Nat(n) if n.is_zero()) {
            return None;
        }
        let (Val::Nat(sign), Val::Nat(magnitude), Val::Nat(scale)) =
            (&**sign, &**magnitude, &**scale)
        else {
            return None;
        };
        Self::from_parts(
            u8::try_from(sign.small()?).ok()?,
            u128::try_from(magnitude.big()).ok()?,
            u32::try_from(scale.small()?).ok()?,
        )
    }
}
```

Reading a nat out of a value is one rule, and it used to be one rule plus
a fossil. `plan.py`'s `nat()` unwraps *quoted-nat pins* — `P(N(k))`
yields `k` — because the bootstrap compiler's `body_nat` encoding leaks
pins into positions arithmetic later consumes. This port kept the unwrap
and said it did so "exactly as the reference does". That sentence was
true of the *parity* reference and false of the specification, and the
vectors now say so: `SPEC.txt`'s `N[x:@] = x; N[_] = 0` coerces a
non-nat to zero with no exception for pins, and both spec-carrying
implementations agree — reaver's `nat x = case x of N n -> n; _ -> 0`
(`src/hs/Types.hs:42`) and marduk's, executed against
`x0k-plan/vectors/v09_add_quoted_pin.json`, where legacy answers `7`
and both of them answer `4` (adjudication D-002).

So the unwrap is gone. A pin reads as zero like everything else:

<a name="chunk-nat-access"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-access`</sub>

```rust {#nat-access}
pub fn is_nat(v: &Val) -> bool {
    matches!(v, Val::Nat(_))
}

pub fn as_nat(v: &Val) -> Option<&BigUint> {
    match v {
        Val::Nat(n) => Some(n.big()),
        _ => None,
    }
}

/// `N[x:@] = x; N[_] = 0`: a nat yields itself, anything else is zero.
pub fn get_nat(v: &Val) -> BigUint {
    match v {
        Val::Nat(n) => n.to_biguint(),
        _ => BigUint::ZERO,
    }
}

/// `N` without leaving the word: the machine's own reading of the rule.
pub fn nat_of(v: &Val) -> Nat {
    match v {
        Val::Nat(n) => n.clone(),
        _ => Nat::ZERO,
    }
}
```

Structural equality is iterative for the same reason the machine is:
normal forms are arbitrarily deep spines, and no comparison should be the
piece that overflows. It is also the first walk the sharing rule below
("Every walk is sharing-aware") caught: it compared a value as the tree it
spells, so two equal doubling DAGs sixty-four levels deep took 2^64 steps
to agree, and the differ holds every oracle answer against ours with it. It
now compares each *pair* of nodes once, however many paths reach the pair.
That is sound for a conjunction: a pair met again was either compared
already or is still on the stack, and either way its answer is counted
once. It deliberately takes no shortcut for a node compared with itself —
a hole is unequal even to itself here (`Val::Hol` falls to the last arm),
and a pointer shortcut would quietly change that:

<a name="chunk-value-equality"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-equality`</sub>

```rust {#value-equality}
/// Structural equality, matching the Python classes' `__eq__`. Iterative —
/// normal forms can be arbitrarily deep spines — and memoised by node
/// identity: each pair of nodes is compared once, so shared structure costs
/// its distinct pairs, not its paths.
pub fn val_eq(a: &Val, b: &Val) -> bool {
    let mut stack: Vec<(&Val, &Val)> = vec![(a, b)];
    let mut compared: std::collections::HashSet<(*const Val, *const Val), crate::eval::PtrHash> =
        std::collections::HashSet::default();
    while let Some(pair) = stack.pop() {
        if matches!(pair.0, Val::Pin { .. } | Val::Law { .. } | Val::App(..))
            && !compared.insert((pair.0 as *const Val, pair.1 as *const Val))
        {
            continue;
        }
        match pair {
            (Val::Nat(x), Val::Nat(y)) => {
                if x != y {
                    return false;
                }
            }
            (Val::Pin { inner: x, .. }, Val::Pin { inner: y, .. }) => stack.push((x, y)),
            (
                Val::Law {
                    arity: aa,
                    name: an,
                    body: ab,
                },
                Val::Law {
                    arity: ba,
                    name: bn,
                    body: bb,
                },
            ) => {
                if aa != ba {
                    return false;
                }
                stack.push((ab, bb));
                stack.push((an, bn));
            }
            (Val::App(af, ax), Val::App(bf, bx)) => {
                stack.push((ax, bx));
                stack.push((af, bf));
            }
            _ => return false,
        }
    }
    true
}
```

### Freeing a deep value

Freeing is the last traversal of a value, and it has to be iterative for
the same reason. The drop Rust derives for `Val` recurses once for every
child whose last strong handle it holds. On a long spine, a cons list or a
nested law body, that is one native frame per node. On 2026-09-26 a triage
seed build (`gls_backend seed --spec Fold=…/triage/gls/fold.gls`) wrote
its whole output and then died of SIGSEGV. The core shows 130,864 frames
of `Rc<Val>::drop_slow`, under the destructor of the thread's memo table,
under `exit`. The compiler's self-compile died at exit the same evening.
Its core is truncated, but the faulting frame is `Rc<Val>::drop_slow`
there too. A host that runs for a long time, such as `vm_server`, frees
big values in the middle of its run, so it is exposed to the same overflow
while it is still serving.

So `Val` has its own `Drop`, and it keeps native stack bounded. It relies
on one observation. A child that anything else still holds is only
decremented when its parent is freed. A child whose last handle the parent
holds is freed with it, but that freeing recurses only if the child holds
the last handle to a child of its own. We call such a child the head of a
chain. When a node heads no chain, the drop returns after reading at most
six reference counts and the derived field drops do the rest, two levels
deep at most. When a node does head a chain, which happens when a
structure of three or more levels dies at once, a cold path takes the
children apart. It walks an unbranched chain in place and keeps a heap
worklist only for the other branch of a node that heads two.

Taking an evaluator node apart uses the value owner's `unsafe`. A type with a `Drop`
cannot be destructured by move, so `into_children` wraps the node in
`ManuallyDrop` and reads each field out exactly once. We measured the safe
alternative first. It cloned the first child into the second child's slot,
kept what was there, and let the node's own drop decrement the extra
handles. On a compile of the world cell's fold it cost 6.6% more cycles
than the derived drop. This version costs 2.0% more cycles and 7.5% more
instructions, the best of five interleaved runs each (arca, 2026-09-27).
That 2% is the price of never overflowing on a free, and the compile's
output is byte-identical. The node being dropped is ours only by
reference, so we swap a hole into its place and take apart what was there.
`Rc::into_inner` gives us the value behind a chain head even when the memo
table holds a `Weak` to it, which is the case the crash came from. The
weak handle stays dead, as it would have after a recursive free.

<a name="chunk-value-drop"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-drop`</sub>

```rust {#value-drop}
impl Val {
    /// The values this node holds: a pin's interior, a law's name and body,
    /// an application's function and argument.
    #[inline]
    fn children(&self) -> [Option<&V>; 2] {
        match self {
            Val::App(first, second) | Val::Law { name: first, body: second, .. } => {
                [Some(first), Some(second)]
            }
            Val::Pin { inner, .. } => [Some(inner), None],
            Val::Nat(_) | Val::Hol => [None, None],
        }
    }

    /// This node's children, moved out; everything else it holds is freed
    /// here, and its own drop never runs.
    fn into_children(self) -> [Option<V>; 2] {
        let node = std::mem::ManuallyDrop::new(self);
        // SAFETY: `node` is never touched again and its drop never runs, so
        // each field below is read out exactly once and owned from here on:
        // a `V` handed back, anything else dropped in place of the drop glue.
        unsafe {
            use std::ptr::read;
            match &*node {
                Val::App(first, second) => [Some(read(first)), Some(read(second))],
                Val::Law { arity, name, body } => {
                    drop(read(arity));
                    [Some(read(name)), Some(read(body))]
                }
                Val::Pin { inner, id } => {
                    drop(read(id));
                    [Some(read(inner)), None]
                }
                Val::Nat(n) => {
                    drop(read(n));
                    [None, None]
                }
                Val::Hol => [None, None],
            }
        }
    }
}

/// Whether freeing `v` here would free a child of it too: we hold its last
/// strong handle, and it holds the last strong handle to a child.
#[inline]
fn heads_a_chain(v: &V) -> bool {
    Rc::strong_count(v) == 1
        && v.children().into_iter().flatten().any(|child| Rc::strong_count(child) == 1)
}

impl Drop for Val {
    #[inline]
    fn drop(&mut self) {
        if self.children().into_iter().flatten().any(heads_a_chain) {
            free_chains(std::mem::replace(self, Val::Hol));
        }
    }
}

/// Free `node` and everything only it holds, on the heap. A chain that
/// does not branch is walked in place; only a node heading two chains puts
/// one of them on the worklist.
#[cold]
#[inline(never)]
fn free_chains(node: Val) {
    let mut chains: Vec<V> = Vec::new();
    let mut children = node.into_children();
    loop {
        let mut next = None;
        // A child that heads no chain is freed here, two levels deep at most.
        for child in children.into_iter().flatten() {
            if heads_a_chain(&child) {
                if let Some(other) = next.replace(child) {
                    chains.push(other);
                }
            }
        }
        let Some(head) = next.or_else(|| chains.pop()) else { return };
        children = Rc::into_inner(head).map_or([None, None], Val::into_children);
    }
}
```

Every other owner of values in this crate is flat. The memo table, the
compiled law plans, the work and continuation stacks, the let environments
and the assembler's binding table each hold `V`s in a map, a vector or a
boxed frame, and none of them holds one of its own kind. So their drops
recurse only through `Val`, and this one `Drop` bounds them all.

The first three regression tests free a million-node spine, cons list and
law-and-pin nest, each on a thread with 256 KiB of stack. That is a
thirty-second of a main thread's, and the derived drop overflowed it on all
three. The last test checks that freeing still frees exactly what it
should: a shared tail survives the spine that led to it, and the weak
handle to a node only the spine held dies.

<a name="chunk-value-drop-tests"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-drop-tests`</sub>

```rust {#value-drop-tests}
#[cfg(test)]
mod deep_drop {
    use super::*;

    const DEPTH: u64 = 1_000_000;

    fn on_a_small_stack(build: fn() -> V) {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(move || drop(build()))
            .expect("spawn")
            .join()
            .expect("freeing a deep value takes bounded stack");
    }

    #[test]
    fn a_deep_app_spine_frees_on_a_small_stack() {
        on_a_small_stack(|| (0..DEPTH).fold(nat_u(0), |spine, i| app(spine, nat_u(i))));
    }

    #[test]
    fn a_long_cons_list_frees_on_a_small_stack() {
        on_a_small_stack(|| {
            (0..DEPTH).fold(nat_u(0), |tail, i| app(app(nat_u(1), nat_u(i)), tail))
        });
    }

    #[test]
    fn nested_laws_and_pins_free_on_a_small_stack() {
        on_a_small_stack(|| {
            (0..DEPTH).fold(nat_u(0), |body, i| {
                if i % 2 == 0 {
                    law(BigUint::from(1u32), nat_u(i), body)
                } else {
                    pin(body)
                }
            })
        });
    }

    #[test]
    fn freeing_a_spine_keeps_what_is_shared_and_frees_the_rest() {
        let tail = (0..DEPTH).fold(nat_u(0), |spine, i| app(spine, nat_u(i)));
        let freed = app(tail.clone(), nat_u(7));
        let watch = Rc::downgrade(&freed);
        let spine = (0..DEPTH).fold(freed, |spine, i| app(spine, nat_u(i)));
        drop(spine);
        assert!(watch.upgrade().is_none(), "the node only the spine held is freed");
        let mut length = 0u64;
        let mut cur = &tail;
        while let Val::App(f, _) = &**cur {
            length += 1;
            cur = f;
        }
        assert_eq!(length, DEPTH, "the shared tail is intact");
    }
}
```

### Printing a deep value

`{:?}` on a value is the last recursion of the same kind. A derived `Debug`
takes one native frame per level, and error messages, test failures and the
differ's reports all print values, so a deep one overflowed the stack it was
reported from. `Val`'s `Debug` writes the derived form, `App(Nat(1), Pin {
inner: Nat(2), id: OnceCell(<uninit>) })`, from a heap work stack. The
pretty form `{:#?}` writes the same single line.

A value is a graph, and its text is a tree, so a value that shares
subterms prints exponentially more than it holds. The printer stops after
`MAX_DEBUG_NODES` nodes and writes `…`. That bounds its time and memory
by construction, and it is far above anything a message needs. The
assembler's emitter has the same hazard, and refuses past its own bound
(`assembler.md`, "Emitting is bounded").

<a name="chunk-value-debug"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-debug`</sub>

```rust {#value-debug}
/// The most nodes one `{:?}` of a value writes; past it, `…` and stop.
pub const MAX_DEBUG_NODES: usize = 1 << 22;

impl std::fmt::Debug for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        enum Item<'a> {
            Node(&'a Val),
            Text(&'static str),
            Id(&'a OnceCell<PinId>),
        }
        let mut pending = vec![Item::Node(self)];
        let mut nodes = 0usize;
        while let Some(item) = pending.pop() {
            match item {
                Item::Text(text) => f.write_str(text)?,
                Item::Id(id) => write!(f, "{id:?}")?,
                Item::Node(node) => {
                    nodes += 1;
                    if nodes > MAX_DEBUG_NODES {
                        return f.write_str("…");
                    }
                    match node {
                        Val::Nat(n) => write!(f, "Nat({n:?})")?,
                        Val::Hol => f.write_str("Hol")?,
                        Val::App(fun, arg) => {
                            f.write_str("App(")?;
                            pending.extend([Item::Text(")"), Item::Node(arg),
                                Item::Text(", "), Item::Node(fun)]);
                        }
                        Val::Pin { inner, id } => {
                            f.write_str("Pin { inner: ")?;
                            pending.extend([Item::Text(" }"), Item::Id(id),
                                Item::Text(", id: "), Item::Node(inner)]);
                        }
                        Val::Law { arity, name, body } => {
                            write!(f, "Law {{ arity: {arity:?}, name: ")?;
                            pending.extend([Item::Text(" }"), Item::Node(body),
                                Item::Text(", body: "), Item::Node(name)]);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
```

The tests print the three shapes the drop tests free, each a million nodes
deep on a 256 KiB stack, and hold the printer to the derived form on a small
value. A DAG of forty doublings, 2^41 nodes as a tree, prints within the
bound.

<a name="chunk-value-debug-tests"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#value-debug-tests`</sub>

```rust {#value-debug-tests}
#[cfg(test)]
mod deep_debug {
    use super::*;

    const DEPTH: u64 = 1_000_000;

    fn prints_on_a_small_stack(build: fn() -> V, prefix: &'static str) {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(move || {
                let value = build();
                let text = format!("{value:?}");
                assert!(text.starts_with(prefix), "{}", &text[..80]);
                assert!(!text.ends_with('…'), "a million-node value fits the bound");
            })
            .expect("spawn")
            .join()
            .expect("printing a deep value takes bounded stack");
    }

    #[test]
    fn a_deep_app_spine_prints_on_a_small_stack() {
        prints_on_a_small_stack(
            || (0..DEPTH).fold(nat_u(0), |spine, i| app(spine, nat_u(i))),
            "App(App(App(",
        );
    }

    #[test]
    fn a_long_cons_list_prints_on_a_small_stack() {
        prints_on_a_small_stack(
            || (0..DEPTH).fold(nat_u(0), |tail, i| app(app(nat_u(1), nat_u(i)), tail)),
            "App(App(Nat(1), Nat(999999)), App(",
        );
    }

    #[test]
    fn nested_laws_and_pins_print_on_a_small_stack() {
        prints_on_a_small_stack(
            || {
                (0..DEPTH).fold(nat_u(0), |body, i| {
                    if i % 2 == 0 {
                        law(BigUint::from(1u32), nat_u(i), body)
                    } else {
                        pin(body)
                    }
                })
            },
            "Pin { inner: Law { arity: 1, name: Nat(999998), body: Pin {",
        );
    }

    #[test]
    fn the_derived_form_is_kept() {
        let uninit = format!("{:?}", OnceCell::<PinId>::new());
        let v = app(law(BigUint::from(2u32), nat_u(5), nat_u(1)), pin(nat_u(2)));
        assert_eq!(
            format!("{v:?}"),
            format!("App(Law {{ arity: 2, name: Nat(5), body: Nat(1) }}, Pin {{ inner: Nat(2), id: {uninit} }})")
        );
        assert_eq!(format!("{:?}", Val::Hol), "Hol");
    }

    #[test]
    fn a_shared_dag_prints_within_the_bound() {
        let mut v = nat_u(1);
        for _ in 0..40 {
            v = app(v.clone(), v);
        }
        let text = format!("{v:?}");
        assert!(text.ends_with('…'));
        assert!(text.len() < 16 * MAX_DEBUG_NODES, "{} bytes", text.len());
    }
}
```

Operation names are naturals: `"Inc"` is the little-endian bytes of the
string read as a number. The decode side returns `None` for non-UTF-8
where Python returns a marker string that matches no op name — the same
sentinel by other means:

<a name="chunk-string-nats"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#string-nats`</sub>

```rust {#string-nats}
/// Encode a string as a little-endian nat (Reaver's `strNat`).
pub fn str_nat(s: &str) -> BigUint {
    BigUint::from_bytes_le(s.as_bytes())
}

/// Decode a little-endian nat to its UTF-8 string; `None` when the bytes
/// are not valid UTF-8 (Python's `nat_str` returns a `<nat:…>` marker that
/// never matches an op name — `None` serves the same purpose here).
pub fn nat_str(n: &BigUint) -> Option<String> {
    if n == &BigUint::ZERO {
        return Some(String::new());
    }
    String::from_utf8(n.to_bytes_le()).ok()
}
```

### Every walk is sharing-aware

A value is a graph. Sharing is the representation's point — one law object
at every call site, one cons tail under many heads — and it makes a value's
size and the size of the tree it spells two different numbers: a value that
applies itself to itself sixty-four times is sixty-five nodes and 2^64 paths.
On 2026-10-03 arca hung when a scratch probe asked the assembler to `emit`
such a value; the emitter walked it as the tree it spells. Each walk that
could do that was then fixed on its own (`emit` refuses past a byte bound,
`Debug` past a node bound). This is the rule those fixes were instances of:

> **Every traversal of a PLAN value memoises by node identity (the `Rc`
> pointer, sound while the walk's root keeps every node alive) or by content
> (a pin's hash, the full dump's structural hash), or it is bounded and
> refuses past its bound with a typed error.** A walk whose output is a tree
> by format — text, JSON, `PlanData`, the data dump the journal hashes —
> cannot share, so it counts what it writes. A walk that only follows a spine
> (`f` links, one path) is linear and needs neither. Evaluation is not a
> walk: the machine memoises by identity ("Sharing outlives the run that
> discovered it") and charges every step, so a budget stops it.

Every walk in this crate, and how it meets the rule (✱ = changed when the
rule was stated, 2026-10-04). Each is held to a value that doubles sixty-four
times, on a small stack, by the test named or by the audit below
(`tests/sharing_walks.rs`):

| Walk | How it meets the rule | Held by |
|---|---|---|
| `Drop` for `Val` (`free_chains`) | identity: frees only nodes whose last handle it holds | audit `freeing_and_printing_are_bounded` |
| `Debug` for `Val` | bounded: `MAX_DEBUG_NODES`, then `…` | audit, same test |
| `val_eq` ✱ | identity: each pair of nodes once | audit `equality_compares_each_pair_once` |
| the machine: `force`, `bevaluate`, `apply` | not a walk: identity memo, every step charged | audit `forcing_answers_a_dag_as_itself` |
| jet argument normalisation (`try_jet`) | a machine run on the segment's memo, every step charged to the enclosing run, under `JET_ARG_STEP_BUDGET` and what is left of that run's budget | `j5_an_argument_that_diverges_declines_the_jet` (jets), `jet_argument_work_is_bounded_by_the_guard_and_the_budget` (hostile) |
| `let_reads` ✱, `KnotWriter::write` ✱ | identity: each application read or rewritten once | audit `a_law_whose_body_shares_is_stopped_by_its_budget` |
| `compile_law_plan` ✱ | bounded: `MAX_PLAN_STEPS`, past it the law runs interpreted, step by step | audit, same test |
| `let_spine`, `unapp`, `remaining_arity`, `spine_known`, `closed_spine`, `check_pin_interior` (D-034), `decode_ctor` | a spine: one path | audit `forcing_answers_a_dag_as_itself` (`decode_ctor`) |
| `trace_sketch` (`timeline`) | bounded: `TRACE_SKETCH_NODES` | — |
| seed `intern` (`save_seed`, `compute_pin_id`), with D-035's guard | identity; the guard reads three nodes at each node it interns | audit `the_seed_and_the_pin_id_memoise_by_identity` |
| `pin_id` | the node's own memo (below) | audit, same test |
| `load_seed`, `load_table`, `plan_data_to_value` | one row, or one input node, at a time | audit `the_data_dumps_refuse_by_count` (`load_table`) |
| `load_full` ✱ | its `r` references are the dump's sharing; iterative, `MAX_FULL_DUMP_DEPTH` | audit `the_full_dump_memoises_by_content` |
| `dump_full` ✱ (`structural_hashes`) | content: one definition per distinct node; the hash pass by identity; iterative | audit, same test |
| `check_value_budget`, `load_data`, `json_to_plan`, `within_depth` | input is a JSON tree; bounded by node count and depth | — |
| `dump_data`, `dump_data_table`, `canonical_data_bytes`, `journal_hash` | bounded: `MAX_VALUE_NODES / 3` nodes, typed `ResourceLimit` | audit `the_data_dumps_refuse_by_count` |
| `plan_to_json`, `answer_of` (cell data) ✱ | bounded: `MAX_DATA_NODES` | `a_shared_value_is_refused_by_count_not_written_out` (cell data) |
| `plan_data_from_table` (datum) ✱ | bounded before it builds: `MAX_TABLE_DATA_NODES` | `a_doubling_table_is_refused_before_it_is_built` (datum) |
| `PlanData`'s clone, equality, drop, projections, canonical bytes | an owned tree: it cannot share, so its size is its input's | — |
| `emit`, `emit_module` (assembler) | bounded: `MAX_EMIT_BYTES`, `AsmError::Limit` | audit `emit_refuses_by_bytes` |
| `gls_backend` `decode` ✱ | bounded: `MAX_DECODE_NODES` | `a_shared_output_is_refused_by_count_not_written_out` |
| differ `deep_nf` | identity, and `DEEP_NF_DEPTH` | differ `deep_nf_and_reduced_data_memoise_a_doubling_dag` |
| differ `reduced_data` ✱ | identity | differ, same test |
| differ `brief`, `assert_arity_law` | bounded: the cell's width; 200,000 nodes | differ `brief_and_the_arity_law_stop_at_their_bounds` |
| the memory budget (`MemoryBound`) | not a walk: charged as each node is built (`value::allocated`) | — |

Two facts about pins sit under the rule, because pins are where content and
identity meet.

**Nothing assumes that equal pins are pointer-equal, and dedup by hash
happens only where it is needed.** Two pins are the same pin when their
contents are equal, and nothing here infers that from a shared address or
infers a shared address from it. Where a walk wants "the same pin" it keys by
content: the jet registry by pin id (a string), the full dump by structural
hash. Everywhere else a walk keys by address and is correct either way — a
pin met at two addresses is walked twice, which costs time, not truth. The
one thing keyed by address on purpose is the seed's interning, whose bytes
reproduce the reference's identity-keyed table: so equal pins with different
internal sharing have *different* pin ids, and a pin id names a value's bytes
as built, not its structure (`x0k:implementation/plan-vm/codec`). The machine
compares no pins by pointer; `Rc::ptr_eq` appears only where the machine
checks that a rebuilt node is the one it started from.

**Pin hashing is lazy by design.** A pin's id is the BLAKE3 of its seed
bytes, and the node keeps it in a `OnceCell` filled on the first ask. Eager
hashing would serialize a pin's whole interior every time one is built — on
every `pin()` the evaluator makes, and
for every pin a decoder loads — and almost none is ever asked: an id is
wanted where a jet might fire and where a pin crosses a boundary, and
nowhere else. The cost is paid on the first ask instead, and it has three
parts: that ask serializes the pin's whole interior, nested pins included,
because seed bytes inline a pin rather than refer to its id, so asking the id
of every pin down a chain of nested pins costs the sum of their interiors'
sizes, quadratic in the chain's depth; a rebuilt or reloaded pin is a new
node with an empty cell and pays again; and an id cached on a node is gone
when the node is. `jets_pin_id_is_computed_once_per_pin_node` (jets) holds
the first part's bound — one serialization per pin node, never one per
application.

The audit holds every walk this chapter and the codec chapter own to the
doubling value, each on a 256 KiB stack and within a minute; the walks other
chapters own are held in their own tests, named above.

<a name="chunk-sharing-walks-audit"></a><sub>[`tests/sharing_walks.rs`](../../crates/x0k-plan/tests/sharing_walks.rs) · `#sharing-walks-audit`</sub>

```rust {#sharing-walks-audit file="tests/sharing_walks.rs"}
//! Every walk of a PLAN value, held to a value that doubles 64 times —
//! sixty-five nodes, 2^64 paths — on a small stack: it finishes in bounded
//! time and memory, or refuses with a typed error.
//! (`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware".)

use num_bigint::BigUint;
use serde_json::json;
use std::rc::Rc;
use std::time::{Duration, Instant};
use x0k_plan::assembler::{emit, AsmError};
use x0k_plan::codec::{
    canonical_data_bytes, decode_ctor, dump_data, dump_data_table, dump_full, load_full, load_table,
};
use x0k_plan::eval::{apply, force, set_law_plans, set_run_step_budget, EvalError};
use x0k_plan::seed::{
    compute_pin_id, load_seed, load_seed_with_mode, pin_id, reset_save_seed_calls, save_seed,
    save_seed_calls, SeedLoadMode,
};
use x0k_plan::value::{app, law, nat_u, pin, val_eq, Val, V};

const LEVELS: usize = 64;

/// `levels` doublings of `leaf`: each level applies the one below to itself.
fn doubling(leaf: V, levels: usize) -> V {
    (0..levels).fold(leaf, |below, _| app(below.clone(), below))
}

/// Run `check` on a 256 KiB stack, and require it to finish within a minute.
fn bounded(name: &str, check: impl FnOnce() + Send + 'static) {
    let started = Instant::now();
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(256 << 10)
        .spawn(check)
        .expect("spawn")
        .join()
        .unwrap_or_else(|_| panic!("{name}: the walk panicked or overflowed"));
    assert!(started.elapsed() < Duration::from_secs(60), "{name} took {:?}", started.elapsed());
}

fn refused(result: Result<impl std::fmt::Debug, EvalError>, resource: &str) {
    match result {
        Err(EvalError::ResourceLimit { resource: hit, .. }) if hit == resource => {}
        other => panic!("expected a {resource} refusal, got {other:?}"),
    }
}

#[test]
fn equality_compares_each_pair_once() {
    bounded("equality", || {
        let (one, other) = (doubling(nat_u(1), LEVELS), doubling(nat_u(1), LEVELS));
        assert!(!Rc::ptr_eq(&one, &other), "two separate builds, or this proves nothing");
        assert!(val_eq(&one, &other));
        assert!(val_eq(&one, &one));
        assert!(!val_eq(&one, &doubling(nat_u(2), LEVELS)));
        let wrapped = |v: V| pin(law(BigUint::from(1u32), nat_u(0), v));
        assert!(val_eq(&wrapped(one.clone()), &wrapped(other)));
        assert!(!val_eq(&wrapped(one), &wrapped(doubling(nat_u(2), LEVELS))));
    });
}

#[test]
fn freeing_and_printing_are_bounded() {
    bounded("free and print", || {
        let dag = doubling(nat_u(1), LEVELS);
        let text = format!("{dag:?}");
        assert!(text.ends_with('…'));
        assert!(text.len() < 16 * x0k_plan::value::MAX_DEBUG_NODES);
        drop(dag);
    });
}

#[test]
fn forcing_answers_a_dag_as_itself() {
    bounded("force", || {
        let dag = doubling(nat_u(1), LEVELS);
        assert!(Rc::ptr_eq(&force(dag.clone()).expect("a stuck spine"), &dag));
        let (tag, args) = decode_ctor(&dag).expect("a constructor spine");
        assert_eq!((tag, args.len()), (BigUint::from(1u32), LEVELS));
    });
}

#[test]
fn emit_refuses_by_bytes() {
    bounded("emit", || match emit(&doubling(nat_u(1), LEVELS)) {
        Err(AsmError::Limit { .. }) => {}
        other => panic!("expected the byte bound, got {:?}", other.map(|text| text.len())),
    });
}

#[test]
fn the_seed_and_the_pin_id_memoise_by_identity() {
    bounded("seed", || {
        let dag = doubling(nat_u(1), LEVELS);
        let bytes = save_seed(&dag).expect("interned by identity");
        assert!(bytes.len() < 4096, "{} bytes: one row per node", bytes.len());
        assert!(val_eq(&load_seed(&bytes).expect("normalizing load"), &dag));
        let preserved = load_seed_with_mode(&bytes, SeedLoadMode::Preserving).expect("preserving load");
        let Val::App(f, x) = &*preserved else { panic!("an application") };
        assert!(Rc::ptr_eq(f, x), "one row loads as one node");

        let pinned = pin(dag.clone());
        reset_save_seed_calls();
        let id = pin_id(&pinned).expect("an id").to_string();
        assert_eq!(pin_id(&pinned).expect("the same id"), id);
        assert_eq!(save_seed_calls(), 1, "the id is derived once and kept on the node");
        assert_eq!(compute_pin_id(&pin(doubling(nat_u(1), LEVELS))).expect("an id"), id);
    });
}

#[test]
fn the_full_dump_memoises_by_content() {
    bounded("full dump", || {
        let program = pin(law(BigUint::from(1u32), nat_u(0), doubling(nat_u(1), LEVELS)));
        let dumped = dump_full(&program).expect("one definition per distinct node");
        assert!(serde_json::to_vec(&dumped).expect("bytes").len() < 4096);
        let loaded = load_full(&dumped).expect("and back");
        assert!(val_eq(&loaded, &program));
        assert_eq!(dump_full(&loaded).expect("re-dump"), dumped);

        // A dump written by hand that names each level's definition twice.
        let mut written = json!(["a!", 0, ["n", "1"], ["n", "1"]]);
        for id in 1..LEVELS as u64 {
            written = json!(["a!", id, written, ["r", id - 1]]);
        }
        let loaded = load_full(&written).expect("references load as their definitions");
        let Val::App(f, x) = &*loaded else { panic!("an application") };
        assert!(Rc::ptr_eq(f, x));
    });
}

#[test]
fn the_data_dumps_refuse_by_count() {
    bounded("data dump", || {
        let dag = doubling(nat_u(1), LEVELS);
        refused(dump_data(&dag), "data dump nodes");
        refused(dump_data_table(&dag), "data dump nodes");
        refused(canonical_data_bytes(&dag), "data dump nodes");

        let mut rows = vec![json!(["n", "1"])];
        for row in 0..LEVELS {
            rows.push(json!(["a", row, row]));
        }
        let loaded = load_table(&json!({"table": rows, "root": LEVELS})).expect("one node per row");
        assert!(val_eq(&loaded, &dag));
    });
}

/// A law of one argument whose body builds `(e e)` sixty-four times over,
/// `e` shared: once plain, once as a let that reads itself, so the let's
/// knot is tied and written. Plans on and off, it is stopped by its step
/// budget — not by a plan compile or a knot rewrite nobody charges.
#[test]
fn a_law_whose_body_shares_is_stopped_by_its_budget() {
    bounded("law body", || {
        let expression = |leaf: u64| {
            (0..LEVELS).fold(nat_u(leaf), |below, _| app(app(nat_u(0), below.clone()), below))
        };
        let plain = law(BigUint::from(1u32), nat_u(0), expression(1));
        let knotted = law(
            BigUint::from(1u32),
            nat_u(0),
            app(app(nat_u(1), expression(2)), nat_u(2)),
        );
        set_run_step_budget(1_000_000);
        for plans in [true, false] {
            set_law_plans(plans);
            for body in [&plain, &knotted] {
                refused(apply(body.clone(), nat_u(5)), "run step budget");
            }
        }
        set_law_plans(true);
        set_run_step_budget(u64::MAX);
    });
}
```


## The evaluator file

The contract before the mechanism. `bevaluate` forces to **full normal
form** — the names and bodies of laws included, not weak head — because
that is what the reference does and what the seed and dump codecs
downstream assume. It performs no IO, spawns nothing, hashes nothing.
It fails in exactly two depth regimes: the reference's own PLAN-level
`DEPTH_LIMIT`, ported as a per-frame counter; and the work-stack cap that
shadows CPython's `sys.recursionlimit`, discussed with the exec step.
Sharing is preserved through `Rc::ptr_eq` no-change checks in the
continuation frames — a subterm that was already normal comes back as
*the same allocation*, matching the Python evaluator's `is`-based reuse.

<a name="chunk-eval-module"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#eval-module` · assembles [limits-and-errors](#chunk-limits-and-errors) · [arity](#chunk-arity) · [arity-spines](#chunk-arity-spines) · [pin-interior-redex](#chunk-pin-interior-redex) · [spine-helpers](#chunk-spine-helpers) · [work-and-k](#chunk-work-and-k) · [wide-frames](#chunk-wide-frames) · [memo-run](#chunk-memo-run) · [run-machine](#chunk-run-machine) · [spare-stacks](#chunk-spare-stacks) · [let-knot](#chunk-let-knot) · [plan-ops](#chunk-plan-ops) · [plan-compile](#chunk-plan-compile) · [plan-tree](#chunk-plan-tree) · [plan-closed-spine](#chunk-plan-closed-spine) · [plan-build](#chunk-plan-build) · [plan-table](#chunk-plan-table) · [plan-profile](#chunk-plan-profile) · [step-k](#chunk-step-k) · [dispatch-op](#chunk-dispatch-op) · [dispatch-core](#chunk-dispatch-core) · [dispatch-bplan](#chunk-dispatch-bplan) · [nat-width](#chunk-nat-width) · [entry-points](#chunk-entry-points) · [pausable-run](#chunk-pausable-run) · [evaluator-instance](#chunk-evaluator-instance) · [plan-tests](#chunk-plan-tests) · [memo-run-tests](#chunk-memo-run-tests)</sub>

```rust {#eval-module}
//! PLAN graph reduction, begun as a Rust port of gallowglass's legacy Python
//! evaluator (`dev/harness/bplan.py`, jet registry empty; that lane is
//! retired, and the contract suite defines correctness).
//!
//! The byte-compatibility target is: same input value → structurally equal
//! normal form, and identical `dump_value` JSON at every host-visible
//! boundary (effect Pending args, Done values).
//!
//! Ported rules, in bplan.py's own decomposition:
//!   arity/_barity, apply/_bapply, exec/_bexec, op/_bop (opcodes 0/1/2,
//!   BPLAN 66, explicit RPLAN 82 refusal), match/_bmatch, kal/_bkal, judge/_bjudge,
//!   bevaluate. BPLAN named-op impls mirror plan.py's `_BPLAN_IMPLS` plus
//!   _bop's Elim intercept.
//!
//! ## Explicit-stack machine
//!
//! Where bplan.py is mutually recursive (bevaluate ↔ exec ↔ judge ↔ kal ↔
//! apply), this evaluator is a single defunctionalized loop over an explicit
//! work stack (`Work` = pending computations, `K` = continuation frames, a
//! value stack for intermediate normal forms). Native stack use is O(1); no
//! giant-thread-stack workaround is needed.
//!
//! Tail-call loops (`L x = L x`) run in **constant work-stack space**,
//! including a call a law body returns for its caller to evaluate: the
//! sharing frames such a loop leaves behind share one frame (`K::Memos`).
//! They did not used to: every `exec` dispatch pushed a passthrough `K::FrameEnd` marker
//! so that live exec nesting occupied one work-stack slot each, exactly as
//! `_bexec` frames occupy the CPython stack, making `WORK_STACK_LIMIT` play
//! `sys.recursionlimit`'s part and reproducing `RecursionError` in kind.
//! That was a deliberate anti-optimization in service of parity with an
//! evaluator upstream has retired, and it is gone. The spec says nothing
//! about how much native stack a reduction may use; `SPEC.txt` describes
//! which value a term reduces to, and a machine that reaches it in constant
//! space has not disobeyed. `Compiler.main` is exactly the deeply
//! tail-recursive program that could not run under the old wrinkle.
//!
//! The remaining bounds are engine policy, which the ADR licenses: "fuel and
//! heap bounds are engine policy, observable in whether a reduction
//! completes, never in what it computes". `WORK_STACK_LIMIT` and
//! `DEPTH_LIMIT` stay as **resource guards against unbounded growth** — they
//! no longer exist to imitate a Python threshold, and their sizes are ours
//! to choose.

use crate::value::*;
use num_bigint::BigUint;
use std::rc::Rc;

<<limits-and-errors>>

<<arity>>
<<arity-spines>>

<<pin-interior-redex>>

<<spine-helpers>>

// ---------------------------------------------------------------------------
// The machine
// ---------------------------------------------------------------------------

<<work-and-k>>

<<wide-frames>>

<<memo-run>>

<<run-machine>>

<<spare-stacks>>

// ---------------------------------------------------------------------------
// Let knots
// ---------------------------------------------------------------------------

<<let-knot>>

// ---------------------------------------------------------------------------
// Compiled law plans
// ---------------------------------------------------------------------------

<<plan-ops>>

<<plan-compile>>

<<plan-tree>>

<<plan-closed-spine>>

<<plan-build>>

<<plan-table>>

<<plan-profile>>

<<step-k>>

<<dispatch-op>>

<<dispatch-core>>

<<dispatch-bplan>>

#[path = "eval_bplan.rs"]
mod bplan;
pub(crate) use bplan::prim_named;
use bplan::{dispatch_prim, prim_combine, prim_eager_count};

<<nat-width>>

// ---------------------------------------------------------------------------
// Jets: the registry and the seam, in a module of their own
// ---------------------------------------------------------------------------

#[path = "eval_seam.rs"]
mod seam;
pub use seam::*;

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

<<entry-points>>

<<pausable-run>>

<<evaluator-instance>>

<<plan-tests>>

<<memo-run-tests>>
```

### Failing is a value, never a panic

The evaluator's callers are hostile by construction: `vm_server` hands it
bytes that arrived over a wire, and a panic there takes down a servitor
drive rather than returning `{"ok":false}`. So `EvalError` is a taxonomy,
not a string — each variant names *which* guarantee the input broke
(`InvalidInput`, `ResourceLimit`, `MissingValue`, `IntegerOutOfRange`,
`UnknownOuterOpcode`, `UnknownInnerOpcode`, `HoleEncountered`,
`UnimplementedOpcode`) plus `InternalInvariant` for a machine invariant that
should be unreachable.
`HoleEncountered` is deliberately **not** `InternalInvariant`: a program that
writes a self-referential `let` has asked for `E[<>] = E[<>]`, which is a
property of the program, not a broken assumption of ours (D-014).
`RedexPin` is a decoder's refusal, not the machine's: bytes that would build
a pin whose interior is a redex are refused where they are read (D-034, "A
pin's interior is never a redex" below), and the variant names the shape,
the head, its arity and the argument count, so the refusal says which pin
it met. `PinOneSpine` is the seed writer's refusal, the one shape the seed
format cannot represent faithfully (D-035, `codec.md`, "One shape has no
seed"): an application spine headed by the pin `<1>` with three or more
arguments, whose bytes would be those of the law `{a n b}` it does not
evaluate to. The variants carry a
`&'static str` context rather than a formatted message, so classifying a
failure costs no allocation on the path where failure is the expected answer.

The two opcode refusals are **separate variants because the spec asks two
separate questions**, and collapsing them lost information we later needed.
`X[<o:@> x, e] = Ex; Sox` reaches `S` with an *outer* opcode `o`; only
`o = 0` has rules, so `<1>` and `<2>` — the legacy direct-dispatch pins of
D-001 — refuse here. Inside `S0`, the *inner* tag selects among
`S0(0 i)` / `S0(1 a m b)` / `S0(2 …)`, and anything else refuses there.
Until 2026-08-26 both raised one `InvalidOpcode` rendered as
`_bop: unknown opcode {n}` — a message that named `bplan.py`'s function and
an "opcode 1" the spec does not have. Two vectors (`v33`, `v34`) now pin
these refusals, and the differ counts "both lanes error" as agreement
*without comparing meaning*, so a refusal message that says which rule
declined is the only thing standing between those vectors and a green that
means nothing.

`InternalInvariant` is the interesting one. It is the escape hatch that
lets every indexing operation in the machine be *guarded* — `value_at`
replaces `values[i]`, `pop().ok_or(…)` replaces `pop().unwrap()` — without
inventing a spurious "the user did something wrong" story for what is
really a broken assumption of ours. If the machine's own construction ever
regresses, the evaluator returns an error naming the invariant instead of
unwinding through the FFI-shaped seam into the host. Panic-freedom is a
property of the whole crate, and it is only worth having if it holds on
every path, so no arm of the reduction is allowed to index bare.

<a name="chunk-limits-and-errors"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#limits-and-errors`</sub>

```rust {#limits-and-errors}
/// Mirrors the Python evaluator's own PLAN-level depth limit on `bevaluate`.
pub const DEPTH_LIMIT: u64 = 100_000;

/// Work-stack frame cap: the explicit-stack analogue of CPython's
/// sys.recursionlimit (200k in the oracle). Generous — kind-agreement with
/// the Python lane is the parity contract, not the frame count.
pub const WORK_STACK_LIMIT: usize = 1_000_000;

/// Node identity -> (a weak handle on the key, its weak-head normal form),
/// how many entries have gone in since the table last swept, and how many
/// the last sweep kept.
#[derive(Default)]
struct MemoTable {
    entries: std::collections::HashMap<*const Val, (std::rc::Weak<Val>, V), PtrHash>,
    inserted: usize,
    kept: usize,
}

/// A node whose evaluation cost fewer machine steps than this is cheaper
/// to reduce again than to remember. Engine policy, measured: at 64 the
/// sci record's cache holds ~480k entries where remembering everything
/// held ~3M, and the reduction is no slower for it.
const MEMO_MIN_STEPS: u64 = 64;

/// The fewest insertions between two sweeps of the entries whose key has
/// died; the interval is this or the entries the last sweep kept, whichever
/// is more. A resource guard, licensed like the other two: it bounds the
/// dead entries a table carries, and it never drops a live one.
const MEMO_SWEEP_EVERY: usize = 1 << 16;

#[derive(Debug)]
pub enum EvalError {
    InvalidInput {
        context: &'static str,
        detail: String,
    },
    ResourceLimit {
        resource: &'static str,
        limit: u64,
    },
    MissingValue {
        context: &'static str,
        index: usize,
        available: usize,
    },
    IntegerOutOfRange {
        context: &'static str,
        value: String,
    },
    UnknownOuterOpcode(BigUint),
    UnknownInnerOpcode(BigUint),
    HoleEncountered(&'static str),
    UnimplementedOpcode(BigUint),
    InternalInvariant(&'static str),
    /// D-034: a decoder met a pin whose interior is a redex, a spine whose
    /// head `head` has arity `arity` and is applied to `args >= arity`
    /// arguments. Evaluation cannot build one (`S0(0 i) = Ei; <i>`), so a
    /// decoder refuses it rather than store or hash it.
    RedexPin {
        head: &'static str,
        arity: u64,
        args: u64,
    },
    /// D-035: the seed writer met an application spine whose head is the
    /// pin `<1>` with three or more arguments. The seed format writes a law
    /// `{a n b}` as exactly the spine `(<1> n a b)`, and under D-001 the two
    /// are different values, so the spine has no seed of its own and saving
    /// it is refused rather than written as the law.
    PinOneSpine,
    /// A `Throw` no `Try` on this machine caught: the payload as its
    /// canonical seed, which loads back to the value (empty where the value
    /// has no seed), and its form, which spells none of it. Never an
    /// evaluator fault, so no `Try` mistakes one for it.
    Thrown { seed: Vec<u8>, form: String },
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::InvalidInput { context, detail } => write!(f, "{context}: {detail}"),
            EvalError::ResourceLimit { resource, limit } => {
                write!(f, "{resource} exceeded (limit={limit})")
            }
            EvalError::MissingValue {
                context,
                index,
                available,
            } => {
                write!(
                    f,
                    "{context}: value {index} missing (available={available})"
                )
            }
            EvalError::IntegerOutOfRange { context, value } => {
                write!(f, "{context}: integer {value} is out of range")
            }
            EvalError::UnknownOuterOpcode(o) => {
                write!(f, "S: unknown outer opcode {o}")
            }
            EvalError::UnknownInnerOpcode(i) => {
                write!(f, "S0: unknown inner opcode {i}")
            }
            EvalError::HoleEncountered(site) => write!(f, "{site}: hole encountered"),
            EvalError::UnimplementedOpcode(o) => {
                write!(f, "opcode {o} is not implemented and will not be guessed")
            }
            EvalError::InternalInvariant(detail) => write!(f, "internal invariant: {detail}"),
            EvalError::RedexPin { head, arity, args } => write!(
                f,
                "pin interior is a redex (D-034): {head} of arity {arity} applied to {args} argument(s)"
            ),
            EvalError::Thrown { form, .. } => write!(f, "thrown: {form}"),
            EvalError::PinOneSpine => write!(
                f,
                "a spine headed by the pin <1> with three or more arguments has no seed (D-035): \
                 its bytes would be the law it does not evaluate to"
            ),
        }
    }
}

pub type EvalResult = Result<V, EvalError>;

fn err<T>(msg: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::InvalidInput {
        context: "evaluator",
        detail: msg.into(),
    })
}

// Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
#[allow(clippy::unnecessary_lazy_evaluations)]
fn value_at<'a>(values: &'a [V], index: usize, context: &'static str) -> Result<&'a V, EvalError> {
    values.get(index).ok_or_else(|| EvalError::MissingValue {
        context,
        index,
        available: values.len(),
    })
}

/// Is `v` the nat `k`?
fn nat_is(v: &Val, k: u64) -> bool {
    matches!(v, Val::Nat(n) if n.small() == Some(k))
}
```

## Arity: the one question every application asks

Reduction is driven by a single predicate: *does this application
saturate its head?* A value's remaining arity is its head's base arity
minus the application layers already wrapped around it, floored at zero.
Base arities are few: a law declares its own; a pin of a known opcode
uses the opcode table; any other pin — including a pin of an unknown
opcode — counts as 1, which is why applying `P(42)` reduces (and then
errors inside `_bop`) rather than getting stuck. Bare nats have arity 0:
a nat at the head of a spine never executes, a fact op 66's name
dispatch below exists to route around.

When `sum` meets its list, `sum` is a pin of a one-argument law: base
arity 1, zero layers, so the question says execute.

<a name="chunk-arity"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#arity`</sub>

```rust {#arity}
/// `A<i> = 1` — every pin of a nat takes exactly one argument.
///
/// There is no opcode arity table under the spec, and the absence is the
/// point. The table this replaced gave `<1>` arity 3 and `<2>` arity 6,
/// which is what made them dispatchable as outer opcodes at all; `SPEC.txt`
/// defines only `S0`, whose single argument is the `(inner …)` spine.
/// Deleting the table is therefore not a simplification, it is the
/// mechanism (adjudications D-001, D-001b).
const PIN_OF_NAT_ARITY: u64 = 1;

/// A remaining arity before it is asked to be a nat. Almost every head
/// answers in a machine word; only a law declaring an arity beyond u64
/// carries a bignum, and then only after the subtraction that needs it.
pub(crate) enum Remaining {
    Small(u64),
    Big(BigUint),
}

/// Remaining arity of a PLAN value (`plan.py arity` / `bplan._barity`,
/// jetless). Iterative: each App layer decrements the head's arity, clamped
/// at zero — which composes to a saturating subtraction of the layer count.
/// The layer count rides a u64: every layer is a live App allocation, so a
/// spine deeper than a machine word cannot exist in memory.
fn remaining_arity(v: &Val) -> Remaining {
    let mut layers: u64 = 0;
    let mut cur = v;
    while let Val::App(f, _) = cur {
        layers += 1;
        cur = f;
    }
    remaining_over(cur, layers)
}

/// The remaining arity of `layers` applications over `head`, a value that
/// is not itself an application.
pub(crate) fn remaining_over(head: &Val, layers: u64) -> Remaining {
    let base: &BigUint = match head {
        Val::Pin { inner, .. } => match &**inner {
            Val::Law { arity: a, .. } => a,
            Val::Nat(n) => {
                let _ = n;
                return Remaining::Small(PIN_OF_NAT_ARITY.saturating_sub(layers));
            }
            _ => return Remaining::Small(1u64.saturating_sub(layers)),
        },
        // A hole is not applicable; `A` has no clause for it, because the
        // spec's holes never reach an application head.
        Val::Hol => return Remaining::Small(0),
        Val::Law { arity: a, .. } => a,
        Val::Nat(_) => return Remaining::Small(0),
        Val::App(..) => {
            // PANIC-JUSTIFIED: the preceding while loop terminates only on a non-App.
            return Remaining::Small(0);
        }
    };
    match u64::try_from(base) {
        Ok(small) => Remaining::Small(small.saturating_sub(layers)),
        // base > u64::MAX >= layers, so the subtraction cannot go negative.
        Err(_) => Remaining::Big(base - layers),
    }
}

pub fn arity(v: &Val) -> BigUint {
    match remaining_arity(v) {
        Remaining::Small(n) => BigUint::from(n),
        Remaining::Big(b) => b,
    }
}

impl Remaining {
    fn is_one(&self) -> bool {
        match self {
            Remaining::Small(n) => *n == 1,
            Remaining::Big(b) => *b == BigUint::from(1u32),
        }
    }
}
```

The question walks the spine down to its head, so it costs a step per
layer, and the Eval arm asks it once per layer of a spine it descends: a
head nested `n` deep paid `n²/2` node visits before the first step that
reduced anything. That is invisible at the depths programs build, and it
was the whole cost of a hostile one. A value nested a million deep in its
head is refused at `DEPTH_LIMIT`, but only after `10^5` walks of up to
`10^6` layers each: 175 s at 200,000 layers, 306 s at 400,000, unbounded
in the input where every other bound is linear (measured 2026-10-04, the
plan-VM hostile-limits unit). The step budget does not see it, because a
walk is not a step.

So a run remembers the long spines it walks. A spine of at least
`LONG_SPINE` layers has its layer count and head recorded for the nodes
the Eval arm met it at, and a later walk that reaches a recorded node
stops there and adds. Descending a spine one layer at a time then asks of
each node what the layer above already recorded, and building one up a
layer at a time (the Eval arm re-asking with a reduced head) meets the
node it built last one layer down. Every walk is linear in the layers it
has not seen. What the run counts does not change: no step, no memo
entry, no byte built, only the native time a question takes. A spine
shorter than `LONG_SPINE` is walked as before and nothing is recorded, so
a run over ordinary values pays one compare per walk. Measured after: the
200,000- and 400,000-layer refusals in 28 and 32 ms, and a law of arity
one under 99,000 arguments (down to the law, then back up a layer at a
time) in 0.22 s.

The record is a weak handle per node, like the memo table's, so it keeps
nothing alive, and an entry whose node has died is never read: its
allocation cannot be reused while the weak handle stands.

<a name="chunk-arity-spines"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#arity-spines`</sub>

```rust {#arity-spines}
/// The fewest layers a spine has before a run remembers it.
const LONG_SPINE: u64 = 32;

/// Long spines a run has walked: for each node the Eval arm met one at,
/// its layer count and its head.
#[derive(Default)]
struct SpineArities {
    known: std::collections::HashMap<*const Val, (std::rc::Weak<Val>, u64, V), PtrHash>,
}

impl SpineArities {
    /// `v`'s layers and head, when `v` is a node this run recorded.
    fn recorded(&self, v: &Val) -> Option<(u64, &V)> {
        let key = v as *const Val;
        let (held, layers, head) = self.known.get(&key)?;
        (held.strong_count() > 0 && std::rc::Weak::as_ptr(held) == key).then_some((*layers, head))
    }

    /// The layers over `v`'s head and the head, walking down until a
    /// recorded node answers for the rest.
    fn spine(&self, v: &V) -> (u64, V) {
        let mut layers: u64 = 0;
        let mut cur = v;
        loop {
            if !self.known.is_empty() {
                if let Some((more, head)) = self.recorded(cur) {
                    return (layers + more, head.clone());
                }
            }
            match &**cur {
                Val::App(f, _) => {
                    layers += 1;
                    cur = f;
                }
                _ => return (layers, cur.clone()),
            }
        }
    }

    /// Record `v` as `layers` over `head`, when that is a long spine.
    fn record(&mut self, v: &V, layers: u64, head: &V) {
        if layers >= LONG_SPINE {
            self.known.insert(Rc::as_ptr(v), (Rc::downgrade(v), layers, head.clone()));
        }
    }

    /// Whether `f`, the head of the application `v` (when there is one
    /// yet), takes exactly one more argument. A short spine is walked to
    /// its head and nothing is recorded; a long one is answered from, and
    /// adds to, the record.
    fn arity_is_one(&mut self, v: Option<&V>, f: &V) -> bool {
        if self.known.is_empty() {
            let mut layers: u64 = 0;
            let mut cur: &Val = f;
            while let Val::App(g, _) = cur {
                layers += 1;
                cur = g;
            }
            if layers < LONG_SPINE {
                return remaining_over(cur, layers).is_one();
            }
        }
        let (layers, head) = match v.and_then(|v| self.recorded(v)) {
            Some((above, head)) => (above - 1, head.clone()),
            None => self.spine(f),
        };
        self.record(f, layers, &head);
        if let Some(v) = v {
            self.record(v, layers + 1, &head);
        }
        remaining_over(&head, layers).is_one()
    }
}
```

### A pin's interior is never a redex

> **Adjudication D-034: ruled, accepted by the operator on 2026-10-03.**

The same question, asked of a pin's interior, decides which pins exist. A
**redex** is a spine whose head `h` carries `n` arguments with
`1 ≤ A(h) ≤ n`: an application the machine would execute on sight. A pin
whose interior is one has no rule. `SPEC.txt`'s `X` executes a pin only as
`X[<{a m b}>, e]` or `X[<o:@> x, e]`, and `S0(0 i) = Ei; <i>` evaluates the
interior before it wraps it, so evaluation never builds such a pin. Only a
decoder can, from bytes: a full dump's `["p", …]`, a table row, a seed's
pin constructor. Before D-034 the decoders admitted it and the machine
refused it later, at execution (`_bexec: bad pin content`), after the pin
had been stored, hashed into a snapshot and given an id.

So every decoder that builds a pin asks first, and refuses with
`EvalError::RedexPin`. An interior that is an application already in weak
head normal form stays admitted: a partial application (`A(h) > n`) or a
stuck head (a nat, `A = 0`). Evaluation produces those, and v41 to v44 hold
them. The check reads only the interior's own spine, never its arguments,
so a redex nested further in (v44's `<(0 BAD)>`) is admitted. That is the
depth `E` stops at (D-032), and the depth a pin's identity is taken at
(D-022). The interior is never reduced to make it admissible, because
reducing on load would give the bytes a different pin id from the one they
were saved under.

<a name="chunk-pin-interior-redex"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#pin-interior-redex`</sub>

```rust {#pin-interior-redex}
/// D-034: refuse a pin interior that is a redex, a spine whose head `h`
/// carries `n` arguments with `1 <= A(h) <= n`. An interior in weak head
/// normal form (a partial application, a stuck head, or no application at
/// all) is admitted, and so is a redex nested inside its arguments.
pub fn check_pin_interior(inner: &Val) -> Result<(), EvalError> {
    let mut args: u64 = 0;
    let mut head = inner;
    while let Val::App(f, _) = head {
        args += 1;
        head = f;
    }
    if args == 0 {
        return Ok(());
    }
    // `head` is not an application, so this is its base arity.
    let arity = match remaining_arity(head) {
        Remaining::Small(a) => a,
        // An arity past u64 exceeds any spine that fits in memory.
        Remaining::Big(_) => return Ok(()),
    };
    if arity == 0 || arity > args {
        return Ok(());
    }
    let head = match head {
        Val::Law { .. } => "a law",
        Val::Pin { inner, .. } => match &**inner {
            Val::Law { .. } => "a pinned law",
            Val::Nat(_) => "a pinned nat",
            Val::App(..) => "a pinned application",
            Val::Pin { .. } => "a pinned pin",
            Val::Hol => "a pinned hole",
        },
        // Arity 0 returned above; kept total rather than unreachable.
        Val::Nat(_) | Val::Hol | Val::App(..) => "a head",
    };
    Err(EvalError::RedexPin { head, arity, args })
}

/// The pin a decoder builds: `pin(inner)`, refused under D-034 when
/// `inner` is a redex. Every decoder that turns bytes into a pin calls
/// this, never `pin`.
pub fn decoded_pin(inner: V) -> EvalResult {
    check_pin_interior(&inner)?;
    Ok(pin(inner))
}
```

One small helper finishes the ground floor: spines flatten to head-first
lists for dispatch. (A law body's environment is built where a saturated
application is unwound, in the Exec arm below.)

<a name="chunk-spine-helpers"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#spine-helpers`</sub>

```rust {#spine-helpers}
/// Flatten an App spine into `[head, arg1, …, argN]`.
fn unapp(v: &V) -> Vec<V> {
    let mut out = Vec::new();
    let mut cur = v.clone();
    loop {
        match &*cur {
            Val::App(f, x) => {
                out.push(x.clone());
                cur = f.clone();
            }
            _ => {
                out.push(cur.clone());
                break;
            }
        }
    }
    out.reverse();
    out
}
```

## The defunctionalized call graph

Every recursive call in the Python original becomes data: a `Work` item
for each computation that has not started, a `K` frame for each return
point. The invariant that makes the loop reasoned-about rather than
mysterious: **each `Work` item eventually pushes exactly one value onto
the value stack**, and each `K` frame consumes the values its Python
counterpart's callees would have returned. Reading the two enums together
*is* reading bplan.py's call graph:

<a name="chunk-work-and-k"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#work-and-k`</sub>

```rust {#work-and-k}
/// Pending computations. Each `Work` item eventually pushes exactly one
/// value onto the value stack.
pub(crate) enum Work {
    /// `bevaluate`: full normal form of `v` at evaluator depth `depth`.
    Eval { v: V, depth: u64 },
    /// `_bapply`: execute when remaining arity is exactly 1, else App node.
    Apply { f: V, x: V },
    /// `_bexec`: run the saturated application `(f x)`.
    Exec { f: V, x: V },
    /// `_bjudge`: unwind let-bindings, then evaluate the body.
    Judge { n: usize, env: Rc<Vec<V>>, body: V },
    /// `_bkal`: evaluate a law body against an environment.
    Kal { n: usize, env: Rc<Vec<V>>, body: V },
    /// `_bmatch` (Elim): force the scrutinee, dispatch on constructor.
    BMatch(Box<Elim>),
    /// Pushed under a law body so the profiler learns when the law is
    /// done. Carries nothing and pushes no value — it is a bracket, not
    /// a computation, and it exists only under `observability`.
    #[cfg(feature = "observability")]
    LawExit,
    /// A continuation frame consuming value-stack results.
    K(K),
}

/// Defunctionalized continuations — one per recursive call site of the
/// Python original.
pub(crate) enum K {
    /// bevaluate App arm (unsaturated): pops x NF then f NF.
    AppDone { orig: V, depth: u64 },
    /// bevaluate App arm (saturated): pops the exec result, re-evaluates.
    EvalResult { depth: u64 },
    /// `<0>` core dispatch: pops the forced `(inner …)` spine.
    Op0,
    /// `S0(0 i) = Ei; <i>`: pops the forced `i`, pins it.
    CorePin,
    /// `S0(1 a m b) = Ea; J(Na+1)mb`: pops the forced arity nat.
    CoreLaw { m: V, b: V },
    /// op 66: pops the forced single argument, dispatches BPLAN.
    Op66,
    /// `nat_str_extract` step 1: pops forced parts[0].
    BplanName { parts: Vec<V> },
    /// `nat_str_extract` quoted form `A(N(0), nat)`: pops the forced nat.
    BplanNameQuoted { parts: Vec<V> },
    /// BPLAN prim eager-argument loop: pops one evaluated argument.
    Prim(Box<PrimFrame>),
    /// The jet seam's retry: pops the evaluated argument, puts it in the
    /// application, and runs the application again.
    JetRetry(Box<JetRetry>),
    /// `Force`'s deep walk: pops a value just brought to weak head and goes
    /// on normalizing what it holds.
    Deep(Box<DeepForce>),
    /// `Try`'s catch: pops the normal form `f x` came to and answers
    /// `(0 v)`. A `Throw` beneath it unwinds to it instead, cutting the
    /// value stack back to `height`, and it answers `(1 payload)`.
    Caught { height: usize },
    /// `Throw`'s unwinding: pops the payload, already normal, and throws it.
    Throw,
    /// bmatch: pops the forced scrutinee.
    BMatchScrut(Box<Elim>),
    /// Left-fold apply chain: pops f, applies it to args in order.
    ApplyNext { x: V, then: Option<V> },
    /// judge let-binding: pops the bound value, writes it into its
    /// pre-allocated hole slot, then continues with the next let or the body.
    JudgeLet(Box<JudgeLetFrame>),
    /// kal `(0 f x)` node: pops kx then kf, applies.
    KalApp,
    /// Records that `key` evaluates to the result now on the value stack,
    /// so a second reference to the same node costs a lookup (D-019).
    /// `at` is the step counter when this frame was pushed; the machine
    /// runs depth-first, so the steps between then and now are exactly
    /// what evaluating `key` cost.
    Memo { key: V, at: u64 },
    /// Adjacent `Memo` frames, which all wait for the same value, as one
    /// frame (`MemoRun`). Popped one key per step, as the frames it stands
    /// for would have been.
    Memos(Box<MemoRun>),
}
```

The loop pushes and pops these a few hundred million times on a self-host
compile, and every one is moved by value, so a frame's size is paid on every
step. An enum is as large as its largest variant: unboxed, the six operands
of `Elim` and the three vectors of a primitive's argument loop would make
every frame seventy-two bytes, most of them never read. Boxed, they cost one
allocation on the rare path, and a frame is thirty-two bytes.

<a name="chunk-wide-frames"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#wide-frames`</sub>

```rust {#wide-frames}
/// `Elim`'s six operands. Boxed, as are the other two wide frames below, so
/// that the rare wide frame does not set the size of every frame the loop
/// pushes and pops.
pub(crate) struct Elim {
    p: V,
    l: V,
    a: V,
    z: V,
    m: V,
    pub(crate) o: V,
}

impl Elim {
    /// A match's six operands `p l a z m o`, read from `args` in order.
    fn of(args: &[V], context: &'static str) -> Result<Box<Elim>, EvalError> {
        let at = |i| value_at(args, i, context).cloned();
        Ok(Box::new(Elim { p: at(0)?, l: at(1)?, a: at(2)?, z: at(3)?, m: at(4)?, o: at(5)? }))
    }
}

/// `Force`'s walk over a value, post-order, on the machine's own stack
/// (D-037). `todo` is what is left to do, last first; `done` holds the
/// normal forms built so far; `seen` answers a node met again with the
/// normal form it already has, so a shared subterm is normalized once.
#[derive(Default)]
pub(crate) struct DeepForce {
    todo: Vec<DeepStep>,
    done: Vec<V>,
    seen: std::collections::HashMap<*const Val, V, PtrHash>,
    /// Every node `seen` is keyed by, held so no address is reused under it.
    held: Vec<V>,
}

enum DeepStep {
    /// Bring this value to weak head, unless it is already answered for.
    Visit(V),
    /// The weak head of this value is on the value stack: take it apart.
    Arrived(V),
    /// Both halves of this application's weak head are done: put it together.
    App { asked: V, head: V },
    /// This pin's interior is done: pin it again.
    Pin { asked: V, head: V },
}

impl DeepForce {
    /// Remember `normal` as the normal form of `asked` and of its weak head.
    fn answer(&mut self, asked: V, head: V, normal: V) {
        for node in [asked, head] {
            self.seen.insert(Rc::as_ptr(&node), normal.clone());
            self.held.push(node);
        }
        self.done.push(normal);
    }
}

/// A named primitive's eager-argument loop: its name, its arguments, and
/// the normal forms of the ones evaluated so far.
pub(crate) struct PrimFrame {
    pub(crate) name: &'static str,
    args: Vec<V>,
    acc: Vec<V>,
}

/// A let spine being filled. `rest` holds the lets still to fill in reverse
/// source order, so the next one is its last element.
pub(crate) struct JudgeLetFrame {
    n: usize,
    env: Rc<Vec<V>>,
    slot: usize,
    rest: Vec<V>,
    body: V,
}
```

### A tail call waits in one frame

Evaluating an application pushes a `Memo` frame under the work that
computes its value, so that a second reference to the node costs a
lookup. When a law body returns an application for its caller to
evaluate — `loop (n - 1)` as the value of a match arm, which is how
every Gallowglass loop recurses — that application is evaluated in tail
position: `K::EvalResult` hands it straight back to `E`, and the `Memo`
frame of the call before is still on the stack, waiting for the same
value. Were each to keep a frame of its own, a loop would hold one per
iteration, and a count-down of 300,000 would exhaust `WORK_STACK_LIMIT`
with nothing else growing. A law applied directly — `f2`'s eliminator
arm calling `self` — never passes through `E` and needs none of this; a
law applied through the value its body returns does.

A frame pushed onto a `Memo` therefore joins it. Two adjacent `Memo`
frames receive one value, one after the other, so a run of them is one
frame holding its keys, innermost last. The run is popped one key per
machine step and pushed back until it is empty, so the steps, the memo
counters and every insertion are exactly those of the frames it stands
for; only the work stack's depth differs, and `WORK_STACK_LIMIT` is
engine policy, observable in whether a reduction completes and never in
what it computes.

That bounds the stack, not the memory: a million keys held in a vector
are a million keys. A run holds its keys **weakly**. A key nothing else
holds cannot be looked up again, so its insertion would be dead on
arrival; the pop still counts it (`memo_inserts` is in the segment's
row) and inserts nothing. And a key that is dead and was pushed at
least `MEMO_MIN_STEPS` ago is certain to be counted — its pop is later
still — so the run keeps only how many of those there are
(`Waiting::Settled`). A tidy that replaces them runs when the run has
doubled since the last one, so it is amortized, and a tail loop's frame
holds the keys of its live callers and at most `MEMO_MIN_STEPS` recent
ones. The tidy compacts the vector where it stands: the run keeps the
capacity it grew to, so the pushes after a tidy fill what the tidy freed
rather than growing a fresh, exactly-full vector — which, at a tail loop's
lengths, was a large reallocation per tidy and most of the allocator's
time on a self-host compile.

<a name="chunk-memo-run"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#memo-run`</sub>

```rust {#memo-run}
/// Keys waiting for one value, innermost last.
pub(crate) struct MemoRun {
    pub(crate) waiting: Vec<Waiting>,
    /// The length at which the next push tidies the run.
    tidy_at: usize,
}

pub(crate) enum Waiting {
    /// A key to remember when its turn comes, if anything still holds it.
    Key { key: std::rc::Weak<Val>, at: u64 },
    /// Keys nothing holds, each certain to be counted when popped.
    Settled(u64),
}

/// The smallest run length that tidies.
const MEMO_RUN_TIDY: usize = 64;

#[cfg(test)]
thread_local! {
    /// Off: every `Memo` keeps a frame of its own, as before runs, so a
    /// test can show a run changes nothing but the stack's depth.
    static MEMO_RUNS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Push the frame that remembers what `key` evaluates to. A `Memo` on top
/// of the stack is waiting for the same value, so the two share a frame.
fn push_memo(work: &mut Vec<Work>, key: V, at: u64) {
    #[cfg(test)]
    if !MEMO_RUNS.with(std::cell::Cell::get) {
        work.push(Work::K(K::Memo { key, at }));
        return;
    }
    // Under the profiler a law's bracket can sit on top of the frame this
    // would join, because a frame stays open while its law's result is
    // reduced (`open_law_frame`). The bracket is not a frame of the
    // machine's, so the frame under it is the one joined, exactly as in a
    // build without it: the stack less its brackets is the same stack.
    #[cfg(feature = "observability")]
    if matches!(work.last(), Some(Work::LawExit)) {
        let top = work.iter().rposition(|w| !matches!(w, Work::LawExit));
        if let Some(i) = top {
            match &mut work[i] {
                Work::K(K::Memos(run)) => {
                    run.push(&key, at);
                    return;
                }
                Work::K(K::Memo { key: outer, at: outer_at }) => {
                    let mut run = MemoRun {
                        waiting: vec![Waiting::Key { key: Rc::downgrade(outer), at: *outer_at }],
                        tidy_at: MEMO_RUN_TIDY,
                    };
                    run.push(&key, at);
                    work[i] = Work::K(K::Memos(Box::new(run)));
                    return;
                }
                _ => {}
            }
        }
        work.push(Work::K(K::Memo { key, at }));
        return;
    }
    match work.last_mut() {
        Some(Work::K(K::Memos(run))) => run.push(&key, at),
        Some(Work::K(K::Memo { .. })) => {
            let Some(Work::K(K::Memo { key: outer, at: outer_at })) = work.pop() else {
                unreachable!("the top of the stack was just a Memo")
            };
            let mut run = MemoRun {
                waiting: vec![Waiting::Key { key: Rc::downgrade(&outer), at: outer_at }],
                tidy_at: MEMO_RUN_TIDY,
            };
            run.push(&key, at);
            work.push(Work::K(K::Memos(Box::new(run))));
        }
        _ => work.push(Work::K(K::Memo { key, at })),
    }
}

impl MemoRun {
    fn push(&mut self, key: &V, now: u64) {
        if self.waiting.len() >= self.tidy_at {
            self.tidy(now);
            self.tidy_at = (2 * self.waiting.len()).max(MEMO_RUN_TIDY);
        }
        self.waiting.push(Waiting::Key { key: Rc::downgrade(key), at: now });
    }

    /// Settle every key nothing holds that was pushed `MEMO_MIN_STEPS` or
    /// more before `now`: it pops after `now`, so it will be counted.
    fn tidy(&mut self, now: u64) {
        let waiting = &mut self.waiting;
        let mut kept: usize = 0;
        for read in 0..waiting.len() {
            let entry = std::mem::replace(&mut waiting[read], Waiting::Settled(0));
            let settles = matches!(&entry, Waiting::Key { key, at }
                if key.strong_count() == 0 && now.saturating_sub(*at) >= MEMO_MIN_STEPS);
            let entry = if settles { Waiting::Settled(1) } else { entry };
            match (kept.checked_sub(1).map(|last| &mut waiting[last]), entry) {
                (Some(Waiting::Settled(n)), Waiting::Settled(m)) => *n += m,
                (_, entry) => {
                    waiting[kept] = entry;
                    kept += 1;
                }
            }
        }
        waiting.truncate(kept);
    }
}

/// Count one remembered normal form and keep it when its key is still
/// held; a sweep of the dead keys runs first when one is due.
fn remember(memo: &mut MemoTable, tally: &mut Tally, key: Option<&V>, result: &V) {
    // Counted, and only the dead go: see "What does it cost to let go?".
    tally.memo_inserts += 1;
    memo.inserted += 1;
    if memo.inserted >= SWEEP_EVERY.with(std::cell::Cell::get).max(memo.kept) {
        memo.kept = sweep_dead_keys(&mut memo.entries);
        memo.inserted = 0;
    }
    if let Some(key) = key {
        memo.entries.insert(Rc::as_ptr(key), (Rc::downgrade(key), result.clone()));
    }
}
```

These pin it: a run changes the stack's depth and nothing else — the
same steps and counters with runs on and off, a live key in a run still
answers the next force — and a tail loop through returned applications
runs past any stack bound.

<a name="chunk-memo-run-tests"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#memo-run-tests`</sub>

```rust {#memo-run-tests}
#[cfg(test)]
mod memo_runs {
    use super::*;

    /// `loop n = case n of 0 -> 0; k+1 -> loop k`, where the succ arm
    /// RETURNS the call for its caller to evaluate: the arm is a law whose
    /// body builds `(loop k)`, so each iteration goes through `E`.
    fn counter() -> V {
        let quote = |v: V| app(nat_u(0), v);
        let body_apply = |f: V, x: V| app(app(nat_u(0), f), x);
        // The succ arm, arity 2: its first argument is `loop`, its
        // second the predecessor. `(0 1 2)` builds `(loop k)`.
        let succ = pin(law(BigUint::from(2u32), nat_u(0), body_apply(nat_u(1), nat_u(2))));
        // `loop`, arity 1: `S0(2 0 0 0 0 (succ self) n)`.
        let spine = [quote(nat_u(2)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0))]
            .into_iter()
            .fold(None::<V>, |acc, part| Some(match acc {
                None => part,
                Some(f) => body_apply(f, part),
            }))
            .expect("parts");
        let spine = body_apply(body_apply(spine, body_apply(quote(succ), nat_u(0))), nat_u(1));
        pin(law(BigUint::from(1u32), nat_u(0), body_apply(quote(pin(nat_u(0))), spine)))
    }

    fn counted(runs: bool, v: &V) -> (EvalResult, SegmentCounts) {
        MEMO_RUNS.with(|on| on.set(runs));
        let segment = Segment::open();
        let out = force(v.clone());
        let report = segment.finish("done").expect("a segment reports");
        MEMO_RUNS.with(|on| on.set(true));
        (out, report.counts)
    }

    fn same_counts(a: &SegmentCounts, b: &SegmentCounts) {
        assert_eq!(
            (a.steps, a.law_calls, a.memo_hits, a.memo_misses, a.memo_inserts),
            (b.steps, b.law_calls, b.memo_hits, b.memo_misses, b.memo_inserts),
        );
    }

    #[test]
    fn a_run_changes_nothing_but_the_stack() {
        clear_jets();
        let v = app(counter(), nat_u(200_000));
        let (with_runs, on) = counted(true, &v);
        let (without, off) = counted(false, &v);
        assert!(val_eq(&with_runs.expect("runs complete"), &nat_u(0)));
        assert!(val_eq(&without.expect("under the stack bound"), &nat_u(0)));
        same_counts(&on, &off);
        assert!(on.memo_inserts >= 200_000, "every iteration is remembered: {}", on.memo_inserts);
    }

    #[test]
    fn a_live_key_in_a_run_answers_the_next_force() {
        clear_jets();
        let v = app(counter(), nat_u(1_000));
        let segment = Segment::open();
        force(v.clone()).expect("forces");
        let first = segment_steps();
        force(v.clone()).expect("forces again");
        let again = segment_steps() - first;
        drop(segment);
        assert!(again <= 2, "the second force is one lookup, took {again} steps");
    }

    #[test]
    fn a_tail_loop_through_returned_calls_is_unbounded() {
        clear_jets();
        let n = 10_000_000u64;
        assert!(n as usize > 2 * WORK_STACK_LIMIT);
        let out = force(app(counter(), nat_u(n))).expect("a tail loop takes no stack");
        assert!(val_eq(&out, &nat_u(0)));
        // The discriminator: a frame per `Memo` refuses the same loop.
        MEMO_RUNS.with(|on| on.set(false));
        let refused = force(app(counter(), nat_u(n)));
        MEMO_RUNS.with(|on| on.set(true));
        assert!(
            matches!(refused, Err(EvalError::ResourceLimit { resource: "evaluator work stack", .. })),
            "a frame per Memo exhausts the stack: {refused:?}"
        );
    }

    #[test]
    fn a_non_tail_recursion_still_refuses_at_the_bound() {
        clear_jets();
        // `sum n = case n of 0 -> 0; k+1 -> Inc (sum k)`: the `Inc` waits
        // for the recursive call, so every level holds a frame.
        let quote = |v: V| app(nat_u(0), v);
        let body_apply = |f: V, x: V| app(app(nat_u(0), f), x);
        let inc = |x: V| body_apply(quote(pin(nat_u(66))), body_apply(quote(nat_u(0x636e49)), x));
        let succ = pin(law(BigUint::from(2u32), nat_u(0), inc(body_apply(nat_u(1), nat_u(2)))));
        let spine = [quote(nat_u(2)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0))]
            .into_iter()
            .fold(None::<V>, |acc, part| Some(match acc {
                None => part,
                Some(f) => body_apply(f, part),
            }))
            .expect("parts");
        let spine = body_apply(body_apply(spine, body_apply(quote(succ), nat_u(0))), nat_u(1));
        let sum = pin(law(BigUint::from(1u32), nat_u(0), body_apply(quote(pin(nat_u(0))), spine)));
        assert!(val_eq(&force(app(sum.clone(), nat_u(1_000))).expect("shallow"), &nat_u(1_000)));
        match force(app(sum, nat_u(10_000_000))) {
            Err(EvalError::ResourceLimit { resource, .. }) => {
                assert!(resource.contains("stack") || resource.contains("depth"), "{resource}")
            }
            other => panic!("expected a resource refusal, got {other:?}"),
        }
    }
}
```

## Sharing outlives the run that discovered it

`SPEC.txt` reduces by in-place graph mutation (`o#x`): reducing a node
updates it, so every reference sees the result. This machine returns new
values instead, so a redex reachable from k places was reduced k TIMES —
measured exactly, 2 references giving 2 evaluations and 3 giving 3, and
under recursion that compounds to k^depth. Lexing 19 bytes cost ~7x per
token and never finished. The memo is what stands in for the mutation.

**The memo used to live for one `run_machine` call, and that is one call
short of where sharing is lost.** A host does not ask for a whole answer
in one force. It walks the result: force this node, take the constructor
apart, force each argument, walk on — and every one of those forces is
its own `bevaluate`, its own machine, its own table. Reducing a real
cell's read verb (sci's record, 119 rows) made **14,492** separate calls
and spent **154.7M** machine steps; the same reduction with the sharing
kept across those calls spends **67.0M**. Fifty-seven percent of the work
was re-forcing thunks a previous call had already forced, and no host
could have avoided it, because the boundary the table was scoped to is
not the boundary the host walks.

So the table belongs to the evaluator rather than to one of its runs — for
exactly one segment, as the last question below settles — and that turns
it from a per-run scratchpad into a cache with the two questions a cache
has to answer.

**What may it keep alive?** Nothing. The key is a raw pointer, so
something has to stop the node dying and a different value landing at the
same address — but an owning clone would also pin every reduced
expression for as long as the process ran, and expressions are the bulk
of what reduction allocates (12.5M application nodes for that one
record). The handle is therefore **weak**: a hit checks that the node is
still alive and still the same node, and a dead entry is evicted where it
is found. Holding a `Weak` makes the wrong answer structurally
unreachable — an address reused by a different value cannot upgrade to
the node that was cached — which is what the owning clone bought, without
the retention. Measured on the sci record, weak keys are the difference
between 1.0 GB resident and 95 MB.

**What is worth keeping?** Only what was expensive. The overwhelming
majority of evaluated nodes reduce in a step or two, and remembering
those costs a hash insert to save a hash lookup. `K::Memo` carries the
step counter from when it was pushed; the machine is depth-first, so the
steps between then and now are exactly what the node cost, and anything
under `MEMO_MIN_STEPS` is dropped on the floor. That one test takes the
sci record's cache from ~3M entries to ~480k and the reduction is no
slower for it.

Both answers are engine policy, which is the register the ADR puts them
in: "fuel and heap bounds are engine policy, observable in whether a
reduction completes, never in what it computes". Nothing here is
observable in an answer. It is sound for the same reason the table was
always sound — PLAN reduction is pure, there are no effects at the core
and RPLAN refuses (D-018), so a node's normal form does not depend on
when it is asked for. `depth` is deliberately not part of the key: it
bounds nesting, it does not change the answer.

**What does it cost to ask?** A third question the cache did not used to
answer. Its keys are heap addresses this process produced — never input
anyone chose — so `RandomState`'s SipHash is buying resistance to an
attack that cannot be mounted here, and a profile of a jetless kernel
compile put about a fifth of the run in the memo's hashing, inserting and
sweeping. Replacing it returns about 3% of the wall clock, not a fifth:
a hasher's share of a profile is not the saving from a cheaper hasher,
and most of that fifth is the table doing table work. The replacement is
one multiply-xor round per word with a SplitMix64 finalizer. The
finalizer is the part that
earns its keep: hashbrown picks the bucket from the LOW bits, and a bare
fx round leaves those carrying only the low bits of an address whose
bottom three are always zero, which is a quarter of the table doing all
the work.

<a name="chunk-memo-hasher"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#memo-hasher`</sub>

```rust {#memo-hasher}
pub(crate) type PtrHash = std::hash::BuildHasherDefault<PtrHasher>;

#[derive(Default)]
pub struct PtrHasher(u64);

impl std::hash::Hasher for PtrHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }

    fn finish(&self) -> u64 {
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}
```

<a name="chunk-memo-cache"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#memo-cache`</sub>

```rust {#memo-cache}
thread_local! {
    /// The open segment's sharing cache, keyed by node identity (D-019).
    /// Thread-local rather than per-run because the sharing a host needs
    /// spans the many forces it makes while walking one answer; scoped to
    /// the segment by [`Segment`], which sets it aside and restores it.
    static MEMO: std::cell::RefCell<MemoTable> =
        std::cell::RefCell::new(MemoTable::default());
    /// Insertions between sweeps on this thread: `MEMO_SWEEP_EVERY` unless a
    /// test lowered it ([`set_memo_sweep_interval`]).
    static SWEEP_EVERY: std::cell::Cell<usize> = const { std::cell::Cell::new(MEMO_SWEEP_EVERY) };
    /// Whether the innermost open scope is a segment, whose steps are
    /// charged, rather than a load or no scope at all.
    static CHARGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What runs charged to segments on this thread have counted, ever:
    /// totals that only rise, read as differences.
    static CHARGED: std::cell::Cell<SegmentCounts> = const { std::cell::Cell::new(SegmentCounts::ZERO) };
}

/// Lower this thread's sweep interval. A test knob, not a tuning surface: the
/// guard it exercises — a sweep never drops a live entry — has to hold at any
/// interval, and a test can only put a table past a small one.
#[doc(hidden)]
pub fn set_memo_sweep_interval(insertions: usize) {
    SWEEP_EVERY.with(|every| every.set(insertions.max(1)));
}
```

**What does it cost to let go?** A table has to let entries go once their
keys die, or it carries every dead node's normal form. The sweep that does
it runs after as many insertions as the last sweep kept entries, and
never fewer than `MEMO_SWEEP_EVERY` (2^16), and removes only the entries
whose key has died (`sweep_dead_keys`, kept with the jet seam's
weak-head cache, which sweeps with it). That is all it can safely remove:
a weak handle keeps its key's *allocation*, so no address is reused while
its entry lives, and a lookup can only arrive at an entry through a live
node — a dead key's entry is one no lookup can reach, and a live key's
entry is sharing the reduction may still need.

The rule it replaced triggered on the table's *size*: at 2^21 entries,
sweep the dead; still at 2^21, start over. That was the one case where the
table could cost more than it saved, and a compile found it. A table whose
live entries sit just under the bound is swept again after the few
insertions that refill it, so each insertion pays for scanning two million
entries; once the live entries cross it, the table empties and the
reduction re-forces everything it had shared. The triage fold (113 KB of
Gallowglass, compiled jetted by the cog cache's warm step) grows its live
entries steadily — 0.47 M after one minute, 1.74 M after twenty-two — and
spent four hours at full CPU, 11% of it in the sweep, before it was
killed. Rerun under the old rule it crossed 2^21 live entries after
twenty-five minutes, swept 2,500 times in the next three and a half, and
then emptied the table. Under the counted sweep it compiles: 80.4 G steps,
187 M jet fires, 789 sweeps, 47 minutes on a loaded box. Scaled down to
where it can be watched — the bound lowered to 2^17, so `expression.gls`'s
live entries pass it — the old rule swept 356,000 times and scanned 48.8 G
entries in 90 s without finishing a compile that takes 28 s; the counted
sweep compiled it in 31 s and the same 959.8 M steps. Where the old rule
never degenerated nothing changes: the vector corpus and the `jets.md`
cogs take the same steps under either. Counting insertions makes the cost
amortized, one scan per `MEMO_SWEEP_EVERY` insertions and never one per
insertion, and dropping only the dead means a live entry survives any
number of sweeps — the property the test below pins, with the interval
lowered so a thousand entries cross it rather than two million.

A fixed count of 2^21 had the opposite fault: a table with few live
entries carried up to two million dead normal forms between sweeps. The
self-hosted compiler met it once its lexer packed bytes with `add` rather
than a bit-by-bit `bit_or`: fewer insertions, so fewer sweeps, and a 34 KB
module's compile peaked at 3.5 GB where it had peaked at 0.76 GB (and a
compiler generation at 98 GB where it had at 42 GB). Scaling the interval
with the entries the last sweep kept bounds the dead to the larger of
2^16 and the live entries, and a sweep's scan is still paid for by at
least as many insertions as the entries it scans past: that module now
peaks at 0.58 GB. A sweep drops only entries no lookup can reach, so the
interval never changes a reduction's steps.

<a name="chunk-memo-sweep-test"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#memo-sweep-test`</sub>

```rust {#memo-sweep-test}
#[cfg(test)]
mod sweep {
    use super::*;
    use num_bigint::BigUint;

    /// `nat_byte_len`, pinned, from the tracked compiler seed.
    fn byte_len() -> V {
        let path = crate::selfhost::source_root()
            .join("third-party/gallowglass/compiler/dist/Compiler.plan");
        let env = crate::assembler::load_module(&std::fs::read_to_string(path).expect("seed"))
            .expect("loads");
        pin(env.get("Compiler_nat_byte_len").expect("bound").clone())
    }

    /// `nat_byte_len` of a distinct 160-bit natural, unevaluated: hundreds
    /// of steps, so the table remembers it.
    fn probe(len: &V, i: u32) -> V {
        app(len.clone(), nat_big((BigUint::from(1u32) << 160u32) + BigUint::from(i)))
    }

    fn remembered(v: &V) -> bool {
        MEMO.with(|m| m.borrow().entries.contains_key(&Rc::as_ptr(v)))
    }

    /// The degenerate case of the size-triggered rule, pinned: live entries
    /// far past the interval. A sweep never drops a live entry, and it does
    /// let the dead go.
    #[test]
    fn a_sweep_never_drops_a_live_entry() {
        clear_jets();
        set_memo_sweep_interval(64);
        let len = byte_len();
        let live: Vec<V> = (0..1000).map(|i| probe(&len, i)).collect();
        for v in &live {
            force(v.clone()).expect("forces");
        }
        let kept = live.iter().filter(|v| remembered(v)).count();
        // Five thousand more, each dropped as soon as it is forced.
        for i in 1000..6000 {
            force(probe(&len, i)).expect("forces");
        }
        let (after, dead) = (
            live.iter().filter(|v| remembered(v)).count(),
            MEMO.with(|m| {
                m.borrow().entries.values().filter(|(held, _)| held.strong_count() == 0).count()
            }),
        );
        set_memo_sweep_interval(MEMO_SWEEP_EVERY);
        assert_eq!(kept, 1000, "every live entry survives the sweeps it crossed");
        assert_eq!(after, 1000, "and every sweep after");
        assert!(dead < 1000, "a sweep lets the dead go: {dead} of 5,000 left");
    }

    /// A table with few live entries sweeps at the floor, not at a fixed
    /// count: the dead it carries stay near the interval (those inserted
    /// since the last sweep, and those it kept that died after it).
    #[test]
    fn a_small_table_carries_few_dead() {
        clear_jets();
        MEMO.with(|m| *m.borrow_mut() = MemoTable::default());
        set_memo_sweep_interval(64);
        let len = byte_len();
        for i in 0..5000 {
            force(probe(&len, i)).expect("forces");
        }
        let dead = MEMO.with(|m| {
            m.borrow().entries.values().filter(|(held, _)| held.strong_count() == 0).count()
        });
        set_memo_sweep_interval(MEMO_SWEEP_EVERY);
        assert!(dead < 128, "the dead stay near the floor: {dead} of 5,000 left");
    }
}
```

**How long may it live?** One segment. `graded-introspection` §4 makes a
step an address — `(journal, input_seq, step)` — and an address is worth
having only if re-executing the segment lands on the same step. The ADR's
engine policy says so plainly: under a fixed build, jet registry and jet
mode, a reduction segment takes the same steps every time it runs. A
thread-local table that simply outlived its runs broke that. It carried
what one dispatch forced into the next dispatch on the same thread, so a
record the triage cell read cost less when another had been read first,
and a dispatch re-executed from its journaled input — on a fresh thread,
holding nothing — would count different steps from the run that recorded
it.

A **segment** runs between two consecutive capture points: points the
recording can reconstruct without re-running anything earlier. A cell
dispatch's segment runs from its input to `Done`. The effects it performs
are journaled inside it and do not end it, because the continuation a
fold hands the host at each `Request` is not captured — replay re-derives
it by re-running the dispatch from its input with the recorded replies —
so a resume is not a point anything could re-execute from. A cog's
suspension, by contrast, *is* captured, as a value, so a cog's segment
runs from one suspension to the next: one `vm_server` request. Either way
the segment includes the host's reading of what came back, because the
walk that reads an answer is where the 57% lived.

The machine cannot see those boundaries; only a host can, so a host says
where they are. `Segment::open()` sets aside the tables the thread's
reductions share and starts from none; dropping the guard discards what
the segment built and puts back what it set aside. It is a guard rather
than a pair of calls because a dispatch that is refused or fails part-way
leaves through `?`, and a segment that outlived its return would be the
leak this exists to close. Three hosts open them: `vm_server` around each
request, cell dispatch around each dispatch and each shared-program run
inside one, and `law_profile` around the compile it measures. A segment
opened inside another is its own: it starts from nothing and gives
nothing back.

A load gets a scope of its own. A host that keeps an evaluated seed for
identical bytes — cell dispatch keeps eight per thread — hands one value to
many segments, and the ADR calls keeping it a load cache and allows it,
provided nothing a reduction leaves stays in it past the segment.
`Segment::loading()` keeps a load's sharing apart exactly as a segment's
is kept, and charges its steps to no segment: the first dispatch on a
thread loads, the next is handed the load, and both must cost the same.

One table a scope does not set aside: the jet seam's weak-head cache
(`WeakHeads`, "A cell a jet reads is evaluated by the running machine").
A closing scope lets go of its entries whose cell died. A cell that
outlives the segment keeps its weak head into the next segment, so a jet
that forces that cell there takes fewer steps than it did cold.

A host that opens nothing — a widget forcing a value to draw it, a test —
keeps the thread's table as it always had, and nothing it leaves there
reaches a segment, because opening one sets that table aside.
`segment_steps()` counts what segments were charged on the thread, only
ever rising and read as a difference; it is what the step coordinate of an
execution position counts, and what the tests in `tests/segment_cost.rs`
pin — the same segment cold and after arbitrary history, a load against
the segment around it, the jet seam against the machine.

None of this changes a step where a host already worked in whole
segments. On the three cogs `jets.md` tabulates — a release build with
`observability`, steps counted by the law profile — each compile, jetless
and jetted, takes exactly the steps it took under the thread-wide table:
a compile is one segment, and nothing the compiler seed's load had left in
the old table was ever shared into it. The triage corpus proof
(`the_shipped_roster_routes_the_held_out_corpus`, 282 held-out records)
routes every record identically and costs nothing more: 6.86 T
instructions against 6.93 T for the thread-wide table, 2,352 s against
2,559 s, run side by side from one build. Opening a segment per `vm_server`
request on top changes neither. What the table carried from one dispatch
into the next was worth under one percent.

The boundary is where it is on evidence, too. A segment that ended at
every effect — the reading the ADR first gave "up to its next `Pending`" —
costs the same corpus 2.16x the instructions, because a triage turn
performs an effect per record and its fold's state is forced afresh after
each; and it buys nothing, since no recording can re-execute from a point
it never captured.

<a name="chunk-segment"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#segment`</sub>

```rust {#segment}
/// An open reduction segment, or the scope a capture is loaded in, on this
/// thread. Opening one sets aside the tables reductions share, all but the
/// weak heads, and starts from none; dropping it discards what it built,
/// puts back the rest and sweeps dead weak heads. Innermost drops first.
#[must_use = "the scope closes when this guard drops"]
pub struct Segment {
    /// What the thread held when this scope opened. `None` when it could
    /// not open — asked for from inside a running reduction — and is inert.
    outer: Option<SetAside>,
    /// What a segment reports when it closes; a load reports nothing.
    opened: Option<Box<Opened>>,
    /// A scope belongs to the thread whose tables it holds.
    _thread: std::marker::PhantomData<*const ()>,
}

struct SetAside {
    memo: MemoTable,
    charging: bool,
    /// The enclosing scope's trace rows, which this one starts from zero.
    trace_rows: u64,
    label: Option<Rc<SegmentLabel>>,
}

impl Segment {
    /// Open a reduction segment: from one capture point to the next — a cell
    /// dispatch from its input to `Done`, a cog from one suspension to the
    /// next — and the host's reading of what came back. Its steps are
    /// charged ([`segment_steps`]).
    pub fn open() -> Segment {
        Segment::open_as(SegmentLabel::default())
    }

    /// Open a segment and say where it sits: the host, and the journal
    /// position and seed where the host has them. The label is the half of
    /// the `vm_segment` row the machine cannot see.
    pub fn open_as(label: SegmentLabel) -> Segment {
        let label = Rc::new(label);
        let mut segment = Segment::begin(true, Some(label.clone()));
        if segment.outer.is_some() {
            JET_MODE_ARMED.with(|armed| armed.set(JET_MODE.with(std::cell::Cell::get)));
            segment.opened = Some(Box::new(Opened {
                label,
                at: CHARGED.with(std::cell::Cell::get),
                traces_at: TRACES.with(std::cell::Cell::get),
                started: std::time::Instant::now(),
                outcome: "unwound",
            }));
        }
        segment
    }

    /// Open the scope a host loads a capture in — decoding and forcing a
    /// seed it will hand to many segments. Its sharing is kept apart like a
    /// segment's; its steps are charged to no segment, because a load
    /// cache may skip it and the segments after must cost the same.
    pub fn loading() -> Segment {
        Segment::begin(false, None)
    }

    fn begin(charging: bool, label: Option<Rc<SegmentLabel>>) -> Segment {
        let outer = MEMO.with(|memo| {
            let mut memo = memo.try_borrow_mut().ok()?;
            Some(SetAside {
                memo: std::mem::take(&mut *memo),
                charging: CHARGING.with(|c| c.replace(charging)),
                trace_rows: TRACE_ROWS.with(|rows| rows.replace(0)),
                label: OPEN_LABEL.with(|open| match label {
                    Some(label) => open.replace(Some(label)),
                    None => open.borrow().clone(),
                }),
            })
        });
        Segment { outer, opened: None, _thread: std::marker::PhantomData }
    }

    /// Say how the segment ended, for the row it writes when it closes. A
    /// segment dropped without one — left through `?` — reports `unwound`.
    pub fn set_outcome(&mut self, outcome: &'static str) {
        if let Some(opened) = self.opened.as_mut() {
            opened.outcome = outcome;
        }
    }

    /// Close the segment now and hand back what it reports: its counts, the
    /// machine configuration they hold under, how long it took. `None` for
    /// a load, and for a segment that could not open.
    pub fn finish(mut self, outcome: &'static str) -> Option<SegmentReport> {
        self.set_outcome(outcome);
        self.close()
    }

    /// Put back what this scope set aside, dropping what it built after
    /// the tables are released, then let go of the weak heads whose cell
    /// died, and leave the guard inert. A segment reports on its way out.
    fn close(&mut self) -> Option<SegmentReport> {
        let outer = self.outer.take()?;
        let report = self.opened.take().map(|opened| opened.report());
        let built = MEMO.with(|memo| {
            let mut memo = memo.try_borrow_mut().ok()?;
            CHARGING.with(|c| c.set(outer.charging));
            Some(std::mem::replace(&mut *memo, outer.memo))
        });
        TRACE_ROWS.with(|rows| rows.set(outer.trace_rows));
        OPEN_LABEL.with(|open| open.replace(outer.label));
        drop(built);
        sweep_weak_heads();
        #[cfg(feature = "timeline")]
        if let Some(report) = &report {
            emit_segment(report);
        }
        report
    }
}

impl Drop for Segment {
    fn drop(&mut self) {
        self.close();
    }
}

/// Machine steps charged to segments on this thread since it started. The
/// difference across a segment is what it and any segment nested in it
/// cost. Charged nothing: runs outside every segment, loads, and a canary's
/// reference run, whose steps are the jet's interior. A jet's argument
/// normalization is charged with the run that met the call.
pub fn segment_steps() -> u64 {
    CHARGED.with(std::cell::Cell::get).steps
}
```

### What a segment reports

A step count is worth recording only with the segment it belongs to and the
machine that took it. `graded-introspection` §1 gives the Emitted grade to
exactly that: at every segment close, one typed `vm_segment` row on the
timeline, carrying the segment's totals and nothing finer. Anything finer is
Detail, and Detail is re-derived by re-running the segment (§5), which the
determinism above makes exact. So the row is where the always-on cost stops,
and the question for everything on it is whether the machine can count it
for the price of an increment.

Most of it can, because the machine already passes one thing to every arm of
the loop: the counter it charges steps to. That counter is now a small
struct, a **tally**, and each count is a plain increment where the thing
already happens — a memo hit where the table answers, a miss where it does
not, an insert where `K::Memo` remembers, a law call where a body is entered,
a jet fire where the seam hands back a value. None of them is on the step
itself: the step counter was already there. A charged run folds its tally
into the thread's totals when it returns, as the step counter always did. A
nested run's tally is thrown away except for its steps. The jet seam's
argument runs add theirs to the run that met the call, so they are in
`steps` (§ "Every run has a step budget"); a canary's reference run counts
its steps apart, as the jet's **interior**, because they re-reduce what the
jet already answered and are real work nobody else reports.

<a name="chunk-segment-counts"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#segment-counts`</sub>

```rust {#segment-counts}
/// What a segment's reduction did, counted: the same numbers every time
/// the segment runs under one machine configuration (`graded-introspection`
/// §4). Each is a plain increment on the machine's own tally.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentCounts {
    /// Machine steps: the step coordinate of an execution position.
    pub steps: u64,
    /// Saturated law applications whose body the machine built.
    pub law_calls: u64,
    /// Jets that fired. A fire is one step, and the steps the seam took
    /// normalizing a jetted call's arguments, fired or declined, are in
    /// `steps` too.
    pub jet_fires: u64,
    /// Applications the sharing table answered, and those it did not.
    pub memo_hits: u64,
    pub memo_misses: u64,
    /// Normal forms the table kept: misses that cost `MEMO_MIN_STEPS` or more.
    pub memo_inserts: u64,
    /// Steps a canary's reference runs took on the segment's behalf, which
    /// `steps` excludes. A jet's argument normalization is not interior:
    /// its steps are the enclosing run's, in `steps`.
    pub interior_steps: u64,
    /// `Trace` calls reduced while the segment was open.
    pub traces: u64,
}

/// A run's own counts, before they are charged anywhere.
type Tally = SegmentCounts;

impl SegmentCounts {
    pub const ZERO: SegmentCounts = SegmentCounts {
        steps: 0,
        law_calls: 0,
        jet_fires: 0,
        memo_hits: 0,
        memo_misses: 0,
        memo_inserts: 0,
        interior_steps: 0,
        traces: 0,
    };

    /// What was counted since `earlier`, a snapshot of the same totals.
    fn since(self, earlier: &SegmentCounts) -> SegmentCounts {
        SegmentCounts {
            steps: self.steps.saturating_sub(earlier.steps),
            law_calls: self.law_calls.saturating_sub(earlier.law_calls),
            jet_fires: self.jet_fires.saturating_sub(earlier.jet_fires),
            memo_hits: self.memo_hits.saturating_sub(earlier.memo_hits),
            memo_misses: self.memo_misses.saturating_sub(earlier.memo_misses),
            memo_inserts: self.memo_inserts.saturating_sub(earlier.memo_inserts),
            interior_steps: self.interior_steps.saturating_sub(earlier.interior_steps),
            traces: self.traces.saturating_sub(earlier.traces),
        }
    }
}

/// Fold a charged run's tally into the thread's totals.
fn charge(run: &Tally) {
    CHARGED.with(|charged| {
        let mut c = charged.get();
        c.steps = c.steps.saturating_add(run.steps);
        c.law_calls = c.law_calls.saturating_add(run.law_calls);
        c.jet_fires = c.jet_fires.saturating_add(run.jet_fires);
        c.memo_hits = c.memo_hits.saturating_add(run.memo_hits);
        c.memo_misses = c.memo_misses.saturating_add(run.memo_misses);
        c.memo_inserts = c.memo_inserts.saturating_add(run.memo_inserts);
        charged.set(c);
    });
}

/// Count a nested run's steps as the interior of the segment it ran in.
fn charge_interior(steps: u64) {
    if CHARGING.with(std::cell::Cell::get) {
        CHARGED.with(|charged| {
            let mut c = charged.get();
            c.interior_steps = c.interior_steps.saturating_add(steps);
            charged.set(c);
        });
    }
}
```

Four counts are left off, and one of them was built and measured first.
**Stack high-water marks** are the one count that has to look at every step:
a stack is deepest at some step, and only a compare on each one finds it. On
the world `Fold` compile below, two compares per step against the tally cost
1.7% of the instructions, and the same two against locals the loop keeps in
registers cost 2.2%, because the loop has no registers to spare. Everything
else here measures as nothing (below), and a high-water mark answers a
question about one segment, so it is Detail's: a re-execution with the compare
compiled in answers it exactly. **Steps by kind** would index an array by the
work item's discriminant on every step, a second counter on the same path,
for a breakdown re-execution gives exactly too. **Bignum limb operations**
would have to be counted inside `num-bigint`, or at every arithmetic call that
leaves the word path, and a limb count answers a question about one law's
arithmetic. **Allocations and frees** are the expensive one: the allocator is
called wherever the machine builds a node, and the free path is the one
"Freeing a deep value" keeps to a handful of reference-count reads, so a
counter there is a cost on the hottest code the machine has. The benchmark
driver counts them with a counting global allocator in its own binary
(`self-host.md`, "Benchmarks"), and no production build carries one.

What the machine cannot see, a host says. The segment's **label** names the
host that drew the boundary and, where the host has them, the journal and
the entry that opened the segment — `(journal, seq)`, the execution position
of §4 — and the seed the segment runs. The **machine configuration** is the
machine's to say: its build, which is the evaluator-source digest the cog
cache already keys on (`self-host.md`, "One cache, wherever we compile"), the
identity of the jet registry, and the jet mode — the one the segment's jets
could fire under, since a host may arm jets only around the reduction and
switch them off again before the segment closes. A segment dropped without an
outcome left through an error path, and says so: `unwound`.

<a name="chunk-segment-report"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#segment-report`</sub>

```rust {#segment-report}
/// Who opened a segment and what it runs: the half of a `vm_segment` row
/// only a host knows.
#[derive(Clone, Debug)]
pub struct SegmentLabel {
    /// The host that drew the boundary: `cell_dispatch`, `vm_server`, …
    pub host: &'static str,
    /// The journal, and the entry that opened the segment, where the host
    /// keeps one.
    pub journal: Option<String>,
    pub seq: Option<u64>,
    /// The identity of the program the segment runs, as the host holds it.
    pub seed: Option<String>,
    /// What the program was asked to do, in the host's own words: a cell's
    /// entry (`list_intents`), a verb. It is what says why the steps were
    /// spent, which the journal and the program's identity do not.
    pub op: Option<String>,
    /// The benchmark case this segment measures, for a benchmark driver.
    pub bench: Option<String>,
}

impl Default for SegmentLabel {
    fn default() -> SegmentLabel {
        SegmentLabel { host: "unnamed", journal: None, seq: None, seed: None, op: None, bench: None }
    }
}

/// The configuration a count holds under (`graded-introspection` §4): the
/// build, the jet registry and the jet mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineConfiguration {
    /// The evaluator-source digest (`selfhost::evaluator_build`).
    pub build: &'static str,
    /// BLAKE3 over the registered jets' pin ids, in order.
    pub jet_registry: String,
    pub jets: usize,
    pub jet_mode: JetMode,
}

/// This thread's machine configuration: the build, the registry now, and
/// the jet mode the innermost segment reduced under.
pub fn machine_configuration() -> MachineConfiguration {
    let (jet_registry, jets) = jet_registry_id();
    MachineConfiguration {
        build: crate::selfhost::evaluator_build(),
        jet_registry,
        jets,
        jet_mode: JET_MODE_ARMED.with(std::cell::Cell::get),
    }
}

/// A closed segment: the row it wrote, as a value.
#[derive(Clone, Debug)]
pub struct SegmentReport {
    pub label: Rc<SegmentLabel>,
    pub configuration: MachineConfiguration,
    pub counts: SegmentCounts,
    /// `vm_trace` rows the segment wrote, at most `TRACE_ROWS_PER_SEGMENT`.
    pub trace_rows: u64,
    pub duration: std::time::Duration,
    pub outcome: &'static str,
}

/// What an open segment remembers from its opening.
struct Opened {
    label: Rc<SegmentLabel>,
    at: SegmentCounts,
    traces_at: u64,
    started: std::time::Instant,
    outcome: &'static str,
}

impl Opened {
    /// Read the counts while the segment's own high-water marks and trace
    /// rows are still the thread's.
    fn report(self) -> SegmentReport {
        let mut counts = CHARGED.with(std::cell::Cell::get).since(&self.at);
        counts.traces = TRACES.with(std::cell::Cell::get).saturating_sub(self.traces_at);
        SegmentReport {
            label: self.label,
            configuration: machine_configuration(),
            counts,
            trace_rows: trace_rows_written(),
            duration: self.started.elapsed(),
            outcome: self.outcome,
        }
    }
}
```

The row goes out through `tracing`, under the `timeline` feature: the
feature that gives this crate a timeline without the per-step law profiler
`observability` also compiles in, so that a host like cell dispatch can have
one without paying for the other. A field the host did not supply is left
unrecorded rather than written as an empty string, and `detail_ref` — the
reference to a segment's materialized Detail, which the recorder chapter
writes — is declared and never recorded yet, so the family's schema carries
it from the first row (`observability-timeline` §5, §12). The row carries
counts and hashes and nothing whose length the emitter does not bound.

<a name="chunk-segment-emit"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#segment-emit`</sub>

```rust {#segment-emit}
/// One `vm_segment` row.
#[cfg(feature = "timeline")]
fn emit_segment(report: &SegmentReport) {
    let (label, counts, configuration) = (&report.label, &report.counts, &report.configuration);
    tracing::info!(
        event_type = "vm_segment",
        host = label.host,
        journal = label.journal.as_deref(),
        seq = label.seq,
        seed = label.seed.as_deref(),
        op = label.op.as_deref(),
        bench = label.bench.as_deref(),
        build = configuration.build,
        jet_registry = configuration.jet_registry.as_str(),
        jets = configuration.jets as u64,
        jet_mode = configuration.jet_mode.as_str(),
        steps = counts.steps,
        law_calls = counts.law_calls,
        jet_fires = counts.jet_fires,
        memo_hits = counts.memo_hits,
        memo_misses = counts.memo_misses,
        memo_inserts = counts.memo_inserts,
        interior_steps = counts.interior_steps,
        traces = counts.traces,
        trace_rows = report.trace_rows,
        duration_us = u64::try_from(report.duration.as_micros()).unwrap_or(u64::MAX),
        outcome = report.outcome,
        detail_ref = tracing::field::Empty,
        "one reduction segment"
    );
}
```

What this costs, measured on the workload `self-host.md` uses for a compile —
`compile_profile` on the world cell's `Fold`, 16.5 KB, 656 M steps, the same
`observability` release build before and after — is 153.45 G user-space
instructions against 153.23 G, the least of three interleaved runs each
(arca under load, 2026-09-27). That is 0.14%, a third of an instruction per
step, and smaller than the 0.2% two batches of the unchanged build differed
by an hour apart. The steps are 656,274,662 either way.

**The rows are plain `tracing` events, and their schema is public.** The
machine writes no timeline row itself. Under `timeline` it emits `tracing`
events and depends on `tracing` alone. Whatever subscriber the host
installs turns them into rows. In x0k that is `x0k-env`'s, which keeps an
event's `event_type` as the row's family and every recorded field in the
row's `fields_json`, so a field added here is a field on the row with no
mapping to edit (`observability-timeline` §5). The library never installs
a subscriber and never names an x0k crate. The binaries that write rows
of their own, `compile_profile` and `vm_server`, install `x0k-env`'s
behind the `x0k-subscriber` feature
(`x0k:architecture/surfaces/plan-vm-public-surface`, "Observability").
So the schema below is the surface: another host reads the same events
with a subscriber of its own. A field is only added, never renamed or
retyped, and a host's consumer checks the schema it expects against the
one observed (§11).

Both events have target `x0k_plan::eval` and level `INFO`. A field typed
`Option` is left unrecorded when it is `None`, and is never written as an
empty string.

| `event_type` | message | field | type | what it is |
|---|---|---|---|---|
| `vm_segment` | `one reduction segment` | `host` | `&'static str` | the host that drew the boundary (`SegmentLabel::host`; `unnamed` by default) |
| | | `journal` | `Option<&str>` | the host's journal, where it keeps one |
| | | `seq` | `Option<u64>` | the journal entry that opened the segment |
| | | `seed` | `Option<&str>` | the program the segment runs, as the host names it |
| | | `bench` | `Option<&str>` | the benchmark case the segment measures |
| | | `build` | `&str` | the evaluator-source digest, 64 hex digits (`selfhost::evaluator_build`) |
| | | `jet_registry` | `&str` | BLAKE3 over the registered jets' pin ids, hex |
| | | `jets` | `u64` | jets registered |
| | | `jet_mode` | `&'static str` | `off`, `on` or `canary` |
| | | `steps`, `law_calls`, `jet_fires`, `memo_hits`, `memo_misses`, `memo_inserts`, `interior_steps`, `traces` | `u64` | the segment's `SegmentCounts` |
| | | `trace_rows` | `u64` | `vm_trace` events the segment emitted, at most `TRACE_ROWS_PER_SEGMENT` |
| | | `duration_us` | `u64` | wall time open, in microseconds |
| | | `outcome` | `&'static str` | what the host closed it with (`ok`, …), or `unwound` |
| | | `detail_ref` | `&str` | declared, not yet recorded: the segment's materialized Detail |
| `vm_trace` | `Trace` | `host`, `journal`, `seq`, `bench` | as on `vm_segment`, each `Option` | the open segment's label; unrecorded outside every segment |
| | | `ordinal` | `u64` | the trace's position among the segment's traces, from 0 |
| | | `kind` | `&'static str` | `text`, `nat` or `value` ("What `Trace` says") |
| | | `text` | `&str` | at most `TRACE_TEXT_BYTES` |
| | | `truncated` | `bool` | whether `text` was cut |

x0k's subscriber stores the integers as JSON numbers, the strings as
strings and `truncated` as a boolean. The `observability` build adds two
more families, `vm.law.steps` (`law: String`, `steps: u64`,
`entries: u64`, below) and the `obs.tripwire` a jet's declined argument
writes ("Jets: acceleration that must prove it changes nothing").

The loop itself dispatches until the work stack drains; whatever remains
on the value stack is the answer. The cap check is the CPython shadow —
its constant is generous because *kind* agreement is the contract, not
frame-count agreement. `run_machine` borrows the cache for the whole run,
and two callers re-enter the machine while it holds that borrow, both at
the jet seam. A canary reduces the interpreted spine from inside
`Work::Exec` to check the jet against it; that nested run takes a table
of its own rather than waiting or panicking — it pays for its own
reduction twice over anyway, and a canary is a correctness instrument,
not a hot path. The seam's *argument normalization* is the other, and it
runs on the held table on purpose, so what it reduces is shared with the
run that opened it — within the segment and no further, which is the
ADR's rule for a nested run (the jet section has the measurement behind
it).
The two are charged differently. The seam's argument runs are steps of the
run that met the call: each step they take is added to that run's count,
compared against its budget and drawn from the host's allowance, exactly as
the step would be had the law forced the argument itself (the operator's
ruling of 2026-10-04, below). A canary's reference run is charged to no
segment: it re-reduces what the jet answered, so it is the jet's
**interior**, reachable as `graded-introspection` §4 says only by
re-executing with jets off, and counted apart as `interior_steps`.

Every run has a **step budget**. A nested run's is a real number: it
reduces what nobody has decided to need — an argument a law would never
have scrutinised can be one that never terminates — and the budget is
what turns that hang back into a decline. At the seam that number is the
smaller of the seam's own guard and what is left of the enclosing run's
budget, and only the guard declines: a seam run stopped by the enclosing
budget stops the enclosing run, with the refusal any step past its budget
gets. A top-level run takes the
thread's run budget, `u64::MAX` (the same loop with the compare never
taken) unless its host sets one. A tail loop runs in constant space, so
a reduction that never ends runs until something stops it — `E[<>] =
E[<>]` is the spec's own — and a host that needs its answer in bounded
time says how many steps it will pay for (`set_run_step_budget`). A host
that answers requests pays per request, not per run: one request may
open several top-level runs (a compile, a start and the dump of what it
returned), so it sets a **step allowance** the runs draw on together
(`set_step_allowance`), and each run's ceiling is the smaller of the two.
What is left of the allowance afterwards (`step_allowance`) is how
`vm_server` meters an execution's budget
(`x0k:implementation/plan-vm/vm-server`, "Budgets").

**A fired jet's argument work is charged.** The seam normalizes a jetted
call's arguments before the jet sees them (§ "Jets"), and those runs are
real reduction: one argument can cost a million steps. Until 2026-10-04 they
were counted apart as the jet's interior and charged to nothing, so a budget
did not bound them — a call whose argument cost 780,046 steps answered under
a run budget of 7,800 and was charged 5 (`tests/hostile_limits.rs`). The
operator ruled that one budget bounds all work: each step a seam run takes is
added to the enclosing run's count, at the step it is taken, so it meets the
run's budget and draws the allowance down as the same step taken by the law
would. The cost rule is otherwise unchanged and still deterministic under a
fixed configuration, since what the seam reduces, on the segment's own table,
is fixed by the jet registry and mode.

It does not make whether a jet fires depend on a budget. A seam run's
ceiling is the smaller of the seam's guard and what is left of the run's
budget. A run that ends under its budget left every seam run room for its
whole cost, so each of them stopped where it stops unbudgeted: answered, or
declined at the guard. A seam run stopped by the run's budget instead does
not decline; the enclosing run refuses, with `ResourceLimit { resource: "run
step budget" }` and its own budget as the limit, which is what `vm_server`
reports as `budget_exhausted`. So contract clause B3, a budget never changes
what a segment costs, holds with the seam's work inside the count.

A step does not bound memory. A few steps can build a natural of
gigabytes (`Bex`, `Mul` and `Lsh` each double a width per step), so the
same host also sets a **memory allowance** (`set_memory_allowance`): the
bytes the constructors may build (§ "The value model") across the top-level
runs it opens, until it sets it again. A run takes what is left as its
ceiling and compares the thread's count against it at every step and once
more when it finishes, so the step that crossed it is the last one: its
nodes are built, and the run refuses with `ResourceLimit { resource: "run
memory budget" }`. A run with no allowance makes no such compare: the
loop's one compare per step is against the step budget, or, under a
ceiling, against every step, so an unbounded run pays for memory budgets
only the constructors' adds. What the runs built since the allowance was
set (`memory_spent`, counted with an allowance or without) can be more
than the allowance by that last step's building, and is the same number
on every run of the request. It counts
**gross** building, not the live heap: a node freed a step later stays
counted, as a step taken stays taken. The live heap is not a function of
the segment (a host that holds a snapshot or a handle keeps what it
reaches alive), and measuring it would need a collector's accounting on
the hottest path; the gross count is monotone, needs one add per
constructor, and bounds the heap a request can grow by, which is what a
host needs from it.

The nested runs at the jet seam are not compared against the memory
allowance: whether a jet fires must not depend on a budget. What they
build is the enclosing run's building, so the enclosing run's next step
answers for it, and a canary's reference run, charged to no segment, is
charged to no allowance either.

A host that caches what runs produced keeps the count a function of the
request, not of what its cache held, through two more calls. A cached
answer remembers what its runs built, and a hit charges that
(`charge_memory`), which counts as building and refuses past the
allowance as a run would. A fill the host keeps across requests, which a
warm host never runs again (the compiler image a compile surface loads
once), runs outside the count (`memory_unmetered`). `vm_server`'s compile
answers through both (`x0k:implementation/plan-vm/self-host`, "One cache,
wherever we compile").

A single step that would build a natural
past the machine's width bound is refused before it allocates
(§ "The named primitives"), so no step can build more than that bound
before a compare runs.

<a name="chunk-run-machine"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#run-machine` · assembles [machine-eval-arm](#chunk-machine-eval-arm) · [machine-apply-exec-arms](#chunk-machine-apply-exec-arms) · [machine-law-body-arms](#chunk-machine-law-body-arms)</sub>

```rust {#run-machine}
fn run_machine(init: Work) -> EvalResult {
    MEMO.with(|cache| match cache.try_borrow_mut() {
        Ok(mut held) => {
            let mut tally = Tally::default();
            let built = crate::value::allocated();
            let memory = match MEMORY_ALLOWANCE.with(std::cell::Cell::get) {
                u64::MAX => MemoryBound::NONE,
                allowance => MemoryBound::from(built, allowance.saturating_sub(MEMORY_SPENT.with(std::cell::Cell::get))),
            };
            let result = run_machine_with(init, &mut held, memory, &mut tally);
            let spent = crate::value::allocated().wrapping_sub(built);
            MEMORY_SPENT.with(|total| total.set(total.get().saturating_add(spent)));
            if CHARGING.with(std::cell::Cell::get) {
                charge(&tally);
            }
            result
        }
        // Held: this is a canary's reference run, from inside a reduction.
        // Its steps are the jet's interior, charged to no segment.
        Err(_) => {
            let mut tally = Tally::default();
            let result = run_machine_with(init, &mut MemoTable::default(), MemoryBound::NONE, &mut tally);
            charge_interior(tally.steps);
            result
        }
    })
}

fn run_machine_with(init: Work, memo: &mut MemoTable, memory: MemoryBound, tally: &mut Tally) -> EvalResult {
    let left = STEP_ALLOWANCE.with(std::cell::Cell::get);
    let budget = RUN_STEP_BUDGET.with(std::cell::Cell::get).min(left);
    let result = run_machine_bounded(init, memo, budget, memory, tally);
    if left != u64::MAX {
        STEP_ALLOWANCE.with(|allowance| allowance.set(allowance.get().saturating_sub(tally.steps)));
    }
    result
}

/// The most a run may build: a ceiling on the thread's count of bytes
/// built (`value::allocated`), and the budget it was set from.
#[derive(Clone, Copy)]
struct MemoryBound {
    ceiling: u64,
    budget: u64,
}

impl MemoryBound {
    /// No bound: the compare is never taken.
    const NONE: MemoryBound = MemoryBound { ceiling: u64::MAX, budget: u64::MAX };

    /// `budget` more bytes than the count stands at, `built`.
    fn from(built: u64, budget: u64) -> MemoryBound {
        MemoryBound { ceiling: built.saturating_add(budget), budget }
    }

    /// The run's refusal once the count is past its ceiling.
    #[inline(always)]
    fn check(self) -> Result<(), EvalError> {
        if crate::value::allocated() > self.ceiling {
            return Err(EvalError::ResourceLimit { resource: "run memory budget", limit: self.budget });
        }
        Ok(())
    }
}

thread_local! {
    /// The most steps one top-level run on this thread may take.
    static RUN_STEP_BUDGET: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
    /// The steps every top-level run on this thread may still take
    /// together, until the host sets it again.
    static STEP_ALLOWANCE: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
}

/// Bound every later top-level run on this thread to `steps` machine
/// steps (`u64::MAX`: no bound). A run that reaches it refuses with
/// `ResourceLimit { resource: "run step budget" }`.
pub fn set_run_step_budget(steps: u64) {
    RUN_STEP_BUDGET.with(|budget| budget.set(steps));
}

/// Give the runs this thread opens from now on `steps` machine steps to
/// share (`u64::MAX`: no allowance). A run that would spend past what is
/// left refuses as a run over its budget does, with the limit it met.
pub fn set_step_allowance(steps: u64) {
    STEP_ALLOWANCE.with(|allowance| allowance.set(steps));
}

/// What is left of this thread's step allowance (`u64::MAX`: none was
/// set). A host that set a finite one reads it after a request, and the
/// difference is what the request's runs spent: the same number every time
/// the request runs under one machine configuration, because the
/// allowance is a ceiling the runs are compared against, never an input to
/// what they reduce.
pub fn step_allowance() -> u64 {
    STEP_ALLOWANCE.with(std::cell::Cell::get)
}

thread_local! {
    /// The bytes every top-level run on this thread may build together,
    /// until the host sets it again (`u64::MAX`: no allowance).
    static MEMORY_ALLOWANCE: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
    /// The bytes top-level runs have built since it was set.
    static MEMORY_SPENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Give the top-level runs this thread opens from now on `bytes` to build
/// together (`u64::MAX`: no allowance, and no compare), and start counting
/// what they build from zero, allowance or none. A run that builds past
/// what is left refuses with `ResourceLimit { resource: "run memory
/// budget" }`, the limit it met.
pub fn set_memory_allowance(bytes: u64) {
    MEMORY_ALLOWANCE.with(|allowance| allowance.set(bytes));
    MEMORY_SPENT.with(|spent| spent.set(0));
}

/// The bytes this thread's top-level runs have built since the allowance
/// was last set, the last step of a refused run's building included: the
/// same number every time the same runs reduce under one machine
/// configuration, because a constructor's charge is a function of what it
/// builds and the allowance is only compared against.
pub fn memory_spent() -> u64 {
    MEMORY_SPENT.with(std::cell::Cell::get)
}

/// Charge `bytes` to this thread's count as if a run had built them, and
/// refuse as a run past the allowance does when the count passes it, with
/// the limit that was left. A host's cache answers through this: a
/// remembered answer stands in for the runs that built it the first time,
/// and charging what they built keeps the count, and whether the allowance
/// refuses, the same whether the cache held the answer or not.
pub fn charge_memory(bytes: u64) -> Result<(), EvalError> {
    let before = MEMORY_SPENT.with(|total| total.replace(total.get().saturating_add(bytes)));
    match MEMORY_ALLOWANCE.with(std::cell::Cell::get) {
        u64::MAX => Ok(()),
        allowance if before.saturating_add(bytes) > allowance => Err(EvalError::ResourceLimit {
            resource: "run memory budget",
            limit: allowance.saturating_sub(before),
        }),
        _ => Ok(()),
    }
}

/// Run `fill` outside this thread's count and allowance, and put both back
/// as they were: a host's cache fill that a warm host does not run at all,
/// such as the compiler image a compile surface loads once and keeps. What
/// its runs build is charged to nothing, and no allowance stops them.
pub fn memory_unmetered<T>(fill: impl FnOnce() -> T) -> T {
    let allowance = MEMORY_ALLOWANCE.with(|allowance| allowance.replace(u64::MAX));
    let spent = MEMORY_SPENT.with(std::cell::Cell::get);
    let filled = fill();
    MEMORY_ALLOWANCE.with(|held| held.set(allowance));
    MEMORY_SPENT.with(|held| held.set(spent));
    filled
}

/// `budget` is the step ceiling: `u64::MAX` for a run nobody is waiting
/// on, a real number for one opened from inside another; `memory` the
/// building ceiling, none for a nested run. `tally` counts what the run
/// spent, error or not.
fn run_machine_bounded(
    init: Work,
    memo: &mut MemoTable,
    budget: u64,
    memory: MemoryBound,
    tally: &mut Tally,
) -> EvalResult {
    let (mut work, mut vals) = SPARE_STACKS
        .with(|spare| spare.borrow_mut().pop())
        .unwrap_or_default();
    work.push(init);
    let result = run_stacks(&mut work, &mut vals, memo, budget, memory, tally, None);
    work.clear();
    vals.clear();
    if work.capacity() <= SPARE_STACK_CAPACITY && vals.capacity() <= SPARE_STACK_CAPACITY {
        SPARE_STACKS.with(|spare| {
            let mut spare = spare.borrow_mut();
            if spare.len() < SPARE_STACKS_KEPT {
                spare.push((work, vals));
            }
        });
    }
    result
}

fn run_stacks(
    work: &mut Vec<Work>,
    vals: &mut Vec<V>,
    memo: &mut MemoTable,
    budget: u64,
    memory: MemoryBound,
    tally: &mut Tally,
    // A run that can pause: set when a budget stopped it between two steps,
    // with both stacks as the next step needs them.
    mut pause: Option<&mut bool>,
) -> EvalResult {
    let pausable = pause.is_some();
    // Innermost-law-first; a run that errors out drops it with the frame,
    // which is the whole of the unwinding this instrument needs. A run the
    // jet seam opens starts inside the row of the law it opened for
    // (`LAW_OPENER`), which no bracket of this run's closes; every row above
    // it has its `Work::LawExit` on this run's stack.
    #[cfg(feature = "observability")]
    let mut law_stack: Vec<usize> = LAW_OPENER.with(std::cell::Cell::get).into_iter().collect();
    #[cfg(feature = "observability")]
    let law_base = law_stack.len();
    // Environments a planned body has finished reading, reused by the next
    // saturated application instead of allocating one per call.
    let mut spare_envs: Vec<Vec<V>> = Vec::new();
    // The long application spines this run has walked (`SpineArities`).
    let mut spines = SpineArities::default();
    // The step the loop next leaves its one compare for: the step budget,
    // or, under a building ceiling, every step. A run nobody bounds pays
    // for the ceiling nothing but this initialization, and a bounded one a
    // compare of the count per step.
    let metered = memory.ceiling != u64::MAX;
    let mut check_at = if metered { 0 } else { budget };
    #[cfg(feature = "step-trace")]
    let mut tracer = crate::trace::Tracer::take(work);
    while let Some(w) = work.pop() {
        // The bracket is bookkeeping, not reduction. Charging it a step
        // would make `steps` — and therefore which `App` nodes clear
        // MEMO_MIN_STEPS — depend on whether the profiler is compiled in,
        // so an instrumented run would measure a different machine.
        #[cfg(feature = "observability")]
        if matches!(w, Work::LawExit) {
            law_stack.pop();
            continue;
        }
        tally.steps += 1;
        // Charged as it is counted, the step that meets a budget included,
        // so the rows and the unattributed total sum to the run's count.
        #[cfg(feature = "observability")]
        law_profile_charge(law_stack.last().copied());
        // `u64::MAX` for every top-level run nobody bounds, so this is a
        // compare against a local that no ordinary reduction can reach.
        if tally.steps > check_at {
            let stopped = if tally.steps > budget {
                Err(EvalError::ResourceLimit { resource: "run step budget", limit: budget })
            } else {
                // What the last step built, against the run's building ceiling.
                memory.check()
            };
            if let Err(limit) = stopped {
                // The step counted above has not run: a pausing run puts
                // it back and uncounts it, and stands where it can go on.
                if let Some(paused) = pause.as_deref_mut() {
                    work.push(w);
                    tally.steps -= 1;
                    *paused = true;
                }
                return Err(limit);
            }
            check_at = tally.steps;
        }
        // The brackets are not the machine's frames, so the bound does not
        // count them: an instrumented run refuses where a plain one does.
        #[cfg(feature = "observability")]
        let depth = work.len() - (law_stack.len() - law_base);
        #[cfg(not(feature = "observability"))]
        let depth = work.len();
        if depth > WORK_STACK_LIMIT.saturating_sub(vals.len()) {
            return Err(EvalError::ResourceLimit {
                resource: "evaluator work stack",
                limit: WORK_STACK_LIMIT as u64,
            });
        }
        #[cfg(feature = "step-trace")]
        crate::trace::trace_step(&mut tracer, &w, vals);
        match w {
            <<machine-eval-arm>>
            <<machine-apply-exec-arms>>
            <<machine-law-body-arms>>
            Work::BMatch(elim) => {
                let o = elim.o.clone();
                work.push(Work::K(K::BMatchScrut(elim)));
                work.push(Work::Eval { v: o, depth: 0 });
            }
            #[cfg(feature = "observability")]
            Work::LawExit => unreachable!("popped and continued above"),
            Work::K(K::Throw) => {
                let payload = vals.pop().ok_or(EvalError::InternalInvariant("Throw stack underflow"))?;
                let caught = unwind(work, vals, payload)?;
                #[cfg(feature = "observability")]
                law_stack.truncate(law_stack.len() - caught.exits);
                #[cfg(not(feature = "observability"))]
                let _ = caught;
            }
            Work::K(k) => step_k(k, work, vals, memo, tally)?,
        }
    }
    // The last step's building has had no compare yet.
    if metered {
        memory.check()?;
    }
    vals.pop().ok_or(EvalError::InternalInvariant(
        "machine finished without a result",
    ))
}
```

Two lines of the loop belong to the step trace
(`x0k:implementation/plan-vm/step-trace`), and only a build with its
`step-trace` feature has them. A run takes the trace when a sink is
installed and no outer run holds it, and shows it each frame before the
frame runs; the trace puts itself back when the run ends. A build without
the feature compiles neither line, and the trace's chapter says what a
step reports.

A run's two stacks outlive it. Most runs are small and short — a jet
normalizes each of its arguments in a run of its own, over half a million
times in one compile — and a fresh pair of vectors for each would be an
allocation, a growth and a free apiece before the first step. A finished run
clears its stacks and leaves them for the next one; a stack that grew past
[`SPARE_STACK_CAPACITY`] is dropped instead, so one deep run does not hold
its high-water mark for the life of the thread.

<a name="chunk-spare-stacks"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#spare-stacks`</sub>

```rust {#spare-stacks}
/// How many finished environments a run keeps for its next law calls, and
/// the largest it keeps: a law of more arguments than this is rare enough
/// to allocate for.
const SPARE_ENVS_KEPT: usize = 32;
const SPARE_ENV_CAPACITY: usize = 64;

/// How many finished runs' stack pairs a thread keeps for the next runs.
const SPARE_STACKS_KEPT: usize = 16;

/// A stack that grew past this many frames is let go rather than kept, so
/// one deep run does not hold its high-water mark for the life of the thread.
const SPARE_STACK_CAPACITY: usize = 1 << 16;

thread_local! {
    static SPARE_STACKS: std::cell::RefCell<Vec<(Vec<Work>, Vec<V>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
```

### Which law is the loop spending itself in?

A sampling profiler cannot answer that. Defunctionalizing the call graph
put every law body in the corpus inside one `while` loop, so `perf`
charges all of them to `run_machine_with` and `step_k`. Reduction cost
grows faster than source size here — a compile whose input grows 7x
spends more than 20x the steps — and an audit of that could attribute the
cost to the interpreter but to no law inside it.

So the loop keeps a stack of the laws it is inside, and charges each step
to the innermost one. A saturated law application opens a row and pushes
it; a `Work::LawExit` bracket pops it when the call is done. Popping that
bracket is the one work item the loop does not charge a step for, so the
step count an instrumented run reports is the step count the same run
reports without the feature — an instrument that shifted `MEMO_MIN_STEPS`
admission would be measuring a machine nobody ships. What a row counts is
therefore **exclusive**: a callee's steps are the callee's. Rows are keyed
by law node address and hold the law alive, because an instrument that
quietly merges two laws' rows when an allocator reuses an address is worse
than no instrument.

**A call is done when what its body built has been reduced, not when it
has been built.** `Kal` CONSTRUCTS a law's body rather than executing it
(D-015): the body is a tree on the value stack, and the `K::EvalResult`
under the call reduces it after the law's own step is over. The bracket
used to sit under the body alone, so it drained as soon as the tree was
built and the reduction ran with the frame already popped. A row was then
the cost of *writing down* what its law does — `lte` at 755,802 entries
and 21.9 M steps was 29 steps of body per entry — and reducing what it
wrote belonged to no row at all: 37–42% of every benchmark compile went
unattributed (the table below). Compiled plans made that look like
construction going missing, because a plan builds a whole body in one step
with no frame open around it, but the plan's arm has charged its law's row
the construction from the start (`plan-profile`, below). What neither form
charged was what came after it.

So `open_law_frame` puts the bracket under the `EvalResult` that will
reduce the call's result, and under the call's own sharing frame when one
waits there. A row now holds building the body, reducing what it built,
and remembering what that came to, less the calls that reduction enters,
which are their own rows. A call whose result nobody reduces —
`Work::Apply`'s, which hands its built body back as a value — is
construction alone. Both forms open the same frame at the same step, the
plan's arm after charging its construction at once and the interpreter's
before charging it step by step, so a row reads the same in both, and the
tests hold that on a real compile.

A frame that stays open across its result would cost a tail loop its
constant space, one bracket per iteration, so a call in tail position
takes over the open frame instead of nesting in it. A call is in tail
position when the `EvalResult` it returns into sits directly on the open
frame's bracket, with at most the shared `Memos` between: that frame has
nothing left to do but hand on what this call comes to. The loop keeps one
bracket however long it runs, as it keeps one `Memos`, and its row is the
law of the iteration running. Two more rules keep an instrumented run the
same machine. `push_memo` looks through a bracket to the sharing frame
under it, so the frames that merge without the profiler merge with it,
and the work-stack bound does not count brackets. The stack less its
brackets is the uninstrumented stack item for item, so `steps`, which
`App` nodes clear `MEMO_MIN_STEPS`, and every refusal come out the same.

**The jet seam's runs are the jetted law's.** A jet normalizes its
arguments in nested runs (`try_jet`), and a run used to start with an
empty law stack, so all of that was unattributed. Threading the opener's
row into those runs was tried once and changed nothing — a jetted kernel
compile reported 23,628,777 attributed and 23,909,683 unattributed steps
either way — because the law whose reduction reached the call had already
exited. It no longer has, but the call being answered is the jetted law's,
and with jets off its arguments would be forced inside that law's frame.
So `LawOpener` starts every run the seam opens, a canary's reference run
included, in the jetted law's row, without counting an entry, since no
body is built. The seam's argument runs are charged to the run that met
the call, so their steps are in the segment's `steps`; a canary's are its
`interior_steps`. The identity a window holds is rows + unattributed =
`steps` + `interior_steps`, to the step, and with jets on and no canary it
is rows + unattributed = `steps`. For that, every step is charged as it is
counted, including the step that meets a run's budget, and a planned body
that overruns a budget charges its row what the run counted.

**What stays unattributed is the glue outside every law:** the first
`Eval` and `Exec` of each term a host forces or applies, before the first
law's frame opens. A phased compile makes seven such calls, about 17 steps
each. Per compile, from `compile_profile` with the jets armed as every
native site arms them (steps here are rows plus unattributed, so they
include the seam's interior):

| case | steps | unattributed before | after |
|---|---|---|---|
| `world-fold-quarter` | 24.0 M | 41.6% | 119 steps |
| `world-fold` | 171.2 M | 39.6% | 119 steps |
| `kernel-cog` | 18.9 M | 42.1% | 119 steps |
| `c09-strategies-cog` | 66.8 M | 41.6% | 119 steps |
| `judgment` | 1,926.0 M | 37.2% | 116 steps |
| `triage-fold` | 4,219.9 M | 38.3% | 116 steps |
| `compiler-self` | 3,967.0 M | 41.0% | 116 steps |

The three large totals moved by 29 to 2,247 steps, all of it interior:
the steps of budget-stopped runs, which the profile used to drop. The
segments' own `steps` did not move. Every small-set case counts the steps
and interior steps `small.baseline.json` records, in a default build and
an instrumented one alike, and every large-set case counts what
`large.baseline.json` records in an instrumented one.

All of it is behind `observability`, off by default: the `#[cfg]` deletes
the stack, the brackets, the opener and the enum variant, so a default
build's loop is the loop it was. Measured on the small set, three runs
each, against the build before frames covered results, a default build's
instructions moved between −0.04% and +0.02% per case, inside the
contract's 0.5% gate and the runs' own spread. Turned on, the profiler
costs a default build about 12% of its instructions on the same set (8%
before), the extra 4% being the brackets that now open around results and
the seam's row lookups. It buys the answer that could not be had at all.
Of the 79.2 M steps a jetless kernel compile charged to rows before, `lte`,
`lte_wild_succ` and `lte_wild_pred_wild_succ` owned 62%, which is unary
comparison on Peano naturals. That share was of the construction alone.

<a name="chunk-law-profile"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#law-profile`</sub>

```rust {#law-profile}
#[cfg(feature = "observability")]
#[derive(Default)]
struct LawProfile {
    ids: std::collections::HashMap<*const Val, usize, PtrHash>,
    /// A strong handle per row, so a freed law's address cannot be reused
    /// under the row that named it.
    keys: Vec<V>,
    names: Vec<String>,
    entries: Vec<u64>,
    steps: Vec<u64>,
    /// Steps taken while no law's frame is open. Not a row, because there
    /// is no law to name — but not discarded either, or the table would be
    /// short by an amount nobody could see.
    unattributed: u64,
}

#[cfg(feature = "observability")]
thread_local! {
    static LAW_PROFILE: std::cell::RefCell<LawProfile> =
        std::cell::RefCell::new(LawProfile::default());
}

/// Open (or re-enter) the row for `law` and return its index.
#[cfg(feature = "observability")]
fn law_profile_enter(law: &V) -> usize {
    law_profile_open(law, 1)
}

/// The row for `law`, opened if it has none, without counting an entry:
/// a call the jet seam answers builds no body.
#[cfg(feature = "observability")]
fn law_profile_row(law: &V) -> usize {
    law_profile_open(law, 0)
}

#[cfg(feature = "observability")]
fn law_profile_open(law: &V, entries: u64) -> usize {
    LAW_PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        let key = Rc::as_ptr(law);
        if let Some(&row) = p.ids.get(&key) {
            p.entries[row] = p.entries[row].saturating_add(entries);
            return row;
        }
        let name = match &**law {
            Val::Law { name, .. } => law_name(name),
            _ => "<not-a-law>".to_string(),
        };
        let row = p.names.len();
        p.ids.insert(key, row);
        p.keys.push(law.clone());
        p.names.push(name);
        p.entries.push(entries);
        p.steps.push(0);
        row
    })
}

/// Open `row`'s frame for the call this step executes. The frame covers
/// the body's construction and, when the call's result is reduced — a
/// `K::EvalResult` waits on top of the stack — that reduction too, so its
/// bracket goes under the `EvalResult`. A call in tail position, whose
/// `EvalResult` sits on the open frame's own bracket with at most the
/// shared sharing frame between, takes that frame over instead of nesting
/// in it: the frame it replaces has nothing left to do, and a tail loop
/// keeps one bracket however long it runs, as it keeps one `Memos`. A call
/// whose result nobody reduces (`Work::Apply`'s) is construction alone,
/// which a plan charges at once (`interpreted` false) and the interpreter
/// step by step under a bracket of its own.
#[cfg(feature = "observability")]
fn open_law_frame(work: &mut Vec<Work>, law_stack: &mut Vec<usize>, row: usize, interpreted: bool) {
    let top = work.len();
    if top > 0 && matches!(work[top - 1], Work::K(K::EvalResult { .. })) {
        // At most one sharing frame: two adjacent ones are always merged.
        let mut under = top - 1;
        if under > 0 && matches!(work[under - 1], Work::K(K::Memo { .. } | K::Memos(_))) {
            under -= 1;
        }
        if under > 0 && matches!(work[under - 1], Work::LawExit) {
            if let Some(open) = law_stack.last_mut() {
                *open = row;
                return;
            }
        }
        // Under the call's own sharing frame, too: remembering what the
        // call came to is the call's bookkeeping, not its caller's.
        work.insert(under, Work::LawExit);
        law_stack.push(row);
    } else if interpreted {
        work.push(Work::LawExit);
        law_stack.push(row);
    }
}

#[cfg(feature = "observability")]
thread_local! {
    /// The row a run opened from inside the jet seam starts in, and the one
    /// no bracket of that run's closes.
    static LAW_OPENER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Holds `LAW_OPENER` at one row for the seam's duration and puts the
/// outer one back however the seam is left.
#[cfg(feature = "observability")]
struct LawOpener(Option<usize>);

#[cfg(feature = "observability")]
impl LawOpener {
    fn enter(row: usize) -> LawOpener {
        LawOpener(LAW_OPENER.with(|opener| opener.replace(Some(row))))
    }
}

#[cfg(feature = "observability")]
impl Drop for LawOpener {
    fn drop(&mut self) {
        LAW_OPENER.with(|opener| opener.set(self.0));
    }
}

/// A law's name, readable.
///
/// Names reach this evaluator DOUBLE-encoded, and a row labelled
/// `6648940` is a row nobody can act on: `Compiler.plan` writes a law's
/// name nat as decimal text, and the assembler's `{…}` literal encodes
/// that text as a nat of its own (`x0k:implementation/plan-vm/assembler`).
/// So a first decode that comes back all digits is a decimal rendering,
/// and decoding it once more reaches `lte`.
#[cfg(feature = "observability")]
fn law_name(name: &V) -> String {
    let Val::Nat(n) = &**name else {
        return "<computed-name>".to_string();
    };
    let Some(text) = nat_str(n) else {
        return format!("<nat:{n}>");
    };
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        if let Some(decoded) = text.parse::<BigUint>().ok().and_then(|n| nat_str(&n)) {
            return decoded;
        }
    }
    text
}

/// Charge one step to the innermost law the loop is inside, or to the
/// unattributed total when it is inside none.
#[cfg(feature = "observability")]
fn law_profile_charge(row: Option<usize>) {
    LAW_PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        match row {
            Some(row) => p.steps[row] = p.steps[row].saturating_add(1),
            None => p.unattributed = p.unattributed.saturating_add(1),
        }
    });
}

/// Steps this window charged to no law: the first steps of each term a
/// host forces or applies, before a law's frame opens. `law_profile`
/// prints it beside the row total, so a reader can see it stays small.
#[cfg(feature = "observability")]
pub fn law_steps_unattributed() -> u64 {
    LAW_PROFILE.with(|p| p.borrow().unattributed)
}

/// Rows heaviest-first: (law name, exclusive steps, entries).
#[cfg(feature = "observability")]
pub fn law_step_counts() -> Vec<(String, u64, u64)> {
    LAW_PROFILE.with(|p| {
        let p = p.borrow();
        let mut rows: Vec<(String, u64, u64)> = (0..p.names.len())
            .map(|i| (p.names[i].clone(), p.steps[i], p.entries[i]))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1));
        rows
    })
}

/// Drop every row, so a measurement can name its own window.
#[cfg(feature = "observability")]
pub fn reset_law_steps() {
    LAW_PROFILE.with(|p| *p.borrow_mut() = LawProfile::default());
}

/// Emit the heaviest `top` rows onto the timeline.
#[cfg(feature = "observability")]
pub fn emit_law_steps(top: usize) {
    for (law, steps, entries) in law_step_counts().into_iter().take(top) {
        tracing::info!(
            event_type = "vm.law.steps",
            law,
            steps,
            entries,
            "exclusive machine steps charged to one law"
        );
    }
}
```

The tests hold the instrument to four claims, on a tail loop, a non-tail
recursion and a real compile (`text_prims.gls`, the fixture `self-host.md`
also compiles). Every window's rows and unattributed total sum to its
segment's `steps`, the seam's argument runs included when the jets are
armed, plus its `interior_steps`, which only a canary's reference runs
count. A
planned and an interpreted run charge the same rows, entries and
unattributed total. Outside every law there is only the glue: two steps
for a forced term, under a percent of a compile. And a tail loop longer
than twice the work-stack bound still runs, so its frame really is taken
over rather than nested:

<a name="chunk-law-profile-tests"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#law-profile-tests`</sub>

```rust {#law-profile-tests}
#[cfg(test)]
mod law_profile_tests {
    // Inside a `#[cfg(test)]` module rather than gated on the feature from
    // outside it, so the answerer reads these as tests (`selfhost.rs`,
    // `answerer_text`) and editing them moves no cog key.
    #![cfg(feature = "observability")]
    use super::*;

    fn quote(v: V) -> V {
        app(nat_u(0), v)
    }

    fn body_apply(f: V, x: V) -> V {
        app(app(nat_u(0), f), x)
    }

    /// `S0(2 0 0 0 0 (succ self) n)` under a law of one argument: zero
    /// answers zero, and `k+1` answers what `succ self k` builds.
    fn nat_case_law(succ: V) -> V {
        let spine = [quote(nat_u(2)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0)), quote(nat_u(0))]
            .into_iter()
            .fold(None::<V>, |acc, part| Some(match acc {
                None => part,
                Some(f) => body_apply(f, part),
            }))
            .expect("parts");
        let spine = body_apply(body_apply(spine, body_apply(quote(succ), nat_u(0))), nat_u(1));
        pin(law(BigUint::from(1u32), nat_u(0), body_apply(quote(pin(nat_u(0))), spine)))
    }

    /// `loop n`: the succ arm RETURNS `(loop k)`, a call in tail position.
    fn counter() -> V {
        nat_case_law(pin(law(BigUint::from(2u32), nat_u(0), body_apply(nat_u(1), nat_u(2)))))
    }

    /// `sum n`: the succ arm returns `Inc (sum k)`, which waits on the call.
    fn sum() -> V {
        let inc = |x: V| body_apply(quote(pin(nat_u(66))), body_apply(quote(nat_u(0x636e49)), x));
        nat_case_law(pin(law(BigUint::from(2u32), nat_u(0), inc(body_apply(nat_u(1), nat_u(2))))))
    }

    fn compiler_env() -> crate::assembler::Env {
        let path = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(4)
            .expect("the crate sits four levels under the checkout")
            .join("third-party/gallowglass/compiler/dist/Compiler.plan");
        crate::assembler::load_module(&std::fs::read_to_string(path).expect("Compiler.plan")).expect("load")
    }

    const FIXTURE: &str = include_str!("../tests/fixtures/selfhost/text_prims.gls");

    /// One profiled window: its rows in a stable order, its unattributed
    /// total, and the counts of the segment it ran in.
    struct Profiled {
        rows: Vec<(String, u64, u64)>,
        loose: u64,
        counts: SegmentCounts,
    }

    impl Profiled {
        fn charged(&self) -> u64 {
            self.rows.iter().map(|row| row.1).sum::<u64>() + self.loose
        }
    }

    fn profiled(run: impl FnOnce()) -> Profiled {
        reset_law_steps();
        let segment = Segment::open();
        run();
        let counts = segment.finish("done").expect("a segment reports").counts;
        let mut rows = law_step_counts();
        rows.sort();
        Profiled { rows, loose: law_steps_unattributed(), counts }
    }

    fn forced(v: V) -> impl FnOnce() {
        move || {
            force(v).expect("forces");
        }
    }

    fn compiled(env: &crate::assembler::Env) -> impl FnOnce() + '_ {
        move || {
            crate::selfhost::compile_module(env, FIXTURE, "Probe.Text").expect("compiles");
        }
    }

    fn both(run: impl Fn() -> Profiled) -> (Profiled, Profiled) {
        let was = law_plans();
        set_law_plans(false);
        let interpreted = run();
        set_law_plans(true);
        let planned = run();
        set_law_plans(was);
        (interpreted, planned)
    }

    #[test]
    fn the_rows_and_the_loose_total_are_the_segments_steps() {
        clear_jets();
        let env = compiler_env();
        for (what, window) in [
            ("a tail loop", profiled(forced(app(counter(), nat_u(100_000))))),
            ("a non-tail recursion", profiled(forced(app(sum(), nat_u(1_000))))),
            ("a jetless compile", profiled(compiled(&env))),
        ] {
            assert_eq!(window.counts.interior_steps, 0, "{what}: no jets, no nested runs");
            assert_eq!(window.charged(), window.counts.steps, "{what}: every step is charged once");
        }
    }

    #[test]
    fn a_jetted_compile_charges_the_seams_runs_to_the_jetted_law() {
        clear_jets();
        let env = compiler_env();
        assert!(crate::jets::register_for_module(&env).missing.is_empty());
        set_jet_mode(JetMode::On);
        let window = profiled(compiled(&env));
        clear_jets();
        assert!(window.counts.jet_fires > 0, "the seam ran");
        assert_eq!(window.counts.interior_steps, 0, "no canary, so nothing is interior");
        assert_eq!(
            window.charged(),
            window.counts.steps,
            "the seam's nested runs are charged as the segment counts them, inside its steps"
        );
        assert!(
            window.loose * 100 < window.charged(),
            "the seam's runs start in the jetted law's row: {} of {} unattributed",
            window.loose,
            window.charged()
        );
    }

    #[test]
    fn a_law_is_charged_for_reducing_what_its_body_built() {
        clear_jets();
        // Outside any law: the top-level `Eval`, its `Memo`, and nothing else.
        for (what, term) in [("a tail loop", app(counter(), nat_u(100_000))), ("a non-tail recursion", app(sum(), nat_u(1_000)))] {
            let window = profiled(forced(term));
            assert!(window.loose <= 2, "{what}: {} steps outside every law", window.loose);
        }
        let env = compiler_env();
        let window = profiled(compiled(&env));
        assert!(
            window.loose * 100 < window.charged(),
            "a compile is its laws' work: {} of {} unattributed",
            window.loose,
            window.charged()
        );
    }

    #[test]
    fn a_tail_loop_keeps_one_bracket() {
        clear_jets();
        let n = 2 * WORK_STACK_LIMIT as u64 + 1;
        let window = profiled(forced(app(counter(), nat_u(n))));
        assert_eq!(window.charged(), window.counts.steps);
    }

    #[test]
    fn planned_and_interpreted_runs_attribute_alike() {
        clear_jets();
        let env = compiler_env();
        for (what, (interpreted, planned)) in [
            ("a tail loop", both(|| profiled(forced(app(counter(), nat_u(10_000)))))),
            ("a non-tail recursion", both(|| profiled(forced(app(sum(), nat_u(1_000)))))),
            ("a compile", both(|| profiled(compiled(&env)))),
        ] {
            assert_eq!(interpreted.counts.steps, planned.counts.steps, "{what}: steps");
            assert_eq!(interpreted.loose, planned.loose, "{what}: unattributed");
            assert!(interpreted.rows == planned.rows, "{what}: the rows differ between the two forms");
        }
    }
}
```

Rows that nobody reads are not an instrument, so the counter has a
caller: `law_profile`, a binary that runs one Gallowglass module through
the self-host and reports where the reduction went. It exists only with
`observability` (`required-features` in the manifest), because without
that feature there is no counter to read. It reports twice — the heaviest
rows onto the timeline through `emit_law_steps`, and the same table onto
stdout, so a run under a bare shell is still legible. `--jets` picks the
mode under measurement; the default is jetless, which is the mode whose
step counts are the reduction's own. `--interpreted` switches compiled
plans off and runs law bodies through `Judge` and `Kal`. Because a plan
charges the interpreter's steps, the rows it prints are the rows a planned
run prints, and only the time differs. The summary line carries
`unattributed=` beside `steps=`, because `steps=` is the sum of the rows
and the rows are laws: a reader comparing a jetted run to a jetless one
is comparing two sums, and the caption is what says how much of the
machine each sum leaves out. It also carries the segment's own
`segment_steps=` and `interior_steps=`, and `steps=` plus `unattributed=`
is their sum, to the step: the check that every step the machine counted
was charged once.

<a name="chunk-law-profile-bin"></a><sub>[`src/bin/law_profile.rs`](../../crates/x0k-plan/src/bin/law_profile.rs) · `#law-profile-bin`</sub>

```rust {#law-profile-bin file="src/bin/law_profile.rs"}
//! `law_profile` — attribute one self-host compile's machine steps to the
//! laws that spent them (`x0k:implementation/plan-vm/machine`).
//!
//! ```text
//! law_profile <Compiler.plan> <Module.Name> <source.gls> [--jets] [--interpreted] [--top N]
//! ```

use std::fs;
use std::io::{self, Write};

use x0k_plan::assembler::load_module;
use x0k_plan::eval::{
    clear_jets, emit_law_steps, jet_fire_count, law_plans, law_step_counts,
    law_steps_unattributed, reset_law_steps, set_jet_mode, set_law_plans, JetMode, Segment,
    SegmentCounts,
};
use x0k_plan::jets::register_for_module;
use x0k_plan::selfhost::compile_module;

/// The plan machine allocates on nearly every step, so this binary
/// allocates through jemalloc (x0k-plan's `jemalloc` feature says why).
#[cfg(all(unix, feature = "jemalloc"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

struct Args {
    seed: String,
    module: String,
    source: String,
    jets: bool,
    interpreted: bool,
    top: usize,
}

fn parse(argv: Vec<String>) -> Result<Args, String> {
    let mut positional = Vec::new();
    let mut jets = false;
    let mut interpreted = false;
    let mut top = 20usize;
    let mut rest = argv.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--jets" => jets = true,
            "--interpreted" => interpreted = true,
            "--top" => {
                let n = rest.next().ok_or("--top wants a count")?;
                top = n.parse::<usize>().map_err(|e| format!("--top {n}: {e}"))?;
            }
            _ => positional.push(arg),
        }
    }
    let [seed, module, source] = <[String; 3]>::try_from(positional)
        .map_err(|_| "usage: law_profile <Compiler.plan> <Module.Name> <source.gls>".to_string())?;
    Ok(Args { seed, module, source, jets, interpreted, top })
}

fn main() -> Result<(), String> {
    let args = parse(std::env::args().skip(1).collect())?;
    let seed = fs::read_to_string(&args.seed).map_err(|e| format!("{}: {e}", args.seed))?;
    let source = fs::read_to_string(&args.source).map_err(|e| format!("{}: {e}", args.source))?;
    let compiler = load_module(&seed).map_err(|e| e.to_string())?;

    clear_jets();
    if args.jets {
        let bound = register_for_module(&compiler);
        if !bound.missing.is_empty() {
            return Err(format!("jets did not bind: {:?}", bound.missing));
        }
        set_jet_mode(JetMode::On);
    }
    if args.interpreted {
        set_law_plans(false);
    }

    // The window is the compile and nothing else: loading the seed above
    // reduces too, and charging that to the module under measurement would
    // put a constant in every row.
    // And it is one segment, so nothing the load left behind is shared into
    // it: the steps are the compile's own, whatever ran on this thread first.
    reset_law_steps();
    let started = std::time::Instant::now();
    let segment = Segment::open();
    let compiled = compile_module(&compiler, &source, &args.module).map_err(|e| e.to_string())?;
    let counts = segment.finish("ok").map(|report| report.counts).unwrap_or(SegmentCounts::ZERO);
    let elapsed = started.elapsed();

    emit_law_steps(args.top);

    let rows = law_step_counts();
    let total: u64 = rows.iter().map(|(_, steps, _)| steps).sum();
    let mut out = io::stdout().lock();
    let write = |out: &mut dyn Write, line: String| -> Result<(), String> {
        writeln!(out, "{line}").map_err(|e| e.to_string())
    };
    write(&mut out, format!(
        "module={} source_bytes={} asm_bytes={} jets={} plans={} jet_fires={} laws={} steps={} \
         unattributed={} segment_steps={} interior_steps={} seconds={:.2}",
        args.module,
        source.len(),
        compiled.assembler.len(),
        args.jets,
        law_plans(),
        jet_fire_count(),
        rows.len(),
        total,
        law_steps_unattributed(),
        counts.steps,
        counts.interior_steps,
        elapsed.as_secs_f64(),
    ))?;
    for (law, steps, entries) in rows.into_iter().take(args.top) {
        let share = if total == 0 { 0.0 } else { steps as f64 * 100.0 / total as f64 };
        write(&mut out, format!("{share:6.2}%  {steps:>12}  entries={entries:>10}  {law}"))?;
    }
    Ok(())
}
```


### Normalizing: the Eval arm

Nats, pins and laws are their own normal form: `E` returns each as it
stands. An application asks the arity question: saturated goes to exec
(with a frame that re-evaluates the result, because one reduction step
rarely lands on a normal form); unsaturated normalizes its halves behind a
frame that reuses the original allocation when nothing changed — the
sharing-preservation half of the parity contract — and retries only if
either moved. `sum`'s outermost step takes the saturated path
immediately:

<a name="chunk-machine-eval-arm"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#machine-eval-arm`</sub>

```rust {#machine-eval-arm}
Work::Eval { v, depth } => {
    if depth > DEPTH_LIMIT {
        return Err(EvalError::ResourceLimit {
            resource: "BPLAN evaluator depth",
            limit: DEPTH_LIMIT,
        });
    }
    match &*v {
        // `E[o] = o` — the spec's E has exactly three cases, and only the
        // application one recurses. A nat, a pin and a law are each returned
        // as themselves; nothing reduces a pin's interior or a law's name and
        // body. This evaluator used to normalize into all three, which is
        // more work than the rules license and is observable: it can turn a
        // value into an error (D-007; `v44`'s pin holds such a value, and
        // `v27`, the first vector to show it, no longer decodes: D-034).
        Val::Nat(_) | Val::Pin { .. } | Val::Law { .. } => vals.push(v.clone()),
        // `E[<>] = E[<>]` — the spec loops here forever. A loop nobody can
        // observe is worth reifying, and marduk does the same
        // (`PlanLoop: E: hole encountered`). Refusing is the *point* of the
        // variant: without it, a reference to an unfilled let slot fell out
        // of range and came back as its own de Bruijn index (D-014).
        Val::Hol => return Err(EvalError::HoleEncountered("E")),
        Val::App(f, x) => {
            // Consult before doing any work; record after (`K::Memo`).
            // Applications are the only shape `E` recurses into, so this is
            // the whole of the sharing fix — a nat, pin or law is already its
            // own normal form and costs nothing to re-return.
            // A hit has to prove the node it remembers is this one: the
            // key is an address, and a dead node's address is reusable.
            // Every entry holds a weak handle on its key, so a node nothing
            // holds weakly has no entry, and its lookup is skipped.
            let held_weakly = Rc::weak_count(&v) > 0;
            if let Some((held, hit)) = memo.entries.get(&Rc::as_ptr(&v)).filter(|_| held_weakly) {
                match held.upgrade() {
                    Some(alive) if Rc::ptr_eq(&alive, &v) => {
                        let hit = hit.clone();
                        vals.push(hit);
                        tally.memo_hits += 1;
                        continue;
                    }
                    _ => {
                        memo.entries.remove(&Rc::as_ptr(&v));
                    }
                }
            }
            tally.memo_misses += 1;
            push_memo(work, v.clone(), tally.steps);
            if spines.arity_is_one(Some(&v), f) {
                work.push(Work::K(K::EvalResult { depth }));
                work.push(Work::Exec {
                    f: f.clone(),
                    x: x.clone(),
                });
            } else {
                // `E[o:(f x)] = Ef; Ho(Af)` — the HEAD is evaluated and the
                // ARGUMENT is not. `Hoa = o` for any arity but one returns
                // the application, so nothing in the rule set ever reaches
                // `x`. Forcing it here was legacy behaviour, and it is
                // observable: it changes termination, not just the printed
                // form (adjudication D-003, `v25_omega_stuck_arg`).
                let f = f.clone();
                work.push(Work::K(K::AppDone {
                    orig: v.clone(),
                    depth,
                }));
                work.push(Work::Eval {
                    v: f,
                    depth: depth + 1,
                });
            }
        }
    }
}
```

### Executing: the Apply and Exec arms

Exec used to be where an anti-optimization lived, and the shape of its
removal is worth keeping. A law calling itself in tail position is a
loop, and this machine runs it as one — constant space, no frames. The
*parity oracle* could not: every `_bexec` in CPython is a real stack
frame, so a tail loop there dies with `RecursionError`. To fail in kind,
each exec pushed `K::FrameEnd` — a frame that did nothing except *exist*,
occupying one work-stack slot per live exec nesting so `WORK_STACK_LIMIT`
would trip where `sys.recursionlimit` did.

The old prose defended it: removing the marker "would make this evaluator
strictly more capable — and silently non-conformant, the worse of the
two." That reasoning holds only while the parity target *is* the
definition of conformance. Against `SPEC.txt` it inverts. The spec says
which value a term reduces to; it says nothing about native stack, and a
machine that arrives at the same value in constant space has disobeyed
nothing. The marker is gone.

The rest of the arm flattens the spine and dispatches on the head: pinned
opcode to the primitive table, law (pinned or bare) to the body
interpreter. Every saturated application arrives with exactly one pending
argument — the `x` of the `(f x)` that saturated — so the frame carries it
bare rather than in a vector. And the spine is unwound straight into the
environment the body will read, `[last_arg, …, first_arg, self]`: walking
from the outermost application meets the arguments last-first, which is
already that order, so the law is appended and the vector becomes the
environment — one allocation where flattening, splicing and reversing would
take three. De Bruijn index `n`
reaches `self`, the recursion slot `sum`'s fold rides. Only the rarer
consumers want application order, and they reverse for themselves: an
opcode's dispatch here, a jet's arguments at the seam.

<a name="chunk-machine-apply-exec-arms"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#machine-apply-exec-arms` · assembles [exec-enter-law](#chunk-exec-enter-law)</sub>

```rust {#machine-apply-exec-arms}
Work::Apply { f, x } => {
    if spines.arity_is_one(None, &f) {
        work.push(Work::Exec { f, x });
    } else {
        vals.push(app(f, x));
    }
}
Work::Exec { mut f, x } => {
    // Flatten the application spine (the recursive App arm) straight
    // into the environment a law body reads: arguments last-first,
    // the law itself appended below.
    let mut env: Vec<V> = spare_envs.pop().unwrap_or_else(|| Vec::with_capacity(8));
    env.push(x);
    while let Val::App(g, x) = &*f {
        env.push(x.clone());
        if env.len() > WORK_STACK_LIMIT {
            return Err(EvalError::ResourceLimit {
                resource: "saturated application arguments",
                limit: WORK_STACK_LIMIT as u64,
            });
        }
        f = g.clone();
    }
    match &*f {
        Val::Pin { inner, .. } => match &**inner {
            Val::Nat(n) => {
                env.reverse();
                let elided = dispatch_op(n, &env, work, vals)?;
                // What the opcode needs it has cloned, so the vector is kept
                // for the next saturated application, as a law's is.
                env.clear();
                if env.capacity() <= SPARE_ENV_CAPACITY && spare_envs.len() < SPARE_ENVS_KEPT {
                    spare_envs.push(env);
                }
                if elided > 0 {
                    // The layers `evaluate_spine` answered, charged as the
                    // walk would have charged them.
                    tally.steps = tally.steps.saturating_add(elided);
                    tally.memo_misses += (elided - 1) / 3;
                    #[cfg(feature = "observability")]
                    for _ in 0..elided {
                        law_profile_charge(law_stack.last().copied());
                    }
                    // A pausing run finishes the step and stops before
                    // the next, where its stacks are whole.
                    if tally.steps > budget && !pausable {
                        return Err(EvalError::ResourceLimit {
                            resource: "run step budget",
                            limit: budget,
                        });
                    }
                }
            }
            Val::Law { arity: a, body, .. } => {
                // The jet seam: bplan consults its registry exactly here,
                // when a pinned law saturates. Registry-empty (the
                // default) short-circuits to the interpreted body.
                let jetted = seam_of(try_jet(&f, &env, memo, tally, budget), pausable, tally, budget)?;
                let Some(jetted) = retry_if_asked(work, &f, &env, jetted) else { continue };
                if let Jetted::Fired(jet_val) = jetted {
                    tally.jet_fires += 1;
                    vals.push(jet_val);
                } else {
                    let n = usize::try_from(a).map_err(|_| {
                        EvalError::IntegerOutOfRange {
                            context: "judge law arity",
                            value: a.to_string(),
                        }
                    })?;
                    env.push(f.clone());
                    let law: &V = inner;
                    <<exec-enter-law>>
                }
            }
            // A pin holding neither a law nor a nat: `X` has no rule for
            // it. Since D-034 no decoder builds one whose interior is a
            // redex, so an application reaching here is in WHNF (v41), or
            // was built in Rust rather than decoded.
            other => return err(format!("_bexec: bad pin content {other:?}")),
        },
        Val::Law { arity: a, body, .. } => {
            // A law applied bare — how a module calls a binding another
            // module defines — is its pin's function, so it answers to its
            // pin's jet.
            let jetted = seam_of(try_bare_jet(&f, &env, memo, tally, budget), pausable, tally, budget)?;
            let Some(jetted) = retry_if_asked(work, &f, &env, jetted) else { continue };
            if let Jetted::Fired(jet_val) = jetted {
                tally.jet_fires += 1;
                vals.push(jet_val);
                continue;
            }
            let n = usize::try_from(a).map_err(|_| EvalError::IntegerOutOfRange {
                context: "judge law arity",
                value: a.to_string(),
            })?;
            env.push(f.clone());
            let law: &V = &f;
            <<exec-enter-law>>
        }
        other => return err(format!("_bexec: not executable {other:?}")),
    }
}
```

Both law heads end in the same place: the environment is built, and the
body is built from the law's compiled plan in this step (see "Compiled law
plans" below). Only with plans switched off, for a comparison, is it handed
to `Judge` to interpret instead. The plan's arm charges the steps the
interpreted arms would have taken, so `steps` — and
with it the memo's admission test, the nested-run budget and the profiler's
rows — reads the same in both forms. A nested run whose budget runs out
inside a body refuses as the interpreter's does, and the law's row takes
what the run counted, as every charge in the profiler does ("Which law is
the loop spending itself in?"):

<a name="chunk-exec-enter-law"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#exec-enter-law`</sub>

```rust {#exec-enter-law}
tally.law_calls += 1;
match build_from_plan(law, n, body, &mut env, vals)? {
    Some(charged) => {
        tally.steps = tally.steps.saturating_add(charged);
        if tally.steps > budget && !pausable {
            // The row takes what the run counted, as every step is charged
            // as it is counted. The interpreted arms would have stopped one
            // step past the budget, so a run its budget stops counts
            // differently in the two forms, and its rows with it.
            #[cfg(feature = "observability")]
            law_profile_charge_row(law_profile_enter(law), charged);
            return Err(EvalError::ResourceLimit {
                resource: "run step budget",
                limit: budget,
            });
        }
        #[cfg(feature = "observability")]
        {
            let row = law_profile_enter(law);
            law_profile_charge_row(row, charged);
            open_law_frame(work, &mut law_stack, row, false);
        }
        // The built body holds what it read; the vector is kept for the
        // next saturated application.
        env.clear();
        if env.capacity() <= SPARE_ENV_CAPACITY && spare_envs.len() < SPARE_ENVS_KEPT {
            spare_envs.push(env);
        }
    }
    None => {
        let env = Rc::new(env);
        #[cfg(feature = "observability")]
        open_law_frame(work, &mut law_stack, law_profile_enter(law), true);
        work.push(Work::Judge {
            n,
            env,
            // The knotted body is the law's own, built for this call because
            // nothing keeps it: a planned call builds it once, into the plan,
            // so neither path counts it (`value::uncounted`).
            body: crate::value::uncounted(|| knotted_body(law, n, body)),
        });
    }
}
```

### The law-body language: Judge and Kal

A law body is a tiny language of four forms, and these two arms are its
interpreter. `(1 v k)` is a let: judge computes `v` (a full
sub-computation via kal), extends the environment, and continues into `k`
with the binding count bumped. Everything else falls to kal: a nat in
range is a de Bruijn reference into the environment (out-of-range nats
are themselves — literals by fiat); `(0 f x)` applies within the body;
`(0 x)` quotes; anything else is a constant. `sum`'s body is exactly this
language — its recursive call is a `(0 self t)` node whose `self` slot
kal reads from the environment the Exec arm built:

<a name="chunk-machine-law-body-arms"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#machine-law-body-arms`</sub>

```rust {#machine-law-body-arms}
Work::Judge { n, env, body } => {
    // `Baneb(1 _ k) = Ek; B[a,n+1,(e <>),b,k]` is a PRE-PASS: it walks the
    // whole let spine first, extending the environment with a HOLE per let
    // and bumping `n` for each, *without* evaluating any bound value. Only
    // then does `L` fill the slots in order. That ordering is the whole
    // point — it is what puts a let in scope for its own value and for its
    // siblings, i.e. what makes these bindings recursive.
    //
    // This used to unwind one let at a time, growing the environment as each
    // value was computed. Sequential unwinding is correct for a reference to
    // an EARLIER let and silently wrong for a reference to the current or a
    // later one: the slot did not exist, so the reference fell out of range
    // and `Rnex = x` returned it as a literal nat (D-014).
    //
    // The body arrives knotted (see "A let ties its knot"): its lets are in
    // dependency order, so the only reads of an unfilled slot left are reads
    // of an alias-only slot, which is a hole in `L` too.
    let mut lets = Vec::new();
    let mut cur = body;
    while let Val::App(f, k) = &*cur.clone() {
        match &**f {
            Val::App(ff, v) if nat_is(ff, 1) => {
                lets.push(v.clone());
                cur = k.clone();
            }
            _ => break,
        }
    }
    if lets.is_empty() {
        work.push(Work::Kal { n, env, body: cur });
    } else {
        let m = lets.len();
        let mut holed = Vec::with_capacity(env.len() + m);
        holed.resize(m, Rc::new(Val::Hol));
        holed.extend(env.iter().cloned());
        let env = Rc::new(holed);
        let n = n + m;
        // The i-th let (1-based) fills slot `m - i`, so its reference
        // `n_outer + i` resolves there: `Ie(n - (n_outer + i)) = Ie(m - i)`.
        // Slots are filled in order, one `JudgeLet` step each — later values
        // see earlier bindings filled and everything after them still a hole,
        // which is exactly what `L` does. The lets still to fill are kept
        // last-first so the next is a pop.
        let first = lets[0].clone();
        let rest: Vec<V> = lets[1..].iter().rev().cloned().collect();
        work.push(Work::K(K::JudgeLet(Box::new(JudgeLetFrame {
            n,
            env: env.clone(),
            slot: m - 1,
            rest,
            body: cur,
        }))));
        work.push(Work::Kal {
            n,
            env,
            body: first,
        });
    }
}
Work::Kal { n, env, body } => match &*body {
    Val::Nat(b) => match b.to_usize() {
        Some(bi) if bi <= n => {
            let index = n - bi;
            vals.push(value_at(env.as_slice(), index, "law environment")?.clone());
        }
        _ => vals.push(body.clone()),
    },
    Val::App(f, x) => {
        if let Val::App(ff, fx) = &**f {
            if nat_is(ff, 0) {
                // A closed data spine is one constant of the body, built at
                // once and charged as this one visit (see `closed_spine`).
                // Uncounted: a plan holds the spine as a constant built once.
                if let Some(spine) = crate::value::uncounted(|| closed_spine(&body, n)) {
                    vals.push(spine);
                    continue;
                }
                // (0 f x): apply within the body; kf first.
                let (fx, x) = (fx.clone(), x.clone());
                work.push(Work::K(K::KalApp));
                work.push(Work::Kal {
                    n,
                    env: env.clone(),
                    body: x,
                });
                work.push(Work::Kal { n, env, body: fx });
                continue;
            }
        }
        if nat_is(f, 0) {
            // (0 x): quote.
            vals.push(x.clone());
        } else {
            vals.push(body.clone());
        }
    }
    _ => vals.push(body.clone()),
},
```

### A let ties its knot

`Judge` fills the slots in source order, and a value that reads a slot not
yet filled reads the hole. That is not what `L` does. `L` fills a slot with
`Iei#Rnev`, an update **in place** of the hole node itself, and every
reference that captured the hole shares that node. So a reference reached
later sees the filled value, never the placeholder:

- **A forward reference reads the sibling's value.** In
  `let a = b; let b = 5; in a`, `a` captured `b`'s hole, and the update that
  fills `b` fills what `a` holds. The answer is `5`. reaver and the spec's
  own `Plan.hs` both say `5`. This machine refused it as `E: hole
  encountered` until 2026-10-03, and a clause asserted the refusal.
- **A self-reference ties a cycle.** In `let x = (0 x)`, the update makes
  the node `x` holds into `(0 x)`. The value is cyclic and infinite, its
  weak head is `(0 …)`, and only a walk that goes all the way down (a normal
  form, the data codec) fails to end. This machine returned `(0 <>)`: a
  hole escaped into a weak head normal form, and the seed codec, correctly,
  would not save it (`differ --fuzz-pure`, 18 seeds of 20, found by the
  round-trip lane).
- **A slot that is only an alias of itself stays a hole.** In `let x = x`,
  or `let x = y; let y = x`, the update writes the hole into itself, and
  `E[<>] = E[<>]` still loops. That refusal is right (D-014, `v36`). But
  `E` only loops on what it evaluates: in `let x = x; in (3 x 2)` the spec's
  weak head is `(3 <> 2)`, a hole under a stuck head, and no seed can hold
  it.

Values are immutable here, so there is no node to update, and this machine
gets the same answers by construction instead. Building a let's value is a
pure construction. `R` evaluates nothing it reads from the environment, so
the order in which the slots are filled changes no value, only which reads
find a hole. The machine fills them in **dependency order**, each value
after the lets it reads. Any acyclic set of lets then reads no hole at all,
and a body whose lets only read earlier ones keeps its source order, its
graph and its steps exactly.

What remains are cycles. A read that closes one, a read of a slot that is
open further up the same fill, cannot be given the finished value: the
value contains it. It is given a **knot** instead, an unevaluated
application that rebuilds the slot when something evaluates it. For each
slot a cycle closes on, the machine makes one law `F_t`. `F_t` has the
original law's lets and returns slot `t`. Its arguments are the knot laws
`F_1 … F_K`, then the original law's `self`, then the original arguments, so
that its own cycle-closing reads can build the next knot from what it was
given. A law never contains itself. The original body quotes the `F`s, and
an `F` holds no law at all. Evaluating a knot runs `F_t`, which builds the
same lets and returns slot `t`'s value with fresh knots one turn further
down. Under `E` that is the cyclic graph, one turn at a time: `Elim` and
every primitive evaluate their scrutinee, which unrolls exactly the turn
they look at, and a walk to the bottom unrolls until a depth or budget limit
stops it, where the spec's walk never stops. The knot is the one place the
two graphs differ in shape. It is an ordinary redex, so a weak head normal
form that holds one saves as a seed, while the spec's cycle has no finite
serialization at all. What the seed codec writes for such a value is the
constructed form, as D-022 has it for every redex.

Which slots are only aliases is decided before any of this. A slot whose
value is a bare reference to another slot, followed from slot to slot until
it comes back around without reaching a value, is a hole. Read bare, as the
whole of a let's value or the whole body, it stays a read of the hole: the
body is evaluated where it stands and refuses as before, and an alias of a
hole is a hole. Read anywhere else, where it would be built into a value,
it gets a knot like any other, and its knot law returns the hole bare, so
evaluating the knot refuses exactly as evaluating the hole would. No hole
reaches a value this way, and `v36`'s refusal is the same refusal.

The transformation is done once per law, to the body. `Judge` and the
compiled plan both run the transformed body, so the two forms still build
the same graph and charge the same steps. A body with no forward reads and
no cycles through a value is returned as itself, the same allocation, so
nothing about such a law changes. The reads are found as `Kal` finds them:
a nat in range is a reference, `(0 f x)` is entered, and a quote or any
other constant reads nothing. Every walk is iterative, for the reason every
walk over a body is.

<a name="chunk-let-knot"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#let-knot`</sub>

```rust {#let-knot}
/// A law body's let spine: the bound values, outermost first, and the body
/// they scope over.
fn let_spine(body: &V) -> (Vec<V>, V) {
    let mut lets = Vec::new();
    let mut cur = body.clone();
    while let Val::App(f, k) = &*cur {
        match &**f {
            Val::App(ff, v) if nat_is(ff, 1) => lets.push(v.clone()),
            _ => break,
        }
        cur = k.clone();
    }
    (lets, cur)
}

/// The let `node` reads through slot reference `b`, as a let index
/// (outermost let = 0), when `b` is one. `n` is arity plus lets, `m` lets.
fn let_read(b: &Nat, n: usize, m: usize) -> Option<usize> {
    let h = n.checked_sub(b.to_usize().filter(|&b| b <= n)?)?;
    (h < m).then(|| m - 1 - h)
}

/// The lets `value` reads, in the order `Kal` visits them, each
/// application read through once (see "Every walk is sharing-aware"): a
/// shared subterm met again could only repeat reads already listed, in the
/// same order, and the fill order and the knot search both ignore a repeat.
fn let_reads(value: &V, n: usize, m: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut todo = vec![value];
    let mut read: std::collections::HashSet<*const Val, PtrHash> = std::collections::HashSet::default();
    while let Some(node) = todo.pop() {
        match &**node {
            Val::Nat(b) => out.extend(let_read(b, n, m)),
            Val::App(f, x) => {
                if let Val::App(ff, fx) = &**f {
                    if nat_is(ff, 0) && read.insert(Rc::as_ptr(node)) {
                        todo.push(x);
                        todo.push(fx);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The order to fill the lets in: depth first from each let in source
/// order, a let after everything it reads. A read of a let still open on
/// the walk closes a cycle and does not wait for it.
fn let_fill_order(reads: &[Vec<usize>]) -> Vec<usize> {
    const NEW: u8 = 0;
    const OPEN: u8 = 1;
    const DONE: u8 = 2;
    let m = reads.len();
    let mut state = vec![NEW; m];
    let mut order = Vec::with_capacity(m);
    for root in 0..m {
        if state[root] != NEW {
            continue;
        }
        state[root] = OPEN;
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(top) = stack.last_mut() {
            let (i, k) = *top;
            match reads[i].get(k) {
                Some(&j) => {
                    top.1 += 1;
                    if state[j] == NEW {
                        state[j] = OPEN;
                        stack.push((j, 0));
                    }
                }
                None => {
                    state[i] = DONE;
                    order.push(i);
                    stack.pop();
                }
            }
        }
    }
    order
}

/// Whether a read of a let needs its knot. A slot a cycle closes on needs
/// it where it is still open (`pos >= at`). A hole needs it wherever a hole
/// would be built into a value; read bare, as the whole of a let's value or
/// of the body, it is evaluated where it stands, or it is an alias of it,
/// and stays the hole.
fn knot_read(hole: bool, bare: bool, pos: usize, at: usize) -> bool {
    if hole {
        !bare
    } else {
        pos >= at
    }
}

/// How one body of the knotted family is written: the original law's
/// (`family` holds the knot laws, quoted in place) or a knot law's
/// (`family` is `None`, and the knot laws arrive as its first arguments).
struct KnotWriter<'a> {
    arity: usize,
    m: usize,
    n: usize,
    /// Fill position of each let, by let index.
    pos: &'a [usize],
    /// Each let's knot law, by let index, as an index into the family.
    knot: &'a [Option<usize>],
    /// Whether each let, by let index, is only an alias of a hole.
    hole: &'a [bool],
    k: usize,
    family: Option<&'a [V]>,
}

impl KnotWriter<'_> {
    /// How far a knot law's references sit above the original's: the
    /// family and the original law's `self` come in as arguments.
    fn shift(&self) -> usize {
        if self.family.is_some() {
            0
        } else {
            self.k + 1
        }
    }

    fn quote(v: V) -> V {
        app(nat_u(0), v)
    }

    fn apply0(f: V, x: V) -> V {
        app(app(nat_u(0), f), x)
    }

    /// A reference to let `j`'s slot, at its fill position.
    fn slot_ref(&self, j: usize) -> V {
        let h = self.m - 1 - self.pos[j];
        nat_u((self.n + self.shift() - h) as u64)
    }

    /// The knot for family member `q`: `F_q` applied to the family, the
    /// original law's `self` and its arguments in application order.
    fn knot_expr(&self, q: usize) -> V {
        let mut acc = match self.family {
            Some(family) => {
                let mut acc = Self::quote(family[q].clone());
                for f in family {
                    acc = Self::apply0(acc, Self::quote(f.clone()));
                }
                Self::apply0(acc, nat_u(0))
            }
            None => {
                let mut acc = nat_u(q as u64 + 1);
                for r in 1..=self.k {
                    acc = Self::apply0(acc, nat_u(r as u64));
                }
                Self::apply0(acc, nat_u(self.k as u64 + 1))
            }
        };
        for p in 1..=self.arity {
            acc = Self::apply0(acc, nat_u((self.shift() + p) as u64));
        }
        acc
    }

    /// A nat of the body, read while filling position `at` (`m` for the
    /// body the lets scope over). `bare` when the nat is the whole of a
    /// let's value or of the body.
    fn nat(&self, node: &V, b: &Nat, at: usize, bare: bool) -> V {
        if let Some(j) = let_read(b, self.n, self.m) {
            return match self.knot[j] {
                Some(q) if knot_read(self.hole[j], bare, self.pos[j], at) => self.knot_expr(q),
                _ => self.slot_ref(j),
            };
        }
        match b.to_usize().filter(|&b| b <= self.n) {
            // An argument or `self`.
            Some(b) if self.shift() > 0 => nat_u((b + self.shift()) as u64),
            // A literal: in a knot law the slot range is wider, so quote it.
            None if self.shift() > 0 => Self::quote(node.clone()),
            _ => node.clone(),
        }
    }

    /// `node` rewritten for this body, filling position `at`. Each
    /// application is rewritten once and its rewrite shared wherever the
    /// body shares it (see "Every walk is sharing-aware"): the rewrite is an
    /// expression, which `Kal` and a plan read and never hand out as a
    /// value, so its sharing is not observable, and without it a body that
    /// shares a subterm is rebuilt as the tree it spells.
    fn write(&self, node: &V, at: usize) -> V {
        if let Val::Nat(b) = &**node {
            return self.nat(node, b, at, true);
        }
        enum Step<'v> {
            Visit(&'v V),
            Build(&'v V),
        }
        let mut todo = vec![Step::Visit(node)];
        let mut built: Vec<V> = Vec::new();
        let mut written: std::collections::HashMap<*const Val, V, PtrHash> = std::collections::HashMap::default();
        while let Some(step) = todo.pop() {
            match step {
                Step::Build(node) => {
                    let x = built.pop();
                    let f = built.pop();
                    if let (Some(f), Some(x)) = (f, x) {
                        let rewritten = Self::apply0(f, x);
                        written.insert(Rc::as_ptr(node), rewritten.clone());
                        built.push(rewritten);
                    }
                }
                Step::Visit(node) => match &**node {
                    Val::Nat(b) => built.push(self.nat(node, b, at, false)),
                    Val::App(f, x) => match &**f {
                        Val::App(_, _) if written.contains_key(&Rc::as_ptr(node)) => {
                            built.push(written[&Rc::as_ptr(node)].clone());
                        }
                        Val::App(ff, fx) if nat_is(ff, 0) => {
                            todo.push(Step::Build(node));
                            todo.push(Step::Visit(x));
                            todo.push(Step::Visit(fx));
                        }
                        _ => built.push(node.clone()),
                    },
                    _ => built.push(node.clone()),
                },
            }
        }
        built.pop().unwrap_or_else(|| node.clone())
    }

    /// The let spine in fill order, over `tail`.
    fn body(&self, lets: &[V], order: &[usize], tail: V) -> V {
        let mut body = tail;
        for (at, &i) in order.iter().enumerate().rev() {
            body = app(app(nat_u(1), self.write(&lets[i], at)), body);
        }
        body
    }
}

/// `body` (a law of `arity` named `name`) with its lets filled in
/// dependency order and every cycle through a value closed by a knot;
/// `None` when that is the body itself.
fn tie_let_knots(arity: usize, name: &V, body: &V) -> Option<V> {
    let (lets, tail) = let_spine(body);
    let m = lets.len();
    if m == 0 {
        return None;
    }
    let n = arity + m;
    let reads: Vec<Vec<usize>> = lets.iter().map(|v| let_reads(v, n, m)).collect();
    let order = let_fill_order(&reads);
    let mut pos = vec![0; m];
    for (at, &i) in order.iter().enumerate() {
        pos[i] = at;
    }
    // A slot that is only an alias, followed around without reaching a
    // value, stays a hole.
    let alias: Vec<Option<usize>> = lets
        .iter()
        .map(|v| match &**v {
            Val::Nat(b) => let_read(b, n, m),
            _ => None,
        })
        .collect();
    let hole: Vec<bool> = (0..m)
        .map(|j| {
            let mut at = j;
            for _ in 0..=m {
                match alias[at] {
                    Some(next) => at = next,
                    None => return false,
                }
            }
            true
        })
        .collect();
    // The slots that need a knot, each with its knot law: a slot a cycle
    // closes on, and a hole read anywhere but bare.
    let mut knot = vec![None; m];
    let mut targets = Vec::new();
    let mut need = |j: usize, bare: bool, at: usize, knot: &mut Vec<Option<usize>>| {
        if knot[j].is_none() && knot_read(hole[j], bare, pos[j], at) {
            knot[j] = Some(usize::MAX);
            targets.push(j);
        }
    };
    for &i in &order {
        let bare = alias[i].is_some();
        for &j in &reads[i] {
            need(j, bare, pos[i], &mut knot);
        }
    }
    let tail_bare = matches!(&*tail, Val::Nat(b) if let_read(b, n, m).is_some());
    for j in let_reads(&tail, n, m) {
        need(j, tail_bare, m, &mut knot);
    }
    let in_order = order.iter().enumerate().all(|(at, &i)| at == i);
    if targets.is_empty() && in_order {
        return None;
    }
    targets.sort_by_key(|&j| pos[j]);
    for (q, &j) in targets.iter().enumerate() {
        knot[j] = Some(q);
    }
    let k = targets.len();
    let knots = KnotWriter {
        arity,
        m,
        n,
        pos: &pos,
        knot: &knot,
        hole: &hole,
        k,
        family: None,
    };
    let family: Vec<V> = targets
        .iter()
        .map(|&t| {
            let tail = knots.slot_ref(t);
            law(
                num_bigint::BigUint::from(arity + k + 1),
                name.clone(),
                knots.body(&lets, &order, tail),
            )
        })
        .collect();
    let original = KnotWriter {
        family: Some(&family),
        ..knots
    };
    let tail = original.write(&tail, m);
    Some(original.body(&lets, &order, tail))
}

/// The body `law` executes: its own, with its let knots tied.
fn knotted_body(law: &V, arity: usize, body: &V) -> V {
    match &**law {
        Val::Law { name, .. } => tie_let_knots(arity, name, body).unwrap_or_else(|| body.clone()),
        _ => body.clone(),
    }
}
```

### Compiled law plans

`Judge` and `Kal` read a law's body encoding on every call. Each entry walks
the let spine again to count its holes, asks every node again whether it
is a reference, an application, a quote or a constant, and turns every
answer into a work item that the loop pushes, pops and dispatches. None of
those answers can change between calls. A law is immutable and so is its
body, so what `R` builds from a body is a fixed shape into which only the
arguments are plugged. The re-reading is also half of the machine's
steps. In a jetless `kernel.gls` compile the profiler's rows count exactly
these arms and nothing else, and they come to 81.9 M of the compile's
160.0 M steps (see "Which law is the loop spending itself in?" above).
Compiling those arms away saves about a fifth of the time, not half, and
the measurements below say why.

So the first time a law is entered it is compiled into a **plan**: a
postfix program over the law's environment. The program pushes the nodes
`Kal` would push, in the order `Kal` would push them, in one straight pass
with no dispatch on the encoding. `sum`'s recursive call `(0 self t)`
becomes three instructions: push the self slot, push the slot `t` names,
build the application. The plan is the interpreter's reading of the body,
done once and kept.

The plan's contract is the interpreter's, and it is exact:

- **The same graph.** Every `(0 f x)` becomes a fresh application node,
  except a closed data spine, which a plan builds once and shares (see "A
  closed data spine is one constant" below). Every reference yields the
  environment's own value, and every constant or quote yields the body's
  own node. These are the same allocations the
  arms above make, so the sharing and identity everything downstream sees
  (the memo, the seed codec) are unchanged.
- **Built, never performed.** Nothing a plan constructs is executed where
  it is built. Laziness is semantics (D-015), and the caller's
  `K::EvalResult` evaluates whatever the body selects, exactly as it does
  after `Kal`.
- **The same knots.** A let is in scope for its own value and for its
  siblings' values. Both forms run the body as "A let ties its knot" above
  rewrites it, so they fill the slots in the same order, close the same
  cycles with the same knots, and leave the same alias-only slots holes.
- **The same steps.** A plan charges, all at once, the count the
  interpreted arms would have charged for the same body: one for `Judge`,
  one per `Kal` visit, one per `KalApp`, and one per `JudgeLet`. That
  count is fixed by the body, so it is computed when the plan is compiled.
  The one exception is a run stopped by the work-stack guard. It is
  refused in both forms, but a plan checks the guard once, before it
  builds, while the interpreter checks it on every step, so the two forms
  stop at different step counts. The guard is engine policy, and the
  contract for it is agreement in kind.

The last clause is a choice, and it is what lets the two forms be compared
at all. `steps` decides which nodes clear `MEMO_MIN_STEPS`, when a nested
run's budget bites, and what every profiler row says. A plan that charged
one step would admit different memo entries, and so share differently and
fire a different number of jets under a budget, which would make it a
different machine to measure. Because the charge is the same, a step count
is the same number in both forms. Only the step *positions* inside a body's
construction differ, and those have no plan-mode counterpart. That is the
jet rule of `graded-introspection` §4 applied again: a position is recorded
with its machine configuration, and the interior of a plan, like the
interior of a jet, is reachable only by re-running the segment with plans
off.

A plan is written in four instructions and runs over two stacks. The
environment is the vector
the Exec arm unwound, with the let slots appended at its end rather than
in front, so entering a law costs no copy. The machine's own value stack
holds the partial results:

<a name="chunk-plan-ops"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-ops`</sub>

```rust {#plan-ops}
/// One instruction of a compiled law body, executed in postfix order.
enum PlanOp {
    /// Push the environment's value at this index (a de Bruijn reference,
    /// resolved when the plan is compiled).
    Ref(usize),
    /// Push this node itself: a constant of the body, or the subterm a
    /// quote protects. The body's own allocation, so identity survives.
    Const(V),
    /// Pop `x`, pop `f`, push a fresh `(f x)` — what `K::KalApp` builds.
    App,
    /// Pop a let's value into its slot.
    Fill(usize),
}

/// A law body compiled once: what `Judge` and `Kal` build from it, with
/// the reading of the encoding already done.
struct LawPlan {
    /// Let slots appended to the environment before the code runs.
    lets: usize,
    code: Box<[PlanOp]>,
    /// Steps the interpreted arms charge for this body.
    steps: u64,
    /// Deepest the value stack grows while the code runs.
    depth: usize,
}
```

A plan is a tree walk over a graph, so it is bounded. A body may share a
subterm — nothing in PLAN stops `(0 e e)` from naming one `e` twice — and
`Kal` builds a fresh application at every visit, so a plan has to spell the
body as the tree it reads as, which for a body that doubles sixty-four times
is 2^64 instructions. Compiling one is not charged to the run (it is the
reading done once), so no step budget could stop it. Past `MAX_PLAN_STEPS`
the law keeps no plan and runs interpreted: identical in what it builds and
what it charges, slower, and stopped by a budget step by step like any other
run. Memoising the plan instead would share nodes `Kal` builds fresh, and the
seed codec would see the difference.

Compiling repeats `Judge`'s pre-pass and then `Kal`'s case split, and it
compiles each let's value followed by its `Fill`, then the body. The
interpreter's environment is `[holes…, last_arg, …, first_arg, self]` with
`n = arity + lets`. The plan's environment puts the holes after `self`, so
the resolved index moves while the reference itself does not:

<a name="chunk-plan-compile"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-compile`</sub>

```rust {#plan-compile}
/// The most steps a plan is compiled for. A body is a graph and a plan is
/// the tree it spells, so a body that shares its subterms can spell a plan
/// exponentially larger than itself; past this the law keeps no plan and
/// runs interpreted, where every step is charged as it is taken and a
/// budget can stop it (see "Every walk is sharing-aware"). No law this
/// repository compiles comes near it: `Compiler.plan`, all of it, is 1.4 MB
/// of text.
const MAX_PLAN_STEPS: u64 = 1 << 20;

/// `None` when the body spells more than `MAX_PLAN_STEPS`.
fn compile_law_plan(arity: usize, body: &V) -> Option<LawPlan> {
    let mut lets = Vec::new();
    let mut cur = body.clone();
    while let Val::App(f, k) = &*cur {
        match &**f {
            Val::App(ff, v) if nat_is(ff, 1) => lets.push(v.clone()),
            _ => break,
        }
        cur = k.clone();
    }
    let m = lets.len();
    let mut out = PlanOut {
        arity,
        m,
        n: arity.saturating_add(m),
        code: Vec::new(),
        steps: 1 + m as u64,
        depth: 0,
        max_depth: 0,
    };
    for (i, value) in lets.iter().enumerate() {
        out.tree(value)?;
        // The i-th let (from zero) fills interpreter slot m-1-i.
        out.emit(PlanOp::Fill(out.slot(m - 1 - i)));
    }
    out.tree(&cur)?;
    Some(LawPlan {
        lets: m,
        code: out.code.into_boxed_slice(),
        steps: out.steps,
        depth: out.max_depth,
    })
}
```

`tree` is `Kal`, run once, emitting instead of pushing. It is iterative for
the reason everything here is: a body is an arbitrarily deep tree, and
compiling it must not be the thing that overflows the native stack. Every
visit is charged as `Kal` charges it, and each application is charged once
more for the `KalApp` that builds it:

<a name="chunk-plan-tree"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-tree`</sub>

```rust {#plan-tree}
struct PlanOut {
    arity: usize,
    m: usize,
    n: usize,
    code: Vec<PlanOp>,
    steps: u64,
    depth: usize,
    max_depth: usize,
}

impl PlanOut {
    /// Where interpreter slot `h` (an index into `[holes…, env…]`) lives
    /// in the plan's `[env…, holes…]`.
    fn slot(&self, h: usize) -> usize {
        if h < self.m {
            self.arity + 1 + h
        } else {
            h - self.m
        }
    }

    fn emit(&mut self, op: PlanOp) {
        match op {
            PlanOp::Ref(_) | PlanOp::Const(_) => {
                self.depth += 1;
                self.max_depth = self.max_depth.max(self.depth);
            }
            PlanOp::App | PlanOp::Fill(_) => self.depth = self.depth.saturating_sub(1),
        }
        self.code.push(op);
    }

    /// `None` once the plan passes `MAX_PLAN_STEPS`.
    fn tree(&mut self, root: &V) -> Option<()> {
        enum Visit<'a> {
            Node(&'a V),
            Build,
        }
        let mut todo = vec![Visit::Node(root)];
        while let Some(item) = todo.pop() {
            let body = match item {
                Visit::Build => {
                    self.emit(PlanOp::App);
                    continue;
                }
                Visit::Node(body) => body,
            };
            self.steps += 1;
            if self.steps > MAX_PLAN_STEPS {
                return None;
            }
            let op = match &**body {
                Val::Nat(b) => match b.to_usize() {
                    Some(bi) if bi <= self.n => PlanOp::Ref(self.slot(self.n - bi)),
                    _ => PlanOp::Const(body.clone()),
                },
                Val::App(f, x) => match &**f {
                    Val::App(ff, fx) if nat_is(ff, 0) => match closed_spine(body, self.n) {
                        // A closed data spine is built here, once, and
                        // charged as the one visit `Kal` charges it.
                        Some(spine) => PlanOp::Const(spine),
                        None => {
                            self.steps += 1;
                            todo.push(Visit::Build);
                            todo.push(Visit::Node(x));
                            todo.push(Visit::Node(fx));
                            continue;
                        }
                    },
                    _ if nat_is(f, 0) => PlanOp::Const(x.clone()),
                    _ => PlanOp::Const(body.clone()),
                },
                _ => PlanOp::Const(body.clone()),
            };
            self.emit(op);
        }
        Some(())
    }
}
```

### A closed data spine is one constant

Some of what a law body builds reads nothing from its environment. The
commonest is the front of every match. `(<66> ("Elim" p l a z m o))` names
the primitive and its five handlers, and when no handler closes over a
local, everything but the scrutinee `o` is fixed by the body: the pin and
law arms are always the identity law, and the zero and successor arms
often capture nothing. A spine whose head is a nat never reduces, because
the head has arity zero, so such a prefix is data. Its value is the same
spine whichever call builds it.

The machine charges it as what it is, one constant. When `Kal` meets
`(0 f x)` it asks `closed_spine` first. The node qualifies when it is one to
`SPINE_KNOWN_LAYERS` body applications over a constant nat head (a quoted
nat, or one out of slot range), and every argument is a constant of the
body: a quote's content, a pin, a law, a literal. Then the spine is built
at once and the visit is its whole charge. A plan compiles the same node to
one `Const`, built when the plan is compiled and shared by every call.
That is the one place a plan's graph shares where the interpreter's is
fresh, and nothing can observe it: the node is data no reduction rewrites,
and at `SPINE_KNOWN_LAYERS` layers or fewer it is never a memo key (the
gateway reads it without a walk, and a walk of it spends less than
`MEMO_MIN_STEPS`). A match whose handlers are all closed costs 7 steps to
build — the gateway application, its pin, the hoisted spine applied to the
scrutinee, the scrutinee — where the spine built layer by layer costs 22.
One with an open handler still hoists `("Elim" p l a)`: 1 step where it
was 10.

An argument that is an application ends the prefix, even a closed one. It
may be a saturated call, which is a thunk and not data, and sharing a thunk
across calls would share its evaluation, which is a different machine. A
slot reference ends it too.

<a name="chunk-plan-closed-spine"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-closed-spine`</sub>

```rust {#plan-closed-spine}
/// What `Kal` answers for a body node that reads no slot and builds
/// nothing: a literal, a quote's content, or any other constant. `None`
/// for a slot reference and for an application `(0 f x)`.
fn body_constant(node: &V, n: usize) -> Option<V> {
    match &**node {
        Val::Nat(b) => match b.to_usize() {
            Some(bi) if bi <= n => None,
            _ => Some(node.clone()),
        },
        Val::App(f, x) => match &**f {
            Val::App(ff, _) if nat_is(ff, 0) => None,
            _ if nat_is(f, 0) => Some(x.clone()),
            _ => Some(node.clone()),
        },
        _ => Some(node.clone()),
    }
}

/// `body` as a closed data spine: `(0 … (0 h a1) … ak)`, one to
/// `SPINE_KNOWN_LAYERS` body applications over a constant nat head `h`,
/// every `ai` a constant of the body. Its value `(h a1 … ak)` is the same
/// on every call, and is built here.
fn closed_spine(body: &V, n: usize) -> Option<V> {
    fn layer(node: &V, n: usize, depth: usize) -> Option<V> {
        if depth > SPINE_KNOWN_LAYERS {
            return None;
        }
        let Val::App(f, x) = &**node else { return None };
        let Val::App(ff, fx) = &**f else { return None };
        if !nat_is(ff, 0) {
            return None;
        }
        let arg = body_constant(x, n)?;
        let head = match body_constant(fx, n) {
            Some(head) if matches!(&*head, Val::Nat(_)) => head,
            Some(_) => return None,
            None => layer(fx, n, depth + 1)?,
        };
        Some(app(head, arg))
    }
    layer(body, n, 1)
}
```

Running a plan appends the holes, one shared hole node as `Judge` shares
one, and then executes the code onto the machine's value stack. Only the
body's value is left there, because every let's value was popped into its
slot. A plan's stack depth is known before it runs, so the work-stack guard
is asked once, up front, rather than once per instruction:

<a name="chunk-plan-build"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-build`</sub>

```rust {#plan-build}
impl LawPlan {
    fn build(&self, env: &mut Vec<V>, vals: &mut Vec<V>) -> Result<(), EvalError> {
        if vals.len().saturating_add(self.depth) > WORK_STACK_LIMIT {
            return Err(EvalError::ResourceLimit {
                resource: "evaluator work stack",
                limit: WORK_STACK_LIMIT as u64,
            });
        }
        if self.lets > 0 {
            let hole = PLAN_HOLE.with(V::clone);
            env.resize(env.len() + self.lets, hole);
        }
        // Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
        #[allow(clippy::unnecessary_lazy_evaluations)]
        let pop = |vals: &mut Vec<V>| {
            vals.pop()
                .ok_or_else(|| EvalError::InternalInvariant("law plan value stack underflow"))
        };
        for op in self.code.iter() {
            match op {
                PlanOp::Ref(i) => vals.push(value_at(env, *i, "law plan environment")?.clone()),
                PlanOp::Const(v) => vals.push(v.clone()),
                PlanOp::App => {
                    let x = pop(vals)?;
                    let f = pop(vals)?;
                    vals.push(app(f, x));
                }
                PlanOp::Fill(i) => {
                    let v = pop(vals)?;
                    // Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
                    #[allow(clippy::unnecessary_lazy_evaluations)]
                    let slot = env.get_mut(*i)
                        .ok_or_else(|| EvalError::InternalInvariant("law plan let slot out of range"))?;
                    *slot = v;
                }
            }
        }
        Ok(())
    }
}
```

Plans are cached by **law node identity**, in a table owned by the thread.
The table outlives segments, and it is the one thread table a `Segment`
does not set aside. That is sound under the engine policy because a plan is
not reduction state. It is a pure function of an immutable law node,
computed without a step. It records nothing any reduction forced. It
changes no answer and no identity, and it changes no step count either: a
plan compiled in this segment and a plan found from an earlier one charge
the same steps, so a segment costs the same cold and after any history. A
plan is therefore an artifact of the kind a load cache is, like the pin id
a pin remembers, and not the sharing that `segment_steps` must not carry
from one segment into the next. The key is the address of the law node, whether the law was entered bare
or through a pin (a pinned law is keyed by its interior). Keying by pin
identity would miss every bare law, and it would pay for a seed hash that
node identity gets for free.

An address is only a sound key while it cannot name a different node, and
the table holds a `Weak` handle beside each entry for that reason. A weak
handle keeps its node's allocation reserved after the node dies, so while
an entry exists no other value can be allocated at its address. A lookup
made with a live law therefore finds its own entry or none, and needs no
upgrade to prove it. Nothing about a plan can go stale, because the arity
and body it was compiled from are fields of that immutable node. What the
table can do is outlive its laws, since a plan holds its body's constants.
At `PLAN_SWEEP_AT` entries it drops every entry whose law has died, and if
that does not bring it back under the mark it starts over. This is a
resource guard, licensed like the memo's.

Plans are how this machine executes a law. The accepted clause of
`gallowglass-substrate`, "The evaluator executes compiled laws", makes
them the form. A switch in the same cell turns them off, and it exists as
a diagnostic, for putting the two forms side by side. `X0K_PLAN_VM_PLANS=0`
in the environment when the thread first asks turns plans off, and
`set_law_plans` flips them either way. Off, `build_from_plan` answers
`None` and the Exec arm hands the body to `Judge`. The interpreted arms stay
beside the plans as the reference they are checked against:

A law with lets opens its slots holding a hole, and every plan build on a
thread shares one hole node for that. A hole is never a key and never
data — reading one refuses (D-014) — so which hole node a slot holds is
not observable, and sharing it saves the one allocation per call such a
law used to make only to overwrite it.

<a name="chunk-plan-table"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-table`</sub>

```rust {#plan-table}
/// Law-node identity -> (a weak handle on the law, its plan, or `None` for
/// a body too large to plan, so it is not compiled again on every entry).
type PlanTable = std::collections::HashMap<*const Val, (std::rc::Weak<Val>, Option<LawPlan>), PtrHash>;

thread_local! {
    /// The hole every planned let slot opens with, on this thread.
    static PLAN_HOLE: V = Rc::new(Val::Hol);
}

/// Entry count at which the plan table sweeps out plans of dead laws.
const PLAN_SWEEP_AT: usize = 1 << 16;

struct LawPlans {
    on: bool,
    table: PlanTable,
}

thread_local! {
    static LAW_PLANS: std::cell::RefCell<LawPlans> = std::cell::RefCell::new(LawPlans {
        on: std::env::var_os("X0K_PLAN_VM_PLANS").is_none_or(|v| v != "0"),
        table: PlanTable::default(),
    });
}

/// Execute laws from compiled plans (`true`, the default) or by
/// interpreting their bodies (`false`, a diagnostic for comparing the two
/// forms), on this thread.
pub fn set_law_plans(on: bool) {
    LAW_PLANS.with(|p| p.borrow_mut().on = on);
}

/// Whether this thread executes laws from compiled plans.
pub fn law_plans() -> bool {
    LAW_PLANS.with(|p| p.borrow().on)
}

/// Build `law`'s body onto `vals` from its plan, compiling the plan on the
/// law's first entry. `env` is the Exec arm's `[last_arg, …, self]`.
/// Returns the steps charged, or `None` when plans are off or the law's
/// body is too large to plan; `env` is untouched then.
fn build_from_plan(
    law: &V,
    arity: usize,
    body: &V,
    env: &mut Vec<V>,
    vals: &mut Vec<V>,
) -> Result<Option<u64>, EvalError> {
    LAW_PLANS.with(|p| {
        let mut plans = p.borrow_mut();
        if !plans.on {
            return Ok(None);
        }
        let key = Rc::as_ptr(law);
        let table = &mut plans.table;
        if table.len() >= PLAN_SWEEP_AT && !table.contains_key(&key) {
            table.retain(|_, (held, _)| held.strong_count() > 0);
            if table.len() >= PLAN_SWEEP_AT {
                table.clear();
            }
        }
        let (_, plan) = table
            .entry(key)
            .or_insert_with(|| {
                (Rc::downgrade(law), crate::value::uncounted(|| compile_law_plan(arity, &knotted_body(law, arity, body))))
            });
        let Some(plan) = plan else { return Ok(None) };
        plan.build(env, vals)?;
        Ok(Some(plan.steps))
    })
}
```

The profiler charges a plan's construction at once: the law's row is
entered and takes the plan's whole charge in the step that builds the body.
The frame `open_law_frame` then opens covers only the reduction of what the
plan built, which is all the interpreter's frame has left to cover once its
`Judge` and `Kal` steps are done, so a row reads the same in both forms:

<a name="chunk-plan-profile"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-profile`</sub>

```rust {#plan-profile}
/// Charge `steps` to one row at once — a plan's whole construction.
#[cfg(feature = "observability")]
fn law_profile_charge_row(row: usize, steps: u64) {
    LAW_PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        if let Some(cell) = p.steps.get_mut(row) {
            *cell = cell.saturating_add(steps);
        }
    });
}
```

The jet seam and the memo need nothing from plans. The seam sits in front
of both forms: a saturated pinned law is offered to its jet first, and only
a law that has no jet, or whose jet declined, reaches `build_from_plan`.
The memo keys application nodes, and a plan's application nodes are fresh
allocations exactly where `KalApp`'s are, so what it admits and what it
hits are the same.

**What plans buy is a fifth, not a half.** Each of the three cogs in
`x0k:implementation/plan-vm/jets` was compiled once per configuration, one
process each, from a default `--release` build with no profiler. Steps come
from `law_profile` (rows plus unattributed), and they are the same number
in both forms, to the step. Cycles are user-mode `perf stat` counts, which
hold up better than seconds on a shared box; arca's load average was
25–40 throughout.

| cog | jets | steps (both forms) | s interpreted | s planned | cycles, planned vs interpreted | instructions |
|---|---|---|---|---|---|---|
| `kernel.gls` | off | 160.0 M | 3.48 | 2.77 | 1.25× fewer | −18.5% |
| `kernel.gls` | on | 48.7 M | 1.01 | 0.79 | 1.20× fewer | −16.6% |
| `strategies.gls` | off | 1,478.4 M | 33.73 | 28.60 | 1.18× fewer | −18.8% |
| `strategies.gls` | on | 452.8 M | 13.03 | 10.79 | 1.18× fewer | −17.2% |
| `expression.gls` | off | — | 69.68 | 60.47 | 1.15× fewer | −19.0% |
| `expression.gls` | on | — | 27.35 | 21.44 | 1.29× fewer | −17.6% |

Every pair emits the same assembler, byte for byte, and fires the same
number of jets: 66,136, 769,827 and 1,747,432. We did not profile
`expression.gls` for steps. The first four rows already show the
equality, and the unit tests hold it.

The share is smaller than the step count suggested, and a sampling profile
of the jetless kernel compile says why. Half of the steps are body
construction, but construction was never half of the time. With plans off,
the loop itself (`run_machine_bounded`) takes 40% of the cycles; with plans
on, the loop takes 25% and `LawPlan::build` takes 6%. Nothing else in the
profile moves. The allocator and `drop` take about a quarter of the cycles
either way, because a plan allocates exactly the application nodes `KalApp`
did, which is the contract. The memo's table work and the reduction of what
the bodies built are also untouched, and those are the other half of the
steps. A plan removes the dispatch around construction and leaves the
construction itself, along with everything that happens to the built
graph afterwards.

The tests hold the contract in the machine's own terms. The first checks
graph and identity: a body with lets, quotes, constants, out-of-range
literals and nested applications normalizes to the same value both ways,
and a quoted subterm comes back as the body's own node. The next three
check knots: a forward reference reads its sibling's filled value both
ways, a cycle through a value leaves a knot (never a hole) in the weak head
and turns once per evaluation, an alias-only cycle still refuses as
`E: hole encountered`, and a body whose lets read only earlier lets is not
rewritten at all. The next checks steps: the fewest steps a run needs to finish is found by
bisecting the nested-run budget, and it is the same count both ways. The
last runs all three checks over two thousand random law programs. Their
bodies nest lets, quotes, primitives and calls to other laws, and no
program recurses, so every one terminates:

<a name="chunk-plan-tests"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#plan-tests`</sub>

```rust {#plan-tests}
#[cfg(test)]
mod law_plan_tests {
    use super::*;

    fn both<T>(run: impl Fn() -> T) -> (T, T) {
        let was = law_plans();
        set_law_plans(false);
        let interpreted = run();
        set_law_plans(true);
        let planned = run();
        set_law_plans(was);
        (interpreted, planned)
    }

    fn apply0(f: V, x: V) -> V {
        app(app(nat_u(0), f), x)
    }

    fn let1(v: V, k: V) -> V {
        app(app(nat_u(1), v), k)
    }

    /// arity 2; env (interpreter) = [b, a, y, x, self]: refs 1=x 2=y 3=a 4=b.
    fn rich_law(quoted: &V) -> V {
        let body = let1(
            apply0(nat_u(1), nat_u(2)),
            let1(
                apply0(apply0(nat_u(3), app(nat_u(0), quoted.clone())), nat_u(99)),
                apply0(apply0(nat_u(50), nat_u(4)), apply0(nat_u(3), nat_u(7_000_000))),
            ),
        );
        law(BigUint::from(2u32), nat_u(0x6c), body)
    }

    #[test]
    fn a_plan_builds_the_interpreters_graph() {
        let quoted = app(nat_u(8), nat_u(9));
        let f = rich_law(&quoted);
        let (interpreted, planned) =
            both(|| force(app(app(f.clone(), nat_u(5)), nat_u(6))).expect("normalizes"));
        assert!(val_eq(&interpreted, &planned), "{interpreted:?} != {planned:?}");
        // The let `a` quotes a node; that node is the body's own allocation.
        let (qi, qp) = both(|| {
            let body = let1(app(nat_u(0), quoted.clone()), nat_u(2));
            force(app(law(BigUint::from(1u32), nat_u(0), body), nat_u(1))).expect("normalizes")
        });
        assert!(Rc::ptr_eq(&qi, &quoted) && Rc::ptr_eq(&qp, &quoted));
    }

    #[test]
    fn a_forward_reference_reads_the_filled_value_both_ways() {
        // let a = b; let b = (7 7); in a — `L` fills b's hole in place, so
        // `a` holds (7 7). arity 1: env = [b, a, x, self]; a is ref 2, b ref 3.
        let body = let1(nat_u(3), let1(apply0(nat_u(7), nat_u(7)), nat_u(2)));
        let f = law(BigUint::from(1u32), nat_u(0), body);
        let (i, p) = both(|| force(app(f.clone(), nat_u(0))).map_err(|e| e.to_string()));
        let want = app(nat_u(7), nat_u(7));
        assert!(val_eq(&i.expect("a value"), &want));
        assert!(val_eq(&p.expect("a value"), &want));
    }

    #[test]
    fn a_cycle_is_a_knot_and_an_alias_cycle_a_hole_both_ways() {
        // let x = (5 x); in x — arity 1, x is ref 2. The weak head is
        // (5 knot), and evaluating the knot gives (5 knot') again.
        let body = let1(apply0(nat_u(5), nat_u(2)), nat_u(2));
        let f = law(BigUint::from(1u32), nat_u(0), body);
        let (i, p) = both(|| {
            let whnf = force(app(f.clone(), nat_u(0))).expect("a weak head");
            let Val::App(head, knot) = &*whnf else { panic!("{whnf:?}") };
            assert!(val_eq(head, &nat_u(5)), "{whnf:?}");
            assert!(!matches!(&**knot, Val::Hol), "a hole escaped: {whnf:?}");
            let turn = force(knot.clone()).expect("a turn of the knot");
            assert!(matches!(&*turn, Val::App(h, _) if val_eq(h, &nat_u(5))), "{turn:?}");
            crate::seed::save_seed(&whnf).is_ok()
        });
        assert!(i && p, "a weak head holding a knot saves as a seed");
        // let x = y; let y = x; in x — nothing but aliases: a hole.
        let body = let1(nat_u(3), let1(nat_u(2), nat_u(2)));
        let f = law(BigUint::from(1u32), nat_u(0), body);
        let (i, p) = both(|| force(app(f.clone(), nat_u(0))).map_err(|e| e.to_string()));
        assert_eq!(i.expect_err("a hole"), "E: hole encountered");
        assert_eq!(p.expect_err("a hole"), "E: hole encountered");
        // let x = x; in (3 x 2) — the hole read under a stuck head is a
        // knot, so no hole reaches the weak head, and the knot refuses.
        let body = let1(nat_u(2), apply0(apply0(nat_u(3), nat_u(2)), app(nat_u(0), nat_u(2))));
        let f = law(BigUint::from(1u32), nat_u(0), body);
        let (i, p) = both(|| {
            let whnf = force(app(f.clone(), nat_u(0))).expect("a weak head");
            let Val::App(head, _) = &*whnf else { panic!("{whnf:?}") };
            let Val::App(_, knot) = &**head else { panic!("{whnf:?}") };
            assert!(crate::seed::save_seed(&whnf).is_ok(), "a hole escaped: {whnf:?}");
            force(knot.clone()).map(|_| ()).map_err(|e| e.to_string())
        });
        assert_eq!(i.expect_err("a hole"), "E: hole encountered");
        assert_eq!(p.expect_err("a hole"), "E: hole encountered");
    }

    #[test]
    fn a_body_in_source_order_is_not_rewritten() {
        // let a = (0 9); let b = (a x); in b — every read is of an earlier let.
        let body = let1(app(nat_u(0), nat_u(9)), let1(apply0(nat_u(2), nat_u(1)), nat_u(3)));
        assert!(tie_let_knots(1, &nat_u(0), &body).is_none());
    }

    /// The fewest steps a run of `term` needs to end without spending its
    /// budget, found by bisecting the budget; `None` beyond 2^20.
    fn fewest_steps(term: &V) -> Option<u64> {
        let ends = |budget: u64| {
            !matches!(
                run_machine_bounded(
                    Work::Eval { v: term.clone(), depth: 0 },
                    &mut MemoTable::default(),
                    budget,
                    MemoryBound::NONE,
                    &mut Tally::default(),
                ),
                Err(EvalError::ResourceLimit { resource: "run step budget", .. })
            )
        };
        let (mut lo, mut hi) = (0u64, 1u64 << 20);
        if !ends(hi) {
            return None;
        }
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if ends(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hi)
    }

    #[test]
    fn a_plan_charges_the_interpreters_steps() {
        let term = || {
            let k2 = pin(law(BigUint::from(2u32), nat_u(0), nat_u(1)));
            let rich = rich_law(&app(nat_u(8), nat_u(9)));
            let inner = app(app(k2.clone(), app(app(rich, nat_u(5)), nat_u(6))), nat_u(7));
            app(app(k2, inner), nat_u(3))
        };
        let (interpreted, planned) = both(|| fewest_steps(&term()));
        assert_eq!(interpreted, planned);
        assert!(interpreted > Some(20), "the term exercises at least two law bodies");
    }

    /// Structural equality that, unlike `val_eq`, counts two holes as
    /// equal: a normal form may carry a hole under a stuck head.
    fn same(a: &Val, b: &Val) -> bool {
        let mut todo = vec![(a, b)];
        while let Some(pair) = todo.pop() {
            match pair {
                (Val::Hol, Val::Hol) => {}
                (Val::Nat(x), Val::Nat(y)) if x == y => {}
                (Val::Pin { inner: x, .. }, Val::Pin { inner: y, .. }) => todo.push((x, y)),
                (
                    Val::Law { arity: xa, name: xn, body: xb },
                    Val::Law { arity: ya, name: yn, body: yb },
                ) if xa == ya => {
                    todo.push((xn, yn));
                    todo.push((xb, yb));
                }
                (Val::App(xf, xx), Val::App(yf, yx)) => {
                    todo.push((xf, yf));
                    todo.push((xx, yx));
                }
                _ => return false,
            }
        }
        true
    }

    /// xorshift64: a seed names a program, reproducibly.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    fn random_value(r: &mut Rng, depth: u32) -> V {
        match r.below(if depth == 0 { 2 } else { 4 }) {
            0 => nat_u(r.below(20)),
            1 => pin(nat_u(r.below(3))),
            _ => app(random_value(r, depth - 1), random_value(r, depth - 1)),
        }
    }

    /// A body over `n` slots: references (never to the self slot, so no
    /// program recurses), literals, quotes, constants, applications, calls
    /// to earlier laws, BPLAN primitives and nested let spines.
    fn random_body(r: &mut Rng, n: u64, laws: &[V], depth: u32) -> V {
        let pick = r.below(if depth == 0 { 4 } else { 9 });
        match pick {
            0 => nat_u(1 + r.below(n)),
            1 => nat_u(n + 1 + r.below(50)),
            2 => app(nat_u(0), random_value(r, 2)),
            3 => random_value(r, 1),
            4 | 5 => apply0(
                random_body(r, n, laws, depth - 1),
                random_body(r, n, laws, depth - 1),
            ),
            6 if !laws.is_empty() => {
                let callee = laws[r.below(laws.len() as u64) as usize].clone();
                apply0(app(nat_u(0), callee), random_body(r, n, laws, depth - 1))
            }
            7 => {
                let name = ["Add", "Inc", "Mul", "IsApp", "Force", "Sub"][r.below(6) as usize];
                let spine = apply0(
                    apply0(app(nat_u(0), nat_big(str_nat(name))), random_body(r, n, laws, depth - 1)),
                    random_body(r, n, laws, depth - 1),
                );
                apply0(app(nat_u(0), pin(nat_u(66))), spine)
            }
            _ => random_lets(r, n, laws, depth - 1),
        }
    }

    fn random_lets(r: &mut Rng, n: u64, laws: &[V], depth: u32) -> V {
        let m = r.below(4);
        let values: Vec<V> = (0..m).map(|_| random_body(r, n + m, laws, depth)).collect();
        let mut body = random_body(r, n + m, laws, depth);
        for v in values.into_iter().rev() {
            body = let1(v, body);
        }
        body
    }

    fn random_program(seed: u64) -> V {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut laws: Vec<V> = Vec::new();
        for _ in 0..1 + r.below(4) {
            let arity = 1 + r.below(3);
            let body = random_lets(&mut r, arity, &laws, 4);
            let l = law(BigUint::from(arity), nat_u(r.below(1000)), body);
            laws.push(if r.below(2) == 0 { pin(l) } else { l });
        }
        let mut term = laws.last().cloned().unwrap_or_else(|| nat_u(0));
        for _ in 0..1 + r.below(3) {
            term = app(term, random_value(&mut r, 2));
        }
        term
    }

    /// Random terminating law programs, each built afresh on each side so
    /// that neither run can answer from the other's memo entries. Runs the
    /// work-stack guard stops are compared in kind only (see the steps
    /// clause above).
    #[test]
    fn random_law_programs_agree_both_ways() {
        for seed in 0..2_000u64 {
            let (i, p) = both(|| force(random_program(seed)).map_err(|e| e.to_string()));
            match (&i, &p) {
                (Ok(a), Ok(b)) => assert!(same(a, b), "seed {seed}: {a:?} != {b:?}"),
                (Err(a), Err(b)) => assert_eq!(a, b, "seed {seed}"),
                _ => panic!("seed {seed}: {i:?} against {p:?}"),
            }
            if matches!(&i, Err(e) if e.contains("work stack")) {
                continue;
            }
            let (si, sp) = both(|| fewest_steps(&random_program(seed)));
            assert_eq!(si, sp, "seed {seed}: step counts");
            let (bi, bp) = both(|| built_by(random_program(seed)));
            assert_eq!(bi, bp, "seed {seed}: bytes built");
        }
    }

    /// The bytes forcing `term` builds, counted around the run alone.
    fn built_by(term: V) -> u64 {
        let before = crate::value::allocated();
        let _ = force(term);
        crate::value::allocated().wrapping_sub(before)
    }

    fn budget_term() -> V {
        let k2 = pin(law(BigUint::from(2u32), nat_u(0), nat_u(1)));
        let rich = rich_law(&app(nat_u(8), nat_u(9)));
        let inner = app(app(k2.clone(), app(app(rich, nat_u(5)), nat_u(6))), nat_u(7));
        app(app(k2, inner), nat_u(3))
    }

    /// The memory measure is a function of the reduction: a planned and
    /// an interpreted call build the same bytes, and so do a cold plan and
    /// a warm one, because a cache's fill is not counted.
    #[test]
    fn the_bytes_built_are_the_reductions_own() {
        let (interpreted, planned) = both(|| built_by(budget_term()));
        assert_eq!(interpreted, planned);
        assert!(planned >= 4 * crate::value::NODE_BYTES, "{planned}");
        let f = rich_law(&app(nat_u(8), nat_u(9)));
        let call = || app(app(f.clone(), nat_u(5)), nat_u(6));
        let (cold, warm) = (built_by(call()), built_by(call()));
        assert_eq!(cold, warm, "the plan compiled by the first call is not counted");
    }

    /// A run under a memory allowance stops at the step that built past
    /// it, says so by name, and reports what it built; granted what it
    /// builds, it ends as it ends with none.
    #[test]
    fn a_memory_allowance_stops_the_run_that_builds_past_it() {
        let free = built_by(budget_term());
        set_memory_allowance(free - 1);
        let stopped = force(budget_term());
        let over = memory_spent();
        set_memory_allowance(free);
        let ended = force(budget_term());
        let spent = memory_spent();
        set_memory_allowance(u64::MAX);
        match stopped {
            Err(EvalError::ResourceLimit { resource: "run memory budget", limit }) => assert_eq!(limit, free - 1),
            other => panic!("{other:?}"),
        }
        assert!(over >= free && over <= free + 64 * crate::value::NODE_BYTES, "{over} of {free}");
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(spent, free);
    }

    /// A cache's answer charged as built counts as the runs it stands in
    /// for, and refuses past the allowance as they would; a fill outside
    /// the count leaves the count and the allowance where they were.
    #[test]
    fn a_charge_counts_as_building_and_a_fill_counts_nothing() {
        let free = built_by(budget_term());
        set_memory_allowance(free);
        charge_memory(free).expect("within the allowance");
        assert_eq!(memory_spent(), free);
        let filled = memory_unmetered(|| force(budget_term()));
        assert!(filled.is_ok(), "a fill is not held to the allowance: {filled:?}");
        assert_eq!(memory_spent(), free, "and counts nothing");
        assert!(matches!(charge_memory(1), Err(EvalError::ResourceLimit { resource: "run memory budget", limit: 0 })));
        assert_eq!(memory_spent(), free + 1);
        set_memory_allowance(u64::MAX);
        charge_memory(u64::MAX).expect("no allowance refuses nothing");
        set_memory_allowance(u64::MAX);
    }

    /// No natural past the width bound is built, and the explosive
    /// operations refuse before they allocate: `Bex 2^40` would be 128 GiB.
    #[test]
    fn no_natural_is_built_past_the_width_bound() {
        let refused = |result: EvalResult| matches!(result,
            Err(EvalError::ResourceLimit { resource: "natural width (bits)", .. }));
        let big = |bits: u64| nat_val(Nat::from(BigUint::from(1u32) << bits));
        assert!(refused(prim_combine("Bex", &[], &[nat_u(1 << 40)])));
        assert!(refused(prim_combine("Lsh", &[], &[nat_u(3), nat_u(1 << 40)])));
        assert!(prim_combine("Lsh", &[], &[nat_u(0), nat_u(1 << 40)]).is_ok(), "zero shifted is zero");
        let was = nat_width_limit();
        set_nat_width_limit(128);
        // 2^127 is 128 bits wide, the bound itself; 2^128 is past it.
        assert!(prim_combine("Bex", &[], &[nat_u(127)]).is_ok());
        assert!(refused(prim_combine("Bex", &[], &[nat_u(128)])));
        assert!(refused(prim_combine("Mul", &[], &[big(64), big(64)])));
        assert!(prim_combine("Mul", &[], &[big(63), big(64)]).is_ok());
        assert!(refused(prim_combine("Add", &[], &[big(127), big(127)])));
        assert!(refused(prim_combine("Inc", &[], &[nat_val(Nat::from((BigUint::from(1u32) << 128u32) - 1u32))])));
        set_nat_width_limit(1);
        assert_eq!(nat_width_limit(), 64, "a word is always buildable");
        set_nat_width_limit(was);
    }
}
```

### Returning: the continuation frames

Each frame undoes one suspended return of the Python original. The
`Rc::ptr_eq` check in the first is the sharing contract made mechanical:
when nothing under an app changed, the *original* value flows on, and downstream identity-sensitive consumers (the seed
table above all) see one object where the reference sees one object. The
scrutinee frame is Elim's six-way dispatch; ApplyChain left-folds a
multi-argument continuation without recursion:

<a name="chunk-step-k"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#step-k`</sub>

```rust {#step-k}
/// Where an unwound throw landed: how many law brackets it dropped on the
/// way, so the profiler's own stack drops them too.
struct Unwound {
    #[cfg_attr(not(feature = "observability"), allow(dead_code))]
    exits: usize,
}

/// Unwind a throw to the nearest `Try` on this machine. Every frame above
/// it is dropped, so nothing a dropped frame waited for is remembered; the
/// value stack is cut back to where the `Try` began; and the `Try` answers
/// `(1 payload)`. With no `Try` here, the run ends `Thrown`.
fn unwind(work: &mut Vec<Work>, vals: &mut Vec<V>, payload: V) -> Result<Unwound, EvalError> {
    #[cfg(feature = "observability")]
    let mut exits = 0;
    #[cfg(not(feature = "observability"))]
    let exits = 0;
    while let Some(frame) = work.pop() {
        match frame {
            Work::K(K::Caught { height }) => {
                vals.truncate(height);
                vals.push(app(nat_u(1), payload));
                return Ok(Unwound { exits });
            }
            #[cfg(feature = "observability")]
            Work::LawExit => exits += 1,
            _ => {}
        }
    }
    Err(EvalError::Thrown {
        seed: crate::seed::save_canonical_seed(&payload).unwrap_or_default(),
        form: crate::notation::form(&payload),
    })
}

/// Apply one continuation frame to the value stack.
fn step_k(
    k: K,
    work: &mut Vec<Work>,
    vals: &mut Vec<V>,
    memo: &mut MemoTable,
    tally: &mut Tally,
) -> Result<(), EvalError> {
    // Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
    #[allow(clippy::unnecessary_lazy_evaluations)]
    let pop = |vals: &mut Vec<V>, context: &'static str| -> Result<V, EvalError> {
        vals.pop().ok_or_else(|| EvalError::InternalInvariant(context))
    };
    match k {
        K::AppDone { orig, depth } => {
            let new_f = pop(vals, "AppDone function stack underflow")?;
            let (f, x) = match &*orig {
                Val::App(f, x) => (f.clone(), x.clone()),
                _ => return Err(EvalError::InternalInvariant("AppDone on non-app")),
            };
            if Rc::ptr_eq(&new_f, &f) {
                vals.push(orig);
            } else {
                // Re-ask the question with the evaluated head: `Af` may now
                // be one, which is `Ho1` and executes. The argument is
                // carried across untouched.
                work.push(Work::Eval {
                    v: app(new_f, x),
                    depth: depth + 1,
                });
            }
        }
        K::EvalResult { depth } => {
            let r = pop(vals, "EvalResult stack underflow")?;
            // `Ho1 = o#Xoo; Eo` evaluates the execution result in TAIL
            // position, so this carries `depth` through unchanged. It used to
            // add one, which conflates two different quantities: how deeply
            // nested a value is (what `DEPTH_LIMIT` exists to bound) and how
            // many tail steps a program has taken (which a tail loop grows
            // without bound by design).
            //
            // The distinction was invisible until D-015 made body
            // application construct rather than execute: with the eager
            // version a tail call was consumed inside the body and never
            // reached this frame, so the increment cost nothing and meant
            // nothing. Afterwards, `f2_tail_recursion_runs_in_constant_space`
            // failed at exactly `DEPTH_LIMIT` — the clause was there to
            // notice this, and it did.
            work.push(Work::Eval { v: r, depth });
        }
        K::Op0 => {
            let inner = pop(vals, "Op0 stack underflow")?;
            let parts = unapp(&inner);
            dispatch_core(parts, work, vals)?;
        }
        K::CorePin => {
            let i = pop(vals, "CorePin stack underflow")?;
            vals.push(pin(i));
        }
        K::CoreLaw { m, b } => {
            let a = pop(vals, "CoreLaw stack underflow")?;
            // `Na` — a non-nat reads as zero, per the spec's N rule
            // (`N[x:@] = x; N[_] = 0`). The `+1` reserves the self-slot and
            // is the spec's, not an inherited convention: `J(Na+1)mb`.
            let base = match &*a {
                Val::Nat(n) => n.to_biguint(),
                _ => BigUint::ZERO,
            };
            vals.push(law(law_arity(base)?, m, b));
        }
        K::Op66 => {
            let inner = pop(vals, "Op66 stack underflow")?;
            // The Elim intercept of `dispatch_bplan`, read off the spine
            // without first copying it into a vector: most named ops a law
            // body builds are matches.
            match elim_of_spine(&inner) {
                Some(elim) => work.push(Work::BMatch(Box::new(elim))),
                None => dispatch_bplan(unapp(&inner), work, vals)?,
            }
        }
        K::BplanName { parts } => {
            let nv = pop(vals, "BplanName stack underflow")?;
            match &*nv {
                Val::Nat(n) => dispatch_prim(n, parts, work, vals)?,
                Val::App(f, x) if matches!(&**f, Val::Nat(n) if n.is_zero()) => {
                    let x = x.clone();
                    work.push(Work::K(K::BplanNameQuoted { parts }));
                    work.push(Work::Eval { v: x, depth: 0 });
                }
                _ => dispatch_prim(&nat_of(&nv), parts, work, vals)?,
            }
        }
        K::BplanNameQuoted { parts } => {
            let forced = pop(vals, "BplanNameQuoted stack underflow")?;
            dispatch_prim(&nat_of(&forced), parts, work, vals)?;
        }
        K::Prim(mut frame) => {
            frame.acc.push(pop(vals, "primitive argument stack underflow")?);
            if frame.acc.len() < prim_eager_count(frame.name) {
                let next = value_at(&frame.args, frame.acc.len(), "primitive eager argument")?.clone();
                work.push(Work::K(K::Prim(frame)));
                work.push(Work::Eval { v: next, depth: 0 });
            } else if frame.name == "Force" || frame.name == "Throw" {
                // `Force` goes on past weak head: the value just evaluated
                // is the first arrival of a walk over everything it holds.
                let asked = value_at(&frame.args, 0, "BPLAN Force")?.clone();
                vals.push(value_at(&frame.acc, 0, "BPLAN Force")?.clone());
                let deep = DeepForce { todo: vec![DeepStep::Arrived(asked)], ..DeepForce::default() };
                if frame.name == "Throw" {
                    work.push(Work::K(K::Throw));
                }
                work.push(Work::K(K::Deep(Box::new(deep))));
            } else {
                vals.push(prim_combine(frame.name, &frame.args, &frame.acc)?);
            }
        }
        K::Caught { .. } => {
            let caught = pop(vals, "Try stack underflow")?;
            vals.push(app(nat_u(0), caught));
        }
        K::Throw => return Err(EvalError::InternalInvariant("a throw is the loop's to unwind, not a frame's")),
        K::Deep(mut deep) => loop {
            if deep.todo.len() > WORK_STACK_LIMIT {
                return Err(EvalError::ResourceLimit { resource: "evaluator work stack", limit: WORK_STACK_LIMIT as u64 });
            }
            match deep.todo.pop() {
                None => {
                    vals.push(deep.done.pop().ok_or(EvalError::InternalInvariant("a deep force answered nothing"))?);
                    break;
                }
                Some(DeepStep::Visit(v)) => match deep.seen.get(&Rc::as_ptr(&v)) {
                    Some(normal) => {
                        let normal = normal.clone();
                        deep.done.push(normal);
                    }
                    None => {
                        // The machine evaluates it, charging what that
                        // costs, and comes back here with its weak head.
                        deep.todo.push(DeepStep::Arrived(v.clone()));
                        work.push(Work::K(K::Deep(deep)));
                        work.push(Work::Eval { v, depth: 0 });
                        break;
                    }
                },
                Some(DeepStep::Arrived(asked)) => {
                    let head = pop(vals, "deep force weak head stack underflow")?;
                    match &*head {
                        Val::App(f, x) => {
                            let (f, x) = (f.clone(), x.clone());
                            deep.todo.push(DeepStep::App { asked, head });
                            deep.todo.push(DeepStep::Visit(x));
                            deep.todo.push(DeepStep::Visit(f));
                        }
                        Val::Pin { inner, .. } => {
                            let inner = inner.clone();
                            deep.todo.push(DeepStep::Pin { asked, head });
                            deep.todo.push(DeepStep::Visit(inner));
                        }
                        // A nat is normal, and a law is not entered.
                        _ => deep.answer(asked, head.clone(), head),
                    }
                }
                Some(DeepStep::App { asked, head }) => {
                    let x = deep.done.pop().ok_or(EvalError::InternalInvariant("a deep force lost an argument"))?;
                    let f = deep.done.pop().ok_or(EvalError::InternalInvariant("a deep force lost a head"))?;
                    // The node itself when nothing under it changed.
                    let normal = match &*head {
                        Val::App(f0, x0) if Rc::ptr_eq(f0, &f) && Rc::ptr_eq(x0, &x) => head.clone(),
                        _ => app(f, x),
                    };
                    deep.answer(asked, head, normal);
                }
                Some(DeepStep::Pin { asked, head }) => {
                    let inner = deep.done.pop().ok_or(EvalError::InternalInvariant("a deep force lost a pin's interior"))?;
                    let normal = match &*head {
                        Val::Pin { inner: inner0, .. } if Rc::ptr_eq(inner0, &inner) => head.clone(),
                        _ => pin(inner),
                    };
                    deep.answer(asked, head, normal);
                }
            }
        },
        K::JetRetry(frame) => {
            let JetRetry { head, mut args, what } = *frame;
            let evaluated = pop(vals, "jet argument stack underflow")?;
            retried_with(what, evaluated, &head, &mut args);
            let Some(last) = args.pop() else {
                return Err(EvalError::InternalInvariant("a jet retry of an application with no arguments"));
            };
            work.push(Work::Exec { f: args.into_iter().fold(head, app), x: last });
        }
        K::BMatchScrut(elim) => {
            let Elim { p, l, a, z, m, .. } = *elim;
            let o = pop(vals, "Elim scrutinee stack underflow")?;
            match &*o {
                Val::Pin { inner, .. } => work.push(Work::Apply {
                    f: p,
                    x: inner.clone(),
                }),
                Val::Law {
                    arity: la,
                    name,
                    body,
                } => {
                    work.push(Work::K(K::ApplyNext {
                        x: name.clone(),
                        then: Some(body.clone()),
                    }));
                    work.push(Work::Apply {
                        f: l,
                        x: nat_big(la.clone()),
                    });
                }
                Val::App(f, x) => {
                    work.push(Work::K(K::ApplyNext {
                        x: x.clone(),
                        then: None,
                    }));
                    work.push(Work::Apply { f: a, x: f.clone() });
                }
                Val::Nat(n) => {
                    if n.is_zero() {
                        vals.push(z);
                    } else {
                        work.push(Work::Apply {
                            f: m,
                            x: nat_val(n.sub_clamped(&Nat::from(1u64))),
                        });
                    }
                }
                // `C` has five arms and the hole is in none of them: the
                // scrutinee is forced first, and forcing a hole errors.
                Val::Hol => return Err(EvalError::HoleEncountered("Elim scrutinee")),
            }
        }
        K::ApplyNext { x, then } => {
            let f = pop(vals, "ApplyNext stack underflow")?;
            if let Some(then) = then {
                work.push(Work::K(K::ApplyNext { x: then, then: None }));
            }
            work.push(Work::Apply { f, x });
        }
        K::JudgeLet(mut frame) => {
            let v_val = pop(vals, "JudgeLet stack underflow")?;
            // The value's own reduction has finished, and nothing but this
            // frame still holds the environment it read, so the slot is
            // written in place; a shared environment is copied first.
            // Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
            #[allow(clippy::unnecessary_lazy_evaluations)]
            let slot = Rc::make_mut(&mut frame.env)
                .get_mut(frame.slot)
                .ok_or_else(|| EvalError::InternalInvariant("judge let slot out of range"))?;
            *slot = v_val;
            match frame.rest.pop() {
                Some(next) => {
                    let (n, env) = (frame.n, frame.env.clone());
                    // Slots descend m-1, m-2, …, 0 as the lets are filled
                    // in source order; the pre-pass allocated exactly one
                    // per let, so this cannot underflow.
                    frame.slot -= 1;
                    work.push(Work::K(K::JudgeLet(frame)));
                    work.push(Work::Kal { n, env, body: next });
                }
                None => {
                    let JudgeLetFrame { n, env, body, .. } = *frame;
                    work.push(Work::Kal { n, env, body });
                }
            }
        }
        K::Memo { key, at } => {
            let result = pop(vals, "Memo stack underflow")?;
            if tally.steps.saturating_sub(at) >= MEMO_MIN_STEPS {
                remember(memo, tally, Some(&key), &result);
            }
            vals.push(result);
        }
        K::Memos(mut run) => {
            // The innermost key's turn; the rest wait in the frame, pushed
            // back so that each key costs the step its own frame did.
            let result = pop(vals, "Memo stack underflow")?;
            match run.waiting.pop() {
                Some(Waiting::Key { key, at }) => {
                    if tally.steps.saturating_sub(at) >= MEMO_MIN_STEPS {
                        remember(memo, tally, key.upgrade().as_ref(), &result);
                    }
                }
                Some(Waiting::Settled(n)) => {
                    remember(memo, tally, None, &result);
                    if n > 1 {
                        run.waiting.push(Waiting::Settled(n - 1));
                    }
                }
                None => return Err(EvalError::InternalInvariant("empty Memo run")),
            }
            if !run.waiting.is_empty() {
                work.push(Work::K(K::Memos(run)));
            }
            vals.push(result);
        }
        K::KalApp => {
            let kx = pop(vals, "KalApp argument stack underflow")?;
            let kf = pop(vals, "KalApp function stack underflow")?;
            // `Rne(0 f x) = Ef; Ex; (Rnef Rnex)` CONSTRUCTS the application;
            // it does not run it. marduk reads the same rule the same way —
            // `return App(R(n, e, f), R(n, e, x))` — and the difference is
            // observable, not stylistic (D-015). This used to push
            // `Work::Apply`, which executes as soon as the spine saturates,
            // so instantiating a law body ran every branch of it. An `Elim`
            // whose unselected branch is the recursive call then recurses
            // forever: `Compiler.plan`'s `nat_byte_len` is exactly that
            // shape, and marduk returns 3 where we exhausted the work stack.
            // Building the node leaves the caller's `Eo` to evaluate
            // whichever branch actually gets selected.
            vals.push(app(kf, kx));
        }
    }
    Ok(())
}
```

## Opcodes, and the two ways to build a law

Three opcodes reach execution through pins. `<0>` is the core
dispatcher, whose argument spine picks Pin, Law or Elim; 66 is the
gateway to the named-primitive world `Core.PLAN.inc` compiles into; 82
is refused, because the harness has no IO.

A law can be built two ways, and both follow one rule. The core path
`S₀(1 a m b) = Ea; J(Na+1)mb` evaluates the arity and adds one to it,
reserving the self-slot. The BPLAN path `(<66> ("Law" a m b))` takes
the named-primitive table's `Law` arm in `prim_combine`, which evaluates
all three fields and adds the same one: `Plan.hs`'s
`op 66 ["Law", !a, !m, !b] = L (nat a + 1) m b`. There used to be a
third path. A bare-nat `"Law"` spine was intercepted in
`dispatch_bplan` and built its law with the arity verbatim and nothing
evaluated. That intercept was a port of the legacy harness's `_bop`,
which routed those spines through jet-aware constructors for speed and
dropped the `+1` along the way. SPEC.txt, `Plan.hs` and reaver all
disagreed with it, and adjudication D-028 removed it on 2026-09-26. A
measurement before the removal counted zero executions of the intercept
across every pinned cog's compile.

<a name="chunk-dispatch-op"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#dispatch-op`</sub>

```rust {#dispatch-op}
/// `_bop`: primitive opcode dispatch. What it answers is the count of
/// machine steps the core dispatcher did not take because their outcome was
/// already known (`spine_known`); the caller charges them. The gateway's
/// spine costs nothing, so op 66 answers zero.
fn dispatch_op(
    opcode: &Nat,
    e: &[V],
    work: &mut Vec<Work>,
    vals: &mut Vec<V>,
) -> Result<u64, EvalError> {
    match opcode.small() {
        Some(0) => {
            // Core dispatch. `<0>`'s single argument is the `(inner …)` spine,
            // and the spec evaluates it before dispatching:
            // `X[<o:@> x, e] = Ex; Sox`.
            let arg = value_at(e, 0, "opcode core")?.clone();
            work.push(Work::K(K::Op0));
            Ok(evaluate_spine(arg, work, vals))
        }
        Some(66) => {
            // BPLAN named-op dispatch: the single arg is ("Name" a1 … aN).
            // A known spine is read where it stands and charged nothing:
            // the call costs the Exec that saturated `<66>` and the `Op66`
            // continuation that dispatches it.
            let arg = value_at(e, 0, "opcode BPLAN")?.clone();
            work.push(Work::K(K::Op66));
            evaluate_spine(arg, work, vals);
            Ok(0)
        }
        Some(82) => {
            // RPLAN — REFUSED, not stubbed. Returning 0 would turn an
            // unimplemented opcode into a wrong answer: a
            // program asking the clock or reading a file would get a plausible
            // nat and carry on. marduk refuses the same opcode
            // (`NotImplementedError: RPLAN op 82 ... not yet wired`), so
            // refusing is what the reference does and not merely the cautious
            // choice.
            //
            // Staying out is a decision, recorded in "RPLAN: the opcode we
            // decline" below, not an omission waiting to be filled.
            Err(EvalError::UnimplementedOpcode(opcode.to_biguint()))
        }
        _ => Err(EvalError::UnknownOuterOpcode(opcode.to_biguint())),
    }
}

/// Schedule `E[arg]` for an opcode's argument spine, or answer it outright
/// when the answer is already known, returning the steps the machine would
/// have spent reaching it.
///
/// A spine whose innermost head is a nat evaluates to itself. The head has
/// arity zero, so no layer is ever a saturated application: `E` walks down
/// the heads, each `AppDone` finds its function unmoved and returns the
/// layer it started from, and each layer's `Memo` frame records nothing,
/// because remembering needs `MEMO_MIN_STEPS` and a spine shorter than
/// `SPINE_KNOWN_LAYERS` spends fewer. That walk would be `3k + 1` steps for
/// `k` layers — an `Eval`, an `AppDone` and a `Memo` per layer and one
/// `Eval` for the nat — and the answer is the spine itself every time, so
/// the walk is never taken. What the skipped walk costs is the caller's
/// rule: the core dispatcher `<0>` charges the `3k + 1` steps, so a budget,
/// a step count and a memo decision read what the walk would have made
/// them; the gateway `<66>`, where every `Elim` and named primitive a law
/// body builds arrives, charges nothing for it.
fn evaluate_spine(arg: V, work: &mut Vec<Work>, vals: &mut Vec<V>) -> u64 {
    match spine_known(&arg) {
        Some(layers) if work.len() + vals.len() + 2 * layers + 2 < WORK_STACK_LIMIT => {
            vals.push(arg);
            3 * layers as u64 + 1
        }
        _ => {
            work.push(Work::Eval { v: arg, depth: 0 });
            0
        }
    }
}

/// `("Elim" p l a z m o)` as the match it names, when the spine is exactly
/// that: a nat head spelling `Elim` under six arguments. Anything else is
/// `dispatch_bplan`'s to read.
fn elim_of_spine(spine: &V) -> Option<Elim> {
    let Val::App(f5, o) = &**spine else { return None };
    let Val::App(f4, m) = &**f5 else { return None };
    let Val::App(f3, z) = &**f4 else { return None };
    let Val::App(f2, a) = &**f3 else { return None };
    let Val::App(f1, l) = &**f2 else { return None };
    let Val::App(head, p) = &**f1 else { return None };
    let Val::Nat(name) = &**head else { return None };
    (prim_named(name) == Some("Elim")).then(|| Elim {
        p: p.clone(),
        l: l.clone(),
        a: a.clone(),
        z: z.clone(),
        m: m.clone(),
        o: o.clone(),
    })
}

/// Longest spine `evaluate_spine` answers itself: `3k` steps under a layer
/// stays below `MEMO_MIN_STEPS`, so no layer of it can be remembered.
const SPINE_KNOWN_LAYERS: usize = 20;
const _: () = assert!(3 * SPINE_KNOWN_LAYERS < MEMO_MIN_STEPS as usize);

/// The layer count of a spine `App(…App(n, a1)…, ak)` whose head is a nat,
/// when it is at most `SPINE_KNOWN_LAYERS` deep.
fn spine_known(v: &V) -> Option<usize> {
    let mut layers = 0usize;
    let mut cur: &Val = v;
    loop {
        match cur {
            Val::App(f, _) => {
                layers += 1;
                if layers > SPINE_KNOWN_LAYERS {
                    return None;
                }
                cur = f;
            }
            Val::Nat(_) => return Some(layers),
            _ => return None,
        }
    }
}
```

`<0>`'s forced argument is likewise a spine, `(inner a1 … aN)`, and the
inner nat picks the constructor. The three rules are transcribed from
`SPEC.txt` rather than from any implementation:

    S0(0 i)           = Ei; <i>
    S0(1 a m b)       = Ea; J(Na+1)mb
    S0(2 p l a z m o) = Eo; Cplazmo

Two differences from the legacy reading are worth naming because they are
easy to mistake for tidying. `S0(0 i)` **evaluates** `i` before pinning —
the old opcode-0 path pinned its argument untouched. And `S0(1 …)` takes
`Na+1`, reserving the self-slot, where the old opcode-1 path took the
arity verbatim. Both were adjudicated against all four spec copies and
against reaver's `Plan.hs`, which has no `op 1` or `op 2` clause at all
(D-001, D-001b).

<a name="chunk-dispatch-core"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#dispatch-core`</sub>

```rust {#dispatch-core}
/// `S0`: the core dispatcher. `parts` is the forced `(inner a1 … aN)` spine.
///
/// An unknown inner opcode, or a spine whose head is not a nat, is an error
/// rather than a fallback. The spec names three cases; a fourth is a
/// malformed program, and answering one would be inventing semantics.
/// `vals` is unused: every arm of `S0` pushes WORK, and the value it
/// eventually yields is pushed by the continuation that work lands on. The
/// parameter stays for symmetry with `dispatch_bplan`, which has the same
/// shape and the same reason not to use it.
fn dispatch_core(
    parts: Vec<V>,
    work: &mut Vec<Work>,
    _vals: &mut Vec<V>,
) -> Result<(), EvalError> {
    let head = match parts.first() {
        Some(h) => h.clone(),
        None => {
            return Err(EvalError::InvalidInput {
                context: "S0",
                detail: "empty argument spine".into(),
            })
        }
    };
    let inner = match &*head {
        Val::Nat(n) => n.clone(),
        _ => {
            return Err(EvalError::InvalidInput {
                context: "S0",
                detail: "argument spine head is not a nat".into(),
            })
        }
    };
    let rest = &parts[1..];
    // Each rule fixes its argument count, so a spine carrying more is not an
    // over-application to tolerate — it is a program the rules do not cover.
    // Reading positionally and dropping the surplus is how `(<0> (0 7 9))`
    // came to pin 7 and discard 9 without a word (D-006).
    let expect = |n: usize| -> Result<(), EvalError> {
        if rest.len() == n {
            Ok(())
        } else {
            Err(EvalError::InvalidInput {
                context: "S0",
                detail: format!("inner opcode {inner} takes {n} arguments, got {}", rest.len()),
            })
        }
    };
    match inner.small() {
        // S0(0 i) = Ei; <i>
        Some(0) => {
            expect(1)?;
            let i = value_at(rest, 0, "S0(Pin)")?.clone();
            work.push(Work::K(K::CorePin));
            work.push(Work::Eval { v: i, depth: 0 });
        }
        // S0(1 a m b) = Ea; J(Na+1)mb
        Some(1) => {
            expect(3)?;
            let a = value_at(rest, 0, "S0(Law)")?.clone();
            let m = value_at(rest, 1, "S0(Law)")?.clone();
            let b = value_at(rest, 2, "S0(Law)")?.clone();
            work.push(Work::K(K::CoreLaw { m, b }));
            work.push(Work::Eval { v: a, depth: 0 });
        }
        // S0(2 p l a z m o) = Eo; Cplazmo — BMatch forces the scrutinee.
        Some(2) => {
            expect(6)?;
            work.push(Work::BMatch(Elim::of(rest, "S0(Elim)")?));
        }
        _ => return Err(EvalError::UnknownInnerOpcode(inner.to_biguint())),
    }
    Ok(())
}
```

The op-66 argument, once forced, is a spine `("Name" a1 … aN)`. One
constructor name intercepts *before* the eager-argument machinery. `Elim`
must, because its handlers are not evaluated: `Plan.hs` builds the match
from them as given and forces only the scrutinee. Everything else,
`Pin` and `Law` included, resolves its name nat (possibly through the
compiler's quoted form) and joins the primitive table, which evaluates
their arguments as `Plan.hs` and `SPEC.txt` do (D-028, D-031):

<a name="chunk-dispatch-bplan"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#dispatch-bplan`</sub>

```rust {#dispatch-bplan}
/// `_bop`'s opcode-66 arm — the Elim intercept when the spine head is a
/// bare nat, then plan.py's `_bplan_op` name resolution for the rest.
/// `vals` is unused, as in `dispatch_core`: every arm pushes work.
fn dispatch_bplan(parts: Vec<V>, work: &mut Vec<Work>, _vals: &mut Vec<V>) -> Result<(), EvalError> {
    if parts.is_empty() {
        return err("bplan: empty parts");
    }
    let first = value_at(&parts, 0, "BPLAN dispatch")?;
    if let Val::Nat(head) = &**first {
        // Lazy on purpose: building the error eagerly on this per-step path cost 4% more instructions (small bench).
        #[allow(clippy::unnecessary_lazy_evaluations)]
        let args = parts
            .get(1..)
            .ok_or_else(|| EvalError::InternalInvariant("BPLAN parts tail missing"))?;
        // The Elim intercept: a match whose handlers stay unevaluated.
        if prim_named(head) == Some("Elim") && args.len() == 6 {
            work.push(Work::BMatch(Elim::of(args, "BPLAN Elim")?));
            return Ok(());
        }
    }
    // `plan.py nat_str_extract`: the op-name nat may arrive directly or in
    // quoted form `A(N(0), nat)` — resolved by BplanName/BplanNameQuoted.
    let head = value_at(&parts, 0, "BPLAN name")?.clone();
    work.push(Work::K(K::BplanName { parts }));
    work.push(Work::Eval { v: head, depth: 0 });
    Ok(())
}
```

## The named primitives

The named primitives are their own file beside the evaluator,
`eval_bplan.rs`: which arguments each forces, the names they are spelled
by, their dispatch and their combine.

<a name="chunk-eval-bplan"></a><sub>[`src/eval_bplan.rs`](../../crates/x0k-plan/src/eval_bplan.rs) · `#eval-bplan` · assembles [prim-tables](#chunk-prim-tables) · [prim-names](#chunk-prim-names) · [dispatch-prim](#chunk-dispatch-prim) · [prim-combine](#chunk-prim-combine)</sub>

```rust {#eval-bplan file="src/eval_bplan.rs"}
//! BPLAN's named primitives: which arguments each forces, the names they
//! are spelled by, their dispatch and their combine
//! (`corpora/x0k/implementation/plan-vm/machine.md`).
use super::*;

<<prim-tables>>

<<prim-names>>

<<dispatch-prim>>

<<prim-combine>>
```

The prim layer is mostly bookkeeping around one idea: each op evaluates
some prefix of its arguments eagerly (`ev` calls in the reference) and
then combines pure results. The two tables encode which prefix and what
the reference's `need()` check demands — they differ for `Seq` and
`Trace`, which accept two arguments but force fewer:

<a name="chunk-prim-tables"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#prim-tables`</sub>

```rust {#prim-tables}
/// How many leading args a named prim evaluates eagerly (`ev` calls in
/// plan.py's `_BPLAN_IMPLS`). `Seq` and `Trace` evaluate only their first;
/// `Elim` none (handled before the eager loop).
pub(super) fn prim_eager_count(name: &str) -> usize {
    match name {
        // `Trace` is 1, not 0: at 0 it would return its second argument
        // without evaluating its first at all, alone among the prims. All
        // three references disagree (D-013): legacy, marduk and reaver each
        // error on `Trace((<42> 0), 5)`. Trace *prints* its first argument,
        // so it cannot be lazy in it.
        "Pin" | "Inc" | "Dec" | "Force" | "Bex" | "Type" | "IsPin" | "IsLaw" | "IsApp"
        | "IsNat" | "Hd" | "Sz" | "Unpin" | "Seq" | "Trace" | "Throw" => 1,
        "Add" | "Sub" | "Mul" | "Div" | "Mod" | "Eq" | "Cmp" | "Lsh" | "Rsh" => 2,
        "Law" => 3,
        // PANIC-JUSTIFIED: dispatch_prim rejects unknown names before constructing K::Prim.
        _ => 0,
    }
}

/// Declared arity for the `need()` check (may exceed the eager count:
/// `Seq`/`Trace` take 2 but evaluate only the first).
fn prim_need(name: &str) -> usize {
    match name {
        "Seq" | "Trace" | "Try" => 2,
        "Elim" => 6,
        other => prim_eager_count(other).max(1),
    }
}
```

A primitive is named by a natural — its name's bytes, little-endian — and
reading one by decoding it into a `String` and comparing text would cost an
allocation and a UTF-8 check on every primitive call. Every name fits in
eight bytes, so each is one word, and the words are constants: a
name resolves by comparing machine words, and a natural too wide for a word
names no primitive at all. The static spelling it resolves to is what a
frame carries from there on. An unknown name still decodes, but only to
spell the refusal:

<a name="chunk-prim-names"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#prim-names`</sub>

```rust {#prim-names}
/// A name as the natural it is written as: its bytes, little-endian. Every
/// primitive's name fits in eight bytes, so each is one word.
const fn word(name: &str) -> u64 {
    let bytes = name.as_bytes();
    let mut word = 0u64;
    let mut i = 0;
    while i < bytes.len() {
        word |= (bytes[i] as u64) << (8 * i);
        i += 1;
    }
    word
}

/// The named primitive a nat spells, as the one static spelling a frame
/// carries. Compared as a word: no primitive name is longer than one, so a
/// nat that does not fit in one names none of them.
pub(crate) fn prim_named(name: &Nat) -> Option<&'static str> {
    const PIN: u64 = word("Pin");
    const LAW: u64 = word("Law");
    const ELIM: u64 = word("Elim");
    const INC: u64 = word("Inc");
    const DEC: u64 = word("Dec");
    const FORCE: u64 = word("Force");
    const ADD: u64 = word("Add");
    const SUB: u64 = word("Sub");
    const MUL: u64 = word("Mul");
    const DIV: u64 = word("Div");
    const MOD: u64 = word("Mod");
    const EQ: u64 = word("Eq");
    const CMP: u64 = word("Cmp");
    const LSH: u64 = word("Lsh");
    const RSH: u64 = word("Rsh");
    const BEX: u64 = word("Bex");
    const TYPE: u64 = word("Type");
    const ISPIN: u64 = word("IsPin");
    const ISLAW: u64 = word("IsLaw");
    const ISAPP: u64 = word("IsApp");
    const ISNAT: u64 = word("IsNat");
    const HD: u64 = word("Hd");
    const SZ: u64 = word("Sz");
    const UNPIN: u64 = word("Unpin");
    const SEQ: u64 = word("Seq");
    const TRACE: u64 = word("Trace");
    const THROW: u64 = word("Throw");
    const TRY: u64 = word("Try");
    Some(match name.small()? {
        PIN => "Pin",
        LAW => "Law",
        ELIM => "Elim",
        INC => "Inc",
        DEC => "Dec",
        FORCE => "Force",
        ADD => "Add",
        SUB => "Sub",
        MUL => "Mul",
        DIV => "Div",
        MOD => "Mod",
        EQ => "Eq",
        CMP => "Cmp",
        LSH => "Lsh",
        RSH => "Rsh",
        BEX => "Bex",
        TYPE => "Type",
        ISPIN => "IsPin",
        ISLAW => "IsLaw",
        ISAPP => "IsApp",
        ISNAT => "IsNat",
        HD => "Hd",
        SZ => "Sz",
        UNPIN => "Unpin",
        SEQ => "Seq",
        TRACE => "Trace",
        THROW => "Throw",
        TRY => "Try",
        _ => return None,
    })
}
```

<a name="chunk-dispatch-prim"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#dispatch-prim`</sub>

```rust {#dispatch-prim}
/// `plan.py _bplan_op` + `_BPLAN_IMPLS`, after the op name is resolved.
pub(super) fn dispatch_prim(
    name_nat: &Nat,
    parts: Vec<V>,
    work: &mut Vec<Work>,
    // Read only by `Try`, which marks how far a throw cuts it back. Every
    // arm schedules work rather than pushing a value directly.
    vals: &mut Vec<V>,
) -> Result<(), EvalError> {
    let Some(name) = prim_named(name_nat) else {
        return match nat_str(name_nat) {
            Some(name) => err(format!("bplan: unknown op {name:?} (nat {name_nat})")),
            None => err(format!("bplan: unknown op (nat {name_nat})")),
        };
    };
    // The name is already read; the rest of the spine is the arguments.
    let mut args = parts;
    if args.is_empty() {
        return Err(EvalError::InternalInvariant("primitive parts tail missing"));
    }
    args.remove(0);
    let need = prim_need(name);
    // EVERY named op takes its arity exactly. `Plan.hs` writes each one as a
    // pattern match on an exact argument list — `op 66 ["IsLaw", x]` — and
    // ends the family with a catch-all that errors: `op o (x : xs) = error
    // ("no primop " …)` (`src/hs/Plan.hs:473`, confirmed by running
    // `(<66> ("IsLaw" 5 9))` under `plan-assembler`). marduk agrees.
    //
    // This used to hold only for `Law` and `Elim`, on the note that "the
    // reference indexes args for general prims (extras ignored)". That was
    // the *legacy* reference. Indexing and ignoring the surplus is the same
    // silent-wrong-answer shape as D-001b and D-006 — a program says
    // something the rules do not define and gets an answer anyway
    // (adjudication D-008).
    if args.len() != need {
        return err(format!(
            "bplan {name}: expected {need} args, got {}",
            args.len()
        ));
    }
    match name {
        "Elim" => {
            work.push(Work::BMatch(Elim::of(&args, "BPLAN Elim")?));
        }
        "Try" => {
            // `f x`, forced whole as `Force` forces it, under a catch frame
            // that answers `(0 v)`, or `(1 payload)` for a throw beneath it.
            let applied = app(value_at(&args, 0, "BPLAN Try")?.clone(), value_at(&args, 1, "BPLAN Try")?.clone());
            work.push(Work::K(K::Caught { height: vals.len() }));
            work.push(Work::K(K::Prim(Box::new(PrimFrame { name: "Force", args: vec![applied.clone()], acc: Vec::new() }))));
            work.push(Work::Eval { v: applied, depth: 0 });
        }
        _ => {
            // Eager-argument loop: evaluate args[0..eager_count] in order,
            // then combine.
            let first = value_at(&args, 0, "BPLAN primitive")?.clone();
            work.push(Work::K(K::Prim(Box::new(PrimFrame {
                name,
                args,
                acc: Vec::new(),
            }))));
            work.push(Work::Eval { v: first, depth: 0 });
        }
    }
    Ok(())
}
```

The combine step is a page of arithmetic casework — grungy, shown once,
with the interesting exceptions called out rather than narrated per line.
`Sub` and `Dec` saturate at zero; `Div`/`Mod` by zero are zero, not
errors; `Cmp` is three-valued; `Seq` forces its first argument purely for
the side effect of divergence and returns the second *unforced*; the
`Law` arm here is the one BPLAN law constructor, `+1` and all; `Hd`
walks to the head of the whole spine, where `Sz` counts its layers. Shift
counts beyond u64 are a clean error on this side and unbounded allocation
in CPython —
the documented parity non-goal, since the fuzz generator keeps shifts
small for exactly this reason. `sum`'s `Core.PLAN.inc` calls land in the
`Inc` arm; three of them, one per cons, and the final `6` is
`prim_combine`'s last word on the carried example.

A count in range is not a width in range, though: `Bex 2^40` is a legal
shift whose answer is 128 GiB, and `Mul` squares a width per step. These
arms are the only places a natural grows faster than its inputs (an
`Add` or an `Inc` grows one bit; every jet's answer is bounded by its
arguments: a length, a byte, a slice, an `i128`), so they carry the
machine's **width bound**: no natural wider than
[`nat_width_limit`] bits (`DEFAULT_NAT_WIDTH_BITS`, 2^32 bits or 512 MiB,
unless the host sets another) is built. `Bex`, `Lsh` and `Mul` know a
lower bound on their answer's width before they compute it, and refuse
past the bound with `ResourceLimit { resource: "natural width (bits)" }`
before allocating; every arithmetic answer is checked once built, which
catches the one bit an `Add` or a product's exact width can add. A word is
never wider than 64 bits and the bound never narrower, so the check on the
common path is the word test it already makes. The bound is a property of
the host, not of the program, so `vm_server` reports it in its hello
(`limits.nat_bits`); below it, no answer changes.

<a name="chunk-nat-width"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#nat-width`</sub>

```rust {#nat-width}
/// The widest natural the machine builds unless its host says otherwise:
/// 2^32 bits, 512 MiB, far past the widest a request can carry (a wire
/// frame is 32 MiB) and far under a host's memory.
pub const DEFAULT_NAT_WIDTH_BITS: u64 = 1 << 32;

thread_local! {
    static NAT_WIDTH_BITS: std::cell::Cell<u64> = const { std::cell::Cell::new(DEFAULT_NAT_WIDTH_BITS) };
}

/// Refuse to build a natural wider than `bits` on this thread from now on
/// (at least 64: a word is always buildable).
pub fn set_nat_width_limit(bits: u64) {
    NAT_WIDTH_BITS.with(|limit| limit.set(bits.max(64)));
}

/// The widest natural this thread builds, in bits.
pub fn nat_width_limit() -> u64 {
    NAT_WIDTH_BITS.with(std::cell::Cell::get)
}

/// The refusal of a natural at least `bits` wide, when that is past the
/// bound: called with a lower bound on an answer's width before it is
/// computed, and with its exact width after.
#[inline]
fn within_width(bits: u64) -> Result<(), EvalError> {
    let limit = nat_width_limit();
    if bits > limit {
        return Err(EvalError::ResourceLimit { resource: "natural width (bits)", limit });
    }
    Ok(())
}

/// An arithmetic answer, refused when it came out past the bound.
#[inline]
fn bounded(n: Nat) -> Result<V, EvalError> {
    if n.small().is_none() {
        within_width(n.bits())?;
    }
    Ok(nat_val(n))
}

/// A new law's arity, `Na + 1`, refused past the bound like any other
/// answer: `Elim`'s law arm hands it back as a natural. Both law
/// constructors, the core `S0(1 a m b)` and BPLAN's `Law`, take it here.
fn law_arity(a: BigUint) -> Result<BigUint, EvalError> {
    let arity = a + 1u32;
    within_width(arity.bits())?;
    Ok(arity)
}
```

<a name="chunk-prim-combine"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#prim-combine`</sub>

```rust {#prim-combine}
/// Pure combine step once a prim's eager arguments are normalized.
/// `acc[i]` is the normal form of `args[i]`.
pub(super) fn prim_combine(name: &str, args: &[V], acc: &[V]) -> EvalResult {
    // `nat(evaluate(arg))` — the pervasive argument shape of arithmetic ops.
    let n = |i: usize| -> Result<Nat, EvalError> {
        Ok(nat_of(value_at(acc, i, "primitive normalized argument")?))
    };
    // A shift count past a machine word (D-036). No natural is 2^64 bits
    // wide, so a right shift by that much leaves nothing and zero shifted
    // left is zero; a left shift of anything else, or a power of two, is
    // wider than any bound a host can set, and refuses as that bound does.
    let past_any_width = || EvalError::ResourceLimit { resource: "natural width (bits)", limit: nat_width_limit() };
    let one = Nat::from(1u64);
    Ok(match name {
        "Pin" => pin(value_at(acc, 0, "BPLAN Pin")?.clone()),
        "Law" => {
            // Per Plan.hs: L (nat a + 1) m b — evaluated fields, +1 arity.
            // The arity is a natural `Elim` hands back, so its one bit of
            // growth is held to the width bound like `Inc`'s.
            law(
                law_arity(n(0)?.to_biguint())?,
                value_at(acc, 1, "BPLAN Law")?.clone(),
                value_at(acc, 2, "BPLAN Law")?.clone(),
            )
        }
        "Inc" => bounded(n(0)?.add(&one))?,
        "Dec" => nat_val(n(0)?.sub_clamped(&one)),
        // `Force` never reaches here: its frame starts the deep walk
        // (`K::Deep`) once its argument is at weak head.
        "Force" => return Err(EvalError::InternalInvariant("BPLAN Force is the deep walk's, not a combine")),
        "Throw" | "Try" => return Err(EvalError::InternalInvariant("BPLAN Throw and Try are the machine's frames, not a combine")),
        "Add" => bounded(n(0)?.add(&n(1)?))?,
        "Sub" => nat_val(n(0)?.sub_clamped(&n(1)?)),
        "Mul" => {
            let (x, y) = (n(0)?, n(1)?);
            // A product of nonzero naturals is at least one bit short of
            // their widths together.
            if !x.is_zero() && !y.is_zero() {
                within_width(x.bits().saturating_add(y.bits()).saturating_sub(1))?;
            }
            bounded(x.mul(&y))?
        }
        "Div" => nat_val(n(0)?.div(&n(1)?)),
        "Mod" => nat_val(n(0)?.rem(&n(1)?)),
        "Eq" => nat_u(if n(0)? == n(1)? { 1 } else { 0 }),
        "Cmp" => nat_u(match n(0)?.cmp(&n(1)?) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater => 2,
        }),
        "Lsh" => {
            let x = n(0)?;
            if x.is_zero() {
                nat_u(0)
            } else {
                let by = n(1)?.small().ok_or_else(past_any_width)?;
                within_width(x.bits().saturating_add(by))?;
                bounded(x.shl(by))?
            }
        }
        "Rsh" => match n(1)?.small() {
            Some(by) => nat_val(n(0)?.shr(by)),
            None => nat_u(0),
        },
        "Bex" => {
            let by = n(0)?.small().ok_or_else(past_any_width)?;
            within_width(by.saturating_add(1))?;
            bounded(one.shl(by))?
        }
        "Type" => nat_u(match &**value_at(acc, 0, "BPLAN Type")? {
            Val::Nat(_) => 0,
            Val::Pin { .. } => 1,
            Val::Law { .. } => 2,
            Val::App(_, _) => 3,
            // Unreachable through data: `Type`'s argument is evaluated, and
            // evaluating a hole errors above. Named rather than defaulted so
            // that a sixth constructor breaks the build here.
            Val::Hol => return Err(EvalError::HoleEncountered("BPLAN Type")),
        }),
        "IsPin" => nat_u(matches!(&**value_at(acc, 0, "BPLAN IsPin")?, Val::Pin { .. }) as u64),
        "IsLaw" => nat_u(matches!(&**value_at(acc, 0, "BPLAN IsLaw")?, Val::Law { .. }) as u64),
        "IsApp" => nat_u(matches!(&**value_at(acc, 0, "BPLAN IsApp")?, Val::App(_, _)) as u64),
        "IsNat" => nat_u(matches!(&**value_at(acc, 0, "BPLAN IsNat")?, Val::Nat(_)) as u64),
        // `Plan.hs`: `Hd r = case r of A f _ -> f; x -> x`, where `A f xs`
        // holds the whole spine, so `f` is its head, not one level down
        // (D-030). Anything that is not an application is its own head.
        "Hd" => {
            let mut v = value_at(acc, 0, "BPLAN Hd")?.clone();
            while let Val::App(f, _) = &*v {
                let next = f.clone();
                v = next;
            }
            v
        }
        "Unpin" => match &**value_at(acc, 0, "BPLAN Unpin")? {
            Val::Pin { inner, .. } => inner.clone(),
            _ => nat_u(0),
        },
        "Sz" => {
            let mut v = value_at(acc, 0, "BPLAN Sz")?.clone();
            let mut count: u64 = 0;
            while let Val::App(f, _) = &*v {
                count = count.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
                    context: "BPLAN Sz application count",
                    value: count.to_string(),
                })?;
                let next = f.clone();
                v = next;
            }
            nat_u(count)
        }
        // ev(0) forced for effect (of divergence), discarded; second arg
        // returned unforced.
        "Seq" => value_at(args, 1, "BPLAN Seq")?.clone(),
        // `Trace` is the same shape, and it says what it forced: to the
        // timeline, never into the answer (D-013; "What `Trace` says" below).
        "Trace" => {
            trace(value_at(acc, 0, "BPLAN Trace")?);
            value_at(args, 1, "BPLAN Trace")?.clone()
        }
        other => return err(format!("bplan: no combine for {other:?}")),
    })
}
```

### Throw and Try

A program can fail on purpose, and a program that runs code it did not
write can catch that failure as data. The two named primitives are
Reaver's, with Reaver's shapes (`sol-plunder/reaver`, `src/hs/Plan.hs`
435-436 and 515-518):
- **`Throw r`** forces `r` whole and throws it.
- **`Try f x`** forces `f x` whole and answers `(0 v)`. If something
  beneath it throws `p`, it answers `(1 p)` instead.

`Try` catches a throw and nothing else. An evaluator fault (an unknown
op, a refused law, a spent budget) is not a throw, and it ends the run
exactly as it did before, `Try` or not. That split is deliberate. A
program's own failure is a value its caller may handle. A fault in the
machine, or in a program the evaluator refuses to run, is no value of
the program's.

Both are frames on the machine's own stack, not host exceptions.
- **`Try`** pushes a catch frame that records how deep the value stack
  stood, then forces `f x` the way `Force` does.
- **`Throw`** forces its payload the same way, then the loop unwinds:
  - it drops every frame above the nearest catch frame, so nothing a
    dropped frame was waiting for is remembered;
  - it cuts the value stack back to where the `Try` began;
  - and it answers `(1 p)` there.
- **With no catch frame** on the machine, the run ends
  `EvalError::Thrown`. That carries the payload as its canonical seed,
  so the value comes back by loading it, and its form
  (`x0k:implementation/plan-vm/notation`), which is all its text names:
  an error's text reaches journals, replies and logs, where a value the
  program was given back from memory may never be spelled. It is not a
  fault, so the PLAN adapter can tell the two apart.

A jet's seam runs machines of its own, which have no catch frame, so a
throw on one of them must not escape past a `Try` that the call sits
under.
- **To normalize the jetted law's arguments:** an argument that throws
  already declines the jet, because the seam declines on any argument
  that will not normalize, by error or by divergence.
- **The canary's reference run of the interpreted law:** when the law's
  own body throws there, `seam_of` declines the jet too.

Either way the law's body then runs on this machine and throws there,
and the nearest `Try` catches it, as it would have with no jet at all.
The suite pins both cases with a jet that would answer 70.

<a name="chunk-throw-try-tests"></a><sub>[`tests/throw_try.rs`](../../crates/x0k-plan/tests/throw_try.rs) · `#throw-try-tests`</sub>

```rust {#throw-try-tests file="tests/throw_try.rs"}
//! BPLAN's `Throw` and `Try`, held to Reaver's (`src/hs/Plan.hs` 435-436
//! and 515-518) (`corpora/x0k/implementation/plan-vm/machine.md`).
use num_bigint::BigUint;
use x0k_plan::eval::{clear_jets, force, register_jet_law, set_jet_mode, EvalError, JetMode};
use x0k_plan::seed::{load_seed, save_canonical_seed};
use x0k_plan::value::{app, law, nat_big, nat_u, pin, str_nat, V};

/// The spine `("name" a1 … aN)` a named primitive reads.
fn spine(name: &str, args: &[V]) -> V {
    args.iter().cloned().fold(nat_big(str_nat(name)), app)
}

/// A call of the named primitive `name` with `args`: `<66>` on its spine.
fn named(name: &str, args: &[V]) -> V {
    app(pin(nat_u(66)), spine(name, args))
}

/// `Try <66> s`: the call `s` spells, under a catch frame.
fn tried(s: V) -> V {
    named("Try", &[pin(nat_u(66)), s])
}

fn tagged(tag: u64, v: V) -> V {
    app(nat_u(tag), v)
}

fn same(got: &V, want: &V) -> bool {
    save_canonical_seed(got).expect("a seed") == save_canonical_seed(want).expect("a seed")
}

fn answered(v: V) -> V {
    force(v).expect("answered")
}

#[test]
fn a_try_answers_zero_with_what_nothing_threw_and_one_with_what_was_thrown() {
    assert!(same(&answered(tried(spine("Inc", &[nat_u(4)]))), &tagged(0, nat_u(5))), "nothing thrown: (0 v)");
    assert!(same(&answered(tried(spine("Throw", &[nat_u(7)]))), &tagged(1, nat_u(7))), "thrown: (1 payload)");
    let unforced = app(nat_u(5), named("Inc", &[nat_u(6)]));
    assert!(same(&answered(tried(spine("Throw", &[unforced]))), &tagged(1, app(nat_u(5), nat_u(7)))),
        "a payload is forced whole before it is thrown");
    let deep = named("Try", &[nat_u(5), named("Throw", &[nat_u(2)])]);
    assert!(same(&answered(deep), &tagged(1, nat_u(2))), "a throw met while forcing what a Try answers is caught");
}

#[test]
fn the_nearest_try_catches_and_the_machine_goes_on_past_it() {
    let nested = tried(spine("Try", &[pin(nat_u(66)), spine("Throw", &[nat_u(7)])]));
    assert!(same(&answered(nested), &tagged(0, tagged(1, nat_u(7)))), "the inner Try caught it; the outer saw a value");
    let after = named("Hd", &[tried(spine("Throw", &[nat_u(7)]))]);
    assert!(same(&answered(after), &nat_u(1)), "the machine reads the caught answer on, its stacks whole");
}

#[test]
fn a_throw_no_try_catches_ends_the_run_thrown_and_never_as_a_fault() {
    let secret = nat_big(str_nat("alice-secret"));
    match force(named("Throw", &[secret.clone()])) {
        Err(thrown @ EvalError::Thrown { .. }) => {
            let EvalError::Thrown { seed, .. } = &thrown else { unreachable!() };
            assert!(same(&load_seed(seed).expect("the payload loads back"), &secret));
            let text = thrown.to_string();
            assert!(text == "thrown: a nat" && !text.contains(&str_nat("alice-secret").to_string()),
                "the text names the payload's form, never its value: {text}");
        }
        other => panic!("an uncaught throw ends the run Thrown: {other:?}"),
    }
}

#[test]
fn a_try_never_catches_an_evaluator_fault() {
    let faulted = force(tried(spine("NoSuchOp", &[nat_u(1)])));
    assert!(matches!(faulted, Err(EvalError::InvalidInput { .. })), "the fault ends the run: {faulted:?}");
}

/// A law that answers its argument, and a jet for it that would answer 70
/// had the seam read the argument.
fn through() -> V {
    law(BigUint::from(1u32), nat_big(str_nat("through")), nat_u(1))
}

fn seventy(_: &[V]) -> Option<V> {
    Some(nat_u(70))
}

/// A law whose body throws its argument: `<66> ("Throw" x)`.
fn thrower() -> V {
    let apply = |f: V, x: V| app(app(nat_u(0), f), x);
    law(BigUint::from(1u32), nat_big(str_nat("thrower")), apply(pin(nat_u(66)), apply(nat_big(str_nat("Throw")), nat_u(1))))
}

#[test]
fn a_throw_in_a_jets_canary_run_declines_it_and_the_nearest_try_catches_the_throw() {
    let law = thrower();
    register_jet_law(&law, seventy).expect("registered");
    set_jet_mode(JetMode::Canary);
    let caught = force(named("Try", &[pin(law), nat_u(4)]));
    clear_jets();
    set_jet_mode(JetMode::Off);
    assert!(same(&caught.expect("caught"), &tagged(1, nat_u(4))), "the canary's throw declined the jet; the law threw here");
}

#[test]
fn an_argument_that_throws_declines_a_jet_and_the_nearest_try_catches_the_throw() {
    let law = through();
    register_jet_law(&law, seventy).expect("registered");
    set_jet_mode(JetMode::On);
    let caught = force(named("Try", &[pin(law), named("Throw", &[nat_u(4)])]));
    clear_jets();
    set_jet_mode(JetMode::Off);
    assert!(same(&caught.expect("caught"), &tagged(1, nat_u(4))), "the jet declined and the law's own path threw");
}
```

### What `Trace` says

`Trace` is the one primitive whose purpose is to be seen. The references
print its first argument; this engine has no console, and since D-013 it
forced the argument and dropped it, which made every `trace` a Gallowglass
author wrote a silent `Seq`. Now the forced value goes to the timeline as a
`vm_trace` row, tagged with the open segment's host and position and its
ordinal among the segment's traces. The answer is untouched: `Trace` still
returns its second argument, so nothing a reduction computes depends on
whether anyone is watching.

A row costs what a primitive does not, so its volume is bounded twice. **Per
segment**, the first `TRACE_ROWS_PER_SEGMENT` traces are written and the
rest only counted: the `vm_segment` row carries `traces` and `trace_rows`,
so a segment that traced in a loop says how many it did and how many were
shown. A thread outside every segment shares one such allowance for its
life. **Per row**, the text is at most `TRACE_TEXT_BYTES`, and a value is
never serialized whole to get it: a natural whose bytes are printable UTF-8
is the text Gallowglass's strings are, cut to length; any other natural is
written as a number up to 256 bits and as its size beyond, and one wider than
64 KiB is written as its size without its bytes being read; anything else is
a sketch of its shape that stops after `TRACE_SKETCH_NODES` nodes. Together that is
at most 64 rows of at most 256 bytes per segment, whatever the program does.
Counting is always on and costs two increments per trace; writing needs the
`timeline` feature, and the event's fields are listed with the segment's
("What a segment reports").

<a name="chunk-trace"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#trace`</sub>

```rust {#trace}
/// `vm_trace` rows one segment writes before its traces are only counted.
pub const TRACE_ROWS_PER_SEGMENT: u64 = 64;

/// The most text one `vm_trace` row carries.
#[cfg(feature = "timeline")]
const TRACE_TEXT_BYTES: usize = 256;

/// The widest natural whose bytes a row reads for its text, 64 KiB; wider
/// ones are written as their size, so a row never copies a huge value.
#[cfg(feature = "timeline")]
const TRACE_NAT_BITS: u64 = 8 << 16;

/// Nodes a sketch of a non-natural traced value visits before it stops.
#[cfg(feature = "timeline")]
const TRACE_SKETCH_NODES: u32 = 32;

thread_local! {
    /// `Trace` calls on this thread, ever: read as a difference.
    static TRACES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// `Trace` calls in the innermost open scope, which a [`Segment`] sets
    /// aside and restores.
    static TRACE_ROWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The innermost open segment's label, for the rows reduction writes.
    static OPEN_LABEL: std::cell::RefCell<Option<Rc<SegmentLabel>>> =
        const { std::cell::RefCell::new(None) };
}

/// Count a trace, and write its row while the scope has allowance left.
fn trace(message: &V) {
    TRACES.with(|n| n.set(n.get().saturating_add(1)));
    let ordinal = TRACE_ROWS.with(|rows| rows.replace(rows.get().saturating_add(1)));
    #[cfg(feature = "timeline")]
    if ordinal < TRACE_ROWS_PER_SEGMENT {
        emit_trace(message, ordinal);
    }
    #[cfg(not(feature = "timeline"))]
    let _ = (message, ordinal);
}

/// Rows the innermost open scope has written.
fn trace_rows_written() -> u64 {
    if cfg!(feature = "timeline") {
        TRACE_ROWS.with(std::cell::Cell::get).min(TRACE_ROWS_PER_SEGMENT)
    } else {
        0
    }
}

/// One `vm_trace` row.
#[cfg(feature = "timeline")]
fn emit_trace(message: &V, ordinal: u64) {
    let (kind, text, truncated) = trace_text(message);
    OPEN_LABEL.with(|open| {
        let open = open.borrow();
        let label = open.as_deref();
        tracing::info!(
            event_type = "vm_trace",
            host = label.map(|l| l.host),
            journal = label.and_then(|l| l.journal.as_deref()),
            seq = label.and_then(|l| l.seq),
            bench = label.and_then(|l| l.bench.as_deref()),
            ordinal,
            kind,
            text = text.as_str(),
            truncated,
            "Trace"
        );
    });
}

/// What a row says a traced value was: `(kind, text, truncated)`.
#[cfg(feature = "timeline")]
fn trace_text(value: &V) -> (&'static str, String, bool) {
    let (kind, mut text) = match &**value {
        Val::Nat(n) if n.bits() > TRACE_NAT_BITS => {
            ("nat", format!("<nat of {} bits>", n.bits()))
        }
        Val::Nat(n) => {
            let bytes = n.to_bytes_le();
            match std::str::from_utf8(&bytes) {
                Ok(text)
                    if !n.is_zero()
                        && text.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') =>
                {
                    ("text", text.to_string())
                }
                _ if n.bits() <= 256 => ("nat", n.to_biguint().to_string()),
                _ => ("nat", format!("<nat of {} bits>", n.bits())),
            }
        }
        _ => {
            let mut sketch = String::new();
            let mut budget = TRACE_SKETCH_NODES;
            trace_sketch(value, &mut sketch, &mut budget);
            ("value", sketch)
        }
    };
    let truncated = text.len() > TRACE_TEXT_BYTES;
    if truncated {
        let mut cut = TRACE_TEXT_BYTES;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    (kind, text, truncated)
}

/// A bounded sketch of a value's shape: `(f x)`, `<pin>`, `{law/arity}`.
#[cfg(feature = "timeline")]
fn trace_sketch(value: &V, out: &mut String, budget: &mut u32) {
    use std::fmt::Write as _;
    if *budget == 0 || out.len() > TRACE_TEXT_BYTES {
        out.push('…');
        return;
    }
    *budget -= 1;
    match &**value {
        Val::Nat(n) if n.bits() <= 64 => {
            let _ = write!(out, "{}", n.small().unwrap_or(0));
        }
        Val::Nat(n) => {
            let _ = write!(out, "<nat of {} bits>", n.bits());
        }
        Val::Pin { inner, .. } => {
            out.push('<');
            trace_sketch(inner, out, budget);
            out.push('>');
        }
        Val::Law { arity, .. } => {
            let _ = write!(out, "{{law/{arity}}}");
        }
        Val::App(f, x) => {
            out.push('(');
            trace_sketch(f, out, budget);
            out.push(' ');
            trace_sketch(x, out, budget);
            out.push(')');
        }
        Val::Hol => out.push_str("<>"),
    }
}
```

The public surface is three thin entries over one machine:

<a name="chunk-entry-points"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#entry-points`</sub>

```rust {#entry-points}
/// `bevaluate`: force a PLAN value to normal form. Preserves sharing (`Rc`
/// identity) exactly where the Python evaluator preserves object identity,
/// and enforces the same PLAN-level depth limit.
pub fn bevaluate(val: V, depth: u64) -> EvalResult {
    run_machine(Work::Eval { v: val, depth })
}

/// `_bapply` as a public entry point.
pub fn apply(f: V, x: V) -> EvalResult {
    run_machine(Work::Apply { f, x })
}

/// Entry point matching `host.substrate.force`.
pub fn force(v: V) -> EvalResult {
    bevaluate(v, 0)
}
```

## Jets: acceleration that must prove it changes nothing

A jet is a native implementation of one specific pinned law, and the
whole design is the containment of one risk: a jet that disagrees with
the law it replaces silently forks the network's semantics. Three rules
contain it. The registry is **empty by default** — every parity lane,
every conformance run, every deployed default executes jetless, so the
substrate's byte-compatibility posture is untouched until someone
explicitly registers acceleration. A jet is keyed by the law's
**content identity** — the BLAKE3 pin id of its seed serialization —
so it can never fire on a law that is not bit-for-bit the one it was
written for; a recompile that changes the law changes its hash and the
jet simply stops firing, which fails safe. And **canary mode** runs
every firing twice — jet natively, law interpreted (with jets
suppressed for the inner run, or a self-jetted law would recurse
forever) — and errs loudly on any disagreement, so a differential gate
can hold a proposed jet against the whole corpus before anyone trusts
it. Where upstream's design quarantines a bad jet and continues, this
harness *fails*: in a conformance tool, a lying jet is a red gate, not
a diagnostic.

A jet declines by returning `None` — partial coverage is legal, the
law's own body is always the fallback. Two honest wrinkles. A jet firing
skips the interpreted body's PLAN-level depth accounting, so a
computation that only *completes* under jets is possible by
construction. And the seam normalizes a registered law's arguments
before offering them, which makes an accelerated application strict in
arguments the law itself might not have scrutinised — measured, not
assumed: `Compiler_nat_byte_len`'s jet fired 218 times in a kernel
compile that entered the law 19,863 times, because every other call
arrived holding a thunk. Both are why the parity lanes run jetless, and
why jet mode is a deliberate, per-process opt-in.

That second wrinkle has two faces, and only one of them is free. `lte`
forces its second argument on the non-zero arm alone, so `lte 0 ⊥` is an
application the law answers without ever looking at ⊥. When ⊥ **errors**,
normalization errors, the seam declines, and the law answers as it always
did: the extra strictness cost a wasted reduction and nothing else. When
⊥ **diverges**, there is nothing to decline on — the seam would hang
where the law answered, and a jet that turns an answer into a hang is a
jet that changed the semantics. So the normalizing run carries a step
budget, `JET_ARG_STEP_BUDGET`, and gives up with `ResourceLimit` when it
is spent — which lands the divergent case back on the error case, the
one that is free. It costs one compare against a local per step.

At 1 M steps the budget is above every argument a `kernel.gls` compile
normalizes: jetted, that compile fires the same 65,096 jets and charges
the same 23,628,777 attributed steps with the budget as without, to the
step. It is **not** above every argument in a bigger compile, and the
measurement says so rather than the constant being raised until it is.
On `orchestrator/strategies.gls` the budget bites: the compile emits the
same 31,103 assembler bytes, but fires 764,822 jets across 221.65 M steps
against 759,817 across 219.87 M unbounded. A declined argument stays a
thunk the law forces for itself, and the memo entries the abandoned run
did not leave change what is shared downstream — so the cost of a bite is
under 1% of the reduction and no byte of the answer. That is the trade
this constant makes: a bounded, announced, sub-percent slowdown on a big
compile in exchange for a class of hang. What the budget cannot bound is
a law that forces a diverging argument *itself* — that divergence is the
law's, and jetted or not, it hangs.

The guard bounds the seam's strictness, not what a run spends. Every step
the seam takes is charged to the run that met the call, declined or fired
(§ "Every run has a step budget"), so a run under a budget of its own meets
it inside an argument's normalization as it would inside the law's body,
and a seam run gets no more than what is left of that budget. The guard
stays because a run nobody budgets has no other bound: without it, `lte 0
⊥` would hang where the law answers. It is the seam's internal guard and
nothing else; under a budget smaller than a million steps it never decides
anything, because the budget refuses the run first.

That has one consequence worth naming. Under a budget, the seam's added
strictness can now cost a run its answer: `lte 0 ⊥` with a budget of a
thousand steps answers jetless in a handful, and jetted spends the thousand
on ⊥ and is refused. The refusal is a resource limit, which every contract
clause is held modulo (`jets.md`, "What each jet promises"), not a
different answer, and a jetless run under the same budget would refuse any
call whose law forces the argument the seam forced. It is the price of one
budget bounding all work, and the ruling accepts it.

Asking a pin for its identity is not free. A pin id hashes a seed
serialization of the pinned law's whole closure; it is remembered on the
node once derived, but a compile builds pin nodes as it runs, and asking
every one would spend a sixth of a jetted self-host compile deriving ids.
Almost none of those pins can be a jet. The seed a pin id hashes encodes the law's name and
arity, so a law whose name and arity match no registered jet's cannot
answer to any registered id — and `register_jet_law` records that shape
beside the id, so the seam rules such a pin out before deriving anything.
A jet registered by bare id, whose law the registry never saw, turns the
filter off: nothing can be ruled out for it.

**Why the seam shares the segment's table.** A nested run — a jet's
argument normalization, a canary's reference run — may share the
segment's table and shares nothing past the segment. That is the ADR's
engine policy, and it is deterministic because jet mode is part of the
configuration a step count is quoted under, so what the seam shares it
shares identically on every run of the segment, and its steps, charged to
the run since 2026-10-04, are the same number every time. A canary's
reference run is still charged to no one: its steps are the jet's
interior. The canary keeps a table of its own anyway,
because it runs while the machine holds the segment's and is a
correctness instrument, not a hot path.

The policy once said a nested run never touches the segment's sharing,
and obeying that was built and measured before the wording changed. A
table of the seam's own for the segment forces every thunk both sides
need once on each; jetted, against the seam on the segment's table:
kernel 48.7 M steps → 98.1 M (1.15 → 2.92 s), strategies 401.7 M → 926.5 M
(11.42 → 30.49 s), expression 959.8 M → 8,247.1 M (27.47 → 282.28 s),
slower jetted than jetless. Jets fired twice as often — 1.75 M to 3.43 M
on expression — because an argument the seam normalized was a thunk the
machine then met again with nothing remembered. A table of its own per
call was worse by orders: a jetted kernel compile had not finished after
1,800 s. On the segment's table the seam takes exactly the steps the
thread-wide table did — 48.7 M, 401.7 M, 959.8 M.

**Finding the jet costs a pointer lookup.** A program's loop calls the same
jetted law on every turn, so what the seam pays to find the jet is paid
every turn. The registry and the argument rules are keyed by the pin id's
text, and hashing and comparing 64 characters on every call was most of
what a jetted call cost past the work itself: with the REPL's checked
`add` jetted, a counting loop's turn cost 7.15e4 instructions on x0k-run,
against 4.2e4 with the machine's own `Add`. Looked up by the pin node, the turn costs
4.81e4. **What holds:** past the shape filter, a pin node is
looked up by its address (`jet_for`); only its first call at an epoch
reads the list of shapes, derives the id and reads the tables, and every
registration, argument rule, clear and exchange of an evaluator's tables
advances the epoch, so the seam never answers from what the tables held
before. A fire is counted against the same node (`JetFires`), folded by
pin id only past `JET_BY_PIN_KEPT` nodes, and a call whose forced
arguments are data already copies none of them: counting a turn's fires
by the id's text and collecting each call's arguments afresh had taken
the turn back up to 5.2e4, and without them it costs 4.71e4. Checked by
`jet_lookup_follows_the_registry`, `fire_counts_by_pin_survive_the_fold`
and by x0k-run's `a_loop_turn_costs_under_its_bound`
(`x0k:implementation/platform/run`).

**A cell a jet reads is evaluated by the running machine, as an argument
is.** A jet's argument may be data at its weak head and still hold calls
inside it: an object a program built with `put` is a call at every cell. A
jet that reads inside its arguments (`Core.Json`'s readers,
`x0k:implementation/plan-vm/jets`, "A call on the way") answers
`ForceCell` when its law's path reaches such a cell.
- The machine evaluates that cell to weak head on its own stack and makes
  the same application again (`K::JetRetry`, `Retried::Cell`).
- What the read has learned travels with the retry (`JetCells`): each
  cell's weak head and where the read's scan resumes. A retry is known by
  its head and arguments' nodes, so nothing one read learned reaches
  another read.
- A cell evaluated for a read is never asked again by it, so every retry
  progresses and a read ends.
- Weak heads also go into `WeakHeads`, a cache by node that a later read
  consults first, and so does an argument a jet always forces
  (`JetArg::Forced`). It is keyed weakly, as the machine's memo is, so a
  cell that died is a miss. It holds at most `WEAK_HEADS_KEPT` weak heads,
  with what they reach, and starts again when full. It is a cache only: at
  a capacity of nothing (`set_weak_heads_capacity`) every read answers the
  same and still ends, slower.
- Every scope's close (`Segment`) lets go of the entries whose cell died,
  with the memo's sweep (`sweep_dead_keys`, "What does it cost to let
  go?"). A weak head can reach much more than its cell. A chain of
  `map_put` calls leaves one entry per put, and each entry's weak head is
  one version of the map. Kept past its segment, with every cell dead, a
  chain of 20,000 puts holds 53 MB of versions where the final map holds
  13 MB; at 60,000 puts it is 174 MB against 34 MB. The close lets all of
  it go.

A decline on an error is a degradation, not an equivalence: the run
answers, but at interpreted speed, and a `ResourceLimit` reached inside
one argument is exactly the shape that would otherwise be silent. So the
seam emits an `obs.tripwire` row when it happens, under `observability`
with the rest of this crate's emission:

<a name="chunk-jets"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#jets`</sub>

```rust {#jets}
/// A jet: native implementation of one specific pinned law. Its
/// arguments arrive **normalized** — the seam evaluates them, because
/// PLAN applies laws to unevaluated thunks and a jet that matched on
/// `Val::Nat` would otherwise decline nearly every call. Returns `None`
/// to decline (the interpreted body is always the fallback).
pub type JetFn = fn(&[V]) -> Option<V>;

/// How the seam treats one argument of a jetted law before the jet reads
/// it. A jet that names nothing has every argument `Guarded`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JetArg {
    /// Evaluated under the seam's guard ([`JET_ARG_STEP_BUDGET`]): the law
    /// may answer without forcing it, so an evaluation past the guard
    /// declines the jet.
    Guarded,
    /// Evaluated under the run's budget alone. The law forces this argument
    /// on every path before it answers, so the work is the law's own, and
    /// declining would only do it twice.
    Forced,
    /// Handed to the jet as it is. The jet stores or returns it and never
    /// reads it, as the law never forces it.
    Untouched,
}

/// Jet execution mode. `Canary` also runs the interpreted body (with
/// jets suppressed) and errs on any disagreement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JetMode {
    Off,
    On,
    Canary,
}

impl JetMode {
    /// The mode as a `vm_segment` row names it.
    pub fn as_str(self) -> &'static str {
        match self {
            JetMode::Off => "off",
            JetMode::On => "on",
            JetMode::Canary => "canary",
        }
    }
}

/// Steps one argument's normalization may take before the seam declines.
/// A bound on the seam's added strictness, not on what a run spends: the
/// steps are charged to the run either way, and the run's own budget is the
/// bound on those. It is what keeps a diverging argument the law never
/// forces from turning the law's answer into a hang, in a run nobody
/// budgets.
///
/// A decline at the guard throws away what the seam evaluated, and the law
/// then evaluates the argument again. That is the right price for an
/// argument the law might never force, and the wrong one for an argument
/// it always forces: a map built by a long loop is such an argument of
/// every lookup, and under the guard each lookup spent the guard's million
/// steps and then built the map by the law. A jet says which of its
/// arguments those are ([`JetArg::Forced`]), and which it never reads at
/// all ([`JetArg::Untouched`]).
pub(crate) const JET_ARG_STEP_BUDGET: u64 = 1_000_000;

/// Fires per pin, counted against the pin node that fired, so a fire is a
/// lookup by address and never a hash of the pin id's text. Each node's
/// entry holds its pin, so no other node takes its address while the entry
/// is here; past [`JET_BY_PIN_KEPT`] nodes the entries are folded into the
/// counts by pin id, which a count reads with them.
#[derive(Default)]
pub(super) struct JetFires {
    by_node: std::collections::HashMap<*const Val, (V, u64), PtrHash>,
    by_id: std::collections::HashMap<String, u64>,
}

impl JetFires {
    fn fire(&mut self, pin: &V) {
        if let Some((_, fires)) = self.by_node.get_mut(&Rc::as_ptr(pin)) {
            *fires = fires.saturating_add(1);
            return;
        }
        if self.by_node.len() >= JET_BY_PIN_KEPT {
            for (_, (node, fires)) in self.by_node.drain() {
                if let Ok(id) = crate::seed::pin_id(&node) {
                    let held = self.by_id.entry(id.to_string()).or_default();
                    *held = held.saturating_add(fires);
                }
            }
        }
        self.by_node.insert(Rc::as_ptr(pin), (pin.clone(), 1));
    }

    fn count_for(&self, pin_id: &str) -> u64 {
        self.by_node.values()
            .filter(|(node, _)| crate::seed::pin_id(node).is_ok_and(|id| id == pin_id))
            .fold(self.by_id.get(pin_id).copied().unwrap_or(0), |sum, (_, fires)| sum.saturating_add(*fires))
    }

    fn clear(&mut self) {
        self.by_node.clear();
        self.by_id.clear();
    }
}

thread_local! {
    pub(super) static JET_REGISTRY: std::cell::RefCell<std::collections::HashMap<String, JetFn>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// How the seam treats each argument of the jets that say, by pin id.
    pub(super) static JET_ARGS: std::cell::RefCell<std::collections::HashMap<String, &'static [JetArg]>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    pub(super) static JET_MODE: std::cell::Cell<JetMode> = const { std::cell::Cell::new(JetMode::Off) };
    /// The last mode other than `Off` set since the innermost segment
    /// opened: the mode its jets could fire under, which a host that arms
    /// jets only around the reduction (`CogCompiler`) has switched back off
    /// by the time the segment closes.
    pub(super) static JET_MODE_ARMED: std::cell::Cell<JetMode> = const { std::cell::Cell::new(JetMode::Off) };
    pub(super) static JET_SUPPRESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(super) static JET_FIRES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Fires per pin ([`JetFires`]). The global counter above cannot tell one jet
    /// firing three times from three jets firing once, which is the
    /// difference between "the registry works" and "this jet works".
    pub(super) static JET_FIRES_BY_PIN: std::cell::RefCell<JetFires> =
        std::cell::RefCell::new(JetFires::default());
    /// The (name, arity) of every law a jet was registered against, or
    /// `None` once a jet arrives by bare pin id and its law is unknown.
    pub(super) static JET_SHAPES: std::cell::RefCell<Option<Vec<(Nat, BigUint)>>> =
        const { std::cell::RefCell::new(Some(Vec::new())) };
    /// One bit per registered shape, by [`shape_bit`]: a law whose bit is
    /// clear matches no shape. All set once any jet's law is unknown.
    pub(super) static JET_SHAPE_FILTER: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
    /// The registry's identity, derived on first ask and forgotten when the
    /// registry changes.
    pub(super) static JET_REGISTRY_ID: std::cell::RefCell<Option<(String, usize)>> =
        const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// Advanced by every change to what the seam would find for a pin: a
    /// registration, an argument rule, a clear, and each exchange of an
    /// evaluator's tables.
    pub(super) static JET_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// What the seam found for each pin node it looked up, and at which
    /// epoch: the jet and its argument rules, or none. Each entry holds its
    /// pin, so no other node takes its address while the entry is here.
    pub(super) static JET_BY_PIN: std::cell::RefCell<std::collections::HashMap<*const Val, (V, u64, FoundJet), PtrHash>> =
        std::cell::RefCell::new(std::collections::HashMap::default());
}

/// A pin's jet and how the seam treats its arguments, or `None`.
pub(super) type FoundJet = Option<(JetFn, &'static [JetArg])>;

/// Pin nodes [`JET_BY_PIN`] holds before it starts again.
pub(super) const JET_BY_PIN_KEPT: usize = 1 << 12;

/// Say that what the seam finds for a pin may have changed.
pub(super) fn jet_epoch_advance() {
    JET_EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1)));
}

/// The jet registered for `pin`, and its argument rules. A pin node asked
/// about again at the same epoch is answered by its address; only its first
/// call reads the shapes, derives the id and looks it up by its text.
pub(super) fn jet_for(pin: &V) -> Result<FoundJet, EvalError> {
    let epoch = JET_EPOCH.with(std::cell::Cell::get);
    let key = Rc::as_ptr(pin);
    let seen = JET_BY_PIN.with(|held| held.borrow().get(&key).filter(|(_, at, _)| *at == epoch).map(|(_, _, found)| *found));
    if let Some(found) = seen {
        return Ok(found);
    }
    let admitted = match &**pin {
        Val::Pin { inner, .. } => jet_shape_admits(inner),
        _ => true,
    };
    let found = if admitted {
        let id = crate::seed::pin_id(pin)?;
        JET_REGISTRY.with(|r| r.borrow().get(id).copied())
            .map(|jet| (jet, JET_ARGS.with(|args| args.borrow().get(id).copied()).unwrap_or(&[])))
    } else {
        None
    };
    JET_BY_PIN.with(|held| {
        let mut held = held.borrow_mut();
        if held.len() >= JET_BY_PIN_KEPT {
            held.clear();
        }
        held.insert(key, (pin.clone(), epoch, found));
    });
    Ok(found)
}

/// Register a jet for the pinned law whose `compute_pin_id` is `pin_id`.
/// The law itself is unknown here, so no application can be ruled out by
/// its shape from now on.
pub fn register_jet(pin_id: String, jet: JetFn) {
    jet_epoch_advance();
    JET_SHAPES.with(|s| *s.borrow_mut() = None);
    JET_SHAPE_FILTER.with(|filter| filter.set([u64::MAX; 4]));
    JET_REGISTRY_ID.with(|id| *id.borrow_mut() = None);
    JET_REGISTRY.with(|r| r.borrow_mut().insert(pin_id, jet));
}

/// Register a jet for `pin(law)`, returning the pin id it answers to.
/// Knowing the law lets the seam rule out, by name and arity alone, every
/// application that cannot be this law's without deriving its pin id.
pub fn register_jet_law(law: &V, jet: JetFn) -> Result<String, EvalError> {
    let id = crate::seed::compute_pin_id(&pin(law.clone()))?;
    let shape = match &**law {
        Val::Law { arity, name, .. } => match &**name {
            Val::Nat(name) => Some((name.clone(), arity.clone())),
            _ => None,
        },
        _ => None,
    };
    register_jet_shaped(id.clone(), shape, jet);
    Ok(id)
}

/// Register a jet for a pin id whose law's name and arity are known without
/// the law — a registration remembered from an earlier derivation.
pub fn register_jet_shaped(id: String, shape: Option<(Nat, BigUint)>, jet: JetFn) {
    jet_epoch_advance();
    JET_SHAPES.with(|s| {
        let mut shapes = s.borrow_mut();
        match (shapes.as_mut(), shape) {
            // One entry per shape: every bare law's application is checked
            // against this list, and a law registered under two ids (as a
            // seed holds it, and as a bundle does) has one shape.
            (Some(known), Some(shape)) => {
                let (word, bit) = shape_bit(&shape.0, &shape.1);
                JET_SHAPE_FILTER.with(|filter| {
                    let mut bits = filter.get();
                    bits[word] |= bit;
                    filter.set(bits);
                });
                if !known.contains(&shape) {
                    known.push(shape);
                }
            }
            _ => {
                *shapes = None;
                JET_SHAPE_FILTER.with(|filter| filter.set([u64::MAX; 4]));
            }
        }
    });
    JET_REGISTRY_ID.with(|id| *id.borrow_mut() = None);
    JET_REGISTRY.with(|r| r.borrow_mut().insert(id, jet));
}

/// Say how the seam treats each argument of the jet registered under
/// `pin_id`, first argument first; an argument past the list is `Guarded`.
pub fn set_jet_args(pin_id: &str, args: &'static [JetArg]) {
    jet_epoch_advance();
    JET_ARGS.with(|treated| treated.borrow_mut().insert(pin_id.to_string(), args));
}

/// Whether the shape filter lets this pinned law through: a law it stops
/// matches no registered jet. Nearly every law is no jet's, and one word of
/// the filter says so without reading the list of shapes. This runs at
/// every application of a named law while jets are on.
pub(super) fn jet_shape_filter_passes(pinned: &Val) -> bool {
    let Val::Law { arity, name, .. } = pinned else { return true };
    let Val::Nat(name) = &**name else { return true };
    let (word, bit) = shape_bit(name, arity);
    JET_SHAPE_FILTER.with(|filter| filter.get()[word]) & bit != 0
}

/// Whether a jet could be registered for this pinned law. A pin id is the
/// hash of the law's seed, which encodes its name and arity, so a law whose
/// name and arity match no registered jet's cannot answer to any of their
/// ids — and asking costs a seed serialization of the law's whole closure.
pub(super) fn jet_shape_admits(pinned: &Val) -> bool {
    let Val::Law { arity, name, .. } = pinned else { return true };
    let Val::Nat(name) = &**name else { return true };
    if !jet_shape_filter_passes(pinned) {
        return false;
    }
    JET_SHAPES.with(|s| match &*s.borrow() {
        None => true,
        Some(known) => known.iter().any(|(n, a)| a == arity && name == n),
    })
}

/// Where a law's name and arity fall in the shape filter: a word of it and
/// a bit of that word, from the low word of each.
pub(super) fn shape_bit(name: &Nat, arity: &BigUint) -> (usize, u64) {
    let low = |n: &BigUint| n.iter_u64_digits().next().unwrap_or(0);
    let name = name.small().unwrap_or_else(|| low(name.big()));
    let key = (name ^ low(arity).rotate_left(29)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56;
    ((key >> 6) as usize, 1 << (key & 63))
}

/// Clear the registry and reset mode + fire counters (test hygiene); the
/// runtime jets are no longer armed, so arming them again registers them.
pub fn clear_jets() {
    jet_epoch_advance();
    JET_REGISTRY.with(|r| r.borrow_mut().clear());
    JET_ARGS.with(|treated| treated.borrow_mut().clear());
    JET_REGISTRY_ID.with(|id| *id.borrow_mut() = None);
    JET_SHAPES.with(|s| *s.borrow_mut() = Some(Vec::new()));
    JET_SHAPE_FILTER.with(|filter| filter.set([0; 4]));
    JET_MODE.with(|m| m.set(JetMode::Off));
    JET_FIRES.with(|c| c.set(0));
    JET_FIRES_BY_PIN.with(|m| m.borrow_mut().clear());
    RUNTIME_JETS_ARMED.with(|armed| armed.set(false));
}

pub fn set_jet_mode(mode: JetMode) {
    JET_MODE.with(|m| m.set(mode));
    if mode != JetMode::Off {
        JET_MODE_ARMED.with(|armed| armed.set(mode));
    }
}

/// This thread's jet mode: what a host that switches jets on around one
/// reduction puts back afterwards.
pub fn jet_mode() -> JetMode {
    JET_MODE.with(|m| m.get())
}

/// How many times any jet has fired in this thread (gate evidence that a
/// green run actually exercised the jet path).
pub fn jet_fire_count() -> u64 {
    JET_FIRES.with(|c| c.get())
}

/// How many times the jet registered for `pin_id` has fired. A gate that
/// asks "did every registered jet fire" needs this one, not the total:
/// against the total, one jet firing often covers for every jet that
/// never fired at all.
pub fn jet_fire_count_for(pin_id: &str) -> u64 {
    JET_FIRES_BY_PIN.with(|fires| fires.borrow().count_for(pin_id))
}

/// The registry's identity and size: BLAKE3 over its pin ids in sorted
/// order, one per line, so two threads that registered the same jets name
/// the same registry. The empty registry is the digest of nothing.
pub fn jet_registry_id() -> (String, usize) {
    JET_REGISTRY_ID.with(|cached| {
        if let Some(id) = cached.borrow().as_ref() {
            return id.clone();
        }
        let mut ids: Vec<String> = JET_REGISTRY.with(|r| r.borrow().keys().cloned().collect());
        ids.sort();
        let mut hasher = blake3::Hasher::new();
        for id in &ids {
            hasher.update(id.as_bytes());
            hasher.update(b"\n");
        }
        let id = (hasher.finalize().to_hex().to_string(), ids.len());
        *cached.borrow_mut() = Some(id.clone());
        id
    })
}

thread_local! {
    /// The pin each bare law that could be a jetted one answers to, by law
    /// node. A law has no identity cell of its own, and deriving one is a seed
    /// serialization of its whole closure, so it is derived once per node and
    /// kept on the pin made for it. The pin holds its law, so no address is
    /// reused while it is remembered.
    pub(super) static BARE_LAW_PINS: std::cell::RefCell<std::collections::HashMap<*const Val, V, PtrHash>> =
        std::cell::RefCell::new(std::collections::HashMap::default());
}

/// How many bare laws' pins a thread keeps before it starts again.
pub(super) const BARE_LAW_PINS_KEPT: usize = 1024;

/// What the jet seam made of a saturated application.
pub(super) enum Jetted {
    /// The jet answered.
    Fired(V),
    /// No jet, or it declined: the law's body runs.
    Declined,
    /// The argument at this index, first argument first, must be evaluated
    /// before the jet can read it; the machine evaluates it and asks again.
    Force(usize),
    /// A cell inside an argument, one the jet's law forces on the same path,
    /// is a call not yet made: the machine evaluates it to weak head and asks
    /// again, handing this read what it has learned.
    ForceCell(Box<JetCells>),
}

/// A saturated application waiting for one of its arguments, or a cell
/// inside one, to be evaluated before the jet seam is asked about it again.
pub(crate) struct JetRetry {
    /// The law or pin applied.
    pub(super) head: V,
    /// Its arguments, first argument first.
    pub(super) args: Vec<V>,
    /// What is being evaluated.
    pub(super) what: Retried,
}

/// What a jet retry waits on.
pub(crate) enum Retried {
    /// The argument at this index, whose weak head takes its place.
    Argument(usize),
    /// The cell the read asked for, whose weak head joins what it knows.
    Cell(Box<JetCells>),
}

/// What one read has learned of the cells inside its arguments, kept across
/// that application's retries and nothing else's: the weak head of each
/// call cell the machine evaluated for it, the cell it asks for next, and
/// where its scan resumes. A cell evaluated for a read is never asked again
/// by it, so each retry goes one cell further and a read ends whatever the
/// shared cache (`WeakHeads`) holds.
#[derive(Default)]
pub(crate) struct JetCells {
    /// The application, as the head and arguments it was asked with.
    application: Vec<*const Val>,
    /// Each call cell's weak head, by node, the cell held so its node lives.
    known: std::collections::HashMap<*const Val, (V, V), PtrHash>,
    /// The cell the read stopped at, to be evaluated.
    asked: Option<V>,
    /// The spine cell a scan resumes at: every cell before it was read.
    resume: Option<V>,
}

impl JetCells {
    /// Whether the cell asked for is one this read already holds, which a
    /// read never does: a weak head it holds is read, not asked for.
    fn asked_again(&self) -> bool {
        self.asked.as_ref().is_some_and(|cell| self.known.contains_key(&Rc::as_ptr(cell)))
    }
}

/// An application's identity for its retries: its head and arguments, by node.
fn application_of(head: &V, args: &[V]) -> Vec<*const Val> {
    std::iter::once(Rc::as_ptr(head)).chain(args.iter().map(Rc::as_ptr)).collect()
}

/// Weak heads of call cells, by node, kept across reads so a later read of
/// a value still alive finds its cells evaluated. It is a cache, never a
/// source of truth: an entry whose node died is a miss, a miss only means
/// the read asks the machine again, and its capacity may be nothing at all.
/// Every scope's close lets go of the entries whose node died.
pub(crate) struct WeakHeads {
    entries: std::collections::HashMap<*const Val, (std::rc::Weak<Val>, V), PtrHash>,
    capacity: usize,
}

/// How many call cells' weak heads a thread keeps before it starts again.
pub const WEAK_HEADS_KEPT: usize = 1 << 16;

impl WeakHeads {
    fn remember(&mut self, cell: &V, head: &V) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() >= self.capacity {
            self.entries.clear();
        }
        self.entries.insert(Rc::as_ptr(cell), (Rc::downgrade(cell), head.clone()));
    }

    fn recall(&self, cell: &V) -> Option<V> {
        let (held, head) = self.entries.get(&Rc::as_ptr(cell))?;
        held.upgrade().filter(|alive| Rc::ptr_eq(alive, cell)).map(|_| head.clone())
    }
}

thread_local! {
    /// The argument the seam last sent the application about to run back
    /// for, so it is not sent back for that argument a second time.
    pub(super) static JET_RETRIED: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// What a retried application's read has learned, handed from the retry
    /// to the next ask of the same application.
    static JET_CELLS_PENDING: std::cell::RefCell<Option<Box<JetCells>>> = const { std::cell::RefCell::new(None) };
    /// The read a jet is making, from its first ask until the jet returns.
    static JET_CELLS: std::cell::RefCell<Option<Box<JetCells>>> = const { std::cell::RefCell::new(None) };
    /// Whether a jet is reading now: outside a read nothing is asked.
    static JET_READING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The shared cache of call cells' weak heads.
    static WEAK_HEADS: std::cell::RefCell<WeakHeads> = std::cell::RefCell::new(WeakHeads {
        entries: std::collections::HashMap::default(), capacity: WEAK_HEADS_KEPT,
    });
    /// How many call cells the machine has evaluated for reads on this thread.
    static JET_CELLS_FORCED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Set how many call cells' weak heads this thread keeps, zero for none,
/// and forget those it kept.
pub fn set_weak_heads_capacity(capacity: usize) {
    WEAK_HEADS.with(|heads| {
        let mut heads = heads.borrow_mut();
        heads.entries.clear();
        heads.capacity = capacity;
    });
}

/// Let go of the entries whose key has died, and say how many are left:
/// the one sweep of a table kept by node, the memo's and the weak-head
/// cache's.
pub(super) fn sweep_dead_keys(entries: &mut std::collections::HashMap<*const Val, (std::rc::Weak<Val>, V), PtrHash>) -> usize {
    entries.retain(|_, (held, _)| held.strong_count() > 0);
    entries.len()
}

/// Let go of the weak heads whose cell has died, with the memo's sweep.
pub(super) fn sweep_weak_heads() {
    WEAK_HEADS.with(|heads| {
        if let Ok(mut heads) = heads.try_borrow_mut() {
            sweep_dead_keys(&mut heads.entries);
        }
    });
}

/// How many call cells the machine has evaluated for jets' reads on this thread.
pub fn jet_cells_forced() -> u64 {
    JET_CELLS_FORCED.with(|forced| forced.get())
}

/// The weak head of `cell`, a call inside a jet's argument, when the read
/// has it or the shared cache remembers it; otherwise `None`, and, during a
/// read, the cell is asked of the machine. A jet asks only for a cell its
/// law forces on the same path.
pub(crate) fn jet_cell_weak_head(cell: &V) -> Option<V> {
    let held = JET_CELLS.with(|cells| {
        cells.borrow().as_ref().and_then(|cells| cells.known.get(&Rc::as_ptr(cell)).map(|(_, head)| head.clone()))
    });
    if let Some(head) = held.or_else(|| WEAK_HEADS.with(|heads| heads.borrow().recall(cell))) {
        return Some(head);
    }
    if JET_READING.with(|reading| reading.get()) {
        JET_CELLS.with(|cells| cells.borrow_mut().get_or_insert_with(Box::default).asked = Some(cell.clone()));
    }
    None
}

/// The spine cell a scan resumes at, when this read stopped there before.
pub(crate) fn jet_scan_resume() -> Option<V> {
    JET_CELLS.with(|cells| cells.borrow().as_ref().and_then(|cells| cells.resume.clone()))
}

/// Mark `cell` as the spine cell a scan stopped or ended at, for a read
/// that has asked for a cell: every cell before it was read, so its retry
/// starts here. A read that asked for nothing keeps nothing.
pub(crate) fn jet_scan_reached(cell: &V) {
    JET_CELLS.with(|cells| {
        if let Some(cells) = cells.borrow_mut().as_mut() {
            cells.resume = Some(cell.clone());
        }
    });
}

/// Whether `v` is a nat, or a nat applied to arguments: data a jet can
/// read without evaluating anything. An application headed by a law or a
/// pin may be a call not yet made.
pub(crate) fn is_weak_head_data(v: &V) -> bool {
    let mut cur = v;
    loop {
        match &**cur {
            Val::Nat(_) => return true,
            Val::App(f, _) => cur = f,
            _ => return false,
        }
    }
}

/// Evaluate argument `index` of the application of `head` to `env`
/// (arguments last-first) on the running machine, and then run the
/// application again with it in place.
fn retry_after_forcing(work: &mut Vec<Work>, head: &V, env: &[V], index: usize) {
    let args: Vec<V> = env.iter().rev().cloned().collect();
    let Some(arg) = args.get(index).cloned() else { return };
    work.push(Work::K(K::JetRetry(Box::new(JetRetry { head: head.clone(), args, what: Retried::Argument(index) }))));
    work.push(Work::Eval { v: arg, depth: 0 });
}

/// Evaluate the cell a read asked for to weak head on the running machine,
/// on its own stack as an argument is, and then run the application again
/// with the read knowing it.
fn retry_after_forcing_cell(work: &mut Vec<Work>, head: &V, env: &[V], cells: Box<JetCells>) {
    let args: Vec<V> = env.iter().rev().cloned().collect();
    let Some(cell) = cells.asked.clone() else { return };
    work.push(Work::K(K::JetRetry(Box::new(JetRetry { head: head.clone(), args, what: Retried::Cell(cells) }))));
    work.push(Work::Eval { v: cell, depth: 0 });
}

/// A jet's answer for the application of `head` to `env`: one that asks
/// for an argument or a cell to be evaluated first pushes that retry and
/// is taken, and any other answer comes back.
pub(super) fn retry_if_asked(work: &mut Vec<Work>, head: &V, env: &[V], jetted: Jetted) -> Option<Jetted> {
    match jetted {
        Jetted::Force(index) => retry_after_forcing(work, head, env, index),
        Jetted::ForceCell(cells) => retry_after_forcing_cell(work, head, env, cells),
        other => return Some(other),
    }
    None
}

/// What a retry does with the value the machine evaluated for it: an
/// argument takes its place, and the application's seam is told not to send
/// it back again; a cell's weak head joins what the read knows, and the
/// shared cache's, for the next ask of that same application.
pub(super) fn retried_with(what: Retried, evaluated: V, head: &V, args: &mut [V]) {
    match what {
        Retried::Argument(index) => {
            if let Some(slot) = args.get_mut(index) {
                WEAK_HEADS.with(|heads| heads.borrow_mut().remember(slot, &evaluated));
                *slot = evaluated;
            }
            JET_RETRIED.with(|retried| retried.set(Some(index)));
        }
        Retried::Cell(mut cells) => {
            if let Some(cell) = cells.asked.take() {
                WEAK_HEADS.with(|heads| heads.borrow_mut().remember(&cell, &evaluated));
                cells.known.insert(Rc::as_ptr(&cell), (cell, evaluated));
                JET_CELLS_FORCED.with(|forced| forced.set(forced.get().saturating_add(1)));
            }
            cells.application = application_of(head, args);
            JET_CELLS_PENDING.with(|pending| *pending.borrow_mut() = Some(cells));
        }
    }
}

/// Consult the registry for a saturated bare law, as its pin. The Gallowglass
/// compiler pins a reference within a module and emits a reference into
/// another module as the bare symbol, which the loader binds to the law — so
/// a body that `use`s `Core.Read` applies `marker_payload` unpinned, and
/// only the pinned calls inside the module ever reached `try_jet`. Every
/// lambda is a law named 0, which no jet is, so the common bare law costs one
/// compare here.
pub(super) fn try_bare_jet(
    law: &V,
    env_args: &[V],
    memo: &mut MemoTable,
    tally: &mut Tally,
    budget: u64,
) -> Result<Jetted, EvalError> {
    if JET_MODE.with(|m| m.get()) == JetMode::Off || JET_REGISTRY.with(|r| r.borrow().is_empty()) {
        return Ok(Jetted::Declined);
    }
    let Val::Law { name, .. } = &**law else { return Ok(Jetted::Declined) };
    if matches!(&**name, Val::Nat(n) if n.small() == Some(0)) || !jet_shape_filter_passes(law) {
        return Ok(Jetted::Declined);
    }
    let pinned = BARE_LAW_PINS.with(|held| {
        let mut held = held.borrow_mut();
        if held.len() >= BARE_LAW_PINS_KEPT {
            held.clear();
        }
        held.entry(Rc::as_ptr(law)).or_insert_with(|| crate::value::uncounted(|| crate::value::pin(law.clone()))).clone()
    });
    try_jet_applied(&pinned, law, env_args, memo, tally, budget)
}

/// Consult the registry for a saturated pinned law. `pin` is the pin
/// value (identity = its seed hash), `env_args` the arguments last-first,
/// `memo` the running machine's sharing cache — the args are normalized
/// on it rather than on a table of their own — and `tally` and `budget` the
/// running machine's count and ceiling, which the normalizing steps are
/// charged to and bounded by.
pub(super) fn try_jet(
    pin: &V,
    env_args: &[V],
    memo: &mut MemoTable,
    tally: &mut Tally,
    budget: u64,
) -> Result<Jetted, EvalError> {
    try_jet_applied(pin, pin, env_args, memo, tally, budget)
}

/// [`try_jet`] for an application whose head the machine applied is
/// `applied`: the pin itself, or the bare law the pin was made for, which a
/// read's retries are known by.
fn try_jet_applied(
    pin: &V,
    applied: &V,
    env_args: &[V],
    memo: &mut MemoTable,
    tally: &mut Tally,
    budget: u64,
) -> Result<Jetted, EvalError> {
    let mode = JET_MODE.with(|m| m.get());
    if mode == JetMode::Off || JET_SUPPRESS.with(|s| s.get()) {
        return Ok(Jetted::Declined);
    }
    if JET_REGISTRY.with(|r| r.borrow().is_empty()) {
        return Ok(Jetted::Declined);
    }
    if let Val::Pin { inner, .. } = &**pin {
        if !jet_shape_filter_passes(inner) {
            return Ok(Jetted::Declined);
        }
    }
    let Some((jet, treated)) = jet_for(pin)? else {
        return Ok(Jetted::Declined);
    };
    // The pin remembers its own identity, which `jet_for` derived, so this
    // is a field read.
    let id = crate::seed::pin_id(pin)?;
    // A jet reads values; PLAN hands laws thunks. Normalizing the
    // arguments here rather than inside each jet is what lets them share
    // the segment's table with the machine: a jet that forced on a table of
    // its own per call measured >100x slower than the interpreted law it
    // was replacing, and one of its own per segment up to 10x.
    //
    // An argument that will not normalize — by ERROR OR BY DIVERGENCE —
    // declines the jet, so the extra strictness can turn an answer into a
    // slower answer but never into an error, and never into a hang, that
    // the law would not have raised. Divergence is the half that needs the
    // budget: an error arrives on its own, a loop does not, and `lte 0 ⊥`
    // is an application the law answers without ever forcing ⊥.
    //
    // The normalizing steps are the running machine's own (by ruling): each is added to `tally`, so the run's budget and the
    // host's allowance bound them as they bound a step the law takes. A seam
    // run may take the smaller of the guard and what is left of the budget;
    // the guard declines, and the budget refuses the whole run.
    //
    // What the seam reduces from here on, the canary's reference run
    // included, is the jetted law's call, so the runs it opens start in
    // that law's row (`LawOpener`).
    #[cfg(feature = "observability")]
    let _opener = match &**pin {
        Val::Pin { inner, .. } => Some(LawOpener::enter(law_profile_row(inner))),
        _ => None,
    };
    let mut forced = Vec::with_capacity(env_args.len());
    // An argument the law always forces is evaluated by the machine that is
    // running, on its own stack, and this application is then run again
    // (`K::JetRetry`). Evaluating it here would be a machine inside this
    // one for every layer of a map built by a chain of puts, and a chain a
    // few thousand long overflowed the thread's stack. Each argument the
    // law forces is sent back once, in turn, so a call whose arguments are
    // all calls not yet made is still the jet's; asked about the same
    // argument a second time with it still not data, the jet declines.
    let retried = JET_RETRIED.with(|retried| retried.replace(None));
    // What this application's read learned on its last ask, if this is a
    // retry of it: a cell evaluated for one read is no other read's.
    let cells = JET_CELLS_PENDING.with(|pending| pending.borrow_mut().take())
        .filter(|cells| cells.application.iter().copied()
            .eq(std::iter::once(Rc::as_ptr(applied)).chain(env_args.iter().rev().map(Rc::as_ptr))));
    // An argument forced for an earlier call is remembered against its node
    // (`retried_with`), so a node many calls share, a law's parameter passed
    // down a walk, is evaluated once and not once a call. Only an argument
    // the cache answers is held apart, so a call whose forced arguments are
    // data already copies and allocates nothing.
    let mut recalled: Vec<(usize, V)> = Vec::new();
    for (index, arg) in env_args.iter().rev().enumerate() {
        if treated.get(index) == Some(&JetArg::Forced) && !is_weak_head_data(arg) {
            match WEAK_HEADS.with(|heads| heads.borrow().recall(arg)).filter(|head| is_weak_head_data(head)) {
                Some(head) => recalled.push((index, head)),
                None => return Ok(if retried == Some(index) { Jetted::Declined } else { Jetted::Force(index) }),
            }
        }
    }
    let args = env_args.iter().rev().enumerate()
        .map(|(index, arg)| recalled.iter().find(|(at, _)| *at == index).map_or(arg, |(_, head)| head));
    for (index, arg) in args.enumerate() {
        match treated.get(index).copied().unwrap_or(JetArg::Guarded) {
            JetArg::Untouched | JetArg::Forced => {
                forced.push(arg.clone());
                continue;
            }
            JetArg::Guarded => {}
        }
        let run = Work::Eval { v: arg.clone(), depth: 0 };
        let ceiling = budget.saturating_sub(tally.steps).min(JET_ARG_STEP_BUDGET);
        let mut seam = Tally::default();
        // The segment's own table: what the seam forces is shared with the
        // reduction that goes on, and with nothing past the segment.
        let normalized = run_machine_bounded(run, memo, ceiling, MemoryBound::NONE, &mut seam);
        tally.steps = tally.steps.saturating_add(seam.steps);
        if tally.steps > budget {
            return Err(EvalError::ResourceLimit {
                resource: "run step budget",
                limit: budget,
            });
        }
        match normalized {
            Ok(v) => forced.push(v),
            Err(_reason) => {
                // The decline is correct and it is also a degradation:
                // this application now runs interpreted. Silent, it
                // reads as a jet that simply never fired.
                #[cfg(feature = "observability")]
                tracing::info!(
                    event_type = "obs.tripwire",
                    tripwire = "jet.argument.declined",
                    pin_id = %id,
                    argument = forced.len(),
                    reason = %_reason,
                    "jet declined: an argument would not normalize"
                );
                return Ok(Jetted::Declined);
            }
        }
    }
    // The read runs with what it has learned, and a call cell on its law's
    // path that it has not yet seen evaluated sends the application back.
    JET_CELLS.with(|held| *held.borrow_mut() = cells);
    JET_READING.with(|reading| reading.set(true));
    let answered = jet(&forced);
    JET_READING.with(|reading| reading.set(false));
    let cells = JET_CELLS.with(|held| held.borrow_mut().take());
    let Some(jet_val) = answered else {
        if let Some(cells) = cells.filter(|cells| cells.asked.is_some() && !cells.asked_again()) {
            return Ok(Jetted::ForceCell(cells));
        }
        return Ok(Jetted::Declined);
    };
    JET_FIRES.with(|c| c.set(c.get().saturating_add(1)));
    JET_FIRES_BY_PIN.with(|fires| fires.borrow_mut().fire(pin));
    if mode == JetMode::Canary {
        // Interpreted reference run, jets suppressed so a self-matching
        // law cannot recurse into its own jet.
        JET_SUPPRESS.with(|s| s.set(true));
        let interp = {
            let mut spine = pin.clone();
            for arg in &forced {
                spine = app(spine, arg.clone());
            }
            run_machine(Work::Eval { v: spine, depth: 0 })
        };
        JET_SUPPRESS.with(|s| s.set(false));
        let interp = interp?;
        let jet_nf = run_machine(Work::Eval {
            v: jet_val.clone(),
            depth: 0,
        })?;
        if !val_eq(&jet_nf, &interp) {
            return err(format!(
                "JET DIVERGENCE (pin {id}): jet {jet_nf:?} != interpreted {interp:?}"
            ));
        }
    }
    Ok(Jetted::Fired(jet_val))
}
```

The registry and the seam are a module of their own beside the evaluator,
as the named primitives are: the loop reaches the seam through `try_jet`
and `try_bare_jet`, and everything public here is the evaluator's own API,
re-exported from it.

<a name="chunk-eval-seam"></a><sub>[`src/eval_seam.rs`](../../crates/x0k-plan/src/eval_seam.rs) · `#eval-seam` · assembles [jets](#chunk-jets)</sub>

```rust {#eval-seam file="src/eval_seam.rs"}
//! The jet registry and the jet seam: which pinned laws have a native
//! jet, and how the loop consults it
//! (`corpora/x0k/implementation/plan-vm/machine.md`).
use super::*;

<<jets>>
```

## A run that pauses where its budget ran out

A run over its step budget refuses, and what it had reduced is gone. That
is right for a request a server bounds, and wrong for an embedder that
gives a long computation a slice of steps at a time: it would start again
from the last request each slice and never finish.

A pausable run stops between two steps instead and keeps its two stacks.
Handed back with a fresh budget, it goes on from the step it stopped
before. Carol gives a run 1,000 steps at a time:

```text
run_pausable(value)        -- Paused, after 1,000 steps
resume_paused(paused)      -- Paused, after 1,000 more
resume_paused(paused)      -- Done(the value the unpaused run answers)
```

The machine's loop checks its budget before each step, with the step
already popped and counted. A pausing run pushes that step back and
uncounts it. Three places charge steps in the middle of a step: the
layers a spine walk answered at once, a law body built from its plan, and
the jet seam's own evaluation of an argument. A pausing run does not
refuse there. It finishes the step, and the check before the next one
stops it with whole stacks. The seam is the exception that needs a
choice: its evaluation is a machine inside this one, with no stacks of
this run's to keep, so when the budget runs out inside it the jet
declines and the law runs. The steps it took are charged and its work is
done again, which is the price of pausing inside an argument a jet wanted
early.

The contract:

- **A paused run answers what the unpaused run answers**, or refuses as
  it refuses. Where it pauses changes no value.
- **Steps continue.** The count goes on from where it stood, so the
  frames that remember when a reduction began (`K::Memo`) still measure
  it rightly, and each slice charges the allowance only what it ran.
- **A memory budget pauses the same way**, between two steps. A run that
  finishes over its building ceiling on its last step refuses, as before.
- **Only a top-level run pauses.** A run opened from inside a reduction
  (a canary's reference run) refuses, since the reduction around it is in
  the middle of a step.
- **Any other error ends the run.** A pause is offered for a budget and
  nothing else.

Under the law profiler a resumed run's rows lose the laws that were open
when it paused: their brackets are still on the stack, and the steps
after the pause are charged to no row.

<a name="chunk-pausable-run"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#pausable-run`</sub>

```rust {#pausable-run}
/// The seam's answer for a pausing run: a step budget spent inside the
/// seam's own evaluation declines the jet, so the step finishes on the law
/// and the run pauses before the next.
fn seam_of(
    seam: Result<Jetted, EvalError>,
    pausable: bool,
    tally: &Tally,
    budget: u64,
) -> Result<Jetted, EvalError> {
    match seam {
        Err(EvalError::ResourceLimit { resource: "run step budget", .. }) if pausable && tally.steps > budget => {
            Ok(Jetted::Declined)
        }
        // A throw inside the seam's own runs would leave the machine past
        // any `Try` around the call: the jet declines, and the law's body
        // throws on this machine, where a `Try` sees it.
        Err(EvalError::Thrown { .. }) => Ok(Jetted::Declined),
        other => other,
    }
}

/// A run stopped between two steps by a budget: its stacks, its step
/// count, and the limit it met.
pub struct Paused {
    work: Vec<Work>,
    vals: Vec<V>,
    steps: u64,
    limit: EvalError,
}

impl Paused {
    /// The refusal an unpausable run would have answered here.
    pub fn limit(&self) -> &EvalError {
        &self.limit
    }
}

/// How a pausable run ended.
pub enum Ran {
    Done(V),
    Paused(Paused),
}

/// Evaluate `value` as [`force`] does, pausing where a budget runs out.
pub fn run_pausable(value: V) -> Result<Ran, EvalError> {
    run_pausing(vec![Work::Eval { v: value, depth: 0 }], Vec::new(), 0)
}

/// Go on with a paused run under the budgets now in place.
pub fn resume_paused(paused: Paused) -> Result<Ran, EvalError> {
    run_pausing(paused.work, paused.vals, paused.steps)
}

fn run_pausing(mut work: Vec<Work>, mut vals: Vec<V>, base: u64) -> Result<Ran, EvalError> {
    MEMO.with(|cache| {
        let Ok(mut held) = cache.try_borrow_mut() else {
            return Err(EvalError::InternalInvariant("a pausable run was opened from inside a reduction"));
        };
        let mut tally = Tally { steps: base, ..Tally::ZERO };
        let built = crate::value::allocated();
        let memory = match MEMORY_ALLOWANCE.with(std::cell::Cell::get) {
            u64::MAX => MemoryBound::NONE,
            allowance => MemoryBound::from(built, allowance.saturating_sub(MEMORY_SPENT.with(std::cell::Cell::get))),
        };
        let left = STEP_ALLOWANCE.with(std::cell::Cell::get);
        let budget = base.saturating_add(RUN_STEP_BUDGET.with(std::cell::Cell::get).min(left));
        let mut paused = false;
        let result = run_stacks(&mut work, &mut vals, &mut held, budget, memory, &mut tally, Some(&mut paused));
        let spent = crate::value::allocated().wrapping_sub(built);
        MEMORY_SPENT.with(|total| total.set(total.get().saturating_add(spent)));
        let ran = tally.steps.saturating_sub(base);
        if left != u64::MAX {
            STEP_ALLOWANCE.with(|allowance| allowance.set(allowance.get().saturating_sub(ran)));
        }
        if CHARGING.with(std::cell::Cell::get) {
            charge(&Tally { steps: ran, ..tally });
        }
        match result {
            Err(limit) if paused => Ok(Ran::Paused(Paused { work, vals, steps: tally.steps, limit })),
            other => other.map(Ran::Done),
        }
    })
}

#[cfg(test)]
mod pausable_tests {
    use super::*;

    /// `1 + 2 + … + n` as a chain of `n` primitive additions, each the
    /// argument of the next: long enough to pause many times.
    fn sum_to(n: u64) -> V {
        let mut sum = nat_u(0);
        for i in 1..=n {
            sum = app(pin(nat_u(66)), app(app(crate::value::nat_big(crate::value::str_nat("Add")), sum), nat_u(i)));
        }
        sum
    }

    fn in_slices(value: V, slice: u64) -> (EvalResult, u64) {
        let mut evaluator = Evaluator::new();
        let mut pauses = 0;
        let result = evaluator.with(|| {
            set_step_allowance(slice);
            let mut ran = run_pausable(value);
            loop {
                match ran {
                    Ok(Ran::Paused(paused)) => {
                        pauses += 1;
                        assert!(matches!(paused.limit(), EvalError::ResourceLimit { .. }));
                        set_step_allowance(slice);
                        ran = resume_paused(paused);
                    }
                    Ok(Ran::Done(value)) => return Ok(value),
                    Err(error) => return Err(error),
                }
            }
        });
        (result, pauses)
    }

    #[test]
    fn a_run_in_slices_answers_what_the_whole_run_answers() {
        let whole = force(sum_to(400)).unwrap();
        assert!(val_eq(&whole, &nat_u(400 * 401 / 2)));
        for slice in [1, 2, 3, 7, 50, 1_000] {
            let (sliced, pauses) = in_slices(sum_to(400), slice);
            assert!(val_eq(&sliced.unwrap(), &whole), "slices of {slice}");
            assert!(pauses > 0 || slice >= 1_000, "slices of {slice} paused {pauses} times");
        }
    }

    #[test]
    fn slices_spend_what_the_whole_run_spends() {
        let spent = |slice: u64| {
            let mut evaluator = Evaluator::new();
            evaluator.with(|| {
                let mut total = 0;
                set_step_allowance(slice);
                let mut ran = run_pausable(sum_to(200)).unwrap();
                loop {
                    total += slice - step_allowance();
                    match ran {
                        Ran::Paused(paused) => {
                            set_step_allowance(slice);
                            ran = resume_paused(paused).unwrap();
                        }
                        Ran::Done(_) => return total,
                    }
                }
            })
        };
        let whole = spent(1_000_000);
        assert!(whole > 200);
        for slice in [1, 5, 64] {
            assert_eq!(spent(slice), whole, "slices of {slice}");
        }
    }

    #[test]
    fn a_budget_spent_inside_the_jet_seam_declines_the_jet_and_pauses() {
        fn first_argument(args: &[V]) -> Option<V> {
            args.first().cloned()
        }
        // A jetted identity whose argument takes far more steps than a
        // slice: the seam's own evaluation of it can never finish in one.
        let jetted = |slice: u64| {
            let identity = law(BigUint::from(1u32), nat_u(5), nat_u(1));
            let call = app(pin(identity.clone()), sum_to(300));
            let mut evaluator = Evaluator::new();
            evaluator.register_jet_law(&identity, first_argument).unwrap();
            evaluator.set_jet_mode(JetMode::On);
            let (value, pauses) = evaluator.with(|| {
                set_step_allowance(slice);
                let mut pauses = 0;
                let mut ran = run_pausable(call).unwrap();
                loop {
                    match ran {
                        Ran::Paused(paused) => {
                            pauses += 1;
                            set_step_allowance(slice);
                            ran = resume_paused(paused).unwrap();
                        }
                        Ran::Done(value) => return (value, pauses),
                    }
                }
            });
            (value, pauses, evaluator.jet_fire_count())
        };
        let (whole, pauses, fires) = jetted(u64::MAX);
        assert!(val_eq(&whole, &nat_u(300 * 301 / 2)));
        assert_eq!((pauses, fires), (0, 1), "unbounded, the jet fires");
        for slice in [3, 40] {
            let (sliced, pauses, fires) = jetted(slice);
            assert!(val_eq(&sliced, &whole), "slices of {slice}");
            assert!(pauses > 0);
            assert_eq!(fires, 0, "the seam ran out, so the law answered");
        }
    }

    #[test]
    fn a_refusal_that_is_no_budget_ends_a_pausable_run() {
        let refusing = app(pin(nat_u(42)), nat_u(0));
        let mut evaluator = Evaluator::new();
        let ended = evaluator.with(|| run_pausable(refusing));
        assert!(matches!(ended, Err(EvalError::UnknownOuterOpcode(_))));
    }

    #[test]
    fn a_memory_budget_pauses_too() {
        let mut evaluator = Evaluator::new();
        let value = evaluator.with(|| {
            set_memory_allowance(64);
            let mut pauses = 0;
            let mut ran = run_pausable(sum_to(300)).unwrap();
            loop {
                match ran {
                    Ran::Paused(paused) => {
                        pauses += 1;
                        set_memory_allowance(4_096);
                        ran = resume_paused(paused).unwrap();
                    }
                    Ran::Done(value) => {
                        assert!(pauses > 0);
                        return value;
                    }
                }
            }
        });
        assert!(val_eq(&value, &nat_u(300 * 301 / 2)));
    }
}
```

## An evaluator owns its budgets and its jets

A program that links this library makes an `Evaluator` and runs values on
it. The evaluator owns what bounds and accelerates its runs: the step
budget and allowance, the memory allowance and what has been spent of it,
the widest natural it builds, and its jets (the registry, how each treats
its arguments, the mode, and what has fired). Two evaluators in one
process share none of that, on one thread or on two. Alice makes two:

```text
let mut metered = Evaluator::new();
metered.set_step_allowance(10_000);
let mut fast = Evaluator::new();
fast.arm_runtime_jets();
metered.run(program)   -- refuses past 10,000 steps, and no jet fires
fast.run(program)      -- unbounded, with the runtime's jets
```

The machine keeps these settings where its inner loop reads them without
an argument, in the thread's own cells. An evaluator holds its settings
apart from those cells and exchanges the two around each run: its own go
in, what was there waits in the evaluator, and they change back when the
run returns or unwinds. So the cells are the machine's working registers
and never an embedder's state. The free functions that set them
(`set_step_allowance`, `register_jet`, `set_jet_mode` and the rest) act on
whatever is in the cells: the running evaluator's when a jet calls them,
and otherwise the thread's ambient settings, which `vm_server` and this
crate's tests use and an embedder has no need of.

Every method takes the evaluator by `&mut`, so one evaluator cannot be
entered again from inside its own run, and a second evaluator entered from
inside a first's run (a jet could) exchanges over it and back in order.

What an evaluator does not own: the caches that remember work by the
identity of a value (law plans, the memo of finished runs, the pins of
bare laws). Those are the thread's, and every evaluator on it reads them.
They change no answer and no charged step, since a remembered run charges
what it cost the first time, so sharing them is invisible except in time.
A value is an `Rc`, so an evaluator and its values stay on the thread
that made them.

<a name="chunk-evaluator-instance"></a><sub>[`src/eval.rs`](../../crates/x0k-plan/src/eval.rs) · `#evaluator-instance`</sub>

```rust {#evaluator-instance}
/// What one evaluator owns: every setting of the machine that bounds or
/// accelerates a run.
struct Owned {
    run_step_budget: u64,
    step_allowance: u64,
    memory_allowance: u64,
    memory_spent: u64,
    nat_width_bits: u64,
    jets: std::collections::HashMap<String, JetFn>,
    jet_args: std::collections::HashMap<String, &'static [JetArg]>,
    jet_mode: JetMode,
    jet_mode_armed: JetMode,
    jet_fires: u64,
    jet_fires_by_pin: JetFires,
    jet_shapes: Option<Vec<(Nat, BigUint)>>,
    jet_shape_filter: [u64; 4],
    jet_registry_id: Option<(String, usize)>,
    runtime_jets_armed: bool,
}

impl Default for Owned {
    fn default() -> Self {
        Owned {
            run_step_budget: u64::MAX,
            step_allowance: u64::MAX,
            memory_allowance: u64::MAX,
            memory_spent: 0,
            nat_width_bits: DEFAULT_NAT_WIDTH_BITS,
            jets: std::collections::HashMap::new(),
            jet_args: std::collections::HashMap::new(),
            jet_mode: JetMode::Off,
            jet_mode_armed: JetMode::Off,
            jet_fires: 0,
            jet_fires_by_pin: JetFires::default(),
            jet_shapes: Some(Vec::new()),
            jet_shape_filter: [0; 4],
            jet_registry_id: None,
            runtime_jets_armed: false,
        }
    }
}

thread_local! {
    /// Whether the runtime's own jets are in this thread's registry.
    static RUNTIME_JETS_ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Mark the runtime's jets armed in the registry now in place, answering
/// whether they already were.
pub(crate) fn mark_runtime_jets_armed() -> bool {
    RUNTIME_JETS_ARMED.with(|armed| armed.replace(true))
}

/// Put `owned` in the thread's cells and what was there in `owned`.
fn exchange(owned: &mut Owned) {
    jet_epoch_advance();
    fn cell<T: Copy>(key: &'static std::thread::LocalKey<std::cell::Cell<T>>, mine: &mut T) {
        *mine = key.with(|theirs| theirs.replace(*mine));
    }
    fn held<T: 'static>(key: &'static std::thread::LocalKey<std::cell::RefCell<T>>, mine: &mut T) {
        key.with(|theirs| std::mem::swap(&mut *theirs.borrow_mut(), mine));
    }
    cell(&RUN_STEP_BUDGET, &mut owned.run_step_budget);
    cell(&STEP_ALLOWANCE, &mut owned.step_allowance);
    cell(&MEMORY_ALLOWANCE, &mut owned.memory_allowance);
    cell(&MEMORY_SPENT, &mut owned.memory_spent);
    cell(&NAT_WIDTH_BITS, &mut owned.nat_width_bits);
    held(&JET_REGISTRY, &mut owned.jets);
    held(&JET_ARGS, &mut owned.jet_args);
    cell(&JET_MODE, &mut owned.jet_mode);
    cell(&JET_MODE_ARMED, &mut owned.jet_mode_armed);
    cell(&JET_FIRES, &mut owned.jet_fires);
    held(&JET_FIRES_BY_PIN, &mut owned.jet_fires_by_pin);
    held(&JET_SHAPES, &mut owned.jet_shapes);
    cell(&JET_SHAPE_FILTER, &mut owned.jet_shape_filter);
    held(&JET_REGISTRY_ID, &mut owned.jet_registry_id);
    cell(&RUNTIME_JETS_ARMED, &mut owned.runtime_jets_armed);
}

/// One evaluator: its budgets, its jets, and the runs made under them.
/// Two evaluators share neither.
#[derive(Default)]
pub struct Evaluator {
    owned: Owned,
}

impl Evaluator {
    /// An evaluator with no bound on its runs and no jets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Do `work` under this evaluator's settings: every function of this
    /// crate that `work` calls reads and charges this evaluator, and the
    /// settings in place before come back when it returns or unwinds.
    pub fn with<R>(&mut self, work: impl FnOnce() -> R) -> R {
        struct Entered<'a>(&'a mut Owned);
        impl Drop for Entered<'_> {
            fn drop(&mut self) {
                exchange(self.0);
            }
        }
        exchange(&mut self.owned);
        let _entered = Entered(&mut self.owned);
        work()
    }

    /// Evaluate `value` to full normal form under this evaluator.
    pub fn run(&mut self, value: V) -> EvalResult {
        self.with(|| force(value))
    }

    /// Bound each later run to `steps` machine steps (`u64::MAX`: none).
    pub fn set_run_step_budget(&mut self, steps: u64) {
        self.owned.run_step_budget = steps;
    }

    /// Give the runs from now on `steps` machine steps to share
    /// (`u64::MAX`: no allowance).
    pub fn set_step_allowance(&mut self, steps: u64) {
        self.owned.step_allowance = steps;
    }

    /// What is left of the step allowance.
    pub fn step_allowance(&self) -> u64 {
        self.owned.step_allowance
    }

    /// Give the runs from now on `bytes` to build together (`u64::MAX`: no
    /// allowance), and count what they build from zero.
    pub fn set_memory_allowance(&mut self, bytes: u64) {
        self.owned.memory_allowance = bytes;
        self.owned.memory_spent = 0;
    }

    /// The bytes this evaluator's runs have built since the allowance was
    /// last set.
    pub fn memory_spent(&self) -> u64 {
        self.owned.memory_spent
    }

    /// Refuse to build a natural wider than `bits` (at least 64).
    pub fn set_nat_width_limit(&mut self, bits: u64) {
        self.owned.nat_width_bits = bits.max(64);
    }

    /// Register a jet for `pin(law)`, answering the pin id it answers to.
    pub fn register_jet_law(&mut self, law: &V, jet: JetFn) -> Result<String, EvalError> {
        self.with(|| register_jet_law(law, jet))
    }

    /// Register a jet for a pinned law by its pin id alone.
    pub fn register_jet(&mut self, pin_id: String, jet: JetFn) {
        self.with(|| register_jet(pin_id, jet));
    }

    /// Say how the seam treats each argument of the jet under `pin_id`.
    pub fn set_jet_args(&mut self, pin_id: &str, args: &'static [JetArg]) {
        self.owned.jet_args.insert(pin_id.to_string(), args);
    }

    /// Register the runtime's own jets and turn jets on, answering what
    /// bound; a second call answers nothing and costs nothing.
    pub fn arm_runtime_jets(&mut self) -> crate::jets::Registered {
        self.with(crate::jets::arm_pinned)
    }

    /// Off, on, or on with every fire checked against its law.
    pub fn set_jet_mode(&mut self, mode: JetMode) {
        self.with(|| set_jet_mode(mode));
    }

    pub fn jet_mode(&self) -> JetMode {
        self.owned.jet_mode
    }

    /// How many times any of this evaluator's jets has fired.
    pub fn jet_fire_count(&self) -> u64 {
        self.owned.jet_fires
    }

    /// This evaluator's jet registry: its identity and its size.
    pub fn jet_registry_id(&mut self) -> (String, usize) {
        self.with(jet_registry_id)
    }
}

#[cfg(test)]
mod evaluator_tests {
    use super::*;

    fn seventy_seven(_args: &[V]) -> Option<V> {
        Some(nat_u(77))
    }

    /// `pin(law 5 1 = its argument)` applied to 3.
    fn identity_of_three() -> (V, V) {
        let identity = law(BigUint::from(1u32), nat_u(5), nat_u(1));
        (identity.clone(), app(pin(identity), nat_u(3)))
    }

    #[test]
    fn two_evaluators_share_no_budget() {
        let ambient = step_allowance();
        let mut metered = Evaluator::new();
        metered.set_step_allowance(1);
        let mut free = Evaluator::new();
        let (_, call) = identity_of_three();
        assert!(matches!(metered.run(call.clone()), Err(EvalError::ResourceLimit { .. })));
        assert!(val_eq(&free.run(call).unwrap(), &nat_u(3)));
        assert_eq!(free.step_allowance(), u64::MAX);
        assert_eq!(step_allowance(), ambient, "the thread's own allowance is as it was");
    }

    #[test]
    fn a_jet_belongs_to_the_evaluator_it_was_registered_on() {
        let (identity, call) = identity_of_three();
        let mut jetted = Evaluator::new();
        jetted.register_jet_law(&identity, seventy_seven).unwrap();
        jetted.set_jet_mode(JetMode::On);
        let mut plain = Evaluator::new();
        plain.set_jet_mode(JetMode::On);
        assert!(val_eq(&jetted.run(call.clone()).unwrap(), &nat_u(77)));
        assert!(val_eq(&plain.run(call.clone()).unwrap(), &nat_u(3)));
        assert_eq!((jetted.jet_fire_count(), plain.jet_fire_count()), (1, 0));
        assert_eq!((jetted.jet_registry_id().1, plain.jet_registry_id().1), (1, 0));
        assert_eq!(jet_mode(), JetMode::Off, "and the thread's own jets are as they were");
        assert!(val_eq(&force(call).unwrap(), &nat_u(3)));
    }

    /// The seam finds a pin node's jet by its address, and the same node,
    /// asked again, answers by what the registry holds now.
    #[test]
    fn jet_lookup_follows_the_registry() {
        let (identity, call) = identity_of_three();
        clear_jets();
        set_jet_mode(JetMode::On);
        // Another law's jet, by id alone, so the seam looks this pin up and
        // finds nothing for it.
        register_jet("an id no law has".to_string(), seventy_seven);
        assert!(val_eq(&force(call.clone()).unwrap(), &nat_u(3)), "not its jet: the law answers");
        register_jet_law(&identity, seventy_seven).unwrap();
        assert!(val_eq(&force(call.clone()).unwrap(), &nat_u(77)), "registered: the jet, on a node the seam met before");
        assert!(val_eq(&force(call.clone()).unwrap(), &nat_u(77)), "asked again: the jet");
        assert_eq!(jet_fire_count(), 2);
        clear_jets();
        set_jet_mode(JetMode::On);
        assert!(val_eq(&force(call).unwrap(), &nat_u(3)), "cleared: the law again");
        clear_jets();
    }

    /// A jet's fires are counted by the pin node that fired and read by pin
    /// id: past the nodes the count keeps apart they are folded by id, and
    /// none is lost.
    #[test]
    fn fire_counts_by_pin_survive_the_fold() {
        let (identity, _) = identity_of_three();
        clear_jets();
        set_jet_mode(JetMode::On);
        register_jet_law(&identity, seventy_seven).unwrap();
        let id = crate::seed::pin_id(&pin(identity.clone())).unwrap().to_string();
        let calls = JET_BY_PIN_KEPT as u64 + 5;
        for _ in 0..calls {
            assert!(val_eq(&force(app(pin(identity.clone()), nat_u(3))).unwrap(), &nat_u(77)), "each new pin node: the jet");
        }
        assert_eq!(jet_fire_count_for(&id), calls, "every fire, folded or not");
        clear_jets();
        assert_eq!(jet_fire_count_for(&id), 0, "cleared");
    }

    #[test]
    fn a_run_that_unwinds_puts_the_settings_back() {
        let mut bounded = Evaluator::new();
        bounded.set_step_allowance(7);
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            bounded.with(|| panic!("an embedder's own code fails inside a run"));
        }));
        assert!(unwound.is_err());
        assert_eq!(step_allowance(), u64::MAX);
        assert_eq!(bounded.step_allowance(), 7);
    }

    #[test]
    fn each_evaluator_arms_the_runtime_jets_for_itself() {
        let mut first = Evaluator::new();
        let mut second = Evaluator::new();
        let armed = first.arm_runtime_jets().bound.len();
        assert!(armed > 0);
        assert_eq!(first.arm_runtime_jets().bound.len(), 0, "once per evaluator");
        assert_eq!(second.arm_runtime_jets().bound.len(), armed);
        assert_eq!(first.jet_registry_id(), second.jet_registry_id());
    }

    #[test]
    fn cleared_jets_let_the_runtime_jets_arm_again() {
        let armed = crate::jets::arm_pinned().bound.len();
        assert!(armed > 0);
        clear_jets();
        assert_eq!(crate::jets::arm_pinned().bound.len(), armed, "a cleared registry arms the runtime jets again");
        clear_jets();
    }

    /// The seam keys the pin it made for a bare law by the law's address,
    /// and the pin holds the law, so while the pin is kept no other law can
    /// be allocated at that address and answer with its pin.
    #[test]
    fn a_bare_law_the_seam_pinned_is_held_so_its_address_names_no_other_law() {
        let mut jetted = Evaluator::new();
        let first = law(BigUint::from(1u32), nat_u(5), nat_u(1));
        jetted.register_jet_law(&first, seventy_seven).unwrap();
        jetted.set_jet_mode(JetMode::On);
        let (held, address) = (Rc::downgrade(&first), Rc::as_ptr(&first));
        assert!(val_eq(&jetted.run(app(first, nat_u(3))).unwrap(), &nat_u(77)), "the bare law answers through its jet");
        assert!(held.upgrade().is_some(), "the seam holds the law it pinned");
        let mut at_its_address = 0;
        for _ in 0..256 {
            let other = law(BigUint::from(1u32), nat_u(5), nat_u(0));
            at_its_address += usize::from(Rc::as_ptr(&other) == address);
            let answered = jetted.run(app(other, nat_u(3))).unwrap();
            assert!(!val_eq(&answered, &nat_u(77)), "another law answers by its own body ({at_its_address} at the first's address)");
        }
        assert_eq!((jetted.jet_fire_count(), at_its_address), (1, 0));
    }
}
```

## RPLAN: the opcode we decline

Opcode 82 is refused with `UnimplementedOpcode`, and that is a **decision**
rather than a gap. The named operations behind it are `Input`, `Output`,
`Warn`, `ReadFile`, `Print`, `Stamp` and `Now` — a clock, a filesystem and
two console streams.

Three reasons, in order of weight:

1. **A stub that answers is worse than one that refuses.** It returned `0`
   until 2026-08-26. A program asking `Now` got `0` and carried on computing
   with it; nothing anywhere reported that the answer was invented. That is
   the silent-wrong-answer shape of D-001b, D-006 and D-014, and it is the
   one failure mode this evaluator exists to stop making.
2. **The reference refuses too.** marduk raises
   `NotImplementedError: RPLAN op 82: implemented in marduk.runtime.rplan
   (not yet wired)`. So the silent `0` was a live divergence, and the corpus
   never caught it because nothing exercised the opcode — the spec-form fuzz
   lane hit it exactly once (D-000b) and it was classified and set aside.
3. **x0k's effects live above the spec, so we may never need it.** The
   substrate ADR puts effects in the fold convention and the reified-
   continuation convention, both above PLAN. Upstream marks RPLAN *tentative*,
   so building it now buys a moving target. And it is off the self-hosting
   path by measurement, not assumption: of 726 bindings in `Compiler.plan`,
   **5 reach opcode 82** — `Reaver_RPLAN_{input,output}`,
   `Compiler_read_all{,_loop}` and `Compiler_main_reaver` — and
   `Compiler_main` is not among them.

What would change this: a cell that needs PLAN-level I/O rather than
x0k-level effects. Then the work is vectors against reaver's RPLAN, not a
guess at seven operations' semantics.

## Where the time goes

A step is cheap and there are billions of them: a compiler generation takes
3.17 G, the default-tree `gls check` 8.36 G, the load gate's first check of
the work loop 18.7 M, a finish read of a short report 118 k. Measured with
`perf` (arca, 2026-09-30), no single
arm of the machine dominates. The allocator does: a law application builds
its body's application nodes (`LawPlan::build`), a match or primitive
pushes a frame, a finished value is freed node by node (`free_chains`), and
under glibc's malloc `malloc`, `free` and their consolidation took 28-31%
of the cycles of a compile, a finish read and a validator check alike.

Two things follow. The machine allocates only what a step needs: a memo
run compacts where it stands, an opcode call and a law call hand their
environment back to the spare pool, planned let slots share one hole, and a
copied word does not copy its bignum cache. And the binaries that run the
machine hard — `gls_backend`, `vm_server` (built with the crate's opt-in `jemalloc`
feature, as `tools/` builds them) and servitor's `serve` — allocate through jemalloc, which keeps
per-thread caches for exactly this size class and does not stop to
consolidate. Against glibc on the same binary: a compiler generation's user
instructions fell 18% (cycles 13-20%), the default-tree check's 19% and its
peak RSS from 14.4 to 10.8 GB, the validator's first check 21-24% of its
cycles. The library names no allocator; a program embedding the machine
chooses its own.

Every other program that reduces in process chooses the same, behind its
crate's own default `jemalloc` feature: `law_profile` and `differ` here,
servitor's `compile_cogs`, `genome_project` and `reaver_tripwire`,
`x0k-action` (the servitor-surface reads it answers in process), the cell
faces `x0k-cell` and `x0k-cell-mcp`, and thoughthook's two faces. A program
that only drives `vm_server` over the wire — `vm_host`, servitor's
`cog_golden` and `cog_check` — reduces nothing itself; there the allocator
that counts is `vm_server`'s. Against glibc on one of them, `compile_cogs
--verify` with the cog cache off (19 cogs compiled in process; arca,
2026-10-05, alternated A/B): user instructions 1,003.0 to 879.9 G (-12.3%),
peak RSS 1.98 to 2.02 GB.

None of this changes a step. A step count is a cost rule's output — the
input of pins, budgets and frozen records — and what is cheaper here is the
wall time and memory a step costs, not how many steps a reduction takes.

The cost rule is what the arms above charge: one step per work item the
loop pops, a plan's body at the count the interpreter's visits would take,
a closed data spine as one constant, nothing for the gateway's known
spine, and a fired jet one step plus every step its seam took normalizing
the arguments (§ "Every run has a step budget"). The two spine rules are
where a match costs what it does. Every `Elim` a
law body builds used to be charged 22 steps to build its spine and `3k + 1`
more for the gateway to walk it; a closed one is now 7 and 0. The counts
they moved, on one binary (arca, 2026-09-30): a compiler generation
4,769,089,420 to 3,168,456,257 steps (-33.6%, the output byte-identical);
the load gate's first check of the work loop 26,725,146 to 18,715,843
(-30.0%); a finish read 171,675 to 117,901 short and 256,159 to 175,805 for
3 KB (-31%); the default-tree check about 12.673 G to 8.365 G (-34.0%).
Wall time moves far less than steps, because the walk `<66>` stopped
charging was never taken: a generation's user instructions fell 7.4%.

## What this machine is not

The vendored `spec/SPEC.txt` describes reduction as in-place graph
mutation (`o#x` rules); the legacy Python reference is a pure recursive
normalizer with identity-based reuse, and this machine mirrors the
reference, not the spec's cost model. That is a deliberate freedom left
on the table: the parity seam observes only results and journal bytes,
so an eventual upstream Rust VM may do real destructive update without
breaking a single vector. Likewise jets are not part of the machine's
semantics: the registry ships empty and every parity and conformance
lane runs jetless — the jet layer (its own section above) is an
opt-in acceleration that must prove it changes nothing, held to that
claim by canary mode and the same differential harness.

What keeps this chapter honest is scale, not argument. The differential
harness holds this machine against the live reference over the vector
corpus, thousands of seeded random values and law programs, and a
thousand randomly generated compiled cogs — normal forms structurally
equal, effect streams identical, canonical bytes and journal hashes
byte-for-byte, seed bytes identity-for-identity. The one divergence fuzz
ever caught in the machine's history was a rewrite dropping `Unpin`'s
combine arm, and it is pinned as a regression vector
(`vectors/v21_unpin_regr.json`) — which is the whole method in
miniature: the reference decides, the harness notices, the corpus
remembers.
