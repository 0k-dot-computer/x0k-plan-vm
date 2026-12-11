
# The Plan Assembler reader: text to `Value`

```turtle folio:document
implementation:plan-vm\/assembler a x0k:Implementation ;
    x0k:status "draft" ;
    x0k:summary "Reads Plan Assembler text into evaluator values: the three forms the shipped compiler seed uses, so Compiler.plan loads with no reaver in the path." ;
    x0k:concerns "plan", "gallowglass", "parser", "assembler", "self-hosting" ;
    x0k:cites implementation:plan-vm\/machine,
        implementation:plan-vm\/codec ;
    x0k:constrainedBy architecture:gallowglass-substrate ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/assembler.rs" .
```

`Compiler.plan` — the shipped gallowglass compiler, the thing Phase 5 has to
run on this evaluator — is **1,326 lines of text**, not the binary seed format
`seed.rs` handles. Nothing here could load it. This chapter is the reader.

## What the file actually needs, measured rather than assumed

Reaver's `PlanAssembler.hs` is a small Lisp: macro expansion, a balanced-BST
environment, user-defined macros, `#macro` / `#app` / `#export`, bracket and
brace list forms, and a `#juxt` marker the expander interprets three
different ways. Implementing that would be a project.

`Compiler.plan` uses **three forms**. Counted:

| form | occurrences |
|---|---|
| `#pin` | 21,187 |
| `#law` | 14,195 |
| `#bind` | 726 |

No `[`, no `{`, no `#macro`, no `#app`, no `#export`, no user macros. One
directive, `@boot`, on line 1.

And it is **closed**: tokenizing the file finds 772 distinct symbols, 46 of
them law-locals (`_0`, `_1`, …) and the other 726 exactly the set of `#bind`
names. (Those three counts are upstream v1.0.0's image, which is what the
measurement was taken on; the tracked seed's `#bind` count is 798 and moves
with every divergence commit that adds a top-level helper.) **Zero free symbols**, so the `@boot` prelude supplies nothing this
file reads, and the reader does not need it. That measurement is what makes
this chapter small; without it the honest move would have been to port the
macro expander.

The reader therefore refuses everything it does not implement, by name,
rather than accepting a superset and hoping. A file using `#macro` gets an
error that says `#macro`, not a wrong value.

## Three representations, and the reason they are distinct

The pipeline is the assembler's, kept because the distinctions are
load-bearing rather than incidental:

1. **`Form`** — what the characters say. A list, a symbol, a nat literal, or
   a juxtaposition `sym(...)`. Crucially a **nat literal and a symbol are
   different `Form`s** even though both become nats: `5` is the number five
   and `foo` is a name whose `strNat` may well be five. Reaver keeps them
   apart by wrapping literals as `A (N 1) [n]`; a reader that flattened both
   to a nat could not compile a law body correctly, because in a body a bare
   nat is a de Bruijn *reference*.
2. **The environment** — `#bind` name to `Value`, a plain map. Reaver uses a
   BST because its environment is itself a PLAN value it can hand to user
   macros. No user macros here, so a map is the whole of it.
3. **`Value`** — the machine's own type, from `machine.md`.

<a name="chunk-assembler-header"></a><sub>[`src/assembler.rs`](../../crates/x0k-plan/src/assembler.rs) · `#assembler-header`</sub>

```rust {#assembler-header}
//! @generated from corpora/x0k/implementation/plan-vm/assembler.md
//!
//! Plan Assembler text reader: the subset of reaver's `PlanAssembler.hs`
//! that `Compiler.plan` actually uses, refusing the rest by name.

use crate::eval::apply;
use crate::value::{app, law, nat_big, pin, str_nat, Val, V};
use num_bigint::BigUint;
use std::collections::HashMap;

/// What the characters say, before any meaning is assigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A bare number: `5`. **Not** the same as a symbol whose `strNat` is 5.
    Nat(BigUint),
    /// A name: `Compiler_Ok`, `_3`, `#law`.
    Sym(String),
    /// `(a b c)`.
    List(Vec<Form>),
    /// `name(expr)` with no space — the law-body let binding.
    Juxt(String, Box<Form>),
}

/// Everything that can go wrong, named. `Unsupported` is separate from
/// `Syntax` on purpose: "this file uses a form the reader does not implement"
/// and "this file is malformed" are different messages to receive at 3am.
#[derive(Debug)]
pub enum AsmError {
    Syntax { at: usize, detail: String },
    Unsupported(String),
    Unbound(String),
    BadForm(String),
    Eval(String),
    /// The text would pass a bound: `emit` writes a value as a tree, and a
    /// value that shares its subterms can have exponentially more tree
    /// than nodes ("Emitting is bounded").
    Limit { resource: &'static str, limit: usize },
}

impl std::fmt::Display for AsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AsmError::Syntax { at, detail } => write!(f, "syntax at byte {at}: {detail}"),
            AsmError::Unsupported(what) => {
                write!(f, "unsupported assembler form: {what} (this reader implements #bind, #pin, #law only)")
            }
            AsmError::Unbound(name) => write!(f, "unbound symbol: {name}"),
            AsmError::BadForm(detail) => write!(f, "bad form: {detail}"),
            AsmError::Eval(detail) => write!(f, "evaluating: {detail}"),
            AsmError::Limit { resource, limit } => write!(f, "{resource} exceeded (limit={limit})"),
        }
    }
}
```

## Reading

The character classes are reaver's: `;` starts a comment and, like space and
newline, separates tokens. A symbol run ends at whitespace, a paren, a
quote, or a semicolon — and if the very next character is `(`, the symbol and
the following list are one `Juxt`, which is how `_3(expr)` reads as a
binding rather than as two forms.

<a name="chunk-assembler-reader"></a><sub>[`src/assembler.rs`](../../crates/x0k-plan/src/assembler.rs) · `#assembler-reader`</sub>

```rust {#assembler-reader}
struct Reader<'a> {
    src: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn err<T>(&self, detail: impl Into<String>) -> Result<T, AsmError> {
        Err(AsmError::Syntax {
            at: self.at,
            detail: detail.into(),
        })
    }

    /// Skip whitespace and `;` comments-to-end-of-line.
    fn gap(&mut self) {
        loop {
            match self.src.get(self.at) {
                Some(b' ' | b'\n' | b'\r' | b'\t') => self.at += 1,
                Some(b';') => {
                    while !matches!(self.src.get(self.at), None | Some(b'\n')) {
                        self.at += 1;
                    }
                }
                _ => return,
            }
        }
    }

    fn is_sym_byte(b: u8) -> bool {
        !matches!(b, b' ' | b'\n' | b'\r' | b'\t' | b';' | b'(' | b')' | b'"')
    }

    fn form(&mut self) -> Result<Form, AsmError> {
        self.gap();
        match self.src.get(self.at) {
            None => self.err("unexpected end of input"),
            Some(b'(') => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.gap();
                    match self.src.get(self.at) {
                        None => return self.err("unterminated list"),
                        Some(b')') => {
                            self.at += 1;
                            return Ok(Form::List(items));
                        }
                        // Refused by NAME rather than mis-parsed: reaver reads
                        // these as `#brak` / `#curl` list forms and
                        // `Compiler.plan` contains neither.
                        Some(b'[') | Some(b'{') => {
                            return Err(AsmError::Unsupported("[ or { list form".into()))
                        }
                        _ => items.push(self.form()?),
                    }
                }
            }
            Some(b'"') => {
                self.at += 1;
                let start = self.at;
                while !matches!(self.src.get(self.at), None | Some(b'"')) {
                    self.at += 1;
                }
                if self.src.get(self.at).is_none() {
                    return self.err("unterminated string");
                }
                let body = String::from_utf8_lossy(&self.src[start..self.at]).into_owned();
                self.at += 1;
                // A string is a nat literal, exactly as `strE = natE . strNat`.
                Ok(Form::Nat(str_nat(&body)))
            }
            Some(b'[') | Some(b'{') => Err(AsmError::Unsupported("[ or { list form".into())),
            Some(b')') => self.err("unexpected )"),
            Some(_) => {
                let start = self.at;
                while self.src.get(self.at).copied().is_some_and(Self::is_sym_byte) {
                    self.at += 1;
                }
                let text = String::from_utf8_lossy(&self.src[start..self.at]).into_owned();
                // Juxtaposition binds tighter than anything: no gap() first.
                if self.src.get(self.at) == Some(&b'(') {
                    let inner = self.form()?;
                    return Ok(Form::Juxt(text, Box::new(inner)));
                }
                if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
                    let digits = BigUint::parse_bytes(text.as_bytes(), 10)
                        .ok_or_else(|| AsmError::Syntax { at: start, detail: format!("bad number {text}") })?;
                    return Ok(Form::Nat(digits));
                }
                Ok(Form::Sym(text))
            }
        }
    }
}

/// Read every top-level form. `@boot` is recognized and skipped: it names a
/// prelude, and the measurement above says `Compiler.plan` reads nothing
/// from one. Any OTHER `@` directive is refused rather than ignored — a
/// silently skipped directive is how a file means something it did not say.
pub fn read_forms(src: &str) -> Result<Vec<Form>, AsmError> {
    let mut r = Reader {
        src: src.as_bytes(),
        at: 0,
    };
    let mut out = Vec::new();
    loop {
        r.gap();
        if r.at >= r.src.len() {
            return Ok(out);
        }
        let form = r.form()?;
        match &form {
            Form::Sym(s) if s == "@boot" => continue,
            Form::Sym(s) if s.starts_with('@') => {
                return Err(AsmError::Unsupported(format!("directive {s}")))
            }
            _ => out.push(form),
        }
    }
}
```

## Elaborating

Top level is a fold over `#bind`s into an environment. Values are `#pin`,
`#law`, nat literals, bound symbols, and application.

The law is the interesting one, and its index assignment is the same one
`machine.md`'s `Judge` implements: **self is 0, arguments are 1..n, and each
let-binding continues from n+1**, with the bindings wrapped around the body
outermost-first. Getting this wrong is not a parse error, it is a wrong
program that runs.

<a name="chunk-assembler-elaborate"></a><sub>[`src/assembler.rs`](../../crates/x0k-plan/src/assembler.rs) · `#assembler-elaborate`</sub>

```rust {#assembler-elaborate}
pub type Env = HashMap<String, V>;

/// `(#law tag (self a b …) bind… body)`.
fn law_form(env: &Env, items: &[Form]) -> Result<V, AsmError> {
    let (tag_f, sig_f, rest) = match items {
        [_, tag, sig, rest @ ..] if !rest.is_empty() => (tag, sig, rest),
        _ => return Err(AsmError::BadForm("#law needs a tag, a signature and a body".into())),
    };
    let tag = value(env, tag_f)?;
    let sig = match sig_f {
        Form::List(names) => names,
        _ => return Err(AsmError::BadForm("#law signature must be a list".into())),
    };
    let (self_name, args) = match sig.split_first() {
        Some((Form::Sym(s), args)) => (s.clone(), args),
        _ => return Err(AsmError::BadForm("#law signature must start with the self name".into())),
    };
    if args.is_empty() {
        // reaver: `when (nArgs==0) $ do error "empty argument list"`.
        return Err(AsmError::BadForm("#law needs at least one argument".into()));
    }

    // Everything before the last form is a `name(expr)` let binding.
    let (body_f, bind_fs) = rest.split_last().expect("rest is non-empty");
    let mut binds = Vec::new();
    for b in bind_fs {
        match b {
            Form::Juxt(name, expr) => binds.push((name.clone(), expr.as_ref().clone())),
            other => return Err(AsmError::BadForm(format!("#law binding must be name(expr), got {other:?}"))),
        }
    }

    let mut locals: HashMap<String, u64> = HashMap::new();
    locals.insert(self_name, 0);
    for (i, a) in args.iter().enumerate() {
        match a {
            Form::Sym(s) => {
                locals.insert(s.clone(), (i + 1) as u64);
            }
            _ => return Err(AsmError::BadForm("#law argument names must be symbols".into())),
        }
    }
    let n_args = args.len() as u64;
    for (i, (name, _)) in binds.iter().enumerate() {
        locals.insert(name.clone(), n_args + 1 + i as u64);
    }

    let mut ir = body_expr(env, &locals, body_f)?;
    // `foldr (\v k -> adt 1 [v,k]) bodyIR bindIRs` — the FIRST binding ends
    // up outermost, which is what makes a later binding able to see an
    // earlier one.
    for (_, expr) in binds.iter().rev() {
        let v = body_expr(env, &locals, expr)?;
        ir = app(app(nat_u1(), v), ir);
    }
    Ok(law(BigUint::from(n_args), tag, ir))
}

fn nat_u1() -> V {
    nat_big(BigUint::from(1u32))
}

fn nat_u0() -> V {
    nat_big(BigUint::ZERO)
}

/// Compile one expression in a law body. Mirrors `compileExpr`.
fn body_expr(env: &Env, locals: &HashMap<String, u64>, f: &Form) -> Result<V, AsmError> {
    match f {
        // A literal nat must be QUOTED — a bare nat in a body is a de Bruijn
        // reference, so `(0 n)` is the only way to mean the number.
        Form::Nat(n) => Ok(app(nat_u0(), nat_big(n.clone()))),
        Form::Sym(s) => match locals.get(s) {
            Some(ix) => Ok(nat_big(BigUint::from(*ix))),
            // A global is embedded as a quoted constant, `(0 value)`.
            None => match env.get(s) {
                Some(v) => Ok(app(nat_u0(), v.clone())),
                None => Err(AsmError::Unbound(s.clone())),
            },
        },
        Form::List(items) => match items.split_first() {
            None => Ok(app(nat_u0(), nat_u0())),
            // `(#lit x)`: the body node `x` itself, unquoted and unevaluated
            // (see "A body node the reader cannot otherwise write").
            Some((Form::Sym(h), rest)) if h == "#lit" => match rest {
                [x] => literal(env, x),
                _ => Err(AsmError::BadForm("#lit takes one value".into())),
            },
            // A macro head inside a body. reaver runs `macroexpand` over the
            // body BEFORE `compileExpr`, so by the time the body is compiled
            // a `(#pin X)` has already become a literal value; `compileExpr`
            // then embeds it as the quoted constant `(0 v)`. Same thing here,
            // in one step. A nested `#law` gets a FRESH local scope — it can
            // see globals and its own signature, never the enclosing law's
            // arguments, which is `lawExp`'s behaviour too.
            Some((Form::Sym(h), _)) if h.starts_with('#') => {
                Ok(app(nat_u0(), value(env, f)?))
            }
            Some((head, args)) => {
                let mut acc = body_expr(env, locals, head)?;
                for a in args {
                    let a = body_expr(env, locals, a)?;
                    acc = app(app(nat_u0(), acc), a);
                }
                Ok(acc)
            }
        },
        Form::Juxt(name, _) => Err(AsmError::BadForm(format!(
            "unexpected binding {name}(…) in expression position"
        ))),
    }
}

/// The argument of a body's `(#lit x)`: value syntax, built node for node
/// and never reduced, so the body holds exactly the node the text names.
/// A `#law` inside is a law as anywhere else (its body is body language).
fn literal(env: &Env, f: &Form) -> Result<V, AsmError> {
    match f {
        Form::List(items) => match items.split_first() {
            None => Err(AsmError::BadForm("empty form".into())),
            Some((Form::Sym(h), rest)) if h == "#pin" || h == "#lit" => match rest {
                [v] if h == "#pin" => Ok(pin(literal(env, v)?)),
                [v] => literal(env, v),
                _ => Err(AsmError::BadForm(format!("{h} takes one value"))),
            },
            Some((Form::Sym(h), _)) if h == "#law" => law_form(env, items),
            Some((Form::Sym(h), _)) if h.starts_with('#') => {
                Err(AsmError::Unsupported(h.clone()))
            }
            Some((head, args)) => {
                let mut acc = literal(env, head)?;
                for a in args {
                    acc = app(acc, literal(env, a)?);
                }
                Ok(acc)
            }
        },
        other => value(env, other),
    }
}

/// Evaluate a value-position form at the top level.
fn value(env: &Env, f: &Form) -> Result<V, AsmError> {
    match f {
        Form::Nat(n) => Ok(nat_big(n.clone())),
        Form::Sym(s) => env
            .get(s)
            .cloned()
            .ok_or_else(|| AsmError::Unbound(s.clone())),
        Form::Juxt(name, _) => Err(AsmError::BadForm(format!(
            "unexpected binding {name}(…) at top level"
        ))),
        Form::List(items) => match items.split_first() {
            None => Err(AsmError::BadForm("empty form".into())),
            Some((Form::Sym(h), rest)) if h == "#pin" => match rest {
                [v] => Ok(pin(value(env, v)?)),
                _ => Err(AsmError::BadForm("#pin takes one value".into())),
            },
            Some((Form::Sym(h), _)) if h == "#law" => law_form(env, items),
            Some((Form::Sym(h), _)) if h.starts_with('#') => {
                Err(AsmError::Unsupported(h.clone()))
            }
            Some((head, args)) => {
                // reaver's `thunk` left-folds `%`, which is ordinary PLAN
                // application: build an `App` node, and reduce only when the
                // spine saturates. `apply` is that operation. The first
                // version of this used `force` — deep normalization — which
                // is far more than the assembler asks for and blew the work
                // stack on `Compiler.plan`'s first binding that applies
                // anything.
                let mut acc = value(env, head)?;
                for a in args {
                    let arg = value(env, a)?;
                    acc = apply(acc, arg).map_err(|e| AsmError::Eval(e.to_string()))?;
                }
                Ok(acc)
            }
        },
    }
}

/// Apply one top-level `#bind` to the environment. Public because a
/// failure five hundred bindings in wants to name the binding, and a fold
/// that only reports "it failed" makes the caller re-run prefixes to find it.
pub fn bind_one(env: &mut Env, form: &Form) -> Result<(), AsmError> {
    let items = match form {
        Form::List(items) => items,
        other => return Err(AsmError::BadForm(format!("top level must be a list, got {other:?}"))),
    };
    match items.split_first() {
        Some((Form::Sym(h), [Form::Sym(name), v])) if h == "#bind" => {
            let val = value(env, v)?;
            env.insert(name.clone(), val);
            Ok(())
        }
        Some((Form::Sym(h), _)) if h == "#bind" => {
            Err(AsmError::BadForm("#bind takes a name and a value".into()))
        }
        Some((Form::Sym(h), _)) => Err(AsmError::Unsupported(h.clone())),
        _ => Err(AsmError::BadForm("top-level form must start with a symbol".into())),
    }
}

/// Load an assembler source into its environment of `#bind`ings.
pub fn load_module(src: &str) -> Result<Env, AsmError> {
    let mut env: Env = HashMap::new();
    for form in read_forms(src)? {
        bind_one(&mut env, &form)?;
    }
    Ok(env)
}

```

## What is deliberately absent

`#macro`, `#app`, `#export`, user-defined macros, `[`/`{` list forms, and
every `@` directive but `@boot`. Each is **refused by name**, so a file that
needs one fails saying which — rather than loading to a value that is quietly
not what the file says. If `Compiler.plan` grows one of them at a later
vendor pin, the failure names it on the first run.

One form goes the other way: `#lit`, in a law body, is ours and not
reaver's. The emitter needs it to write every law body, and "A body node
the reader cannot otherwise write" below says why.

## Emitting

The reader's inverse, and the piece two other things were waiting on: Phase
4's round-trip criterion, and Phase 2's reaver-as-corpus-oracle, which cannot
run because reaver eats text and our vectors are dumps.

Emitting a **law** is the whole difficulty, and it is not the reverse of
reading — it is a decompile. A law's body is de Bruijn encoded; `#law` wants
a named signature and a body written in terms of those names. So the emitter
reconstructs names it never had: arity `n` becomes `(_0 _1 … _n)`, the `(1 v
k)` let chain becomes `_{n+1}(…)` bindings, and a reference nat `k` becomes
`_k`.

**The text is not required to match whatever text produced the value**, and
cannot be: `compileExpr` embeds a resolved global as `(0 value)` with the name
already gone, so a decompile inlines the value where the original wrote
`Compiler_Ok`. The criterion is therefore `read(emit(v)) ≡ v` — a round trip
through the *value*, not through the bytes. Saying which of the two is being
claimed matters, because "round-trips" reads like the stronger one.

<a name="chunk-assembler-emitter"></a><sub>[`src/assembler.rs`](../../crates/x0k-plan/src/assembler.rs) · `#assembler-emitter`</sub>

```rust {#assembler-emitter}
/// The most bytes of text `emit` and `emit_module` write. `Compiler.plan`,
/// the largest text this repository holds, is 1.4 MB.
pub const MAX_EMIT_BYTES: usize = 64 << 20;

/// Refuse once the text has passed [`MAX_EMIT_BYTES`]. Checked on entry to
/// every node, so the text passes the bound by at most one nat's digits.
fn within_bound(out: &str) -> Result<(), AsmError> {
    if out.len() > MAX_EMIT_BYTES {
        return Err(AsmError::Limit { resource: "assembler text bytes", limit: MAX_EMIT_BYTES });
    }
    Ok(())
}

/// Render a value as Plan Assembler text in VALUE position.
pub fn emit(v: &V) -> Result<String, AsmError> {
    let mut out = String::new();
    emit_value(v, &mut out)?;
    Ok(out)
}

/// A whole module: one `#bind` per name, sorted so the output is stable, and
/// `@boot` so reaver will accept it.
pub fn emit_module(env: &Env, trace: Option<&str>) -> Result<String, AsmError> {
    let mut names: Vec<&String> = env.keys().collect();
    names.sort();
    let mut out = String::from("@boot\n");
    for name in names {
        out.push_str("(#bind ");
        out.push_str(name);
        out.push(' ');
        emit_value(env.get(name).expect("key from this map"), &mut out)?;
        out.push_str(")\n");
    }
    if let Some(t) = trace {
        out.push_str(&format!("(Trace {t} 0)\n"));
    }
    Ok(out)
}

fn emit_value(v: &V, out: &mut String) -> Result<(), AsmError> {
    within_bound(out)?;
    match &**v {
        Val::Nat(n) => {
            out.push_str(&n.to_str_radix(10));
            Ok(())
        }
        Val::Pin { inner, .. } => {
            out.push_str("(#pin ");
            emit_value(inner, out)?;
            out.push(')');
            Ok(())
        }
        Val::App(f, x) => {
            out.push('(');
            emit_value(f, out)?;
            out.push(' ');
            emit_value(x, out)?;
            out.push(')');
            Ok(())
        }
        Val::Law { arity, name, body } => {
            let n = u64::try_from(arity).map_err(|_| {
                AsmError::BadForm(format!("law arity {arity} does not fit a u64"))
            })?;
            // Peel the `(1 v k)` let chain: each one is a binding whose name
            // continues from `n + 1`, matching `lawExp`'s `buildLocals`.
            let mut binds = Vec::new();
            let mut cur = body.clone();
            loop {
                let next = match &*cur {
                    Val::App(f, k) => match &**f {
                        Val::App(ff, bv) if matches!(&**ff, Val::Nat(z) if z == &BigUint::from(1u32)) => {
                            Some((bv.clone(), k.clone()))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                match next {
                    Some((bv, k)) => {
                        binds.push(bv);
                        cur = k;
                    }
                    None => break,
                }
            }
            let locals = n + binds.len() as u64;
            out.push_str("(#law ");
            emit_value(name, out)?;
            out.push_str(" (");
            for i in 0..=n {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(&format!("_{i}"));
            }
            out.push(')');
            for (i, b) in binds.iter().enumerate() {
                out.push_str(&format!(" _{}(", n + 1 + i as u64));
                emit_body(b, locals, out)?;
                out.push(')');
            }
            out.push(' ');
            emit_body(&cur, locals, out)?;
            out.push(')');
            Ok(())
        }
        Val::Hol => Err(AsmError::BadForm(
            "a hole is machinery, not data, and has no assembler syntax".into(),
        )),
    }
}

/// Render a law-body expression, where a bare nat is a REFERENCE and a
/// literal has to be written so the reader re-quotes it. A node the
/// reader's own forms cannot produce is written `(#lit …)`, the node itself.
fn emit_body(b: &V, locals: u64, out: &mut String) -> Result<(), AsmError> {
    within_bound(out)?;
    match &**b {
        // `(0 f x)` — apply.
        Val::App(f, x) if is_zero_app(f) => {
            let inner = match &**f {
                Val::App(_, inner) => inner.clone(),
                _ => unreachable!("is_zero_app checked the shape"),
            };
            out.push('(');
            emit_body(&inner, locals, out)?;
            out.push(' ');
            emit_body(x, locals, out)?;
            out.push(')');
            Ok(())
        }
        // `(0 x)` — quote. A quoted nat is written bare, because the reader
        // re-quotes any literal it sees in body position, and a quoted pin
        // or law as its `#pin` or `#law` form, which the reader quotes too.
        // A quoted application has no such form: as text it would read as
        // an apply.
        Val::App(f, x) if matches!(&**f, Val::Nat(z) if z == &BigUint::ZERO) => match &**x {
            Val::Nat(n) => {
                out.push_str(&n.to_str_radix(10));
                Ok(())
            }
            Val::Pin { .. } | Val::Law { .. } => emit_value(x, out),
            _ => emit_literal(b, out),
        },
        // In range: a reference, named as the signature names it.
        Val::Nat(n) if u64::try_from(n).is_ok_and(|k| k <= locals) => {
            out.push_str(&format!("_{n}"));
            Ok(())
        }
        // Everything else is a literal by fiat (`Rnex = x`, and a body node
        // no rule of the body language matches): a nat past the locals, an
        // application whose head is not `0`, a raw pin or law, a let nested
        // below the top of the body. The reader has no form for any of them
        // except `#lit`.
        _ => emit_literal(b, out),
    }
}

/// `(#lit v)`: `v` in value syntax, which the reader builds as written.
fn emit_literal(b: &V, out: &mut String) -> Result<(), AsmError> {
    out.push_str("(#lit ");
    emit_value(b, out)?;
    out.push(')');
    Ok(())
}

fn is_zero_app(f: &V) -> bool {
    match &**f {
        Val::App(ff, _) => matches!(&**ff, Val::Nat(z) if z == &BigUint::ZERO),
        _ => false,
    }
}
```

### Emitting is bounded

The text is a tree, and a value is a graph. A value that uses one subterm
twice is written with that subterm twice, so a chain of `n` nodes each
applying its predecessor to itself is `n` nodes in memory and `2^n` copies
in text. No name in assembler text stands for a shared subterm inside one
value, so the emitter cannot write the sharing down. It refuses instead.
Past `MAX_EMIT_BYTES` of text it answers `AsmError::Limit`, which bounds
its memory and time by construction. On 2026-10-03 a scratch probe emitted
deep normal forms of fuzz values with no such bound, and it grew one
string past 200 GB before arca hung. That incident is where the sharing rule
(`x0k:implementation/plan-vm/machine`, "Every walk is sharing-aware") comes
from, and the emitter is its bounded case: a walk whose output cannot share.

### A body node the reader cannot otherwise write

A law body is a value, and the body language reads only some of its nodes:
a nat up to the locals is a reference, `(0 f x)` applies, `(0 x)` quotes,
`(1 v k)` lets. Every other node is a literal, itself (`Rnex = x`). The
reader writes only the first four. A number in a body becomes a quote,
`(0 n)`, and a list becomes an apply, so no text read the old way gives a
bare nat past the locals, an application headed by anything but `0`, a
raw pin or law, or a let below the top of the body. Gallowglass never emits
one, because its codegen quotes every constant, so `Compiler.plan` never
needed one. A value from anywhere else can hold them all. The differ's pure
fuzz lane found the first, `({1 0 (1 2 (0 (0 3 2) (0 2)))} 0)`, whose head
`3` is a bare literal past the law's two locals. The emitter wrote that
head `(0 3)`, and the reader took it for the application of `0` to `3`:
the text meant `(0 3 x 2)` where the value means `(3 x 2)`.

So the body has one more form, `(#lit v)`. Its argument is value syntax,
built node for node and never reduced, and the node it names goes into the
body as itself. The emitter writes it wherever the reader's own forms
cannot say the node. A quoted application is written `(#lit (0 …))`,
because its text would otherwise read as an apply. Reading `#lit` adds
to what the reader accepts. It was refused by name before, so nothing that
loaded before loads differently. Reaver's reader does not know it. Text
holding a `#lit` names a value that reaver's text cannot express, and
reaver refuses it by name.

## The gate

Phase 4's exit criteria, as clauses. The pin-id check is the one that
matters: the manifest blake3 is of the **text file**, so it says nothing
about the value the text denotes. Two independent loads agreeing on a BLAKE3
pin id over the *canonical bytes of the loaded value* is a claim about the
value, and it is the closest thing to a load oracle available without an
emitter.

<a name="chunk-assembler-gate"></a><sub>[`src/assembler.rs`](../../crates/x0k-plan/src/assembler.rs) · `#assembler-gate`</sub>

```rust {#assembler-gate}
#[cfg(test)]
mod gate {
    use super::*;
    use crate::seed::compute_pin_id;

    fn compiler_plan() -> String {
        let path = crate::selfhost::source_root()
            .join("third-party")
            .join("gallowglass/compiler/dist/Compiler.plan");
        std::fs::read_to_string(&path).expect("in-tree Compiler.plan")
    }

    /// 798, not upstream v1.0.0's 726: the fork's divergence commits add
    /// seventy-two top-level helpers to `Compiler.gls`, and the seed is
    /// rebuilt from that source (`gallowglass/FORK.md` § "The seed and its
    /// provenance"). Seven came from divergences 1–3 (the effect-handler CPS
    /// pair and the arity/`pure` fix); thirty-nine from 8–11 — the module
    /// resolver's `use` marker, its import pass on both the resolver and the
    /// codegen side (with the ambiguity marker that keeps the two halves
    /// agreeing), the dotted-suffix lookup, and the reserved name per
    /// fail-closed terminal, of which there are twelve. Eleven more from
    /// 12–13: nine for the three text primitives (five name nats and the four
    /// builders that shape them) and two for the class head — the brace-
    /// counting member scan and the head parser a superclass constraint is
    /// read in front of. Five more, net, from 14, the two codegen cuts: the
    /// short-tail test and the scan it drives, and the one-walk name
    /// collector (three laws) with the candidate filter it feeds, less the
    /// pairwise filter it replaces. Ten more from 15–18: none from 15 (its
    /// twelve intrinsic rows are literals), six lexer escape helpers from 16,
    /// the foreign constructor table and the module-set entry from 17, and
    /// the tag strip and the top-level-binder resolver from 18. Five more from
    /// 20–21: the wide handler's four (split, shorten, catch-all, body) from 20,
    /// and the binary handler's catch-all from 21. Six more, net, from
    /// 22–25: none from 22, which deletes `cg_drop_shared`; the tag chain
    /// with its App slot as a parameter and the catch-all that fills it from
    /// 23; the `%s` name, the arm rewrite and its test from 24; the refusal's
    /// name and the brace-block skip from 25. None from 26; one from 27, the
    /// constructor table short-name scan with its length. Twenty-three from
    /// 28: the name map, the indexed globals and the dependency index, less
    /// the two scans they replace, with the laws their matches lift. None
    /// from 29. Three from 30: the wrapper recogniser, the argument list and
    /// the in-place primitive call. Seven from 39: the body-hint counter (the
    /// `_body_` mark, the digit test, the trailing-digit count, the decimal
    /// reader and writer, the low-bytes mask and the hint itself). Two fewer
    /// from 40: the number writer 39 added and the reversed one's digit loop
    /// fold into one `cg_b_decimal`. Seven from 41: the walk's two variable
    /// cases, the any-name walk, the name removal, the mutual test, the do
    /// chain's free-name table and the do compile that takes it. One from 42, the
    /// unknown-constructor scan. Three from 43: the `update_fn` marker, the
    /// function-arity lookup and the match-on-function test. None from 44. Eight
    /// from 45: `Mod`'s name, the two BPLAN-call builders, the digit law and its
    /// successor arm with their names, and the refusal's text. Two from 46:
    /// the eff-name parser and the `/` token. Three more, net, from 47: the
    /// Tarjan state's on-stack accessor, its table read and its pop marker,
    /// and the indexed graph, less the lowlink setter the update absorbs. None
    /// from 48. Three fewer from 49: the dependency graph reads the free-name
    /// walk, so 14's one-walk name collector (three laws) goes. Two from 50:
    /// the self capture of a lifted lambda and the slot-0 binder it uses.
    /// Four from 51: the duplicate marker, the constructor-name set (two
    /// laws) and the duplicate refusals. Five from 52: the declaration
    /// index (two laws), a group's dependencies, the one-group compile and
    /// the dependency-first emitter. A count that moves without a
    /// divergence commit behind it is a bad seed.
    #[test]
    fn g1_compiler_plan_loads_whole() {
        let env = load_module(&compiler_plan()).expect("Compiler.plan must load");
        assert_eq!(env.len(), 911, "every #bind must land");
        assert!(env.contains_key("Compiler_main"), "Compiler_main is Phase 5's entry");
    }

    /// No law name is a quoted decimal. A reader takes `"…"` for a cord, so a
    /// quoted name reads back as the nat of its own digits and not as the
    /// name; the seed carried 14,493 of them until the emitter was fixed. This
    /// is a byte check on purpose — it is the one property of the seed that a
    /// `load_module` cannot fail on, because both spellings load.
    #[test]
    fn g1b_seed_law_names_are_bare_nats() {
        let text = compiler_plan();
        assert!(
            !text.contains("(#law \""),
            "a quoted law name is a cord, not a name"
        );
    }

    /// The RPLAN surface of the loaded module, pinned because Phase 5's
    /// feasibility turns on it. `Compiler_main` being pure is what lets the
    /// self-hosting gate run before op 82 exists (Phase 6); if a later
    /// vendor pin routes it through I/O, that ordering silently stops being
    /// true and this clause is where it says so.
    /// Phase 4's round-trip criterion, over every corpus vector rather than
    /// a sample.
    ///
    /// The claim is **`emit` then `read` denotes the same value**, i.e.
    /// `force(read(emit(v))) ≡ force(v)`, and the weakening from `read(emit(v))
    /// ≡ v` is forced by the language rather than chosen for convenience:
    /// reading an assembler expression **evaluates** it, exactly as reaver's
    /// `thunk` does. `v01_add_bplan` emits as `((#pin 66) ((6579265 3) 4))`
    /// and reads back as `7`. Structural identity is not available for any
    /// reducible value, and demanding it would have meant emitting text that
    /// is not what the assembler means.
    ///
    /// Byte identity against the text that produced a value is a third and
    /// even weaker thing, and is not claimed anywhere: `compileExpr` embeds a
    /// resolved global as `(0 value)` with the name already gone.
    #[test]
    fn g4_corpus_round_trips_through_text() {
        use crate::codec::load_full;
        use crate::value::val_eq;
        let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("vectors");
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .expect("vectors dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        let mut checked = 0usize;
        let mut mismatches: Vec<String> = Vec::new();
        let mut undecodable: std::collections::BTreeSet<String> = Default::default();
        for path in &files {
            let text = std::fs::read_to_string(path).expect("vector");
            // Recursion limit off: a vector holding compiled laws (v46-v48)
            // nests deeper than serde's 128 levels, as a bundle does.
            let mut de = serde_json::Deserializer::from_str(&text);
            de.disable_recursion_limit();
            let json: serde_json::Value =
                serde::Deserialize::deserialize(&mut de).expect("vector json");
            if json["kind"].as_str() != Some("value") {
                continue;
            }
            let name = path.file_stem().unwrap().to_string_lossy();
            let original = match load_full(&json["value"]) {
                Ok(v) => v,
                Err(_) => {
                    undecodable.insert(name.to_string());
                    continue;
                }
            };
            let rendered = emit(&original)
                .unwrap_or_else(|e| panic!("{name}: emit failed: {e}"));
            // Read it back through a whole module so the top-level `#bind`
            // path is exercised too, not just the value reader.
            let module = format!("@boot\n(#bind probe {rendered})\n");
            let expected = crate::eval::force(original.clone());
            // Reading EVALUATES, so a vector that exists to be refused is
            // refused here rather than at the force below — `v23` refuses at
            // read and `v33` at force, and both are the same agreement.
            let env = match load_module(&module) {
                Ok(env) => env,
                Err(e) => {
                    if expected.is_err() {
                        checked += 1;
                    } else {
                        mismatches.push(format!("{name} (read refused: {e})"));
                    }
                    continue;
                }
            };
            let back = env.get("probe").unwrap_or_else(|| panic!("{name}: no probe binding"));
            match (expected, crate::eval::force(back.clone())) {
                (Ok(a), Ok(b)) => {
                    if !val_eq(&a, &b) {
                        mismatches.push(format!("{name}"));
                    }
                }
                // Both refusing is agreement — several vectors exist to be
                // refused (`v33`, `v34`, `v36`), and a round trip that turned
                // a refusal into an answer would be the interesting failure.
                (Err(_), Err(_)) => {}
                (_, _) => mismatches.push(format!("{name} (one side refused)")),
            }
            checked += 1;
        }
        // A floor, because a `continue` that skipped everything would leave
        // this test passing while proving nothing.
        // The two exclusions are one fact, not two accidents: the assembler's
        // VALUE language evaluates what it reads, so a value holding a
        // deliberately-unreduced redex has no textual form. `v24` holds one
        // in argument position (D-003 says forcing a stuck application does
        // not force its argument); `v27` holds one inside a pin, and `#pin`
        // evaluates before wrapping. Both are vectors whose entire purpose is
        // to pin non-reduction, so their inexpressibility is the assembler's
        // limit, not the emitter's bug — and it is the exact boundary of what
        // reaver can ever adjudicate for us. `v42` to `v44` are the same fact
        // three more times: each carries a refusing redex (v41's term) where
        // evaluation must not reach it, in a stuck argument, a pin's
        // interior, or a pin literal, so that an answer proves no engine
        // forced it (D-032). Read back as text, the redex is evaluated.
        // `v27` and `v45` were here too, until D-034: a pin whose interior
        // is itself a redex no longer decodes, so they never reach the
        // emitter, and the second set below says so.
        let excluded: std::collections::BTreeSet<&str> = [
            "v24_stuck_app_arg",
            "v42_stuck_arg_not_forced",
            "v43_pin_interior_whnf_only",
            "v44_pin_literal_interior_not_forced",
        ]
        .into_iter()
        .collect();
        let got: std::collections::BTreeSet<&str> = mismatches
            .iter()
            .map(|m| m.split_whitespace().next().unwrap_or(m))
            .collect();
        assert_eq!(
            got, excluded,
            "the set of values with no assembler text changed"
        );
        let refused: std::collections::BTreeSet<String> = ["v27_pin_interior", "v45_pinned_redex_executed"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(undecodable, refused, "the set of vectors refused at decode (D-034) changed");
        assert!(checked >= 30, "only {checked} vectors round-tripped");
        eprintln!("{checked} vectors round-trip through Plan Assembler text; {} inexpressible", excluded.len());
    }

    /// Every law-body node the reader's own forms cannot write, round-trip
    /// through text as the same structure (`#lit`). Structural identity, not
    /// `force`-equivalence: a law is not reduced, so its body is compared
    /// node for node, and the old text for each of these read back as a
    /// different law.
    #[test]
    fn g5_every_law_body_node_round_trips_through_text() {
        use crate::value::{nat_u, val_eq};
        let a = |f: V, x: V| app(f, x);
        let n = nat_u;
        let one = || BigUint::from(1u32);
        let inner = law(one(), n(0), n(1));
        let cases: Vec<(&str, V)> = vec![
            // The fuzz find's law: `{1 0 (1 2 (0 (0 3 2) (0 2)))}`, a bare
            // literal 3 in head position, past the two locals. Applied, as
            // the fuzz case and `v53` apply it, it is a redex, and the
            // corpus gate (g4) holds it by what it evaluates to.
            ("bare literal head", law(one(), n(0), a(a(n(1), n(2)),
                a(a(n(0), a(a(n(0), n(3)), n(2))), a(n(0), n(2)))))),
            ("bare literal argument", law(one(), n(0), a(a(n(0), n(1)), n(5)))),
            ("bare literal body", law(one(), n(0), n(5))),
            ("raw application", law(one(), n(0), a(n(3), n(1)))),
            ("raw application under apply", law(one(), n(0), a(a(n(0), n(1)), a(n(3), n(1))))),
            ("quoted application", law(one(), n(0), a(n(0), a(n(3), n(1))))),
            ("raw law", law(one(), n(0), inner.clone())),
            ("raw pin", law(one(), n(0), pin(n(7)))),
            ("quoted law", law(one(), n(0), a(n(0), inner.clone()))),
            ("nested let", law(one(), n(0), a(a(n(0), n(1)), a(a(n(1), n(1)), n(2))))),
            ("apply with three arguments", law(one(), n(0), a(a(a(n(0), n(1)), n(1)), n(1)))),
            ("one-argument let head", law(one(), n(0), a(n(1), n(1)))),
            ("references", law(BigUint::from(2u32), n(0), a(a(n(0), n(2)), n(1)))),
        ];
        for (name, v) in cases {
            let text = emit(&v).unwrap_or_else(|e| panic!("{name}: emit: {e}"));
            let env = load_module(&format!("@boot\n(#bind probe {text})\n"))
                .unwrap_or_else(|e| panic!("{name}: read {text}: {e}"));
            assert!(val_eq(&env["probe"], &v), "{name}: {text} reads back as another value");
        }
        // `#lit` takes exactly one value, and only in a body.
        assert!(load_module("(#bind x (#lit 3))").is_err());
        assert!(load_module("(#bind x (#law 0 (_0 _1) (#lit 3 4)))").is_err());
    }

    /// A value sharing its subterms has exponentially more text than
    /// nodes. Sixty-four doublings would be 2^64 copies of a leaf; emit
    /// refuses at the bound instead, after writing at most that much.
    #[test]
    fn g6_a_shared_dag_is_refused_within_the_bound() {
        use crate::value::nat_u;
        let mut v = nat_u(1);
        for _ in 0..64 {
            v = app(v.clone(), v);
        }
        let started = std::time::Instant::now();
        match emit(&v) {
            Err(AsmError::Limit { limit, .. }) => assert_eq!(limit, MAX_EMIT_BYTES),
            other => panic!("expected the text bound, got {:?}", other.map(|t| t.len())),
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
        // The same graph, a few doublings deep, still emits.
        let mut small = nat_u(1);
        for _ in 0..8 {
            small = app(small.clone(), small);
        }
        assert!(emit(&small).is_ok());
    }

    #[test]
    fn g3_the_pure_entry_stays_pure() {
        use crate::value::Val;
        fn reaches_rplan(v: &V) -> bool {
            let mut seen = std::collections::HashSet::new();
            let mut stack = vec![v.clone()];
            while let Some(cur) = stack.pop() {
                if !seen.insert(std::rc::Rc::as_ptr(&cur)) {
                    continue;
                }
                match &*cur {
                    Val::Nat(_) | Val::Hol => {}
                    Val::Pin { inner: i, .. } => {
                        if matches!(&**i, Val::Nat(n) if n == &BigUint::from(82u32)) {
                            return true;
                        }
                        stack.push(i.clone());
                    }
                    Val::App(f, x) => {
                        stack.push(f.clone());
                        stack.push(x.clone());
                    }
                    Val::Law { name, body, .. } => {
                        stack.push(name.clone());
                        stack.push(body.clone());
                    }
                }
            }
            false
        }
        let env = load_module(&compiler_plan()).expect("load");
        let tainted: std::collections::BTreeSet<&str> = env
            .iter()
            .filter(|(_, v)| reaches_rplan(v))
            .map(|(k, _)| k.as_str())
            .collect();
        // POSITIVE CONTROL: the I/O entry MUST be tainted. Without it a
        // traversal that silently visited nothing would report a clean
        // module and read as good news.
        assert!(
            tainted.contains("Compiler_main_reaver"),
            "the effectful entry must reach RPLAN; the traversal is blind"
        );
        assert!(
            !tainted.contains("Compiler_main"),
            "Compiler_main must stay pure — Phase 5 runs before Phase 6 only because it is"
        );
        assert_eq!(tainted.len(), 5, "the RPLAN surface changed: {tainted:?}");
    }

    #[test]
    fn g2_loading_is_deterministic_by_pin_id() {
        let src = compiler_plan();
        let a = load_module(&src).expect("load a");
        let b = load_module(&src).expect("load b");
        assert_eq!(a.len(), b.len());
        // Every binding, not a sample: a sampled determinism check passes on
        // a loader that is deterministic for the first hundred names.
        let mut names: Vec<&String> = a.keys().collect();
        names.sort();
        let mut checked = 0usize;
        for name in names {
            let va = a.get(name).expect("in a");
            let vb = b.get(name).expect("in b");
            let ia = compute_pin_id(va);
            let ib = compute_pin_id(vb);
            match (ia, ib) {
                (Ok(x), Ok(y)) => {
                    assert_eq!(x, y, "{name}: pin id differs between two loads");
                    checked += 1;
                }
                // Not every binding is seedable data — a law closing over a
                // pin chain can refuse. Skipping those is honest; asserting
                // the count below is what stops the skip from swallowing the
                // whole suite.
                (Err(_), Err(_)) => {}
                _ => panic!("{name}: one load produced a pin id and the other did not"),
            }
        }
        assert!(
            checked > 600,
            "only {checked} bindings yielded a pin id; the determinism claim is too narrow to mean anything"
        );
    }
}
```
