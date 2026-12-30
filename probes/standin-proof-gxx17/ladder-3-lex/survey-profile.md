# Qualified placement survey on the Lex closure

## Single-reader measurements

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

| Reader | Survey s | Worker s | MacroExpansion barriers | Nonempty | observed_at | Hazard reports | Distinct keys |
|---|---:|---:|---:|---:|---:|---:|---:|
| SemaExpr.cpp | 120.695 | 120.672 | 484 | 484 | 1004 | 1003 | 1003 |
| ExprConstant.cpp | 11.144 | 11.139 | 28 | 28 | 78 | 78 | 78 |

| Reader | Not checked | Distinct refused keys | Repeated refusals | Reports after prior refusal | Calls saved |
|---|---:|---:|---:|---:|---:|
| SemaExpr.cpp | 0 | 0 | 0 | 0 | 0 |
| ExprConstant.cpp | 0 | 0 | 0 | 0 | 0 |

Times below are in seconds. The mean divides measured time by calls
to that function.

| Reader | Function | Calls | Total | Mean | Maximum |
|---|---|---:|---:|---:|---:|
| SemaExpr.cpp | `placement_admissible_with_options` | 1004 | 3.099468 | 0.003087120 | 0.012503736 |
| SemaExpr.cpp | `placement_hazards` | 1003 | 85.605591 | 0.085349542 | 0.159254957 |
| ExprConstant.cpp | `placement_admissible_with_options` | 78 | 0.018714 | 0.000239926 | 0.000650956 |
| ExprConstant.cpp | `placement_hazards` | 78 | 1.352603 | 0.017341070 | 0.034717595 |

| Reader | All findings | Mean per report | Maximum | Waived | Mean waived | Maximum waived |
|---|---:|---:|---:|---:|---:|---:|
| SemaExpr.cpp | 6,826,341 | 6,805.923 | 7,410 | 6,826,341 | 6,805.923 | 7,410 |
| ExprConstant.cpp | 97,599 | 1,251.269 | 2,864 | 97,599 | 1,251.269 | 2,864 |

- SemaExpr.cpp used `a5=allowlist:0 a6_observed_configurations=false scope=ObservedUnit`.
- ExprConstant.cpp used `a5=allowlist:0 a6_observed_configurations=false scope=ObservedUnit`.

### What the counters show

The original `SemaExpr.cpp` probe spent 85.606 of 120.695 seconds
(70.9%) inside `placement_hazards`. Each of the 1,003 calls asked
about a different key. The returned reports contained 6,826,341
findings in total, all waived. This counts appearances across reports.
It does not count unique findings across cuts. The fast reader returned
97,599 appearances in 78 reports. The slow reader therefore had both
more reports and more findings per report.

The option lines describe the first observed-scope query in each
qualified survey. A5 had an empty allowlist. A6 was off and the scope
was `ObservedUnit`. In the separate discovery pass, A6 was on and
A5 was in discovery mode. No discovery call requested a report.
The A6 retry at line 8634 is disabled for the qualified options.
The GDB evidence below separately records which caller lines were
visible on the earlier, uninstrumented build.

### Refused-key trial stopped

There was no refused key to reuse in either completed survey. I
stopped the trial after 15.55 seconds of the qualified phase and
removed the local instrumentation and cache change from the checkout.
The cancelled worker wrote no completed shard. There is no trial
speed or shard-equality result. Only the slow reader had GDB sampling.
For the fast reader the evidence is the complete instrumented survey.

## Single-reader counter method

I used a separate local release build of the same merge with counters
and a switch for the trial. I kept the tool changes local. Each
measurement ran with one database entry, a fresh store, the same
owned paths, the original compiler command, `--unobserved` for the
tree and empty steps. The worker sent counters to standard error.
No metric was added to the shard.

The survey clock is the qualified map phase's wall time. It includes
parsing and extracting the facts. Initial mapping and preparation of
placement assumptions ran before that clock started. I stopped the
driver after the qualified survey or at the 20-minute limit. The
single-reader placement evidence can differ from that of the full
database.

The admissibility timer covers only the observed-scope call in
`Unit::observed_at`. The report timer covers the whole call to
`kiln_driver::placement_hazards`, including work it performs internally.
I counted reports only when `hazard_keys.insert(key)` succeeded.
A refusal here means the report failed the consistency or evidence
check and the code removed the key. A repeat refusal is a removal of
a key already removed earlier in this unit. I counted every
`MacroExpansion` entry before the empty-range check.

## Single-reader profile

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

I isolated `SemaExpr.cpp` with its recorded compilation command and
all 914 owned paths. The single-reader database required
`--unobserved` for the rest of the tree. I used empty steps for this
probe. GDB sampled the busiest thread of the qualified survey worker
32 times, from 10.38 to 51.34 seconds after detecting that worker.
I stopped the probe after sampling. These are inclusive counts from
up to 36 frames per stack. Each named frame counts at most once per
stack. Counts overlap and exclude generic iterator and allocator
frames from the ranking.

| Product frame | Stacks |
|---|---:|
| `classify_macro_members::{closure#1}` | 24 |
| `macro_member_side` | 24 |
| `Unit::fact_placement_at` | 24 |
| `Unit::placement_at` | 24 |
| `Unit::observed_at` | 23 |
| `placement_hazards` | 19 |
| `placement_hazards_in` | 19 |
| `collect_config_scope_hazards` | 19 |
| `check_config_scope` | 10 |
| `check_config_scope::{closure#0}` | 10 |

In `slip_refactor/src/relocate/members.rs`, the classifier asks for
placement on both sides of each nonempty macro expansion barrier.
In `slip_kiln/src/parse.rs`, `observed_at` requests a hazard report
for a newly admitted cut key. Of the 19 samples in the configuration
scope collector, nine included `expand_child_instance_hazards` and
eight included `dedup_hazards_in_place`. Only one of all 32 samples
included `record_hazard`. This profile concerns one slow reader on
the merge. It cannot attribute the original run's elapsed time.

## What the sampled thread was doing

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

These sample numbers refer to the zero-based stacks below. Locations
are in Kiln's `placement/config_scope.rs` unless otherwise indicated.

| Under `dedup_hazards_in_place` | Samples | Leaf or innermost resolved operation |
|---|---|---|
| Hash-table entry, line 9494 | 15, 17, 18, 20 | `malloc` during table growth in `reserve_rehash_inner` |
| Payload equality, line 9495 | 9, 23 | `memcmp` on the A5 unknown provenance at `same_hazard_payload` line 9472 |
| End of loop, line 9501 | 10, 13 | `free` while dropping discarded data |

None of these eight samples was computing a hash or cloning the
opener site. The hash computation in sample 11 was in
`record_hazard`, outside deduplication.

| Under `expand_child_instance_hazards` | Samples | Leaf or innermost resolved operation |
|---|---|---|
| `provenance::placement`, line 9385 | 8, 21, 26, 28 | `site_of_directive_line` looking up a line, offset or trimmed end |
| `provenance::placement`, line 9385 | 22 | `realloc` during vector growth |
| `site_of_raising_loc`, line 9367 | 12, 25 | Allocate the owned name, look up the line |
| `site_of_cond`, line 9369 | 14, 19 | File and line lookup |

All nine stacks included `evaluate_instance_hazard`. None showed
`chain_arm_diagnostics`. Multiple nested child expansions count once
per sample.

Of ten stacks with `check_config_scope`, eight (7, 8, 14, 19, 21,
25, 26, 28) were at the first walk, `check(false, …)` on line 8625.
Zero were confirmed at the retry, `check(true, …)` on line 8634.
Two (12 and 22) had the caller at depth 26 and 32, beyond the 24
frames with source lines. Those could be either walk. A sample count
cannot establish how often the retry branch ran.

## Sampled stacks

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

Frames run from the sampled instruction toward its callers. Times
start at detection of the survey worker. Generic type arguments and
absolute addresses are omitted. The numeric labels are zero-based.

```text
00   +10.38 s
  00 kiln_sema::Sema::default_template_arg_in args.rs:3423
  01 kiln_sema::Sema::default_template_arg_impl args.rs:3153
  02 kiln_sema::Sema::checked_default_template_arg args.rs:3132
  03 kiln_sema::Sema::check_template_args_at args.rs:499
  04 kiln_sema::Sema::check_template_args args.rs:316
  05 kiln_sema::Sema::alias_template_type_with_availability class.rs:686
  06 kiln_sema::Sema::template_id actions.rs:2196
  07 kiln_sema::Sema::act_template_id_in_parse actions.rs:2086
  08 kiln_sema::Sema::act_template_id actions.rs:2052
  09 kiln_sema::templ::subst::Substituter::ty_node types.rs:873
  10 kiln_sema::templ::subst::Substituter::ty_with_use types.rs:229
  11 kiln_sema::templ::subst::Substituter::ty types.rs:192
  12 kiln_sema::templ::subst::Substituter::element_ty pack.rs:619
  13 kiln_sema::templ::subst::{impl#1}::expand_arg::{closure#0} mod.rs:1890
  14 kiln_sema::templ::subst::Substituter::expand_pattern_impl pack.rs:457
  15 kiln_sema::templ::subst::Substituter::expand_type_pattern pack.rs:357
  16 kiln_sema::templ::subst::Substituter::expand_arg mod.rs:1890
  17 kiln_sema::templ::subst::Substituter::args mod.rs:1836
  18 kiln_sema::templ::subst::Substituter::ty_node types.rs:838
  19 kiln_sema::templ::subst::Substituter::ty_with_use types.rs:229
  20 kiln_sema::templ::subst::Substituter::ty types.rs:192
  21 kiln_sema::templ::subst::Substituter::ret_ty decls.rs:1107
  22 kiln_sema::templ::subst::decls::{impl#0}::function_spec_signature::{closure#1}::{closure#0} decls.rs:1981
  23 kiln_sema::templ::subst::Substituter::with_written_scope mod.rs:636
  24 kiln_sema::templ::subst::decls::{impl#0}::function_spec_signature::{closure#1}
  25 core::result::Result::and_then
  26 kiln_sema::templ::subst::Substituter::function_spec_signature
  27 kiln_sema::templ::funcs::{impl#0}::get_function_spec_signature_inner::{closure#3}
  28 kiln_sema::Sema::setting_aside_uses_outside
  29 kiln_sema::Sema::in_inst_context
  30 kiln_sema::Sema::get_function_spec_signature_inner
  31 kiln_sema::Sema::get_function_spec_signature
  32 kiln_sema::templ::deduce_call::{impl#2}::deduce_spec_steps::{closure#38}
  33 kiln_sema::Sema::in_deduction_sfinae_frame
  34 kiln_sema::Sema::deduce_spec_steps
  35 kiln_sema::Sema::deduce_spec
01   +14.01 s
  00 core::option::Option::filter
  01 kiln_ast::written_refs::selcov::instantiation::pattern_chain written_refs_instantiation.rs:469
  02 kiln_ast::written_refs::selcov::instantiation::{impl#2}::seal_instantiation_record::{closure#0} written_refs_instantiation.rs:398
  03 kiln_ast::ast::Ast::seal_instantiation_record written_refs_instantiation.rs:403
  04 kiln_sema::Sema::finish_instantiation_verdict stack.rs:1018
  05 kiln_parse::finish_instantiation_verdict lib.rs:1011
  06 kiln_parse::finish_tu lib.rs:892
  07 kiln_parse::parse_preprocessed_with_state::{closure#0} lib.rs:779
  08 kiln_snap::timing::timed_part timing.rs:51
  09 kiln_parse::parse_preprocessed_with_state lib.rs:778
  10 kiln_driver::syntax_cmd::SyntaxJob::parse syntax_cmd.rs:595
  11 kiln_driver::syntax_cmd::SyntaxJob::run_hooked syntax_cmd.rs:894
  12 kiln_driver::front_end::run_here::{closure#4} front_end.rs:1740
  13 kiln_driver::front_end::prepare front_end.rs:1922
  14 kiln_driver::front_end::run_here front_end.rs:1717
  15 kiln_driver::front_end::run_unit_with_fixed_clock::{closure#0} front_end.rs:980
  16 kiln_driver::front_end::run_on_worker::{closure#1}::{closure#0} front_end.rs:1059
  17 std::sys::backtrace::__rust_begin_short_backtrace
  18 std::thread::lifecycle::spawn_unchecked::{closure#1}::{closure#0}
  19 core::panic::unwind_safe::{impl#25}::call_once
  20 std::panicking::catch_unwind::do_call
  21 std::panicking::catch_unwind
  22 std::panic::catch_unwind
  23 std::thread::lifecycle::spawn_unchecked::{closure#1}
  24 core::ops::function::FnOnce::call_once
  25 alloc::boxed::{impl#31}::call_once
  26 std::sys::thread::unix::{impl#2}::new::thread_start
  27 [libc address]
  28 [libc address]
02   +15.85 s
  00 slip_digest::walk::Walk::chain units.rs:2008
  01 slip_digest::units::outside_only units.rs:1001
  02 slip_digest::units::write units.rs:1277
  03 slip_digest::walk::write_queue walk.rs:2403
  04 slip_digest::walk::run_decided walk.rs:2127
  05 slip_digest::walk::run walk.rs:1764
  06 slip_digest::digest lib.rs:841
  07 slip_cli::worker::survey_walk::{closure#1} worker.rs:1080
  08 slip_digest::map::with_input map.rs:190
  09 slip_cli::worker::survey_walk worker.rs:1065
  10 slip_cli::worker::map_shard_survey::{closure#2}::{closure#1} worker.rs:1037
  11 core::bool::{impl#0}::then
  12 slip_cli::worker::map_shard_survey::{closure#2} worker.rs:1037
  13 slip_kiln::parse::parse_observer_hooked::{closure#1} parse.rs:1535
  14 kiln_driver::front_end::run_front_end::{closure#0} front_end.rs:906
  15 kiln_driver::front_end::run_here::{closure#0} front_end.rs:1704
  16 kiln_driver::front_end::Hooks::see front_end.rs:1216
  17 kiln_driver::syntax_cmd::SyntaxJob::after_parse syntax_cmd.rs:727
  18 kiln_driver::syntax_cmd::SyntaxJob::parse syntax_cmd.rs:615
  19 kiln_driver::syntax_cmd::SyntaxJob::run_hooked syntax_cmd.rs:894
  20 kiln_driver::front_end::run_here::{closure#4} front_end.rs:1740
  21 kiln_driver::front_end::prepare front_end.rs:1922
  22 kiln_driver::front_end::run_here front_end.rs:1717
  23 kiln_driver::front_end::run_unit_with_fixed_clock::{closure#0} front_end.rs:980
  24 kiln_driver::front_end::run_on_worker::{closure#1}::{closure#0}
  25 std::sys::backtrace::__rust_begin_short_backtrace
  26 std::thread::lifecycle::spawn_unchecked::{closure#1}::{closure#0}
  27 core::panic::unwind_safe::{impl#25}::call_once
  28 std::panicking::catch_unwind::do_call
  29 std::panicking::catch_unwind
  30 std::panic::catch_unwind
  31 std::thread::lifecycle::spawn_unchecked::{closure#1}
  32 core::ops::function::FnOnce::call_once
  33 alloc::boxed::{impl#31}::call_once
  34 std::sys::thread::unix::{impl#2}::new::thread_start
  35 [libc address]
03   +16.99 s
  00 core::ptr::copy_nonoverlapping
  01 hashbrown::raw::RawTableInner::resize_inner
  02 hashbrown::raw::RawTableInner::reserve_rehash_inner
  03 hashbrown::raw::RawTable::reserve_rehash
  04 hashbrown::raw::RawTable::reserve
  05 hashbrown::raw::RawTable::find_or_find_insert_index
  06 hashbrown::map::HashMap::find_or_find_insert_index
  07 hashbrown::map::HashMap::insert
  08 std::collections::hash::map::HashMap::insert
  09 slip_digest::walk::Walk::store_key_memo keys.rs:309
  10 slip_digest::walk::Walk::key_in keys.rs:429
  11 slip_digest::walk::Walk::key keys.rs:242
  12 slip_digest::walk::Walk::write_found_ref refs.rs:128
  13 slip_digest::walk::Walk::write_ref refs.rs:32
  14 slip_digest::operands::write_name_entry operands.rs:2105
  15 slip_digest::operands::finish operands.rs:2234
  16 slip_digest::demand::write_part demand.rs:227
  17 slip_digest::demand::write_resolved demand.rs:155
  18 slip_digest::demand::definition demand.rs:372
  19 slip_digest::demand::resolved_units demand.rs:132
  20 slip_digest::walk::write_queue walk.rs:2413
  21 slip_digest::walk::run_decided walk.rs:2127
  22 slip_digest::walk::run walk.rs:1764
  23 slip_digest::digest lib.rs:841
  24 slip_cli::worker::survey_walk::{closure#1}
  25 slip_digest::map::with_input
  26 slip_cli::worker::survey_walk
  27 slip_cli::worker::map_shard_survey::{closure#2}::{closure#1}
  28 core::bool::{impl#0}::then
  29 slip_cli::worker::map_shard_survey::{closure#2}
  30 slip_kiln::parse::parse_observer_hooked::{closure#1}
  31 kiln_driver::front_end::run_front_end::{closure#0}
  32 kiln_driver::front_end::run_here::{closure#0}
  33 kiln_driver::front_end::Hooks::see
  34 kiln_driver::syntax_cmd::SyntaxJob::after_parse
  35 kiln_driver::syntax_cmd::SyntaxJob::parse
04   +18.38 s
  00 slip_model::hash::g hash.rs:57
  01 slip_model::hash::round_with hash.rs:63
  02 slip_model::hash::compress_cv hash.rs:105
  03 slip_model::hash::ChunkState::update hash.rs:204
  04 slip_model::hash::Hasher::update hash.rs:308
  05 slip_model::hash::tagged_digest hash.rs:382
  06 slip_digest::stream::Stream::finish_unit stream.rs:684
  07 slip_digest::demand::write_part demand.rs:224
  08 slip_digest::demand::write_resolved demand.rs:155
  09 slip_digest::demand::definition demand.rs:372
  10 slip_digest::demand::resolved_units demand.rs:132
  11 slip_digest::walk::write_queue walk.rs:2413
  12 slip_digest::walk::run_decided walk.rs:2127
  13 slip_digest::walk::run walk.rs:1764
  14 slip_digest::digest lib.rs:841
  15 slip_cli::worker::survey_walk::{closure#1} worker.rs:1080
  16 slip_digest::map::with_input map.rs:190
  17 slip_cli::worker::survey_walk worker.rs:1065
  18 slip_cli::worker::map_shard_survey::{closure#2}::{closure#1} worker.rs:1037
  19 core::bool::{impl#0}::then
  20 slip_cli::worker::map_shard_survey::{closure#2} worker.rs:1037
  21 slip_kiln::parse::parse_observer_hooked::{closure#1} parse.rs:1535
  22 kiln_driver::front_end::run_front_end::{closure#0} front_end.rs:906
  23 kiln_driver::front_end::run_here::{closure#0} front_end.rs:1704
  24 kiln_driver::front_end::Hooks::see
  25 kiln_driver::syntax_cmd::SyntaxJob::after_parse
  26 kiln_driver::syntax_cmd::SyntaxJob::parse
  27 kiln_driver::syntax_cmd::SyntaxJob::run_hooked
  28 kiln_driver::front_end::run_here::{closure#4}
  29 kiln_driver::front_end::prepare
  30 kiln_driver::front_end::run_here
  31 kiln_driver::front_end::run_unit_with_fixed_clock::{closure#0}
  32 kiln_driver::front_end::run_on_worker::{closure#1}::{closure#0}
  33 std::sys::backtrace::__rust_begin_short_backtrace
  34 std::thread::lifecycle::spawn_unchecked::{closure#1}::{closure#0}
  35 core::panic::unwind_safe::{impl#25}::call_once
05   +19.52 s
  00 core::ptr::write
  01 alloc::vec::{impl#21}::extend_trusted::{closure#0}
  02 core::iter::traits::iterator::Iterator::for_each::call::{closure#0}
  03 core::iter::traits::iterator::Iterator::fold
  04 core::iter::traits::iterator::Iterator::for_each
  05 alloc::vec::Vec::extend_trusted
  06 alloc::vec::spec_extend::{impl#1}::spec_extend
  07 alloc::vec::spec_from_iter_nested::{impl#1}::from_iter
  08 alloc::vec::spec_from_iter::{impl#0}::from_iter
  09 alloc::vec::{impl#16}::from_iter
  10 core::iter::traits::iterator::Iterator::collect
  11 slip_digest::units::multi_runs units.rs:1813
  12 slip_digest::walk::run_decided walk.rs:2182
  13 slip_digest::walk::run walk.rs:1764
  14 slip_digest::digest lib.rs:841
  15 slip_cli::worker::survey_walk::{closure#1} worker.rs:1080
  16 slip_digest::map::with_input map.rs:190
  17 slip_cli::worker::survey_walk worker.rs:1065
  18 slip_cli::worker::map_shard_survey::{closure#2}::{closure#1} worker.rs:1037
  19 core::bool::{impl#0}::then
  20 slip_cli::worker::map_shard_survey::{closure#2} worker.rs:1037
  21 slip_kiln::parse::parse_observer_hooked::{closure#1} parse.rs:1535
  22 kiln_driver::front_end::run_front_end::{closure#0} front_end.rs:906
  23 kiln_driver::front_end::run_here::{closure#0} front_end.rs:1704
  24 kiln_driver::front_end::Hooks::see
  25 kiln_driver::syntax_cmd::SyntaxJob::after_parse
  26 kiln_driver::syntax_cmd::SyntaxJob::parse
  27 kiln_driver::syntax_cmd::SyntaxJob::run_hooked
  28 kiln_driver::front_end::run_here::{closure#4}
  29 kiln_driver::front_end::prepare
  30 kiln_driver::front_end::run_here
  31 kiln_driver::front_end::run_unit_with_fixed_clock::{closure#0}
  32 kiln_driver::front_end::run_on_worker::{closure#1}::{closure#0}
  33 std::sys::backtrace::__rust_begin_short_backtrace
  34 std::thread::lifecycle::spawn_unchecked::{closure#1}::{closure#0}
  35 core::panic::unwind_safe::{impl#25}::call_once
06   +20.66 s
  00 kiln_ast::decl::DeclNode::ctx decl.rs:705
  01 slip_digest::units::in_templated_body units.rs:964
  02 slip_digest::units::{impl#9}::first_read::{closure#0} units.rs:1934
  03 slip_digest::units::{impl#9}::first_read::{closure#1}::{closure#0} units.rs:1939
  04 core::iter::traits::iterator::Iterator::find::check::{closure#0}
  05 core::iter::adapters::copied::copy_try_fold::{closure#0}
  06 core::iter::traits::iterator::Iterator::try_fold
  07 core::iter::adapters::copied::{impl#1}::try_fold
  08 core::iter::traits::iterator::Iterator::find
  09 slip_digest::units::{impl#9}::first_read::{closure#1} units.rs:1939
  10 slip_digest::walk::Walk::first_read units.rs:1942
  11 slip_digest::walk::Walk::representative units.rs:1927
  12 slip_digest::walk::Walk::is_program_wide owned.rs:603
  13 slip_digest::own_lists::candidate own_lists.rs:234
  14 slip_digest::own_lists::lists own_lists.rs:151
  15 slip_digest::walk::run_decided walk.rs:2233
  16 slip_digest::walk::run walk.rs:1764
  17 slip_digest::digest lib.rs:841
  18 slip_cli::worker::survey_walk::{closure#1} worker.rs:1080
  19 slip_digest::map::with_input map.rs:190
  20 slip_cli::worker::survey_walk worker.rs:1065
  21 slip_cli::worker::map_shard_survey::{closure#2}::{closure#1} worker.rs:1037
  22 core::bool::{impl#0}::then
  23 slip_cli::worker::map_shard_survey::{closure#2} worker.rs:1037
  24 slip_kiln::parse::parse_observer_hooked::{closure#1}
  25 kiln_driver::front_end::run_front_end::{closure#0}
  26 kiln_driver::front_end::run_here::{closure#0}
  27 kiln_driver::front_end::Hooks::see
  28 kiln_driver::syntax_cmd::SyntaxJob::after_parse
  29 kiln_driver::syntax_cmd::SyntaxJob::parse
  30 kiln_driver::syntax_cmd::SyntaxJob::run_hooked
  31 kiln_driver::front_end::run_here::{closure#4}
  32 kiln_driver::front_end::prepare
  33 kiln_driver::front_end::run_here
  34 kiln_driver::front_end::run_unit_with_fixed_clock::{closure#0}
  35 kiln_driver::front_end::run_on_worker::{closure#1}::{closure#0}
07   +22.72 s
  00 core::iter::traits::iterator::Iterator::try_fold
  01 core::iter::traits::iterator::Iterator::any
  02 core::str::pattern::simd_contains
  03 core::str::pattern::{impl#31}::is_contained_in
  04 core::str::{impl#0}::contains
  05 kiln_driver::placement::config_scope::inspect_string_for_pragma_macro config_scope.rs:14888
  06 kiln_driver::placement::config_scope::lex_user_instance config_scope.rs:12440
  07 kiln_driver::placement::config_scope::ConfigScopeIndex::build config_scope.rs:7280
  08 kiln_driver::placement::config_scope::a7::scope::{closure#0} a7.rs:53
  09 std::sync::once_lock::{impl#0}::get_or_init::{closure#0}
  10 std::sync::once_lock::{impl#0}::initialize::{closure#0}
  11 std::sync::once::{impl#2}::call_once_force::{closure#0}
  12 std::sys::sync::once::futex::Once::call
  13 std::sync::once::Once::call_once_force
  14 std::sync::once_lock::OnceLock::initialize
  15 std::sync::once_lock::OnceLock::get_or_try_init
  16 std::sync::once_lock::OnceLock::get_or_init
  17 kiln_driver::placement::config_scope::a7::scope a7.rs:53
  18 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8607
  19 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  20 kiln_driver::placement::config_scope::check_config_scope_with_exemptions config_scope.rs:8491
  21 kiln_driver::placement::placement_admissible_in_with_evidence_and_base placement.rs:1604
  22 kiln_driver::placement::placement_admissible_in_with_options placement.rs:1345
  23 kiln_driver::placement::placement_admissible_with_options placement.rs:1328
  24 slip_kiln::parse::Unit::placement_at
  25 slip_kiln::parse::Unit::fact_placement_at
  26 slip_refactor::relocate::members::macro_member_side
  27 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  28 core::ops::function::impls::{impl#3}::call_mut
  29 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  30 core::iter::traits::iterator::Iterator::try_fold
  31 core::iter::traits::iterator::Iterator::find_map
  32 core::iter::adapters::filter_map::{impl#2}::next
  33 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  34 alloc::vec::spec_from_iter::{impl#0}::from_iter
  35 alloc::vec::{impl#16}::from_iter
08   +24.21 s
  00 core::slice::{impl#0}::binary_search_by
  01 core::slice::{impl#0}::partition_point
  02 kiln_source::manager::line_col_in manager.rs:3647
  03 kiln_source::manager::SourceManager::line_col manager.rs:3025
  04 kiln_driver::placement::config_scope::site_of_directive_line config_scope.rs:9104
  05 kiln_driver::placement::config_scope::provenance::placement provenance.rs:281
  06 kiln_driver::placement::config_scope::evaluate_instance_hazard::{closure#13} config_scope.rs:9385
  07 core::option::Option::map_or_else
  08 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9385
  09 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  10 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  11 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  12 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  13 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  14 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  15 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  16 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  17 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  18 kiln_driver::placement::placement_hazards_in placement.rs:1424
  19 kiln_driver::placement::placement_hazards placement.rs:1365
  20 slip_kiln::parse::Unit::observed_at parse.rs:983
  21 slip_kiln::parse::Unit::placement_at parse.rs:941
  22 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  23 slip_refactor::relocate::members::macro_member_side members.rs:253
  24 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  25 core::ops::function::impls::{impl#3}::call_mut
  26 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  27 core::iter::traits::iterator::Iterator::try_fold
  28 core::iter::traits::iterator::Iterator::find_map
  29 core::iter::adapters::filter_map::{impl#2}::next
  30 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  31 alloc::vec::spec_from_iter::{impl#0}::from_iter
  32 alloc::vec::{impl#16}::from_iter
  33 core::iter::traits::iterator::Iterator::collect
  34 alloc::collections::btree::set::{impl#15}::from_iter
  35 core::iter::traits::iterator::Iterator::collect
09   +25.35 s
  00 memcmp
  01 core::slice::cmp::{impl#5}::equal_same_length
  02 core::slice::cmp::{impl#0}::eq
  03 alloc::vec::partial_eq::{impl#0}::eq
  04 alloc::string::{impl#81}::eq
  05 kiln_driver::placement::{impl#146}::eq placement.rs:675
  06 core::cmp::PartialEq::ne
  07 core::slice::cmp::{impl#4}::equal_same_length
  08 core::slice::cmp::{impl#0}::eq
  09 alloc::vec::partial_eq::{impl#0}::eq
  10 kiln_driver::placement::{impl#164}::eq placement.rs:697
  11 core::cmp::PartialEq::ne
  12 core::slice::cmp::{impl#4}::equal_same_length
  13 core::slice::cmp::{impl#0}::eq
  14 alloc::vec::partial_eq::{impl#0}::eq
  15 kiln_driver::placement::config_scope::same_hazard_payload config_scope.rs:9472
  16 kiln_driver::placement::config_scope::dedup_hazards_in_place::{closure#0} config_scope.rs:9495
  17 core::slice::iter::{impl#171}::any
  18 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9495
  19 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  20 kiln_driver::placement::placement_hazards_in placement.rs:1424
  21 kiln_driver::placement::placement_hazards placement.rs:1365
  22 slip_kiln::parse::Unit::observed_at parse.rs:983
  23 slip_kiln::parse::Unit::placement_at parse.rs:941
  24 slip_kiln::parse::Unit::fact_placement_at
  25 slip_refactor::relocate::members::macro_member_side
  26 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  27 core::ops::function::impls::{impl#3}::call_mut
  28 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  29 core::iter::traits::iterator::Iterator::try_fold
  30 core::iter::traits::iterator::Iterator::find_map
  31 core::iter::adapters::filter_map::{impl#2}::next
  32 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  33 alloc::vec::spec_from_iter::{impl#0}::from_iter
  34 alloc::vec::{impl#16}::from_iter
  35 core::iter::traits::iterator::Iterator::collect
10   +26.49 s
  00 [libc address]
  01 free
  02 std::sys::alloc::unix::{impl#0}::dealloc
  03 std::alloc::__default_lib_allocator::__rdl_dealloc
  04 alloc::alloc::dealloc
  05 alloc::alloc::Global::deallocate_impl_runtime
  06 alloc::alloc::Global::deallocate_impl
  07 alloc::alloc::{impl#1}::deallocate
  08 alloc::raw_vec::RawVecInner::deallocate
  09 alloc::raw_vec::{impl#3}::drop
  10 core::ptr::drop_in_place
  11 core::ptr::drop_in_place
  12 core::ptr::drop_in_place
  13 core::ptr::drop_in_place
  14 core::ptr::drop_in_place
  15 alloc::vec::{impl#26}::drop
  16 core::ptr::drop_in_place
  17 core::ptr::drop_in_place
  18 core::ptr::drop_in_place
  19 alloc::vec::{impl#26}::drop
  20 core::ptr::drop_in_place
  21 core::ptr::drop_in_place
  22 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9501
  23 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  24 kiln_driver::placement::placement_hazards_in
  25 kiln_driver::placement::placement_hazards
  26 slip_kiln::parse::Unit::observed_at
  27 slip_kiln::parse::Unit::placement_at
  28 slip_kiln::parse::Unit::fact_placement_at
  29 slip_refactor::relocate::members::macro_member_side
  30 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  31 core::ops::function::impls::{impl#3}::call_mut
  32 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  33 core::iter::traits::iterator::Iterator::try_fold
  34 core::iter::traits::iterator::Iterator::find_map
  35 core::iter::adapters::filter_map::{impl#2}::next
11   +27.82 s
  00 kiln_source::fx::FxHasher::add fx.rs:22
  01 kiln_source::fx::{impl#1}::write fx.rs:31
  02 core::hash::Hasher::write_str
  03 core::hash::impls::{impl#2}::hash
  04 alloc::string::{impl#30}::hash
  05 kiln_driver::placement::{impl#181}::hash placement.rs:733
  06 core::hash::Hash::hash_slice
  07 core::hash::impls::{impl#4}::hash
  08 alloc::vec::{impl#13}::hash
  09 kiln_driver::placement::unit_scope::{impl#27}::hash unit_scope.rs:51
  10 core::option::{impl#56}::hash
  11 kiln_driver::placement::unit_scope::{impl#69}::hash unit_scope.rs:146
  12 core::hash::impls::{impl#5}::hash
  13 core::option::{impl#56}::hash
  14 core::hash::impls::{impl#23}::hash
  15 slip_kiln::placement_checks::Finding::hash placement_checks.rs:362
  16 slip_kiln::placement_checks::record_hazard placement_checks.rs:412
  17 slip_kiln::parse::Unit::observed_at parse.rs:996
  18 slip_kiln::parse::Unit::placement_at parse.rs:941
  19 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  20 slip_refactor::relocate::members::macro_member_side members.rs:253
  21 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  22 core::ops::function::impls::{impl#3}::call_mut
  23 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  24 core::iter::traits::iterator::Iterator::try_fold
  25 core::iter::traits::iterator::Iterator::find_map
  26 core::iter::adapters::filter_map::{impl#2}::next
  27 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  28 alloc::vec::spec_from_iter::{impl#0}::from_iter
  29 alloc::vec::{impl#16}::from_iter
  30 core::iter::traits::iterator::Iterator::collect
  31 alloc::collections::btree::set::{impl#15}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 slip_refactor::relocate::members::classify_macro_members
  34 slip_refactor::relocate::members::collect
  35 slip_refactor::relocate::extract_with_declarations
12   +28.95 s
  00 [libc address]
  01 malloc
  02 std::sys::alloc::unix::{impl#0}::alloc
  03 std::alloc::__default_lib_allocator::__rdl_alloc
  04 alloc::alloc::alloc
  05 alloc::alloc::Global::alloc_impl_runtime
  06 alloc::alloc::Global::alloc_impl
  07 alloc::alloc::{impl#1}::allocate
  08 alloc::raw_vec::RawVecInner::try_allocate_in
  09 alloc::raw_vec::RawVecInner::with_capacity_in
  10 alloc::raw_vec::RawVec::with_capacity_in
  11 alloc::vec::Vec::with_capacity_in
  12 alloc::slice::{impl#0}::to_vec_in::{impl#1}::to_vec
  13 alloc::slice::{impl#0}::to_vec_in
  14 alloc::slice::{impl#0}::to_vec
  15 alloc::slice::{impl#9}::to_owned
  16 alloc::str::{impl#4}::to_owned
  17 kiln_driver::placement::config_scope::site_of_raising_loc config_scope.rs:9141
  18 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9367
  19 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  20 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  21 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  22 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  23 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  24 kiln_driver::placement::config_scope::check_index
  25 kiln_driver::placement::config_scope::check_config_scope::{closure#0}
  26 kiln_driver::placement::config_scope::check_config_scope
  27 kiln_driver::placement::config_scope::collect_config_scope_hazards
  28 kiln_driver::placement::placement_hazards_in
  29 kiln_driver::placement::placement_hazards
  30 slip_kiln::parse::Unit::observed_at
  31 slip_kiln::parse::Unit::placement_at
  32 slip_kiln::parse::Unit::fact_placement_at
  33 slip_refactor::relocate::members::macro_member_side
  34 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  35 core::ops::function::impls::{impl#3}::call_mut
13   +30.09 s
  00 free
  01 std::sys::alloc::unix::{impl#0}::dealloc
  02 std::alloc::__default_lib_allocator::__rdl_dealloc
  03 alloc::alloc::dealloc
  04 alloc::alloc::Global::deallocate_impl_runtime
  05 alloc::alloc::Global::deallocate_impl
  06 alloc::alloc::{impl#1}::deallocate
  07 alloc::raw_vec::RawVecInner::deallocate
  08 alloc::raw_vec::{impl#3}::drop
  09 core::ptr::drop_in_place
  10 core::ptr::drop_in_place
  11 core::ptr::drop_in_place
  12 core::ptr::drop_in_place
  13 core::ptr::drop_in_place
  14 alloc::vec::{impl#26}::drop
  15 core::ptr::drop_in_place
  16 core::ptr::drop_in_place
  17 core::ptr::drop_in_place
  18 alloc::vec::{impl#26}::drop
  19 core::ptr::drop_in_place
  20 core::ptr::drop_in_place
  21 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9501
  22 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  23 kiln_driver::placement::placement_hazards_in placement.rs:1424
  24 kiln_driver::placement::placement_hazards
  25 slip_kiln::parse::Unit::observed_at
  26 slip_kiln::parse::Unit::placement_at
  27 slip_kiln::parse::Unit::fact_placement_at
  28 slip_refactor::relocate::members::macro_member_side
  29 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  30 core::ops::function::impls::{impl#3}::call_mut
  31 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  32 core::iter::traits::iterator::Iterator::try_fold
  33 core::iter::traits::iterator::Iterator::find_map
  34 core::iter::adapters::filter_map::{impl#2}::next
  35 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
14   +31.23 s
  00 kiln_source::arena::AppendVec::get arena.rs:67
  01 kiln_source::manager::SourceManager::file manager.rs:2759
  02 kiln_source::manager::SourceManager::find_file manager.rs:2977
  03 kiln_source::manager::SourceManager::line_col manager.rs:3020
  04 kiln_driver::placement::config_scope::site_of_cond config_scope.rs:9084
  05 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9369
  06 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  07 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  08 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  09 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  10 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  11 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  12 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  13 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  14 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  15 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  16 kiln_driver::placement::placement_hazards_in placement.rs:1424
  17 kiln_driver::placement::placement_hazards placement.rs:1365
  18 slip_kiln::parse::Unit::observed_at parse.rs:983
  19 slip_kiln::parse::Unit::placement_at parse.rs:941
  20 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  21 slip_refactor::relocate::members::macro_member_side members.rs:253
  22 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:193
  23 core::ops::function::impls::{impl#3}::call_mut
  24 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  25 core::iter::traits::iterator::Iterator::try_fold
  26 core::iter::traits::iterator::Iterator::find_map
  27 core::iter::adapters::filter_map::{impl#2}::next
  28 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  29 alloc::vec::spec_from_iter::{impl#0}::from_iter
  30 alloc::vec::{impl#16}::from_iter
  31 core::iter::traits::iterator::Iterator::collect
  32 alloc::collections::btree::set::{impl#15}::from_iter
  33 core::iter::traits::iterator::Iterator::collect
  34 slip_refactor::relocate::members::classify_macro_members
  35 slip_refactor::relocate::members::collect
15   +32.64 s
  00 [libc address]
  01 [libc address]
  02 malloc
  03 std::sys::alloc::unix::{impl#0}::alloc
  04 std::alloc::__default_lib_allocator::__rdl_alloc
  05 alloc::alloc::alloc
  06 alloc::alloc::Global::alloc_impl_runtime
  07 alloc::alloc::Global::alloc_impl
  08 alloc::alloc::{impl#1}::allocate
  09 hashbrown::raw::alloc::inner::do_alloc
  10 hashbrown::raw::RawTableInner::new_uninitialized
  11 hashbrown::raw::RawTableInner::fallible_with_capacity
  12 hashbrown::raw::RawTableInner::prepare_resize
  13 hashbrown::raw::RawTableInner::resize_inner
  14 hashbrown::raw::RawTableInner::reserve_rehash_inner
  15 hashbrown::raw::RawTable::reserve_rehash
  16 hashbrown::raw::RawTable::reserve
  17 hashbrown::map::HashMap::reserve
  18 hashbrown::map::HashMap::rustc_entry
  19 std::collections::hash::map::HashMap::entry
  20 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9494
  21 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  22 kiln_driver::placement::placement_hazards_in placement.rs:1424
  23 kiln_driver::placement::placement_hazards placement.rs:1365
  24 slip_kiln::parse::Unit::observed_at
  25 slip_kiln::parse::Unit::placement_at
  26 slip_kiln::parse::Unit::fact_placement_at
  27 slip_refactor::relocate::members::macro_member_side
  28 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  29 core::ops::function::impls::{impl#3}::call_mut
  30 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  31 core::iter::traits::iterator::Iterator::try_fold
  32 core::iter::traits::iterator::Iterator::find_map
  33 core::iter::adapters::filter_map::{impl#2}::next
  34 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  35 alloc::vec::spec_from_iter::{impl#0}::from_iter
16   +33.79 s
  00 [libc address]
  01 free
  02 std::sys::alloc::unix::{impl#0}::dealloc
  03 std::alloc::__default_lib_allocator::__rdl_dealloc
  04 alloc::alloc::dealloc
  05 alloc::alloc::Global::deallocate_impl_runtime
  06 alloc::alloc::Global::deallocate_impl
  07 alloc::alloc::{impl#1}::deallocate
  08 alloc::raw_vec::RawVecInner::deallocate
  09 alloc::raw_vec::{impl#3}::drop
  10 core::ptr::drop_in_place
  11 core::ptr::drop_in_place
  12 core::ptr::drop_in_place
  13 core::ptr::drop_in_place
  14 core::ptr::drop_in_place
  15 alloc::vec::{impl#26}::drop
  16 core::ptr::drop_in_place
  17 core::ptr::drop_in_place
  18 core::ptr::drop_in_place
  19 alloc::vec::{impl#26}::drop
  20 core::ptr::drop_in_place
  21 core::ptr::drop_in_place
  22 slip_kiln::parse::Unit::observed_at parse.rs:1003
  23 slip_kiln::parse::Unit::placement_at parse.rs:941
  24 slip_kiln::parse::Unit::fact_placement_at
  25 slip_refactor::relocate::members::macro_member_side
  26 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  27 core::ops::function::impls::{impl#3}::call_mut
  28 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  29 core::iter::traits::iterator::Iterator::try_fold
  30 core::iter::traits::iterator::Iterator::find_map
  31 core::iter::adapters::filter_map::{impl#2}::next
  32 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  33 alloc::vec::spec_from_iter::{impl#0}::from_iter
  34 alloc::vec::{impl#16}::from_iter
  35 core::iter::traits::iterator::Iterator::collect
17   +34.93 s
  00 [libc address]
  01 [libc address]
  02 malloc
  03 std::sys::alloc::unix::{impl#0}::alloc
  04 std::alloc::__default_lib_allocator::__rdl_alloc
  05 alloc::alloc::alloc
  06 alloc::alloc::Global::alloc_impl_runtime
  07 alloc::alloc::Global::alloc_impl
  08 alloc::alloc::{impl#1}::allocate
  09 hashbrown::raw::alloc::inner::do_alloc
  10 hashbrown::raw::RawTableInner::new_uninitialized
  11 hashbrown::raw::RawTableInner::fallible_with_capacity
  12 hashbrown::raw::RawTableInner::prepare_resize
  13 hashbrown::raw::RawTableInner::resize_inner
  14 hashbrown::raw::RawTableInner::reserve_rehash_inner
  15 hashbrown::raw::RawTable::reserve_rehash
  16 hashbrown::raw::RawTable::reserve
  17 hashbrown::map::HashMap::reserve
  18 hashbrown::map::HashMap::rustc_entry
  19 std::collections::hash::map::HashMap::entry
  20 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9494
  21 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  22 kiln_driver::placement::placement_hazards_in placement.rs:1424
  23 kiln_driver::placement::placement_hazards placement.rs:1365
  24 slip_kiln::parse::Unit::observed_at
  25 slip_kiln::parse::Unit::placement_at
  26 slip_kiln::parse::Unit::fact_placement_at
  27 slip_refactor::relocate::members::macro_member_side
  28 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  29 core::ops::function::impls::{impl#3}::call_mut
  30 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  31 core::iter::traits::iterator::Iterator::try_fold
  32 core::iter::traits::iterator::Iterator::find_map
  33 core::iter::adapters::filter_map::{impl#2}::next
  34 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  35 alloc::vec::spec_from_iter::{impl#0}::from_iter
18   +36.07 s
  00 [libc address]
  01 malloc
  02 std::sys::alloc::unix::{impl#0}::alloc
  03 std::alloc::__default_lib_allocator::__rdl_alloc
  04 alloc::alloc::alloc
  05 alloc::alloc::Global::alloc_impl_runtime
  06 alloc::alloc::Global::alloc_impl
  07 alloc::alloc::{impl#1}::allocate
  08 hashbrown::raw::alloc::inner::do_alloc
  09 hashbrown::raw::RawTableInner::new_uninitialized
  10 hashbrown::raw::RawTableInner::fallible_with_capacity
  11 hashbrown::raw::RawTableInner::prepare_resize
  12 hashbrown::raw::RawTableInner::resize_inner
  13 hashbrown::raw::RawTableInner::reserve_rehash_inner
  14 hashbrown::raw::RawTable::reserve_rehash
  15 hashbrown::raw::RawTable::reserve
  16 hashbrown::map::HashMap::reserve
  17 hashbrown::map::HashMap::rustc_entry
  18 std::collections::hash::map::HashMap::entry
  19 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9494
  20 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  21 kiln_driver::placement::placement_hazards_in placement.rs:1424
  22 kiln_driver::placement::placement_hazards placement.rs:1365
  23 slip_kiln::parse::Unit::observed_at parse.rs:983
  24 slip_kiln::parse::Unit::placement_at
  25 slip_kiln::parse::Unit::fact_placement_at
  26 slip_refactor::relocate::members::macro_member_side
  27 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  28 core::ops::function::impls::{impl#3}::call_mut
  29 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  30 core::iter::traits::iterator::Iterator::try_fold
  31 core::iter::traits::iterator::Iterator::find_map
  32 core::iter::adapters::filter_map::{impl#2}::next
  33 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  34 alloc::vec::spec_from_iter::{impl#0}::from_iter
  35 alloc::vec::{impl#16}::from_iter
19   +37.21 s
  00 kiln_source::arena::AppendVec::get arena.rs:67
  01 kiln_source::manager::{impl#24}::find_range::{closure#0} manager.rs:2987
  02 kiln_source::manager::SourceManager::find_range manager.rs:2991
  03 kiln_source::manager::SourceManager::find_file manager.rs:2976
  04 kiln_source::manager::SourceManager::line_col manager.rs:3020
  05 kiln_driver::placement::config_scope::site_of_cond config_scope.rs:9084
  06 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9369
  07 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  08 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  09 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  10 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  11 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  12 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  13 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  14 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  15 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  16 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  17 kiln_driver::placement::placement_hazards_in placement.rs:1424
  18 kiln_driver::placement::placement_hazards placement.rs:1365
  19 slip_kiln::parse::Unit::observed_at parse.rs:983
  20 slip_kiln::parse::Unit::placement_at parse.rs:941
  21 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  22 slip_refactor::relocate::members::macro_member_side members.rs:253
  23 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  24 core::ops::function::impls::{impl#3}::call_mut
  25 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  26 core::iter::traits::iterator::Iterator::try_fold
  27 core::iter::traits::iterator::Iterator::find_map
  28 core::iter::adapters::filter_map::{impl#2}::next
  29 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  30 alloc::vec::spec_from_iter::{impl#0}::from_iter
  31 alloc::vec::{impl#16}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 alloc::collections::btree::set::{impl#15}::from_iter
  34 core::iter::traits::iterator::Iterator::collect
  35 slip_refactor::relocate::members::classify_macro_members
20   +38.35 s
  00 [libc address]
  01 [libc address]
  02 [libc address]
  03 malloc
  04 std::sys::alloc::unix::{impl#0}::alloc
  05 std::alloc::__default_lib_allocator::__rdl_alloc
  06 alloc::alloc::alloc
  07 alloc::alloc::Global::alloc_impl_runtime
  08 alloc::alloc::Global::alloc_impl
  09 alloc::alloc::{impl#1}::allocate
  10 hashbrown::raw::alloc::inner::do_alloc
  11 hashbrown::raw::RawTableInner::new_uninitialized
  12 hashbrown::raw::RawTableInner::fallible_with_capacity
  13 hashbrown::raw::RawTableInner::prepare_resize
  14 hashbrown::raw::RawTableInner::resize_inner
  15 hashbrown::raw::RawTableInner::reserve_rehash_inner
  16 hashbrown::raw::RawTable::reserve_rehash
  17 hashbrown::raw::RawTable::reserve
  18 hashbrown::map::HashMap::reserve
  19 hashbrown::map::HashMap::rustc_entry
  20 std::collections::hash::map::HashMap::entry
  21 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9494
  22 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  23 kiln_driver::placement::placement_hazards_in placement.rs:1424
  24 kiln_driver::placement::placement_hazards
  25 slip_kiln::parse::Unit::observed_at
  26 slip_kiln::parse::Unit::placement_at
  27 slip_kiln::parse::Unit::fact_placement_at
  28 slip_refactor::relocate::members::macro_member_side
  29 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  30 core::ops::function::impls::{impl#3}::call_mut
  31 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  32 core::iter::traits::iterator::Iterator::try_fold
  33 core::iter::traits::iterator::Iterator::find_map
  34 core::iter::adapters::filter_map::{impl#2}::next
  35 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
21   +39.49 s
  00 core::slice::{impl#0}::partition_point::{closure#0}
  01 core::slice::{impl#0}::binary_search_by
  02 core::slice::{impl#0}::partition_point
  03 kiln_source::arena::AppendVec::partition_point arena.rs:95
  04 kiln_source::manager::SourceManager::find_range manager.rs:3001
  05 kiln_source::manager::SourceManager::find_file manager.rs:2976
  06 kiln_source::manager::SourceManager::offset_of manager.rs:2949
  07 kiln_driver::placement::config_scope::site_of_directive_line config_scope.rs:9093
  08 kiln_driver::placement::config_scope::provenance::placement provenance.rs:281
  09 kiln_driver::placement::config_scope::evaluate_instance_hazard::{closure#13} config_scope.rs:9385
  10 core::option::Option::map_or_else
  11 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9385
  12 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  13 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  14 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  15 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  16 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  17 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  18 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  19 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  20 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  21 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  22 kiln_driver::placement::placement_hazards_in placement.rs:1424
  23 kiln_driver::placement::placement_hazards placement.rs:1365
  24 slip_kiln::parse::Unit::observed_at
  25 slip_kiln::parse::Unit::placement_at
  26 slip_kiln::parse::Unit::fact_placement_at
  27 slip_refactor::relocate::members::macro_member_side
  28 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  29 core::ops::function::impls::{impl#3}::call_mut
  30 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  31 core::iter::traits::iterator::Iterator::try_fold
  32 core::iter::traits::iterator::Iterator::find_map
  33 core::iter::adapters::filter_map::{impl#2}::next
  34 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  35 alloc::vec::spec_from_iter::{impl#0}::from_iter
22   +40.64 s
  00 [libc address]
  01 [libc address]
  02 [libc address]
  03 realloc
  04 std::sys::alloc::unix::{impl#0}::realloc
  05 std::alloc::__default_lib_allocator::__rdl_realloc
  06 alloc::alloc::realloc
  07 alloc::alloc::Global::grow_impl_runtime
  08 alloc::alloc::Global::grow_impl
  09 alloc::alloc::{impl#1}::grow
  10 alloc::raw_vec::RawVecInner::finish_grow
  11 alloc::raw_vec::RawVecInner::grow_amortized
  12 alloc::raw_vec::RawVecInner::grow_one
  13 alloc::raw_vec::RawVec::grow_one
  14 alloc::vec::Vec::push_mut
  15 alloc::vec::Vec::push
  16 kiln_driver::placement::config_scope::provenance::placement provenance.rs:282
  17 kiln_driver::placement::config_scope::evaluate_instance_hazard::{closure#13} config_scope.rs:9385
  18 core::option::Option::map_or_else
  19 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9385
  20 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  21 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  22 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  23 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  24 kiln_driver::placement::config_scope::expand_child_instance_hazards
  25 kiln_driver::placement::config_scope::expand_child_instance_hazards
  26 kiln_driver::placement::config_scope::expand_child_instance_hazards
  27 kiln_driver::placement::config_scope::expand_child_instance_hazards
  28 kiln_driver::placement::config_scope::check_instance_in_span_exempt
  29 kiln_driver::placement::config_scope::check_instance_before
  30 kiln_driver::placement::config_scope::check_index
  31 kiln_driver::placement::config_scope::check_config_scope::{closure#0}
  32 kiln_driver::placement::config_scope::check_config_scope
  33 kiln_driver::placement::config_scope::collect_config_scope_hazards
  34 kiln_driver::placement::placement_hazards_in
  35 kiln_driver::placement::placement_hazards
23   +41.78 s
  00 memcmp
  01 core::slice::cmp::{impl#5}::equal_same_length
  02 core::slice::cmp::{impl#0}::eq
  03 alloc::vec::partial_eq::{impl#0}::eq
  04 alloc::string::{impl#81}::eq
  05 kiln_driver::placement::{impl#177}::eq placement.rs:730
  06 kiln_driver::placement::{impl#146}::eq placement.rs:673
  07 core::cmp::PartialEq::ne
  08 core::slice::cmp::{impl#4}::equal_same_length
  09 core::slice::cmp::{impl#0}::eq
  10 alloc::vec::partial_eq::{impl#0}::eq
  11 kiln_driver::placement::{impl#164}::eq placement.rs:697
  12 core::cmp::PartialEq::ne
  13 core::slice::cmp::{impl#4}::equal_same_length
  14 core::slice::cmp::{impl#0}::eq
  15 alloc::vec::partial_eq::{impl#0}::eq
  16 kiln_driver::placement::config_scope::same_hazard_payload config_scope.rs:9472
  17 kiln_driver::placement::config_scope::dedup_hazards_in_place::{closure#0} config_scope.rs:9495
  18 core::slice::iter::{impl#171}::any
  19 kiln_driver::placement::config_scope::dedup_hazards_in_place config_scope.rs:9495
  20 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8560
  21 kiln_driver::placement::placement_hazards_in placement.rs:1424
  22 kiln_driver::placement::placement_hazards placement.rs:1365
  23 slip_kiln::parse::Unit::observed_at parse.rs:983
  24 slip_kiln::parse::Unit::placement_at
  25 slip_kiln::parse::Unit::fact_placement_at
  26 slip_refactor::relocate::members::macro_member_side
  27 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  28 core::ops::function::impls::{impl#3}::call_mut
  29 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  30 core::iter::traits::iterator::Iterator::try_fold
  31 core::iter::traits::iterator::Iterator::find_map
  32 core::iter::adapters::filter_map::{impl#2}::next
  33 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  34 alloc::vec::spec_from_iter::{impl#0}::from_iter
  35 alloc::vec::{impl#16}::from_iter
24   +43.35 s
  00 [libc address]
  01 malloc
  02 std::sys::alloc::unix::{impl#0}::alloc
  03 std::alloc::__default_lib_allocator::__rdl_alloc
  04 alloc::alloc::alloc
  05 alloc::alloc::Global::alloc_impl_runtime
  06 alloc::alloc::Global::alloc_impl
  07 alloc::alloc::{impl#1}::allocate
  08 hashbrown::raw::alloc::inner::do_alloc
  09 hashbrown::raw::RawTableInner::new_uninitialized
  10 hashbrown::raw::RawTableInner::fallible_with_capacity
  11 hashbrown::raw::RawTableInner::prepare_resize
  12 hashbrown::raw::RawTableInner::resize_inner
  13 hashbrown::raw::RawTableInner::reserve_rehash_inner
  14 hashbrown::raw::RawTable::reserve_rehash
  15 hashbrown::raw::RawTable::reserve
  16 hashbrown::map::HashMap::reserve
  17 hashbrown::map::HashMap::rustc_entry
  18 std::collections::hash::map::HashMap::entry
  19 kiln_driver::placement::unit_scope::InstanceCounts::new unit_scope.rs:1003
  20 kiln_driver::placement::unit_scope::liveness_in unit_scope.rs:968
  21 kiln_driver::placement::unit_scope::observe unit_scope.rs:923
  22 kiln_driver::placement::placement_admissible_in_with_evidence_and_base placement.rs:1591
  23 kiln_driver::placement::placement_admissible_in_with_options placement.rs:1345
  24 kiln_driver::placement::placement_admissible_with_options
  25 slip_kiln::parse::Unit::observed_at
  26 slip_kiln::parse::Unit::placement_at
  27 slip_kiln::parse::Unit::fact_placement_at
  28 slip_refactor::relocate::members::macro_member_side
  29 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  30 core::ops::function::impls::{impl#3}::call_mut
  31 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  32 core::iter::traits::iterator::Iterator::try_fold
  33 core::iter::traits::iterator::Iterator::find_map
  34 core::iter::adapters::filter_map::{impl#2}::next
  35 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
25   +44.49 s
  00 core::slice::{impl#0}::binary_search_by
  01 core::slice::{impl#0}::partition_point
  02 kiln_source::manager::line_col_in manager.rs:3647
  03 kiln_source::manager::SourceManager::line_col manager.rs:3025
  04 kiln_driver::placement::config_scope::site_of_raising_loc config_scope.rs:9140
  05 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9367
  06 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  07 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  08 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  09 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  10 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  11 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  12 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  13 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  14 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  15 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  16 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  17 kiln_driver::placement::placement_hazards_in placement.rs:1424
  18 kiln_driver::placement::placement_hazards placement.rs:1365
  19 slip_kiln::parse::Unit::observed_at parse.rs:983
  20 slip_kiln::parse::Unit::placement_at parse.rs:941
  21 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  22 slip_refactor::relocate::members::macro_member_side members.rs:253
  23 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  24 core::ops::function::impls::{impl#3}::call_mut
  25 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  26 core::iter::traits::iterator::Iterator::try_fold
  27 core::iter::traits::iterator::Iterator::find_map
  28 core::iter::adapters::filter_map::{impl#2}::next
  29 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  30 alloc::vec::spec_from_iter::{impl#0}::from_iter
  31 alloc::vec::{impl#16}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 alloc::collections::btree::set::{impl#15}::from_iter
  34 core::iter::traits::iterator::Iterator::collect
  35 slip_refactor::relocate::members::classify_macro_members
26   +45.63 s
  00 kiln_driver::placement::config_scope::directive_line_trimmed_end config_scope.rs:703
  01 kiln_driver::placement::config_scope::site_of_directive_line config_scope.rs:9095
  02 kiln_driver::placement::config_scope::provenance::placement provenance.rs:281
  03 kiln_driver::placement::config_scope::evaluate_instance_hazard::{closure#13} config_scope.rs:9385
  04 core::option::Option::map_or_else
  05 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9385
  06 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  07 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  08 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  09 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  10 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  11 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  12 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  13 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  14 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  15 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  16 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  17 kiln_driver::placement::placement_hazards_in placement.rs:1424
  18 kiln_driver::placement::placement_hazards placement.rs:1365
  19 slip_kiln::parse::Unit::observed_at parse.rs:983
  20 slip_kiln::parse::Unit::placement_at parse.rs:941
  21 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  22 slip_refactor::relocate::members::macro_member_side members.rs:253
  23 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:193
  24 core::ops::function::impls::{impl#3}::call_mut
  25 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  26 core::iter::traits::iterator::Iterator::try_fold
  27 core::iter::traits::iterator::Iterator::find_map
  28 core::iter::adapters::filter_map::{impl#2}::next
  29 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  30 alloc::vec::spec_from_iter::{impl#0}::from_iter
  31 alloc::vec::{impl#16}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 alloc::collections::btree::set::{impl#15}::from_iter
  34 core::iter::traits::iterator::Iterator::collect
  35 slip_refactor::relocate::members::classify_macro_members
27   +46.77 s
  00 [libc address]
  01 malloc
  02 std::sys::alloc::unix::{impl#0}::alloc
  03 std::alloc::__default_lib_allocator::__rdl_alloc
  04 alloc::alloc::alloc
  05 alloc::alloc::Global::alloc_impl_runtime
  06 alloc::alloc::Global::alloc_impl
  07 alloc::alloc::{impl#1}::allocate
  08 alloc::raw_vec::RawVecInner::try_allocate_in
  09 alloc::raw_vec::RawVecInner::with_capacity_in
  10 alloc::raw_vec::RawVec::with_capacity_in
  11 alloc::vec::Vec::with_capacity_in
  12 alloc::slice::{impl#0}::to_vec_in::{impl#1}::to_vec
  13 alloc::slice::{impl#0}::to_vec_in
  14 alloc::vec::{impl#12}::clone
  15 alloc::string::{impl#6}::clone
  16 kiln_driver::placement::config_scope::provenance::collect_record::{closure#1} provenance.rs:228
  17 kiln_driver::placement::config_scope::provenance::collect_record provenance.rs:236
  18 kiln_driver::placement::config_scope::provenance::complete_report provenance.rs:311
  19 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8562
  20 kiln_driver::placement::placement_hazards_in placement.rs:1424
  21 kiln_driver::placement::placement_hazards placement.rs:1365
  22 slip_kiln::parse::Unit::observed_at parse.rs:983
  23 slip_kiln::parse::Unit::placement_at parse.rs:941
  24 slip_kiln::parse::Unit::fact_placement_at
  25 slip_refactor::relocate::members::macro_member_side
  26 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  27 core::ops::function::impls::{impl#3}::call_mut
  28 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  29 core::iter::traits::iterator::Iterator::try_fold
  30 core::iter::traits::iterator::Iterator::find_map
  31 core::iter::adapters::filter_map::{impl#2}::next
  32 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  33 alloc::vec::spec_from_iter::{impl#0}::from_iter
  34 alloc::vec::{impl#16}::from_iter
  35 core::iter::traits::iterator::Iterator::collect
28   +47.91 s
  00 core::slice::{impl#0}::binary_search_by
  01 core::slice::{impl#0}::partition_point
  02 kiln_source::arena::AppendVec::partition_point arena.rs:95
  03 kiln_source::manager::SourceManager::find_range manager.rs:3001
  04 kiln_source::manager::SourceManager::find_file manager.rs:2976
  05 kiln_source::manager::SourceManager::offset_of manager.rs:2949
  06 kiln_driver::placement::config_scope::site_of_directive_line config_scope.rs:9093
  07 kiln_driver::placement::config_scope::provenance::placement provenance.rs:281
  08 kiln_driver::placement::config_scope::evaluate_instance_hazard::{closure#13} config_scope.rs:9385
  09 core::option::Option::map_or_else
  10 kiln_driver::placement::config_scope::evaluate_instance_hazard config_scope.rs:9385
  11 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9452
  12 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  13 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  14 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  15 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  16 kiln_driver::placement::config_scope::expand_child_instance_hazards config_scope.rs:9429
  17 kiln_driver::placement::config_scope::check_instance_in_span_exempt config_scope.rs:10624
  18 kiln_driver::placement::config_scope::check_instance_before config_scope.rs:10471
  19 kiln_driver::placement::config_scope::check_index config_scope.rs:8923
  20 kiln_driver::placement::config_scope::check_config_scope::{closure#0} config_scope.rs:8608
  21 kiln_driver::placement::config_scope::check_config_scope config_scope.rs:8625
  22 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8530
  23 kiln_driver::placement::placement_hazards_in placement.rs:1424
  24 kiln_driver::placement::placement_hazards
  25 slip_kiln::parse::Unit::observed_at
  26 slip_kiln::parse::Unit::placement_at
  27 slip_kiln::parse::Unit::fact_placement_at
  28 slip_refactor::relocate::members::macro_member_side
  29 slip_refactor::relocate::members::classify_macro_members::{closure#1}
  30 core::ops::function::impls::{impl#3}::call_mut
  31 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  32 core::iter::traits::iterator::Iterator::try_fold
  33 core::iter::traits::iterator::Iterator::find_map
  34 core::iter::adapters::filter_map::{impl#2}::next
  35 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
29   +49.05 s
  00 core::slice::{impl#0}::binary_search_by
  01 core::slice::{impl#0}::partition_point
  02 kiln_source::arena::AppendVec::partition_point arena.rs:95
  03 kiln_source::manager::SourceManager::find_range manager.rs:3001
  04 kiln_source::manager::SourceManager::entry_bounds manager.rs:3183
  05 kiln_driver::placement::config_scope::tu_path config_scope.rs:9620
  06 kiln_driver::placement::config_scope::records::Cut::cmp_cut records.rs:82
  07 kiln_driver::placement::config_scope::records::Cut::chain_order records.rs:130
  08 kiln_driver::placement::config_scope::records::Cut::place records.rs:207
  09 kiln_driver::placement::config_scope::records::Cut::observe records.rs:171
  10 kiln_driver::placement::config_scope::collect_config_scope_hazards config_scope.rs:8563
  11 kiln_driver::placement::placement_hazards_in placement.rs:1424
  12 kiln_driver::placement::placement_hazards placement.rs:1365
  13 slip_kiln::parse::Unit::observed_at parse.rs:983
  14 slip_kiln::parse::Unit::placement_at parse.rs:941
  15 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  16 slip_refactor::relocate::members::macro_member_side members.rs:253
  17 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  18 core::ops::function::impls::{impl#3}::call_mut
  19 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  20 core::iter::traits::iterator::Iterator::try_fold
  21 core::iter::traits::iterator::Iterator::find_map
  22 core::iter::adapters::filter_map::{impl#2}::next
  23 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  24 alloc::vec::spec_from_iter::{impl#0}::from_iter
  25 alloc::vec::{impl#16}::from_iter
  26 core::iter::traits::iterator::Iterator::collect
  27 alloc::collections::btree::set::{impl#15}::from_iter
  28 core::iter::traits::iterator::Iterator::collect
  29 slip_refactor::relocate::members::classify_macro_members
  30 slip_refactor::relocate::members::collect
  31 slip_refactor::relocate::extract_with_declarations
  32 slip_refactor::relocate::extract_facts_from_digest
  33 slip_cli::worker::survey_walk::{closure#1}
  34 slip_digest::map::with_input
  35 slip_cli::worker::survey_walk
30   +50.20 s
  00 [libc address]
  01 [libc address]
  02 [libc address]
  03 free
  04 std::sys::alloc::unix::{impl#0}::dealloc
  05 std::alloc::__default_lib_allocator::__rdl_dealloc
  06 alloc::alloc::dealloc
  07 alloc::alloc::Global::deallocate_impl_runtime
  08 alloc::alloc::Global::deallocate_impl
  09 alloc::alloc::{impl#1}::deallocate
  10 alloc::raw_vec::RawVecInner::deallocate
  11 alloc::raw_vec::{impl#3}::drop
  12 core::ptr::drop_in_place
  13 core::ptr::drop_in_place
  14 core::ptr::drop_in_place
  15 core::ptr::drop_in_place
  16 alloc::vec::{impl#26}::drop
  17 core::ptr::drop_in_place
  18 core::ptr::drop_in_place
  19 slip_kiln::parse::Unit::observed_at parse.rs:1003
  20 slip_kiln::parse::Unit::placement_at parse.rs:941
  21 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  22 slip_refactor::relocate::members::macro_member_side members.rs:253
  23 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  24 core::ops::function::impls::{impl#3}::call_mut
  25 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  26 core::iter::traits::iterator::Iterator::try_fold
  27 core::iter::traits::iterator::Iterator::find_map
  28 core::iter::adapters::filter_map::{impl#2}::next
  29 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  30 alloc::vec::spec_from_iter::{impl#0}::from_iter
  31 alloc::vec::{impl#16}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 alloc::collections::btree::set::{impl#15}::from_iter
  34 core::iter::traits::iterator::Iterator::collect
  35 slip_refactor::relocate::members::classify_macro_members
31   +51.34 s
  00 [libc address]
  01 [libc address]
  02 [libc address]
  03 free
  04 std::sys::alloc::unix::{impl#0}::dealloc
  05 std::alloc::__default_lib_allocator::__rdl_dealloc
  06 alloc::alloc::dealloc
  07 alloc::alloc::Global::deallocate_impl_runtime
  08 alloc::alloc::Global::deallocate_impl
  09 alloc::alloc::{impl#1}::deallocate
  10 alloc::raw_vec::RawVecInner::deallocate
  11 alloc::raw_vec::{impl#3}::drop
  12 core::ptr::drop_in_place
  13 core::ptr::drop_in_place
  14 core::ptr::drop_in_place
  15 core::ptr::drop_in_place
  16 alloc::vec::{impl#26}::drop
  17 core::ptr::drop_in_place
  18 core::ptr::drop_in_place
  19 slip_kiln::parse::Unit::observed_at parse.rs:1003
  20 slip_kiln::parse::Unit::placement_at parse.rs:941
  21 slip_kiln::parse::Unit::fact_placement_at parse.rs:883
  22 slip_refactor::relocate::members::macro_member_side members.rs:253
  23 slip_refactor::relocate::members::classify_macro_members::{closure#1} members.rs:192
  24 core::ops::function::impls::{impl#3}::call_mut
  25 core::iter::traits::iterator::Iterator::find_map::check::{closure#0}
  26 core::iter::traits::iterator::Iterator::try_fold
  27 core::iter::traits::iterator::Iterator::find_map
  28 core::iter::adapters::filter_map::{impl#2}::next
  29 alloc::vec::spec_from_iter_nested::{impl#0}::from_iter
  30 alloc::vec::spec_from_iter::{impl#0}::from_iter
  31 alloc::vec::{impl#16}::from_iter
  32 core::iter::traits::iterator::Iterator::collect
  33 alloc::collections::btree::set::{impl#15}::from_iter
  34 core::iter::traits::iterator::Iterator::collect
  35 slip_refactor::relocate::members::classify_macro_members
```
