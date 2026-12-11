# Self-hosting gate fixtures

`*.expected.plan` is the output of the **reference** toolchain for the
matching `.gls` source under `gallowglass/tests/reaver/fixtures/`,
produced by:

    tools/build-self-host.sh <source>.gls --output <name>.expected.plan

run from `gallowglass/`. That drives the tracked `Compiler.plan` seed
under reaver, so the expected bytes come from upstream's own toolchain and
not from us.

Phase 5's gate is that `selfhost::compile` reproduces these bytes exactly.
Regenerate only when the seed changes — the upstream base moving, or a
divergence commit that changes what the emitter writes — and say so in the
commit; a regenerated expectation that nobody mentions is how a gate stops
being one.

Regenerated 2026-08-30 for the second reason: the law-name fix
(`gallowglass/FORK.md` divergence commit 4) writes a law's name as a bare
decimal rather than a quoted one, so every `(#law "N"` here became `(#law N`
and the file lost two bytes per law.

`text_prims.gls` is not an expectation — it is a SOURCE fixture, the cog
`selfhost::module_gate::the_text_primitives_answer_what_the_python_lane_answers`
compiles. It is here rather than inline in the doc because both lanes are run
over the same bytes: the recorded answer in that test is what

    python3 tools/gls eval Probe.Text=x0k-plan/tests/fixtures/selfhost/text_prims.gls \
      --entry Probe.Text.main --entry Probe.Text.rank --entry Probe.Text.attempt \
      --entry Probe.Text.unit_len --entry Probe.Text.absent

prints from this file, and re-deriving it is how the byte comparison is
repeated (`gallowglass/FORK.md`, divergence 12).

`bplan_intrinsics.gls` is a SOURCE fixture too, for
`selfhost::module_gate::every_reaver_bplan_intrinsic_lowers_as_the_python_lane_lowers`
(FORK.md divergence 15).
Its recorded answers are what

    tools/gls eval Probe.Bplan=substrate/crates/platform/x0k-plan/tests/fixtures/selfhost/bplan_intrinsics.gls \
      --entry Probe.Bplan.dec_8 --entry Probe.Bplan.cmp_3_5 --entry Probe.Bplan.cmp_5_3 \
      --entry Probe.Bplan.nat_is_nat --entry Probe.Bplan.app_is_app \
      --entry Probe.Bplan.spine_size --entry Probe.Bplan.head_pin --entry Probe.Bplan.inner_law

prints: the Python bootstrap's compile, evaluated by this crate.

`text_escapes.gls` is a SOURCE fixture for
`selfhost::module_gate::every_text_escape_reads_as_the_python_lane_reads_it`
(FORK.md divergence 16). Its recorded answers
are what

    tools/gls eval Probe.Escapes=substrate/crates/platform/x0k-plan/tests/fixtures/selfhost/text_escapes.gls \
      --entry Probe.Escapes.newline --entry Probe.Escapes.tab --entry Probe.Escapes.carriage \
      --entry Probe.Escapes.nul --entry Probe.Escapes.nul_len --entry Probe.Escapes.backslash \
      --entry Probe.Escapes.quote --entry Probe.Escapes.hex_a --entry Probe.Escapes.hex_len \
      --entry Probe.Escapes.embedded

prints: the Python bootstrap's compile, evaluated by this crate.

`top_level_binders.gls` is a SOURCE fixture for
`selfhost::module_gate::a_top_level_binder_is_inlined_as_the_python_lane_inlines_it`
(FORK.md divergence 18). Its recorded answers
are what

    tools/gls eval Probe.Binders=substrate/crates/platform/x0k-plan/tests/fixtures/selfhost/top_level_binders.gls \
      --entry Probe.Binders.from_app --entry Probe.Binders.from_law --entry Probe.Binders.from_global \
      --entry Probe.Binders.from_nat --entry Probe.Binders.from_under --entry Probe.Binders.from_match

prints: the Python bootstrap's compile, evaluated by this crate.
