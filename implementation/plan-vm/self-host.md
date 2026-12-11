
# Running the gallowglass compiler

```turtle folio:document
implementation:plan-vm\/self-host a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Runs the Gallowglass compiler on this evaluator, source text in and Plan Assembler out, with no Python and no reaver in the path, and the cache that keeps a compile warm." ;
    x0k:concerns "plan", "gallowglass", "self-hosting", "compiler" ;
    x0k:cites implementation:plan-vm\/assembler,
        implementation:plan-vm\/jets ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    x0k:motivatedBy intent:6acf2228-48a2-48e6-a598-56219863ec30,
        intent:617bb61f-0b32-43ab-a85c-ad6535654a33,
        intent:03a1ca46-6c74-468e-bee4-9fd51481f443,
        intent:c6f89e23-2b36-4821-a4bd-b7321acf95bd,
        intent:43b2baef-d2bd-4fc2-85e0-c12f153d5b91 ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/selfhost.rs" .
```

`assembler.md` loads `Compiler.plan` into an environment. This chapter calls
it: source text in, emitted Plan Assembler text out, on our evaluator with no
Python and no reaver in the path.

## Bytes are a pair, and getting that wrong cost a day

A gallowglass "bytes" value is **not a nat**. It is
`MkPair(length, content)` — the constructor `(0 length content)` — where
`content` is the bytes read little-endian into an arbitrary-precision
integer and `length` is how many of them there are. `Compiler_read_all`
builds exactly that shape from stdin, and `Compiler_bytes_at` is
`byte_at(bytes_content(b), i)`.

The length is carried separately **because it cannot be recovered from the
content**: a nat has no leading zeros, so a source ending in a NUL byte, or
any content whose top byte is zero, would measure short. That is also why
`Compiler_nat_byte_len` exists as a *separate* helper operating on raw nats
— it is not the bytes length.

Passing the content nat alone is the mistake this chapter exists to stop
anyone repeating. It does not error. `bytes_content` extracts `0`, the lexer
correctly reports `TkEof` on what looks like empty input, the parser
correctly returns an empty program, and the compiler emits a well-formed
six-byte `"@boot\n"`. Every stage behaves correctly and the answer is
useless — which is exactly the shape that survives casual inspection
(D-017).

**The field order was settled by arithmetic, not by reading.** With the
fields swapped, `Compiler_bytes_at(b, 0)` returned `61` on a 317-byte file.
`317 & 0xFF == 61`. The accessor was indexing the *length* as though it were
content, which named the mistake precisely. With the order right,
`Compiler_bytes_length` returns `317` and `bytes_at(0)` returns `101` — the
fixture begins `external`.

<a name="chunk-selfhost-impl"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-impl` · assembles [compile-module](#chunk-compile-module) · [compile-cog](#chunk-compile-cog) · [link-tags](#chunk-link-tags)</sub>

```rust {#selfhost-impl}
//! @generated from corpora/x0k/implementation/plan-vm/self-host.md
//!
//! Calling `Compiler.main` on our evaluator.

use crate::assembler::{load_module, Env};
use crate::codec::decode_ctor;
use crate::eval::{
    apply, charge_memory, force, jet_mode, memory_spent, memory_unmetered, set_jet_mode, EvalError, JetMode,
    Segment,
};
use crate::signature::{Interface, Signature};
use crate::value::{app, nat_big, pin, str_nat, Val, V};
use num_bigint::BigUint;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod parsed;
#[cfg(test)]
#[path = "selfhost/module_gate_tests.rs"]
mod module_gate;
pub use parsed::{compile_parsed_in_set, parse_module, parse_module_with, Parsed, RecordTable, RecordType, Standing};

/// Encode source text as a gallowglass `bytes` value: `MkPair(len, content)`.
///
/// Takes `mk_pair` from the loaded module rather than building the
/// constructor here, so the shape follows the compiler that is actually
/// loaded instead of a constant this file believes about it.
pub fn encode_bytes(env: &Env, source: &str) -> Result<V, EvalError> {
    let mk_pair = env
        .get("Compiler_MkPair")
        .ok_or_else(|| EvalError::InvalidInput {
            context: "encode_bytes",
            detail: "Compiler_MkPair is not bound".into(),
        })?
        .clone();
    let with_len = apply(pin(mk_pair), nat_big(BigUint::from(source.len())))?;
    apply(with_len, nat_big(str_nat(source)))
}

/// Decode a `bytes` value back to text. Truncates to the carried length
/// rather than to the content's own byte count, because those differ
/// whenever the last byte is zero — the reason the length is carried at all.
pub fn decode_bytes(v: &V) -> Result<Vec<u8>, EvalError> {
    let forced = force(v.clone())?;
    let (tag, fields) = decode_ctor(&forced)?;
    if tag != BigUint::ZERO || fields.len() != 2 {
        return Err(EvalError::InvalidInput {
            context: "decode_bytes",
            detail: format!("expected MkPair(len, content), got ctor {tag} with {} fields", fields.len()),
        });
    }
    let len_v = force(fields[0].clone())?;
    let content_v = force(fields[1].clone())?;
    let (Val::Nat(len), Val::Nat(content)) = (&*len_v, &*content_v) else {
        return Err(EvalError::InvalidInput {
            context: "decode_bytes",
            detail: "bytes fields must be nats".into(),
        });
    };
    let want = usize::try_from(len).map_err(|_| EvalError::IntegerOutOfRange {
        context: "decode_bytes length",
        value: len.to_string(),
    })?;
    let mut bytes = content.to_bytes_le();
    bytes.resize(want, 0);
    Ok(bytes)
}

/// Compile one Gallowglass source to Plan Assembler text.
///
/// Note the module name is NOT a parameter: `Compiler_main` hardcodes the nat
/// `8243113893085146947`, which decodes to `Compiler`. The seed compiles that
/// module and no other, which is enough for the self-hosting gate and is a
/// real limit on using it as a general compiler.
pub fn compile(env: &Env, source: &str) -> Result<Vec<u8>, EvalError> {
    let main = env
        .get("Compiler_main")
        .ok_or_else(|| EvalError::InvalidInput {
            context: "compile",
            detail: "Compiler_main is not bound".into(),
        })?
        .clone();
    let out = apply(pin(main), encode_bytes(env, source)?)?;
    decode_bytes(&out)
}

<<compile-module>>

<<compile-cog>>

<<link-tags>>
```

## Compiling an ordinary module

`Compiler.main` is intentionally a fixed-point face, not the general compiler
contract. The underlying pipeline already accepts a module-name nat, however,
and native callers need that path when refreshing a cog pin. We call the same
lexer, parser, resolver, code generator, and emitter bindings as `main`, changing
only the module argument. Effect tags come from the parsed declaration list in
source order, which is the counter the compiler itself threads through
`cg_register_effs`; no source-text parser or second tag policy sits beside it.
The same walk emits the module's signature (`signature.md`): each `DEff`
declaration is one interface, its name and operations kept, its pin computed
from them. `op_tags` is the operation-name view of the same tags, the form
the wire and the pin manifests carry:

<a name="chunk-compile-module"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-module`</sub>

```rust {#compile-module}
#[derive(Debug)]
pub struct CompiledModule {
    pub assembler: Vec<u8>,
    pub op_tags: BTreeMap<String, u64>,
    /// The interfaces the module declares, beside its law.
    pub signature: Signature,
}

fn compiler_call(env: &Env, name: &'static str, args: impl IntoIterator<Item = V>) -> Result<V, EvalError> {
    let binding = env.get(name).ok_or_else(|| EvalError::InvalidInput {
        context: "self-host compiler",
        detail: format!("{name} is not bound"),
    })?;
    let mut value = pin(binding.clone());
    for arg in args {
        value = apply(value, arg)?;
    }
    Ok(value)
}

fn list_items(value: &V) -> Result<Vec<V>, EvalError> {
    let mut items = Vec::new();
    let mut rest = value.clone();
    loop {
        let forced = force(rest)?;
        let (tag, fields) = decode_ctor(&forced)?;
        match (u64::try_from(&tag).ok(), fields.as_slice()) {
            (Some(0), []) => return Ok(items),
            (Some(1), [head, tail]) => {
                items.push(head.clone());
                rest = tail.clone();
            }
            _ => {
                return Err(EvalError::InvalidInput {
                    context: "self-host compiler list",
                    detail: format!("expected Nil/Cons, got ctor {tag} with {} fields", fields.len()),
                })
            }
        }
    }
}

fn name_text(value: &V) -> Result<String, EvalError> {
    match &*force(value.clone())? {
        Val::Nat(name) => String::from_utf8(name.to_bytes_le()).map_err(|error| {
            EvalError::InvalidInput {
                context: "self-host compiler name",
                detail: error.to_string(),
            }
        }),
        other => Err(EvalError::InvalidInput {
            context: "self-host compiler name",
            detail: format!("expected Nat, got {other:?}"),
        }),
    }
}

/// The module's signature, from its `DEff` declarations in source order:
/// each block one interface, its namer when it writes one, and its
/// operations in the order the compiler tags them. A block with no
/// operations declares nothing a tag could name.
fn declared_signature(declarations: &V, module: &str) -> Result<Signature, EvalError> {
    let mut interfaces = Vec::new();
    for declaration in list_items(declarations)? {
        let forced = force(declaration)?;
        let (tag, fields) = decode_ctor(&forced)?;
        if tag == BigUint::from(5u32) {
            let [name, named] = fields.as_slice() else {
                return Err(EvalError::InvalidInput {
                    context: "self-host compiler effect",
                    detail: format!("DEff has {} fields, expected 2", fields.len()),
                });
            };
            let (namer, operations) = namer_and_ops(named)?;
            let ops = list_items(&operations)?.iter().map(name_text).collect::<Result<Vec<_>, _>>()?;
            if !ops.is_empty() {
                interfaces.push(Interface::declared(namer.as_deref().unwrap_or(module), &name_text(name)?, ops)?);
            }
        }
    }
    Ok(Signature { interfaces })
}

/// A `DEff`'s second field: `MkPair namer ops`, the namer 0 where the
/// block writes none, or, from a compiler before blocks could name their
/// namer, the operations alone.
fn namer_and_ops(named: &V) -> Result<(Option<String>, V), EvalError> {
    let forced = force(named.clone())?;
    let (tag, fields) = decode_ctor(&forced)?;
    match (u64::try_from(&tag).ok(), fields.as_slice()) {
        (Some(0), [namer, ops]) => {
            let namer = match &*force(namer.clone())? {
                Val::Nat(nat) if *nat == BigUint::from(0u32) => None,
                _ => Some(name_text(namer)?),
            };
            Ok((namer, ops.clone()))
        }
        _ => Ok((None, named.clone())),
    }
}

#[cfg(test)]
mod declared_signature_tests {
    use super::*;

    fn ctor_v(tag: u64, args: Vec<V>) -> V {
        args.into_iter().fold(nat_big(BigUint::from(tag)), app)
    }

    fn name_v(name: &str) -> V {
        nat_big(str_nat(name))
    }

    fn list_v(items: Vec<V>) -> V {
        items.into_iter().rev().fold(ctor_v(0, Vec::new()), |tail, head| ctor_v(1, vec![head, tail]))
    }

    #[test]
    fn a_block_names_its_namer_and_one_that_writes_none_or_comes_from_an_older_compiler_is_its_modules() {
        let read = || list_v(vec![name_v("read")]);
        let declarations = list_v(vec![
            ctor_v(5, vec![name_v("Fs"), ctor_v(0, vec![name_v("x0k"), read()])]),
            ctor_v(5, vec![name_v("Own"), ctor_v(0, vec![name_v(""), read()])]),
            ctor_v(5, vec![name_v("Older"), read()]),
        ]);
        let signature = declared_signature(&declarations, "Probe").expect("the declarations read");
        let read: Vec<(Option<&str>, &str, Vec<&str>)> = signature.interfaces.iter()
            .map(|interface| (interface.namer.as_deref(), interface.name.as_str(), interface.ops.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(read, [(Some("x0k"), "Fs", vec!["read"]), (Some("Probe"), "Own", vec!["read"]), (Some("Probe"), "Older", vec!["read"])],
            "a block that writes no namer is its module's own");
        let pins: Vec<&str> = signature.interfaces.iter().map(|interface| interface.pin.as_str()).collect();
        let lineage = |namer: &str, name: &str| crate::signature::interface_pin(namer, name, &["read"]).expect("pins");
        assert_eq!(pins, [lineage("x0k", "Fs"), lineage("Probe", "Own"), lineage("Probe", "Older")]);
        assert_ne!(lineage("x0k", "Fs"), lineage("Probe", "Fs"), "the namer is part of the pin");
        let back: Interface = serde_json::from_str(&serde_json::to_string(&signature.interfaces[0]).expect("writes")).expect("reads");
        assert_eq!(back, signature.interfaces[0], "a named interface reads back");
    }
}

/// Each operation's tag by its name, the later of two same-named
/// operations winning, as the compiler's own table does.
fn effect_op_tags(signature: &Signature) -> BTreeMap<String, u64> {
    signature.effects().map(|(tag, _, op)| (op.to_string(), tag)).collect()
}

/// Compile one source file under its actual module name and retain effect tags.
pub fn compile_module(env: &Env, source: &str, module: &str) -> Result<CompiledModule, EvalError> {
    compile_module_in_set(env, source, module, &[])
}

/// The modules of a set whose declarations can change this module's code:
/// the ones that declare a type. A module with no `type` has no
/// constructor anyone could match on, so it is neither parsed nor keyed.
pub fn uses_with_types<'a>(uses: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    uses.iter()
        .copied()
        .filter(|(_, source)| {
            source.lines().any(|line| {
                let line = line.trim_start();
                line == "type" || line.starts_with("type ")
            })
        })
        .collect()
}

/// Compile one module of a module set: `uses` is each module it `use`s, by
/// name and source.
///
/// A reference into another module needs only that module's name, so
/// divergence 8 compiles one module at a time and lets the loader link the
/// symbols. A *pattern* on another module's constructor needs more: its
/// tag and arity, which live in that module's `type` declaration. So the
/// used modules that declare a type are parsed here and handed to
/// `compile_program_in_set`, which enters their constructors in the table
/// its matches read — and emits nothing of theirs
/// (`third-party/gallowglass/FORK.md`, divergence 17). With no such module
/// this is the plain compile, and so is a seed older than divergence 17,
/// which binds no `compile_program_in_set`: it compiles as it always did.
pub fn compile_module_in_set(
    env: &Env,
    source: &str,
    module: &str,
    uses: &[(&str, &str)],
) -> Result<CompiledModule, EvalError> {
    let parsed = parse_module(env, source)?;
    let typed = uses_with_types(uses)
        .into_iter()
        .map(|(name, used)| Ok((name, parse_module(env, used)?)))
        .collect::<Result<Vec<_>, EvalError>>()?;
    let typed: Vec<(&str, &Parsed)> = typed.iter().map(|(name, used)| (*name, used)).collect();
    compile_parsed_in_set(env, source, &parsed, module, &typed)
}

/// The marker a refused compile leaves in its output.
const COMPILE_ERROR_MARKER: &str = "__glserr__";

/// Fail a compile the compiler already decided was bad, and say where.
///
/// The self-hosted compiler cannot raise: it is a function from bytes to
/// bytes, and every intermediate is a value with nowhere to put an error.
/// So it writes the refusal into the output — a name it could not resolve,
/// and a production the parser could not complete, both become a reference
/// under `__glserr__`, which no module binds. Two layers then refuse it.
/// The loader would, with `unbound symbol` and a mangled name; this scan
/// gets there first and says which name, or which byte, or which
/// production, or which construct the compiler does not implement
/// (`__glserr__.unsupported.<construct>`), or which bracket does not
/// balance (`__glserr__.bracket.<close|open>`), or which `let` reads a pure
/// entry's computation as a value (`__glserr__.pure_let.<binding>.<entry>`),
/// or which function a record update or a constructor match reads as a
/// record (`__glserr__.update_fn.<name>`), and at which line and column
/// (`locate_refusal`). See `third-party/gallowglass/FORK.md`, divergences 8,
/// 25, 35, 36, 37 and 43.
fn refuse_marked(env: &Env, source: &str, assembler: &[u8]) -> Result<(), EvalError> {
    // The marker has to START a symbol to be a refusal. `Compiler.gls`
    // itself binds `nn___glserr__` — the constant this machinery is built
    // from — and that emits `(#bind Compiler_nn___glserr__ …)`, where the
    // marker sits mid-symbol after a `_`. A reference is always at a symbol
    // boundary, so the byte before it decides.
    let Some(at) = assembler
        .windows(COMPILE_ERROR_MARKER.len())
        .enumerate()
        .filter(|(i, w)| {
            *w == COMPILE_ERROR_MARKER.as_bytes()
                && (*i == 0 || {
                    let b = assembler[i - 1];
                    !(b.is_ascii_alphanumeric() || b == b'_')
                })
        })
        .map(|(i, _)| i)
        .next()
    else {
        return Ok(());
    };
    // Bytes, not chars: the byte a lexer refused can be half a UTF-8
    // sequence, and a lossy decode of the whole text would hide which one.
    let rest = &assembler[at + COMPILE_ERROR_MARKER.len()..];
    let symbol: Vec<u8> = rest
        .iter()
        .copied()
        .take_while(|b| !b.is_ascii_whitespace() && *b != b'(' && *b != b')')
        .collect();
    let what = symbol.strip_prefix(b"_".as_slice()).unwrap_or(&symbol);
    let (detail, offset) = if let Some(name) = what.strip_prefix(b"unbound_".as_slice()) {
        (
            format!("unbound name `{}`", String::from_utf8_lossy(name)),
            first_reference(source, name),
        )
    } else if let Some(name) = what.strip_prefix(b"duplicate_".as_slice()) {
        let found = definitions(source, name);
        let (first, offset) = match found.as_slice() {
            [first, second, ..] => {
                let (line, column) = line_and_column(source, *first);
                (format!(", first at line {line}, column {column}"), Some(*second))
            }
            _ => (String::new(), found.first().copied()),
        };
        (
            format!("`{}` is defined twice{first}", String::from_utf8_lossy(name)),
            offset,
        )
    } else if let Some(name) = what.strip_prefix(b"ambiguous_".as_slice()) {
        (
            format!(
                "ambiguous name `{}`: two `use` declarations claim it, so neither \
                 does — qualify it",
                String::from_utf8_lossy(name)
            ),
            first_reference(source, name),
        )
    } else if let Some(name) = what.strip_prefix(b"update_fn_".as_slice()) {
        let function = String::from_utf8_lossy(name);
        (
            format!(
                "`{function}` is a function, and `{function} {{ … }}` reads it as a record \
                 to update (or a `match` on it does) — to pass it a record, write \
                 `{function} ({{ … }})`"
            ),
            update_offset(source, name).or_else(|| first_reference(source, name)),
        )
    } else if let Some((binding, entry)) =
        what.strip_prefix(b"pure_let_".as_slice()).and_then(pure_let_names)
    {
        (
            format!(
                "`let {binding} = {entry} …` binds the computation the pure entry \
                 `{entry}` returns, not its value, and reads `{binding}` as a value — \
                 bind it with `{binding} ← {entry} …`"
            ),
            pure_let_offset(source, &binding, &entry),
        )
    } else {
        // A parser, bracket or unsupported-construct refusal names how many
        // tokens were left where it was decided, as the symbol's last
        // segment.
        let (what, left) = split_tokens_left(what);
        let offset = left.and_then(|left| token_offset(env, source, left));
        // A bracket refusal is decided at the bracket itself, so the source
        // at its offset says which one.
        let bracket = || {
            offset
                .and_then(|offset| source.get(offset..))
                .and_then(|text| text.chars().next())
                .map_or_else(|| "a bracket".to_string(), |c| format!("`{c}`"))
        };
        let detail = if let Some(feature) = what.strip_prefix(b"unsupported_".as_slice()) {
            format!(
                "the self-hosted compiler does not implement a {}",
                String::from_utf8_lossy(feature).replace('_', " ")
            )
        } else if what == b"bracket_close".as_slice() {
            format!("{} closes no bracket that is open here", bracket())
        } else if what == b"bracket_open".as_slice() {
            format!("{} is never closed", bracket())
        } else if let Some(bytes) = what.strip_prefix(b"parse_lex_".as_slice()) {
            let shown: Vec<String> = bytes
                .iter()
                .map(|b| {
                    if b.is_ascii_graphic() {
                        format!("`{}`", *b as char)
                    } else {
                        format!("0x{b:02x}")
                    }
                })
                .collect();
            format!("the lexer has no rule for {}", shown.join(" "))
        } else {
            let production = what.strip_prefix(b"parse_".as_slice()).unwrap_or(what);
            format!(
                "the `{}` production could not consume its next token",
                String::from_utf8_lossy(production)
            )
        };
        (detail, offset)
    };
    let detail = match offset {
        Some(offset) => {
            let (line, column) = line_and_column(source, offset);
            format!("line {line}, column {column}: {detail}")
        }
        None => detail,
    };
    Err(EvalError::InvalidInput {
        context: "self-host compiler",
        detail,
    })
}

/// A refusal symbol's trailing `_<digits>` — the count of tokens left
/// where the parser failed (`perr_at` in `Compiler.gls`) — split off.
/// No production or construct name ends in a digit segment, so a symbol
/// without one is a refusal from a seed that does not locate.
fn split_tokens_left(what: &[u8]) -> (&[u8], Option<usize>) {
    let Some(cut) = what.iter().rposition(|b| *b == b'_') else {
        return (what, None);
    };
    let digits = &what[cut + 1..];
    if cut == 0 || digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return (what, None);
    }
    match std::str::from_utf8(digits).ok().and_then(|text| text.parse().ok()) {
        Some(left) => (&what[..cut], Some(left)),
        None => (what, None),
    }
}

/// The binding and the entry a `pure_let` refusal names. The symbol is
/// `<bytes in the binding>_<binding>_<entry>` (the compiler's dots written
/// `_`), so the count splits a binding that has `_` in it from the entry.
fn pure_let_names(what: &[u8]) -> Option<(String, String)> {
    let cut = what.iter().position(|b| *b == b'_')?;
    let length: usize = std::str::from_utf8(&what[..cut]).ok()?.parse().ok()?;
    let rest = &what[cut + 1..];
    let binding = rest.get(..length)?;
    let entry = rest.get(length..)?.strip_prefix(b"_".as_slice())?;
    Some((
        String::from_utf8_lossy(binding).into_owned(),
        String::from_utf8_lossy(entry).into_owned(),
    ))
}

/// Where `let <binding> = <entry>` is written. Codegen keeps no positions,
/// and the binding is a local whose name can be anywhere, so this finds the
/// `let` that binds it and whose right side starts with the entry: a word
/// `let`, the binding, anything up to the `=` (an annotation), and the
/// entry as a whole word.
fn pure_let_offset(source: &str, binding: &str, entry: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let skip_space = |mut at: usize| {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        at
    };
    let word_at = |at: usize, name: &str| {
        bytes[at..].starts_with(name.as_bytes())
            && bytes.get(at + name.len()).is_none_or(|b| !word(*b))
    };
    (0..bytes.len()).find(|&at| {
        if (at > 0 && word(bytes[at - 1])) || !word_at(at, "let") {
            return false;
        }
        let name = skip_space(at + 3);
        if !word_at(name, binding) {
            return false;
        }
        let Some(equals) = bytes[name..].iter().position(|b| *b == b'=') else {
            return false;
        };
        word_at(skip_space(name + equals + 1), entry)
    })
}

/// Where `<function> {` is written: the record update an `update_fn`
/// refusal names. Codegen keeps no positions, so this finds the name as a
/// whole word with only spaces between it and a brace; `match f {` is found
/// the same way. `None` when no such place exists.
fn update_offset(source: &str, function: &[u8]) -> Option<usize> {
    let bytes = source.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    (0..bytes.len()).find(|&at| {
        if (at > 0 && word(bytes[at - 1])) || !bytes[at..].starts_with(function) {
            return false;
        }
        let mut next = at + function.len();
        if bytes.get(next).is_some_and(|b| word(*b)) {
            return false;
        }
        while bytes.get(next).is_some_and(|b| *b == b' ' || *b == b'\t') {
            next += 1;
        }
        bytes.get(next) == Some(&b'{')
    })
}

/// The byte offset of the token a refusal was decided at, `left` tokens
/// from the end of the stream: `Compiler_lex_positions` lexes the source
/// again (only after a refusal) and answers each token's start offset, one
/// per token of `Compiler_lex`, so the token is the one at index
/// `count - left`. `None` when the seed binds no `lex_positions`.
fn token_offset(env: &Env, source: &str, left: usize) -> Option<usize> {
    env.get("Compiler_lex_positions")?;
    let positions = compiler_call(
        env,
        "Compiler_lex_positions",
        [encode_bytes(env, source).ok()?, nat_big(BigUint::ZERO), nat_big(BigUint::from(1u32)), nat_big(BigUint::from(1u32))],
    )
    .ok()?;
    let positions = list_items(&positions).ok()?;
    let at = positions.len().checked_sub(left)?;
    match &*force(positions.get(at)?.clone()).ok()? {
        Val::Nat(offset) => usize::try_from(offset).ok(),
        _ => None,
    }
}

/// Where an unresolved name is first referenced: the first identifier
/// (qualified names whole, comments, text literals and `use` lines
/// skipped) whose emitted spelling — dots as `_` — is `name`. The
/// resolver keeps no positions, so this is the source's first mention,
/// which for a name nothing binds is a reference.
fn first_reference(source: &str, name: &[u8]) -> Option<usize> {
    let bytes = source.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut at = 0;
    while at < bytes.len() {
        let b = bytes[at];
        let line_start = at == 0 || bytes[at - 1] == b'\n';
        if line_start && bytes[at..].starts_with(b"use ") {
            at = bytes[at..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |n| at + n + 1);
        } else if bytes[at..].starts_with(b"--") {
            at = bytes[at..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |n| at + n);
        } else if b == b'"' {
            at += 1;
            while at < bytes.len() && bytes[at] != b'"' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at += 1;
        } else if (b.is_ascii_alphabetic() || b == b'_') && (at == 0 || !word(bytes[at - 1])) {
            let start = at;
            let mut spelled = Vec::new();
            loop {
                while at < bytes.len() && word(bytes[at]) {
                    spelled.push(bytes[at]);
                    at += 1;
                }
                if at + 1 < bytes.len() && bytes[at] == b'.' && word(bytes[at + 1]) {
                    spelled.push(b'_');
                    at += 1;
                } else {
                    break;
                }
            }
            if spelled == name {
                return Some(start);
            }
        } else {
            at += 1;
        }
    }
    None
}

/// Where a module defines `name` at its top level, in source order: each
/// `let name` that starts a line, each constructor a `type` declaration
/// lists after a `|`, and a record type's own name, which is its
/// constructor's. Codegen keeps no positions, so a duplicate's refusal
/// finds both definitions here.
fn definitions(source: &str, name: &[u8]) -> Vec<usize> {
    let bytes = source.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let named = |at: usize| {
        bytes[at..].starts_with(name) && bytes.get(at + name.len()).is_none_or(|b| !word(*b))
    };
    let skip_space = |mut at: usize, end: usize| {
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        at
    };
    let mut found = Vec::new();
    // The type declaration being read: its name's offset when that is
    // `name`, and whether its `=` has been passed.
    let mut in_type: Option<(Option<usize>, bool)> = None;
    let mut line = 0;
    while line < bytes.len() {
        let end = bytes[line..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |n| line + n);
        let code_end = bytes[line..end].windows(2).position(|w| w == b"--").map_or(end, |n| line + n);
        let first = bytes.get(line).copied().unwrap_or(b'\n');
        if !first.is_ascii_whitespace() && first != b'|' && code_end > line {
            in_type = None;
            if bytes[line..].starts_with(b"let ") {
                let at = skip_space(line + 4, code_end);
                if named(at) {
                    found.push(at);
                }
            } else if bytes[line..].starts_with(b"type ") {
                let at = skip_space(line + 5, code_end);
                in_type = Some((named(at).then_some(at), false));
            }
        }
        if let Some((record, past_equals)) = in_type.as_mut() {
            for at in line..code_end {
                if bytes[at] == b'=' && !*past_equals {
                    *past_equals = true;
                    let next = skip_space(at + 1, code_end);
                    if let (Some(record), true) = (*record, bytes.get(next) == Some(&b'{')) {
                        found.push(record);
                    }
                } else if bytes[at] == b'|' {
                    let next = skip_space(at + 1, code_end);
                    if next < code_end && named(next) {
                        found.push(next);
                    }
                }
            }
        }
        line = end + 1;
    }
    found.sort_unstable();
    found
}

/// The 1-based line and column of a byte offset, counted the way the
/// bootstrap lexer counts them: a column per character, a line per `\n`.
fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let before = &source.as_bytes()[..offset.min(source.len())];
    let line = 1 + before.iter().filter(|b| **b == b'\n').count();
    let line_start = before.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
    let column = 1 + String::from_utf8_lossy(&before[line_start..]).chars().count();
    (line, column)
}
```

A compile can start from declarations already parsed. Parsing is about
half of a small module's compile, and a caller that compiles many modules
against the same used ones (the REPL's forms against the types and
external items earlier forms declared,
`x0k:implementation/platform/repl-compile`) would otherwise parse those
again for every one. `parse_module` gives the declaration list as a
`Parsed`; `compile_parsed_in_set` compiles a source from its `Parsed`,
handed the used modules' types as `Parsed` too; `Parsed::standing` says
what a module declares for others, its `type` declarations alone as the
list a later compile is handed, the constructors they bind and its
external items; and `Parsed::using` adds a `use … unqualified { … }` to a
list already parsed, for a caller that learns which names to import from
the parse itself. `compile_module_in_set` is the two steps for a caller with
only sources, and compiles exactly what it compiled before.

Record syntax is read during the parse, not the compile. The parser
rewrites `{ x = 1, y = 2 }`, a record pattern and a record update into the
record type's constructor, and finds that type by the fields written in a
record table, each record type's name and its field names, which
`collect_record_types` builds from the source's own tokens before the parse.
A record type another module declared is not in that table, so its record
syntax fails to parse even when its constructor is used. So the table is
kept: `Standing::records` holds the table of a module that declares a
type, and `parse_module_with` parses a source whose table also holds
record types others declared, after its own, so a record type the source
declares wins over another with the same fields. Nothing of the other
module is parsed again: its entries are values the earlier parse made.
The seed needs no change, since `parse_program` already takes the table.

The table is a value the parser walks only when it meets record syntax,
and walking it scans the source's tokens: on arca that is about 0.3 ms of
a 6 ms one-line compile, and more for a longer source. So nothing here
walks it unasked. A source parsed with no other record types is handed its
own table unwalked, exactly as before, and `RecordTable::read` walks a
kept one only when a caller whose source may write record syntax asks.
They live in a module of their own, `selfhost/parsed.rs`, beside the
helpers above, which it reads as its parent's; the answerer reads it with
`selfhost.rs` (“One cache, wherever we compile”), since a compile now runs
through it.

<a name="chunk-compile-parsed"></a><sub>[`src/selfhost/parsed.rs`](../../crates/x0k-plan/src/selfhost/parsed.rs) · `#compile-parsed`</sub>

```rust {#compile-parsed file="src/selfhost/parsed.rs"}
//! @generated from corpora/x0k/implementation/plan-vm/self-host.md
//!
//! A compile from declarations already parsed: the parsed list, what a
//! module declares for the others of its set, and the compile itself.

use super::{
    compiler_call, declared_signature, effect_op_tags, encode_bytes, decode_bytes, list_items, name_text,
    refuse_marked, CompiledModule,
};
use crate::assembler::Env;
use crate::codec::decode_ctor;
use crate::eval::{force, EvalError};
use crate::value::{nat_big, str_nat, V};
use num_bigint::BigUint;

/// A source's declaration list, parsed once: what a compile of that source
/// starts from, and what a module that uses it reads its types from.
#[derive(Clone, Debug)]
pub struct Parsed {
    declarations: V,
    /// The source's own record table, unwalked.
    own: V,
}

/// A source's own record table, as `collect_record_types` left it: the
/// parser walks it only for record syntax, and walking it costs a scan of
/// the source's tokens, so nothing here walks it until `read` is asked.
#[derive(Clone, Debug)]
pub struct RecordTable {
    table: V,
}

impl RecordTable {
    /// Its entries: the record types the source declares.
    pub fn read(&self) -> Result<Vec<RecordType>, EvalError> {
        list_items(&self.table)?.into_iter().map(RecordType::read).collect()
    }
}

/// A record type as the parser's record table holds it: what record
/// syntax that names its fields builds and matches.
#[derive(Clone, Debug)]
pub struct RecordType {
    /// The type's name, which is its one constructor's.
    pub name: String,
    /// Its field names, in declaration order.
    pub fields: Vec<String>,
    /// The table's entry, `MkPair name fields`.
    entry: V,
}

impl RecordType {
    fn read(entry: V) -> Result<RecordType, EvalError> {
        let (_, fields) = decode_ctor(&force(entry.clone())?)?;
        let [name, names] = fields.as_slice() else {
            return Err(EvalError::InvalidInput {
                context: "self-host compiler record table",
                detail: format!("an entry has {} fields, expected 2", fields.len()),
            });
        };
        let fields = list_items(names)?.iter().map(name_text).collect::<Result<_, _>>()?;
        Ok(RecordType { name: name_text(name)?, fields, entry })
    }
}

/// The declaration list of one source: lex, record types, parse.
pub fn parse_module(env: &Env, source: &str) -> Result<Parsed, EvalError> {
    parse_module_with(env, source, &[])
}

/// The declaration list of one source whose record syntax may also name
/// `others`, record types other modules declared: its record table holds
/// its own record types and then those, so its own win. With no others the
/// table is the source's own, unwalked, exactly as `parse_module` hands it.
pub fn parse_module_with(env: &Env, source: &str, others: &[&RecordType]) -> Result<Parsed, EvalError> {
    let tokens = compiler_call(
        env,
        "Compiler_lex",
        [encode_bytes(env, source)?, nat_big(BigUint::ZERO), nat_big(BigUint::from(1u32)), nat_big(BigUint::from(1u32))],
    )?;
    let own = compiler_call(env, "Compiler_collect_record_types", [tokens.clone()])?;
    let table = if others.is_empty() {
        own.clone()
    } else {
        let mut entries = list_items(&own)?;
        entries.extend(others.iter().map(|record| record.entry.clone()));
        compiler_list(env, entries)?
    };
    let declarations = compiler_call(env, "Compiler_parse_program", [table, tokens])?;
    Ok(Parsed { declarations, own })
}

/// What a module declares that another module of its set can use: its
/// `type` declarations, the constructors they bind, and its external items.
#[derive(Clone, Debug)]
pub struct Standing {
    /// The module's `type` declarations alone, as a declaration list: what
    /// a compile that matches on their constructors is handed. `None` when
    /// it declares no type.
    pub types: Option<Parsed>,
    /// Each constructor, in source order.
    pub constructors: Vec<String>,
    /// Each external item: its block's module (`Reaver.BPLAN`) and its name.
    pub externals: Vec<(String, String)>,
    /// Its record table, when it declares a type: what another module's
    /// record syntax needs (`parse_module_with`), read only by a caller
    /// whose source may write some.
    pub records: Option<RecordTable>,
}

impl Parsed {
    /// The two values a parse is, for a cache to keep: the declaration list
    /// and the record table.
    pub fn parts(&self) -> (&V, &V) {
        (&self.declarations, &self.own)
    }

    /// A parse from the two values [`Parsed::parts`] gave.
    pub fn from_parts(declarations: V, own: V) -> Parsed {
        Parsed { declarations, own }
    }

    /// The types and external items these declarations make: `DType` and
    /// `DExt`, the declaration list's second and third constructors.
    pub fn standing(&self, env: &Env) -> Result<Standing, EvalError> {
        let malformed = |what: &str, fields: usize| EvalError::InvalidInput {
            context: "self-host compiler declaration",
            detail: format!("{what} has {fields} fields, expected 2"),
        };
        let mut types = Vec::new();
        let mut constructors = Vec::new();
        let mut externals = Vec::new();
        for declaration in list_items(&self.declarations)? {
            let (tag, fields) = decode_ctor(&force(declaration.clone())?)?;
            match u64::try_from(&tag).ok() {
                Some(1) => {
                    let [_, definitions] = fields.as_slice() else { return Err(malformed("DType", fields.len())) };
                    for definition in list_items(definitions)? {
                        let (_, fields) = decode_ctor(&force(definition)?)?;
                        let [name, _] = fields.as_slice() else { return Err(malformed("MkConDef", fields.len())) };
                        constructors.push(name_text(name)?);
                    }
                    types.push(declaration);
                }
                Some(2) => {
                    let [module, items] = fields.as_slice() else { return Err(malformed("DExt", fields.len())) };
                    let module = name_text(module)?;
                    for item in list_items(items)? {
                        externals.push((module.clone(), name_text(&item)?));
                    }
                }
                _ => {}
            }
        }
        if types.is_empty() {
            return Ok(Standing { types: None, constructors, externals, records: None });
        }
        let types = Some(Parsed { declarations: compiler_list(env, types)?, own: self.own.clone() });
        Ok(Standing { types, constructors, externals, records: Some(RecordTable { table: self.own.clone() }) })
    }

    /// These declarations, then `use module unqualified { names }`: the
    /// list's seventh constructor, `DUse`, built as the parser builds it,
    /// so a caller that knows the names only after the parse need not
    /// parse again.
    pub fn using(&self, env: &Env, module: &str, names: &[&str]) -> Result<Parsed, EvalError> {
        let names = compiler_list(env, names.iter().map(|name| nat_big(str_nat(name))).collect())?;
        let mut declarations = list_items(&self.declarations)?;
        declarations.push(compiler_call(env, "Compiler_DUse", [nat_big(str_nat(module)), names])?);
        Ok(Parsed { declarations: compiler_list(env, declarations)?, own: self.own.clone() })
    }
}

/// `items` as the compiler's own list, built with its constructors.
fn compiler_list(env: &Env, items: Vec<V>) -> Result<V, EvalError> {
    let nil = env.get("Compiler_Nil").ok_or_else(|| EvalError::InvalidInput {
        context: "self-host compiler",
        detail: "Compiler_Nil is not bound".into(),
    })?;
    items.into_iter().rev().try_fold(nil.clone(), |rest, item| compiler_call(env, "Compiler_Cons", [item, rest]))
}

/// Compile `source`, already parsed as `parsed`, as one module of a set:
/// `typed` is each module it uses that declares a type, by name and
/// declarations already parsed (`Standing::types`). A caller that compiles
/// many modules against the same used ones parses those once, and each
/// compile pays only for its own source.
pub fn compile_parsed_in_set(
    env: &Env,
    source: &str,
    parsed: &Parsed,
    module: &str,
    typed: &[(&str, &Parsed)],
) -> Result<CompiledModule, EvalError> {
    let declarations = parsed.declarations.clone();
    let signature = declared_signature(&declarations, module)?;
    let op_tags = effect_op_tags(&signature);
    let module_name = nat_big(str_nat(module));
    let resolved = compiler_call(
        env,
        "Compiler_resolve_program",
        [declarations, module_name.clone()],
    )?;
    let compiled = if typed.is_empty() || env.get("Compiler_compile_program_in_set").is_none() {
        compiler_call(env, "Compiler_compile_program", [resolved, module_name])?
    } else {
        let foreign = typed
            .iter()
            .map(|(name, used)| {
                compiler_call(env, "Compiler_MkPair", [nat_big(str_nat(name)), used.declarations.clone()])
            })
            .collect::<Result<Vec<_>, EvalError>>()?;
        compiler_call(
            env,
            "Compiler_compile_program_in_set",
            [compiler_list(env, foreign)?, resolved, module_name],
        )?
    };
    let emitted = compiler_call(env, "Compiler_emit_program", [compiled])?;
    let assembler = decode_bytes(&emitted)?;
    refuse_marked(env, source, &assembler)?;
    Ok(CompiledModule { assembler, op_tags, signature })
}
```

## The checkout a compile reads from

Everything a compile reads that is not its own input lives in the checkout
this crate sits in: the compiler seed and the prelude under
`third-party/gallowglass/`, and the corpus modules beside them. The crate
sits in one of two homes. In x0k it is
`substrate/crates/platform/x0k-plan`; in the published repository
(`x0k:publication/x0k-plan-vm`) it is `crates/x0k-plan`, with the fork
carried at the same `third-party/gallowglass` path. So the checkout is the
ancestor of the crate's directory from which the crate is at one of those
two paths, and nothing looser: an ancestor that merely holds a Gallowglass
tree is not this crate's checkout, and its compiler must not answer for
ours.

The checkout is found at run time, never compiled in. A path read through
`env!("CARGO_MANIFEST_DIR")` would make the crate's compiled bytes differ in
every checkout, so no build cache could share it between lanes, and a binary
would reach the checkout it was built in even when it runs from another.
The search starts from where the process is: `CARGO_MANIFEST_DIR` in the
environment, which cargo sets when it runs a test, a build script or a
binary; then the running executable, built into `<checkout>/target/…`; then
the working directory. Each is walked up to the first ancestor that holds
this crate at one of its homes. When none does, the working directory stands
in, so whatever reads under it says which file is missing.

<a name="chunk-source-root"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#source-root`</sub>

```rust {#source-root}
/// Where this crate sits in a checkout: in x0k, and in the published
/// repository.
pub const CRATE_HOMES: [&str; 2] = ["substrate/crates/platform/x0k-plan", "crates/x0k-plan"];

/// The checkout this process works in: the first ancestor of cargo's
/// run-time `CARGO_MANIFEST_DIR`, the running executable or the working
/// directory that holds this crate at one of [`CRATE_HOMES`]. The working
/// directory when none does.
pub fn source_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    let starts = [
        std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from),
        std::env::current_exe().ok(),
        Some(cwd.clone()),
    ];
    starts
        .into_iter()
        .flatten()
        .find_map(|start| start.ancestors().find(|dir| holds_this_crate(dir)).map(Path::to_path_buf))
        .unwrap_or(cwd)
}

/// Whether `dir` is a checkout with this crate at one of its homes.
fn holds_this_crate(dir: &Path) -> bool {
    CRATE_HOMES.iter().any(|home| dir.join(home).join("Cargo.toml").is_file())
}
```

## A module and the modules it uses

A module compiles on its own, and a module that `use`s another emits a symbol
for each binding it takes from it; the loader links the symbols when the texts
are loaded together. So whoever loads a module needs its **closure**: every
module it uses, found on disk, each placed after the modules it uses in turn.
`tools/gls` (through `gls_backend`) builds a closure from the files it is
handed, and a host compiling a cog that uses `Core.Read` builds one from the
cog's source; both take it from here.

A `use` is read off the source the way the language writes it: `use` opening a
line at column 0, then a dotted module path. The compiler is a PLAN value with
no AST to hand back, so there is nothing better to ask. `external mod` opens
with a different keyword and is deliberately not matched — `Core.PLAN`,
`Reaver.BPLAN` and `Core.Text.Prim` come from the loader, not from a file.

A module is looked for under the `X0K_GLS_MODULE_PATH` roots, then the tracked
prelude in `third-party/gallowglass/prelude/src`, then the corpus modules in
`substrate/crates/platform/gls`; a module found in a file is looked for beside
that file first. `Core.Text` under a root is `Core/Text.gls`, and
`Demo.PreludeImport` is `demo/prelude-import.gls`, so both spellings are tried,
the module's own first.

This list of roots is the only one: every host that resolves a Gallowglass
module by name reads it here, through `find_module` or `module_closure`:
the REPL and x0k-run through the cog edge, a cell's cog, and the tools. A
host with no checkout of its own to name asks under `module_checkout()`:
the one `C0K_DEV_ROOT` names, else the one [`source_root`](#source-root)
finds at run time, so a binary started by hand from a checkout, or built
into one, x0k-run among them, finds that checkout. Each root carries a label, `path`, `prelude` or `gls`, and a
host names a module it found as the label and the module's name,
`prelude/Core.Nat` or `gls/Core.Read`.

The order matters because `load_module` binds symbols in the order the texts
are concatenated: a module discovered here lands BEFORE the module that named
it. Ties keep the given order, so a set already written dependencies-first is
emitted in exactly that order. The sort is Kahn's algorithm, quadratic on
purpose — a set is a handful of files — and two entries bearing one name are
refused by name rather than desynchronizing its counts (debug underflow,
release false cycle; found 2026-09-02).

<a name="chunk-module-closure"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#module-closure`</sub>

```rust {#module-closure}
/// One module of a set: its name, where it was read, its text, and the
/// modules it `use`s.
#[derive(Debug)]
pub struct GlsModule {
    pub name: String,
    pub path: PathBuf,
    pub source: String,
    pub deps: Vec<String>,
}

fn set_error(detail: String) -> EvalError {
    EvalError::InvalidInput { context: "GLS module set", detail }
}

/// The module paths a source `use`s, in the order it names them.
pub fn scan_use_deps(source: &str) -> Vec<String> {
    let mut deps = Vec::new();
    for line in source.lines() {
        let Some(rest) = line.strip_prefix("use ") else {
            continue;
        };
        let module: String = rest
            .trim_start()
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '.' || *ch == '_')
            .collect();
        if !module.is_empty() && !deps.contains(&module) {
            deps.push(module);
        }
    }
    deps
}

/// Where a `use`d module is looked for under checkout `repo`, in order,
/// each root with its label.
pub fn module_roots(repo: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut roots: Vec<(&'static str, PathBuf)> = std::env::var("X0K_GLS_MODULE_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(|entry| ("path", PathBuf::from(entry)))
        .collect();
    roots.push(("prelude", repo.join("third-party/gallowglass/prelude/src")));
    roots.push(("gls", repo.join("substrate/crates/platform/gls")));
    roots
}

/// Where a `use`d module is looked for under checkout `repo`, in order.
pub fn module_search_roots(repo: &Path) -> Vec<PathBuf> {
    module_roots(repo).into_iter().map(|(_, root)| root).collect()
}

/// The module `module` under checkout `repo`: the label of the first root
/// that has it, and its file.
pub fn find_module(module: &str, repo: &Path) -> Option<(&'static str, PathBuf)> {
    module_roots(repo).into_iter()
        .find_map(|(label, root)| resolve_module(module, &[root]).map(|path| (label, path)))
}

/// The checkout a host with none of its own to name finds modules under:
/// the one `C0K_DEV_ROOT` names, else the one [`source_root`] finds, when it
/// holds this crate.
pub fn module_checkout() -> Option<PathBuf> {
    std::env::var_os("C0K_DEV_ROOT").map(PathBuf::from)
        .filter(|root| root.is_dir())
        .or_else(|| Some(source_root()).filter(|root| root.join(CRATE_HOMES[0]).is_dir()))
}

/// `PreludeImport` → `prelude-import`: a CamelCase module segment as the
/// kebab path segment it was named from.
pub fn kebab(segment: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for ch in segment.chars() {
        if ch.is_uppercase() || parts.is_empty() {
            parts.push(String::new());
        }
        parts
            .last_mut()
            .expect("a part exists")
            .extend(ch.to_lowercase());
    }
    parts.retain(|part| !part.is_empty());
    if parts.is_empty() {
        segment.to_lowercase()
    } else {
        parts.join("-")
    }
}

/// The file a module name resolves to under the first root that has it.
pub fn resolve_module(module: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let segments: Vec<&str> = module.split('.').collect();
    let mut relatives: Vec<PathBuf> = Vec::new();
    for spelling in [
        segments.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        segments.iter().map(|s| kebab(s)).collect::<Vec<_>>(),
    ] {
        let mut rel = PathBuf::new();
        for (index, segment) in spelling.iter().enumerate() {
            if index + 1 == spelling.len() {
                rel.push(format!("{segment}.gls"));
            } else {
                rel.push(segment);
            }
        }
        if !relatives.contains(&rel) {
            relatives.push(rel);
        }
    }
    for root in roots {
        for rel in &relatives {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// `modules`, closed over their `use` declarations against `roots` and
/// sorted so each lands after the modules it uses.
pub fn close_module_set(
    mut modules: Vec<GlsModule>,
    roots: &[PathBuf],
) -> Result<Vec<GlsModule>, EvalError> {
    let mut frontier = 0;
    while frontier < modules.len() {
        let deps = modules[frontier].deps.clone();
        let owner = modules[frontier].name.clone();
        let mut search: Vec<PathBuf> = modules[frontier].path.parent()
            .filter(|here| !here.as_os_str().is_empty())
            .map(|here| vec![here.to_path_buf()])
            .unwrap_or_default();
        search.extend(roots.iter().cloned());
        for dep in deps {
            if modules.iter().any(|module| module.name == dep) {
                continue;
            }
            let Some(path) = resolve_module(&dep, &search) else {
                let searched: Vec<String> =
                    search.iter().map(|root| format!("    {}", root.display())).collect();
                return Err(set_error(format!(
                    "module `{owner}` uses unknown module `{dep}`; searched \
                     under:\n{}\n  pass it as a --spec, add its root to \
                     X0K_GLS_MODULE_PATH, or declare it `external mod`.",
                    searched.join("\n")
                )));
            };
            let source = std::fs::read_to_string(&path)
                .map_err(|error| set_error(format!("read {}: {error}", path.display())))?;
            let deps = scan_use_deps(&source);
            modules.push(GlsModule { name: dep, path, source, deps });
        }
        frontier += 1;
    }
    topo_sort(modules)
}

/// Kahn's algorithm, lowest surviving index first.
pub fn topo_sort(modules: Vec<GlsModule>) -> Result<Vec<GlsModule>, EvalError> {
    for (i, module) in modules.iter().enumerate() {
        if modules[..i].iter().any(|other| other.name == module.name) {
            return Err(EvalError::InvalidInput {
                context: "module set",
                detail: format!("duplicate module in spec set: {}", module.name),
            });
        }
    }
    let count = modules.len();
    let mut blocking: Vec<usize> = modules
        .iter()
        .map(|module| {
            module
                .deps
                .iter()
                .filter(|dep| modules.iter().any(|other| other.name == **dep))
                .count()
        })
        .collect();
    let mut placed = vec![false; count];
    let mut order: Vec<usize> = Vec::with_capacity(count);
    while let Some(next) = (0..count).find(|index| !placed[*index] && blocking[*index] == 0) {
        placed[next] = true;
        order.push(next);
        for (index, module) in modules.iter().enumerate() {
            if !placed[index] && module.deps.contains(&modules[next].name) {
                blocking[index] = blocking[index].saturating_sub(1);
            }
        }
    }
    if order.len() != count {
        let cycle: Vec<&str> = (0..count)
            .filter(|index| !placed[*index])
            .map(|index| modules[index].name.as_str())
            .collect();
        return Err(set_error(format!("circular module dependency among: {}", cycle.join(", "))));
    }
    let mut sorted: Vec<Option<GlsModule>> = modules.into_iter().map(Some).collect();
    Ok(order
        .into_iter()
        .map(|index| sorted[index].take().expect("each index placed once"))
        .collect())
}

/// The modules one source uses, transitively, in load order, under checkout
/// `repo`'s roots. The source itself is not among them; a source with no
/// `use` has an empty closure.
pub fn module_closure(source: &str, module: &str, repo: &Path) -> Result<Vec<GlsModule>, EvalError> {
    let deps = scan_use_deps(source);
    if deps.is_empty() {
        return Ok(Vec::new());
    }
    let root = GlsModule { name: module.to_string(), path: PathBuf::new(), source: String::new(), deps };
    let mut set = close_module_set(vec![root], &module_search_roots(repo))?;
    set.retain(|used| used.name != module);
    Ok(set)
}

/// Append one module's Plan Assembler text to a set's. Each module's emit
/// opens with its own `@boot`; a set is one text with one of them, and no
/// trailing blank line.
pub fn join_assembler(program: &mut String, text: &[u8], module: &str) -> Result<(), EvalError> {
    let text = std::str::from_utf8(text).map_err(|error| EvalError::InvalidInput {
        context: "GLS assembler",
        detail: format!("{module}: {error}"),
    })?;
    let text = if program.is_empty() { text } else { text.strip_prefix("@boot\n").unwrap_or(text) };
    program.push_str(text);
    if !program.ends_with('\n') {
        program.push('\n');
    }
    Ok(())
}
```

The module face is pinned by a source whose effect is declared but unused. That
separates tag discovery from effect execution and makes the assertion precise:
the requested module prefixes its emitted bindings, and declaration order owns
the tag number.

Two of the cases below are about the compiler rather than about this crate —
what a text external answers, and whether a class survives a member's default
body. They live here because a seed-level fact is only observable through a
compile, and because the seed is what this crate loads: each was red against
the seed before the one tracked now, and each names the divergence commit that
turned it.

<a name="chunk-selfhost-module-gate"></a><sub>[`src/selfhost/module_gate_tests.rs`](../../crates/x0k-plan/src/selfhost/module_gate_tests.rs) · `#selfhost-module-gate`</sub>

```rust {#selfhost-module-gate file="src/selfhost/module_gate_tests.rs"}
//! The language gate: each test compiles Gallowglass with the tracked seed and
//! checks what the module answers, or where and why the compile is refused.

use super::*;
use crate::assembler::load_module;
use crate::eval::{clear_jets, set_jet_mode, JetMode};

#[test]
fn compiles_named_module_and_reports_effect_tags() {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let env = load_module(
        &std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
            .expect("Compiler.plan"),
    )
    .expect("load");
    clear_jets();
    let registered = crate::jets::register_for_module(&env);
    assert!(registered.missing.is_empty());
    set_jet_mode(JetMode::On);
    let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
    let module = compile_module(&env, source, "Demo.Cog").expect("compile");
    let assembler = String::from_utf8(module.assembler).expect("assembler UTF-8");
    assert!(assembler.contains("(#bind Demo_Cog_turn "));
    assert_eq!(module.op_tags.get("turn"), Some(&0));
    let agent = &module.signature.interfaces[..];
    assert_eq!(agent.len(), 1, "one eff block, one interface");
    assert_eq!((agent[0].name.as_str(), agent[0].ops.as_slice()), ("Agent", ["turn".to_string()].as_slice()));
    assert_eq!(agent[0].pin, crate::signature::interface_pin("Demo.Cog", "Agent", &["turn"]).unwrap(), "the module's own Agent");
    clear_jets();
}

fn seeded_compiler() -> Env {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let seed = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
        .expect("Compiler.plan");
    compiler_environment(&seed).expect("compiler environment")
}


/// A nested fix retains outer values and the enclosing recursion.
/// Its source self-name denotes the closure, including its captures,
/// even when passed through another lambda. Shadowed arguments stay local.
#[test]
fn nested_fix_preserves_lexical_captures_and_closed_self() {
    let env = seeded_compiler();
    let source = r#"let capture = fn wanted -> fix fn walk -> fn n -> match n {
  | 0 -> wanted
  | k -> walk k
}
let outer = fix fn again -> fn n -> match n {
  | 0 -> 73
  | k -> let inner = fix fn walk -> fn m -> match m {
      | 0 -> again k
      | j -> walk j
    } in inner 2
}
let shadow = fn wanted -> fix fn walk -> fn wanted -> wanted
let escape = fn wanted -> fix fn walk -> fn n -> match n {
  | 0 -> wanted
  | k -> let call = fn x -> walk x in call k
}
let captured = capture 41 4
let separate = capture 19 3
let recursive = outer 3
let shadowed = shadow 99 17
let escaped = escape 23 3
eff Echo { echo : Nat → Nat }
let effect_capture = fn wanted → fix fn recur → fn n → match n {
  | 0 → echo wanted
  | k → recur k
}
let effect_checked = run (handle (effect_capture 29 3) {
  | return v → v
  | echo nn kk → kk nn
})
"#;
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Fix").expect("compile nested fix").assembler,
    ).expect("assembler UTF-8");
    let module = load_module(&text).expect("nested fix module loads");
    for (entry, expected) in [
        ("captured", 41u64), ("separate", 19), ("recursive", 73),
        ("shadowed", 17), ("escaped", 23), ("effect_checked", 29),
    ] {
        let answer = force(module.get(&format!("Probe_Fix_{entry}"))
            .expect("entry bound").clone()).expect("evaluate");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{entry}"),
            other => panic!("{entry} answered {other:?}"),
        }
    }
    clear_jets();
}


/// Capture support leaves the existing encoding of a closed nested fix
/// unchanged, so unrelated compiled-body identities remain stable.
#[test]
fn closed_nested_fix_keeps_its_compiled_identity() {
    let env = seeded_compiler();
    let source = "let closed = fn n -> (fix fn self -> fn count -> match count { | 0 -> 7 | k -> self k }) n\nlet result = closed 3\n";
    let compiled = compile_module(&env, source, "Probe.Closed").expect("compile");
    assert_eq!(blake3::hash(&compiled.assembler).to_hex().as_str(),
        "e21938ffe6d8e139e18a2123fbb75a485393d846ac299bdc089f7ac74eb4f204");
    clear_jets();
}

/// A module set cross-resolves, and a reference into another module is
/// that module's own bind symbol.
///
/// `use Probe.Lib` says only that `Probe.Lib` is a module of this
/// compilation set — this compiler never sees its bindings, and does
/// not need to. A qualified reference compiles to the bare symbol the
/// other module's own emit produces, which the Plan Assembler links
/// when both texts are loaded together. That is, modulo divergence 4's
/// law-name quoting, byte for byte what the Python lane emits for this
/// same pair.
///
/// Without it this compiles to `(#bind Probe_Main_main (0 6))` —
/// a zero applied to the argument, exit code 0, and no word about it.
/// `third-party/gallowglass/FORK.md` divergence 8 carries the attribution.
#[test]
fn a_cross_module_reference_binds_the_other_modules_symbol() {
    let env = seeded_compiler();
    let main = "use Probe.Lib\nlet main : Nat = Probe.Lib.helper 6\n";
    let text = String::from_utf8(
        compile_module(&env, main, "Probe.Main").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    assert!(
        text.contains("(#bind Probe_Main_main (Probe_Lib_helper 6))"),
        "expected the other module's bind symbol, got: {text}"
    );

    // And the two texts load as one module set and answer 7, which is
    // the number the Python lane answers for the same pair.
    let lib = "external mod Reaver.BPLAN {\n  add : Nat \u{2192} Nat \u{2192} Nat\n}\n\nlet helper : Nat \u{2192} Nat = fn n \u{2192} Reaver.BPLAN.add n 1\n";
    let lib_text = String::from_utf8(
        compile_module(&env, lib, "Probe.Lib").expect("compile lib").assembler,
    )
    .expect("assembler UTF-8");
    let set = load_module(&format!("{lib_text}{text}")).expect("the set links");
    let answer = force(set.get("Probe_Main_main").expect("main is bound").clone())
        .expect("force");
    match &*answer {
        Val::Nat(n) => assert_eq!(n, &BigUint::from(7u32)),
        other => panic!("expected 7, got {other:?}"),
    }
    clear_jets();
}

/// `()` is an atom: the unit value, 0, as the bootstrap compiles it
/// (`ExprUnit`). `Protocol.EntryKernel` hands it to its domain
/// constants, and the `atom` production refused it.
#[test]
fn unit_is_an_atom() {
    let env = seeded_compiler();
    let source = "external mod Reaver.BPLAN {\n  add : Nat \u{2192} Nat \u{2192} Nat\n}\n\nlet seven : \u{22a4} \u{2192} Nat = fn u \u{2192} Reaver.BPLAN.add u 7\nlet main : Nat = seven ()\n";
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Unit").expect("`()` compiles").assembler,
    )
    .expect("assembler UTF-8");
    let set = load_module(&text).expect("the module loads");
    let answer = force(set.get("Probe_Unit_main").expect("main is bound").clone())
        .expect("force");
    match &*answer {
        Val::Nat(n) => assert_eq!(n, &BigUint::from(7u32)),
        other => panic!("expected 7, got {other:?}"),
    }
    clear_jets();
}

/// An import list also binds the short spelling.
///
/// The rule the resolver enforces, in one sentence: a module-local
/// declaration always wins over an import, and a short name two `use`
/// declarations both claim belongs to neither — it resolves nowhere,
/// so the compile refuses it and the qualified spelling is how an
/// author says which one was meant.
#[test]
fn an_import_list_binds_the_short_name() {
    let env = seeded_compiler();
    let source = "use Probe.Lib { helper }\nlet main : Nat = helper 6\n";
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Main").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    assert!(
        text.contains("(#bind Probe_Main_main (Probe_Lib_helper 6))"),
        "expected the import to resolve, got: {text}"
    );
    clear_jets();
}

/// A name nothing binds is a failed compile, and the failure says
/// which name.
///
/// This is the same source as the second half of the old
/// unbound-zero test — a name that is simply not bound, with nothing
/// a parser could choke on — and it is the half that attributes the
/// silence to name resolution rather than to the parser.
#[test]
fn an_unbound_name_is_a_failed_compile() {
    let env = seeded_compiler();
    let error = compile_module(&env, "let main : Nat = helper 6\n", "Probe.Main")
        .expect_err("an unbound name must not compile");
    assert!(
        error.to_string().contains("unbound name `helper`"),
        "the failure must name the name: {error}"
    );
    clear_jets();
}

/// A binder that is secretly a keyword is a failed compile too.
///
/// `class` is the typeclass keyword, so `| B class n → n` binds
/// nothing: the arm's field list ends at the keyword and the body's
/// name arrives unbound. The value that came out of that was one
/// arity too wide and decoded wrong — measured by the `plannf-rung1`
/// unit in `corpora/x0k/implementation/servitor/methodology-nf-cog.md`, from a methodology
/// cog, not from a probe. The compiler used to answer a law for it.
/// The Python lane refuses it at the parser and names the keyword;
/// this one refuses it at resolution and names the binder that fell
/// through, which is a worse message and a right answer.
#[test]
fn a_binder_that_is_a_keyword_is_a_failed_compile() {
    let env = seeded_compiler();
    let source = "type Box = | B Nat Nat\n\nlet unpack : Box → Nat\n  = λ x → match x { | B class n → n }\n";
    let error = compile_module(&env, source, "Probe.Kw")
        .expect_err("a keyword binder must not compile");
    assert!(
        error.to_string().contains("unbound name `n`"),
        "the failure must name the binder left unbound: {error}"
    );
    clear_jets();
}

/// A short name two `use` declarations both claim belongs to neither.
///
/// The resolver had this right from the start — it drops a
/// twice-claimed name from its table — and codegen defeated it: the
/// import table it consults afterwards is bound with
/// `cenv_bind_global`, which removes then prepends, so the LAST `use`
/// simply won. `Probe.Main` compiled to `(Probe_B_helper 6)` and
/// exited 0 where `bootstrap/scope.py` says `ambiguous name 'helper'
/// (could be: Probe.A.helper, Probe.B.helper)`. Now both halves agree.
#[test]
fn a_name_two_imports_claim_is_a_failed_compile() {
    let env = seeded_compiler();
    let source = "use Probe.A { helper }\nuse Probe.B { helper }\n\nlet main : Nat = helper 6\n";
    let error = compile_module(&env, source, "Probe.Main")
        .expect_err("an ambiguous import must not compile");
    assert!(
        error.to_string().contains("ambiguous name `helper`"),
        "the failure must name the name: {error}"
    );
    clear_jets();
}

/// A top level the grammar has no production for is a failed compile.
///
/// `parse_decl`'s fallthrough answered the *reserved no-op*
/// `DLet 0 (Nil, EVar 0)`, which `cg_compile_let_one` drops by design —
/// so an ungrammatical top level disappeared silently, one token per
/// call, and the file compiled to whatever was left. The three
/// declaration terminals (no keyword at all, `let` without a name,
/// `type` without a name) now bind a name under the marker instead.
#[test]
fn an_ungrammatical_top_level_is_a_failed_compile() {
    let env = seeded_compiler();
    for (source, production) in [
        (")\nlet main : Nat = 1\n", "decl"),
        ("let 5 : Nat = 1\n", "let_name_decl"),
        ("type 5 = | A\n", "type_name"),
    ] {
        let error = compile_module(&env, source, "Probe.Bad")
            .expect_err("an ungrammatical top level must not compile");
        assert!(
            error.to_string().contains(production),
            "the failure must name the production ({production}): {error}"
        );
    }
    clear_jets();
}

/// A byte the lexer has no rule for is a failed compile, and the
/// failure shows the byte.
///
/// This is the class that cost 34 servitor tests a suite run: one
/// missing lexer arm (`<-`) turned an effectful bind into a `TkErr` no
/// production consumes, the enclosing expression ended early, and the
/// `let` compiled to a stub law whose body was its own slot 0
/// (`third-party/gallowglass/FORK.md`, divergence 6). A source the lexer cannot
/// read is not the program its author wrote, so none of it compiles.
#[test]
fn a_byte_the_lexer_cannot_read_is_a_failed_compile() {
    let env = seeded_compiler();
    let error = compile_module(&env, "let main : Nat = 1 $ 2\n", "Probe.Err")
        .expect_err("a lexed-with-errors source must not compile");
    assert!(
        error.to_string().contains("the lexer has no rule for `$`"),
        "the failure must show the byte: {error}"
    );
    clear_jets();
}

/// `<-` and `←` are the same token: `spec/06-surface-syntax.md` § 1.2
/// has the lexer normalise every ASCII digraph before a token boundary
/// is decided, so two sources that differ only in that spelling must
/// emit the same bytes. The self-hosted compiler had no `<` arm at all
/// (`third-party/gallowglass/FORK.md`, divergence 6): `<` fell to the unknown-byte
/// case, the effectful bind it opened was dropped, and the enclosing
/// `let` compiled to a stub law whose body is its own slot 0 — silently,
/// which is why 34 servitor tests drove a program that did nothing
/// before anyone saw a compiler error.
#[test]
fn an_ascii_bind_arrow_compiles_like_a_unicode_one() {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let seed = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
        .expect("Compiler.plan");
    let env = compiler_environment(&seed).expect("compiler environment");
    let unicode = "eff Agent {\n  turn : Nat → Nat\n}\n\nlet prog : Nat → Nat\n  = fn budget → c0 ← turn budget in pure c0\n";
    let ascii = "eff Agent {\n  turn : Nat -> Nat\n}\n\nlet prog : Nat -> Nat\n  = fn budget -> c0 <- turn budget in pure c0\n";
    let from_unicode = compile_module(&env, unicode, "Eff").expect("unicode compiles");
    let from_ascii = compile_module(&env, ascii, "Eff").expect("ascii compiles");
    let text = String::from_utf8(from_unicode.assembler.clone()).expect("UTF-8");
    assert!(
        text.contains("(#pin Eff_Agent_turn)"),
        "a surviving effectful bind references its operation; a stub does not:\n{text}"
    );
    assert_eq!(
        String::from_utf8(from_ascii.assembler).expect("UTF-8"),
        text,
        "the two spellings are one token"
    );
    clear_jets();
}

/// A bind may bind nothing: `_ ← eff … in body` performs the effect for
/// what it does, not for what it returns. The do-bind production matched
/// an identifier only (`third-party/gallowglass/FORK.md`, divergence 7), so the `let`
/// around it came out a stub — the shape that broke every
/// `Servitor.Expression.drive_one_method_root` test on the native path.
#[test]
fn a_wildcard_bind_is_still_a_bind() {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let seed = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
        .expect("Compiler.plan");
    let env = compiler_environment(&seed).expect("compiler environment");
    let source = "eff Agent {\n  turn : Nat → Nat\n}\n\nlet idf : Nat → Nat\n  = fn x → x\n\nlet prog : Nat → Nat\n  = fn b → (\n      _ ← turn b in\n      idf b\n    )\n";
    let compiled = compile_module(&env, source, "Eff").expect("compiles");
    let text = String::from_utf8(compiled.assembler).expect("UTF-8");
    assert!(
        text.contains("(#pin Eff_Agent_turn)"),
        "a surviving effectful bind references its operation; a stub does not:\n{text}"
    );
    clear_jets();
}

/// A source with no `_reify` of its own still yields a drivable bundle:
/// the drive preamble's module supplies both host bindings, and what
/// comes back splits into the three parts a host starts with.
#[test]
fn compiles_a_bundle_a_host_can_split() {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let seed = std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
        .expect("Compiler.plan");
    let env = compiler_environment(&seed).expect("compiler environment");
    let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
    let cog = compile_cog(&env, source, "Demo.Cog").expect("compile cog");
    assert_eq!(cog.op_tags.get("turn"), Some(&0));
    crate::codec::split_bundle(&cog.bundle("turn").expect("bundle")).expect("bundle splits");
    clear_jets();
}

/// The three text externals answer — and the mechanism is that they are
/// not externals to answer.
///
/// `Core.Text.Prim.{mk_text,text_len,text_nat}` now compile to ordinary
/// PLAN values the way `Reaver.BPLAN.add` does (`third-party/gallowglass/FORK.md`,
/// divergence 12): a Text is the raw application `A(len, content)`, so
/// its constructor applies one nat to the other and each reader
/// eliminates the application. Nothing in this crate learned a name.
/// Before it, the loader answered `S: unknown outer opcode <nat of
/// "Core.Text.Prim.mk_text">` — the sentinel pin, applied.
///
/// The fixture builds a text, measures it, reads its content back,
/// compares two texts, and looks a field up in a generic record BY NAME.
/// The last is why this matters beyond the three items: a host that
/// cannot hand a body a record it can inspect hand-encodes every field,
/// one encoder per body. The numbers below are the Python lane's,
/// printed by `tools/gls eval` over these same bytes; the fixture's
/// README says how to re-derive them.
#[test]
fn the_text_primitives_answer_what_the_python_lane_answers() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/text_prims.gls");
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Text").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    let module = load_module(&text).expect("the module loads");
    for (name, expected) in [
        ("Probe_Text_main", 2026985384u64),
        ("Probe_Text_rank", 3),
        ("Probe_Text_attempt", 7),
        ("Probe_Text_unit_len", 13),
        ("Probe_Text_absent", 1),
    ] {
        let answer = force(module.get(name).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{name}"),
            other => panic!("{name} answered {other:?}"),
        }
    }
    clear_jets();
}

/// Every `Reaver.BPLAN` intrinsic lowers to its BPLAN primitive, as the
/// Python lane lowers it. It was ignored until the tracked seed carried
/// the fix (divergence 15), and un-ignoring it was that fix's acceptance.
///
/// Python's `_register_ext` maps any `Reaver.BPLAN.<name>` onto
/// `bplan_deps.PRELUDE_INTRINSICS` by upper-casing the first letter,
/// twenty-one names. `Compiler.gls`'s `cg_core_plan_bplan_prims` lists
/// nine (`add sub mul div eq bex lsh rsh seq`), so `dec`, `cmp` and the
/// rest fall through `cg_register_ext_item` to the opaque sentinel pin
/// `P(N(<fq name>))`. Loading a module that applies one answers
/// `S: unknown outer opcode <nat of "Reaver.BPLAN.dec">`, and the
/// evaluator is right to refuse: a pinned name is not an opcode (D-001,
/// D-001b). That was the lane-3 refusal of both `cancel-sweep.gls`
/// modules before they moved off `dec`. The numbers are the Python
/// lane's (`tools/gls eval` over the same fixture). Loading the module is
/// half the test, because `load_module` evaluates every binding.
#[test]
fn every_reaver_bplan_intrinsic_lowers_as_the_python_lane_lowers() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/bplan_intrinsics.gls");
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Bplan").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    let module = load_module(&text).expect("the module loads");
    for (name, expected) in [
        ("Probe_Bplan_dec_8", 7u64),
        ("Probe_Bplan_cmp_3_5", 0),
        ("Probe_Bplan_cmp_5_3", 2),
        ("Probe_Bplan_nat_is_nat", 1),
        ("Probe_Bplan_app_is_app", 1),
        ("Probe_Bplan_spine_size", 1),
        ("Probe_Bplan_head_pin", 1),
        ("Probe_Bplan_inner_law", 1),
    ] {
        let answer = force(module.get(name).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{name}"),
            other => panic!("{name} answered {other:?}"),
        }
    }
    clear_jets();
}

/// A text escape reads as the Python lane reads it, and an escape the
/// Python lane refuses is a failed compile.
///
/// The lexer's backslash arm consumed the next byte literally, so `"\n"`
/// was the one-byte text `n` (110), `"\t"` was `t`, and `"\x41"` was the
/// four bytes `x41` — a silent miscompile of every literal that spells a
/// control byte, which is how `listings.gls` disagreed with the Python
/// lane on two cases. `bootstrap/lexer.py::_unescape` is the table:
/// `\n \r \t \0 \\ \"` and `\xHH`, anything else an error.
/// `third-party/gallowglass/FORK.md` divergence 16 carries the
/// attribution. The numbers are the Python lane's (`tools/gls eval` over
/// the same fixture).
#[test]
fn every_text_escape_reads_as_the_python_lane_reads_it() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/text_escapes.gls");
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Escapes").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    let module = load_module(&text).expect("the module loads");
    for (name, expected) in [
        ("Probe_Escapes_newline", 10u64),
        ("Probe_Escapes_tab", 9),
        ("Probe_Escapes_carriage", 13),
        ("Probe_Escapes_nul", 0),
        ("Probe_Escapes_nul_len", 1),
        ("Probe_Escapes_backslash", 92),
        ("Probe_Escapes_quote", 34),
        ("Probe_Escapes_hex_a", 65),
        ("Probe_Escapes_hex_len", 2),
        ("Probe_Escapes_embedded", 6425185),
    ] {
        let answer = force(module.get(name).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{name}"),
            other => panic!("{name} answered {other:?}"),
        }
    }
    for bad in ["\"\\q\"", "\"\\x4\"", "\"\\xg1\""] {
        let source = format!(
            "external mod Core.Text.Prim {{\n  text_nat : Text \u{2192} Nat\n}}\n\nlet bad : Nat = text_nat {bad}\n"
        );
        let error = compile_module(&env, &source, "Probe.Bad")
            .expect_err("an escape the Python lexer refuses must not compile");
        assert!(
            error.to_string().contains("the lexer has no rule for `\\`"),
            "the failure must name the backslash ({bad}): {error}"
        );
    }
    clear_jets();
}

/// A pattern on a used module's constructor binds its fields and
/// dispatches on that constructor's own tag.
///
/// Two defects, one arm. The parser read `| Writes.A x → x` as the
/// constructor `Writes` with no fields, or-ed with `A x`, so in first
/// position the arm's body had no `x` — the calendar fold's `unbound
/// name \`text\``, twenty-four arms of it. And no used module's `type`
/// reached the constructor table, so every foreign constructor matched
/// as tag 0: in the second arm the same match compiled, and answered
/// 107, 7 and 0 below where the Python lane answers 7, 107 and 1.
/// `third-party/gallowglass/FORK.md` divergence 17 carries both halves:
/// the qualified name is read whole, and `compile_module_in_set` hands
/// the used module's declarations to `compile_program_in_set`. The
/// numbers are the Python lane's (`tools/gls eval` over the same pair).
#[test]
fn a_used_modules_constructor_matches_by_its_own_tag() {
    let env = seeded_compiler();
    let writes = "type T = | A Nat | B Nat | C\n";
    let main = "use Writes\n\nexternal mod Reaver.BPLAN {\n  add : Nat \u{2192} Nat \u{2192} Nat\n}\n\n\
                    let first : Writes.T \u{2192} Nat\n  = \u{3bb} v \u{2192} match v {\n      | Writes.A x \u{2192} x\n      | Writes.B y \u{2192} Reaver.BPLAN.add y 100\n      | Writes.C \u{2192} 1\n    }\n\n\
                    let last : Writes.T \u{2192} Nat\n  = \u{3bb} v \u{2192} match v {\n      | Writes.C \u{2192} 1\n      | Writes.B y \u{2192} Reaver.BPLAN.add y 100\n      | Writes.A x \u{2192} x\n    }\n\n\
                    let first_a : Nat = first (Writes.A 7)\nlet first_b : Nat = first (Writes.B 7)\nlet first_c : Nat = first Writes.C\n\
                    let last_a : Nat = last (Writes.A 7)\nlet last_b : Nat = last (Writes.B 7)\nlet last_c : Nat = last Writes.C\n";
    let writes_text = String::from_utf8(
        compile_module(&env, writes, "Writes").expect("compile Writes").assembler,
    )
    .expect("assembler UTF-8");
    let main_text = String::from_utf8(
        compile_module_in_set(&env, main, "Probe", &[("Writes", writes)])
            .expect("compile Probe")
            .assembler,
    )
    .expect("assembler UTF-8");
    let set = load_module(&format!("{writes_text}{main_text}")).expect("the set links");
    for (name, expected) in [
        ("Probe_first_a", 7u64),
        ("Probe_first_b", 107),
        ("Probe_first_c", 1),
        ("Probe_last_a", 7),
        ("Probe_last_b", 107),
        ("Probe_last_c", 1),
    ] {
        let answer = force(set.get(name).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{name}"),
            other => panic!("{name} answered {other:?}"),
        }
    }
    clear_jets();
}

/// A name a top-level binder introduces is inlined, not referenced by a
/// symbol nobody binds.
///
/// At top level there is no slot, so `let fx = … in`, a `match` arm's
/// variable and `@fx = …;` bind `fx` as a global, and every reference
/// was tagged with the bare name: the emitted text says `fx`, no module
/// binds it, and the set refuses to load — `GLS module set: unbound
/// symbol: f` is SCI's `judgment.gls`, after a 22-minute compile. A nat
/// was never tagged, which is why the small repros tried first compiled.
/// `third-party/gallowglass/FORK.md` divergence 18. `from_under` is the
/// half that is not about symbols: inside a law, an application built at
/// top level has to arrive quoted, or its `3` reads as slot 3. The
/// numbers are the Python lane's (`tools/gls eval` over the fixture).
#[test]
fn a_top_level_binder_is_inlined_as_the_python_lane_inlines_it() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/top_level_binders.gls");
    let text = String::from_utf8(
        compile_module(&env, source, "Probe.Binders").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    let module = load_module(&text).expect("the module loads");
    for (name, expected) in [
        ("Probe_Binders_from_app", 6u64),
        ("Probe_Binders_from_law", 5),
        ("Probe_Binders_from_global", 9),
        ("Probe_Binders_from_nat", 21),
        ("Probe_Binders_from_under", 7),
        ("Probe_Binders_from_match", 6),
    ] {
        let answer = force(module.get(name).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) => assert_eq!(n, &BigUint::from(expected), "{name}"),
            other => panic!("{name} answered {other:?}"),
        }
    }
    clear_jets();
}

/// Force each named binding of a fixture compiled as `module` and hold it
/// to its expected Nat.
fn assert_fixture_answers(source: &str, module: &str, expected: &[(&str, u64)]) {
    let env = seeded_compiler();
    let text = String::from_utf8(compile_module(&env, source, module).expect("compile").assembler)
        .expect("assembler UTF-8");
    let loaded = load_module(&text).expect("the module loads");
    let prefix = module.replace('.', "_");
    let mut wrong = Vec::new();
    for (name, want) in expected {
        let answer = force(loaded.get(&format!("{prefix}_{name}")).expect("bound").clone()).expect("force");
        match &*answer {
            Val::Nat(n) if n == &BigUint::from(*want) => {}
            other => wrong.push(format!("{name}: {other:?}, want {want}")),
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A match on a constructor wider than two fields binds every field.
///
/// The app handler knew one and two fields; a third binder was dropped
/// and read as unbound (`unbound name next`), so authors nested pairs.
/// It now re-matches the value less its last field with every arm one
/// field shorter, down to two (`third-party/gallowglass/FORK.md`
/// divergence 20). Every arity in one match, a capture and a wide match
/// inside a wide arm.
#[test]
fn a_wide_constructor_binds_every_field() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/wide_constructors.gls"),
        "Probe.Wide",
        &[
            ("from_tri_first", 11), ("from_tri_middle", 22), ("from_tri_last", 33),
            ("from_tri_other", 0), ("from_last_dot", 100), ("from_last_line", 1),
            ("from_last_span", 2), ("from_last_tri", 3), ("from_last_quad", 4),
            ("from_quad_sum", 4321),
            ("from_offset", 43),
            ("from_offset_miss", 40), ("from_nested", 33), ("from_nested_miss", 1),
        ],
    );
}

/// A catch-all answers a one-field value in a match whose field arms
/// have two (or more) fields.
///
/// Such a value reaches the binary handler with its bare tag as
/// `outer_fun`, so Elim sends it to the z slot (tag 0) or the m slot
/// (tag > 0), and both answered a constant 0 whatever the catch-all
/// said: `match f { | DLast a s → 1 | _ → 7 }` on `DRefused "x"` was 0
/// (found by the machine-port spike). `FORK.md` divergence 21.
#[test]
fn a_catch_all_answers_a_one_field_value_beside_wider_arms() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/mixed_arity_wild.gls"),
        "Probe.Mixed",
        &[
            ("from_one_m", 7), ("from_other_m", 7), ("from_none", 7), ("from_two", 23),
            ("from_lead_z", 9), ("from_lead_two", 2),
           
            ("from_offset", 41), ("from_both_one", 11), ("from_both_other", 8),
            ("from_exhaustive", 12), ("from_three_one", 4), ("from_three", 30),
            ("from_wider_two", 2),
        ],
    );
}

/// A member of a mutually recursive group answers when it is called
/// from inside a field arm.
///
/// A mutual member reads its group's shared row through `__shared__`.
/// The app handler dropped that name from its captures (to stay
/// byte-identical with the bootstrap, whose syntactic walk never saw
/// it), so a sibling called from a field arm or a catch-all read slot 1
/// of the handler's own frame instead: `ping 2 (TwoA 3 4)` answered an
/// application, not 5. `FORK.md` divergence 22.
#[test]
fn a_mutual_member_answers_from_a_field_arm() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/mutual_field_arm.gls"),
        "Probe.Mutual",
        &[
            ("from_field", 5), ("from_leaf", 9), ("from_wild", 6), ("from_arm", 7),
            ("from_leaf_wild", 8), ("from_wide", 14),
        ],
    );
}

/// A value wider than every field arm of its match takes the catch-all.
///
/// Such a value reaches the handler's tag dispatch with an application
/// where the tag should be, and that dispatch's App slot was the
/// identity, so the match answered the application: a three-field value
/// against two-field arms and `_` was garbage. The slot is now the
/// catch-all. `FORK.md` divergence 23.
#[test]
fn a_wider_value_takes_the_catch_all() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/wider_value.gls"),
        "Probe.Wider",
        &[
            ("from_unary", 9), ("from_unary_three", 9), ("from_unary_arm", 4),
            ("from_unary_capture", 30), ("from_binary", 9), ("from_binary_four", 9),
            ("from_binary_arm", 2), ("from_binary_multi", 8), ("from_binary_multi_arm", 4),
            ("from_wide", 6), ("from_wide_arm", 3),
        ],
    );
}

/// A named catch-all in a constructor match binds the whole scrutinee.
///
/// It was refused as an unbound name. The match now compiles as `let %s
/// = scrutinee in match %s { … | _ → let other = %s in … }`.
/// `FORK.md` divergence 24.
#[test]
fn a_named_catch_all_binds_the_scrutinee() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/named_catch_all.gls"),
        "Probe.Named",
        &[
            ("from_pick", 3), ("from_pick_arm", 2), ("from_pick_miss", 5),
            ("from_unary", 8), ("from_unary_miss", 6), ("from_nullary", 7),
            ("from_nullary_arm", 1), ("from_captured", 40), ("from_nested", 2),
            ("from_nested_one", 5), ("from_expression", 5),
        ],
    );
}

/// A nat dispatch whose arm tags skip a value answers by tag.
///
/// Every level of the dispatch below the first took its first arm for a
/// zero predecessor whatever that arm's tag, so the arm after a gap
/// answered the tag before it and the last arm's tag fell through one
/// level late: `match 1 { | 0 → 10 | 2 → 12 | _ → 9 }` was 12, a
/// nullary constructor between field-bearing siblings answered its
/// neighbour, and so did a one-field value of a match with a three-field
/// arm, whose bare tags the wide handler re-dispatches. Literals,
/// nullary types with and without a catch-all, a capture across the gap
/// levels, and the wide re-dispatch. `FORK.md` divergence 32.
#[test]
fn a_nat_dispatch_with_a_gap_answers_by_tag() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/nat_dispatch_gaps.gls"),
        "Probe.Gaps",
        &[
            ("from_lit_1", 9), ("from_lit_2", 12), ("from_lit_3", 13), ("from_lit_4", 9),
            ("from_lit_tail_2", 9), ("from_lit_tail_4", 14), ("from_lit_tail_5", 9),
            ("from_lit_none_3", 13), ("from_lit_none_6", 16),
            ("from_lit_capture_3", 43), ("from_lit_capture_2", 49),
            ("from_col_blue", 3), ("from_col_gold", 4), ("from_col_wild_green", 9),
            ("from_col_wild_blue", 3), ("from_col_wild_gold", 4),
            ("from_step_skip", 3), ("from_step_done", 4), ("from_step_more", 22),
            ("from_wide_five", 5), ("from_wide_two", 2), ("from_wide_tri2", 3),
        ],
    );
}

/// A law name spells its number the way the number reads.
///
/// `cg_b_decimal` placed a number's least significant digit first, so the
/// succ laws of a nat dispatch with more than ten arms were named
/// `pick_succ_01` for index 10 and `pick_succ_21` for 12. Names only: the
/// laws, arities and bodies are unchanged. `FORK.md` divergence 40.
#[test]
fn a_law_name_spells_its_number_as_it_reads() {
    let env = seeded_compiler();
    let arms: String = (0..13).map(|tag| format!("| {tag} → {} ", tag + 1)).collect();
    let source = format!("let pick : Nat → Nat\n  = λ x → match x {{ {arms}| _ → 0 }}\n");
    let module = compile_module(&env, &source, "Probe.Names").expect("compile");
    let text = String::from_utf8(module.assembler).expect("assembler UTF-8");
    let names: Vec<String> = text
        .split("(#law ")
        .skip(1)
        .filter_map(|rest| rest.split(' ').next()?.parse::<BigUint>().ok())
        .map(|nat| String::from_utf8_lossy(&nat.to_bytes_le()).into_owned())
        .collect();
    for want in ["pick_succ_9", "pick_succ_10", "pick_succ_11", "pick_succ_12"] {
        assert!(names.iter().any(|n| n == want), "no law {want} in {names:?}");
    }
    assert!(
        !names.iter().any(|n| n == "pick_succ_01" || n == "pick_succ_21"),
        "a reversed name in {names:?}"
    );
    clear_jets();
}

/// `run` and `pure` are names wherever the bootstrap reads names.
///
/// The lexer reads both as keywords, and nothing after it took either as
/// a name: `fn run → run` failed in the `atom` production and `let run =
/// x in run` in `let_name` (thirteen of one cog warm's
/// refusals). Parameters, lets, arm and field binders, arguments and a
/// bare head are names now; a head followed by an expression keeps the
/// keyword form. `FORK.md` divergence 33.
#[test]
fn run_and_pure_are_names_where_the_bootstrap_reads_names() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/run_pure_names.gls"),
        "Probe.RunPure",
        &[
            ("from_param", 41), ("from_let", 42), ("from_pure_param", 3),
            ("from_argument", 23), ("from_head", 8), ("from_arm", 104),
            ("from_field", 6), ("from_keyword", 9),
        ],
    );
}

/// A qualified type in a constructor field is one field.
///
/// `parse_con_arity_go` counted every token at depth 0 as an atom, so
/// `| Done Probe.Lib.Box` declared five fields (`Probe`, `.`, `Lib`, `.`,
/// `Box`) and `Done x` stayed an unsaturated law no arm matched. A `.`
/// continues the atom before it, as the bootstrap's `_parse_atom_type`
/// reads it. `FORK.md` divergence 34.
#[test]
fn a_qualified_constructor_field_type_is_one_field() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/qualified_field_types.gls"),
        "Probe.Qualified",
        &[("from_done", 7), ("from_both", 7), ("from_wrapped", 111), ("from_stop", 1)],
    );
}

/// A refusal says where: the line and column of the token a production
/// failed on, of the byte the lexer could not read, of a construct the
/// compiler does not implement, or of an unbound name's first
/// reference. Every case the Python bootstrap also refuses is located
/// where its `locate` located it (it accepts the nested constructor); a
/// column counts characters, so each `λ` and `→` before a refused `)` is
/// one column. The parser names how many tokens were left where it
/// failed, and `lex_positions` turns that into an offset. `FORK.md`
/// divergence 35.
#[test]
fn a_refusal_names_its_line_and_column() {
    let env = seeded_compiler();
    let mut wrong = Vec::new();
    for (source, want) in [
        ("let ok = 1\nlet main : Nat = 1 $ 2\n", "line 2, column 20: the lexer has no rule for `$`"),
        ("let ok = 1\nlet main : Nat = helper 6\n", "line 2, column 18: unbound name `helper`"),
        ("let main : Nat = 1\nlet bad : Nat = )\n", "line 2, column 17: the `atom` production"),
        (")\nlet main : Nat = 1\n", "line 1, column 1: the `decl` production"),
        ("let ok = 1\nlet 5 : Nat = 1\n", "line 2, column 5: the `let_name_decl` production"),
        ("let main : Nat =", "line 1, column 17: the `atom` production"),
        ("let ok = 1\nlet fun : Nat → Nat = λ x → )\n", "line 2, column 29: the `atom` production"),
        (
            "type Chain =\n  | Empty\n  | Link Nat Chain\n\nlet choose : Chain → Nat = λ value → match value { | Link head Empty → 1 | _ → 2 }\n",
            "line 5, column 64: the self-hosted compiler does not implement a nested constructor pattern",
        ),
    ] {
        match compile_module(&env, source, "Probe.Where") {
            Ok(_) => wrong.push(format!("{source:?} compiled")),
            Err(error) if !error.to_string().contains(want) => {
                wrong.push(format!("{source:?}: {error}, want {want}"))
            }
            Err(_) => {}
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A stray bracket where this parser reads no production is refused at
/// the bracket. A let's annotation, a constructor's fields, an effect
/// row and an effect op's type are skipped unread, so each of these
/// compiled before (the Python bootstrap, which parses types, refused
/// every one); each is paired with the same source without the stray
/// bracket, which still compiles. Where a production fails as well, the
/// production's refusal is the one reported. `FORK.md` divergence 36.
#[test]
fn a_bracket_that_does_not_balance_is_refused_where_it_is() {
    let env = seeded_compiler();
    let mut wrong = Vec::new();
    for (bad, good, want) in [
        (
            "let ident : Nat → ) Nat = λ n → n\n",
            "let ident : Nat → Nat = λ n → n\n",
            "line 1, column 19: `)` closes no bracket that is open here",
        ),
        (
            "type Shape =\n  | Dot\n  | Box ) Nat\nlet main : Nat = 1\n",
            "type Shape =\n  | Dot\n  | Box Nat\nlet main : Nat = 1\n",
            "line 3, column 9: `)` closes no bracket that is open here",
        ),
        (
            "let get : Nat → {) } Nat = λ n → n\n",
            "let get : Nat → {} Nat = λ n → n\n",
            "line 1, column 18: `)` closes no bracket that is open here",
        ),
        (
            "eff Agent { turn : Nat → ) Nat }\nlet main : Nat = 1\n",
            "eff Agent { turn : Nat → Nat }\nlet main : Nat = 1\n",
            "line 1, column 26: `)` closes no bracket that is open here",
        ),
        (
            "let wrap : (Nat → Nat = λ n → n\n",
            "let wrap : (Nat → Nat) = λ n → n\n",
            "line 1, column 12: `(` is never closed",
        ),
        (
            "let pick : Nat → Nat = λ n → match n { | 0 ) → 1 | _ → 2 }\n",
            "let pick : Nat → Nat = λ n → match n { | 0 → 1 | _ → 2 }\n",
            "line 1, column 46: the `atom` production",
        ),
    ] {
        match compile_module(&env, bad, "Probe.Bracket") {
            Ok(_) => wrong.push(format!("{bad:?} compiled")),
            Err(error) if !error.to_string().contains(want) => {
                wrong.push(format!("{bad:?}: {error}, want {want}"))
            }
            Err(_) => {}
        }
        if let Err(error) = compile_module(&env, good, "Probe.Bracket") {
            wrong.push(format!("{good:?} refused: {error}"));
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A pure entry's computation read as a value is refused, by the binding
/// and the entry, where the `let` is.
///
/// `helper` is `λ n → pure …`, so `let y = helper n` binds the `pure`
/// law holding one argument, not the value it carries. Under the
/// divergence-36 seed the first case answered 10 for `via_let 4` (`add`
/// read the law as 0) where `y ← helper n` answers 15, and the second
/// answered the law. Each read that consumes a value is refused: a
/// primitive's operand (bare, qualified, through an entry with lets before
/// its `pure`, an arity-0 entry), `pure`'s argument, a `match` scrutinee
/// and an `if` condition. The forms beside it that were already right
/// still compile and answer (`pure_let_forms.gls`). `FORK.md` divergence
/// 37.
#[test]
fn a_pure_entrys_computation_read_as_a_value_is_refused() {
    let env = seeded_compiler();
    let head = "external mod Reaver.BPLAN {\n  add : Nat → Nat → Nat\n}\nlet helper : Nat → Nat = λ n → pure (BPLAN.add n 1)\n";
    let mut wrong = Vec::new();
    for (body, want) in [
        (
            "let via_let : Nat → Nat = λ n → let y = helper n in pure (BPLAN.add y 10)\n",
            "line 5, column 33: `let y = helper …` binds the computation the pure entry `helper` returns, not its value, and reads `y` as a value — bind it with `y ← helper …`",
        ),
        ("let bare : Nat → Nat = λ n → let y = helper n in pure y\n", "line 5, column 30: `let y = helper …`"),
        (
            "let pick : Nat → Nat = λ n → let y = helper n in match y { | 0 → pure 0 | _ → pure 1 }\n",
            "line 5, column 30: `let y = helper …`",
        ),
        ("let test : Nat → Nat = λ n → let y = helper n in if y then pure 1 else pure 0\n", "line 5, column 30: `let y = helper …`"),
        (
            "let two : Nat → Nat → Nat = λ a b → let m = Reaver.BPLAN.add a b in pure m\nlet sum : Nat → Nat = λ n →\n  let my_total = two n 1 in pure (Reaver.BPLAN.add my_total 1)\n",
            "line 7, column 3: `let my_total = two …` binds the computation the pure entry `two` returns",
        ),
        ("let five : Nat = pure 5\nlet more : Nat → Nat = λ n → let y = five in pure (add y n)\n", "line 6, column 30: `let y = five …`"),
    ] {
        let source = format!("{head}{body}");
        match compile_module(&env, &source, "Probe.PureLet") {
            Ok(_) => wrong.push(format!("{body:?} compiled")),
            Err(error) if !error.to_string().contains(want) => wrong.push(format!("{body:?}: {error}, want {want}")),
            Err(_) => {}
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/pure_let_forms.gls"),
        "Probe.PureLetForms",
        &[
            ("from_bind", 15), ("from_run", 15), ("from_named", 15), ("from_partial", 15),
            ("from_returned", 5), ("from_plain", 15), ("from_effect", 14), ("from_shadowed", 15),
        ],
    );
}

/// A handler resumes and forwards with its own dispatch, whatever the
/// operation's tag.
///
/// A deep arm resumes `k_open(dispatch_current)`, and a forward wraps
/// `k_open` with `_forward_k` over the same dispatch, both built from the
/// law's self-reference `N(0)`. The tag cascade places every arm after the
/// first tag inside a lambda-lifted succ-law, where `N(0)` is the succ-law,
/// so on the divergence-43 seed the computation's NEXT operation reached a
/// broken dispatch: `tell` (tag 1) twice under one arm, one handler for two
/// operations, and a third operation forwarded from inside the cascade
/// each answered a law, not a number. The dispatch is now bound once at the
/// law's root. The forwarding cases that already answered (an outer
/// handler, the host's stop and its resumption) answer as before
/// (`handlers.gls`). `FORK.md` divergence 44.
#[test]
fn a_handler_resumes_and_forwards_with_its_own_dispatch() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/handlers.gls"),
        "Probe.Handlers",
        &[
            ("simple", 7), ("nested", 15), ("stop_tag", 1), ("stop_arg", 1), ("resumed", 15),
            ("tell_twice_handled", 10), ("both_one_handler", 15), ("forwarded_then_more", 115),
        ],
    );
}

/// `run` refuses an operation no handler answers, naming its tag.
///
/// `run comp` is `comp(_null_dispatch, _id_open)`, so an operation that
/// escapes every handler reaches `_null_dispatch`. On the divergence-44
/// seed it dropped its arguments and answered `Pin 0`, a value the
/// program read on as if the operation had been answered. It now
/// refuses through the evaluator's refusal of an unknown BPLAN op, whose
/// name is the text naming the tag: an operation with no handler at all,
/// one passed through a handler that names another, and a two-digit tag.
/// A run whose every operation is answered answers as before
/// (`run_unhandled.gls`). `FORK.md` divergence 45.
#[test]
fn run_refuses_an_operation_no_handler_answers_naming_its_tag() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/run_unhandled.gls");
    let text = String::from_utf8(compile_module(&env, source, "Probe.RunUnhandled").expect("compile").assembler)
        .expect("assembler UTF-8");
    let loaded = load_module(&text).expect("the module loads");
    let mut wrong = Vec::new();
    for (name, tag) in [("lone_ask", 0), ("passed_tell", 1), ("lone_note", 10)] {
        let want = format!("\"run: no handler answers the operation with tag {tag}\"");
        match force(loaded.get(&format!("Probe_RunUnhandled_{name}")).expect("bound").clone()) {
            Ok(answer) => wrong.push(format!("{name}: answered {answer:?}, want a refusal naming {want}")),
            Err(error) if !error.to_string().contains(&want) => wrong.push(format!("{name}: {error}, want {want}")),
            Err(_) => {}
        }
    }
    match force(loaded.get("Probe_RunUnhandled_answered").expect("bound").clone()).as_deref() {
        Ok(Val::Nat(n)) if n == &BigUint::from(110u64) => {}
        other => wrong.push(format!("answered: {other:?}, want 110")),
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// An `eff` block may write its interface's namer before its name,
/// `eff x0k/Fs`: the signature names it beside the name and operations,
/// and a block that writes none is its module's own (`eff_namer.gls`). The tags are
/// as before. `FORK.md` divergence 46.
#[test]
fn an_eff_block_names_its_namer_and_one_that_writes_none_is_its_modules() {
    let env = seeded_compiler();
    let source = include_str!("../../tests/fixtures/selfhost/eff_namer.gls");
    let compiled = compile_module(&env, source, "Probe.EffNamer").expect("compile");
    clear_jets();
    let named: Vec<(Option<&str>, &str, Vec<&str>)> = compiled.signature.interfaces.iter()
        .map(|interface| (interface.namer.as_deref(), interface.name.as_str(), interface.ops.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(named, [(Some("x0k"), "Fs", vec!["read"]), (Some("Probe.EffNamer"), "Own", vec!["note"])]);
    assert_eq!(compiled.op_tags.get("read").copied(), Some(0), "{:?}", compiled.op_tags);
    assert_eq!(compiled.op_tags.get("note").copied(), Some(1), "{:?}", compiled.op_tags);
}

/// A record update of a function is refused by the function's name,
/// where the update is written.
///
/// `get_x { x = 7, y = 9 }` parses as a record update of `get_x` (spec 06,
/// RecordUpdate), not as `get_x` applied to a record, and the update is a
/// one-arm constructor match on `get_x`. On a function that match answered
/// a law, not a number, on the divergence-42 seed. The compile now refuses
/// it, and a constructor `match` on a function the same way, naming the
/// function and the call with the record in parentheses. A call written
/// that way, an update of a record a binding or a parameter holds, and a
/// parameter named like a function still compile and answer
/// (`record_update.gls`). `FORK.md` divergence 43.
#[test]
fn a_record_update_of_a_function_is_refused() {
    let env = seeded_compiler();
    let head = "type Pt = { x : Nat, y : Nat }\nlet get_x : Pt → Nat = λ p → match p { | { x, y } → x }\n";
    let mut wrong = Vec::new();
    for (body, want) in [
        (
            "let r_bad : Nat = get_x { x = 7, y = 9 }\n",
            "line 3, column 19: `get_x` is a function, and `get_x { … }` reads it as a record to update (or a `match` on it does) — to pass it a record, write `get_x ({ … })`",
        ),
        ("let r_match : Nat = match get_x { | { x, y } → x }\n", "line 3, column 27: `get_x` is a function"),
    ] {
        let source = format!("{head}{body}");
        match compile_module(&env, &source, "Probe.RecordUpdateFn") {
            Ok(_) => wrong.push(format!("{body:?} compiled")),
            Err(error) if !error.to_string().contains(want) => wrong.push(format!("{body:?}: {error}, want {want}")),
            Err(_) => {}
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/record_update.gls"),
        "Probe.RecordUpdate",
        &[("from_call", 7), ("from_update", 3), ("from_moved", 5), ("from_shadow", 4)],
    );
}

/// A constructor in field-pattern position is a pattern, not a binder.
/// The restricted compiler refuses nested constructor patterns explicitly.
#[test]
fn a_nested_constructor_pattern_is_refused_by_name() {
    let env = seeded_compiler();
    for arms in [
        "| Link head Empty → 1 | _ → 2",
        "| Link head Empty if 1 → 1 | _ → 2",
        "| Link head Empty | Link head tail → 1 | _ → 2",
    ] {
        let source = format!("type Chain =\n  | Empty\n  | Link Nat Chain\n\nlet choose : Chain → Nat = λ value → match value {{ {arms} }}\nlet main : Nat = choose (Link 7 (Link 8 Empty))\n");
        let error = match compile_module(&env, &source, "Probe.Pattern") {
            Ok(_) => panic!("nested constructor pattern silently compiled: {arms}"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains("does not implement a nested constructor pattern"),
            "the refusal must name the unsupported pattern: {error}"
        );
    }
    clear_jets();
}

#[test]
fn explicit_nested_matches_keep_constructor_tests_distinct_from_binders() {
    assert_fixture_answers(
        "type Chain =\n  | Empty\n  | Link Nat Chain\n\nlet choose : Chain → Nat = λ value → match value { | Empty → 0 | Link head rest → match rest { | Empty → head | Link _ _ → 0 } }\nlet empty : Nat = choose Empty\nlet one : Nat = choose (Link 7 Empty)\nlet two : Nat = choose (Link 7 (Link 8 Empty))\n",
        "Probe.Pattern",
        &[("empty", 0), ("one", 7), ("two", 0)],
    );
}

#[test]
fn nested_cons_tail_and_record_field_patterns_are_refused_by_name() {
    let env = seeded_compiler();
    let mut wrong = Vec::new();
    for source in [
        "type Chain =\n  | Nil\n  | Cons Nat Chain\n\nlet choose : Chain → Nat = λ value → match value { | head :: Nil → 1 | _ → 2 }\nlet main : Nat = choose (Cons 7 (Cons 8 Nil))\n",
        "type Chain =\n  | Empty\n  | Link Nat Chain\n\ntype Box = { carried : Chain }\nlet choose : Box → Nat = λ value → match value { | { carried = Empty } → 1 | _ → 2 }\nlet main : Nat = choose ({ carried = Link 7 Empty })\n",
    ] {
        match compile_module(&env, source, "Probe.Pattern") {
            Ok(_) => wrong.push(format!("nested field pattern silently compiled: {source}")),
            Err(error) if error.to_string().contains("does not implement a nested constructor pattern") => {},
            Err(error) => wrong.push(format!("refusal does not name the unsupported pattern: {error}")),
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn cons_and_record_field_binders_keep_their_values() {
    assert_fixture_answers(
        "type NatList =\n  | Nil\n  | Cons Nat NatList\n\ntype Holder = { carried : NatList }\nlet first : NatList → Nat = λ value → match value { | head :: tail → head | _ → 0 }\nlet tail_first : NatList → Nat = λ value → match value { | head :: tail → first tail | _ → 0 }\nlet held_first : Holder → Nat = λ value → match value { | { carried = list } → first list }\nlet empty : Nat = first Nil\nlet one : Nat = first (Cons 7 Nil)\nlet two : Nat = tail_first (Cons 7 (Cons 8 Nil))\nlet held : Nat = held_first ({ carried = Cons 9 Nil })\n",
        "Probe.Pattern",
        &[("empty", 0), ("one", 7), ("two", 8), ("held", 9)],
    );
}

/// An instance with a context is refused by name.
///
/// `instance Eq a => Eq Option { … }` needs the context's dictionary as a
/// parameter of every method, and this compiler resolves a dictionary
/// from a type key read off the first argument, so it cannot pass one.
/// The parser read the context as the instance's type and the rest as
/// members, and the compile failed as `unbound name ``` (upstream's
/// `Core.Option`, `Core.List`, `Core.Pair`, `Core.Result`).
#[test]
fn a_constrained_instance_is_refused_by_name() {
    let env = seeded_compiler();
    let source = "class Size a {\n  size : a → Nat\n}\n\ninstance Size Nat {\n  size = λ count → count\n}\n\ntype Box a =\n  | Box a\n\ninstance Size a => Size Box {\n  size = λ boxed → match boxed { | Box inner → size inner }\n}\n\nlet main : Nat = size 3\n";
    let error = compile_module(&env, source, "Probe.Ctx")
        .expect_err("a constrained instance must not compile");
    assert!(
        error.to_string().contains("does not implement a constrained instance"),
        "the failure must name the construct: {error}"
    );
    clear_jets();
}

/// A class default body is part of the class, not the end of it.
///
/// `tok_skip_to_class_member` walked a member's tokens without counting
/// braces, so `neq : a → a → Bool = λ a b → match … { … }` ended the
/// class at the MATCH's brace; `parse_class_member_names` then ate the
/// class's own brace as the token after it, and every later member
/// arrived at declaration level where `parse_decl` has no production for
/// it. Upstream's own prelude is where that lives — `Core/Nat.gls`,
/// seven defaults across two classes — and it did not compile at all:
/// `the `decl` production could not consume its next token`.
///
/// `third-party/gallowglass/FORK.md` divergence 13 carries the attribution, and also
/// what it does NOT do: a default body is skipped, not compiled, so an
/// instance that leaves a method out still has no method. `Ord Nat`
/// gives `lte` explicitly, which is why this asks that one.
#[test]
fn a_class_default_body_does_not_end_the_class() {
    let root = crate::selfhost::source_root()
        .join("third-party")
        .to_path_buf();
    let env = seeded_compiler();
    let source = std::fs::read_to_string(root.join("gallowglass/prelude/src/Core/Nat.gls"))
        .expect("Core/Nat.gls");
    let text = String::from_utf8(
        compile_module(&env, &source, "Core.Nat").expect("compile").assembler,
    )
    .expect("assembler UTF-8");
    let module = load_module(&text).expect("the module loads");
    let lte = module
        .get("Core_Nat_inst_Ord_Nat_lte")
        .expect("Ord Nat binds the lte it gives explicitly")
        .clone();
    for (m, n, expected) in [(2u32, 3u32, 1u32), (3, 2, 0), (2, 2, 1)] {
        let answer = force(app(
            app(lte.clone(), nat_big(BigUint::from(m))),
            nat_big(BigUint::from(n)),
        ))
        .expect("force");
        match &*answer {
            Val::Nat(got) => assert_eq!(got, &BigUint::from(expected), "lte {m} {n}"),
            other => panic!("lte {m} {n} answered {other:?}"),
        }
    }
    clear_jets();
}

#[test]
fn a_module_is_found_under_the_one_root_list_with_its_roots_label() {
    let root = crate::selfhost::source_root();
    for (module, label, file) in [
        ("Core.List", "prelude", "third-party/gallowglass/prelude/src/Core/List.gls"),
        ("Core.Read", "gls", "substrate/crates/platform/gls/core/read.gls"),
        ("Core.Json", "gls", "substrate/crates/platform/gls/core/json.gls"),
        ("Core.Text.Search", "gls", "substrate/crates/platform/gls/core/text/search.gls"),
    ] {
        assert_eq!(find_module(module, &root), Some((label, root.join(file))), "{module}");
    }
    assert_eq!(find_module("Core.NoSuch", &root), None);
    let closure: Vec<String> = module_closure("use Core.Read { json_read }\n", "Main", &root)
        .expect("it resolves").into_iter().map(|used| used.name).collect();
    assert!(closure.ends_with(&["Core.Read".to_string()]) && closure.contains(&"Core.Nf".to_string()), "{closure:?}");
    assert!(module_closure("use Core.NoSuch { x }\n", "Main", &root).is_err());
}
```

Codegen groups a module's top-level lets before it emits them, in
dependency order: `cg_tarjan_scc` splits the dependency graph into its strongly
connected components, and a component of two or more lets compiles as one
mutual group, its members reading a shared row. What must hold is that the
grouping is the graph's: every component is a group, whole, with its members
in canonical (byte) order; no let is left out of every group; a let that
calls into a cycle without being called back is its own group, not swallowed
into the cycle; and the groups come out dependencies first. A let that no
group names is compiled alone, as a singleton would be, so most modules
cannot tell a broken grouping from a sound one. Only a mutual group can: a
member left out is compiled before its sibling is bound, and refused. A seed whose Tarjan never cleared a popped vertex's on-stack mark emitted the
same bytes as the sound one for every fold and fixture it was tried on
(`third-party/gallowglass/FORK.md`, divergence 47). So the claim is held
twice: a module whose groups call lets already compiled, and lets that follow
a group, compiles and answers; and the compiler's own `cg_tarjan_scc` is
checked against the components of a few hundred generated graphs, edges
pointing backward, forward and at themselves, against a reference computed by
reachability.

<a name="chunk-selfhost-module-gate-2"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// Mutual groups that call lets already compiled compile whole, and a let
/// that follows a group without being called back answers as its own.
#[test]
fn a_mutual_group_after_a_finished_one_compiles_whole() {
    assert_fixture_answers(
        include_str!("../../tests/fixtures/selfhost/scc_groups.gls"),
        "Probe.Scc",
        &[
            ("from_even_4", 1), ("from_even_7", 0), ("from_odd_7", 1), ("from_after_6", 11),
            ("from_one_0", 11), ("from_one_1", 21), ("from_one_2", 30), ("from_one_3", 11),
            ("from_two_2", 11), ("from_count", 3),
        ],
    );
}

/// The components of `edges` by mutual reachability: vertex `v`'s
/// component is every `u` that reaches `v` and that `v` reaches.
fn reference_components(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = edges.len();
    let mut reach = vec![vec![false; n]; n];
    for (v, row) in reach.iter_mut().enumerate() {
        let mut todo = vec![v];
        while let Some(u) = todo.pop() {
            for &w in &edges[u] {
                if !row[w] {
                    row[w] = true;
                    todo.push(w);
                }
            }
        }
        row[v] = true;
    }
    let mut seen = vec![false; n];
    let mut components = Vec::new();
    for v in 0..n {
        if !seen[v] {
            let members: Vec<usize> = (0..n).filter(|&u| reach[v][u] && reach[u][v]).collect();
            for &u in &members {
                seen[u] = true;
            }
            components.push(members);
        }
    }
    components
}

/// `cg_tarjan_scc` answers the dependency graph's components, each
/// member list in byte order, dependencies first, every vertex in exactly
/// one. Graphs come from a fixed xorshift stream, so a failure names a
/// graph that fails again.
#[test]
fn the_scc_pass_groups_every_graph_by_its_components() {
    let env = seeded_compiler();
    let nil = env.get("Compiler_Nil").expect("Compiler_Nil").clone();
    let list = |items: Vec<V>| {
        items.into_iter().rev().fold(nil.clone(), |rest, item| compiler_call(&env, "Compiler_Cons", [item, rest]).expect("cons"))
    };
    let name = |v: usize| format!("Probe.v{v}");
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };
    for case in 0..300 {
        let n = 1 + next(12) as usize;
        let density = 1 + next(4);
        let edges: Vec<Vec<usize>> = (0..n)
            .map(|_| (0..n).filter(|_| next(8) < density).collect())
            .collect();
        let graph = list(
            edges
                .iter()
                .enumerate()
                .map(|(v, out)| {
                    let out = list(out.iter().map(|&w| nat_big(str_nat(&name(w)))).collect());
                    compiler_call(&env, "Compiler_MkPair", [nat_big(str_nat(&name(v))), out]).expect("pair")
                })
                .collect(),
        );
        let answer = compiler_call(&env, "Compiler_cg_tarjan_scc", [graph]).expect("call");
        let groups: Vec<Vec<String>> = list_items(&answer)
            .expect("a list of groups")
            .iter()
            .map(|group| list_items(group).expect("a group").iter().map(|m| name_text(m).expect("a name")).collect())
            .collect();
        let context = format!("case {case}: edges {edges:?}, groups {groups:?}");
        let mut group_of = BTreeMap::new();
        for (at, group) in groups.iter().enumerate() {
            let mut sorted = group.clone();
            sorted.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            sorted.dedup();
            assert_eq!(&sorted, group, "members in byte order, each once; {context}");
            for member in group {
                assert!(group_of.insert(member.clone(), at).is_none(), "{member} in two groups; {context}");
            }
        }
        assert_eq!(group_of.len(), n, "every vertex in a group; {context}");
        for members in reference_components(&edges) {
            let mut want: Vec<String> = members.iter().map(|&v| name(v)).collect();
            want.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            assert_eq!(groups[group_of[&want[0]]], want, "a component is one group; {context}");
        }
        for (v, out) in edges.iter().enumerate() {
            for &w in out {
                assert!(group_of[&name(w)] <= group_of[&name(v)], "{} depends on {}, so comes after; {context}", name(v), name(w));
            }
        }
    }
    clear_jets();
}
```

The graph those groups come from has an edge from a let to another only
where the let's body references it: a name a binder inside the body
introduces is the binder's, not the top-level let that happens to share
it. A lambda parameter, a `let` binder or a match arm's variable spelled
like a later let is no edge to that let. Read as one, it joins the two
into a mutual group that compiles where its first member stands, before
the lets defined between them are bound, and the compile is refused with
an unbound name for one of those (`third-party/gallowglass/FORK.md`,
divergence 49). Each pair below shadows a later let in one binder form,
with the helper that later let calls defined between them.

<a name="chunk-selfhost-module-gate-3"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// A binder spelled like a later let is no dependency on it: each later
/// let compiles after the helper defined before it, and answers.
#[test]
fn a_binder_that_shadows_a_later_let_is_no_dependency_on_it() {
    let source = "external mod Reaver.BPLAN {\n  add : Nat -> Nat -> Nat\n}\n\
        let by_param = fn later -> later\n\
        let by_let = fn n -> let tail = n in tail\n\
        let by_arm = fn n -> match n { | 0 -> 0 | rest -> rest }\n\
        let helper = fn n -> Reaver.BPLAN.add n 1\n\
        let later = fn n -> by_param (helper n)\n\
        let tail = fn n -> by_let (helper n)\n\
        let rest = fn n -> by_arm (helper n)\n\
        let from_later = later 4\n\
        let from_tail = tail 6\n\
        let from_rest = rest 8\n";
    assert_fixture_answers(source, "Probe.Shadow", &[("from_later", 5), ("from_tail", 7), ("from_rest", 8)]);
}
```

A lambda in a let's body is lifted to a law of its own, and the law it
came from is not its slot 0. A call to the enclosing let inside it is a
capture: the lifted law takes the enclosing law's self as one more
leading argument, as a match arm's lifted law already does, and the call
reads that slot. Without it the name was looked up among the globals,
where the let being compiled is not yet bound, and the compile was
refused (`unbound name count`) unless a match arm sat between the body
and the lambda (divergence 50). A continuation a `Request` holds is the
common case.

<a name="chunk-selfhost-module-gate-4"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// A lambda the let's body holds directly may call the let itself, with
/// a free local beside it, and through a further lambda inside it.
#[test]
fn a_lifted_lambda_calls_the_let_that_holds_it() {
    let source = "type Step =\n  | Done Nat\n  | Request Nat (Nat -> Step)\n\
        let count = fn n acc -> Request n (fn v -> match v { | 0 -> Done acc | m -> count m acc })\n\
        let nested = fn n -> Request n (fn v -> match v { | 0 -> Done 9 | m -> (fn w -> nested w) m })\n\
        let drive = fn s -> match s { | Done r -> r | Request n k -> drive (k n) }\n\
        let from_count = drive (count 3 41)\n\
        let from_nested = drive (nested 2)\n";
    assert_fixture_answers(source, "Probe.Lifted", &[("from_count", 41), ("from_nested", 9)]);
}
```

A module defines each top-level name once. Two lets of one name, or a let
named like one of the module's constructors (a record type's constructor
is the type's own name), bind the same `Module.name`. The compiler kept
whichever it emitted first and dropped the other without a word, so which
definition a use named turned on the order the bindings were emitted in.
The second definition is refused, naming both places
(`third-party/gallowglass/FORK.md`, divergence 51). A let named like an
external item or an effect operation is no duplicate: those bind under
their own module's or effect's name (`Reaver.BPLAN.add`,
`Probe.Apart.Ping.ping`), the resolver reads a bare use of the name as the
let, and the external item stays reachable qualified.

<a name="chunk-selfhost-module-gate-5"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// A second definition of a name, by a let or against a constructor, is
/// refused at the second, naming the first.
#[test]
fn a_name_defined_twice_is_refused_naming_both_places() {
    let env = seeded_compiler();
    let mut wrong = Vec::new();
    for (source, want) in [
        ("let f = fn x -> x\nlet main = f 1\nlet f = fn x -> 7\n", "line 3, column 5: `f` is defined twice, first at line 1, column 5"),
        ("type T =\n  | Foo\n  | Bar\nlet Foo = 1\nlet main = Foo\n", "line 4, column 5: `Foo` is defined twice, first at line 2, column 5"),
        ("type P = { px : Nat }\nlet P = 1\n", "line 2, column 5: `P` is defined twice, first at line 1, column 6"),
    ] {
        match compile_module(&env, source, "Probe.Twice") {
            Ok(_) => wrong.push(format!("{source:?} compiled")),
            Err(error) if !error.to_string().contains(want) => wrong.push(format!("{source:?}: {error}, want {want}")),
            Err(_) => {}
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A let named like an external item and a let named like an effect
/// operation compile, and a bare use of each name is the let.
#[test]
fn a_let_named_like_an_external_item_or_an_operation_is_no_duplicate() {
    let source = "external mod Reaver.BPLAN {\n  add : Nat -> Nat -> Nat\n}\n\
        eff Ping {\n  ping : Nat -> Nat\n}\n\
        let add = fn a b -> a\n\
        let ping = fn n -> Reaver.BPLAN.add n 1\n\
        let from_add = add 5 6\n\
        let from_ping = ping 3\n";
    assert_fixture_answers(source, "Probe.Apart", &[("from_add", 5), ("from_ping", 4)]);
}
```

A let may call a let defined below it. The groups are emitted in
dependency order, as spec 02 §2.3 says: the walk over the source reaches
a group at its first member, and before compiling it, compiles every
group it depends on that is not yet compiled, each after its own
dependencies; a group compiled ahead of its place is passed over when the
walk reaches it. A module whose lets only call lets above them, or inside
their own group, compiles exactly as it did when the groups were emitted
in source order, every byte the same. What changes is what was refused:
a plain forward reference was `unbound name` for the let below, and so
was any let a mutual group's members called that stood below the group's
first member (`third-party/gallowglass/FORK.md`, divergence 52). Which
definition a use names does not move with the order: the resolver has
already read a bare name as the module's own let, above it or below, and
a name the module defines twice is refused before any let compiles. A
name no let binds is refused as before, located where it stands, even
when the let holding it is compiled ahead of its place.

<a name="chunk-selfhost-module-gate-6"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// A let calls a let defined below it, which calls one below it in turn;
/// a value let may stand above all three, and a bare use above a let
/// named like an external item is the let.
#[test]
fn a_let_calls_a_let_defined_below_it() {
    let source = "external mod Reaver.BPLAN {\n  add : Nat -> Nat -> Nat\n}\n\
        let from_first = first 4\n\
        let from_add = add 5 6\n\
        let first = fn x -> second (Reaver.BPLAN.add x 1)\n\
        let second = fn y -> third y\n\
        let third = fn z -> Reaver.BPLAN.add z 10\n\
        let from_third = third 1\n\
        let add = fn a b -> a\n";
    assert_fixture_answers(source, "Probe.Forward", &[("from_first", 15), ("from_add", 5), ("from_third", 11)]);
}

/// The members of a mutual group call a let defined below the group.
#[test]
fn a_mutual_group_calls_a_let_defined_below_it() {
    let source = "external mod Reaver.BPLAN {\n  add : Nat -> Nat -> Nat\n}\n\
        let even = fn n -> match n { | 0 -> mark 1 | m -> odd m }\n\
        let odd = fn n -> match n { | 0 -> mark 0 | m -> even m }\n\
        let mark = fn b -> Reaver.BPLAN.add b 10\n\
        let from_even = even 4\n\
        let from_odd = odd 4\n";
    assert_fixture_answers(source, "Probe.MutualBelow", &[("from_even", 11), ("from_odd", 10)]);
}

/// A name no let binds is refused where it stands, though the let that
/// holds it compiles ahead of its place for the let above it; a forward
/// reference to a name defined twice is refused for the duplicate, not
/// bound to either definition.
#[test]
fn a_forward_reference_binds_nothing_the_module_does_not_define_once() {
    let env = seeded_compiler();
    let mut wrong = Vec::new();
    for (source, want) in [
        ("let first = fn x -> second x\nlet second = fn y -> missing y\n", "line 2, column 22: unbound name `missing`"),
        ("let main = f 1\nlet f = fn x -> x\nlet f = fn x -> 7\n", "line 3, column 5: `f` is defined twice, first at line 2, column 5"),
    ] {
        match compile_module(&env, source, "Probe.Unbound") {
            Ok(_) => wrong.push(format!("{source:?} compiled")),
            Err(error) if !error.to_string().contains(want) => wrong.push(format!("{source:?}: {error}, want {want}")),
            Err(_) => {}
        }
    }
    clear_jets();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
```

## Compiling a cog: the bundle a host runs

A module is not yet something a host can drive. What `EffectDriver` starts is
a **bundle** — the entry law already applied to the two functions that give an
effect its shape: `_reify`, which turns a `(tag, arg, continuation)` triple
into an `Effect`, and `_kroot`, the root continuation that wraps a finished
value in `Value`. Cog sources written for a host declare those themselves;
sources written as plain modules do not, so a preamble declares them. It is the
same text the retired Python lane appended to every such source, and it has to
stay the same text: the pinned bundles are applied to what it compiles to.

The preamble is compiled once, as a module of its own (`Drive`), and a bundle
binds `_reify` and `_kroot` from there. Appended to each source, it was
compiled again with every cog: about 13 ms of a 19 ms one-line cog compile on
a resident compiler (arca, 2026-10-09). A law is named by its own binder and
not by its module, so `Drive__reify` is the same value a cog's module bound as
`<Module>__reify`, and the bundles are the same bytes.

<a name="chunk-compile-cog"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-cog`</sub>

```rust {#compile-cog}
/// The `Drive` type and the two functions a host binds around an entry point,
/// compiled as the module `DRIVE_MODULE` (`compile_drive`).
pub const DRIVE_PREAMBLE: &str = "type Drive =\n  | Effect Nat Nat Nat\n  | Value Nat\n\nlet _reify : Nat -> Nat -> Nat -> Drive\n  = fn tag arg k -> Effect tag arg k\n\nlet _kroot : Nat -> Nat -> Drive\n  = fn d v -> Value v\n";

/// The module the drive preamble is compiled as.
pub const DRIVE_MODULE: &str = "Drive";

/// A reifier and a root continuation: what a bundle applies its entry to.
#[derive(Clone, Debug)]
pub struct Drive {
    reify: V,
    kroot: V,
}

/// Compile the drive preamble as its own module and take its two functions.
pub fn compile_drive(env: &Env) -> Result<Drive, EvalError> {
    drive_of(compile_module(env, DRIVE_PREAMBLE, DRIVE_MODULE)?.assembler)
}

/// The two functions of the drive preamble's compiled module.
fn drive_of(assembler: Vec<u8>) -> Result<Drive, EvalError> {
    let bindings = load_assembler(DRIVE_MODULE, assembler)?;
    Ok(Drive {
        reify: module_binding(DRIVE_MODULE, &bindings, "_reify")?,
        kroot: module_binding(DRIVE_MODULE, &bindings, "_kroot")?,
    })
}

/// `module`'s binding of `name`, under its qualified name.
fn module_binding(module: &str, bindings: &Env, name: &str) -> Result<V, EvalError> {
    bindings
        .get(&format!("{}_{}", module.replace('.', "_"), name))
        .cloned()
        .ok_or_else(|| EvalError::InvalidInput {
            context: "compiled cog",
            detail: format!("{module} has no binding {name}"),
        })
}

/// A compiled cog module: everything it bound, under its own qualified
/// names, plus the effect tags a host must speak to drive any of them and
/// the signature that names each tag's interface.
///
/// A module is compiled once and asked for bundles many times — the four
/// `Strategies` entries are four bundles out of one compile — so the
/// bindings are kept rather than the single entry a caller asked about.
#[derive(Debug)]
pub struct CompiledCogModule {
    pub module: String,
    pub bindings: Env,
    pub op_tags: BTreeMap<String, u64>,
    pub signature: Signature,
    drive: Drive,
}

impl CompiledCogModule {
    /// This module's `entry`, applied to its reifier and root continuation.
    pub fn bundle(&self, entry: &str) -> Result<V, EvalError> {
        let entry = module_binding(&self.module, &self.bindings, entry)?;
        Ok(app(app(entry, self.drive.reify.clone()), self.drive.kroot.clone()))
    }
}

/// Load the compiler seed and arm its jets.
///
/// The jets are keyed by pin id, so they bind to the laws of *this* seed and
/// no other; a seed whose compiler laws have drifted simply fails to bind and
/// says which. Compilation without them is minutes rather than seconds, so a
/// missing jet is an error here and not a quiet slowdown. They join whatever
/// the thread already has registered — a host running bodies has armed
/// `Core.Read`'s jets (`jets::arm_runtime_jets`) before its first compile, and
/// those stay armed across it.
pub fn compiler_environment(seed: &str) -> Result<Env, EvalError> {
    let env = load_module(seed).map_err(|error| EvalError::InvalidInput {
        context: "compiler seed",
        detail: error.to_string(),
    })?;
    let registered = crate::jets::register_for_module(&env);
    if !registered.missing.is_empty() {
        return Err(EvalError::InvalidInput {
            context: "compiler seed",
            detail: format!("compiler jets did not bind: {:?}", registered.missing),
        });
    }
    set_jet_mode(JetMode::On);
    Ok(env)
}

/// Compile one cog source into a module a host can take bundles from, with
/// the drive preamble compiled beside it.
pub fn compile_cog(
    env: &Env,
    source: &str,
    module: &str,
) -> Result<CompiledCogModule, EvalError> {
    load_cog_module(module, compile_module(env, source, module)?, &compile_drive(env)?)
}

/// Compile a cog source that `use`s other modules, with nothing remembered:
/// each module of `uses` (the closure, in `module_closure`'s order), then
/// the source, linked ([`linked_set`]) and loaded as one program, and the drive
/// preamble.
/// It is `CogCompiler`'s linked compile without the cache, and without the
/// loading scope the cache compiles under, so its steps are charged to the
/// segment the caller holds open — which is what a benchmark of a Servitor
/// body compile needs (`compile_profile --bench`).
pub fn compile_cog_in_set(
    env: &Env,
    source: &str,
    module: &str,
    uses: &[(&str, &str)],
) -> Result<CompiledCogModule, EvalError> {
    let mut used = Vec::new();
    for (name, text) in uses {
        used.push((*name, compile_module_in_set(env, text, name, &direct_uses(text, uses))?));
    }
    let own = compile_module_in_set(env, source, module, &direct_uses(source, uses))?;
    load_cog_module(module, linked_set(module, own, used)?, &compile_drive(env)?)
}

/// Loading retained assembler reconstructs the same bindings as a fresh
/// compile. A module that binds its own `_reify` drives with its own
/// `_reify` and `_kroot`; any other with `drive`.
fn load_cog_module(module: &str, compiled: CompiledModule, drive: &Drive) -> Result<CompiledCogModule, EvalError> {
    let bindings = load_assembler(module, compiled.assembler)?;
    let drive = match module_binding(module, &bindings, "_reify") {
        Ok(reify) => Drive { reify, kroot: module_binding(module, &bindings, "_kroot")? },
        Err(_) => drive.clone(),
    };
    Ok(CompiledCogModule {
        module: module.to_string(),
        bindings,
        op_tags: compiled.op_tags,
        signature: compiled.signature,
        drive,
    })
}

/// A module's assembler text, loaded.
fn load_assembler(module: &str, assembler: Vec<u8>) -> Result<Env, EvalError> {
    let assembler = String::from_utf8(assembler).map_err(|error| EvalError::InvalidInput {
        context: "compiled cog",
        detail: format!("{module} emitted non-UTF-8 assembler: {error}"),
    })?;
    load_module(&assembler).map_err(|error| EvalError::InvalidInput {
        context: "compiled cog",
        detail: format!("loading {module}: {error}"),
    })
}
```

Two callers share this. `compile_cogs` dumps the bundle to the pinned
`*.dump.json` a host loads without compiling anything; `vm_server` runs it
directly, on the drives whose source no pin covers. They used to be a native
path and a Python one, and the whole point of the pins was that the two agreed
— now there is one path and the pins are a cache of it.

## Linking a set: each operation takes the program's tag

The compiler numbers a module's operations from 0, in the order its `eff`
blocks declare them, and bakes each number into that operation's law:
`Module_Eff_op` is a law of three arguments that calls the dispatch it is
handed with its tag, `(((_2 tag) _1) _3)`. A module compiled alone has no
other numbering to use. Linked into a program, though, a used module's
`issue` at 0 is whatever the program numbered 0, often another interface's
operation. A host reads tags by the program's signature, so that operation
would be performed in `issue`'s place, and nothing would say so.

So the tags are decided when the set is linked, not when each module is
compiled. The program's table is the main module's interfaces in its order,
then each used module's, in load order. An interface that two modules
declare is one interface, matched by pin. An operation a used module
declares for an interface the table already holds, and the table lacks, is
appended to that interface. Every module's operation laws are then given
that table's tag for their interface and operation (`retagged`). A
module whose tags do not move is left as it was compiled, which is every
module that declares no `eff`, so a program whose used modules declare none
links to the same bytes as before.

`retagged` also takes a table it did not make. A REPL session's forms
are numbered by the session's table (`x0k:implementation/platform/repl-compile`),
and a shipped module a form uses is linked to that table. There, an
operation the table does not hold is refused by name, interface and pin.
It is never left at a number that names something else.

The rewrite reads only the one line the compiler emits for each operation
law, `(#bind Module_Eff_op (#law name (_0 _1 _2 _3) (((_2 tag) _1) _3)))`.
A law of any other shape is refused by name, so if the compiler ever emits
these laws differently, linking fails loudly instead of misrouting. One
thing the rewrite cannot reach is a module's own handler. Its dispatch
law (`<hint>_dispatch`) compares the tag it is handed against the numbers
the module was compiled with, deep inside a ladder of laws. A module that
handles operations itself is therefore refused when its tags would move.
It links where they stay, as the main module of a program whose used
modules add nothing to its interfaces.

<a name="chunk-link-tags"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#link-tags`</sub>

```rust {#link-tags}
/// The effect table of a program linked from a main module whose signature
/// is `main` and the modules it uses, `used`, in load order: `main`'s
/// interfaces in its order, then each used module's not already held, by
/// pin. An operation a used module declares for an interface already held,
/// and the table lacks, is appended to that interface's operations.
pub fn linked_table<'a>(main: &Signature, used: impl IntoIterator<Item = &'a Signature>) -> Signature {
    let mut interfaces = main.interfaces.clone();
    for interface in used.into_iter().flat_map(|signature| &signature.interfaces) {
        match interfaces.iter_mut().find(|held| held.pin == interface.pin) {
            Some(held) => {
                let missing: Vec<String> = interface.ops.iter().filter(|op| !held.ops.contains(op)).cloned().collect();
                held.ops.extend(missing);
            }
            None => interfaces.push(interface.clone()),
        }
    }
    Signature { interfaces }
}

/// `assembler`, the compiled text of `module`, whose signature is `own`,
/// with each operation law's tag the one `table` gives that operation's
/// interface (by pin) and name. Refused, naming what it names, when
/// `table` holds no such operation, when the module handles operations
/// itself and a tag would move, or when an operation law is not the shape
/// the compiler emits.
pub fn retagged(assembler: Vec<u8>, module: &str, own: &Signature, table: &Signature) -> Result<Vec<u8>, EvalError> {
    let refused = |detail: String| EvalError::InvalidInput { context: "linking", detail };
    let mut moved: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (tag, interface, op) in own.effects() {
        let held = table.effects().find(|(_, held, held_op)| held.pin == interface.pin && *held_op == op);
        let Some((to, _, _)) = held else {
            let named = interface.namer.as_ref().map_or_else(|| interface.name.clone(), |namer| format!("{namer}/{}", interface.name));
            return Err(refused(format!(
                "{module} declares the operation {named}.{op} (interface {}), which the program's effect table does not hold",
                interface.pin)));
        };
        if to != tag {
            moved.insert(format!("{}_{}_{op}", module.replace('.', "_"), interface.name), (tag, to));
        }
    }
    if moved.is_empty() {
        return Ok(assembler);
    }
    let text = String::from_utf8(assembler)
        .map_err(|error| refused(format!("{module} emitted non-UTF-8 assembler: {error}")))?;
    if handles_operations(&text) {
        return Err(refused(format!(
            "{module} handles operations itself, and its handlers' tags cannot move with its operations' \
             (its {} would)", moved.keys().next().expect("one moved"))));
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let bound = line.strip_prefix("(#bind ").and_then(|rest| rest.split_once(' '));
        let Some((symbol, (from, to))) = bound.and_then(|(symbol, _)| moved.remove_entry(symbol)) else {
            out.push_str(line);
            continue;
        };
        let law = format!(" (_0 _1 _2 _3) (((_2 {from}) _1) _3)))");
        let name = line.trim_end().strip_prefix(&format!("(#bind {symbol} (#law "))
            .and_then(|rest| rest.strip_suffix(&law))
            .filter(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
            .ok_or_else(|| refused(format!("{symbol} is not the operation law the linker rewrites: {}", line.trim_end())))?;
        out.push_str(&format!("(#bind {symbol} (#law {name} (_0 _1 _2 _3) (((_2 {to}) _1) _3)))\n"));
    }
    if let Some(symbol) = moved.keys().next() {
        return Err(refused(format!("{module}'s text binds no operation law {symbol}")));
    }
    Ok(out.into_bytes())
}

/// Whether compiled text holds a handler's dispatch law, a law named
/// `<hint>_dispatch`.
fn handles_operations(text: &str) -> bool {
    text.match_indices("(#law ").any(|(at, opening)| {
        let digits: String = text[at + opening.len()..].chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<BigUint>().is_ok_and(|name| name.to_bytes_le().ends_with(b"_dispatch"))
    })
}

/// One program from the main module `module`, compiled as `own`, and the
/// modules it uses, each compiled alone, in load order: each one's
/// operations retagged to the program's table, their texts joined, and
/// that table its signature.
fn linked_set(module: &str, own: CompiledModule, used: Vec<(&str, CompiledModule)>) -> Result<CompiledModule, EvalError> {
    let table = linked_table(&own.signature, used.iter().map(|(_, compiled)| &compiled.signature));
    let mut program = String::new();
    for (name, compiled) in used {
        join_assembler(&mut program, &retagged(compiled.assembler, name, &compiled.signature, &table)?, name)?;
    }
    join_assembler(&mut program, &retagged(own.assembler, module, &own.signature, &table)?, module)?;
    Ok(CompiledModule { assembler: program.into_bytes(), op_tags: effect_op_tags(&table), signature: table })
}
```

These hold for each path that links a set. A used module's operations
take the program's tags, and its interfaces join the program's signature.
Two used modules never share a tag. A set whose modules declare no
interface links to the bytes it always did. Each refusal names what it
refuses.

<a name="chunk-selfhost-module-gate-7"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-module-gate` · continues</sub>

```rust {#selfhost-module-gate}
/// The tag each operation law named in `symbols` hands its dispatch, read
/// by applying it to an argument, a dispatch that answers the tag it is
/// handed, and a continuation.
fn tags_of(bindings: &Env, symbols: &[&str]) -> Vec<u64> {
    let dispatch = load_module("@boot\n(#bind Tagged (#law 1 (_0 _1 _2 _3) _1))\n").expect("the dispatch loads")["Tagged"].clone();
    symbols.iter().map(|symbol| {
        let law = bindings.get(*symbol).unwrap_or_else(|| panic!("{symbol} is bound")).clone();
        match &*force(app(app(app(law, crate::value::nat_u(7)), dispatch.clone()), crate::value::nat_u(0))).expect("answers") {
            Val::Nat(n) => u64::try_from(n).expect("a tag"),
            other => panic!("{symbol} answered {other:?}"),
        }
    }).collect()
}

/// Each interface of a signature as `(namer, name, ops)`.
fn named(signature: &Signature) -> Vec<(Option<&str>, &str, Vec<&str>)> {
    signature.interfaces.iter()
        .map(|interface| (interface.namer.as_deref(), interface.name.as_str(), interface.ops.iter().map(String::as_str).collect()))
        .collect()
}

const LIB_WALK: &str = "eff Mine {\n  ping : Nat -> Nat\n}\n\neff x0k/Machine {\n  issue : Nat -> Nat\n  wait : Nat -> Nat\n}\n\n\
                        let call : Nat -> Nat\n  = fn n -> t <- issue n in p <- ping t in pure p\n";

#[test]
fn a_used_modules_operations_take_the_programs_tags_and_its_interfaces_join_the_programs() {
    let env = seeded_compiler();
    let main = "use Probe.Lib\n\neff x0k/Machine {\n  issue : Nat -> Nat\n  check : Nat -> Nat\n}\n\n\
                let go : Nat -> Nat\n  = fn n -> Probe.Lib.call n\n";
    let cog = compile_cog_in_set(&env, main, "Probe.Main", &[("Probe.Lib", LIB_WALK)]).expect("the set links");
    let symbols = ["Probe_Main_Machine_issue", "Probe_Lib_Machine_issue", "Probe_Lib_Machine_wait", "Probe_Lib_Mine_ping"];
    assert_eq!(tags_of(&cog.bindings, &symbols), [0, 0, 2, 3],
        "the used module's issue is the program's issue, its wait joins the program's Machine, and its own interface follows");
    assert_eq!(named(&cog.signature), [
        (Some("x0k"), "Machine", vec!["issue", "check", "wait"]),
        (Some("Probe.Lib"), "Mine", vec!["ping"]),
    ]);
    let (interface, op) = cog.signature.effect(3).expect("tag 3 is named");
    assert_eq!((interface.pin.as_str(), op), (crate::signature::interface_pin("Probe.Lib", "Mine", &["ping"]).unwrap().as_str(), "ping"));
    assert_eq!(cog.op_tags.get("ping"), Some(&3));
    clear_jets();
}

/// A main module with no `eff` of its own, using a module that declares the
/// machine's two interfaces as the Servitor's walker does, and one that
/// declares another.
#[test]
fn two_used_modules_declaring_different_interfaces_never_share_a_tag() {
    let env = seeded_compiler();
    let alpha = "eff Alpha {\n  a1 : Nat -> Nat\n  a2 : Nat -> Nat\n}\n\nlet ask : Nat -> Nat = fn n -> a1 n\n";
    let walker = "eff x0k/Machine {\n  issue : Nat -> Nat\n}\n\neff x0k/Reduce {\n  reduce : Nat -> Nat\n  apply : Nat -> Nat\n}\n\n\
                  let go : Nat -> Nat = fn n -> issue n\n";
    let main = "use Probe.Alpha\nuse Probe.Walker\n\nlet run : Nat -> Nat = fn n -> Probe.Walker.go n\n";
    let cog = compile_cog_in_set(&env, main, "Probe.Main", &[("Probe.Alpha", alpha), ("Probe.Walker", walker)]).expect("the set links");
    let symbols = ["Probe_Alpha_Alpha_a1", "Probe_Alpha_Alpha_a2", "Probe_Walker_Machine_issue", "Probe_Walker_Reduce_reduce", "Probe_Walker_Reduce_apply"];
    assert_eq!(tags_of(&cog.bindings, &symbols), [0, 1, 2, 3, 4]);
    let machine = crate::signature::interface_pin("x0k", "Machine", &["issue"]).unwrap();
    assert_eq!(cog.signature.effect(2).map(|(interface, op)| (interface.pin.clone(), op)), Some((machine, "issue")), "issue routes by the machine's pin");
    clear_jets();
}

#[test]
fn a_set_whose_modules_declare_no_interface_links_to_the_bytes_it_always_did() {
    let env = seeded_compiler();
    let lib = compile_module(&env, "let twice : Nat -> Nat = fn n -> n\n", "Probe.Lib").expect("compiles");
    let walk = compile_module(&env, LIB_WALK, "Probe.Lib").expect("compiles");
    assert_eq!(retagged(lib.assembler.clone(), "Probe.Lib", &lib.signature, &walk.signature).expect("links"), lib.assembler);
    assert_eq!(retagged(walk.assembler.clone(), "Probe.Lib", &walk.signature, &walk.signature).expect("links"), walk.assembler,
        "a module whose tags do not move is left as compiled");
    clear_jets();
}

#[test]
fn an_operation_the_table_does_not_hold_is_refused_naming_it_and_its_pin() {
    let env = seeded_compiler();
    let walk = compile_module(&env, LIB_WALK, "Probe.Lib").expect("compiles");
    let table = Signature { interfaces: walk.signature.interfaces[1..].to_vec() };
    let refused = retagged(walk.assembler, "Probe.Lib", &walk.signature, &table).expect_err("Mine is not in the table");
    let pin = &walk.signature.interfaces[0].pin;
    assert!(refused.to_string().contains(&format!("Probe.Lib declares the operation Probe.Lib/Mine.ping (interface {pin})")), "{refused}");
    clear_jets();
}

#[test]
fn a_module_that_handles_operations_itself_is_refused_when_its_tags_would_move() {
    let env = seeded_compiler();
    let source = "eff Mine {\n  poke : Nat -> Nat\n  peek : Nat -> Nat\n}\n\nlet go : Nat -> Nat\n  = fn n -> a <- poke n in b <- peek a in pure b\n\n\
                  let held : Nat -> Nat = fn n -> handle (go n) {\n  | return x -> x\n  | peek x k -> k 9\n}\n";
    let module = compile_module(&env, source, "Probe.Lib").expect("compiles");
    assert_eq!(retagged(module.assembler.clone(), "Probe.Lib", &module.signature, &module.signature).expect("its tags stay"), module.assembler);
    let machine = compile_module(&env, "eff x0k/Machine {\n  issue : Nat -> Nat\n}\n", "Probe.Main").expect("compiles");
    let table = linked_table(&machine.signature, [&module.signature]);
    let refused = retagged(module.assembler, "Probe.Lib", &module.signature, &table).expect_err("its handler's tags cannot move");
    assert!(refused.to_string().contains("Probe.Lib handles operations itself"), "{refused}");
    clear_jets();
}

#[test]
fn an_operation_law_of_another_shape_is_refused_naming_it() {
    let env = seeded_compiler();
    let walk = compile_module(&env, LIB_WALK, "Probe.Lib").expect("compiles");
    let text = String::from_utf8(walk.assembler).expect("UTF-8");
    let reshaped = text.replace("(((_2 0) _1) _3)))", "(((_2 0) _3) _1)))");
    assert_ne!(reshaped, text, "ping's law was reshaped");
    let table = Signature { interfaces: walk.signature.interfaces.iter().rev().cloned().collect() };
    let refused = retagged(reshaped.into_bytes(), "Probe.Lib", &walk.signature, &table).expect_err("the shape moved");
    assert!(refused.to_string().contains("Probe_Lib_Mine_ping is not the operation law the linker rewrites"), "{refused}");
    clear_jets();
}
```

## One cache, wherever we compile

The evaluator's existing compile request may require a compilation recipe.
The recipe is the shared `CogRequest` digest of the source, module, entries,
complete imported module names/content and compiler image identity. The server
compares it against the module bytes and loaded image it actually hands to the
compiler, before compiling or installing the body, then includes that recipe
in its response. A bound client refuses a missing or different response recipe;
an older evaluator cannot silently ignore the expectation. An ordinary unbound
compile keeps its pinned-artifact fast path. A recipe-bound compile closes and
checks the actual inputs and uses the shared compilation cache.

This is a consistency check on compilation inputs, not an artifact-admission
fact or a grant. Declared source references and durable implementation bindings
retain their existing contracts.


A compile costs seconds to minutes, and the same
`(seed, source, module, entry)` is asked for again and again: the pin gate
re-verifies eight triples on every commit, a `vm_server` re-answers a drive
whose cog no pin covers, a harness compiles the same fold in four suites.
`CogCompiler` is the surface all of them go through. It holds the seed, keeps
one content-addressed directory of answers, and **arms the compiler only when
something misses**.

Laziness is the point rather than a refinement. Loading the 1.2 MB image and
binding its jets walks every top-level name, and the compile after it is
essentially the whole cost of verifying pins on a tree where nothing changed —
`tools/compile-cogs.sh --verify` needed 182.8 s to recompile eight unchanged
triples. A run that hits on all eight never opens the image.

What is stored is the bundle's dump **as bytes**, not as a
`serde_json::Value`. `compile_cogs` writes exactly those bytes as the pin, so
a cache that re-serialised a parsed value on the way out would be resting the
pin's byte-identity on a JSON round trip being byte-preserving. Stored as it
will be written, a hit and a fresh compile are the same bytes by construction.

<a name="chunk-cog-cache"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache`</sub>

```rust {#cog-cache}
/// One compiled entry as the cache remembers it: the bundle's dump bytes,
/// and the effect tags and signature of the module it came from.
pub struct CachedBundle {
    pub dump: Vec<u8>,
    pub op_tags: BTreeMap<String, u64>,
    pub signature: Signature,
    /// The bytes the runs that produced it built (`eval::memory_spent`),
    /// which a hit charges in their place (`eval::charge_memory`).
    pub built: u64,
    /// The compiled value itself, on the one path that has no dump bytes to
    /// carry it: a bundle the codec refused. `dump` is empty there, nothing
    /// is stored, and `value` answers from here.
    live: Option<V>,
}

impl CachedBundle {
    /// Bytes remembered under a key that are not a bundle: a derivation the
    /// cache keeps beside the compiles it rests on.
    pub(crate) fn of_bytes(dump: Vec<u8>) -> CachedBundle {
        CachedBundle { dump, op_tags: BTreeMap::new(), signature: Signature::default(), built: 0, live: None }
    }

    /// Take the dump once, so the cache and the caller hold the same bytes.
    ///
    /// A bundle the codec refuses — nesting past `MAX_FULL_DUMP_DEPTH` is the
    /// way that happens — is **not** an error. The uncached path this cache
    /// replaced installed such a bundle and ran it, and a cache is not
    /// allowed to turn a compile that worked into a compile that fails. It
    /// comes back live and unstorable, with a tripwire, because the callers
    /// that need the bytes (`compile_cogs` writing a pin) fail a moment later
    /// on their own terms and should be able to say why.
    pub fn of(bundle: &V, op_tags: &BTreeMap<String, u64>, signature: &Signature) -> CachedBundle {
        let dumped = crate::codec::dump_full(bundle).and_then(|dump| {
            serde_json::to_vec(&dump).map_err(|error| EvalError::InvalidInput {
                context: "cog cache",
                detail: format!("serialising a bundle dump: {error}"),
            })
        });
        match dumped {
            Ok(dump) => CachedBundle { dump, op_tags: op_tags.clone(), signature: signature.clone(), built: 0, live: None },
            Err(error) => {
                // Incident test: `a_bundle_the_codec_refuses_still_answers`.
                #[cfg(feature = "observability")]
                tracing::warn!(
                    activity.type = "obs.tripwire",
                    tripwire = "cog_cache.dump_refused",
                    error = %error,
                    "a compiled bundle would not dump; answering it uncached"
                );
                #[cfg(not(feature = "observability"))]
                let _ = &error;
                CachedBundle {
                    dump: Vec::new(),
                    op_tags: op_tags.clone(),
                    signature: signature.clone(),
                    built: 0,
                    live: Some(bundle.clone()),
                }
            }
        }
    }

    /// Whether there are bytes worth remembering. A live-only answer has
    /// none, and writing its empty dump would turn one refused dump into a
    /// cache entry every later reader has to trip over.
    fn storable(&self) -> bool {
        !self.dump.is_empty()
    }

    /// The bytes, for a caller that is going to write them somewhere — a pin,
    /// a manifest hash. A live-only answer refuses here, which is where the
    /// hard failure a refused dump used to cause belongs: running such a
    /// bundle is fine, writing nothing and calling it a pin is not.
    pub fn bytes(&self) -> Result<&[u8], EvalError> {
        if self.storable() {
            return Ok(&self.dump);
        }
        Err(EvalError::InvalidInput {
            context: "cog cache",
            detail: "a compiled bundle would not dump; there are no bytes to write".to_string(),
        })
    }

    /// The bundle itself. A cog's spine is thousands of nodes deep, so the
    /// parse lifts serde_json's recursion limit — the reader `vm_server` has
    /// always used on this file.
    pub fn value(&self) -> Result<V, EvalError> {
        if let Some(live) = &self.live {
            return Ok(live.clone());
        }
        let mut deserializer = serde_json::Deserializer::from_slice(&self.dump);
        deserializer.disable_recursion_limit();
        let node: serde_json::Value = serde::Deserialize::deserialize(&mut deserializer)
            .map_err(|error| EvalError::InvalidInput {
                context: "cog cache",
                detail: format!("reading a bundle dump: {error}"),
            })?;
        crate::codec::load_full(&node)
    }
}
```

The key covers the **question**, all of it. The seed is in it, so a new
compiler can never be served an old artifact; the preamble is in it too,
because a bundle is applied to what `DRIVE_PREAMBLE` compiles to and that is
part of what the pins hash — leaving it out would let an edited preamble
read a stale hit and pass a verify it should fail. (An assembler text does
not hold the preamble and is keyed with it anyway: over-keying costs an
eviction, under-keying costs a wrong answer.)

The key covers the **answerer** too, and this is what lets one cache serve a
whole host. The compile is the seed's laws run by `eval.rs` with `jets.rs`
substituted, and what is stored is `codec.rs`'s dump of the result — none of
it an input anyone hands this function. A declared epoch cannot stand in for
that code: change a jet and forget the bump, and `--verify` answers green out
of the cache in under two seconds while `--refresh-pins` writes the stale bytes
forward as pins. Within one checkout that is a hazard; across every checkout
on a machine it is a certainty, because a branch with an edited evaluator
would serve its answers to every other branch. So the key hashes the source
text of the crate's answering modules, compiled into the binary with
`include_bytes!` and digested once per process. Any edit to them — a comment
included — moves every key. Over-keying costs one compile; under-keying costs
a wrong answer on some other agent's branch. `codec::CACHE_FORMAT_EPOCH` stays
in the key as a declared separator for format changes the source hash would
also catch.

The cache itself lives with the **user**, not the checkout: `X0K_COG_CACHE`
when it is set (`off` disables it), otherwise `x0k/cog-cache` under the
platform cache directory of the account's home — `~/.cache` on Linux,
`~/Library/Caches` on macOS. The home comes from the password database, never
from `$HOME` or `$XDG_CACHE_HOME`: hermetic test fixtures point both at a
scratch directory, and a cache that followed them would start cold in every
test that most needed it warm. Isolation is what the key is for. A fixture
that must measure a fresh compile asks for `CogCache::none()`, or points
`X0K_COG_CACHE` at a scratch directory, explicitly.

A compile site with more to keep than a bundle keeps it here too, under
`CogCache::key_of` its own inputs: a value (`keep_value`, `kept_value`, by
the codec the bundles use) or bytes (`keep_bytes`, `kept_bytes`). Such a key
folds in the same build and evaluator identity as a bundle's, so an
evaluator edit retires it as it retires a bundle. The REPL's compiler keeps
its forms and the shipped modules they use this way
(`x0k:implementation/platform/repl-compile`, "Compiles kept across
processes").

The cache is also the account's **alone**. It keeps the sources it was asked
to compile and what they compiled to, and either can hold what a private
input put there; and an answer read from a directory another account can
write is an answer that account chose. So the directory is made mode 0700
and every file in it 0600 (`private_dir`, `write_atomically`). A directory
this account owns that is wider, as every one an earlier build made is
(0755), is tightened to 0700 and used. A directory another account owns, or
one that cannot be tightened, is not used: every compile runs uncached, as
with `CogCache::none()`. A cache never refuses work, so neither does a cache
it cannot trust. Only the directory's own mode is set: what it already holds
(0644 files, 0755 subdirectories) is out of reach once it is 0700, so it is
left as it is.

Servitor's `compile_cogs` writes compiler seeds into `seeds/` here with its
own `create_dir_all`, and on a host with no cache yet that makes the root
0755. That is harmless: the next `CogCache` to open the directory tightens
it, and the seeds and anything else already inside are unreachable from
then on.

<a name="chunk-cog-cache-key"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-key`</sub>

```rust {#cog-cache-key}
/// The directory every native compile site remembers its answers in.
#[derive(Clone)]
pub struct CogCache {
    dir: Option<PathBuf>,
}

impl CogCache {
    /// A cache at an explicit directory.
    pub fn at(dir: impl Into<PathBuf>) -> CogCache {
        CogCache { dir: Some(dir.into()) }
    }

    /// No cache: every ask misses and nothing is written. What a test
    /// measuring a fresh compile asks for.
    pub fn none() -> CogCache {
        CogCache { dir: None }
    }

    /// The host's one cache: `X0K_COG_CACHE` when it is set (`off` for
    /// none), otherwise `x0k/cog-cache` under the account's platform cache
    /// directory. Every checkout, workspace and test process on the machine
    /// answers out of it; the key keeps their answers apart.
    pub fn shared() -> CogCache {
        match std::env::var_os("X0K_COG_CACHE") {
            Some(dir) if dir == "off" => CogCache::none(),
            Some(dir) => CogCache::at(PathBuf::from(dir)),
            None => host_cache_home()
                .map(|cache| CogCache::at(cache.join("x0k").join("cog-cache")))
                .unwrap_or_else(CogCache::none),
        }
    }

    /// The build that will answer, the compiler image, the preamble compiled
    /// beside a bare source, the source text, and the two names the bundle is
    /// built from. A seed swap, an evaluator edit, or an epoch bump
    /// invalidates every entry without anyone sweeping the directory: the old
    /// keys simply stop being asked for.
    pub fn key(seed: &[u8], source: &str, module: &str, entry: &str) -> String {
        CogCache::key_under(answerer().as_bytes(), seed, source, module, entry)
    }

    /// The key with the answerer named explicitly, so a test can pin the
    /// digest of everything else without pinning this crate's source text.
    fn key_under(answerer: &[u8], seed: &[u8], source: &str, module: &str, entry: &str) -> String {
        let mut hasher = blake3::Hasher::new();
        let build = format!(
            "x0k-plan-vm {} epoch {}",
            env!("CARGO_PKG_VERSION"),
            crate::codec::CACHE_FORMAT_EPOCH,
        );
        let parts: [&[u8]; 7] = [
            build.as_bytes(),
            answerer,
            seed,
            DRIVE_PREAMBLE.as_bytes(),
            source.as_bytes(),
            module.as_bytes(),
            entry.as_bytes(),
        ];
        for part in parts {
            hasher.update(&(part.len() as u64).to_le_bytes());
            hasher.update(part);
        }
        hasher.finalize().to_hex().to_string()
    }
```

An entry is two files, and the tags are written second — but ordering only
proves the dump finished being renamed, not that it is still the dump that was
renamed. So the tags file carries the dump's BLAKE3 as well, and a reader
checks the bytes it just read against it. A truncated dump beside whole tags,
or bytes some other process left behind, is then a miss rather than a value:
the torn-write story is that anything unexpected is a miss, never an error,
because the compiler is always able to answer. It matters most on the
write-forward path — `--refresh-pins` turns whatever `get` hands back into a
checked-in pin, and this is the only check standing between a corrupt file and
that.

The tags also say what the answer cost to make: `built`, the bytes the
runs that produced it built (`x0k:implementation/plan-vm/machine`, "The
value model"). A request's memory budget is charged in those bytes, and a
hit has run nothing, so a hit charges what the miss built
(`eval::charge_memory`). Without that a compile's count, and whether a
budget refuses it, would depend on what the cache held: a source a
bounded `vm_server` refuses cold would be answered warm once any unbounded
compile site had cached it. An entry whose tags carry no `built` is a
miss, so an answer never charges less than it cost.

The tags carry the module's signature beside its effect tags
(`signature.md`). An entry whose tags carry no signature is a miss too: a
hit has to answer everything a compile would, and a host that routes by
interface pin cannot route a bundle that came back without one.

<a name="chunk-cog-cache-io"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-io`</sub>

```rust {#cog-cache-io}
    /// The directory to remember in, when it may be used: this account's
    /// alone, tightened if it was wider ([`private_store`]). Another
    /// account's is passed over, and the compile runs uncached.
    fn store(&self) -> Option<&Path> {
        static LOG: StoreLog = StoreLog::new();
        let dir = self.dir.as_deref()?;
        private_store(dir, "cog cache", &LOG).then_some(dir)
    }

    /// The key for anything else a compile site keeps here, made of
    /// `parts`: under this build's evaluator and format epoch, as a
    /// bundle's key is, so an edit to the evaluator moves it too.
    pub fn key_of(parts: &[&[u8]]) -> String {
        let mut hasher = blake3::Hasher::new();
        let build = format!("x0k-plan-vm {} epoch {} kept", env!("CARGO_PKG_VERSION"), crate::codec::CACHE_FORMAT_EPOCH);
        for part in [build.as_bytes(), answerer().as_bytes().as_slice()].into_iter().chain(parts.iter().copied()) {
            hasher.update(&(part.len() as u64).to_le_bytes());
            hasher.update(part);
        }
        hasher.finalize().to_hex().to_string()
    }

    /// The value kept under `key`, when one is and it reads back.
    pub fn kept_value(&self, key: &str) -> Option<V> {
        self.get(key)?.value().ok()
    }

    /// Keep `value` under `key`. A value the codec refuses is not kept.
    pub fn keep_value(&self, key: &str, value: &V) {
        self.put(key, &CachedBundle::of(value, &BTreeMap::new(), &Signature::default()));
    }

    /// The bytes kept under `key`, when there are any.
    pub fn kept_bytes(&self, key: &str) -> Option<Vec<u8>> {
        Some(self.get(key)?.dump)
    }

    /// Keep `bytes` under `key`.
    pub fn keep_bytes(&self, key: &str, bytes: &[u8]) {
        self.put(key, &CachedBundle::of_bytes(bytes.to_vec()));
    }

    pub(crate) fn get(&self, key: &str) -> Option<CachedBundle> {
        let dir = self.store()?;
        let tags = std::fs::read(dir.join(format!("{key}.tags.json"))).ok()?;
        let tags: serde_json::Value = serde_json::from_slice(&tags).ok()?;
        let op_tags = serde_json::from_value(tags.get("op_tags")?.clone()).ok()?;
        let signature = serde_json::from_value(tags.get("signature")?.clone()).ok()?;
        let built = tags.get("built")?.as_u64()?;
        let dump = std::fs::read(dir.join(format!("{key}.dump.json"))).ok()?;
        if blake3::hash(&dump).to_hex().as_str() != tags.get("dump_blake3")?.as_str()? {
            return None;
        }
        Some(CachedBundle { dump, op_tags, signature, built, live: None })
    }

    /// Remember one answer, unless there are no bytes to remember. Every
    /// failure is silent: a cache that refuses to store is only slow.
    pub(crate) fn put(&self, key: &str, cached: &CachedBundle) {
        let Some(dir) = self.store() else { return };
        if !cached.storable() {
            return;
        }
        let tags = serde_json::json!({
            "op_tags": cached.op_tags,
            "signature": cached.signature,
            "dump_blake3": blake3::hash(&cached.dump).to_hex().as_str(),
            "built": cached.built,
        });
        let Ok(tags) = serde_json::to_vec(&tags) else { return };
        if write_atomically(&dir.join(format!("{key}.dump.json")), &cached.dump) {
            write_atomically(&dir.join(format!("{key}.tags.json")), &tags);
        }
    }
```

A shared cache changes what a miss costs. Eight gate processes starting
together used to ask for the same module at the same instant, each find
nothing, and each spend the compiler's full minute producing identical bytes —
superlinear work multiplied by the fan-out, inside every timed test that
started cold. So a miss **takes a turn**: an exclusive lock on a file named
for the key, then a second look before compiling. Whoever holds the turn
compiles; everyone who waited finds the answer on that second look. The lock
is advisory and the kernel drops it with the process, so a crashed compiler
costs its successor nothing but the compile. A cache that cannot take the lock
compiles anyway — slow, never wrong.

<a name="chunk-cog-cache-turn"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-turn`</sub>

```rust {#cog-cache-turn}
    /// Wait for the exclusive right to answer `key`. `None` means there is no
    /// directory or no lock to be had, and the caller compiles unguarded.
    fn turn(&self, key: &str) -> Option<std::fs::File> {
        let locks = self.store()?.join("locks");
        std::fs::create_dir_all(&locks).ok()?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(locks.join(format!("{key}.lock")))
            .ok()?;
        file.lock().ok()?;
        Some(file)
    }
}
```

The answerer's identity is its source text. The list names every module a
compile passes through — evaluation, jets, the codec that dumps, the value
representation, the assembler that loads and this file itself — and the digest
is taken once per process, since the bytes are fixed at build time. The same
digest is the machine build a `vm_segment` row names: an edit that could change
a cached answer could change a step count too.

What is hashed is each file as the compiler reads it, not as a person does:
comments dropped, each run of whitespace one space, and every
`#[cfg(test)] mod … { … }` block gone. None of those can change an answer, and
each used to re-key every warm program in the cache (about 112 on arca) — a
comment edit here, or a new test, cost the next gate round its warm cache. The
normalizing reader lexes just enough of Rust to never mistake the inside of a
literal for either: strings, raw strings and char literals are copied as
written, and a lifetime is not a char literal.

<a name="chunk-cog-cache-answerer"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-answerer`</sub>

```rust {#cog-cache-answerer}
/// BLAKE3 over the source of every module that computes or encodes a cached
/// answer, so an evaluator edit on one branch never serves another. Each is
/// hashed as `answerer_text` reads it, so a comment or a test does not count
/// as an edit.
fn answerer() -> &'static blake3::Hash {
    static ANSWERER: std::sync::OnceLock<blake3::Hash> = std::sync::OnceLock::new();
    ANSWERER.get_or_init(|| {
        let sources: [&str; 8] = [
            include_str!("eval.rs"),
            include_str!("jets.rs"),
            include_str!("codec.rs"),
            include_str!("value.rs"),
            include_str!("assembler.rs"),
            include_str!("seed.rs"),
            include_str!("selfhost.rs"),
            include_str!("selfhost/parsed.rs"),
        ];
        let mut hasher = blake3::Hasher::new();
        for source in sources {
            let text = answerer_text(source);
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        }
        hasher.finalize()
    })
}

/// A Rust source as the compiler reads it: comments dropped, each run of
/// whitespace one space, each `#[cfg(test)] mod name { … }` block gone.
/// Literals are copied as written.
fn answerer_text(source: &str) -> String {
    const TEST_MODULE: &str = "#[cfg(test)] mod ";
    let text: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let (mut at, mut depth) = (0usize, 0usize);
    // While a test module is being skipped: where it began in `out`, and the
    // brace depth its own `}` closes.
    let mut skipping: Option<(usize, usize)> = None;
    while at < text.len() {
        let here = &text[at..];
        let len = rust_token_len(here);
        let token: String = here[..len].iter().collect();
        at += len;
        let blank = here[0].is_whitespace() || token.starts_with("//") || token.starts_with("/*");
        if blank {
            if skipping.is_none() && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        match token.as_str() {
            "{" => {
                depth += 1;
                if skipping.is_none() {
                    out.push('{');
                    let head = out[..out.len() - 1].trim_end();
                    let name = head.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
                    if name.len() < head.len() && name.ends_with(TEST_MODULE) {
                        skipping = Some((name.len() - TEST_MODULE.len(), depth));
                    }
                }
            }
            "}" => {
                if let Some((start, closes)) = skipping {
                    if closes == depth {
                        out.truncate(start);
                        skipping = None;
                    }
                } else {
                    out.push('}');
                }
                depth = depth.saturating_sub(1);
            }
            _ if skipping.is_none() => out.push_str(&token),
            _ => {}
        }
    }
    out
}

/// How many chars the token at the start of `here` spans: a comment (block
/// comments nest), a string, raw string or char literal, or else one char.
fn rust_token_len(here: &[char]) -> usize {
    let find = |from: usize, want: char| here[from..].iter().position(|&c| c == want).map(|i| from + i + 1);
    match here {
        ['/', '/', ..] => find(0, '\n').map_or(here.len(), |end| end - 1),
        ['/', '*', ..] => {
            let (mut at, mut depth) = (2, 1);
            while at < here.len() && depth > 0 {
                match &here[at..] {
                    ['/', '*', ..] => { depth += 1; at += 2 }
                    ['*', '/', ..] => { depth -= 1; at += 2 }
                    _ => at += 1,
                }
            }
            at.min(here.len())
        }
        ['"', ..] => {
            let mut at = 1;
            while at < here.len() {
                match here[at] {
                    '\\' => at += 2,
                    '"' => return at + 1,
                    _ => at += 1,
                }
            }
            here.len()
        }
        ['r', '#' | '"', ..] => {
            let hashes = here[1..].iter().take_while(|&&c| c == '#').count();
            if here.get(1 + hashes) != Some(&'"') {
                return 1; // a raw identifier, `r#type`
            }
            let mut at = 2 + hashes;
            while at < here.len() {
                if here[at] == '"' && here[at + 1..].iter().take(hashes).filter(|&&c| c == '#').count() == hashes {
                    return at + 1 + hashes;
                }
                at += 1;
            }
            here.len()
        }
        ['\'', '\\', ..] => find(3, '\'').unwrap_or(here.len()),
        ['\'', _, '\'', ..] => 3,
        _ => 1,
    }
}

/// The answerer's digest as hex: the machine build a step count is quoted
/// under (`x0k:implementation/plan-vm/machine`, "What a segment reports").
pub fn evaluator_build() -> &'static str {
    static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BUILD.get_or_init(|| answerer().to_hex().to_string())
}
```

Finding the account's home without trusting the environment takes one call
into the password database; everything else is the platform's naming
convention:

<a name="chunk-cog-cache-home"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-home`</sub>

```rust {#cog-cache-home}
/// The account's home directory, located from the password database so a
/// fixture's scratch `$HOME` cannot relocate it.
#[cfg(unix)]
pub fn account_home() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: `passwd` is integers and raw pointers, for which all-zero bytes
    // are a valid value; `getpwuid_r` fills it before any field is read.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buffer = vec![0 as libc::c_char; 16 * 1024];
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is to a live local sized as passed; the result is
    // copied out of `buffer` before it is dropped.
    let status = unsafe {
        libc::getpwuid_r(libc::getuid(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found)
    };
    if status != 0 || found.is_null() || entry.pw_dir.is_null() {
        return None;
    }
    // SAFETY: `pw_dir` was checked non-null and points at a NUL-terminated
    // string inside `buffer`, which is alive until this function returns.
    Some(PathBuf::from(OsStr::from_bytes(unsafe { CStr::from_ptr(entry.pw_dir) }.to_bytes())))
}

#[cfg(not(unix))]
pub fn account_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// The account's platform cache directory, under its [`account_home`].
#[cfg(unix)]
pub fn host_cache_home() -> Option<PathBuf> {
    let home = account_home()?;
    if cfg!(target_os = "macos") {
        Some(home.join("Library").join("Caches"))
    } else {
        Some(home.join(".cache"))
    }
}

#[cfg(not(unix))]
pub fn host_cache_home() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}
```

Writes go through a temporary name unique to the process *and* the call, so
two threads storing the same key cannot interleave into one temporary. The
temporary is made new, never reused, and readable by this account alone, and
the rename keeps its mode:

<a name="chunk-cog-cache-write"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-write`</sub>

```rust {#cog-cache-write}
/// Write through a temporary name in the same directory, so a concurrent
/// reader sees a whole file or no file. The file is mode 0600.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> bool {
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let Some(dir) = path.parent() else { return false };
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("entry");
    let serial = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = dir.join(format!(".{}.{serial}.{name}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&temporary).and_then(|mut file| std::io::Write::write_all(&mut file, bytes));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    if std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    true
}
```

Every store the host keeps under its cache directory, this cache, the
snapshot store and the reduction memo (`x0k:implementation/plan-vm/vm-server`,
"Remembering a pure reduction"), asks the same question before it reads or
writes: is the directory this account's alone? A missing one is made so,
mode 0700, its missing parents with it. One that exists is judged as it is
found, following a link. It must be a directory owned by the effective
user. If group or others have any permission on it, it is tightened to
0700: the concern is confidentiality, and an owner can restore it alone.
One owned by another account, or one whose mode cannot be changed, is
refused. Each store logs its first tightening (`cache.tightened`, with the
mode it had) and its first refusal (`cache.not_private`) once, as `tracing`
events when the crate is built with `tracing`; a refused store runs as if
it had none.

<a name="chunk-cog-cache-private"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-private`</sub>

```rust {#cog-cache-private}
/// A cache directory [`private_dir`] accepted: as it was found, or tightened
/// from the mode it had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Private {
    AsFound,
    Tightened { was: u32 },
}

#[cfg(all(unix, test))]
thread_local! {
    /// The owner this thread's [`private_dir`] expects, when a test stands in
    /// for another account.
    static OWNER: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// Run `body` as if this thread's effective user were `uid`, so a test can
/// show a directory another account owns without one.
#[cfg(all(unix, test))]
pub(crate) fn as_owner<T>(uid: u32, body: impl FnOnce() -> T) -> T {
    OWNER.with(|owner| owner.set(Some(uid)));
    let answer = body();
    OWNER.with(|owner| owner.set(None));
    answer
}

#[cfg(unix)]
fn effective_owner() -> u32 {
    #[cfg(test)]
    if let Some(uid) = OWNER.with(|owner| owner.get()) {
        return uid;
    }
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// Make `dir`, if it is missing, as this account's directory, mode 0700.
/// One that exists must be a directory owned by the effective user; if
/// anyone else may read, write or enter it, it is tightened to 0700. The
/// error says why a directory is refused: another account's, or one that
/// could not be tightened.
#[cfg(unix)]
pub fn private_dir(dir: &Path) -> Result<Private, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let refused = |why: String| format!("{}: {why}", dir.display());
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
        .map_err(|error| refused(error.to_string()))?;
    let meta = std::fs::metadata(dir).map_err(|error| refused(error.to_string()))?;
    let owner = effective_owner();
    let was = meta.mode() & 0o7777;
    if !meta.is_dir() {
        Err(refused("not a directory".into()))
    } else if meta.uid() != owner {
        Err(refused(format!("owned by uid {}, not this account ({owner})", meta.uid())))
    } else if was & 0o077 == 0 {
        Ok(Private::AsFound)
    } else {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| refused(format!("mode {was:o} lets others in, and it could not be tightened: {error}")))?;
        Ok(Private::Tightened { was })
    }
}

#[cfg(not(unix))]
pub fn private_dir(dir: &Path) -> Result<Private, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    Ok(Private::AsFound)
}

/// What one store has logged about its directory: each event once.
#[derive(Default)]
pub struct StoreLog {
    tightened: std::sync::atomic::AtomicBool,
    refused: std::sync::atomic::AtomicBool,
}

impl StoreLog {
    pub const fn new() -> StoreLog {
        StoreLog {
            tightened: std::sync::atomic::AtomicBool::new(false),
            refused: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

/// Whether the cache called `store` may use `dir` ([`private_dir`]): true
/// when it is this account's alone, tightened if it had to be. The first
/// tightening and the first refusal `log` has not yet seen are logged; a
/// refusal answers false, and the store runs without it.
pub fn private_store(dir: &Path, store: &str, log: &StoreLog) -> bool {
    use std::sync::atomic::Ordering;
    match private_dir(dir) {
        Ok(Private::AsFound) => true,
        Ok(Private::Tightened { was }) => {
            if !log.tightened.swap(true, Ordering::Relaxed) {
                #[cfg(any(feature = "timeline", feature = "cache-events"))]
                tracing::info!(event_type = "cache.tightened", store, dir = %dir.display(),
                    old_mode = %format!("{was:o}"), "a cache directory others could reach is now 0700");
                #[cfg(not(any(feature = "timeline", feature = "cache-events")))]
                let _ = (store, was);
            }
            true
        }
        Err(why) => {
            if !log.refused.swap(true, Ordering::Relaxed) {
                #[cfg(any(feature = "timeline", feature = "cache-events"))]
                tracing::warn!(event_type = "cache.not_private", store, reason = %why,
                    "a cache directory this account cannot keep private is not used; running without it");
                #[cfg(not(any(feature = "timeline", feature = "cache-events")))]
                let _ = (store, &why);
            }
            false
        }
    }
}
```

`CogCompiler` is what a caller actually holds: seed, cache, and an environment
that appears on the first miss. Jets are on for the compile *and* the dump,
matching the window the pinned artifacts were produced in, and off afterwards
— they bind to the compiler's own laws by pin id and must not be live while a
host drives what came out.

It remembers two kinds of artifact, because there are two shapes of caller. A
host driving one cog wants a **bundle**: the entry already applied to its
reifier and root continuation, dumped. A caller compiling a *module set* —
`tools/gls`, and every conformance harness behind it — wants each module's
**Plan Assembler text**, so the set can be loaded together and any binding
reached by name. Both go in the same directory under the same key convention.

A module compile costs the same steps whatever the compiler did before it.
The compiler's environment is loaded, and each module compiled, in a scope
of its own (`Segment::loading`, `machine.md`): the sharing a compile builds
is dropped when it ends, and none of the thread's is lent to it. A compile
is kept apart the way a load is, for the same reason: the cache may skip it,
so what runs after must not depend on whether it ran, and it charges no
segment. `gls_backend` compiles a module set on up to eight threads, each
thread taking one module after another in whatever order the scheduler hands
them out. Were a thread's sharing lent from one module to the next, a
module's steps would depend on which modules had run before it on that
thread. Measured that way, the default tree's check moved by up to 3,444
steps of 12.67 G from run to run, and every module's own count moved with it
(Demo.MailCell 22,693,222 or 22,696,502). Kept apart, the check is
8,364,740,410 steps on every run, every module's count is exact, and the
sharing given up was worth about 95 k steps (arca, 2026-09-30).

The bytes a compile builds are kept apart the same way, so that a
request's memory count (`x0k:implementation/plan-vm/vm-server`,
"Budgets") is a function of what it asked and not of what this process
or the cache held. Three things would otherwise move it. The compiler's
environment is loaded once and kept, so its load runs outside the count
(`eval::memory_unmetered`): a process's first compile would otherwise
count it and its second would not. A module compile and a bundle's
loading each run in a scope of their own, so no sharing a caller built
before reaches them. And every hit, of a module's assembler or of an
entry's bundle, charges the `built` its miss recorded: the module compiles
and the loading under it, all of it, once for an ask however many of its
entries hit. So a compile counts the same bytes cold, warm, or half warm,
and a budget that refuses it cold refuses it warm. The drive preamble's
module is compiled once and kept with the compiler, as its environment is:
outside the count and in a scope of its own, so it is not charged to the
first bundle a compiler makes.

Bundle misses also retain and reuse the module's assembler.
A valid compiled bundle can exceed the full-dump nesting bound and remain
live-only. Retaining only the bundle would require each fresh evaluator to
compile that source again. The assembler is already a supported persistence
artifact with effect tags, so a
later entry loads the same module without arming the compiler. Source, seed,
preamble and module identity still determine the key. Bundle/pin bytes, codec
limits and journal encodings do not change.

<a name="chunk-cog-compiler"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-compiler`</sub>

```rust {#cog-compiler}
/// The compile surface every native site shares.
pub struct CogCompiler {
    seed: Vec<u8>,
    /// BLAKE3 of `seed`, the name a recorded request files the seed under.
    seed_id: String,
    cache: CogCache,
    /// Whether what this compiler is asked goes in the request log. Only a
    /// warm-up's own compilers say no.
    notes: bool,
    env: Option<Env>,
    /// The drive preamble's module, compiled the first time a bundle needs it.
    drive: Option<Drive>,
    hits: u64,
    compiles: u64,
}

impl CogCompiler {
    pub fn new(seed: Vec<u8>, cache: CogCache) -> CogCompiler {
        let seed_id = blake3::hash(&seed).to_hex().to_string();
        CogCompiler { seed, seed_id, cache, notes: true, env: None, drive: None, hits: 0, compiles: 0 }
    }

    /// Entries answered from the cache, and module compiles actually run.
    /// A caller reports both: "the pins verified" reads very differently
    /// from "the pins verified without compiling anything", and a run that
    /// silently stopped hitting is the failure this cache can have.
    pub fn hits(&self) -> u64 {
        self.hits
    }

    pub fn compiles(&self) -> u64 {
        self.compiles
    }

    /// The seed these answers are keyed by — the bytes a caller reports as
    /// the compiler's identity.
    pub fn seed(&self) -> &[u8] {
        &self.seed
    }

    /// The armed compiler, loaded the first time anything asks for it.
    pub fn env(&mut self) -> Result<&Env, EvalError> {
        if self.env.is_none() {
            let text = std::str::from_utf8(&self.seed).map_err(|error| EvalError::InvalidInput {
                context: "compiler seed",
                detail: format!("not UTF-8: {error}"),
            })?;
            let _load = Segment::loading();
            self.env = Some(memory_unmetered(|| compiler_environment(text))?);
        }
        self.env.as_ref().ok_or(EvalError::InternalInvariant(
            "compiler environment unavailable after load",
        ))
    }

    /// The reifier and root continuation a bundle binds when its source
    /// binds none: the drive preamble's module, taken once per compiler.
    /// It is the compiler's own, like its environment, so it is neither an
    /// ask's hit nor its compile, and runs outside the count in a scope of
    /// its own. Its assembler is remembered under the preamble's own key,
    /// so a compiler whose modules all hit never arms the seed for it.
    fn drive(&mut self) -> Result<Drive, EvalError> {
        if let Some(drive) = &self.drive {
            return Ok(drive.clone());
        }
        let _load = Segment::loading();
        let key = CogCache::key(&self.seed, DRIVE_PREAMBLE, DRIVE_MODULE, "#assembler");
        let assembler = match self.cache.get(&key) {
            Some(cached) => cached.dump,
            None => {
                let env = self.env()?;
                let compiled = memory_unmetered(|| compile_module(env, DRIVE_PREAMBLE, DRIVE_MODULE))?;
                self.cache.put(&key, &CachedBundle {
                    dump: compiled.assembler.clone(), op_tags: compiled.op_tags,
                    signature: compiled.signature, built: 0, live: None,
                });
                compiled.assembler
            }
        };
        let drive = memory_unmetered(|| drive_of(assembler))?;
        self.drive = Some(drive.clone());
        Ok(drive)
    }

    /// The named entries of one source, cache first. One module compile
    /// answers every entry that missed — the four `Strategies` bundles come
    /// out of one — and each is remembered on the way out.
    pub fn entries(
        &mut self,
        source: &str,
        module: &str,
        entries: &[&str],
    ) -> Result<BTreeMap<String, CachedBundle>, EvalError> {
        self.entries_in_set(source, module, entries, &[])
    }

    /// The named entries of a source that `use`s other modules. `uses` is the
    /// whole closure (`module_closure`), by name and source, each module after
    /// the ones it uses. The bundle carries their laws — a host installs a
    /// whole program, never one that names a binding it does not hold — and the
    /// key carries their sources, so an edit to a used module is a new key.
    /// With no uses this is `entries`, under the keys `entries` always had.
    pub fn entries_in_set(
        &mut self,
        source: &str,
        module: &str,
        entries: &[&str],
        uses: &[(&str, &str)],
    ) -> Result<BTreeMap<String, CachedBundle>, EvalError> {
        if self.notes {
            self.cache.note(&self.seed, &self.seed_id, source, module, Some(entries), uses);
        }
        let keyed = keyed_in_set(source, uses);
        let mut answers = BTreeMap::new();
        let mut missing = Vec::new();
        // Every entry of one ask comes out of one module compile, so a hit
        // stands in for that compile once, however many entries hit.
        let mut built = 0;
        for entry in entries {
            let key = CogCache::key(&self.seed, &keyed, module, entry);
            match self.cache.get(&key) {
                Some(cached) => {
                    self.hits += 1;
                    built = built.max(cached.built);
                    answers.insert((*entry).to_string(), cached);
                }
                None => missing.push(((*entry).to_string(), key)),
            }
        }
        if missing.is_empty() {
            charge_memory(built)?;
            return Ok(answers);
        }
        // The compiler's jets fire only inside the compile; the mode the
        // thread ran under before it — a body host's `On` — is put back.
        let before = jet_mode();
        set_jet_mode(JetMode::On);
        let produced = self.produce(source, module, &missing, uses);
        set_jet_mode(before);
        answers.extend(produced?);
        Ok(answers)
    }

    /// One entry of one source — the shape a host asks for when it is
    /// driving a single cog.
    pub fn entry(
        &mut self,
        source: &str,
        module: &str,
        entry: &str,
    ) -> Result<CachedBundle, EvalError> {
        self.entries(source, module, &[entry])?
            .remove(entry)
            .ok_or(EvalError::InternalInvariant("a compiled entry went missing"))
    }

    /// The Plan Assembler text one source emits, remembered like a bundle.
    ///
    /// This is the artifact a *module set* is assembled from — `tools/gls`
    /// hands the compiler several sources and loads their texts together, so
    /// what is worth remembering there is each module's text rather than a
    /// bundle out of it. It is the plain module compile, the same one a cog's
    /// bundles are taken from: the drive preamble is a module of its own.
    ///
    /// `#assembler` stands in the key's entry slot. No Gallowglass
    /// identifier can start with `#`, so it cannot collide with a real one.
    pub fn assembler(&mut self, source: &str, module: &str) -> Result<Vec<u8>, EvalError> {
        self.assembler_in_set(source, module, &[])
    }

    /// The Plan Assembler text of one module of a set, given the modules it
    /// `use`s by name and source (`compile_module_in_set`).
    ///
    /// Those modules' types change this module's code, so a used module that
    /// declares one is part of the key: the keyed source is this source
    /// followed by each such module's name and source. With none it is this
    /// source alone, and the key is the one `assembler` always had. The
    /// request is noted with those same used modules, so a warm-up replays
    /// the set and not one source torn out of it.
    pub fn assembler_in_set(
        &mut self,
        source: &str,
        module: &str,
        uses: &[(&str, &str)],
    ) -> Result<Vec<u8>, EvalError> {
        let typed = uses_with_types(uses);
        if self.notes {
            self.cache.note(&self.seed, &self.seed_id, source, module, None, &typed);
        }
        let before = jet_mode();
        set_jet_mode(JetMode::On);
        let compiled = self.assembled_module_in_set(source, module, &typed);
        set_jet_mode(before);
        compiled.map(|compiled| compiled.assembler)
    }

    /// The existing assembler artifact includes its exact effect tags. Entry
    /// misses can reuse it even when a bundle exceeds the full-dump depth limit.
    fn assembled_module(&mut self, source: &str, module: &str) -> Result<CompiledModule, EvalError> {
        self.assembled_module_in_set(source, module, &[])
    }

    fn assembled_module_in_set(
        &mut self,
        source: &str,
        module: &str,
        typed: &[(&str, &str)],
    ) -> Result<CompiledModule, EvalError> {
        let key = CogCache::key(&self.seed, &keyed_in_set(source, typed), module, "#assembler");
        if let Some(cached) = self.cache.get(&key) {
            return self.hit(cached);
        }
        let _turn = self.cache.turn(&key);
        if let Some(cached) = self.cache.get(&key) {
            return self.hit(cached);
        }
        let env = self.env()?;
        let before = memory_spent();
        let compiled = {
            let _apart = Segment::loading();
            compile_module_in_set(env, source, module, typed)?
        };
        self.compiles += 1;
        self.cache.put(&key, &CachedBundle {
            dump: compiled.assembler.clone(), op_tags: compiled.op_tags.clone(),
            signature: compiled.signature.clone(),
            built: memory_spent().saturating_sub(before), live: None,
        });
        Ok(compiled)
    }

    /// A module's assembler answered from the cache, charged what its
    /// compile built.
    fn hit(&mut self, cached: CachedBundle) -> Result<CompiledModule, EvalError> {
        self.hits += 1;
        charge_memory(cached.built)?;
        Ok(CompiledModule { assembler: cached.dump, op_tags: cached.op_tags, signature: cached.signature })
    }

    fn produce(
        &mut self,
        source: &str,
        module: &str,
        missing: &[(String, String)],
        uses: &[(&str, &str)],
    ) -> Result<Vec<(String, CachedBundle)>, EvalError> {
        // What every entry's hit charges later: the module compiles under
        // it, charged as built or as recorded, and the loading, apart from
        // whatever sharing the caller holds.
        let before = memory_spent();
        let compiled = {
            let _apart = Segment::loading();
            self.linked_module(source, module, uses)?
        };
        let built = memory_spent().saturating_sub(before);
        let mut produced = Vec::new();
        for (entry, key) in missing {
            let mut cached = CachedBundle::of(&compiled.bundle(entry)?, &compiled.op_tags, &compiled.signature);
            cached.built = built;
            self.cache.put(key, &cached);
            produced.push((entry.clone(), cached));
        }
        Ok(produced)
    }

    /// A cog source loaded together with every module it uses: each used
    /// module's assembler text (remembered like any module's), then its own,
    /// each operation given the program's tag and joined under one `@boot`
    /// ([`linked_set`]), and bundled with the drive preamble's module. The
    /// loader is where a symbol one module emits for another's binding meets
    /// that binding, so the order is the closure's.
    fn linked_module(
        &mut self,
        source: &str,
        module: &str,
        uses: &[(&str, &str)],
    ) -> Result<CompiledCogModule, EvalError> {
        let drive = self.drive()?;
        if uses.is_empty() {
            return load_cog_module(module, self.assembled_module(source, module)?, &drive);
        }
        let mut used = Vec::new();
        for (name, text) in uses {
            used.push((*name, self.assembled_module_in_set(text, name, &direct_uses(text, uses))?));
        }
        let own = self.assembled_module_in_set(source, module, &direct_uses(source, uses))?;
        load_cog_module(module, linked_set(module, own, used)?, &drive)
    }
}

/// The modules of `set` a source names in a `use`, narrowed to those whose
/// types can change its code (`uses_with_types`): what its compile is handed.
fn direct_uses<'a>(source: &str, set: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let named = scan_use_deps(source);
    let direct: Vec<(&str, &str)> =
        set.iter().copied().filter(|(name, _)| named.iter().any(|dep| dep == name)).collect();
    uses_with_types(&direct)
}
```

## Asking again after the answerer moves

Keying on the answerer is right, and it has a price. An edit to any answering
module moves every key at once, so the first run after it asks every question
cold. That run is usually a gate or a lane's first test run, and there the
compiles happen inside timed tests, in parallel, each behind the turn of
whoever asked first. After one evaluator edit the servitor gate paid about 120
cold compiles that way, and nine of its tests ran out their clocks waiting.

The answers cannot survive the edit, but the questions can. So the cache also
keeps a **request log**: every distinct `(seed, source, module, entries)` a
compiler is asked for. Each request is filed under a digest of the question
with the answerer left out, beside the source text and the seed bytes it
names. Nothing in a request changes when the answerer does, so it is written
once. Its file time records when it was last asked. Asking again moves that
time up only once an hour has passed, so the log knows what is still in use
without a write per hit.

A module of a set is asked together with the used modules that declare a
type, and its answer is keyed by them. The request records them too, each as
a name and the digest of a source kept beside the others. A request that
dropped them would replay one source torn out of its set: the calendar `Fold`
binds `text` in a pattern on `CalendarWrites.AText`, whose arity only
`CalendarWrites`' `type` declaration gives, so asked alone it fails with
"unbound name `text`" where every live caller succeeds. A request with no used modules is digested
exactly as before, so the log already on disk still names the same files.

<a name="chunk-cog-cache-request"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-request`</sub>

```rust {#cog-cache-request}
/// A compile as it was asked, stored apart from any answer.
pub struct CogRequest {
    pub seed: String,
    pub source: String,
    pub module: String,
    /// `None` for a module's assembler text, otherwise the entries asked.
    pub entries: Option<Vec<String>>,
    /// The used modules that declare a type, by name and source text.
    pub uses: Vec<(String, String)>,
}

impl CogRequest {
    /// The name the log files this request under.
    pub fn digest(&self) -> String {
        let entries: Option<Vec<&str>> = self.entries.as_ref()
            .map(|entries| entries.iter().map(String::as_str).collect());
        let uses: Vec<(&str, &str)> = self.uses.iter().map(|(name, used)| (name.as_str(), used.as_str())).collect();
        request_digest(&self.seed, &self.source, &self.module, entries.as_deref(), &uses)
    }

    /// The key of the module compile this request stands on, under `seed`.
    pub fn key(&self, seed: &[u8]) -> String {
        let uses: Vec<(&str, &str)> = self.uses.iter().map(|(name, used)| (name.as_str(), used.as_str())).collect();
        let keyed = match self.entries {
            Some(_) => keyed_in_set(&self.source, &direct_uses(&self.source, &uses)),
            None => keyed_in_set(&self.source, &uses),
        };
        CogCache::key(seed, &keyed, &self.module, "#assembler")
    }
}

/// The source a set compile is keyed by: its own, then each used module's
/// name and source.
fn keyed_in_set(source: &str, typed: &[(&str, &str)]) -> String {
    let mut keyed = source.to_string();
    for (name, used) in typed {
        keyed.push_str("\0use\0");
        keyed.push_str(name);
        keyed.push('\0');
        keyed.push_str(used);
    }
    keyed
}

fn request_digest(seed_id: &str, source: &str, module: &str, entries: Option<&[&str]>, uses: &[(&str, &str)]) -> String {
    let named = entries.map(|entries| entries.join("\n"));
    let mut hasher = blake3::Hasher::new();
    let mut parts = vec![seed_id, source, module, named.as_deref().unwrap_or("#assembler")];
    for (name, used) in uses {
        parts.extend(["#use", name, used]);
    }
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

/// How long a request sits untouched before asking again moves its time.
const REQUEST_REFRESH: std::time::Duration = std::time::Duration::from_secs(3600);
```

Noting a request is silent on every failure, like `put`. A request that could
not be written only means a later warm-up has nothing to ask.

The log is the host's, shared by every checkout, lane fixture and bench on the
machine, so "what was asked lately" is everyone's question. A run that wants
its own list names a file in `X0K_COG_REQUEST_LOG`, and every note, hit or
not, appends the request's digest there as one line. The servitor gate does
this for its whole run, and warms exactly that list the next time.

<a name="chunk-cog-cache-note"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-note`</sub>

```rust {#cog-cache-note}
impl CogCache {
    fn note(&self, seed: &[u8], seed_id: &str, source: &str, module: &str, entries: Option<&[&str]>,
            uses: &[(&str, &str)]) {
        let Some(dir) = self.store() else { return };
        let digest = request_digest(seed_id, source, module, entries, uses);
        if let Some(run) = std::env::var_os("X0K_COG_REQUEST_LOG").filter(|run| !run.is_empty()) {
            use std::io::Write;
            let _ = std::fs::OpenOptions::new().create(true).append(true).open(run)
                .and_then(|mut run| run.write_all(format!("{digest}\n").as_bytes()));
        }
        let path = dir.join("requests").join(format!("{digest}.json"));
        if let Ok(when) = std::fs::metadata(&path).and_then(|meta| meta.modified()) {
            if when.elapsed().is_ok_and(|age| age > REQUEST_REFRESH) {
                let _ = std::fs::File::options().write(true).open(&path)
                    .and_then(|file| file.set_modified(std::time::SystemTime::now()));
            }
            return;
        }
        let source_id = blake3::hash(source.as_bytes()).to_hex().to_string();
        let used: Vec<(&str, String, &str)> = uses.iter()
            .map(|(name, text)| (*name, blake3::hash(text.as_bytes()).to_hex().to_string(), *text)).collect();
        let mut kept = vec![("sources", source_id.as_str(), source.as_bytes()), ("seeds", seed_id, seed)];
        kept.extend(used.iter().map(|(_, id, text)| ("sources", id.as_str(), text.as_bytes())));
        for (kind, id, bytes) in kept {
            let stored = dir.join(kind).join(id);
            if !stored.exists() && std::fs::create_dir_all(dir.join(kind)).is_ok() {
                write_atomically(&stored, bytes);
            }
        }
        let mut record = serde_json::json!({
            "seed": seed_id, "source": source_id, "module": module, "entries": entries,
        });
        if !used.is_empty() {
            record["uses"] = used.iter().map(|(name, id, _)| serde_json::json!([name, id])).collect();
        }
        if std::fs::create_dir_all(dir.join("requests")).is_ok() {
            if let Ok(bytes) = serde_json::to_vec(&record) {
                write_atomically(&path, &bytes);
            }
        }
    }
```

Reading the log back is the mirror image. A record whose source file, or any
of whose used modules' sources, is gone is skipped, the way a torn answer is a
miss. The log is read two ways: every request of a recent window, or the
requests a run's own list names.

<a name="chunk-cog-cache-recent"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-recent`</sub>

```rust {#cog-cache-recent}
    /// The requests asked within `within`, most recently asked first.
    pub fn recent_requests(&self, within: std::time::Duration) -> Vec<CogRequest> {
        let Some(dir) = self.store() else { return Vec::new() };
        let Ok(listing) = std::fs::read_dir(dir.join("requests")) else { return Vec::new() };
        let mut found = Vec::new();
        for file in listing.flatten() {
            let Ok(when) = file.metadata().and_then(|meta| meta.modified()) else { continue };
            if when.elapsed().map_or(true, |age| age > within) {
                continue;
            }
            if let Some(request) = read_request(dir, &file.path()) {
                found.push((when, request));
            }
        }
        found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        found.into_iter().map(|(_, request)| request).collect()
    }

    /// The requests filed under `digests`, in that order, each once; a digest
    /// the log does not hold is left out.
    pub fn requests_named<'a>(&self, digests: impl IntoIterator<Item = &'a str>) -> Vec<CogRequest> {
        let Some(dir) = self.store() else { return Vec::new() };
        let mut seen = std::collections::BTreeSet::new();
        digests.into_iter()
            .filter(|digest| digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
            .filter(|digest| seen.insert(digest.to_string()))
            .filter_map(|digest| read_request(dir, &dir.join("requests").join(format!("{digest}.json"))))
            .collect()
    }

    /// The seed bytes a request names, if the log still holds them.
    pub fn seed(&self, id: &str) -> Option<Vec<u8>> {
        std::fs::read(self.store()?.join("seeds").join(id)).ok()
    }
}

fn read_request(dir: &Path, path: &Path) -> Option<CogRequest> {
    let record: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let text = |key: &str| record.get(key).and_then(|value| value.as_str()).map(str::to_string);
    let kept = |id: &str| std::fs::read_to_string(dir.join("sources").join(id)).ok();
    let (seed, module) = (text("seed")?, text("module")?);
    let source = kept(&text("source")?)?;
    let entries = record.get("entries").and_then(|value| value.as_array()).map(|listed| {
        listed.iter().filter_map(|entry| entry.as_str().map(str::to_string)).collect()
    });
    let mut uses = Vec::new();
    for used in record.get("uses").and_then(|value| value.as_array()).into_iter().flatten() {
        let (Some(name), Some(id)) = (used.get(0).and_then(|v| v.as_str()), used.get(1).and_then(|v| v.as_str()))
        else { return None };
        uses.push((name.to_string(), kept(id)?));
    }
    Some(CogRequest { seed, source, module, entries, uses })
}
```

A warm-up, then, is asking every recent request again. It runs where no clock
is running: before a gate's timed tests, or after an evaluator edit in a lane.
It uses as many threads as the caller grants, and each thread keeps one
compiler per seed; the armed image and jet mode are per thread anyway. Its
compilers do not note what they ask. A warm-up that refreshed the log would
keep every request it ever warmed recent forever, stale sources included; left
alone, a request no one else asks ages out. The report separates the three
outcomes a caller acts on: already warm, compiled now, and failed. A failure
is not retried. It was never cached, so its next asker pays for it and reports
it in its own terms.

<a name="chunk-cog-cache-warm"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-warm`</sub>

```rust {#cog-cache-warm}
/// What a warm-up did with the requests it asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Warmed {
    pub asked: u64,
    pub warm: u64,
    pub compiled: u64,
    pub failed: u64,
}

impl CogCache {
    /// Ask every request of the last `within` again on `jobs` threads, most
    /// recent first, so an answerer edit is paid for here and not inside
    /// whatever asks next.
    pub fn warm(&self, within: std::time::Duration, jobs: usize) -> Warmed {
        let queue = std::sync::Mutex::new(self.recent_requests(within).into_iter());
        let total = std::sync::Mutex::new(Warmed::default());
        std::thread::scope(|scope| {
            for _ in 0..jobs.max(1) {
                let (queue, total) = (&queue, &total);
                let _ = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, move || {
                    let mut compilers = BTreeMap::new();
                    while let Some(request) = queue.lock().ok().and_then(|mut queue| queue.next()) {
                        let outcome = self.ask(&mut compilers, &request);
                        let Ok(mut total) = total.lock() else { break };
                        total.asked += 1;
                        match outcome {
                            Some(true) => total.compiled += 1,
                            Some(false) => total.warm += 1,
                            None => total.failed += 1,
                        }
                    }
                });
            }
        });
        total.into_inner().unwrap_or_default()
    }
```

Asking one request is the ordinary compile surface. The only extra thing is
deciding what happened, which the compile counter already tells:

<a name="chunk-cog-cache-ask"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-ask`</sub>

```rust {#cog-cache-ask}
    /// `Some(true)` when the request compiled, `Some(false)` when it was
    /// already answered, `None` when it failed or its seed is gone.
    fn ask(&self, compilers: &mut BTreeMap<String, CogCompiler>, request: &CogRequest) -> Option<bool> {
        if !compilers.contains_key(&request.seed) {
            let mut compiler = CogCompiler::new(self.seed(&request.seed)?, self.clone());
            compiler.notes = false;
            compilers.insert(request.seed.clone(), compiler);
        }
        compilers.get_mut(&request.seed)?.replay(request).ok()
    }
}

impl CogCompiler {
    /// Ask `request` again, a module of a set together with its used
    /// modules: `Ok(true)` when it compiled, `Ok(false)` when it was already
    /// answered.
    pub fn replay(&mut self, request: &CogRequest) -> Result<bool, EvalError> {
        let before = self.compiles();
        match &request.entries {
            Some(entries) => {
                let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
                let uses: Vec<(&str, &str)> = request.uses.iter()
                    .map(|(name, used)| (name.as_str(), used.as_str())).collect();
                self.entries_in_set(&request.source, &request.module, &entries, &uses).map(|_| ())?
            }
            None => {
                let uses: Vec<(&str, &str)> = request.uses.iter()
                    .map(|(name, used)| (name.as_str(), used.as_str())).collect();
                self.assembler_in_set(&request.source, &request.module, &uses).map(|_| ())?
            }
        }
        Ok(self.compiles() > before)
    }
}
```

The claim the pins rest on is that a hit and a fresh compile are the same
bytes, and it is cheap to state as a test: compile once into an empty
directory, then ask a *second* compiler — one that has never armed an image —
for the same triple, and compare.

<a name="chunk-cog-cache-gate"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#cog-cache-gate`</sub>

```rust {#cog-cache-gate}
#[cfg(test)]
mod cog_cache_gate {
    use super::*;
    use crate::eval::clear_jets;

    fn seed() -> Vec<u8> {
        let repo = crate::selfhost::source_root();
        std::fs::read(repo.join("third-party/gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan")
    }

    /// `compile_cogs --verify` byte-compares what comes back from here
    /// against the checked-in artifact, so a cache that changed one byte
    /// would either fail a clean tree or pass a dirty one.
    #[test]
    fn a_hit_is_the_bytes_a_fresh_compile_produced() {
        let dir = tempfile::tempdir().expect("cache directory");
        let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
        let mut fresh = CogCompiler::new(seed(), CogCache::at(dir.path()));
        let compiled = fresh.entry(source, "Demo.Cog", "turn").expect("fresh compile");

        let mut reader = CogCompiler::new(seed(), CogCache::at(dir.path()));
        let hit = reader.entry(source, "Demo.Cog", "turn").expect("cache hit");

        assert_eq!(hit.dump, compiled.dump, "a hit is the compile's own bytes");
        assert_eq!(hit.op_tags, compiled.op_tags);
        assert_eq!(hit.signature, compiled.signature, "a hit names the interfaces a compile does");
        assert!(reader.env.is_none(), "a hit must not arm the compiler image");
        assert_eq!((reader.hits(), reader.compiles()), (1, 0));
        assert_eq!((fresh.hits(), fresh.compiles()), (0, 1));
        crate::codec::split_bundle(&hit.value().expect("a hit reloads"))
            .expect("a reloaded bundle still splits");
        clear_jets();
    }

    /// A compile counts the same bytes cold, warm and half warm (the
    /// module's assembler cached, its bundle not), and an allowance one
    /// byte short of them refuses it cold and warm alike.
    #[test]
    fn a_hit_charges_what_the_miss_built() {
        use crate::eval::set_memory_allowance;
        let dir = tempfile::tempdir().expect("cache directory");
        let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
        let counted = |cache: CogCache| {
            set_memory_allowance(u64::MAX);
            let mut compiler = CogCompiler::new(seed(), cache);
            let answer = compiler.entry(source, "Demo.Cog", "turn").expect("compiles");
            (memory_spent(), answer.built, compiler.hits(), compiler.compiles())
        };
        let (cold, recorded, _, compiles) = counted(CogCache::at(dir.path()));
        assert!(cold > 0 && compiles == 1, "{cold} built in {compiles} compiles");
        assert_eq!(recorded, cold, "the miss records what it built");
        assert_eq!(counted(CogCache::at(dir.path())), (cold, cold, 1, 0), "a hit charges it");
        let bundle = CogCache::key(&seed(), source, "Demo.Cog", "turn");
        std::fs::remove_file(dir.path().join(format!("{bundle}.tags.json"))).expect("drop the bundle");
        assert_eq!(counted(CogCache::at(dir.path())), (cold, cold, 1, 0), "half warm: the assembler hits");
        assert_eq!(counted(CogCache::none()).0, cold, "no cache at all");
        for cache in [CogCache::at(dir.path()), CogCache::none()] {
            set_memory_allowance(cold - 1);
            let refused = CogCompiler::new(seed(), cache).entry(source, "Demo.Cog", "turn");
            assert!(matches!(refused, Err(EvalError::ResourceLimit { resource: "run memory budget", .. })),
                "{:?}", refused.map(|answer| answer.built));
        }
        set_memory_allowance(u64::MAX);
        clear_jets();
    }

    /// An answerer edit takes every answer and leaves the request log, so a
    /// warm-up answers the old question again, a later asker hits, and a
    /// second warm-up finds nothing left to compile.
    #[test]
    fn a_warm_up_answers_what_was_asked_before_the_answers_went() {
        let dir = tempfile::tempdir().expect("cache directory");
        let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
        let mut asker = CogCompiler::new(seed(), CogCache::at(dir.path()));
        asker.entry(source, "Warm.Cog", "turn").expect("first compile");
        for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
            let name = file.file_name().to_string_lossy().to_string();
            if name.ends_with(".dump.json") || name.ends_with(".tags.json") {
                std::fs::remove_file(file.path()).unwrap();
            }
        }
        let cache = CogCache::at(dir.path());
        let hour = std::time::Duration::from_secs(3600);
        assert_eq!(cache.warm(hour, 2), Warmed { asked: 1, warm: 0, compiled: 1, failed: 0 });

        let mut reader = CogCompiler::new(seed(), CogCache::at(dir.path()));
        reader.entry(source, "Warm.Cog", "turn").expect("the warmed answer");
        assert_eq!((reader.hits(), reader.compiles()), (1, 0), "the warm-up left the answer behind");
        assert_eq!(cache.warm(hour, 2), Warmed { asked: 1, warm: 1, compiled: 0, failed: 0 });
        assert_eq!(cache.warm(std::time::Duration::ZERO, 2).asked, 0, "only recent requests are asked");
        clear_jets();
    }

    /// A module of a set is logged with its typed used modules and replayed
    /// with them, under the key its live asker used, which the same source
    /// torn out of its set does not share. The run's own list names it.
    #[test]
    fn a_module_set_request_replays_with_its_used_modules() {
        let dir = tempfile::tempdir().expect("cache directory");
        let run = dir.path().join("run.list");
        let writes = "type T = | A Nat | B Nat\n";
        let main = "use Writes\n\nlet pick : Writes.T \u{2192} Nat\n  = \u{3bb} v \u{2192} match v {\n      | Writes.A x \u{2192} x\n      | Writes.B y \u{2192} y\n    }\n";
        std::env::set_var("X0K_COG_REQUEST_LOG", &run);
        let mut asker = CogCompiler::new(seed(), CogCache::at(dir.path()));
        let live = asker.assembler_in_set(main, "Probe", &[("Writes", writes)]).expect("the set compiles");
        std::env::remove_var("X0K_COG_REQUEST_LOG");
        let listed = std::fs::read_to_string(&run).expect("the run list");
        let cache = CogCache::at(dir.path());
        let requests = cache.requests_named(listed.lines().chain(listed.lines()));
        assert_eq!(requests.len(), 1, "the run list names the request once");
        let request = &requests[0];
        assert_eq!(request.uses, vec![("Writes".to_string(), writes.to_string())]);
        assert_eq!(format!("{}.json", request.digest()),
            std::fs::read_dir(dir.path().join("requests")).unwrap().flatten().next().unwrap().file_name().to_string_lossy());
        let mut replayer = CogCompiler::new(seed(), CogCache::at(dir.path()));
        assert!(!replayer.replay(request).expect("the replay compiles"), "same key as the live ask");
        let mut cold = CogCompiler::new(seed(), CogCache::none());
        assert!(cold.replay(request).expect("a cold replay compiles"));
        assert_eq!(cold.assembler_in_set(main, "Probe", &[("Writes", writes)]).expect("again"), live);
        let torn = CogRequest { seed: request.seed.clone(), source: request.source.clone(),
            module: request.module.clone(), entries: None, uses: Vec::new() };
        assert_ne!(torn.key(&seed()), request.key(&seed()), "the used modules are part of the key");
        clear_jets();
    }

    /// Missing entry dumps reuse the exact compiled module, including its
    /// effect tags. This is the same boundary a depth-refused bundle reaches.
    #[test]
    fn missing_bundles_reuse_assembler_without_arming_the_compiler() {
        let dir = tempfile::tempdir().expect("cache directory");
        let source = "eff Agent { turn : Nat -> Nat }\nlet first : Nat -> Nat = fn n -> n\nlet second : Nat -> Nat = fn n -> n\n";
        let seed = seed();
        let mut fresh = CogCompiler::new(seed.clone(), CogCache::at(dir.path()));
        let original = fresh.entries(source, "Cache.Module", &["first", "second"]).unwrap();
        assert_eq!((fresh.hits(), fresh.compiles()), (0, 1));
        for entry in ["first", "second"] {
            let key = CogCache::key(&seed, source, "Cache.Module", entry);
            std::fs::remove_file(dir.path().join(format!("{key}.dump.json"))).unwrap();
            std::fs::remove_file(dir.path().join(format!("{key}.tags.json"))).unwrap();
        }
        let mut reader = CogCompiler::new(seed.clone(), CogCache::at(dir.path()));
        let restored = reader.entries(source, "Cache.Module", &["first", "second"]).unwrap();
        assert!(reader.env.is_none(), "assembler reuse must not arm the compiler");
        assert_eq!((reader.hits(), reader.compiles()), (1, 0));
        for entry in ["first", "second"] {
            assert_eq!(restored[entry].bytes().unwrap(), original[entry].bytes().unwrap(),
                "the compiled program's existing dump bytes are unchanged");
            assert_eq!(restored[entry].op_tags, original[entry].op_tags);
            assert_eq!(restored[entry].signature, original[entry].signature);
        }
        // A later, different entry shares the same module but no bundle hit.
        let mut another = CogCompiler::new(seed, CogCache::at(dir.path()));
        assert!(another.entry(source, "Cache.Module", "absent").is_err());
        assert!(another.env.is_none(), "even an absent binding must not recompile");
        assert_eq!((another.hits(), another.compiles()), (1, 0));
        clear_jets();
    }

    /// The digest in the tags file is what makes a half-written dump a miss
    /// rather than a value `--refresh-pins` would write forward as a pin.
    #[test]
    fn a_truncated_dump_is_a_miss() {
        let dir = tempfile::tempdir().expect("cache directory");
        let cache = CogCache::at(dir.path());
        let entry = CachedBundle {
            dump: b"[\"n\",\"6\"]".to_vec(),
            op_tags: BTreeMap::new(),
            signature: Signature::default(),
            built: 0,
            live: None,
        };
        cache.put("k", &entry);
        assert!(cache.get("k").is_some(), "a whole entry reads back");

        std::fs::write(dir.path().join("k.dump.json"), b"[\"n\",\"6")
            .expect("truncate the dump");
        assert!(cache.get("k").is_none(), "a truncated dump is a miss");
    }

    /// The cache is the account's alone: made 0700, each file 0600. A
    /// directory this account owns that others can reach is tightened and
    /// used; another account's is neither read nor written.
    #[cfg(unix)]
    #[test]
    fn a_cache_is_this_accounts_alone() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let mode = |path: &Path| std::fs::metadata(path).expect("stat").permissions().mode() & 0o7777;
        let dir = tempfile::tempdir().expect("cache directory");
        let entry = CachedBundle {
            dump: b"[\"n\",\"6\"]".to_vec(), op_tags: BTreeMap::new(), signature: Signature::default(), built: 0, live: None,
        };
        let fresh = dir.path().join("fresh");
        let cache = CogCache::at(&fresh);
        cache.put("k", &entry);
        assert_eq!(mode(&fresh), 0o700, "a fresh cache is the account's alone");
        assert_eq!((mode(&fresh.join("k.dump.json")), mode(&fresh.join("k.tags.json"))), (0o600, 0o600));

        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755)).expect("open it up");
        assert!(cache.get("k").is_some(), "a directory this account owns is used");
        assert_eq!(mode(&fresh), 0o700, "once it is tightened");
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755)).expect("open it up");
        assert_eq!(private_dir(&fresh), Ok(Private::Tightened { was: 0o755 }));
        assert_eq!(private_dir(&fresh), Ok(Private::AsFound));

        let other = std::fs::metadata(&fresh).expect("stat").uid() + 1;
        as_owner(other, || {
            assert!(cache.get("k").is_none(), "another account's cache is not read");
            cache.put("j", &entry);
        });
        assert!(!fresh.join("j.dump.json").exists(), "nor written");
        assert!(as_owner(other, || private_dir(&fresh)).is_err_and(|why| why.contains("owned by uid")));
    }

    /// A bundle the codec refuses is answered live and never stored. The
    /// uncached path this cache replaced ran such a value, and a cache may
    /// not turn a compile that worked into a compile that fails.
    #[test]
    fn a_bundle_the_codec_refuses_still_answers() {
        let mut deep = crate::value::nat_u(0);
        for _ in 0..(crate::codec::MAX_FULL_DUMP_DEPTH + 2) {
            deep = app(deep, crate::value::nat_u(0));
        }
        assert!(crate::codec::dump_full(&deep).is_err(), "the codec refuses it");

        let refused = CachedBundle::of(&deep, &BTreeMap::new(), &Signature::default());
        assert!(!refused.storable(), "there is nothing to remember");
        assert!(refused.value().is_ok(), "and the compile still answers");

        let dir = tempfile::tempdir().expect("cache directory");
        let cache = CogCache::at(dir.path());
        cache.put("k", &refused);
        assert!(cache.get("k").is_none(), "nothing was written");
    }

    /// A comment, a blank line or a test module is not an evaluator edit;
    /// code is, and so is text inside a literal that looks like either.
    #[test]
    fn the_answerer_reads_code_not_comments_or_tests() {
        let base = "fn step(x: u8) -> u8 {\n    x + 1 // add\n}\n";
        let noted = "//! header\n/// doc\nfn step(x: u8) -> u8 {\n    /* a /* nested */ note */ x + 1\n}\n\n\
                     #[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { let s = \"}\"; let c = '}'; }\n}\n";
        assert_eq!(answerer_text(base), answerer_text(noted));
        for edited in [
            "fn step(x: u8) -> u8 {\n    x + 2\n}\n",
            "fn step(x: u8) -> u8 { x + 1 }\nfn more() {}\n",
            "fn step(x: u8) -> u8 {\n    x + 1\n}\n#[cfg(test)]\nconst LIMIT: u8 = 1;\n",
        ] {
            assert_ne!(answerer_text(base), answerer_text(edited), "{edited}");
        }
        let quoted = "fn f() -> &'static str { \"// kept /* kept */ }\" }";
        assert_eq!(answerer_text(quoted), quoted);
        let raw = "fn f() -> &'static str { r#\"a \" // kept\"# }";
        assert_eq!(answerer_text(raw), raw);
        // This file as the answerer reads it: this module gone, the reader kept.
        let text = answerer_text(include_str!("selfhost.rs"));
        assert!(!text.contains("fn each_part_of_the_key_separates"));
        assert!(text.contains("fn answerer_text(source: &str) -> String {"));
    }

    /// Every part of the key decides the answer, the seed most of all: a new
    /// compiler can never be served an artifact the old one wrote.
    ///
    /// Two parts no argument can vary — the drive preamble and the build
    /// identity — are held by the pinned digest instead, which is the only
    /// way a test can notice one being dropped from `parts`. It moves when
    /// `CACHE_FORMAT_EPOCH` is bumped, and that is the point: an epoch that
    /// did not change every key would be decoration. Recompute and paste it
    /// with the bump. It is taken under a fixed answerer, because the real
    /// one moves with every edit to this file.
    #[test]
    fn each_part_of_the_key_separates() {
        let seed = b"a compiler image".to_vec();
        let base = CogCache::key(&seed, "source", "Module", "entry");
        let mut other_seed = seed.clone();
        other_seed.push(b'!');
        assert_ne!(base, CogCache::key(&other_seed, "source", "Module", "entry"));
        assert_ne!(base, CogCache::key(&seed, "source!", "Module", "entry"));
        assert_ne!(base, CogCache::key(&seed, "source", "Module!", "entry"));
        assert_ne!(base, CogCache::key(&seed, "source", "Module", "entry!"));
        // Length prefixes, so no two fields can be slid into each other.
        assert_ne!(
            CogCache::key(&seed, "ab", "c", "entry"),
            CogCache::key(&seed, "a", "bc", "entry")
        );
        let fixed = CogCache::key_under(b"an answerer", &seed, "source", "Module", "entry");
        assert_ne!(fixed, CogCache::key_under(b"another answerer", &seed, "source", "Module", "entry"),
            "an evaluator edit moves every key");
        assert_eq!(
            fixed, "1ac0570da47fc71375e4c43a39d9fb18d291e454c3e09af7830f2fd619125455",
            "the preamble and the build identity are in the key"
        );
    }

    /// Two compilers missing the same module at once compile it once: the
    /// second waits its turn and finds the first one's answer.
    #[test]
    fn concurrent_misses_compile_once() {
        let dir = tempfile::tempdir().expect("cache directory");
        let source = "eff Agent { turn : Nat -> Nat }\nlet turn : Nat -> Nat = fn n -> n\n";
        let seed = seed();
        let compiles: u64 = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..2)
                .map(|_| {
                    let (seed, path) = (seed.clone(), dir.path().to_path_buf());
                    scope.spawn(move || {
                        let mut compiler = CogCompiler::new(seed, CogCache::at(path));
                        compiler.entry(source, "Demo.Turn", "turn").expect("compile");
                        clear_jets();
                        compiler.compiles()
                    })
                })
                .collect();
            workers.into_iter().map(|worker| worker.join().expect("worker")).sum()
        });
        assert_eq!(compiles, 1, "the waiting compiler reads the answer instead of compiling");
    }
}
```

## The gate

Phase 5's stages, cheapest first. Stage (b) is the gate and its expected
output needs no fixture: the reference self-host is a **fixed point**, so
compiling `Compiler.gls` must reproduce `Compiler.plan` byte-for-byte —
verified locally at 37m51s, 1,184,734 bytes, byte-identical to the vendored
seed.

<a name="chunk-selfhost-gate"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-gate`</sub>

```rust {#selfhost-gate}
#[cfg(test)]
mod gate {
    use super::*;
    use crate::assembler::load_module;

    fn root() -> std::path::PathBuf {
        crate::selfhost::source_root()
            .join("third-party")
            .to_path_buf()
    }

    fn compiler_env() -> Env {
        load_module(&std::fs::read_to_string(root().join("gallowglass/compiler/dist/Compiler.plan")).expect("Compiler.plan"))
            .expect("load")
    }

    /// The encoding, checked with the COMPILER'S OWN accessors rather than
    /// ours. This is the clause that would have caught D-017 in seconds.
    #[test]
    fn s1_bytes_encoding_reads_back() {
        let env = compiler_env();
        let src = "external mod Reaver.BPLAN {\n  add : Nat → Nat → Nat\n}\n";
        let b = encode_bytes(&env, src).expect("encode");
        let call = |name: &str, extra: Option<u64>| -> BigUint {
            let mut acc = apply(pin(env.get(name).expect(name).clone()), b.clone()).expect("apply");
            if let Some(x) = extra {
                acc = apply(acc, nat_big(BigUint::from(x))).expect("apply arg");
            }
            match &*force(acc).expect("force") {
                Val::Nat(n) => n.to_biguint(),
                other => panic!("{name}: expected a nat, got {other:?}"),
            }
        };
        assert_eq!(call("Compiler_bytes_length", None), BigUint::from(src.len()));
        for i in [0u64, 1, 2] {
            assert_eq!(
                call("Compiler_bytes_at", Some(i)),
                BigUint::from(src.as_bytes()[i as usize]),
                "byte {i} must read back as itself"
            );
        }
        // And the round trip through our own decoder agrees with the source.
        assert_eq!(decode_bytes(&b).expect("decode"), src.as_bytes());
    }
}
```

## Measuring a compile

A cold compile of the triage cell's `Fold` is 4.1 G machine steps, a minute
and a half in release, and the world cell's `Fold` (17 KB) is 0.16 G steps
and three seconds (`benchmarks/large.baseline.json`,
`benchmarks/small.baseline.json`). Nobody can cut that from a total. The cut needs three answers: which laws
the steps went to, which phase of the pipeline they were spent in, and
whether the cost grows faster than the source does.

`compile_profile` gets all three from one run. It loads the seed through a
`CogCompiler`, so the jets are armed exactly as every native site arms them
(`compiler_environment`), then compiles the module a phase at a time and
reads `machine.md`'s per-law counter at each boundary. The per-law rows
need `observability`, because that feature is what compiles the counter in;
built without it, the bin reports the same steps and no rows
(`law_profile: false` in the report), which is the build its benchmark mode
("Benchmarks", below) measures. The bin needs `x0k-subscriber` either way:
it installs x0k's subscriber, which writes what it and the machine emit as
rows, and the library itself depends on `tracing` alone (`machine.md`, "What
a segment reports"):

```text
cargo build --release -p x0k-plan --features observability,x0k-subscriber --bin compile_profile
compile_profile substrate/cells/triage/gls/fold.gls --out triage.json
compile_profile substrate/cells/triage/gls/fold.gls --prefix 0.125,0.25,0.5 --timeout-secs 1800
compile_profile cells/x/gls/fold.gls --via-cog --entry step --cache off
```

The report is JSON, written to `--out` or to stdout. Each point carries its
source size, total steps, the unattributed share, jet fires and wall time.
It also carries the heaviest laws by exclusive steps, a per-phase breakdown
with each phase's own heaviest laws, and the `CogCache` key this compile
would be filed under. That key hashes the evaluator's source, the seed, the
source text and the module name, so it identifies the build and
configuration measured, and it is the key a gate's cog warm names. A summary
also goes to stderr. When the timeline is reachable, each point is sent
there as a `vm.compile.profile` row and each phase as a `vm.compile.phase`
row, so `query_timeline_sql` can compare runs across days.

The phases are the ones `compile_module` runs: lex, record-type collection,
parse, resolve, code generation, emit, and the host-side byte decode. The
bin calls those `Compiler_*` bindings itself instead of going through
`compile_module`. The reason is the cache. Any edit to `selfhost.rs`
changes the `answerer` hash in every `CogCache` key, and so voids every warm
entry on every machine. A phase hook inside the library would cost a full
re-warm just to add a measurement. The price is a copy of seven calls, and
they must stay in step with `compile-module`. `--via-cog` is the check on
that copy: it runs the production call, `CogCompiler::assembler` (or
`entries`, given `--entry`), as a single unphased window, and the two modes
must report the same `asm_blake3`. `--via-cog` is also the only mode that
uses a cache, and only when `--cache DIR` names one. The default is `off`,
because a warm hit measures nothing.

`--prefix F,F,…` measures growth. Each fraction cuts the source before the
last top-level declaration that starts inside that share of its bytes, and
compiles the result. Each point runs on a fresh thread. The memo table, the
law counter and the jet registry are all thread-local, so each point gets a
fresh machine, and none is warmed by the point before it. With two or more
points the report fits steps ∝ bytesᵏ. It gives the exponent k for the
whole compile, for each phase, and for each of the heaviest laws of the
largest point. A law whose k is well above the whole compile's k is the
superlinear part of the cost.

A phase's window counts the work its call forces, and the parse and resolve
results are lazy, so resolve work that codegen forces is counted as
codegen's, and work the emitted text forces is counted as decode's. To
attribute a cost to a pass, force what the pass reads before opening its
window. Codegen's SCC pass is linear in a module's top-level lets since
Gallowglass divergence 47 (its tables are name maps): a module of 2,001
independent lets compiles in 0.48 G steps at k ≈ 1.00. Run over the sci
cell's `Fold` (176 KB, 4,240 lines) in windows that each force one thing
first (parse, the resolver's table, the resolved bodies with the dependency
graph, `cg_tarjan_scc`, `compile_program`, emit with decode), the whole
compile takes 2.4 G steps and fits k ≈ 1.02 over its quarter, half and whole,
since divergence 48. Before it, the resolver's table and codegen's globals
list were built with `assoc_insert`, whose lazy removal left a filter per
entry that every later walk re-ran: 5.3 G steps at k ≈ 1.30, 2.4 G of them
in the window that forces the resolved bodies. Emit with decode is linear
(k ≈ 1.03, 1.45 G steps at the whole fold); the bodies and graph window
still grows as bytes^1.38 over the top half (`third-party/gallowglass/FORK.md`,
divergence 48).

A cut can fail. If the module refers forward to something the cut removed,
the compiler writes its refusal marker into the output and the point
reports `refused` with the name. `--timeout-secs` is a wall-clock cap for
each point. The machine has no hook that can abandon a reduction partway,
so when a point runs out of time the report is written with what finished,
and the process exits 124.

<a name="chunk-compile-profile-bin"></a><sub>[`src/bin/compile_profile.rs`](../../crates/x0k-plan/src/bin/compile_profile.rs) · `#compile-profile-bin`</sub>

```rust {#compile-profile-bin file="src/bin/compile_profile.rs"}
//! `compile_profile` — one cold self-host compile of a Gallowglass module,
//! measured phase by phase and law by law
//! (`x0k:implementation/plan-vm/self-host`, "Measuring a compile").
//!
//! ```text
//! compile_profile <source.gls> [--module NAME] [--entry NAME]... [--seed Compiler.plan]
//!                 [--via-cog] [--cache DIR|off] [--prefix F,F,...] [--top N]
//!                 [--timeout-secs S] [--out FILE]
//! compile_profile --bench SET [--sets FILE] [--only ID]... [--repeat N] [--callgrind]
//!                 [--compare BASELINE.json] [--out FILE]
//! compile_profile --compare BASELINE.json --against RESULT.json [--sets FILE]
//! ```

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use num_bigint::BigUint;
use serde_json::{json, Map, Value};
use x0k_plan::assembler::Env;
use x0k_plan::codec::{dump_full, load_full};
use x0k_plan::eval::{
    apply, clear_jets, force, jet_fire_count, memory_spent, set_jet_mode, JetMode, Segment,
    SegmentLabel, SegmentReport,
};
#[cfg(feature = "observability")]
use x0k_plan::eval::{law_step_counts, law_steps_unattributed, reset_law_steps};
use x0k_plan::selfhost::{
    compile_cog_in_set, compile_module, decode_bytes, encode_bytes, evaluator_build, CogCache,
    CogCompiler,
};
use x0k_plan::value::{nat_big, pin, str_nat, V};

/// Without `observability` the per-law counter is not compiled in: no rows
/// and nothing unattributed, which the report says (`law_profile: false`).
#[cfg(not(feature = "observability"))]
fn law_step_counts() -> Vec<(String, u64, u64)> {
    Vec::new()
}
#[cfg(not(feature = "observability"))]
fn law_steps_unattributed() -> u64 {
    0
}
#[cfg(not(feature = "observability"))]
fn reset_law_steps() {}

/// The tracked compiler seed, in the checkout this run works in.
fn default_seed() -> String {
    x0k_plan::selfhost::source_root()
        .join("third-party/gallowglass/compiler/dist/Compiler.plan")
        .display()
        .to_string()
}

const USAGE: &str = "usage: compile_profile <source.gls> [--module NAME] [--entry NAME]... \
    [--seed Compiler.plan] [--via-cog] [--cache DIR|off] [--prefix F,F,...] [--top N] \
    [--timeout-secs S] [--out FILE]\n   or: compile_profile --bench SET [--sets FILE] [--only ID]... \
    [--repeat N] [--callgrind] [--compare BASELINE.json] [--out FILE]\n   or: compile_profile \
    --compare BASELINE.json --against RESULT.json [--sets FILE]";

struct Args {
    source: String,
    module: String,
    entries: Vec<String>,
    seed: String,
    via_cog: bool,
    cache: String,
    prefixes: Vec<f64>,
    top: usize,
    timeout: Option<Duration>,
    out: Option<String>,
    /// Benchmark mode ("Benchmarks", below): the set to run, the file that
    /// defines it, the cases to keep, how often each runs, and the baseline
    /// the result is held against.
    bench: Option<String>,
    sets: String,
    only: Vec<String>,
    repeat: usize,
    callgrind: bool,
    compare: Option<String>,
    against: Option<String>,
    /// Set in the child a Callgrind run starts: no hardware counters, whose
    /// syscall the simulator does not model.
    no_counters: bool,
    /// Set in the child each run is: run the one case once, in this process,
    /// and print the run.
    raw_run: bool,
}

fn take(rest: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    rest.next().ok_or_else(|| format!("{flag} wants a value"))
}

fn parse(argv: Vec<String>) -> Result<Args, String> {
    let mut source = None;
    let mut module = None;
    let mut args = Args {
        source: String::new(),
        module: String::new(),
        entries: Vec::new(),
        seed: default_seed(),
        via_cog: false,
        cache: "off".to_string(),
        prefixes: vec![1.0],
        top: 20,
        timeout: None,
        out: None,
        bench: None,
        sets: DEFAULT_SETS.to_string(),
        only: Vec::new(),
        repeat: 1,
        callgrind: false,
        compare: None,
        against: None,
        no_counters: false,
        raw_run: false,
    };
    let mut rest = argv.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--module" => module = Some(take(&mut rest, "--module")?),
            "--entry" => args.entries.push(take(&mut rest, "--entry")?),
            "--seed" => args.seed = take(&mut rest, "--seed")?,
            "--via-cog" => args.via_cog = true,
            "--cache" => args.cache = take(&mut rest, "--cache")?,
            "--prefix" => {
                let list = take(&mut rest, "--prefix")?;
                args.prefixes = list
                    .split(',')
                    .map(|f| f.trim().parse::<f64>().map_err(|e| format!("--prefix {f}: {e}")))
                    .collect::<Result<_, _>>()?;
                if args.prefixes.iter().any(|f| !(*f > 0.0 && *f <= 1.0)) {
                    return Err("--prefix fractions lie in (0, 1]".to_string());
                }
            }
            "--top" => {
                let n = take(&mut rest, "--top")?;
                args.top = n.parse().map_err(|e| format!("--top {n}: {e}"))?;
            }
            "--timeout-secs" => {
                let n = take(&mut rest, "--timeout-secs")?;
                let secs = n.parse::<u64>().map_err(|e| format!("--timeout-secs {n}: {e}"))?;
                args.timeout = Some(Duration::from_secs(secs));
            }
            "--out" => args.out = Some(take(&mut rest, "--out")?),
            "--bench" => args.bench = Some(take(&mut rest, "--bench")?),
            "--sets" => args.sets = take(&mut rest, "--sets")?,
            "--only" => args.only.push(take(&mut rest, "--only")?),
            "--repeat" => {
                let n = take(&mut rest, "--repeat")?;
                args.repeat = match n.parse::<usize>() {
                    Ok(repeat) => repeat.max(1),
                    Err(error) => return Err(format!("--repeat {n}: {error}")),
                };
            }
            "--callgrind" => args.callgrind = true,
            "--compare" => args.compare = Some(take(&mut rest, "--compare")?),
            "--against" => args.against = Some(take(&mut rest, "--against")?),
            "--no-counters" => args.no_counters = true,
            "--raw-run" => args.raw_run = true,
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}\n{USAGE}")),
            _ if source.is_none() => source = Some(arg),
            _ => return Err(USAGE.to_string()),
        }
    }
    if args.bench.is_some() || args.against.is_some() {
        return Ok(args);
    }
    args.source = source.ok_or(USAGE)?;
    args.module = module.unwrap_or_else(|| module_name_for(&args.source));
    Ok(args)
}
```

A module's default name follows `tools/gls`. Whatever comes after the path's
first `gls` directory is joined with dots, and each part is camel-cased, so
`cells/triage/gls/fold.gls` compiles as `Fold`. The name is part of the
cache key, so a profile run under another name would be filed under a
different key than production's:

<a name="chunk-compile-profile-bin-2"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn module_name_for(path: &str) -> String {
    let stem = std::path::Path::new(path).with_extension("");
    let parts: Vec<&str> = stem.iter().filter_map(|part| part.to_str()).collect();
    let named = match parts.iter().position(|part| *part == "gls") {
        Some(at) if at + 1 < parts.len() => &parts[at + 1..],
        _ => &parts[parts.len().saturating_sub(1)..],
    };
    named.iter().map(|part| camel(part)).collect::<Vec<_>>().join(".")
}

fn camel(part: &str) -> String {
    part.split(['_', '-'])
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect()
}

/// The source cut before the last top-level declaration starting within
/// the first `fraction` of its bytes. A declaration starts on a line whose
/// first byte is a letter (`let`, `type`, `use`, `external`), so indented
/// variants, closing braces and comments stay with the declaration above.
fn prefix(source: &str, fraction: f64) -> &str {
    if fraction >= 1.0 {
        return source;
    }
    let target = (source.len() as f64 * fraction) as usize;
    let mut cut = None;
    let mut at = 0usize;
    for line in source.split_inclusive('\n') {
        if at > 0 && line.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            if at > target && cut.is_some() {
                break;
            }
            cut = Some(at);
        }
        at += line.len();
    }
    &source[..cut.unwrap_or(source.len())]
}
```

A snapshot is the counter at one instant. Rows are summed by name, since
two laws can share one name and a reader acts on names. The difference
between two snapshots is a window, and a window is what gets reported:
the whole compile, and each of its phases.

<a name="chunk-compile-profile-bin-3"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
#[derive(Clone)]
struct Snapshot {
    laws: HashMap<String, (u64, u64)>,
    unattributed: u64,
    jet_fires: u64,
    at: Instant,
}

fn snapshot() -> Snapshot {
    let mut laws: HashMap<String, (u64, u64)> = HashMap::new();
    for (name, steps, entries) in law_step_counts() {
        let row = laws.entry(name).or_default();
        row.0 += steps;
        row.1 += entries;
    }
    Snapshot { laws, unattributed: law_steps_unattributed(), jet_fires: jet_fire_count(), at: Instant::now() }
}

/// The window from `from` to `to`, as a JSON object, plus its full
/// per-law step table (the growth fit wants rows past the top N).
fn window(from: &Snapshot, to: &Snapshot, top: usize) -> (Map<String, Value>, HashMap<String, u64>) {
    let mut rows: Vec<(&String, u64, u64)> = to
        .laws
        .iter()
        .filter_map(|(name, &(steps, entries))| {
            let (s0, e0) = from.laws.get(name).copied().unwrap_or((0, 0));
            let (steps, entries) = (steps.saturating_sub(s0), entries.saturating_sub(e0));
            (steps > 0 || entries > 0).then_some((name, steps, entries))
        })
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let attributed: u64 = rows.iter().map(|row| row.1).sum();
    let unattributed = to.unattributed.saturating_sub(from.unattributed);
    let steps = attributed + unattributed;
    let share = |n: u64| if steps == 0 { 0.0 } else { n as f64 / steps as f64 };
    let top_rows: Vec<Value> = rows
        .iter()
        .take(top)
        .map(|(law, s, e)| json!({ "law": law, "steps": s, "entries": e, "share": share(*s) }))
        .collect();
    let table = rows.iter().map(|(law, s, _)| ((*law).clone(), *s)).collect();
    let object = json!({
        "steps": steps,
        "attributed": attributed,
        "unattributed": unattributed,
        "unattributed_share": share(unattributed),
        "jet_fires": to.jet_fires.saturating_sub(from.jet_fires),
        "seconds": (to.at - from.at).as_secs_f64(),
        "laws": rows.len(),
        "top": top_rows,
    });
    let Value::Object(object) = object else { unreachable!("json! of an object literal") };
    (object, table)
}
```

The phased compile is `compile_module`'s pipeline with a mark after each
call, and it must be kept in step with that chunk. There is one difference.
`apply` returns as soon as it has built the saturated call, so an unforced
pipeline does all of its work in the final byte decode (the first run of
this bin charged 99.99% of the world `Fold` to `decode`). So each phase's
result is forced to normal form before the mark. That can do work
production never does: a field no later phase reads is still built. The
phased total is therefore an upper bound, and the gap between it and a
`--via-cog` run of the same source is the price of the split:

<a name="chunk-compile-profile-bin-4"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn call(env: &Env, name: &str, args: Vec<V>) -> Result<V, String> {
    let law = env.get(name).ok_or_else(|| format!("{name} is not bound in the compiler seed"))?;
    let mut value = pin(law.clone());
    for arg in args {
        value = apply(value, arg).map_err(|e| format!("{name}: {e}"))?;
    }
    force(value).map_err(|e| format!("{name}: {e}"))
}

fn phased(env: &Env, source: &str, module: &str, mark: &mut dyn FnMut(&'static str)) -> Result<Vec<u8>, String> {
    let one = || nat_big(BigUint::from(1u32));
    let bytes = encode_bytes(env, source).map_err(|e| e.to_string())?;
    let tokens = call(env, "Compiler_lex", vec![bytes, nat_big(BigUint::ZERO), one(), one()])?;
    mark("lex");
    let records = call(env, "Compiler_collect_record_types", vec![tokens.clone()])?;
    mark("collect_record_types");
    let declarations = call(env, "Compiler_parse_program", vec![records, tokens])?;
    mark("parse");
    let name = nat_big(str_nat(module));
    let resolved = call(env, "Compiler_resolve_program", vec![declarations, name.clone()])?;
    mark("resolve");
    let compiled = call(env, "Compiler_compile_program", vec![resolved, name])?;
    mark("codegen");
    let emitted = call(env, "Compiler_emit_program", vec![compiled])?;
    mark("emit");
    let assembler = decode_bytes(&emitted).map_err(|e| e.to_string())?;
    mark("decode");
    Ok(assembler)
}

/// The production call, unphased: what a gate's cog warm runs.
fn via_cog(compiler: &mut CogCompiler, source: &str, module: &str, entries: &[String]) -> Result<Vec<u8>, String> {
    if entries.is_empty() {
        return compiler.assembler(source, module).map_err(|e| e.to_string());
    }
    let names: Vec<&str> = entries.iter().map(String::as_str).collect();
    let bundles = compiler.entries(source, module, &names).map_err(|e| e.to_string())?;
    Ok(bundles.into_values().flat_map(|bundle| bundle.dump).collect())
}

/// The name the compiler refused, if it wrote its marker at a symbol start
/// (`refuse_marked` in this chapter says why mid-symbol does not count).
fn refusal(assembler: &[u8]) -> Option<String> {
    const MARKER: &[u8] = b"__glserr__";
    let at = assembler.windows(MARKER.len()).enumerate().find(|(i, w)| {
        *w == MARKER && (*i == 0 || !(assembler[i - 1].is_ascii_alphanumeric() || assembler[i - 1] == b'_'))
    })?.0;
    let rest = &assembler[at + MARKER.len()..];
    let end = rest.iter().position(|b| b.is_ascii_whitespace() || *b == b'(' || *b == b')').unwrap_or(rest.len());
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}
```

A point is one compile of one cut. Loading the seed also reduces, so it
comes before the counter is reset, the same rule `law_profile` follows.
Otherwise every row would carry a constant that has nothing to do with the
module.

<a name="chunk-compile-profile-bin-5"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn run_point(args: &Args, seed: &[u8], text: &str, fraction: f64) -> (Value, HashMap<String, u64>) {
    let mut point = Map::new();
    point.insert("fraction".into(), json!(fraction));
    point.insert("source_bytes".into(), json!(text.len()));
    point.insert("source_lines".into(), json!(text.lines().count()));
    point.insert("cache_key".into(), json!(CogCache::key(seed, text, &args.module, "#assembler")));
    let cache = match args.cache.as_str() {
        "off" => CogCache::none(),
        dir => CogCache::at(dir),
    };
    let mut compiler = CogCompiler::new(seed.to_vec(), cache);
    let loading = Instant::now();
    if let Err(error) = compiler.env() {
        point.insert("status".into(), json!("error"));
        point.insert("error".into(), json!(error.to_string()));
        return (Value::Object(point), HashMap::new());
    }
    point.insert("seed_load_seconds".into(), json!(loading.elapsed().as_secs_f64()));
    reset_law_steps();
    let start = snapshot();
    let mut phases = Vec::new();
    let result = if args.via_cog {
        via_cog(&mut compiler, text, &args.module, &args.entries)
    } else {
        let env = compiler.env().map_err(|e| e.to_string());
        let mut last = start.clone();
        let mut mark = |phase: &'static str| {
            let now = snapshot();
            let (mut row, _) = window(&last, &now, args.top);
            row.insert("phase".into(), json!(phase));
            phases.push(Value::Object(row));
            last = now;
        };
        env.and_then(|env| phased(env, text, &args.module, &mut mark))
    };
    let (total, table) = window(&start, &snapshot(), args.top);
    match &result {
        Ok(assembler) => {
            let status = match refusal(assembler) {
                Some(name) => {
                    point.insert("refused".into(), json!(name));
                    "refused"
                }
                None => "ok",
            };
            point.insert("status".into(), json!(status));
            point.insert("asm_bytes".into(), json!(assembler.len()));
            point.insert("asm_blake3".into(), json!(blake3::hash(assembler).to_hex().to_string()));
        }
        Err(error) => {
            point.insert("status".into(), json!("error"));
            point.insert("error".into(), json!(error));
        }
    }
    point.extend(total);
    point.insert("phases".into(), Value::Array(phases));
    (Value::Object(point), table)
}
```

The growth fit is least squares on logarithms: `ln steps = k · ln bytes + c`.
It uses only the points that compiled (`ok`). Each law is fitted over the
points where it appears at all.

<a name="chunk-compile-profile-bin-6"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn exponent(samples: &[(f64, f64)]) -> Option<f64> {
    let logs: Vec<(f64, f64)> =
        samples.iter().filter(|(x, y)| *x > 0.0 && *y > 0.0).map(|(x, y)| (x.ln(), y.ln())).collect();
    if logs.len() < 2 {
        return None;
    }
    let n = logs.len() as f64;
    let (mx, my) = (logs.iter().map(|p| p.0).sum::<f64>() / n, logs.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = logs.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = logs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    (sxx > 0.0).then(|| sxy / sxx)
}

fn growth(points: &[Value], tables: &[HashMap<String, u64>], top: usize) -> Value {
    let ok: Vec<usize> = (0..points.len()).filter(|&i| points[i]["status"] == "ok").collect();
    if ok.len() < 2 {
        return Value::Null;
    }
    let bytes = |i: usize| points[i]["source_bytes"].as_f64().unwrap_or(0.0);
    let total: Vec<(f64, f64)> = ok.iter().map(|&i| (bytes(i), points[i]["steps"].as_f64().unwrap_or(0.0))).collect();
    let mut by_phase: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for &i in &ok {
        for phase in points[i]["phases"].as_array().into_iter().flatten() {
            let name = phase["phase"].as_str().unwrap_or("?").to_string();
            by_phase.entry(name).or_default().push((bytes(i), phase["steps"].as_f64().unwrap_or(0.0)));
        }
    }
    let largest = *ok.iter().max_by(|a, b| bytes(**a).total_cmp(&bytes(**b))).expect("two points");
    let mut heaviest: Vec<(&String, &u64)> = tables[largest].iter().collect();
    heaviest.sort_by(|a, b| b.1.cmp(a.1));
    let laws: Vec<Value> = heaviest
        .into_iter()
        .take(top)
        .map(|(law, steps)| {
            let samples: Vec<(f64, f64)> =
                ok.iter().filter_map(|&i| tables[i].get(law).map(|s| (bytes(i), *s as f64))).collect();
            json!({ "law": law, "steps_at_largest": steps, "exponent": exponent(&samples) })
        })
        .collect();
    json!({
        "fit": "steps ∝ source_bytes^k, least squares on logs over ok points",
        "points": ok.len(),
        "exponent": exponent(&total),
        "phases": by_phase.iter().map(|(p, s)| (p.clone(), json!(exponent(s)))).collect::<Map<_, _>>(),
        "laws": laws,
    })
}
```

A point's rows go onto the timeline, and a human summary goes to stderr:

<a name="chunk-compile-profile-bin-7"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn emit(module: &str, point: &Value) {
    let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    let top = |v: &Value| (v["top"][0]["law"].as_str().unwrap_or("").to_string(), v["top"][0]["steps"].as_u64().unwrap_or(0));
    let (top_law, top_law_steps) = top(point);
    tracing::info!(
        event_type = "vm.compile.profile",
        module = module,
        source_bytes = n(point, "source_bytes"),
        steps = n(point, "steps"),
        unattributed = n(point, "unattributed"),
        jet_fires = n(point, "jet_fires"),
        seconds = point["seconds"].as_f64().unwrap_or(0.0),
        status = point["status"].as_str().unwrap_or(""),
        cache_key = point["cache_key"].as_str().unwrap_or(""),
        top_law = top_law.as_str(),
        top_law_steps = top_law_steps,
        "one self-host compile, measured"
    );
    for phase in point["phases"].as_array().into_iter().flatten() {
        let (top_law, top_law_steps) = top(phase);
        tracing::info!(
            event_type = "vm.compile.phase",
            module = module,
            phase = phase["phase"].as_str().unwrap_or(""),
            source_bytes = n(point, "source_bytes"),
            steps = n(phase, "steps"),
            unattributed = n(phase, "unattributed"),
            jet_fires = n(phase, "jet_fires"),
            seconds = phase["seconds"].as_f64().unwrap_or(0.0),
            top_law = top_law.as_str(),
            top_law_steps = top_law_steps,
            "one phase of a self-host compile"
        );
    }
    eprintln!(
        "{module} f={} bytes={} status={} steps={} unattributed={:.1}% jet_fires={} seconds={:.1}",
        point["fraction"], n(point, "source_bytes"), point["status"].as_str().unwrap_or("?"),
        n(point, "steps"), point["unattributed_share"].as_f64().unwrap_or(0.0) * 100.0,
        n(point, "jet_fires"), point["seconds"].as_f64().unwrap_or(0.0),
    );
    for phase in point["phases"].as_array().into_iter().flatten() {
        eprintln!("  {:<22} {:>15} steps {:>9.1}s  top {}", phase["phase"].as_str().unwrap_or(""),
            n(phase, "steps"), phase["seconds"].as_f64().unwrap_or(0.0), phase["top"][0]["law"].as_str().unwrap_or("-"));
    }
    for row in point["top"].as_array().into_iter().flatten().take(10) {
        eprintln!("  {:6.2}% {:>15} entries={:>12} {}", row["share"].as_f64().unwrap_or(0.0) * 100.0,
            n(row, "steps"), n(row, "entries"), row["law"].as_str().unwrap_or(""));
    }
}
```

`main` runs the points in order, each on a thread of its own with a large
stack. The deepest value the triage `Fold` builds takes more native stack
to drop than a default thread has.

<a name="chunk-compile-profile-bin-8"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn report(args: &Args, seed: &[u8], points: &[Value], tables: &[HashMap<String, u64>]) -> Result<(), String> {
    let doc = json!({
        "tool": "compile_profile",
        "module": args.module,
        "source": args.source,
        "mode": if args.via_cog { "cog" } else { "phased" },
        "entries": args.entries,
        "build": {
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "law_profile": cfg!(feature = "observability"),
            "seed": args.seed,
            "seed_blake3": blake3::hash(seed).to_hex().to_string(),
            "cache": args.cache,
            "plans_env": std::env::var("X0K_PLAN_VM_PLANS").ok(),
        },
        "points": points,
        "growth": growth(points, tables, args.top),
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    match &args.out {
        Some(path) => std::fs::write(path, text + "\n").map_err(|e| format!("{path}: {e}")),
        None => {
            println!("{text}");
            Ok(())
        }
    }
}

fn main() -> Result<(), String> {
    let args = Arc::new(parse(std::env::args().skip(1).collect())?);
    // The timeline is optional here: a run under a bare shell still reports.
    let _ = x0k_env::init_logging("x0k-plan");
    if args.bench.is_some() || args.against.is_some() {
        match bench_main(&args) {
            Ok(code) => std::process::exit(code),
            Err(error) => return Err(error.to_string()),
        }
    }
    let seed: Arc<Vec<u8>> = Arc::new(std::fs::read(&args.seed).map_err(|e| format!("{}: {e}", args.seed))?);
    let text = std::fs::read_to_string(&args.source).map_err(|e| format!("{}: {e}", args.source))?;
    let (mut points, mut tables) = (Vec::new(), Vec::new());
    for &fraction in &args.prefixes {
        let cut = prefix(&text, fraction).to_string();
        let cut_bytes = cut.len();
        let (tx, rx) = mpsc::channel();
        let (a, s) = (Arc::clone(&args), Arc::clone(&seed));
        std::thread::Builder::new()
            .name(format!("compile-profile-{fraction}"))
            .stack_size(512 << 20)
            .spawn(move || {
                let _ = tx.send(run_point(&a, &s, &cut, fraction));
            })
            .map_err(|e| e.to_string())?;
        let waited = match args.timeout {
            Some(limit) => rx.recv_timeout(limit),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match waited {
            Ok((point, table)) => {
                emit(&args.module, &point);
                points.push(point);
                tables.push(table);
            }
            Err(why) => {
                let status = if why == RecvTimeoutError::Timeout { "timeout" } else { "panicked" };
                eprintln!("{} f={fraction} bytes={cut_bytes} status={status}", args.module);
                points.push(json!({ "fraction": fraction, "source_bytes": cut_bytes, "status": status }));
                tables.push(HashMap::new());
                if status == "timeout" {
                    report(&args, &seed, &points, &tables)?;
                    std::process::exit(124);
                }
            }
        }
    }
    report(&args, &seed, &points, &tables)
}
```

### Benchmarks

A profile answers *where* a compile's cost went. A benchmark answers a
narrower question, *did this change move it*, and the contract says what one
is (`x0k:implementation/plan-vm/contract`, "What a benchmark is"): a reduction
segment run on a pinned input, measured in layers by how little other load on
a shared host can move them. `--bench SET` is that measurement, grown into
this bin rather than written beside it, because a benchmark case is the same
compile a profile point is. What differs is the window, which is the segment
and nothing else, and what is read around it.

```text
cargo build --release -p x0k-plan --features x0k-subscriber --bin compile_profile
compile_profile --bench small --repeat 5 --callgrind --out small.json
compile_profile --bench small --repeat 5 --compare corpora/x0k/implementation/plan-vm/benchmarks/small.baseline.json
tools/heavy bench -- compile_profile --bench large --out large.json   # no slot, never queues
compile_profile --compare large.baseline.json --against large.json
```

The sets live in one file beside this chapter,
`corpora/x0k/implementation/plan-vm/benchmarks/sets.json`. Each case names
its input by path *and* by BLAKE3, and the file pins the compiler seed the
same way. The driver refuses to run a case whose bytes have moved, and prints
the hash it found, because a count measured on other input is not a
regression or an improvement of anything. The file also carries the
contract's numbers as data — the instruction gate, the Callgrind budget and
the simulator's measured rate — so a re-measurement that changes one is a
diff of that file.

A case is one of three kinds. A `compile` case is the module compile of one
source, or of a cut of it. A `value` case forces the value a contract vector
holds and dumps it. A `cog` case is a Servitor body compiled the way its host
compiles it: the source is several files joined by newlines (`source`, then
each of `append`), the modules it `use`s are named in `uses` in load order,
each pinned like the source, and the window compiles all of them
(`compile_cog_in_set`), loads the program and dumps the `entry`'s bundle.
The `uses` are listed rather than resolved at run time so that an edit to a
used module moves a pin, as an edit to the source does.

<a name="chunk-compile-profile-bin-9"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}

/// The benchmark sets, and the contract's numbers for them.
const DEFAULT_SETS: &str = "corpora/x0k/implementation/plan-vm/benchmarks/sets.json";

/// A path as given when it names a file from here, else from the checkout:
/// `sets.json` names inputs from the checkout, a person names results from
/// wherever they stand.
fn repo_path(path: &str) -> std::path::PathBuf {
    let given = std::path::Path::new(path);
    if given.is_absolute() || given.exists() { given.to_path_buf() } else { x0k_plan::selfhost::source_root().join(given) }
}

/// What stops a benchmark run, by what a person does about it.
#[derive(Debug)]
enum BenchError {
    /// A file the run reads or writes, and why it could not.
    File { path: String, source: std::io::Error },
    /// A JSON document that did not parse.
    Json { what: String, source: serde_json::Error },
    /// The evaluator refused, outside the measured window.
    Eval(x0k_plan::eval::EvalError),
    /// A pinned input whose bytes are not the pinned bytes.
    Moved { path: String, pinned: String, found: String },
    /// `sets.json` or the command line does not say something it must.
    Sets(String),
    /// A child process, or a thread, could not be started or read.
    Process(std::io::Error),
}

impl std::fmt::Display for BenchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BenchError::File { path, source } => write!(f, "{path}: {source}"),
            BenchError::Json { what, source } => write!(f, "{what}: {source}"),
            BenchError::Eval(error) => write!(f, "{error}"),
            BenchError::Moved { path, pinned, found } => write!(
                f,
                "{path} has moved: pinned {pinned}, found {found}. A moved input is re-pinned in \
                 sets.json and re-baselined in the same change, never compared"
            ),
            BenchError::Sets(what) => write!(f, "{what}"),
            BenchError::Process(error) => write!(f, "child process: {error}"),
        }
    }
}

impl From<x0k_plan::eval::EvalError> for BenchError {
    fn from(error: x0k_plan::eval::EvalError) -> BenchError {
        BenchError::Eval(error)
    }
}

fn read_bench_json(path: &str) -> Result<Value, BenchError> {
    let text = std::fs::read_to_string(repo_path(path))
        .map_err(|source| BenchError::File { path: path.to_string(), source })?;
    serde_json::from_str(&text).map_err(|source| BenchError::Json { what: path.to_string(), source })
}

/// One benchmark case, as `sets.json` writes it.
#[derive(Clone)]
struct Case {
    id: String,
    /// `compile`: the module compile of `source`; `value`: forcing the
    /// value a contract vector holds; `cog`: a body compiled with the
    /// modules it uses, and its entry's bundle dumped.
    kind: String,
    source: String,
    blake3: String,
    /// For a JSON input, the field that holds the text to compile.
    field: Option<String>,
    module: String,
    fraction: f64,
    /// Further sources joined after `source`, each with a newline between,
    /// as (path, blake3).
    append: Vec<(String, String)>,
    /// The modules a `cog` case uses, in load order, as (module, path, blake3).
    uses: Vec<(String, String, String)>,
    /// The entry a `cog` case bundles.
    entry: Option<String>,
}

fn cases_of(sets: &Value, set: &str) -> Result<Vec<Case>, BenchError> {
    let listed =
        sets["sets"][set].as_array().ok_or_else(|| BenchError::Sets(format!("no set {set:?} in the sets file")))?;
    let pin = |item: &Value, key: &str| {
        item[key].as_str().map(str::to_string).ok_or_else(|| BenchError::Sets(format!("a pinned input without its {key}")))
    };
    listed
        .iter()
        .map(|case| {
            let text = |key: &str| case[key].as_str().map(str::to_string);
            let list = |key: &str| case[key].as_array().cloned().unwrap_or_default();
            Ok(Case {
                id: text("id").ok_or_else(|| BenchError::Sets("a case without an id".into()))?,
                kind: text("kind").unwrap_or_else(|| "compile".to_string()),
                source: text("source").ok_or_else(|| BenchError::Sets("a case without a source".into()))?,
                blake3: text("blake3").ok_or_else(|| BenchError::Sets("a case without its blake3".into()))?,
                field: text("field"),
                module: text("module").unwrap_or_default(),
                fraction: case["fraction"].as_f64().unwrap_or(1.0),
                append: list("append")
                    .iter()
                    .map(|part| Ok((pin(part, "source")?, pin(part, "blake3")?)))
                    .collect::<Result<_, BenchError>>()?,
                uses: list("uses")
                    .iter()
                    .map(|used| Ok((pin(used, "module")?, pin(used, "source")?, pin(used, "blake3")?)))
                    .collect::<Result<_, BenchError>>()?,
                entry: text("entry"),
            })
        })
        .collect()
}

/// A case's input: its source with each appended part, and the sources of
/// the modules it uses, every file refused when it is not the pinned bytes.
fn case_input(case: &Case) -> Result<(Vec<u8>, Vec<(String, String)>), BenchError> {
    let mut input = pinned(&case.source, &case.blake3)?;
    for (path, blake3) in &case.append {
        input.push(b'\n');
        input.extend(pinned(path, blake3)?);
    }
    let uses = case
        .uses
        .iter()
        .map(|(module, path, blake3)| Ok((module.clone(), String::from_utf8_lossy(&pinned(path, blake3)?).into_owned())))
        .collect::<Result<_, BenchError>>()?;
    Ok((input, uses))
}

/// The bytes a case pins, refused when they are not the pinned bytes.
fn pinned(path: &str, expected: &str) -> Result<Vec<u8>, BenchError> {
    let bytes =
        std::fs::read(repo_path(path)).map_err(|source| BenchError::File { path: path.to_string(), source })?;
    let found = blake3::hash(&bytes).to_hex().to_string();
    if found != expected {
        return Err(BenchError::Moved { path: path.to_string(), pinned: expected.to_string(), found });
    }
    Ok(bytes)
}
```

The window is one function, `bench_segment`, which opens a segment labelled
with the case's id, runs the work, and closes it. It is never inlined, because
its name is what Callgrind's `--toggle-collect` selects, so that the seed's
load and the input's decode, which come before it, are simulated but not
counted. Around it the driver reads the per-thread counters. The compile is
`compile_module` with the jets armed the way `CogCompiler` arms them for a
production compile; a `cog` case is `compile_cog_in_set` under the same jets,
and the dump of its entry's bundle; a `value` case forces a vector's value
and hashes its dump. Besides the machine's counts the window reads the bytes
its runs built (`memory_spent`, the count a host's memory allowance is
compared against), which is exact like them and kept with them. Every run
is a child process of its own, which runs the case on a thread with the
large stack the triage `Fold` needs, so no run inherits anything from the
one before it — not the machine's tables, and not the allocator's.

<a name="chunk-compile-profile-bin-10"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
/// The measured window: one segment around `work` and nothing else. Never
/// inlined, because Callgrind's `--toggle-collect` selects it by name.
#[inline(never)]
fn bench_segment(
    id: &str,
    work: impl FnOnce() -> Result<Vec<u8>, BenchError>,
) -> (Result<Vec<u8>, BenchError>, Option<SegmentReport>) {
    let segment = Segment::open_as(SegmentLabel {
        host: "compile_profile",
        bench: Some(id.to_string()),
        ..SegmentLabel::default()
    });
    let out = work();
    let outcome = if out.is_ok() { "ok" } else { "error" };
    (out, segment.finish(outcome))
}

/// One run of one case, on the calling thread: set up, open the counters,
/// run the window, read everything back.
fn measure_case(
    case: &Case,
    seed: &[u8],
    input: &[u8],
    uses: &[(String, String)],
    counters: bool,
) -> Result<Value, BenchError> {
    let json = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes).map_err(|source| BenchError::Json { what: case.source.clone(), source })
    };
    let text = match &case.field {
        Some(field) => json(input)?[field]
            .as_str()
            .ok_or_else(|| BenchError::Sets(format!("{}: no text field {field:?}", case.source)))?
            .to_string(),
        None => String::from_utf8_lossy(input).into_owned(),
    };
    let mut compiler = CogCompiler::new(seed.to_vec(), CogCache::none());
    let value = match case.kind.as_str() {
        "compile" | "cog" => {
            compiler.env()?;
            None
        }
        "value" => {
            clear_jets();
            Some(load_full(&json(text.as_bytes())?["value"])?)
        }
        other => return Err(BenchError::Sets(format!("unknown case kind {other:?}"))),
    };
    let cut = prefix(&text, case.fraction).to_string();
    let uses: Vec<(&str, &str)> = uses.iter().map(|(name, used)| (name.as_str(), used.as_str())).collect();
    let hw = if counters { hw::Counters::open() } else { None };
    let allocated = counting::snapshot();
    let built = memory_spent();
    let cpu = hw::thread_cpu_seconds();
    let wall = Instant::now();
    if let Some(hw) = &hw {
        hw.start();
    }
    let (out, report) = match value {
        None if case.kind == "cog" => {
            let env = compiler.env()?;
            let entry = case.entry.as_deref().ok_or_else(|| BenchError::Sets(format!("{}: a cog case names no entry", case.id)))?;
            set_jet_mode(JetMode::On);
            let run = bench_segment(&case.id, || {
                let bundle = compile_cog_in_set(env, &cut, &case.module, &uses)?.bundle(entry)?;
                serde_json::to_vec(&dump_full(&bundle)?).map_err(|source| BenchError::Json { what: case.id.clone(), source })
            });
            set_jet_mode(JetMode::Off);
            run
        }
        None => {
            let env = compiler.env()?;
            set_jet_mode(JetMode::On);
            let run = bench_segment(&case.id, || Ok(compile_module(env, &cut, &case.module)?.assembler));
            set_jet_mode(JetMode::Off);
            run
        }
        Some(value) => bench_segment(&case.id, || {
            let dump = dump_full(&force(value)?)?;
            Ok(dump.to_string().into_bytes())
        }),
    };
    let read = hw.as_ref().map(hw::Counters::read);
    let (wall, cpu) = (wall.elapsed().as_secs_f64(), hw::thread_cpu_seconds() - cpu);
    let built = memory_spent().saturating_sub(built);
    let allocated = counting::since(allocated);
    let report = report.ok_or_else(|| BenchError::Sets("the window's segment did not open".into()))?;
    let c = &report.counts;
    let (status, output) = match &out {
        Ok(bytes) => ("ok", blake3::hash(bytes).to_hex().to_string()),
        Err(error) => ("error", blake3::hash(error.to_string().as_bytes()).to_hex().to_string()),
    };
    Ok(json!({
        "status": status,
        "output_blake3": output,
        "configuration": {
            "build": report.configuration.build,
            "jet_registry": report.configuration.jet_registry,
            "jets": report.configuration.jets,
            "jet_mode": report.configuration.jet_mode.as_str(),
        },
        "counts": {
            "steps": c.steps, "law_calls": c.law_calls, "jet_fires": c.jet_fires,
            "memo_hits": c.memo_hits, "memo_misses": c.memo_misses, "memo_inserts": c.memo_inserts,
            "interior_steps": c.interior_steps, "traces": c.traces, "memory_built": built,
        },
        "allocations": {
            "allocs": allocated[0], "frees": allocated[1], "reallocs": allocated[2],
            "alloc_bytes": allocated[3],
        },
        "hw": read.map(|events| {
            events.into_iter().map(|(name, value, scaled)| (name.to_string(), json!({ "value": value, "multiplexed": scaled }))).collect::<Map<_, _>>()
        }),
        "cpu_seconds": cpu,
        "wall_seconds": wall,
    }))
}

/// One run on a fresh thread, so no run inherits another's tables.
fn run_case(
    case: &Case,
    seed: &Arc<Vec<u8>>,
    input: &Arc<(Vec<u8>, Vec<(String, String)>)>,
    counters: bool,
) -> Value {
    let case = case.clone();
    let (seed, input) = (Arc::clone(seed), Arc::clone(input));
    let ran = std::thread::Builder::new()
        .name(format!("bench-{}", case.id))
        .stack_size(512 << 20)
        .spawn(move || measure_case(&case, &seed, &input.0, &input.1, counters))
        .map(|thread| thread.join());
    match ran {
        Ok(Ok(Ok(run))) => run,
        Ok(Ok(Err(error))) => json!({ "status": "failed", "error": error.to_string() }),
        Ok(Err(_)) => json!({ "status": "failed", "error": "panicked" }),
        Err(error) => json!({ "status": "failed", "error": BenchError::Process(error).to_string() }),
    }
}

/// One run in a child process of its own. A run on a thread of this process
/// inherits the allocator's state from the runs before it, and that moved
/// instructions by 0.8% between a case's first run and the rest; a fresh
/// process starts every run from the same state.
fn run_child(args: &Args, case: &Case) -> Value {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return json!({ "status": "failed", "error": error.to_string() }),
    };
    let mut command = std::process::Command::new(exe);
    command
        .args(["--bench", args.bench.as_deref().unwrap_or(""), "--sets", &args.sets, "--only", &case.id, "--raw-run"])
        .stderr(std::process::Stdio::inherit());
    if args.no_counters {
        command.arg("--no-counters");
    }
    match command.output() {
        Ok(out) => serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| json!({ "status": "failed", "error": format!("child output: {e}") })),
        Err(error) => json!({ "status": "failed", "error": error.to_string() }),
    }
}
```

Counting allocations is the one count the machine does not keep, because
freeing is on its hottest path ("Freeing a deep value", `machine.md`). This
binary carries a counting global allocator instead: a thread-local increment
in front of each call to the system allocator, read around the window on the
thread that runs it. It is in this binary only, and it adds its own
instructions to every run of every case, the baseline's included, which is
why a result names the allocator it was taken under.

<a name="chunk-compile-profile-bin-11"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
mod counting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::thread::LocalKey;

    thread_local! {
        static ALLOCS: Cell<u64> = const { Cell::new(0) };
        static FREES: Cell<u64> = const { Cell::new(0) };
        static REALLOCS: Cell<u64> = const { Cell::new(0) };
        static BYTES: Cell<u64> = const { Cell::new(0) };
    }

    /// Const-initialized and without a destructor, so it can be touched
    /// from inside the allocator at any point in a thread's life.
    fn bump(counter: &'static LocalKey<Cell<u64>>, by: u64) {
        let _ = counter.try_with(|c| c.set(c.get().wrapping_add(by)));
    }

    pub struct Counting;

    // SAFETY: every call is forwarded unchanged to `System`; the counters
    // are thread-local cells and allocate nothing.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            bump(&ALLOCS, 1);
            bump(&BYTES, layout.size() as u64);
            // SAFETY: the caller's contract, passed on unchanged.
            unsafe { System.alloc(layout) }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            bump(&ALLOCS, 1);
            bump(&BYTES, layout.size() as u64);
            // SAFETY: the caller's contract, passed on unchanged.
            unsafe { System.alloc_zeroed(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            bump(&FREES, 1);
            // SAFETY: the caller's contract, passed on unchanged.
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            bump(&REALLOCS, 1);
            bump(&BYTES, new_size.saturating_sub(layout.size()) as u64);
            // SAFETY: the caller's contract, passed on unchanged.
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    /// This thread's allocations, frees, reallocations and bytes, so far.
    pub fn snapshot() -> [u64; 4] {
        let read = |c: &'static LocalKey<Cell<u64>>| c.try_with(Cell::get).unwrap_or(0);
        [read(&ALLOCS), read(&FREES), read(&REALLOCS), read(&BYTES)]
    }

    pub fn since(before: [u64; 4]) -> [u64; 4] {
        let now = snapshot();
        std::array::from_fn(|i| now[i].wrapping_sub(before[i]))
    }
}

#[global_allocator]
static ALLOCATOR: counting::Counting = counting::Counting;
```

Instructions retired come from the hardware, per thread, through
`perf_event_open(2)` with no crate between: a counter opened on the calling
thread (`pid` 0, any CPU), user space only, reset and enabled just before the
window and read just after. User space only is a choice: the kernel's
instructions on the thread's behalf are page faults and scheduler work, which
move with the host's memory pressure and not with the evaluator. Cycles, cache
misses and branch misses are opened the same way and only reported. A counter
the kernel multiplexed with another user's is scaled by its enabled and running
times, and the result says it was. arca's `perf_event_paranoid` is 1, which
allows all of this to an unprivileged process; where it is higher, or off
Linux, the counters are absent, the result says `"hw": null`, and `perf stat
-e instructions:u` around a `--only` run is the fallback.

<a name="chunk-compile-profile-bin-12"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
mod hw {
    /// The calling thread's CPU time, from the kernel's per-thread clock.
    pub fn thread_cpu_seconds() -> f64 {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: a valid out-pointer to a timespec on this stack.
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
    }

    #[cfg(target_os = "linux")]
    pub struct Counters {
        events: Vec<(&'static str, i32)>,
    }

    #[cfg(target_os = "linux")]
    impl Counters {
        /// `perf_event_attr` in its first published size (64 bytes), which
        /// every kernel accepts.
        fn open_one(config: u64) -> Option<i32> {
            #[repr(C)]
            struct Attr {
                kind: u32,
                size: u32,
                config: u64,
                sample_period: u64,
                sample_type: u64,
                read_format: u64,
                flags: u64,
                wakeup_events: u32,
                bp_type: u32,
                config1: u64,
            }
            const DISABLED: u64 = 1;
            const EXCLUDE_KERNEL: u64 = 1 << 5;
            const EXCLUDE_HV: u64 = 1 << 6;
            const TOTAL_TIME_ENABLED_AND_RUNNING: u64 = 1 | 2;
            let attr = Attr {
                kind: 0, // PERF_TYPE_HARDWARE
                size: std::mem::size_of::<Attr>() as u32,
                config,
                sample_period: 0,
                sample_type: 0,
                read_format: TOTAL_TIME_ENABLED_AND_RUNNING,
                flags: DISABLED | EXCLUDE_KERNEL | EXCLUDE_HV,
                wakeup_events: 0,
                bp_type: 0,
                config1: 0,
            };
            const PERF_FLAG_FD_CLOEXEC: libc::c_ulong = 8;
            // SAFETY: `attr` outlives the call; pid 0 and cpu -1 name this
            // thread on any CPU, with no group.
            let fd = unsafe {
                libc::syscall(libc::SYS_perf_event_open, &attr as *const Attr, 0, -1, -1, PERF_FLAG_FD_CLOEXEC)
            };
            (fd >= 0).then_some(fd as i32)
        }

        /// Instructions, or nothing; the reported events when they open.
        pub fn open() -> Option<Counters> {
            let mut events = vec![("instructions", Counters::open_one(1)?)];
            for (name, config) in [("cycles", 0), ("cache_misses", 3), ("branch_misses", 5)] {
                if let Some(fd) = Counters::open_one(config) {
                    events.push((name, fd));
                }
            }
            Some(Counters { events })
        }

        pub fn start(&self) {
            for &(_, fd) in &self.events {
                // SAFETY: fds this struct opened; RESET then ENABLE.
                unsafe {
                    libc::ioctl(fd, 0x2403 as _, 0);
                    libc::ioctl(fd, 0x2400 as _, 0);
                }
            }
        }

        /// Each event's count, scaled when the kernel multiplexed it.
        pub fn read(&self) -> Vec<(&'static str, u64, bool)> {
            self.events
                .iter()
                .map(|&(name, fd)| {
                    let mut buf = [0u64; 3];
                    // SAFETY: a 24-byte buffer for value, enabled, running.
                    let got = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), 24) };
                    let [value, enabled, running] = buf;
                    if got != 24 || running == 0 {
                        return (name, 0, true);
                    }
                    let scaled = running < enabled;
                    let value = if scaled { (value as f64 * enabled as f64 / running as f64) as u64 } else { value };
                    (name, value, scaled)
                })
                .collect()
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Counters {
        fn drop(&mut self) {
            for &(_, fd) in &self.events {
                // SAFETY: closing an fd this struct owns, once.
                unsafe { libc::close(fd) };
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    pub struct Counters;

    #[cfg(not(target_os = "linux"))]
    impl Counters {
        pub fn open() -> Option<Counters> {
            None
        }
        pub fn start(&self) {}
        pub fn read(&self) -> Vec<(&'static str, u64, bool)> {
            Vec::new()
        }
    }
}
```

A case runs `--repeat` times and the runs are folded into one entry. The VM
counts must agree across runs — they are the layer the contract calls exact —
and a case whose runs disagree is marked `deterministic: false` with the
fields that moved, which is itself a finding. Allocation counts are kept
apart, as the least and greatest over the runs, because they are not exact:
they move by a few dozen in tens of millions between runs of one build. The
machine keys its tables by node address, so a table's growth follows which
addresses the allocator hands back, and we have not attributed it further
than that. Instructions keep every run
and their minimum, median and spread; the other hardware events, CPU time and
wall time keep their best. Each entry also carries what its Callgrind run
would cost, estimated from its instructions at the simulator's measured rate.

<a name="chunk-compile-profile-bin-13"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn summarize(case: &Case, seed_blake3: &str, runs: &[Value], rate: f64) -> Value {
    let first = &runs[0];
    let moved: Vec<String> = first["counts"]
        .as_object()
        .map(|counts| {
            counts
                .keys()
                .filter(|k| runs.iter().any(|run| run["counts"][k.as_str()] != first["counts"][k.as_str()]))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let best = |pick: &dyn Fn(&Value) -> Option<f64>| {
        runs.iter().filter_map(|run| pick(run)).fold(None, |b: Option<f64>, v| Some(b.map_or(v, |b| b.min(v))))
    };
    let mut instructions: Vec<u64> =
        runs.iter().filter_map(|run| run["hw"]["instructions"]["value"].as_u64()).collect();
    instructions.sort_unstable();
    let summary = instructions.first().map(|&min| {
        let max = *instructions.last().unwrap_or(&min);
        json!({
            "min": min,
            "median": instructions[instructions.len() / 2],
            "max": max,
            "spread": if min == 0 { 0.0 } else { (max - min) as f64 / min as f64 },
            "runs": instructions,
        })
    });
    let hw_best = |event: &str| best(&|run: &Value| run["hw"][event]["value"].as_f64());
    let allocations: Map<String, Value> = first["allocations"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(field, _)| {
            let seen: Vec<u64> = runs.iter().filter_map(|run| run["allocations"][field].as_u64()).collect();
            let (min, max) = (seen.iter().min().copied(), seen.iter().max().copied());
            (field.clone(), json!({ "min": min, "max": max }))
        })
        .collect();
    json!({
        "id": case.id,
        "kind": case.kind,
        "input": {
            "source": case.source, "blake3": case.blake3, "field": case.field,
            "append": case.append, "uses": case.uses, "entry": case.entry,
            "module": case.module, "fraction": case.fraction, "seed_blake3": seed_blake3,
        },
        "status": first["status"],
        "output_blake3": first["output_blake3"],
        "configuration": first["configuration"],
        "counts": first["counts"],
        "deterministic": moved.is_empty(),
        "moved": moved,
        "allocations": allocations,
        "instructions": summary,
        "reported": {
            "cycles_best": hw_best("cycles"),
            "cache_misses_best": hw_best("cache_misses"),
            "branch_misses_best": hw_best("branch_misses"),
            "cpu_seconds_best": best(&|run: &Value| run["cpu_seconds"].as_f64()),
            "wall_seconds_best": best(&|run: &Value| run["wall_seconds"].as_f64()),
            "multiplexed": runs.iter().any(|run| run["hw"].as_object().is_some_and(|hw| hw.values().any(|e| e["multiplexed"] == true))),
        },
        "callgrind_estimate_seconds": summary.as_ref().and_then(|s| s["min"].as_f64()).map(|i| i / rate),
        "callgrind": null,
    })
}
```

The isolated layer is a simulated cache, and which cases get it is a rule,
not a list: a case runs under the simulator when its estimated simulated run
fits the budget `sets.json` states. `--callgrind` re-runs each such case in a
child of this binary under `valgrind --tool=callgrind --cache-sim=yes`, with
`--no-counters`, collection toggled to `bench_segment` alone, and the cache
geometry fixed in `sets.json` rather than read from the host, so an estimate
taken on one machine is comparable with one taken on another. The model is
Cachegrind's; the tool is Callgrind, because Cachegrind since valgrind 3.22
starts and stops collection only on client requests compiled into the
program, and `--toggle-collect` on a function name needs nothing compiled in. The child's summary line
gives instruction references and the misses at each level, and the estimate
of cycles from them is iai's: an L1 hit costs 1, an access that misses L1 and
hits the last level costs 5, and one that misses both costs 35. It is a model
of a cache, not a measurement of one, and that is its use: it cannot be moved
by anything else the host is doing.

<a name="chunk-compile-profile-bin-14"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
/// Run one case under Callgrind in a child of this binary, and read its
/// summary: `Ir`, the misses at each level, and iai's estimated cycles.
fn callgrind(args: &Args, sets: &Value, case: &Case) -> Result<Value, BenchError> {
    let exe = std::env::current_exe().map_err(BenchError::Process)?;
    let out = std::env::temp_dir().join(format!("callgrind.{}.{}", std::process::id(), case.id));
    let mut command = std::process::Command::new(sets["callgrind"]["valgrind"].as_str().unwrap_or("valgrind"));
    command.arg("--tool=callgrind").arg("--cache-sim=yes").arg("--toggle-collect=*bench_segment*");
    for level in ["I1", "D1", "LL"] {
        if let Some(geometry) = sets["callgrind"]["geometry"][level].as_str() {
            command.arg(format!("--{level}={geometry}"));
        }
    }
    command
        .arg(format!("--callgrind-out-file={}", out.display()))
        .arg(&exe)
        .args(["--bench", args.bench.as_deref().unwrap_or(""), "--sets", &args.sets, "--only", &case.id])
        .args(["--raw-run", "--no-counters"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let started = Instant::now();
    let status = command.status().map_err(BenchError::Process)?;
    let seconds = started.elapsed().as_secs_f64();
    let text = match std::fs::read_to_string(&out) {
        Ok(text) => text,
        Err(source) => return Err(BenchError::File { path: format!("{} ({status})", out.display()), source }),
    };
    let _ = std::fs::remove_file(&out);
    let line = |prefix: &str| text.lines().find_map(|l| l.strip_prefix(prefix)).unwrap_or("");
    let events: Vec<&str> = line("events: ").split_whitespace().collect();
    let totals: Vec<u64> = line("summary: ").split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let get = |name: &str| events.iter().position(|e| *e == name).and_then(|i| totals.get(i)).copied().unwrap_or(0);
    let accesses = get("Ir") + get("Dr") + get("Dw");
    let l1_misses = get("I1mr") + get("D1mr") + get("D1mw");
    let ll_misses = get("ILmr") + get("DLmr") + get("DLmw");
    let estimated = accesses.saturating_sub(l1_misses) + 5 * l1_misses.saturating_sub(ll_misses) + 35 * ll_misses;
    Ok(json!({
        "ir": get("Ir"),
        "l1_misses": l1_misses,
        "ll_misses": ll_misses,
        "estimated_cycles": estimated,
        "seconds": seconds,
        "exit": status.code(),
    }))
}
```

`--compare` holds a result against a baseline under the contract's gate
rules, case by case. A case whose input moved, or whose jet registry or mode
differs, is *incomparable*: its counts live in another step space. Otherwise
every VM count that differs is listed with its exact delta, and there is no
threshold, because a count is exact. Instructions are gated: the metric is
Callgrind's `Ir` when both sides have it, since it is exact, and otherwise
the hardware minimum, which is compared only between results taken on the
same CPU model. A rise past the gate is a regression, a fall past it an
improvement, and anything inside it is noise. Cycles, CPU time and wall time
are printed beside and never gated, and so are the allocation counts, which
are close to exact but not exact. The exit status is the verdict: 1 for an
instruction regression, 2 for any count change or incomparable case (the
change must re-record the baseline it moves), 0 otherwise. The comparison
also lists the cases outside the Callgrind set whose estimate now fits the
budget, which is how a case earns its way into the isolated layer.

<a name="chunk-compile-profile-bin-15"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn compare_results(sets: &Value, base: &Value, now: &Value) -> (Value, i32) {
    let gate = sets["gate"]["instructions"].as_f64().unwrap_or(0.005);
    let same_cpu = base["host"]["cpu"] == now["host"]["cpu"];
    let (mut regressed, mut changed) = (false, false);
    let mut rows = Vec::new();
    for case in now["cases"].as_array().into_iter().flatten() {
        let id = case["id"].as_str().unwrap_or("?");
        let Some(was) = base["cases"].as_array().into_iter().flatten().find(|c| c["id"] == case["id"]) else {
            rows.push(json!({ "id": id, "verdict": "new" }));
            continue;
        };
        if was["input"] != case["input"] {
            changed = true;
            rows.push(json!({ "id": id, "verdict": "incomparable", "why": "input moved" }));
            continue;
        }
        let config = |c: &Value| (c["configuration"]["jet_registry"].clone(), c["configuration"]["jet_mode"].clone());
        if config(was) != config(case) {
            changed = true;
            rows.push(json!({ "id": id, "verdict": "incomparable", "why": "jet registry or mode differs" }));
            continue;
        }
        let mut counts = Map::new();
        for (field, value) in case["counts"].as_object().into_iter().flatten() {
            let (a, b) = (was["counts"][field].as_i64().unwrap_or(0), value.as_i64().unwrap_or(0));
            if a != b {
                counts.insert(field.clone(), json!({ "baseline": a, "now": b, "delta": b - a }));
            }
        }
        changed |= !counts.is_empty() || was["output_blake3"] != case["output_blake3"];
        let simulated = |c: &Value| c["callgrind"]["ir"].as_f64();
        let hardware = |c: &Value| c["instructions"]["min"].as_f64();
        let (metric, a, b) = match (simulated(was), simulated(case)) {
            (Some(a), Some(b)) => ("callgrind_ir", Some(a), Some(b)),
            _ if same_cpu => ("instructions_min", hardware(was), hardware(case)),
            _ => ("none: different CPU models", None, None),
        };
        let ratio = a.zip(b).filter(|(a, _)| *a > 0.0).map(|(a, b)| b / a - 1.0);
        let verdict = match ratio {
            Some(r) if r > gate => {
                regressed = true;
                "regressed"
            }
            Some(r) if r < -gate => "improved",
            Some(_) => "within gate",
            None => "not gated",
        };
        let reported = |key: &str| {
            let (a, b) = (was["reported"][key].as_f64(), case["reported"][key].as_f64());
            a.zip(b).filter(|(a, _)| *a > 0.0).map(|(a, b)| b / a - 1.0)
        };
        let allocations: Map<String, Value> = case["allocations"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(field, now)| {
                let (a, b) = (was["allocations"][field]["min"].as_i64(), now["min"].as_i64());
                (field.clone(), json!(a.zip(b).map(|(a, b)| b - a)))
            })
            .collect();
        rows.push(json!({
            "id": id,
            "verdict": verdict,
            "allocation_deltas": allocations,
            "metric": metric,
            "ratio": ratio,
            "count_changes": counts,
            "output_changed": was["output_blake3"] != case["output_blake3"],
            "reported_ratios": {
                "cycles": reported("cycles_best"), "cpu_seconds": reported("cpu_seconds_best"),
                "wall_seconds": reported("wall_seconds_best"),
            },
        }));
    }
    let code = if regressed { 1 } else if changed { 2 } else { 0 };
    (json!({ "gate": gate, "same_cpu": same_cpu, "cases": rows, "exit": code }), code)
}

/// Cases measured natively whose simulated run would now fit the budget.
fn fitting(sets: &Value, result: &Value) -> Vec<Value> {
    let budget = sets["callgrind"]["budget_seconds"].as_f64().unwrap_or(600.0);
    result["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["callgrind"].is_null())
        .filter(|c| c["callgrind_estimate_seconds"].as_f64().is_some_and(|s| s <= budget))
        .map(|c| c["id"].clone())
        .collect()
}
```

`bench_main` puts it together: pin, run, summarize, simulate what fits,
write, compare. Every window's segment writes its `vm_segment` row with the
case id as `bench`, so the timeline holds each run beside the JSON, and the
set as a whole closes with one `plan_vm.bench.run` row: the set, how many
cases ran and failed, the baseline it was held against and the verdict's exit
code, which is what a scheduled run (`tools/bench-schedule`) leaves behind
for a reader who never opens the JSON.

<a name="chunk-compile-profile-bin-16"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#compile-profile-bin` · continues</sub>

```rust {#compile-profile-bin}
fn bench_main(args: &Args) -> Result<i32, BenchError> {
    let sets = read_bench_json(&args.sets)?;
    if let (Some(baseline), Some(against)) = (&args.compare, &args.against) {
        let (verdict, code) = compare_results(&sets, &read_bench_json(baseline)?, &read_bench_json(against)?);
        println!("{verdict:#}");
        return Ok(code);
    }
    let set = args.bench.as_deref().ok_or_else(|| BenchError::Sets(USAGE.to_string()))?;
    let seed_path = sets["seed"]["path"].as_str().ok_or_else(|| BenchError::Sets("sets.json names no seed".into()))?;
    let seed_blake3 = sets["seed"]["blake3"].as_str().ok_or_else(|| BenchError::Sets("sets.json pins no seed".into()))?;
    let seed = Arc::new(pinned(seed_path, seed_blake3)?);
    let rate = sets["callgrind"]["instructions_per_second"].as_f64().unwrap_or(1.0e7);
    let budget = sets["callgrind"]["budget_seconds"].as_f64().unwrap_or(600.0);
    let text = |path: &str| std::fs::read_to_string(path).unwrap_or_default().trim().to_string();
    let cpu = text("/proc/cpuinfo").lines().find_map(|l| l.strip_prefix("model name")).map(|l| l.trim_start_matches([' ', '\t', ':']).to_string());
    let mut result = json!({
        "format": "plan-vm-bench-result/1",
        "set": set,
        "recorded_at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "host": {
            "cpu": cpu,
            "hostname": text("/proc/sys/kernel/hostname"),
            "kernel": text("/proc/sys/kernel/osrelease"),
            "loadavg": text("/proc/loadavg"),
        },
        "build": {
            "evaluator": evaluator_build(),
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "law_profile": cfg!(feature = "observability"),
            "counting_allocator": true,
            "counters": if args.no_counters { "none" } else { "perf_event_open, user space" },
        },
        "repeat": args.repeat,
        "cases": [],
    });
    // Written after every case, so a set that runs for hours leaves what
    // finished if it is stopped.
    let write = |result: &Value| -> Result<(), BenchError> {
        match &args.out {
            Some(path) => std::fs::write(path, format!("{result:#}\n"))
                .map_err(|source| BenchError::File { path: path.clone(), source }),
            None => Ok(()),
        }
    };
    for case in cases_of(&sets, set)?.into_iter().filter(|c| args.only.is_empty() || args.only.contains(&c.id)) {
        let input = Arc::new(case_input(&case)?);
        if args.raw_run {
            println!("{}", run_case(&case, &seed, &input, !args.no_counters));
            return Ok(0);
        }
        let runs: Vec<Value> = (0..args.repeat).map(|_| run_child(args, &case)).collect();
        let mut entry = summarize(&case, seed_blake3, &runs, rate);
        eprintln!(
            "{:<28} {:>6} steps={} instructions={} wall={:.2}s deterministic={}",
            case.id, entry["status"].as_str().unwrap_or("?"), entry["counts"]["steps"],
            entry["instructions"]["min"], entry["reported"]["wall_seconds_best"].as_f64().unwrap_or(0.0),
            entry["deterministic"],
        );
        let fits = entry["callgrind_estimate_seconds"].as_f64().is_some_and(|s| s <= budget);
        if args.callgrind && fits {
            entry["callgrind"] = callgrind(args, &sets, &case).unwrap_or_else(|e| json!({ "error": e.to_string() }));
            eprintln!("{:<28} callgrind {}", case.id, entry["callgrind"]);
        }
        if let Some(cases) = result["cases"].as_array_mut() {
            cases.push(entry);
        }
        write(&result)?;
    }
    result["fits_callgrind_budget"] = Value::Array(fitting(&sets, &result));
    let mut code = 0;
    if let Some(baseline) = &args.compare {
        let (verdict, verdict_code) = compare_results(&sets, &read_bench_json(baseline)?, &result);
        eprintln!("{verdict:#}");
        result["compare"] = verdict;
        code = verdict_code;
    }
    write(&result)?;
    let cases = result["cases"].as_array().map(Vec::len).unwrap_or(0);
    let failed = result["cases"].as_array().into_iter().flatten().filter(|c| c["status"] != "ok").count();
    tracing::info!(
        event_type = "plan_vm.bench.run",
        set = set,
        cases = cases as u64,
        failed = failed as u64,
        exit = code as i64,
        baseline = args.compare.as_deref().unwrap_or(""),
        out = args.out.as_deref().unwrap_or(""),
        evaluator = result["build"]["evaluator"].as_str().unwrap_or(""),
        "one benchmark set ran"
    );
    if args.out.is_none() {
        println!("{result:#}");
    }
    Ok(code)
}
```

The baselines sit beside `sets.json`: `small.baseline.json`, recorded with
ten runs a case and the simulator for the cases that fit, and
`large.baseline.json`, recorded once at `nice -n 10` and without a suites
slot, as the contract says a benchmark runs. Each names the
commit's evaluator build it was taken at, and each is re-recorded by the
change that moves one of its counts.

## What is not here

Stage (c), the Phase H fixed point — compiling `Compiler.gls` itself and
getting a seed that compiles `Compiler.gls` to the same bytes — is not a
clause. The reference needs **37m51s** for that source, so it belongs in a
deliberate run, not a suite. Its expected output needs no fixture: the
reference self-host is a fixed point, so the target is the vendored
`Compiler.plan` already in the tree, verified locally at 1,184,734 bytes
byte-identical.

Stage (b) below is the gate, and it *is* a clause.

## Stage (b): the gate

The cone's point, as a test. Compile a real Gallowglass source and require
the bytes to equal what the **reference** toolchain produces from the same
seed — `tools/build-self-host.sh` driving the vendored `Compiler.plan` under
reaver.

**What that expectation is worth, stated honestly (2026-08-31).** The
reference toolchain runs *this* seed, so the fixture cannot disagree with the
compiler about anything: it measures that the compile is deterministic and
that our evaluator runs the seed the way reaver does, and it does not measure
that the compile is right. It had been recording a miscompile for exactly
that reason. The fixture's source says `BPLAN.add b 1`, against an
`external mod Reaver.BPLAN`; the compiler resolved the partially-qualified
name to nothing, `cg_var_from_env` answered `PNat 0`, and the expected bytes
read `((_0 _1) 1)` — the enclosing law's own slot 0 where the addition
belongs. The Python lane emits `Reaver_BPLAN_add` for the same source, and
now so does this one (`third-party/gallowglass/FORK.md`, divergence 9); the fixture was
regenerated with the seed that fixes it. A cross-lane byte comparison is what
would have caught this, and it is not what this clause does.

It costs about 35 seconds and it lives in the **default suite anyway**.
D-011 and D-016 were both whole test targets sitting red because nothing ran
them; a gate behind `#[ignore]` is a gate nobody runs, and this one is the
cone's central claim.

<a name="chunk-selfhost-stage-b"></a><sub>[`src/selfhost.rs`](../../crates/x0k-plan/src/selfhost.rs) · `#selfhost-stage-b`</sub>

```rust {#selfhost-stage-b}
#[cfg(test)]
mod stage_b {
    use super::*;
    use crate::assembler::load_module;
    use crate::eval::{clear_jets, set_jet_mode, JetMode};

    #[test]
    fn s2_compiles_byte_identically_to_the_reference() {
        let root = crate::selfhost::source_root()
            .join("third-party")
            .to_path_buf();
        let env = load_module(
            &std::fs::read_to_string(root.join("gallowglass/compiler/dist/Compiler.plan"))
                .expect("Compiler.plan"),
        )
        .expect("load");
        clear_jets();
        let reg = crate::jets::register_for_module(&env);
        assert!(reg.missing.is_empty(), "jets must bind: {reg:?}");
        set_jet_mode(JetMode::On);

        let source = std::fs::read_to_string(
            root.join("gallowglass/tests/reaver/fixtures/repro_d8_let_in_arm.gls"),
        )
        .expect("fixture source");
        let expected = std::fs::read(
            std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/selfhost/repro_d8_let_in_arm.expected.plan"),
        )
        .expect("reference output");

        let got = compile(&env, &source).expect("compile");
        // Length first: a mismatch there is far easier to read than a byte
        // offset, and it is the failure a regression in the emitter gives.
        assert_eq!(
            got.len(),
            expected.len(),
            "output length differs; got {:?}",
            String::from_utf8_lossy(&got).chars().take(200).collect::<String>()
        );
        assert!(
            got == expected,
            "output differs from the reference at byte {:?}",
            got.iter().zip(&expected).position(|(a, b)| a != b)
        );
    }
}
```
