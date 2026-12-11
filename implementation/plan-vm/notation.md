# Reading and writing PLAN values in SPEC notation

```turtle folio:document
implementation:plan-vm\/notation a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "SPEC.txt's notation for PLAN values as a reader and a printer: nats, quoted names, pins, laws, application spines and named definitions, with a bounded reader depth and a bounded printer." ;
    x0k:concerns "plan", "notation", "parsing", "figures" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/viz-plan-reduction ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/notation.rs" .
```

A figure that runs PLAN has to take a value from the page it sits on and
show the reader what the machine returned. Both ends use `SPEC.txt`'s own
notation, the one the specification's examples are written in, so a reader
compares the figure with the specification letter for letter. This module
is that notation's one reader and one printer; the figures that show PLAN
(`implementation:plan-vm/viz-plan-reduction` and the evaluator figure)
take it from here rather than each keeping a copy.

The notation has five forms. `7` is a nat. `'Add'` or `"Add"` is the nat
whose little-endian bytes spell the text, which is how PLAN names things.
`<x>` is a pin. `{a m b}` is a law of arity `a`, name `m` and body `b`.
`(f x y)` is `((f x) y)`. A bare word is a definition the caller supplies,
and a later definition may use an earlier one. The carried example is the
study's `add`: with `add` defined as `{2 'add' (0 <66> (0 (0 'Add' 1) 2))}`,
the text `(add 21 21)` reads as the application spine headed by that law,
and the printer folds the law back to the word `add`.

## The contract

`parse` reads exactly one value from a string, resolving words against
`defs`, and refuses anything else with the byte offset and what it
expected there. Its nesting depth is bounded, because a value is something
a host sends and a figure should refuse a hostile one rather than overflow
a guest's stack. `show` prints a value back, folding any value equal to a
definition into its name; it stops after a fixed number of nodes and writes
`…`, because a value is a graph and its text is a tree. `form` names which
of the five forms a value has and spells none of its content, for a text
that must not hold the value. None of them performs IO or reads a clock.

<a name="chunk-module"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#module` · assembles [parse](#chunk-parse) · [spine](#chunk-spine) · [show](#chunk-show) · [form](#chunk-form) · [tests](#chunk-tests)</sub>

```rust {#module}
//! SPEC.txt's notation for PLAN values: a reader with bounded depth and a
//! printer with a bounded node count, both resolving named definitions.

use crate::value::{app, get_nat, law, nat_big, nat_str, pin, str_nat, val_eq, Val, V};
use num_bigint::BigUint;

<<parse>>

<<spine>>

<<show>>

<<form>>

#[cfg(test)]
mod tests {
    <<tests>>
}
```

## Reading

The reader is a small recursive descent over the five forms. A refusal
names where it stopped and what it wanted, which is all a figure needs to
point at the bad row.

<a name="chunk-parse"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#parse`</sub>

```rust {#parse}
/// Why a value did not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub at: usize,
    pub expected: &'static str,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {} at byte {}", self.expected, self.at)
    }
}

const MAX_DEPTH: usize = 64;

struct Reader<'a> {
    src: &'a [u8],
    at: usize,
    defs: &'a [(String, V)],
}
```

The reader's helpers skip space, demand one closing byte, and take a run of
bytes that pass a test.

<a name="chunk-parse-2"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#parse` · continues</sub>

```rust {#parse}

impl Reader<'_> {
    fn fail<T>(&self, expected: &'static str) -> Result<T, ParseError> {
        Err(ParseError { at: self.at, expected })
    }

    fn skip_space(&mut self) {
        while self.at < self.src.len() && self.src[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Result<(), ParseError> {
        self.skip_space();
        if self.src.get(self.at) == Some(&byte) {
            self.at += 1;
            Ok(())
        } else {
            self.fail(match byte {
                b'>' => "'>'",
                b'}' => "'}'",
                _ => "a closing bracket",
            })
        }
    }

    fn word(&mut self, keep: impl Fn(u8) -> bool) -> &str {
        let start = self.at;
        while self.at < self.src.len() && keep(self.src[self.at]) {
            self.at += 1;
        }
        std::str::from_utf8(&self.src[start..self.at]).unwrap_or("")
    }
```

A value is decided by its first byte. An application reads its head and
then folds each argument on, so `(f x y)` becomes `((f x) y)`. A law's arity
must itself read as a nat. A word resolves against the definitions,
searching from the latest, so a later definition shadows an earlier one of
the same name.

<a name="chunk-parse-3"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#parse` · continues</sub>

```rust {#parse}

    fn read_value(&mut self, depth: usize) -> Result<V, ParseError> {
        if depth > MAX_DEPTH {
            return self.fail("a shallower value");
        }
        self.skip_space();
        match self.src.get(self.at).copied() {
            Some(b'(') => {
                self.at += 1;
                let mut spine = self.read_value(depth + 1)?;
                loop {
                    self.skip_space();
                    if self.src.get(self.at) == Some(&b')') {
                        self.at += 1;
                        return Ok(spine);
                    }
                    spine = app(spine, self.read_value(depth + 1)?);
                }
            }
            Some(b'<') => {
                self.at += 1;
                let inner = self.read_value(depth + 1)?;
                self.eat(b'>')?;
                Ok(pin(inner))
            }
            Some(b'{') => {
                self.at += 1;
                let arity = self.read_value(depth + 1)?;
                let name = self.read_value(depth + 1)?;
                let body = self.read_value(depth + 1)?;
                self.eat(b'}')?;
                match &*arity {
                    Val::Nat(_) => Ok(law(get_nat(&arity), name, body)),
                    _ => self.fail("a nat arity"),
                }
            }
            Some(quote @ (b'\'' | b'"')) => {
                self.at += 1;
                let text = self.word(|b| b != quote).to_string();
                self.eat(quote).or_else(|_| self.fail("a closing quote"))?;
                Ok(nat_big(str_nat(&text)))
            }
            Some(b'0'..=b'9') => {
                let digits = self.word(|b| b.is_ascii_digit());
                match digits.parse::<BigUint>() {
                    Ok(n) => Ok(nat_big(n)),
                    Err(_) => self.fail("a nat"),
                }
            }
            Some(b) if b.is_ascii_alphabetic() || b == b'_' => {
                let start = self.at;
                let name = self.word(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'\'').to_string();
                match self.defs.iter().rev().find(|(n, _)| *n == name) {
                    Some((_, value)) => Ok(value.clone()),
                    None => Err(ParseError { at: start, expected: "a defined name" }),
                }
            }
            _ => self.fail("a value"),
        }
    }
}
```

`parse` reads one value and insists that nothing follows it.

<a name="chunk-parse-4"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#parse` · continues</sub>

```rust {#parse}

/// Read one value of SPEC notation, resolving names against `defs`.
pub fn parse(src: &str, defs: &[(String, V)]) -> Result<V, ParseError> {
    let mut reader = Reader { src: src.as_bytes(), at: 0, defs };
    let value = reader.read_value(0)?;
    reader.skip_space();
    if reader.at == reader.src.len() {
        Ok(value)
    } else {
        reader.fail("the end of the value")
    }
}
```

## An application's spine

Both the printer and the figures read an application as a head and its
arguments, left to right: `(add 21 21)` is the law `add` applied to `21`
and `21`. Unwinding the nested applications gives that view.

<a name="chunk-spine"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#spine`</sub>

```rust {#spine}
/// An application's head and its arguments in order; a value that is not
/// an application is its own head with no arguments.
pub fn spine(value: &V) -> (V, Vec<V>) {
    let mut args = Vec::new();
    let mut at = value.clone();
    while let Val::App(f, x) = &*at.clone() {
        args.push(x.clone());
        at = f.clone();
    }
    args.reverse();
    (at, args)
}
```

## Printing

A nat prints as a number, except in a name's place (a law's name, an
application's head), where it prints as text when its bytes are printable,
because a spine headed by a nat is how PLAN spells a tagged constructor or
a primitive's name: `("Add" 3 4)`. An argument that spells a word of two or
more letters prints as `'word'`, the way a figure's row wrote it.

<a name="chunk-show"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#show`</sub>

```rust {#show}
const MAX_SHOWN_NODES: usize = 200;

/// An argument: a nat that spells a word of two or more letters reads as
/// `'word'`; any other value prints as [`show`] prints it.
pub fn show_arg(value: &V, defs: &[(String, V)]) -> String {
    if let Val::Nat(_) = &**value {
        if let Some(word) = nat_str(&get_nat(value)).filter(|w| w.len() >= 2 && w.bytes().all(|b| b.is_ascii_alphabetic())) {
            return format!("'{word}'");
        }
    }
    show(value, defs)
}

/// `value` in SPEC notation, with definitions folded back to their names.
pub fn show(value: &V, defs: &[(String, V)]) -> String {
    let mut out = String::new();
    let mut budget = MAX_SHOWN_NODES;
    write_value(value, defs, false, &mut budget, &mut out);
    out
}
```

The writer spends one unit of its budget per node and folds any non-nat
equal to a definition into the definition's name before looking at its
shape. Nats are never folded, so a definition that happens to be a number
does not rename every occurrence of that number.

<a name="chunk-show-2"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#show` · continues</sub>

```rust {#show}

fn write_value(value: &V, defs: &[(String, V)], as_name: bool, budget: &mut usize, out: &mut String) {
    if *budget == 0 {
        out.push('…');
        return;
    }
    *budget -= 1;
    if !matches!(**value, Val::Nat(_)) {
        if let Some((name, _)) = defs.iter().rev().find(|(_, def)| val_eq(def, value)) {
            out.push_str(name);
            return;
        }
    }
    match &**value {
        Val::Nat(_) => {
            let n = get_nat(value);
            match nat_str(&n).filter(|text| as_name && !text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic())) {
                Some(text) => {
                    out.push('"');
                    out.push_str(&text);
                    out.push('"');
                }
                None => out.push_str(&n.to_string()),
            }
        }
        Val::Pin { inner, .. } => {
            out.push('<');
            write_value(inner, defs, false, budget, out);
            out.push('>');
        }
        Val::Law { arity, name, body } => {
            out.push('{');
            out.push_str(&arity.to_string());
            out.push(' ');
            write_value(name, defs, true, budget, out);
            out.push(' ');
            write_value(body, defs, false, budget, out);
            out.push('}');
        }
        Val::App(..) => {
            let (head, args) = spine(value);
            out.push('(');
            write_value(&head, defs, true, budget, out);
            for arg in &args {
                out.push(' ');
                write_value(arg, defs, false, budget, out);
            }
            out.push(')');
        }
        Val::Hol => out.push_str("<>"),
    }
}
```

## A value's form

Some texts about a value may not spell it. A fault's text is journaled,
replied and logged, and the value a program throws may be one it was
given back from memory and never journaled
(`x0k:implementation/malleable-runtime/never-journaled`). `form` names
which of the five forms it has, a law's arity and an application's count
of arguments, and nothing else.

<a name="chunk-form"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#form`</sub>

```rust {#form}

/// `value`'s form, naming none of its content: a nat, a pin, a law of its
/// arity, an application of its count of arguments, or a hole.
pub fn form(value: &V) -> String {
    match &**value {
        Val::Nat(_) => "a nat".to_string(),
        Val::Pin { .. } => "a pin".to_string(),
        Val::Law { arity, .. } => format!("a law of arity {arity}"),
        Val::App(..) => format!("an application of {} argument(s)", spine(value).1.len()),
        Val::Hol => "a hole".to_string(),
    }
}
```

## What the tests pin

Reading the carried example and printing it back gives the text it came
from. The refusals point at the right byte. A value deeper than the bound
is refused rather than read. The figures' own tests hold the notation to
their pages; these pin the module on its own.

<a name="chunk-tests"></a><sub>[`src/notation.rs`](../../crates/x0k-plan/src/notation.rs) · `#tests`</sub>

```rust {#tests}
use super::*;

fn defs() -> Vec<(String, V)> {
    let add = parse("{2 'add' (0 <66> (0 (0 'Add' 1) 2))}", &[]).unwrap();
    vec![("add".to_string(), add)]
}

#[test]
fn the_carried_value_reads_and_prints_back() {
    let defs = defs();
    let value = parse("(add 21 21)", &defs).unwrap();
    assert_eq!(show(&value, &defs), "(add 21 21)");
    let (head, args) = spine(&value);
    assert_eq!(show(&head, &defs), "add");
    assert_eq!(args.len(), 2);
    assert_eq!(show(&parse("{2 'add' 7}", &[]).unwrap(), &[]), "{2 \"add\" 7}");
    assert_eq!(show_arg(&parse("'Add'", &[]).unwrap(), &[]), "'Add'");
}

#[test]
fn refusals_point_at_the_byte() {
    assert_eq!(parse("(add 1", &defs()).err(), Some(ParseError { at: 6, expected: "a value" }));
    assert_eq!(parse("(nope 1)", &[]).err(), Some(ParseError { at: 1, expected: "a defined name" }));
    assert_eq!(parse("7 8", &[]).err(), Some(ParseError { at: 2, expected: "the end of the value" }));
    let x = vec![("x".to_string(), parse("<1>", &[]).unwrap())];
    assert_eq!(parse("{x 'a' 1}", &x).err().map(|e| e.expected), Some("a nat arity"));
}

#[test]
fn a_value_deeper_than_the_bound_is_refused() {
    let deep = format!("{}7{}", "<".repeat(MAX_DEPTH + 2), ">".repeat(MAX_DEPTH + 2));
    assert_eq!(parse(&deep, &[]).err().map(|e| e.expected), Some("a shallower value"));
}
```

What the notation cannot say is sharing: a value is a graph, and printing
it as a tree writes a shared node once for each place it is reached. The
printer's budget bounds the cost of that, and a figure that wants to show
sharing draws it, as the evaluator figure does with ghost nodes.
