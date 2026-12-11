# A procedure's signature

```turtle folio:document
implementation:plan-vm\/signature a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "The signature the compiler emits beside each procedure's law: every interface its module declares, named by the pin of the interface value and listing its operations in the order the compiler tags them." ;
    x0k:concerns "plan", "gallowglass", "signature", "interface", "effects" ;
    x0k:cites implementation:plan-vm\/self-host,
        implementation:plan-vm\/embedding,
        implementation:plan-vm\/datum ;
    x0k:constrainedBy architecture:core-and-edges ;
    x0k:implements architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:07a3e832-b1fe-d48b-57b0-c671eb7f2a16 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/signature.rs" .
```

A procedure's **signature** names the interfaces it calls, each with its
requirements, and the shapes of its input and its result
(`core-and-edges` §5). On PLAN it travels beside the procedure's pin as
evidence, never as part of the law (`gallowglass-substrate`). The
self-hosted compiler emits it from the declaration list it parses: each
`eff` block is one interface, and the order of the blocks and of their
operations is the order in which the compiler numbers effect tags
(`self-host.md`, "Compiling an ordinary module"). A host routes a tag by the
signature: tag *n* is the *n*-th operation counted across the blocks, and
its interface is named by a pin, not by the word the source used for the
block.

**An interface is identified by its lineage.** The interface value is
`0 namer name`: who named the interface and the name it was born with, each
as Gallowglass text (the shapes decision, D8'). A block names its namer as
`eff namer/Name`; one that writes none declares its module's own interface,
whose namer is the module's name. The machine's interfaces and those of
every edge and host service the installation shares are named by `x0k`
([`SHARED_NAMER`]); a cell's by [`cell_namer`] of its stable id. Its pin is
the PLAN pin of that value, BLAKE3 over its canonical seed (`seed.rs`,
`compute_pin_id`). The operations are no part of it: an interface that
gains an operation, or renames one, keeps its pin. A handler installed for
the interface carries the same pin, and a host computes it with
[`interface_pin`] rather than writing a name down twice.

Before lineage, an interface's pin was that of `0 name ops`, its operations
sorted by their bytes ([`v1_interface_pin`]), and journals recorded then
hold those pins for life: a cog's id hashes them, so no recorded row is
rewritten. `interface_pin` notes, for each lineage it gives, the v1 pin of
the same name and operations ([`v1_pins_of`]); a host matching a program's
lineage against a recorded install finds it through that table, counting
each use ([`v1_aliases_used`]). When no kept journal holds a v1 pin, the
count stays zero and the v1 formula goes.

A host asks for the same few interfaces over and over: the machine's own
and `Reduce` each time a cog starts or restores, a session's each time it
takes a form. The lineage is a function of the namer and the name alone, so
`interface_pin` keeps each one it derives, per thread, keyed by exactly
those. The derivation is filled uncounted, as the evaluator's
other caches are, so the bytes a run is charged never depend on whether
the cache was warm. A derivation that fails is not kept.

What the signature does not carry yet, and why:

- **Requirements.** Gallowglass has no syntax for a requirement on an
  interface — a quality bar, a clearance, a pinned route — so no source
  declares one, and the signature lists none.
- **Shapes.** The self-hosted parser keeps an `eff` block's operation names
  and skips their types, and keeps a `let`'s class constraints and skips the
  rest of its annotation. Neither the operations' argument and result types
  nor the entry's input and result type reach the compiler's output, so the
  interface value holds no shapes and the signature names no input or result
  shape. When the parser keeps them, they reach the signature beside each
  operation, and no lineage moves.
- **Reachability.** The interfaces are those the procedure's module
  declares. A procedure may call fewer; a host installs a handler for each
  one, which is what it did before signatures existed.

<a name="chunk-signature"></a><sub>[`src/signature.rs`](../../crates/x0k-plan/src/signature.rs) · `#signature`</sub>

```rust {#signature}
//! A procedure's signature: the interfaces its module declares, each named
//! by the pin of its interface value, with the operations the compiler
//! tagged (`corpora/x0k/implementation/plan-vm/signature.md`).

use crate::datum::{ctor, list, plan_data_to_value, text};
use crate::eval::EvalError;
use crate::seed::compute_pin_id;
use crate::value::pin;
use serde::{Deserialize, Serialize};

/// An interface as a source declares it: the pin of its interface value, the
/// name the source gives it, and its operations in the order the source
/// lists them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interface {
    pub pin: String,
    pub name: String,
    pub ops: Vec<String>,
    /// Who named the interface, as an `eff namer/Name` block writes it;
    /// `None` for a block that writes none, which declares its module's
    /// own interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namer: Option<String>,
}

impl Interface {
    /// The interface `name` that `namer` named, with `ops`, and its pin.
    pub fn declared(namer: &str, name: &str, ops: Vec<String>) -> Result<Interface, EvalError> {
        Ok(Interface { pin: interface_pin(namer, name, &ops)?, name: name.to_string(), ops, namer: Some(namer.to_string()) })
    }
}

/// The namer of the machine's interfaces and of every edge and host service
/// the installation shares.
pub const SHARED_NAMER: &str = "x0k";

/// The namer a cell's own interfaces are named by: its stable id, each
/// hyphen written as an underscore, since a Gallowglass identifier holds
/// none. The namer every host and every `eff` block spells for the cell.
pub fn cell_namer(id: &str) -> String {
    id.replace('-', "_")
}

/// What a Gallowglass name was spelled for: a cell's namer, or an operation
/// of a cell's interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled {
    Cell,
    Operation,
}

impl Spelled {
    fn plural(self) -> &'static str {
        match self {
            Spelled::Cell => "cells",
            Spelled::Operation => "operations",
        }
    }

    fn singular(self) -> &'static str {
        match self {
            Spelled::Cell => "cell",
            Spelled::Operation => "operation",
        }
    }

    fn spelling(self) -> &'static str {
        match self {
            Spelled::Cell => "namer",
            Spelled::Operation => "name",
        }
    }
}

/// Why a cell's stable id spells no namer of its own, or a verb no
/// operation name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamerRefused {
    /// Two ids spell the same name.
    Collision { what: Spelled, namer: String, ids: [String; 2] },
    /// The id spells a Gallowglass keyword, which no `eff` block can write
    /// as a name.
    Keyword { what: Spelled, id: String },
}

impl std::fmt::Display for NamerRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NamerRefused::Collision { what, namer, ids } =>
                write!(f, "the {} {} and {} both spell the {} {namer}", what.plural(), ids[0], ids[1], what.spelling()),
            NamerRefused::Keyword { what, id } => write!(f, "the {} {id} spells a Gallowglass keyword, which no eff block can write as its {}",
                what.singular(), what.spelling()),
        }
    }
}

/// The words the self-hosted lexer reads as keywords, never as a name.
const KEYWORDS: [&str; 18] = [
    "let", "type", "match", "if", "then", "else", "external", "mod", "in", "fn", "forall", "fix", "class", "instance",
    "eff", "handle", "use", "once",
];

/// Each of `ids`' namer, by id; refused, naming them, where two ids spell
/// the same namer or one spells a keyword.
pub fn cell_namers<'a>(ids: impl IntoIterator<Item = &'a str>) -> Result<std::collections::BTreeMap<String, String>, NamerRefused> {
    spell_distinct(Spelled::Cell, ids)
}

/// Each of a cell's verbs' operation name, by verb, spelled as a cell's
/// namer is, so `tend-season` is `tend_season`: an operation is read as a
/// Gallowglass name too. Refused, naming them, where two verbs spell one
/// name or one spells a keyword.
pub fn operation_names<'a>(verbs: impl IntoIterator<Item = &'a str>) -> Result<std::collections::BTreeMap<String, String>, NamerRefused> {
    spell_distinct(Spelled::Operation, verbs)
}

/// Each of `ids`' Gallowglass spelling, as `what`; refused where two spell
/// one or one spells a keyword.
fn spell_distinct<'a>(what: Spelled, ids: impl IntoIterator<Item = &'a str>) -> Result<std::collections::BTreeMap<String, String>, NamerRefused> {
    let mut by_namer: std::collections::BTreeMap<String, &str> = std::collections::BTreeMap::new();
    for id in ids {
        let namer = cell_namer(id);
        if KEYWORDS.contains(&namer.as_str()) {
            return Err(NamerRefused::Keyword { what, id: id.to_string() });
        }
        match by_namer.get(&namer) {
            Some(held) if *held != id => {
                return Err(NamerRefused::Collision { what, namer, ids: [held.to_string(), id.to_string()] });
            }
            _ => {
                by_namer.insert(namer, id);
            }
        }
    }
    Ok(by_namer.into_iter().map(|(namer, id)| (id.to_string(), namer)).collect())
}

/// The pin the interface `name` that `namer` named is known by, its
/// lineage: the pin of the interface value `0 namer name`. Its operations
/// are no part of it, so an interface that gains an operation keeps its
/// pin, and renaming one moves none. They are noted, with the name, as the
/// pin the v1 formula gave the same declaration ([`v1_pins_of`]), so a
/// journal recorded under that formula is still read. Each lineage is
/// derived once per thread and kept, keyed by the namer and the name.
pub fn interface_pin(namer: &str, name: &str, ops: &[impl AsRef<str>]) -> Result<String, EvalError> {
    let key = (namer.to_string(), name.to_string());
    let lineage = match LINEAGE_PINS.with(|pins| pins.borrow().get(&key).cloned()) {
        Some(known) => known,
        None => {
            let derived = crate::value::uncounted(|| {
                let value = ctor(0, [text(namer), text(name)]);
                let value = plan_data_to_value(&value).map_err(|error| EvalError::InvalidInput {
                    context: "interface pin",
                    detail: error.to_string(),
                })?;
                compute_pin_id(&pin(value))
            })?;
            LINEAGE_PINS.with(|pins| pins.borrow_mut().insert(key, derived.clone()));
            derived
        }
    };
    let v1 = v1_interface_pin(name, ops)?;
    let mut noted = V1_PINS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    noted.entry(lineage.clone()).or_default().insert(v1);
    Ok(lineage)
}

thread_local! {
    /// The lineage pins derived on this thread, by namer and name.
    static LINEAGE_PINS: std::cell::RefCell<std::collections::HashMap<(String, String), String>> =
        std::cell::RefCell::default();
}

/// Each lineage pin derived in this process, and the v1 pins its
/// declarations were given: the alias table a v1 journal is read through.
static V1_PINS: std::sync::Mutex<std::collections::BTreeMap<String, std::collections::BTreeSet<String>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The pins the v1 formula gave the declarations pinned `lineage` in this
/// process: a recorded install under one of them is the interface pinned
/// `lineage` now.
pub fn v1_pins_of(lineage: &str) -> Vec<String> {
    let noted = V1_PINS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    noted.get(lineage).map(|pins| pins.iter().cloned().collect()).unwrap_or_default()
}

/// How many times a pin recorded under the v1 formula was read as the
/// pin of the interface of its name, in this process: the one counted use
/// of [`v1_interface_pin`] beside [`interface_pin`]. When no kept journal
/// holds a v1 pin it stays at zero, and the v1 formula and every
/// [`v1_alias_used`] call are deleted.
pub fn v1_aliases_used() -> u64 {
    V1_ALIASES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Count one read of a v1 pin as the pin of the interface of its name.
pub fn v1_alias_used() {
    V1_ALIASES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

static V1_ALIASES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The v1 formula: the pin of the interface value `0 name ops`, the
/// operations sorted by their bytes so the order a source lists them in
/// does not move it. Each pin is derived once per thread and kept, keyed
/// by the name and the sorted operations.
pub fn v1_interface_pin(name: &str, ops: &[impl AsRef<str>]) -> Result<String, EvalError> {
    let mut sorted: Vec<&str> = ops.iter().map(AsRef::as_ref).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let key = (name.to_string(), sorted.iter().map(|op| op.to_string()).collect::<Vec<_>>());
    if let Some(known) = INTERFACE_PINS.with(|pins| pins.borrow().get(&key).cloned()) {
        return Ok(known);
    }
    let derived = crate::value::uncounted(|| {
        let value = ctor(0, [text(name), list(sorted.into_iter().map(text))]);
        let value = plan_data_to_value(&value).map_err(|error| EvalError::InvalidInput {
            context: "interface pin",
            detail: error.to_string(),
        })?;
        compute_pin_id(&pin(value))
    })?;
    INTERFACE_PINS.with(|pins| pins.borrow_mut().insert(key, derived.clone()));
    Ok(derived)
}

thread_local! {
    /// The interface pins derived on this thread, by name and sorted
    /// operations.
    static INTERFACE_PINS: std::cell::RefCell<std::collections::HashMap<(String, Vec<String>), String>> =
        std::cell::RefCell::default();
}

/// What the compiler emits beside a procedure's law: each interface its
/// module declares, in declaration order. Tag `n` is the `n`-th operation
/// counted across them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    pub interfaces: Vec<Interface>,
}

impl Signature {
    /// Every effect tag, in order, with its interface and operation.
    pub fn effects(&self) -> impl Iterator<Item = (u64, &Interface, &str)> {
        self.interfaces
            .iter()
            .flat_map(|interface| interface.ops.iter().map(move |op| (interface, op.as_str())))
            .zip(0u64..)
            .map(|((interface, op), tag)| (tag, interface, op))
    }

    /// The interface and operation tag `tag` names.
    pub fn effect(&self, tag: u64) -> Option<(&Interface, &str)> {
        self.effects().find(|(at, _, _)| *at == tag).map(|(_, interface, op)| (interface, op))
    }

    /// The tag of the first operation named `op`, whichever interface
    /// declares it.
    pub fn tag(&self, op: &str) -> Option<u64> {
        self.effects().find(|(_, _, named)| *named == op).map(|(tag, _, _)| tag)
    }
}
```

The tests hold the properties a host relies on: the pin follows the
interface value and nothing else, a kept pin is the one a fresh derivation
gives and costs a run nothing, and tags count across blocks in declaration
order.

<a name="chunk-tests"></a><sub>[`src/signature.rs`](../../crates/x0k-plan/src/signature.rs) · `#tests`</sub>

```rust {#tests}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cells_namer_is_its_id_with_underscores_and_two_ids_spelling_one_or_a_keyword_are_refused_by_name() {
        assert_eq!(cell_namer("doc-author"), "doc_author");
        assert_eq!(cell_namer("intent"), "intent");
        let namers = cell_namers(["intent", "mattress-world", "intent"]).expect("no two spell one namer");
        assert_eq!(namers.get("mattress-world").map(String::as_str), Some("mattress_world"));
        let refused = cell_namers(["doc-author", "intent", "doc_author"]).expect_err("two ids spell doc_author");
        assert_eq!(refused, NamerRefused::Collision { what: Spelled::Cell, namer: "doc_author".into(), ids: ["doc-author".into(), "doc_author".into()] });
        assert!(refused.to_string().contains("doc-author") && refused.to_string().contains("doc_author"), "{refused}");
        assert_eq!(cell_namers(["intent", "match"]), Err(NamerRefused::Keyword { what: Spelled::Cell, id: "match".into() }), "no eff block could write it");
        let names = operation_names(["ready", "tend-season"]).expect("no two verbs spell one name");
        assert_eq!(names.get("tend-season").map(String::as_str), Some("tend_season"));
        let clashing = operation_names(["tend-season", "tend_season"]).expect_err("two verbs spell tend_season");
        assert!(clashing.to_string().starts_with("the operations tend-season and tend_season"), "{clashing}");
        assert_eq!(operation_names(["if"]), Err(NamerRefused::Keyword { what: Spelled::Operation, id: "if".into() }));
    }

    #[test]
    fn an_interface_pin_is_its_namer_and_name_and_no_operation_moves_it() {
        let pin = interface_pin("x0k", "Counter", &["next", "reset"]).unwrap();
        assert_eq!(pin.len(), 64, "a BLAKE3 hex digest: {pin}");
        assert_eq!(interface_pin("x0k", "Counter", &["next"]).unwrap(), pin, "an operation more or fewer does not move it");
        assert_eq!(interface_pin("x0k", "Counter", &["tick"]).unwrap(), pin, "nor does renaming one");
        assert_ne!(interface_pin("x0k", "Count", &["next", "reset"]).unwrap(), pin, "the name is part of it");
        assert_ne!(interface_pin("Repl", "Counter", &["next", "reset"]).unwrap(), pin, "and so is the namer");
        let mut v1 = v1_pins_of(&pin);
        v1.sort();
        let mut expected = vec![v1_interface_pin("Counter", &["next", "reset"]).unwrap(), v1_interface_pin("Counter", &["next"]).unwrap(),
            v1_interface_pin("Counter", &["tick"]).unwrap()];
        expected.sort();
        assert_eq!(v1, expected, "each declaration's v1 pin is noted for its lineage");
    }

    #[test]
    fn a_kept_pin_is_the_pin_a_fresh_derivation_gives_and_charges_nothing() {
        let before = crate::value::allocated();
        let warm = interface_pin("x0k", "Kept", &["a", "b"]).unwrap();
        assert_eq!(interface_pin("x0k", "Kept", &["b", "a"]).unwrap(), warm);
        assert_eq!(crate::value::allocated(), before, "deriving a pin charges no bytes to a run");
        let cold = std::thread::spawn(|| interface_pin("x0k", "Kept", &["a", "b"]).unwrap()).join().unwrap();
        assert_eq!(warm, cold, "a thread that derives it afresh gets the same pin");
    }

    #[test]
    fn tags_count_operations_across_interfaces_in_declaration_order() {
        let declared = |name: &str, ops: &[&str]| {
            Interface::declared("Test", name, ops.iter().map(|op| op.to_string()).collect()).unwrap()
        };
        let signature = Signature { interfaces: vec![declared("State", &["get", "put"]), declared("Clock", &["now"])] };
        let effects: Vec<(u64, &str, &str)> =
            signature.effects().map(|(tag, interface, op)| (tag, interface.name.as_str(), op)).collect();
        assert_eq!(effects, [(0, "State", "get"), (1, "State", "put"), (2, "Clock", "now")]);
        assert_eq!(signature.effect(2).map(|(interface, op)| (interface.pin.as_str(), op)),
            Some((signature.interfaces[1].pin.as_str(), "now")));
        assert_eq!(signature.effect(3), None);
        assert_eq!(signature.tag("put"), Some(1));
    }
}
```
