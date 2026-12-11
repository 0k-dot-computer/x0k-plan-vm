//! gls_backend — the Rust evaluation lane behind `tools/gls`, and the one
//! seed builder.
//!
//! `tools/gls check|eval|serve|seed` are this binary's `VERB --spec`: the
//! sources are compiled here by the self-hosted compiler and evaluated on
//! this crate's PLAN VM. Every committed seed is compiled here, `seed
//! --spec` — `tools/cell-seed`, `tools/gls seed` and every other producer
//! call it. `check` is the verdict `tools/gls check` and `locate` print: a
//! refusal names the module, its file, and the line and column the compiler
//! stopped at (`third-party/gallowglass/FORK.md`, divergence 35). No verb
//! reads the Python bootstrap. The stdio protocol is
//! the one `tools/gls serve` speaks
//! with its host tests: one JSON line per step, `{"request": {...}}` out /
//! `{"value": ...}` in / `{"done": ...}` to terminate; naturals cross as
//! lowercase minimal hex.
//!
//! This process performs no hashing and no crypto: the host answers every
//! effect, which is how the sealed-edge rule of
//! `corpora/x0k/decisions/architecture/surfaces/gallowglass-substrate.md` is enacted for
//! conformance runs.
//!
//! Known bound vs the Python lane: an effect tag wider than u64 is an error
//! here (Python would print an arbitrary-precision integer). No conformance
//! domain is anywhere near that bound.
//!
//! It also carries the COMPILE step, which `tools/gls` used to own: with
//! `--spec Module=path.gls` (repeatable) the sources are compiled here by the
//! tracked self-hosted seed through `selfhost::CogCompiler` — the one compile
//! cache every native site shares — instead of arriving as a dump from the
//! Python bootstrap.
//!
//! The specs are the ROOTS of the build set, not the whole of it. The set is
//! closed over their `use` declarations against a search path (the importing
//! module's directory, `X0K_GLS_MODULE_PATH`, this lane's own prelude at
//! `third-party/gallowglass/prelude/src`, the repo's
//! `substrate/crates/platform/gls/`) and topologically sorted, so
//! `--spec Core.Text=…` alone now compiles — it finds `Core.Nat` and places it
//! first — and a caller no longer has to write its dependencies out in order.
//! Callers that already do are unaffected: an explicit spec beats a discovered
//! file, and the sort keeps their order wherever it was already legal.
//!
//! The list below is the 2026-09-02 record of what kept `tools/gls` off
//! this lane, kept for its attributions; every item but the constrained
//! instance is closed, and the sci fold compiles in about two minutes.
//! What is open now is in `third-party/gallowglass/FORK.md`.
//!
//! **What this lane cannot do yet, re-measured 2026-09-02.** Of the two
//! limits that kept every `tools/gls` caller off it, BOTH are closed; a
//! third, narrower one is what is left.
//!
//! - **A module set cross-resolves** as of `third-party/gallowglass/FORK.md`
//!   divergences 8 and 9. `use Probe.Lib` marks the module, a qualified
//!   reference compiles to the other module's own bind symbol, an import
//!   list also binds the short spelling, and a partially-qualified name
//!   (`BPLAN.add` against `external mod Reaver.BPLAN`) resolves the way the
//!   Python lane resolves it. The pair that used to answer
//!   `(#bind Probe_Main_main (0 6))` here and `7` there now answers 7 on
//!   both. Seven of the nine callers pass two specs; what each still needs
//!   is its own suite's activation, not a compiler.
//! - **`Core.Text.Prim` externals answer.** ~~They have no native jet: the
//!   bootstrap emits an opaque sentinel pin for any external that is not
//!   `Reaver.BPLAN` or `Core.PLAN`, the Python evaluator intercepts it by
//!   name from `dev/harness/bplan.py`'s jet table, `load_module` has no such
//!   table, and so `cells/*/gls/fold.gls` fails to load: `S: unknown outer
//!   opcode <nat of "Core.Text.Prim.text_nat">`.~~ **Stale since
//!   `third-party/gallowglass/FORK.md` divergence 12** (2026-08-31), which makes the
//!   three primitives ordinary PLAN values registered from
//!   `cg_core_text_prims` — this crate learned no name and needs no table.
//!   Verified by execution 2026-09-02
//!   (`substrate/cells/servitor/evidence/arity-bound-attribution.md` part 2):
//!   `cells/prioritization/gls/fold.gls` and `cells/doc-author/gls/fold.gls`
//!   both `check` green here — and `check` IS the load, since
//!   `build_modules` is `load_module ∘ compile` — and
//!   `Fold.k_entry` (a `Core.Text.Prim.text_nat` application) answers
//!   `521611275877` on all four paths: native compile + native eval, Python
//!   compile + Python eval, and Python compile + Rust eval. The assertion in
//!   tree is
//!   `selfhost::module_gate::the_text_primitives_answer_what_the_python_lane_answers`.
//! - **A constrained instance of a class declared in another module does not
//!   compile**, measured 2026-09-01 now that the build set can reach one.
//!   `instance Show a => Show Box` against `use Core.Text { Show }` ends the
//!   compile with `self-host compiler: unbound name ``` — the same three words
//!   for four of the eight prelude modules (`Core.Pair`, `Core.Option`,
//!   `Core.List`, `Core.Result`), while the unconstrained local ADT beside it
//!   evaluates. So reaching the prelude and compiling it are two different
//!   things on this lane: `Core.Text` over `Core.Nat` is the part it can do.
//!   Attribution: `substrate/cells/servitor/evidence/glspilot-a-survey.md` §3.2.
//! - **A QUALIFIED constructor in a match arm binds nothing** — the gap that
//!   actually stops the remaining folds. `| Probe.Lib.AText txt → …` compiles
//!   with an empty field list, so `txt` reaches `cg_var_from_env` unbound and
//!   divergence 10 ends the compile with `self-host compiler: unbound name`
//!   naming `txt`. The Python lane answers. That is why
//!   `cells/calendar/gls/fold.gls` (49 qualified arms) fails here, and it is
//!   the same fail-open arm-field recogniser as the `class` binder and the
//!   arity-3 match (`FORK.md`, "Two facts from the `plannf-rung1` unit").
//!   Minimal pair: `servitor/evidence/arity-bound-probes/{Lib,Main}.gls`.
//!   Four of the six folds — `prioritization`, `doc-author`, `triage`,
//!   `world` — `check` GREEN here; `calendar` is the qualified-arm failure;
//!   `substrate/cells/sci/gls/fold.gls` (2,331 lines then, 16 qualified arms) had
//!   NO verdict: it exceeded 1800 s in the dev profile and 2400 s in release.
//! - **Compile cost is strongly superlinear in module size**, which is a
//!   second obstacle to moving the `tools/gls` callers and is not a compiler
//!   GAP that any divergence closes. Measured 2026-09-02, dev profile:
//!   213 lines seconds, 439 ~2 min, 1388 ~13 min at 3 GB RSS, 2331 does not
//!   finish. **Closed as a blocker:** the sci fold, grown to 4,240 lines,
//!   compiles cold in about 6 G steps, and steps grow as bytes^1.34. What is
//!   still superlinear is attributed in `x0k:implementation/plan-vm/self-host`,
//!   "Measuring a compile".
//!
//! A compile that cannot be trusted is now a compile that fails: an unbound
//! name, a byte the lexer has no rule for, and a production that cannot
//! consume its next token each end the compile naming what went wrong
//! (`third-party/gallowglass/FORK.md` divergence 10), where each used to compile to slot
//! 0 and exit clean.
//!
//! On the one caller corpus that cleared every gap from the start
//! (`gls/demo/effect-step.gls`) the two compilers agree: their emitted texts
//! are byte-identical once divergence 4's law-name quoting is normalised.
//! The SEED built from that text is still not the Python lane's (1216 vs
//! 1064 bytes, different pin id) — a difference downstream of the compile,
//! since the compile's own output matches — so that caller has not moved
//! either.
//!
//! Usage:
//!   gls_backend check|compile|eval|serve|seed --spec SPEC... [verb args]
//!       SPEC = `Module.Name=path.gls` or a bare path, named the way
//!       `tools/gls` names one; `compile` takes `-o <outdir>`, `eval` takes
//!       repeated `--entry <FQ>`, `serve` takes `--entry`/`--reify`, `seed`
//!       takes `--entry` and `--out <path>`.
//!
//! `eval` prints one JSON object keyed by the entries asked for. An entry
//! that reduces to a nat that fits 64 bits answers that number, as it always
//! did; any other data value answers in the shape `serve` carries one across
//! its wire (`decode`): a wider nat as `{"n": hex}`, a constructor spine as
//! `{"a": [head, field…]}`, forced at every node and held to the same
//! bounds. A Text is the spine `{"a": [{"n": length}, {"n": bytes}]}`, its
//! bytes the little-endian hex of the content. An entry that reduces to a
//! law or a pin is no data, and is refused naming it.
//!
//! `seed --spec` serializes the entry with the Rust `save_seed` (the exact
//! bytes `load_seed` reads back), writes them to --out, and prints
//! {"pin_id": hex, "bytes": n} — the authoring half of the surface cache's
//! program lane (corpora/x0k/decisions/architecture/surfaces/cell-substrate.md).
//! It takes sources only.

use serde_json::{json, Value as J};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use x0k_plan::assembler::{load_module, Env};
use x0k_plan::codec::nat_to_hex;
use x0k_plan::eval::{force, EvalError, Segment};
use x0k_plan::seed::{compute_pin_id, save_seed};
use x0k_plan::selfhost::{
    close_module_set, join_assembler, module_search_roots, scan_use_deps, CogCache, CogCompiler,
    GlsModule as Module,
};
#[cfg(test)]
use x0k_plan::selfhost::{kebab, resolve_module, topo_sort};
use x0k_plan::value::{app, get_nat, nat_big, Val, V};

/// The machine allocates on nearly every step, so this binary allocates
/// through jemalloc (x0k-plan's `jemalloc` feature says why).
#[cfg(all(unix, feature = "jemalloc"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

fn die(msg: impl AsRef<str>) -> ! {
    eprintln!("gls_backend: {}", msg.as_ref());
    std::process::exit(1)
}

fn input_err(context: &'static str, detail: impl Into<String>) -> EvalError {
    EvalError::InvalidInput {
        context,
        detail: detail.into(),
    }
}

/// Flatten an App spine into (head, [args...]).
fn unapp(v: &V) -> (V, Vec<V>) {
    let mut rev = Vec::new();
    let mut cur = v.clone();
    while let Val::App(f, x) = &*cur {
        rev.push(x.clone());
        let f = f.clone();
        cur = f;
    }
    rev.reverse();
    (cur, rev)
}

/// Reduced PLAN data → JSON: nats as hex, ctor spines as `{"a": [...]}`.
/// Mirrors `tools/gls cmd_serve::decode`, including its 64-level bound and
/// its force at every node.
///
/// The force is the whole of the mirror, not a precaution. A Gallowglass
/// constructor compiles to a nat-headed application spine, `A@ = 0` for a
/// nat, so `Done x` takes `E`'s unsaturated arm and the argument is carried
/// across untouched (`eval::run_machine`, D-003/D-007). One force at the
/// entry therefore leaves every constructor payload a redex, and the first
/// one this walk meets is a law pin — which is what the boundary refused for
/// the whole conformance corpus before `eval` forced each node
/// (`substrate/cells/servitor/evidence/conformance-lane-attribution.md`). `codec::dump_data`
/// is the same seam and forces at each node for the same reason; the deep
/// walk is the decoder's own business, not a consequence of the evaluator's
/// width.
///
/// JSON is a tree and PLAN data a graph, so the decode writes the tree a
/// shared value spells; the nesting bound does not bound that (an output
/// holding one constructor twice at each of 60 levels spells 2^60 nodes).
/// It counts what it writes and refuses past `MAX_DECODE_NODES`, under the
/// sharing rule of `x0k:implementation/plan-vm/machine` ("Every walk is
/// sharing-aware").
fn decode(v: &V, depth: u32) -> Result<J, EvalError> {
    decode_counted(v, depth, &mut 0)
}

/// The most JSON nodes one `decode` writes.
const MAX_DECODE_NODES: usize = 1 << 22;

fn decode_counted(v: &V, depth: u32, written: &mut usize) -> Result<J, EvalError> {
    if depth > 64 {
        return Err(EvalError::ResourceLimit {
            resource: "GLS output data nesting",
            limit: 64,
        });
    }
    *written += 1;
    if *written > MAX_DECODE_NODES {
        return Err(EvalError::ResourceLimit {
            resource: "GLS output data nodes",
            limit: MAX_DECODE_NODES as u64,
        });
    }
    let v = &forced(v.clone())?;
    Ok(match &**v {
        Val::Nat(n) => json!({"n": nat_to_hex(n)}),
        Val::App(..) => {
            let (head, parts) = unapp(v);
            let next_depth = depth.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
                context: "GLS output data nesting",
                value: depth.to_string(),
            })?;
            let mut items = vec![decode_counted(&head, next_depth, written)?];
            for part in &parts {
                items.push(decode_counted(part, next_depth, written)?);
            }
            json!({"a": items})
        }
        other => {
            return Err(input_err(
                "GLS output data",
                format!("non-data value crossed the boundary: {other:?}"),
            ))
        }
    })
}

/// Inverse of `decode` for effect results supplied by the host.
fn encode(j: &J, depth: u32) -> Result<V, EvalError> {
    if depth > 64 {
        return Err(EvalError::ResourceLimit {
            resource: "GLS input data nesting",
            limit: 64,
        });
    }
    if let Some(hex) = j.get("n").and_then(J::as_str) {
        if hex.len() > 4096 {
            return Err(EvalError::ResourceLimit {
                resource: "GLS nat hexadecimal width",
                limit: 4096,
            });
        }
        let canonical = hex == "0"
            || (!hex.is_empty()
                && !hex.starts_with('0')
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        if !canonical {
            return Err(input_err(
                "GLS input nat",
                format!("non-canonical hex {hex:?}"),
            ));
        }
        let n = num_bigint::BigUint::parse_bytes(hex.as_bytes(), 16)
            .ok_or_else(|| input_err("GLS input nat", format!("bad hex {hex:?}")))?;
        return Ok(nat_big(n));
    }
    if let Some(parts) = j.get("a").and_then(J::as_array) {
        let head = parts
            .first()
            .ok_or_else(|| input_err("GLS input data", "empty constructor spine"))?;
        let next_depth = depth.checked_add(1).ok_or_else(|| EvalError::IntegerOutOfRange {
            context: "GLS input data nesting",
            value: depth.to_string(),
        })?;
        let mut v = encode(head, next_depth)?;
        let tail = parts
            .get(1..)
            .ok_or(EvalError::InternalInvariant("GLS constructor tail missing"))?;
        for p in tail {
            v = app(v, encode(p, next_depth)?);
        }
        return Ok(v);
    }
    Err(input_err(
        "GLS input data",
        format!("unrecognized value shape: {j}"),
    ))
}

fn forced(v: V) -> Result<V, EvalError> {
    force(v)
}

fn cmd_serve(bundle: V) -> Result<ExitCode, EvalError> {
    let (entry, reify) = match &*bundle {
        Val::App(entry, reify) => (entry.clone(), reify.clone()),
        _ => {
            return Err(input_err(
                "GLS serve bundle",
                "not an A(entry, reify) bundle",
            ))
        }
    };
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    let mut index: u64 = 0;
    let mut v = forced(entry)?;
    loop {
        let (head, parts) = unapp(&v);
        let Val::Nat(tag) = &*head else {
            return Err(input_err(
                "GLS serve step",
                format!("not a Done/Request constructor: {head:?}"),
            ));
        };
        let tag_u = u64::try_from(tag).unwrap_or(u64::MAX);
        if tag_u == 0 && parts.len() == 1 {
            // Done x
            let value = parts
                .first()
                .ok_or_else(|| input_err("GLS Done", "missing value"))?;
            let line = json!({"done": decode(value, 0)?});
            writeln!(out, "{line}")
                .and_then(|_| out.flush())
                .map_err(|e| input_err("GLS stdout", e.to_string()))?;
            return Ok(ExitCode::SUCCESS);
        }
        if tag_u == 1 && parts.len() == 3 {
            // Request tag arg k
            let tag_part = parts
                .first()
                .ok_or_else(|| input_err("GLS Request", "missing tag"))?;
            let forced_tag = forced(tag_part.clone())?;
            let eff_tag = get_nat(&forced_tag);
            let eff_tag = u64::try_from(&eff_tag).map_err(|_| EvalError::IntegerOutOfRange {
                context: "GLS effect tag",
                value: eff_tag.to_string(),
            })?;
            let arg = parts
                .get(1)
                .ok_or_else(|| input_err("GLS Request", "missing argument"))?;
            let line = json!({"request": {"index": index, "tag": eff_tag, "arg": decode(arg, 0)?}});
            writeln!(out, "{line}")
                .and_then(|_| out.flush())
                .map_err(|e| input_err("GLS stdout", e.to_string()))?;
            let reply = match lines.next() {
                Some(Ok(l)) => l,
                Some(Err(e)) => return Err(input_err("GLS stdin", e.to_string())),
                None => return Err(input_err("GLS stdin", "closed before answering a request")),
            };
            let reply: J = serde_json::from_str(&reply)
                .map_err(|e| input_err("GLS reply JSON", e.to_string()))?;
            let result = encode(
                reply
                    .get("value")
                    .ok_or_else(|| input_err("GLS reply", "carries no value"))?,
                0,
            )?;
            // Open-continuation protocol: k takes (dispatch, value).
            let continuation = parts
                .get(2)
                .ok_or_else(|| input_err("GLS Request", "missing continuation"))?;
            v = forced(app(app(continuation.clone(), reify.clone()), result))?;
            index = index.checked_add(1).ok_or(EvalError::ResourceLimit {
                resource: "GLS request index",
                limit: u64::MAX,
            })?;
            continue;
        }
        return Err(input_err(
            "GLS serve step",
            format!("unrecognized constructor: tag {tag}, arity {}", parts.len()),
        ));
    }
}

/// Serialize one compiled value as seed bytes at `out`, printing the pin id.
/// The value is saved UNevaluated — the seed is the program; whoever mounts
/// it (PlanSurface, a cog host) forces it under their own budget.
fn cmd_seed(value: V, out: &str) -> Result<ExitCode, EvalError> {
    let bytes = save_seed(&value)?;
    let pin_id = compute_pin_id(&value)?;
    std::fs::write(out, &bytes)
        .map_err(|e| input_err("GLS seed output", format!("write {out}: {e}")))?;
    println!("{}", json!({"pin_id": pin_id, "bytes": bytes.len()}));
    Ok(ExitCode::SUCCESS)
}

// --- The compile front end ------------------------------------------------
//
// Every verb takes sources: the set is compiled by the tracked self-hosted
// seed through `selfhost::CogCompiler`, which is the one compile cache every
// native site in this monorepo shares.

/// `tools/gls`'s CamelCase: split on `-`, capitalise each part, lower the
/// rest of it. Mirrored exactly, because it decides module names that appear
/// in entry arguments callers already pass.
fn camel(segment: &str) -> String {
    let mut out = String::new();
    for part in segment.split('-').filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.extend(chars.flat_map(char::to_lowercase));
        }
    }
    out
}

/// A bare path under a `gls/` directory names its module by what follows the
/// first `gls` segment (`gls/demo/fold.gls` → `Demo.Fold`); any other path
/// uses its CamelCased stem.
fn module_name_for(path: &Path) -> String {
    let stem = path.with_extension("");
    let parts: Vec<&str> = stem
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .collect();
    if let Some(index) = parts.iter().position(|part| *part == "gls") {
        let rest = &parts[index + 1..];
        if !rest.is_empty() {
            return rest.iter().map(|part| camel(part)).collect::<Vec<_>>().join(".");
        }
    }
    camel(stem.file_name().and_then(|name| name.to_str()).unwrap_or_default())
}

/// A SPEC is `Module.Name=path/to/file.gls` or a bare path.
fn parse_spec(spec: &str) -> (String, PathBuf) {
    if let Some((name, path)) = spec.split_once('=') {
        if !name.ends_with(".gls") {
            return (name.to_string(), PathBuf::from(path));
        }
    }
    let path = PathBuf::from(spec);
    (module_name_for(&path), path)
}

/// The compile unit, assembled: the caller's SPECs, closed over their `use`
/// declarations against the search path and ordered dependencies first
/// (`selfhost::close_module_set`). Ties keep the caller's spec order.
fn module_set(specs: &[String], repo: &Path) -> Result<Vec<Module>, EvalError> {
    let mut modules: Vec<Module> = Vec::new();
    for spec in specs {
        let (name, path) = parse_spec(spec);
        let source = std::fs::read_to_string(&path).map_err(|error| {
            input_err("GLS source", format!("read {}: {error}", path.display()))
        })?;
        let deps = scan_use_deps(&source);
        modules.push(Module { name, path, source, deps });
    }
    close_module_set(modules, &module_search_roots(repo))
}

/// The checkout and compiler image belong together. Discovery stops at the
/// nearest checkout even when its seed is missing: an ancestor's unrelated
/// Gallowglass tree cannot supply a different compiler silently.
/// Incident test: owned_seed_wins_over_an_ancestor_seed_and_missing_owned_seed_refuses.
#[derive(Debug, PartialEq, Eq)]
struct CompilerLocation {
    repo: PathBuf,
    seed: PathBuf,
}

/// A checkout is a Cargo workspace holding this crate at one of its homes:
/// the x0k monorepo, or the published x0k-plan repository.
fn checkout_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find(|root| {
        root.join("Cargo.toml").is_file()
            && x0k_plan::selfhost::CRATE_HOMES.iter().any(|home| root.join(home).is_dir())
    }).map(Path::to_path_buf)
}

/// The explicit seed changes compiler bytes, never the current checkout's
/// module or cache roots. Outside a checkout, use the seed's checkout when
/// it has one; a standalone explicit seed keeps those roots local to cwd.
fn locate_compiler(here: &Path, explicit: Option<&Path>) -> Result<CompilerLocation, EvalError> {
    let owned = checkout_root(here);
    if let Some(explicit) = explicit {
        let seed = if explicit.is_absolute() { explicit.to_path_buf() } else { here.join(explicit) };
        let repo = owned.or_else(|| seed.parent().and_then(checkout_root))
            .unwrap_or_else(|| here.to_path_buf());
        return Ok(CompilerLocation { repo, seed });
    }
    let repo = owned.ok_or_else(|| input_err("GLS seed", format!(
        "no x0k-plan checkout above {}; set X0K_GLS_SEED for an explicit compiler", here.display(),
    )))?;
    let seed = repo.join("third-party/gallowglass/compiler/dist/Compiler.plan");
    if !seed.is_file() {
        return Err(input_err("GLS seed", format!(
            "owned compiler seed is missing: {}", seed.display(),
        )));
    }
    Ok(CompilerLocation { repo, seed })
}

fn compiler_location() -> Result<CompilerLocation, EvalError> {
    let here = std::env::current_dir()
        .map_err(|error| input_err("GLS seed", format!("no working directory: {error}")))?;
    let explicit = std::env::var_os("X0K_GLS_SEED").map(PathBuf::from);
    locate_compiler(&here, explicit.as_deref())
}

/// Compile a module set into one environment.
///
/// Each source is compiled to Plan Assembler text on its own — the dialect
/// has no cross-module resolution, so a reference to another module's
/// binding is emitted as a symbol — and the texts are loaded together, which
/// is where those symbols meet the bindings they name. Modules therefore load
/// dependencies first, which `module_set` establishes: the caller's spec order
/// is kept wherever it already satisfies the `use` edges, and a module the
/// caller never named but a spec `use`s is found and placed ahead of it.
fn build_modules(specs: &[String]) -> Result<(Env, usize), EvalError> {
    let (program, modules) = compile_program(specs)?;
    let env = load_module(&program)
        .map_err(|error| input_err("GLS module set", error.to_string()))?;
    Ok((env, modules))
}

/// One binding by its fully-qualified Gallowglass name. The loader keys
/// bindings by the same name with `.` written `_`.
fn binding(env: &Env, qualified: &str) -> Result<V, EvalError> {
    env.get(&qualified.replace('.', "_")).cloned().ok_or_else(|| {
        let mut have: Vec<String> = env.keys().map(|name| name.replace('_', ".")).collect();
        have.sort();
        input_err(
            "GLS entry",
            format!("`{qualified}` not found; have: {}", have.join(", ")),
        )
    })
}

/// The whole module set as one Plan Assembler text, with the size of the set —
/// which is the spec count plus whatever the closure had to go and find.
///
/// Each module is compiled on its own (`assembler_in_set` takes the SOURCES of
/// the modules it `use`s, not their output), so the set compiles on up to
/// `X0K_GLS_JOBS` threads (default: the machine's parallelism, at most 8),
/// each with its own `CogCompiler` over the same seed and cache. A cold
/// compile of a large module takes minutes; one after another, the default
/// tree took longer than all of them together, which is what `tools/gls
/// check` with no SPECs waited on. The texts are joined in module order.
fn compile_program(specs: &[String]) -> Result<(String, usize), EvalError> {
    let CompilerLocation { repo, seed: path } = compiler_location()?;
    let seed = std::fs::read(&path)
        .map_err(|error| input_err("GLS seed", format!("read {}: {error}", path.display())))?;
    let modules = module_set(specs, &repo)?;
    let count = modules.len();
    // Each module is compiled with the sources of the modules it `use`s,
    // which `module_set` has already placed ahead of it: a pattern on a used
    // module's constructor needs that module's `type` declaration for the
    // constructor's tag (`third-party/gallowglass/FORK.md`, divergence 17).
    let sources: std::collections::BTreeMap<&str, &str> =
        modules.iter().map(|m| (m.name.as_str(), m.source.as_str())).collect();
    let jobs = std::env::var("X0K_GLS_JOBS")
        .ok()
        .and_then(|jobs| jobs.parse::<usize>().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(8))
        .clamp(1, count.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::atomic::AtomicBool::new(false);
    type Slot = std::sync::Mutex<Option<Result<Vec<u8>, EvalError>>>;
    let texts: Vec<Slot> = modules.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            let (seed, modules, sources, texts) = (&seed, &modules, &sources, &texts);
            let (next, failed) = (&next, &failed);
            // The evaluator's stack, as `compile_profile` gives each point.
            let _ = std::thread::Builder::new().stack_size(512 << 20).spawn_scoped(scope, move || {
                let mut compiler = CogCompiler::new(seed.clone(), CogCache::shared());
                loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if at >= modules.len() || failed.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    let Module { name, source, deps, .. } = &modules[at];
                    let uses: Vec<(&str, &str)> = deps
                        .iter()
                        .filter_map(|dep| sources.get(dep.as_str()).map(|used| (dep.as_str(), *used)))
                        .collect();
                    let text = compiler.assembler_in_set(source, name, &uses);
                    if text.is_err() {
                        failed.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    *texts[at].lock().expect("one writer per slot") = Some(text);
                }
            });
        }
    });
    let mut program = String::new();
    for (entry, text) in modules.iter().zip(texts) {
        let Some(text) = text.into_inner().expect("threads joined") else {
            continue; // not reached: an earlier module failed first
        };
        // A module set compiles as a unit, so a refusal names the module
        // it came from and the file, which its line and column are in.
        let text = text.map_err(|error| {
            input_err("GLS module", format!("{} ({}): {error}", entry.name, entry.path.display()))
        })?;
        join_assembler(&mut program, &text, &entry.name)?;
    }
    Ok((program, count))
}

/// Content-addressed text on disk. The digest is of THIS lane's emission:
/// the Python lane quoted law names and this one writes them bare
/// (`third-party/gallowglass/FORK.md`, divergence 4), so the two hash differently even
/// where they mean the same value.
fn cmd_compile(specs: &[String], outdir: &str) -> Result<ExitCode, EvalError> {
    let (program, _) = compile_program(specs)?;
    let digest = {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(program.as_bytes());
        format!("{:x}", hasher.finalize())
    };
    let dir = PathBuf::from(outdir);
    std::fs::create_dir_all(&dir)
        .map_err(|error| input_err("GLS compile output", format!("{}: {error}", dir.display())))?;
    let out = dir.join(format!("{digest}.pla"));
    std::fs::write(&out, program.as_bytes())
        .map_err(|error| input_err("GLS compile output", format!("{}: {error}", out.display())))?;
    println!("{digest}  {}", out.display());
    Ok(ExitCode::SUCCESS)
}

fn cmd_check(specs: &[String]) -> Result<ExitCode, EvalError> {
    let (env, modules) = build_modules(specs)?;
    let pulled = modules.saturating_sub(specs.len());
    let via_use = if pulled == 0 { String::new() } else { format!(" + {pulled} via `use`") };
    println!(
        "gls check ok: {} file(s){via_use}, {} binding(s)",
        specs.len(),
        env.len()
    );
    Ok(ExitCode::SUCCESS)
}

/// What `eval` prints for one entry's value: the number itself for a nat
/// that fits 64 bits (the shape every caller of `tools/gls eval` reads), and
/// any other data value as `decode` writes it, so a probe of a Text or a
/// record reads its value and need not be rewritten as an equality check
/// (`gallowglass-papercuts.md`, survey-read probes).
fn eval_answer(value: &V) -> Result<J, EvalError> {
    if let Val::Nat(n) = &**value {
        if let Ok(number) = u64::try_from(n) {
            return Ok(J::from(number));
        }
    }
    decode(value, 0)
}

/// Each entry reduced to data, keyed by the name it was asked for (see
/// `eval_answer`). Each entry's steps and law calls go to stderr.
fn cmd_eval_specs(specs: &[String], entries: &[String]) -> Result<ExitCode, EvalError> {
    let (env, _) = build_modules(specs)?;
    let mut answers = serde_json::Map::new();
    for entry in entries {
        // What the entry cost, on stderr, so a codegen change can be
        // measured in steps rather than in wall time on a loaded machine.
        let segment = Segment::open();
        let value = forced(binding(&env, entry)?)?;
        if let Some(report) = segment.finish("done") {
            eprintln!("gls_backend: {entry}: {} steps, {} law calls", report.counts.steps, report.counts.law_calls);
        }
        let answer = eval_answer(&value).map_err(|error| {
            input_err("GLS eval entry", format!("`{entry}` did not reduce to data: {error}"))
        })?;
        answers.insert(entry.clone(), answer);
    }
    println!("{}", J::Object(answers));
    Ok(ExitCode::SUCCESS)
}

/// Compile a module set and run one entry under the host trampoline.
fn cmd_serve_specs(specs: &[String], entry: &str, reify: &str) -> Result<ExitCode, EvalError> {
    let (env, _) = build_modules(specs)?;
    cmd_serve(app(binding(&env, entry)?, binding(&env, reify)?))
}

/// Compile a module set and serialize one entry as a PLAN seed.
fn cmd_seed_specs(specs: &[String], entry: &str, out: &str) -> Result<ExitCode, EvalError> {
    let (env, _) = build_modules(specs)?;
    let code = cmd_seed(binding(&env, entry)?, out)?;
    Ok(code)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|index| args.get(index + 1))
            .map(String::as_str)
    };
    let repeated = |name: &str| -> Vec<String> {
        args.iter()
            .enumerate()
            .filter(|(_, arg)| arg.as_str() == name)
            .filter_map(|(index, _)| args.get(index + 1).cloned())
            .collect()
    };
    let specs = repeated("--spec");
    if specs.is_empty() {
        die("usage: gls_backend check|compile|eval|serve|seed --spec SPEC... [verb args]; \
             a dump file is no longer accepted (the bootstrap lane that wrote one is gone)")
    }
    let verb = args.get(1).map(String::as_str).unwrap_or_default();
    let entries = repeated("--entry");
    let result = match verb {
        "compile" => cmd_compile(&specs, flag("-o").or(flag("--outdir")).unwrap_or("target/gls")),
        "check" => cmd_check(&specs),
        "eval" => cmd_eval_specs(&specs, &entries),
        "serve" => match (entries.first(), flag("--reify")) {
            (Some(entry), Some(reify)) => cmd_serve_specs(&specs, entry, reify),
            _ => die("serve --spec: needs --entry <FQ> and --reify <FQ>"),
        },
        "seed" => match (entries.first(), flag("--out")) {
            (Some(entry), Some(out)) => cmd_seed_specs(&specs, entry, out),
            _ => die("seed --spec: needs --entry <FQ> and --out <path>"),
        },
        other => die(format!("{other:?} is not a verb: check|compile|eval|serve|seed")),
    };
    match result {
        Ok(code) => code,
        Err(error) => die(error.to_string()),
    }
}

#[cfg(test)]
mod eval_answers {
    use super::*;
    use x0k_plan::value::{law, nat_u, pin};

    /// A nat in a word answers the number callers have always read; a wider
    /// one, a Text and a record answer their data; a law or a pin is no data.
    #[test]
    fn an_entry_answers_any_data_value() {
        assert_eq!(eval_answer(&nat_u(7)).unwrap(), json!(7));
        assert_eq!(eval_answer(&nat_u(u64::MAX)).unwrap(), json!(u64::MAX));
        let wide = nat_big(num_bigint::BigUint::from(1u32) << 64u32);
        assert_eq!(eval_answer(&wide).unwrap(), json!({"n": "10000000000000000"}));
        let text = app(nat_u(2), nat_u(0x6968));
        assert_eq!(eval_answer(&text).unwrap(), json!({"a": [{"n": "2"}, {"n": "6968"}]}));
        let record = app(app(nat_u(0), text), app(nat_u(1), nat_u(3)));
        assert_eq!(
            eval_answer(&record).unwrap(),
            json!({"a": [{"n": "0"}, {"a": [{"n": "2"}, {"n": "6968"}]}, {"a": [{"n": "1"}, {"n": "3"}]}]})
        );
        let id = law(1u32.into(), nat_u(0), nat_u(1));
        assert!(eval_answer(&app(id.clone(), nat_u(5))).is_ok(), "a redex field is forced to its data");
        assert!(eval_answer(&id).is_err(), "a law is no data");
        assert!(eval_answer(&pin(nat_u(0))).is_err(), "a pin is no data");
    }
}

#[cfg(test)]
mod decode_forces {
    use super::*;
    use x0k_plan::value::law;

    /// The conformance-lane outage: `decode` rested on a
    /// deep-normalizing evaluator that was deliberately narrowed, and the
    /// sweep repairing the dependent boundaries fixed `codec::dump_data`
    /// but not this one. These two arms pin the repair at rung 0 so a
    /// future force-drop fails here in milliseconds, not in the replay
    /// corpus. Admission: a redex crossing the boundary is forced to its
    /// data result (identity law applied to 7 decodes as 7).
    #[test]
    fn a_redex_output_is_forced_to_data_before_crossing() {
        let ident = law(1u32.into(), nat_big(0u32.into()), nat_big(1u32.into()));
        let redex = app(ident, nat_big(7u32.into()));
        assert_eq!(decode(&redex, 0).unwrap(), json!({"n": "7"}));
    }

    /// Refusal: a value that is still a function AFTER forcing is refused,
    /// exactly as before the fix — forcing widened termination, it did not
    /// open the boundary to non-data.
    #[test]
    fn a_law_surviving_the_force_is_still_refused() {
        let ident = law(1u32.into(), nat_big(0u32.into()), nat_big(1u32.into()));
        let err = decode(&ident, 0).unwrap_err().to_string();
        assert!(err.contains("non-data value crossed the boundary"), "{err}");
    }

    /// A constructor holding the one below twice, 60 deep: inside the
    /// nesting bound, 2^60 nodes as JSON. Refused by count, in bounded time
    /// and memory, on a 1 MiB stack (the decode spends a frame per level,
    /// which the nesting bound bounds).
    #[test]
    #[cfg_attr(not(feature = "rung-2"), ignore = "rung 2: a hostile bound that takes seconds")]
    fn a_shared_output_is_refused_by_count_not_written_out() {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                let doubled = (0..60).fold(nat_big(0u32.into()), |inner, _| {
                    app(app(nat_big(1u32.into()), inner.clone()), inner)
                });
                let err = decode(&doubled, 0).unwrap_err().to_string();
                assert!(err.contains("GLS output data nodes"), "{err}");
            })
            .expect("spawn")
            .join()
            .expect("the decode is bounded");
    }

    /// The host's answers at ten times each bound `encode` holds them to:
    /// nested 640 deep (bound 64) and a nat of 40,960 hex digits (bound
    /// 4,096), each refused by name on a small stack; and an output nested
    /// 640 deep, refused by `decode`.
    #[test]
    fn ten_times_each_wire_bound_is_refused_by_name() {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(|| {
                // Built by hand: `json!` would serialize `inner` again at every level.
                let deep = (0..640).fold(json!({"n": "1"}), |inner, _| {
                    J::Object([("a".to_string(), J::Array(vec![json!({"n": "0"}), inner]))].into_iter().collect())
                });
                let err = encode(&deep, 0).unwrap_err().to_string();
                assert!(err.contains("GLS input data nesting"), "{err}");
                std::mem::forget(deep);
                let wide = json!({"n": "f".repeat(40_960)});
                let err = encode(&wide, 0).unwrap_err().to_string();
                assert!(err.contains("GLS nat hexadecimal width"), "{err}");
                let nested = (0..640).fold(nat_big(1u32.into()), |inner, _| app(nat_big(0u32.into()), inner));
                let err = decode(&nested, 0).unwrap_err().to_string();
                assert!(err.contains("GLS output data nesting"), "{err}");
            })
            .expect("spawn")
            .join()
            .expect("each bound refuses on a small stack");
    }
}

#[cfg(test)]
mod spec_naming {
    use super::*;

    /// The module name a bare path gets is an argument callers already
    /// write (`--entry Demo.EffectStep.main`), so it has to be the name
    /// `tools/gls` derived, down to the lowercasing `str.capitalize()` does.
    #[test]
    fn a_bare_path_is_named_the_way_tools_gls_named_it() {
        assert_eq!(module_name_for(Path::new("gls/demo/effect-step.gls")), "Demo.EffectStep");
        assert_eq!(module_name_for(Path::new("cells/prioritization/gls/fold.gls")), "Fold");
        assert_eq!(module_name_for(Path::new("gls/protocol/admission.gls")), "Protocol.Admission");
        assert_eq!(module_name_for(Path::new("/tmp/wrapperCase.gls")), "Wrappercase");
    }

    /// `=` names a module only when what precedes it is not itself a source
    /// path — the rule that lets an absolute path carry an `=` in a
    /// directory name without being read as a module name.
    #[test]
    fn an_explicit_name_wins_unless_it_is_a_source_path() {
        assert_eq!(
            parse_spec("Conformance.Main=/tmp/w.gls"),
            ("Conformance.Main".to_string(), PathBuf::from("/tmp/w.gls"))
        );
        assert_eq!(
            parse_spec("gls/demo/effect-step.gls"),
            ("Demo.EffectStep".to_string(), PathBuf::from("gls/demo/effect-step.gls"))
        );
    }
}

/// The build set is closed over `use` and ordered before it is emitted, so the
/// three pieces that decide what lands in it — the scan, the path spelling, and
/// the sort — are checked without a compiler.
#[cfg(test)]
mod module_sets {
    use super::*;

    fn module(name: &str, deps: &[&str]) -> Module {
        Module {
            name: name.to_string(),
            path: PathBuf::from(format!("{name}.gls")),
            source: String::new(),
            deps: deps.iter().map(|dep| dep.to_string()).collect(),
        }
    }

    fn names(modules: &[Module]) -> Vec<&str> {
        modules.iter().map(|module| module.name.as_str()).collect()
    }

    /// Two spec entries bearing one name must refuse by name, never
    /// desynchronize the Kahn counts (debug underflow / release false-cycle).
    #[test]
    fn a_duplicate_module_name_is_refused_not_underflowed() {
        let set = vec![
            module("Core.Nat", &[]),
            module("Core.Nat", &[]),
            module("Core.Text", &["Core.Nat"]),
        ];
        let err = topo_sort(set).unwrap_err().to_string();
        assert!(
            err.contains("duplicate module in spec set: Core.Nat"),
            "{err}"
        );
    }

    /// Every `use` spelling the prelude and the corpus actually write, and the
    /// one declaration that must NOT read as a dependency: `external mod` names
    /// a jet, and treating it as one would send the closure hunting for a
    /// `Reaver/BPLAN.gls` that does not exist and never will.
    #[test]
    fn the_scan_reads_use_and_never_external_mod() {
        let source = "\
-- Core.Text over Core.Nat
use Core.Nat { Eq, add, is_zero }
use Core.Nat unqualified { add }
use Core.Text
use Generated.SeasonsGlanceDecoders unqualified {
  decode_season
}
external mod Reaver.BPLAN {
  eq : Nat → Nat → Nat
}
external mod Core.Text.Prim {
  text_len : Text → Nat
}
let main : Nat = 1
";
        assert_eq!(
            scan_use_deps(source),
            vec!["Core.Nat", "Core.Text", "Generated.SeasonsGlanceDecoders"]
        );
    }

    /// `module_name_for` CamelCases kebab path segments, so the closure has to
    /// undo that to find the file a discovered module lives in.
    #[test]
    fn a_module_name_recovers_its_kebab_path_spelling() {
        assert_eq!(kebab("Text"), "text");
        assert_eq!(kebab("PreludeImport"), "prelude-import");
        assert_eq!(kebab("SeasonsGlanceDecoders"), "seasons-glance-decoders");
    }

    /// The order the caller wrote survives when it already satisfies the `use`
    /// edges — every existing caller passes its specs dependencies-first, and
    /// the sort must be invisible to them.
    #[test]
    fn a_set_already_in_order_keeps_the_order_it_was_given() {
        let sorted = topo_sort(vec![
            module("Core.Nat", &[]),
            module("Core.Text", &["Core.Nat"]),
            module("App.Main", &["Core.Text"]),
        ])
        .unwrap();
        assert_eq!(names(&sorted), ["Core.Nat", "Core.Text", "App.Main"]);
    }

    /// A module discovered by the closure is appended AFTER the spec that
    /// named it, so without the sort it would load too late for the symbol it
    /// binds. This is the case the Python lane never had to handle.
    #[test]
    fn a_discovered_dependency_is_placed_before_its_dependent() {
        let sorted = topo_sort(vec![
            module("App.Main", &["Core.Text"]),
            module("Core.Text", &["Core.Nat"]),
            module("Core.Nat", &[]),
        ])
        .unwrap();
        assert_eq!(names(&sorted), ["Core.Nat", "Core.Text", "App.Main"]);
    }

    /// A dependency outside the set is not an ordering constraint. The closure
    /// has already refused the ones it could not find, so what survives here is
    /// a name the loader supplies — and a phantom edge would deadlock the sort
    /// into a false cycle.
    #[test]
    fn an_out_of_set_dependency_does_not_order_anything() {
        let sorted = topo_sort(vec![module("App.Main", &["Reaver.BPLAN"])]).unwrap();
        assert_eq!(names(&sorted), ["App.Main"]);
    }

    #[test]
    fn a_cycle_is_named_rather_than_dropped() {
        let err = topo_sort(vec![
            module("A", &["B"]),
            module("B", &["A"]),
            module("C", &[]),
        ])
        .unwrap_err()
        .to_string();
        assert!(err.contains("circular module dependency"), "{err}");
        assert!(err.contains('A') && err.contains('B'), "{err}");
        assert!(!err.contains('C'), "{err}");
    }
}

#[cfg(test)]
mod compiler_discovery {
    use super::*;

    fn file(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn checkout(root: &Path) {
        file(&root.join("Cargo.toml"), b"[workspace]\n");
        std::fs::create_dir_all(root.join("substrate/crates/platform/x0k-plan")).unwrap();
    }

    /// A foreign upstream seed used to win after the repository relocation.
    /// Discovery owns one checkout, including the failure when its seed is gone.
    #[test]
    fn owned_seed_wins_over_an_ancestor_seed_and_missing_owned_seed_refuses() {
        let scratch = tempfile::tempdir().unwrap();
        let foreign = scratch.path().join("gallowglass/compiler/dist/Compiler.plan");
        file(&foreign, b"foreign compiler");
        let root = scratch.path().join("owned");
        checkout(&root);
        let seed = root.join("third-party/gallowglass/compiler/dist/Compiler.plan");
        file(&seed, b"owned compiler");
        let nested = root.join("substrate/crates/platform/x0k-plan/src");
        std::fs::create_dir_all(&nested).unwrap();
        let found = locate_compiler(&nested, None).unwrap();
        assert_eq!(found, CompilerLocation { repo: root.clone(), seed: seed.clone() });
        assert_eq!(std::fs::read(&found.seed).unwrap(), b"owned compiler");
        std::fs::remove_file(&seed).unwrap();
        assert!(locate_compiler(&nested, None).unwrap_err().to_string()
            .contains("owned compiler seed is missing"));
        assert!(foreign.is_file(), "refusal preserves the unrelated compiler");
        assert!(locate_compiler(scratch.path(), None).is_err(),
            "an upstream directory alone is not an x0k checkout");
    }

    /// An explicit image can be outside the current checkout without moving
    /// that checkout's cache and module lookup to the foreign image's parent.
    #[test]
    fn explicit_seed_overrides_bytes_while_checkout_context_stays_owned() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path().join("owned");
        checkout(&root);
        let explicit = scratch.path().join("custom.plan");
        file(&explicit, b"explicit compiler");
        let found = locate_compiler(&root, Some(&explicit)).unwrap();
        assert_eq!(found, CompilerLocation { repo: root.clone(), seed: explicit.clone() });
        assert_eq!(std::fs::read(&found.seed).unwrap(), b"explicit compiler");
        let relative = Path::new("custom.plan");
        assert_eq!(locate_compiler(&root, Some(relative)).unwrap().seed, root.join(relative));
        let checkout_seed = root.join("third-party/gallowglass/compiler/dist/Compiler.plan");
        file(&checkout_seed, b"owned compiler");
        assert_eq!(locate_compiler(scratch.path(), Some(&checkout_seed)).unwrap().repo, root);
        assert_eq!(locate_compiler(scratch.path(), Some(&explicit)).unwrap().repo, scratch.path());
    }

    /// Both default module roots are in the same current checkout, and locate
    /// actual prelude/corpus names without an environment override.
    #[test]
    fn current_layout_module_roots_resolve_the_owned_sources() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path();
        let prelude = root.join("third-party/gallowglass/prelude/src");
        let corpus = root.join("substrate/crates/platform/gls");
        let text = prelude.join("Core/Text.gls");
        let nf = corpus.join("core/nf.gls");
        file(&text, b"-- owned text");
        file(&nf, b"-- owned nf");
        let roots = module_search_roots(root);
        assert!(roots.ends_with(&[prelude.clone(), corpus.clone()]));
        // Use the exact default suffix: tests do not alter global environment,
        // and an explicit operator module path can legitimately precede it.
        let defaults = &roots[roots.len() - 2..];
        assert_eq!(resolve_module("Core.Text", defaults), Some(text));
        assert_eq!(resolve_module("Core.Nf", defaults), Some(nf));
    }
}
