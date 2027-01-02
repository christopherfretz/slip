#!/usr/bin/env python3
"""Counts of one census (`slip parse`) and of one run (`slip migrate run`).

    counts.py --parse-out F --parse-err F
              [--summary F] [--rounds-dir D --store D --slip BIN] [--conflicts F]
              [--run-times F]

Each group of options can stand alone. `--conflicts` takes the `conflicts.json`
of a run that published nothing, `--run-times` the `run-times.json` of a run.

Every printed word is a word of this file, or `judgment_` with the number of a
judgment, and every value is a whole number.
A word that a file holds is printed only if it is in the list below for its
field. Anything else is counted under `other`. So no path, no name and no
source text can come out, and an error prints a fixed text only.

It needs Python 3.6 and nothing else, and it writes no file.
"""

import argparse
import json
import os
import re
import subprocess
import sys


def words(text):
    return frozenset(text.split())


def by_family(text):
    """The words `family/word` of a list that names each family once."""
    found, family = set(), ""
    for word in text.split():
        if word.endswith(":"):
            family = word[:-1]
        else:
            found.add(family + "/" + word)
    return frozenset(found)


# The words of `slip parse`.
EXCLUDED = words("""
    not_a_compile unsupported_language unsupported_flag missing_file malformed_entry
    unsupported_compiler
""")
STATUSES = words("ok diagnosed rejected failed")
ENDS = words("completed crashed killed_memory killed_time cancelled")

# The class of the first message of a refused unit. The first pattern that
# matches decides. Quoted text is taken out first, except for RAW_CLASSES.
RAW_CLASSES = [
    ("timeout", r"exceeded the observer timeout"),
    ("memory", r"exceeded the cap of|out of memory|bad_alloc"),
    ("crash", r"worker ended without|protocol violation|panicked|stack overflow"
              r"|SIG[A-Z]{3,}|internal error"),
    ("missing_header", r"file not found|cannot open (source )?file|no such file"),
    ("builtin_or_attribute", r"'__(builtin|is|has|reference|make|add|remove|type)_\w+'"
                             r"|unknown builtin|unsupported builtin"),
]
CLASSES = [
    ("unknown_option", r"(unknown|unsupported|unrecognized|invalid|unused) "
                       r"(command[- ]line )?(argument|option|value)|-gcc-install-dir"),
    ("static_assertion", r"static assertion|static_assert"),
    ("no_member", r"no (member|type|template) named|no member"),
    ("no_matching_call", r"no matching|no viable|too (few|many) arguments"),
    ("ambiguous", r"ambiguous"),
    ("incomplete_type", r"incomplete|undefined template|forward declaration"),
    ("constant_expression", r"constant expression|constexpr|consteval|constinit"),
    ("undeclared", r"undeclared|unknown type name|unknown class name|does not name"),
    ("redefinition", r"redefinition|redeclar|conflicting types"),
    ("deleted_or_access", r"deleted|private|protected|inaccessible"),
    ("deduction", r"deduc"),
    ("conversion", r"cannot (convert|initialize|bind)|conversion|not assignable"
                   r"|invalid operands"),
    ("template_argument", r"template (argument|parameter)|constraints? not satisfied"),
    ("builtin_or_attribute", r"builtin|attribute|intrinsic"),
    ("assembler", r"\basm\b|assembl"),
    ("unsupported", r"unsupported|not supported|not implemented|unimplemented"),
    ("preprocessor", r"macro|#(error|include|if)|preprocess|directive"),
    ("syntax", r"\bexpected\b"),
]
RAW_CLASSES = [(name, re.compile(text)) for name, text in RAW_CLASSES]
CLASSES = [(name, re.compile(text, re.I)) for name, text in CLASSES]
CLASS_NAMES = frozenset(name for name, _ in RAW_CLASSES + CLASSES)

# The words of a run's `summary.json`.
STOPS = words("""
    base_verified budget budget_exhausted conflicts continue fold_error gate_rejected
    incomplete_verification judgments_disagreed map_incomplete max_pins max_rounds no_rounds
    nothing_to_propose pass_abandoned pin_none published reader_not_accepted reader_retry_disagreed
    readers_worse macro_locals_split
    refusal_free regression_without_difference rejected residue rounds_without_judgment
    rq_unemitted stuck unattributed_ownership unattributed_ownership_and_spelling
    unattributed_spelling unattributed_split unresolved_ownership unresolved_refutation
    unresolved_spelling unresolved_split verify_rejected
""")
RULES = words("- S1 S2 S3 S4 S5 S6 S7 S8 S1g PhysicalFriend stop hold")
ARMS = words("""
    abandoned adl base block_scope declared_only dependency dependent_to_primary
    explicit_instantiation fold friend_first frozen guide h_dep h_ent h_imp h_named h_op
    macro_local macro_local_user
    h_reach h_ro member opening ordinary_lookup other outside_only physical_friend pin
    policy primary_specialization primary_to_dependent rebuilt_opening rung_zero shared_text
    shared_write stay_not_honoured tie unexplained unit_text unnamed_positional unrecorded
    unwritable_opening verify_rejected withdrawal_cascade
""")
SITES = words("""
    captured_at_instance comment_in_name crossing declarator_placement_unknown directive
    directive_visibility_unknown file_recoded found_split include_split inline_mismatch
    inline_view instantiated linkage_identity macro_body mixed_instances mixed_set
    nested_opening none not_a_file not_owned not_plain outcome_only pasted rebuilt route_unseen
    shadow_declined spell_rejected stay_not_honoured stringized_argument_mismatch tag_declares
    to_ambiguous unattributed unkeyed_unit unnamed_view unsupported_role uses_disagree view_split
""")
WHYS = words("""
    around binding bringer definition_recheck diagnostic emitted file finding frozen inputs judge
    map_failed name no_answer no_verdict opening ownership ownership_merge ownership_pending
    ownership_split reach rejected_reader rollback spelling split unverifiable unverified
    unwritten_name unwritten_opening
""")
HOLD_STATES = words("proposed cleared not_cleared released")
# A class of the census can be `hold:<why>`, `hold:tie:<edge>` or `<class>:<code>`.
CLASS_HEADS = words("hold tie unnoted")
# The classes of the places of one plan.
PLACES = SITES | words("proposed stringized unedited")
PHASES = ("survey", "plan", "apply", "coordinator")

# The words of `sections.causes.not_waived` of a verify shard.
NOT_WAIVED_RULES = words("inputs r1 r2 r3 r4 r5")
CAUSE_STATES = words("""
    unsupported unaccounted pending error collision undeclared_local visibility_by_use
""")
CAUSE_AREAS = words("decl_data local stmt expr value templ attrs other order")
FIXED_CAUSES = words("""
    no_key duplicate_key no_walk no_finding no_cause digest.instantiated.unheld
    digest.operands.names.unclaimed
""")
FINDINGS = words("""
    changed removed added indeterminate derived_changed derived_indeterminate derived_only_pre
    derived_only_post side_effect_unplaced
""")
NOT_WAIVED_KINDS = words("""
    pre post no_kind operands_beside_relaxed sentinel partial_match satisfaction default_arg
    alias deduction nttp_type base_clause var_init constexpr_body unknown
""")
CAUSES = by_family("""
    ParamData: chain flags flags-default-arg-pending index
    arglist: limit
    assoc: dependent-or-error depth-limit kiln-set-incomplete kiln-walk-disagreement
        missing-namespace missing-std-meta no-kiln-set uninstantiated-specialization
        unresolved-overload-set unsupported-type-kind
    attempt: no-context no-feed no-holder not-attempt
    decl: class-partial-ambiguity kind limit subst-failed-depth trapped
    default: reach-limit
    digest: body-unheld instantiation-unheld
    effects: injected-friend
    enclosing: chain opening visibility
    existing: probe
    expr: limit
    flags: overflow
    holder: differs indeterminate
    key: content-cycle cycle function-template function-type local local-ref local-shared
        name name-independent none parent patterns-disagree refused-rule
        rule-on-instantiated-member template view
    kiln: bit-int-width fold-arrow-star-no-oper-set friend-form-not-carried macro-state
        missing-implicit-virtual-dtor missing-virtual-dtor-override new-ctad-undeduced
        per-inclusion-reading reflected-c-linkage skipped-extents spec-row-miss
        var-template-ctad-undeduced written-refs-not-recorded
    local: closure-owner deferred-exception-spec detached-scope-names in-numbering
        lambda-in-key lambda-in-type late-numbering member numbering numbering-cycle owner
        requires-scope
    members: limit
    nesting: limit
    nomination: clear
    operands: dependent-body limit param splice unclaimed-name unread-holder unwalked-local
    operator: dependent-operator-call kiln-walk-disagreement no-extent no-kiln-row
        unexpected-kiln-row unplaceable-kiln-row unresolved-callee unwalked-dependent-row
        unwalked-main-row unwalked-spec-row
    order: depth kind
    outer: unproven
    owned: incomplete-inclusions no-inclusions unmatched-skipped-inclusion
    owned_lists: abort ownership-cycle space-chain unkeyed
    ownership: skipped-group-in-tainted-file skipped-group-reads-owned-macro
        skipped-include-of-macro skipped-include-of-owned-file
    place: incomplete no-construct no-holder-unit no-outer-unit no-selection none
        not-selection unswept
    profile: AddrLabelExpr.a ArrayTypeTraitExpr.aux BinaryOperator.aux CXXFoldExpr.aux
        CXXOperatorCallExpr.aux CharacterLiteral.aux CompoundAssignOperator.aux
        ExpressionTraitExpr.aux PredefinedExpr.aux SourceLocExpr.aux StringLiteral.a
        TypeTraitExpr.aux UnaryExprOrTypeTraitExpr.aux UnaryOperator.aux cast.aux literal
        local-mix name param transparent.a
    query: key-again
    reach: locator-broken no-extents
    redecls: limit
    ref: failed-substitution namespace-view no-key template-param
    relax: no-pattern-nodes no-pp-record no-spec-rows no-written-refs
    spelling: addr-space arg array-bound array-size bit-int bit-int-width conversion-name
        converted-argument decltype deduced destructor-name friend-name full nns-splice
        noexcept pack-index profile pseudo-destructor-qualifier specialisation-arguments
        subst-pack typeof unreached using-enum vector-size
    stmt: limit
    substitution: attempt-entry deduction-key delegation-unlinked diverged failure folded
        head-operand incomplete kind local lookup-incomplete module-keys
        module-keys-left-out no-account off outcome pack-root parameter parent prefix-keys
        root-argument root-tag row-miss row-namespace row-unresolved unaccounted unkeyed
    tree: indeterminate nesting-limit no-decl-extents no-flat-unit node-limit
        pattern-mem-initializers
    typedef: alignment-by-declaration
    unit: file
    value: order size source-location source-location.function-name
    walk: depth
""")
CAUSE_FAMILIES = words("""
    AnnotArena AsmData Ast AttrArena AttrKind AttrNode BitInt BuiltinType ColdDeclData
    ColdExprData CompoundAssignExtra ConstArray CoroutineBodyData CtorInit DeclKind DeclMisc
    DeclNode DefinitionBits EnumData EnumeratorData ExcSpec ExpansionData ExprDeps ExprKind
    ExprNode ExprOperand FieldData FloatKind FnSpec FpOverride FriendForm FriendFormFlags
    FriendTarget FuncInfo LambdaData MemberKind NamespaceData NewExtra Nns NullKind
    OffsetofComponent OffsetofNode OffsetofStep Owner ParamData PatternMemInitId
    PatternMemInits ProfileEntry PtrBase RecordData Reflectee SanitizerSet ScopeData
    SpecKind StaticAssertData StmtNode TemplLink TemplateInfo TemplateName TemplateParmInfo
    TemplateTables TypeOfOperand TypeView TypedefData UnitInfo ValueKind VarData
    VarEvalState VarSpec Vector arglist assoc attempt decl default digest effects enclosing
    existing expr flags holder key kiln local members nesting nomination operands operator
    order outer owned owned_lists ownership place profile query reach redecls ref relax
    spelling stmt substitution tree typedef unit value walk
""")
SPELL_CODES = words("""
    admit_image_lookup_failed admit_names_nothing admit_names_other admit_new_ns_overflow
    admit_to_lookup_failed anchor_body_token_unlocated anchor_not_at_site_start
    anchor_offset_overflow anchor_outside_site anchor_token_refused anchor_token_unlocated
    anchor_unnamed declined_by_hand dependent_member_qualifier destructor_conflict
    head_extent_mismatch image_lookup_failed image_names_nothing image_names_other
    image_view_path_unknown in_place_kiln_refused in_place_no_declaration
    in_place_no_openings in_place_no_session in_place_not_namespace_member
    in_place_not_redecl in_place_openings_unknown in_place_rule_not_simple
    in_place_to_not_utf8 judge_binding_unkeyed leader_view_path_unknown
    macro_split_kiln_refused macro_split_no_session macro_split_too_deep moved_lookup_failed
    moved_to_not_utf8 moved_view_outside_from operator_keyword_end_unknown
    operator_keyword_unlocated operator_not_qualified_redecl operator_range_mismatch
    operator_range_unlocated operator_unkeyed qualifier_count_mismatch
    qualifier_token_outside_site qualifier_token_unlocated qualifier_too_deep
    requal_declarator_id requal_dependent_name requal_friend_declares
    requal_injected_class_name requal_no_evidence requal_no_session
    requal_not_namespace_member requal_unanswered reroot_chain_broken_above
    reroot_chain_broken_below reroot_empty_path reroot_empty_spelling
    reroot_no_root_component reroot_qualifier_alias reroot_qualifier_not_namespace
    reroot_root_too_deep reroot_view_path_unknown rooted_keep_certified rooted_no_target
    specifier_qualifier spell_rejected splice_joins_tokens
""")
KEY_KINDS = words("""
    namespace class enumeration enumerator function variable field alias class_template
    function_template variable_template alias_template concept specialisation
    partial_specialisation deduction_guide using_declaration using_enum namespace_alias
    binding decomposition using_directive static_assert explicit_instantiation friend
    file_scope_asm consteval_block resolved order default_argument template_param_object
    using_shadow unresolved_if_exists substitution operands nominee injected_friend
""")
# Fixed fields only. Compiler paths, symbols, refusal texts and names of
# readers must never become labels. The two sets of counts overlap.
READER_FIELDS = (
    "readers", "compared", "no_changed_file", "not_accepted_by_verify",
    "not_compiled", "undecided", "decided_by_records", "accepted_undecided",
    "decided_by_compiler", "refused",
)
RESULTS = {
    "equal": "equal",
    "refused": "refused",
    "not compiled": "not_compiled",
    "not confirmed": "not_confirmed",
    "not compared, released by option": "released_by_option",
}
NOW = {
    "not compared": "not_compared", "unchanged": "unchanged", "undecided": "undecided",
    "equal": "equal", "not compiled": "not_compiled", "not confirmed": "not_confirmed",
    "refused": "refused",
}
ROW_PLACES = (
    "compiled_here", "site_is_a_class", "compiled_by_another_reader",
    "not_known_compiled", "compiled_by_no_reader",
)

# The words of `conflicts.json`.
LIST_LABELS = words("conflict gap")
LIST_CLASSES = words("""
    collision/declaration collision/binding spelling proof unattributed search_budget
    change/name_text plan stay
""")
LIST_STATES = words("open waived looked_past refused")
# An item without a step says which part of the tool has no answer:
# `none, a gap of the tool (<what>)`.
LIST_GAPS = {"no verdict": "no_verdict", "front end": "front_end", "digest": "digest",
             "spelling": "spelling", "proof": "proof"}
LIST_GAP = re.compile(r"none, a gap of the tool \(([a-z ]+)\)\Z")
# The digest's reason for an item: the front end's own word in it, else `other`.
DIGEST_REASONS = (
    "SymbolNameString", "StayInUnnamedNamespace", "RefersToUnkeyable",
    "InvalidRetainedSpecialization", "DestinationCollision", "Unkeyable",
)
GOT_WORSE = ("readers", "gained", "steps_of_round")
LIST_NEW = words("""
    items_without_a_step items_total readers_without_a_verdict got_worse kept gap_of_the_tool
    front_end digest digest_reason digest_reason_readers source stay_roots_total
    stay_followers_total released_by_digest
""").union(DIGEST_REASONS, GOT_WORSE)
LIST_STEPS = words("rename stay waive waive-class rerun")
LIST_READERS = ("total", "accepted", "not_parsed", "refused", "no_verdict")
LIST_BLOCKED = ("not_parsed", "refused", "no_verdict")
LIST_DECIDED = (
    "decided_by_records", "decided_by_compiler_equal_rows",
    "decided_by_compiler_differing_rows", "not_decided", "decided_by_digest",
    "decided_by_digest_over_records",
)
# The kind of an item is a word of the judge or the front end's name of an error.
LIST_KINDS = words("""
    denotes_other ownership_merge ownership_split ownership_unkeyable ownership_incomplete
    ownership_pending split spelling slot not_publishable no_answer no_verdict map_failed
    definition_recheck unverified error diagnostic compiled compiled/image_rejected
    compiled/not_compared digest_different digest_unknown digest_disagrees
    cross_check_failed cross_check_unanswered name_text opening_not_written unit_unknown
    lookup_unknown ordinary_lookup_unknown extract_refused stay_spreads place_read_two_ways
    macro_locals_split
    unit_not_parsed parse_expected_namespace_name sema_standalone_tag_qualifier
    sema_template_implicit_instantiate_undefined parse_expected_unqualified_id
    Changed Removed Added Indeterminate DerivedChanged DerivedIndeterminate DerivedOnlyPre
    DerivedOnlyPost SideEffectUnplaced
    sema_redefinition sema_redefinition_different_concept sema_redefinition_different_kind
    sema_redefinition_different_namespace_alias sema_redefinition_different_type
    sema_redefinition_different_typedef sema_redefinition_of_enumerator
    sema_unexpected_namespace_name
    sema_default_arg_redefinition sema_undeclared_use sema_undeclared_var_use
    sema_undeclared_var_use_suggest sema_no_member sema_no_member_template
    sema_no_member_template_suggest sema_ambiguous_reference sema_addr_ovl_ambiguous
    sema_addr_ovl_no_match sema_ovl_ambiguous_call sema_ovl_ambiguous_conversion
    sema_ovl_ambiguous_ctor sema_ovl_ambiguous_member_call sema_ovl_ambiguous_oper_binary
    sema_ovl_ambiguous_oper_unary sema_ovl_diff_return_type sema_ovl_no_viable_ctor
    sema_ovl_no_viable_function_in_call sema_unknown_typename sema_typename_nested_not_found
    sema_typename_nested_not_found_enable_if sema_not_found_by_two_phase_lookup
    sema_static_assert_failed sema_static_assert_failed_msg
    sema_static_assert_requirement_failed sema_static_assert_requirement_failed_msg
""")

# The outcome digest in the summary: verify's records against the digest, who
# decided, and the texts that were accepted. Counts only: the readers that these
# fields name never become labels.
DIGEST_RECORDS = ("accepted", "undecided", "refused")
DIGEST_SAYS = ("equal", "equal_in_core", "different", "unknown")
TEXT_CLASSES = ("name_text", "spelled_text")
RUN_COUNTS = LIST_DECIDED + ("front_end_reading_only", "openings_not_written", "plan_gaps")
DIGEST_READERS = (
    "refused_over_records", "records_accept_digest_unknown", "digest_equal_but_refused",
)
TEXT_FIELDS = ("waived_name_text", "accepted_spelled_text")
DIGEST_WORDS = words("digest_table decided_by_digest_as rows").union(
    DIGEST_RECORDS, DIGEST_SAYS, TEXT_CLASSES, RUN_COUNTS, DIGEST_READERS, TEXT_FIELDS)

# The steps of a run, as its `run-times.json` names them, and the word that is
# printed for each. A step that a run can take more than once has a number in
# its name, which is taken out: such steps are added up.
STEP_NAMES = {
    "steps file": "steps_file",
    "store": "store",
    "database": "database",
    "compilers": "compilers",
    "survey": "survey",
    "survey, read": "survey_read",
    "excluded commands": "excluded_commands",
    "survey, placements: discover": "survey_placements_discover",
    "survey, placements: check": "survey_placements_check",
    "survey, placements: rediscover": "survey_placements_rediscover",
    "survey, placements: recheck": "survey_placements_recheck",
    "survey, with placements": "survey_with_placements",
    "fold": "fold",
    "plan, placements: discover": "plan_placements_discover",
    "plan, placements: check": "plan_placements_check",
    "plan, placements: rediscover": "plan_placements_rediscover",
    "plan, placements: recheck": "plan_placements_recheck",
    "plan": "plan",
    "plan, read": "plan_read",
    "reduce": "reduce",
    "plain map": "plain_map",
    "plain map, read": "plain_map_read",
    "definition sets, re-read": "definition_sets_reread",
    "image": "image",
    "judgment": "judgment",
    "judgment, read": "judgment_read",
    "compiled comparison": "compiled_comparison",
    "list": "list",
    "publication": "publication",
}
STEP_NUMBER = re.compile(r" [1-9][0-9]*(?=,|\Z)", re.ASCII)
STEP_ENDS = words("failure interrupted")
STEP_WORDS = words("""
    run_times end exit exit_status last_step steps step times top_process_mib
    top_process_peak_mib
""").union(STEP_NAMES.values(), STEP_ENDS)

# The words that this script puts around those.
OWN = words("""
    accepted attempted by_class by_rule by_state census command control excluded forward_stop hold holds
    job judged_control judgments listed no_outcome not_parsed not_waived origin
    peak_rss_mib phase plan_1 plans reader readers refused_unit rejected round rounds run
    run_stop shard sites_by_reason stay_file stay_seeds_by_rule stay_unit stays stop taken tied
    total unpublished vbo verified verify_round wall_ms
    movers stayers followers unexplained survey plan apply coordinator other
    first_plan sites emitted_readers emitted_result unconfirmed_now released_rows
    conflicts items label class kind state root later_error root_label root_class
    blocked_readers_distinct
    blocked_readers_summed_over_items blocked_readers_no_total_in_file proposed_movers
    declared_stays tool_gaps look_past_plans ready_step ready_step_workaround
    without_ready_step
""") | CLASS_NAMES

ALL_WORDS = frozenset().union(
    READER_FIELDS, RESULTS.values(), NOW.values(), ROW_PLACES,
    EXCLUDED, STATUSES, ENDS, STOPS, RULES, ARMS, SITES, WHYS, HOLD_STATES, NOT_WAIVED_RULES,
    CAUSE_STATES, CAUSE_AREAS, FIXED_CAUSES, FINDINGS, NOT_WAIVED_KINDS, CAUSES,
    CAUSE_FAMILIES, SPELL_CODES, KEY_KINDS, OWN, CLASS_HEADS, PLACES,
    LIST_LABELS, LIST_CLASSES, LIST_STATES, LIST_STEPS, LIST_READERS, LIST_DECIDED, LIST_KINDS,
    LIST_NEW,
    DIGEST_WORDS, STEP_WORDS,
)

# The first word of the lines of one judgment.
JUDGMENT = re.compile(r"judgment_[1-9][0-9]*\Z", re.ASCII)

# An error prints one of these and nothing else.
ERRORS = {
    "usage": "counts.py: wrong options; see the procedure",
    "parse_out": "counts.py: cannot read the file of --parse-out",
    "parse_err": "counts.py: cannot read the file of --parse-err",
    "summary": "counts.py: cannot read the file of --summary as JSON",
    "rounds": "counts.py: no readable site-ladders file with a verify round in --rounds-dir",
    "store": "counts.py: not exactly one plan of --store has that verify round",
    "slip": "counts.py: --slip cannot read a shard of --store",
    "conflicts": "counts.py: cannot read the file of --conflicts as a list of causes",
    "run_times": "counts.py: cannot read the file of --run-times as the step times of a run",
    "label": "counts.py: refused to print a word or a value that is not allowed",
    "internal": "counts.py: stopped by an error in the script or in the form of a file",
}


class Stop(Exception):
    """Ends the script with the fixed text `ERRORS[key]`."""

    def __init__(self, key):
        Exception.__init__(self, key)
        self.key = key


def emit(label, number):
    """Prints one line. All output of this script but the errors goes through here."""
    if type(number) is not int or type(label) is not str:
        raise Stop("label")
    for word in re.split("[ +:]+", label):
        if word not in ALL_WORDS and not JUDGMENT.match(word):
            raise Stop("label")
    sys.stdout.write("%-64s %d\n" % (label, number))


def number(value):
    """`value` if it is a whole number, else None."""
    return value if type(value) is int else None


def emit_number(label, value):
    """Prints `value` if the file has a whole number there."""
    if number(value) is not None:
        emit(label, value)


def known(allowed, word):
    return word if isinstance(word, str) and word in allowed else "other"


def add(tally, key, n=1):
    tally[key] = tally.get(key, 0) + n


def emit_tally(label, tally):
    for key in sorted(tally, key=lambda k: (-tally[k], k)):
        emit(label + " " + key, tally[key])


def obj(value):
    return value if isinstance(value, dict) else {}


def rows(value):
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def read_text(path, key):
    try:
        with open(path, "rb") as f:
            return f.read().decode("utf-8", "replace")
    except (OSError, ValueError, TypeError):
        raise Stop(key)


def read_json(path, key):
    try:
        return json.loads(read_text(path, key))
    except (ValueError, RecursionError):
        raise Stop(key)


# The census.

def message_class(message):
    # What stands before the first `<line>:<column>: ` names a place.
    message = re.sub(r"\A.*?:[0-9]+:[0-9]+: ", "", message)
    for name, pattern in RAW_CLASSES:
        if pattern.search(message):
            return name
    plain = re.sub(r"'[^']*'|\"[^\"]*\"|`[^`]*`", " ", message)
    for name, pattern in CLASSES:
        if pattern.search(plain):
            return name
    return "other"


def count_parse(out, err):
    excluded, shards, jobs, single = {}, {}, {}, {}
    tables = {
        "excluded": (excluded, EXCLUDED),
        "shard": (shards, STATUSES),
        "job": (jobs, ENDS),
    }
    for line in out.split("\n"):
        part = line.split(" ")
        if len(part) == 3 and part[0] in tables and re.match(r"[0-9]{1,15}\Z", part[2]):
            tally, allowed = tables[part[0]]
            add(tally, known(allowed, part[1]), int(part[2]))
        elif len(part) >= 2 and part[0] in ("selected", "peak_rss") \
                and re.match(r"[0-9]{1,18}\Z", part[1]):
            single[part[0]] = int(part[1])
        elif len(part) == 2 and part[0] == "wall" \
                and re.match(r"[0-9]{1,12}\.[0-9]{3}\Z", part[1]):
            single["wall"] = int(part[1].replace(".", ""))
    if "selected" in single:
        emit("command listed", single["selected"] + sum(excluded.values()))
    emit_tally("command excluded", excluded)
    if "selected" in single:
        emit("command taken", single["selected"])
    emit_tally("shard", shards)
    emit_tally("job", jobs)
    if "wall" in single:
        emit("census wall_ms", single["wall"])
    if "peak_rss" in single:
        emit("census peak_rss_mib", single["peak_rss"] >> 20)

    refused = {}
    for line in err.split("\n"):
        part = line.split(": ", 3)
        if len(part) >= 3 and part[0] == "slip" and part[1] in STATUSES:
            message = part[3] if len(part) == 4 else ""
            add(refused, part[1] + " " + message_class(message))
    emit("refused_unit total", sum(refused.values()))
    emit_tally("refused_unit", refused)


# The run.

def split_key(allowed, key, sep):
    """The words of `key` that `allowed` has. The rest is one `other`."""
    parts = [known(allowed, part) for part in key.split(sep)]
    return sep.join(p for i, p in enumerate(parts) if p != "other" or "other" not in parts[:i])


def site_words(key):
    # `<class>`, `<class>,<class>`, `hold:<why>`, `hold:tie:<edge>` and
    # `<class>:<code>,<code>`: what stands behind the last colon is a list.
    allowed = SITES | SPELL_CODES | WHYS | FINDINGS | ARMS | CLASS_HEADS
    head, colon, last = key.rpartition(":")
    parts = "+".join(sorted(set(known(allowed, p) for p in last.split(","))))
    return (split_key(allowed, head, ":") + ":" if colon else "") + parts


def rule_words(key):
    rule, _, arm = key.partition(":")
    allowed = ARMS | STOPS | SITES | SPELL_CODES | WHYS | FINDINGS
    return known(RULES, rule) + (":" + split_key(allowed, arm, ":") if arm else "")


def why_words(key):
    return split_key(WHYS | SITES | SPELL_CODES | ARMS | FINDINGS, key, ":")


def map_keys(value, name):
    tally = {}
    for key, n in obj(value).items():
        if number(n) is not None:
            add(tally, name(key), n)
    return tally


def tally_field(items, field, name):
    tally = {}
    for item in items:
        value = item.get(field)
        add(tally, name(value) if isinstance(value, str) else "other")
    return tally


def count_control(control, ladders):
    emit("judged_control stop " + known(STOPS, control.get("stop")), 1)
    if control.get("forward_stop") is not None:
        emit("judged_control forward_stop " + known(STOPS, control["forward_stop"]), 1)
    emit_number("judged_control judgments", control.get("judgments"))
    emit_number("judged_control readers_without_a_verdict", control.get("readers_without_a_verdict"))
    count_worse("judged_control", control)
    if control.get("unpublished") is not None:
        emit("judged_control unpublished", 1)
    stays = rows(control.get("stays"))
    emit("judged_control stays", len(stays))
    for field, label in (("units", "stay_unit"), ("files", "stay_file")):
        items = [row for stay in stays for row in rows(stay.get(field))]
        emit_tally("judged_control " + label, tally_field(items, "reason", why_words))
    # A hold has no `reason`: it has the `why` of its entities, the `edge` of
    # those that follow them, and the `kind` of what it answers.
    holds = rows(control.get("holds")) or rows(ladders.get("holds"))
    emit("judged_control holds", len(holds))
    emit_tally("judged_control hold by_state",
               tally_field(holds, "state", lambda word: known(HOLD_STATES, word)))
    for field, key, label in (("keys", "why", "hold"), ("tied", "edge", "hold tied"),
                              ("origin", "kind", "hold origin")):
        items = [row for hold in holds for row in rows(hold.get(field))]
        emit_tally("judged_control " + label, tally_field(items, key, why_words))


def count_comparison(summary):
    readers = obj(summary.get("emitted_readers"))
    for field in READER_FIELDS:
        emit_number("emitted_readers " + field, readers.get(field))
    # The by-compiler readers are already included in accepted_undecided.
    decided = number(readers.get("decided_by_records"))
    undecided = number(readers.get("accepted_undecided"))
    if decided is not None and undecided is not None:
        emit("emitted_readers accepted", decided + undecided)

    # A run without a published image can have only the second list.
    # This subset also includes earlier doubts that have since cleared.
    for field, key, label, allowed in (
            ("emitted", "result", "emitted_result", RESULTS),
            ("unconfirmed", "now", "unconfirmed_now", NOW)):
        answers = summary.get(field)
        if isinstance(answers, list):
            tally = dict.fromkeys(allowed.values(), 0)
            for row in rows(answers):
                result = row.get(key)
                add(tally, allowed.get(result, "other") if isinstance(result, str) else "other")
            emit_tally(label, tally)

    released = obj(summary.get("released_by_code_comparison"))
    places = obj(released.get("rows"))
    for field in ROW_PLACES:
        emit_number("released_rows " + field, places.get(field))


def count_digest(summary):
    """Who decided, and what the outcome digest said, if the run asked for it."""
    for field in RUN_COUNTS:
        emit_number("run " + field, summary.get(field))
    table = obj(summary.get("digest_table"))
    for records in DIGEST_RECORDS:
        for says in DIGEST_SAYS:
            emit_number("digest_table %s %s" % (records, says),
                        obj(table.get(records)).get(says))
    split = obj(summary.get("decided_by_digest_as"))
    emit_number("decided_by_digest_as equal", split.get("equal"))
    for name in TEXT_CLASSES:
        emit_number("decided_by_digest_as equal_in_core " + name,
                    obj(split.get("equal_in_core")).get(name))
    for field in DIGEST_READERS:
        emit_number(field + " readers", obj(summary.get(field)).get("readers"))
    for field in TEXT_FIELDS:
        for part in ("readers", "rows"):
            emit_number("%s %s" % (field, part), obj(summary.get(field)).get(part))


def count_summary(summary):
    rounds = rows(summary.get("rounds"))
    emit("run_stop " + known(STOPS, summary.get("stop_reason")), 1)
    emit("run rounds", len(rounds))
    if rounds:
        first = rounds[0]
        attempted = obj(first.get("attempted"))
        if attempted:
            count_sides("plan_1 attempted", attempted)
        else:
            count_sides("plan_1", first)
        emit_tally("plan_1 stay_seeds_by_rule",
                   map_keys(first.get("stay_seeds_by_rule"), rule_words))
        emit_tally("plan_1 sites_by_reason", map_keys(first.get("sites_by_reason"), site_words))
        # With a judge the first round holds what the judge left of it. The
        # places of the plan it began with are in its first new plan.
        replans = rows(obj(first.get("site_ladders")).get("replans"))
        if replans:
            emit_tally("first_plan sites",
                       map_keys(replans[0].get("counts"), lambda key: known(PLACES, key)))
    count_sides("census", obj(summary.get("stayer_census")))
    for field in ("stay_roots_total", "stay_followers_total"):
        emit_number("census " + field, summary.get(field))
    for part in ("readers", "rows"):
        emit_number("released_by_digest " + part, obj(summary.get("released_by_digest")).get(part))
    count_comparison(summary)
    count_digest(summary)
    for i, item in enumerate(rounds, 1):
        ladders = obj(item.get("site_ladders"))
        control = ladders.get("judged_control")
        if isinstance(control, dict):
            emit("run round", i)
            count_control(control, ladders)
    phases = obj(summary.get("phases"))
    for name in PHASES:
        phase = obj(phases.get(name))
        if number(phase.get("wall_ns")) is not None:
            emit("phase %s wall_ms" % name, phase["wall_ns"] // 1000000)
        if number(phase.get("peak_rss_max")) is not None:
            emit("phase %s peak_rss_mib" % name, phase["peak_rss_max"] >> 20)


def count_sides(label, sides):
    for name in ("movers", "stayers", "followers", "unexplained"):
        emit_number(label + " " + name, sides.get(name))
    emit_tally(label + " by_rule", map_keys(sides.get("by_rule"), rule_words))
    emit_tally(label + " by_class", map_keys(sides.get("pinned_by_class"), site_words))


# Every judgment of the run, in order.

def judged_rounds(folder):
    found = []
    try:
        names = os.listdir(folder)
    except (OSError, ValueError):
        raise Stop("rounds")
    for name in names:
        if re.match(r"site-ladders-[0-9]+\.json\Z", name):
            value = number(obj(read_json(os.path.join(folder, name), "rounds"))
                           .get("verify_round"))
            if value is not None:
                found.append(value)
    if not found:
        raise Stop("rounds")
    return sorted(set(found))


def shard_files(store, verify_round):
    try:
        top = os.path.join(store, "shards")
        found = [os.path.join(top, plan, "verify.%d" % verify_round) for plan in os.listdir(top)]
        found = [folder for folder in found if os.path.isdir(folder)]
        if len(found) != 1:
            raise Stop("store")
        paths = [os.path.join(found[0], name) for name in sorted(os.listdir(found[0]))]
        return [path for path in paths if os.path.isfile(path)]
    except (OSError, ValueError):
        raise Stop("store")


def dump(slip, path):
    env = dict(os.environ, SLIP_HARNESS="1")
    try:
        done = subprocess.run([slip, "dump", path], env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        if done.returncode != 0:
            raise Stop("slip")
        return obj(obj(json.loads(done.stdout.decode("utf-8", "replace"))).get("sections"))
    except (OSError, ValueError, RecursionError):
        raise Stop("slip")


def cause_words(text):
    if not isinstance(text, str):
        return "other"
    if text in FIXED_CAUSES or text in FINDINGS or text in CAUSE_STATES:
        return text
    state, _, word = text.rpartition(" ")
    if state not in CAUSE_STATES:
        state = "" if not state else "other"
    if word in CAUSES:
        shown = word
    elif state == "pending" and word in CAUSE_AREAS:
        shown = word
    elif word.split("/", 1)[0] in CAUSE_FAMILIES and "/" in word:
        shown = word.split("/", 1)[0] + " other"
    else:
        shown = "other"
    return (state + " " + shown).strip()


def kind_words(text):
    if not isinstance(text, str):
        return "other"
    allowed = NOT_WAIVED_KINDS | FINDINGS | KEY_KINDS
    return "+".join(sorted(set(known(allowed, part) for part in text.split("+"))))


def count_judgments(rounds_dir, store, slip):
    for i, verify_round in enumerate(judged_rounds(rounds_dir), 1):
        count_judgment("judgment_%d" % i, verify_round, store, slip)


def count_judgment(label, verify_round, store, slip):
    counts = dict.fromkeys(("verified", "vbo", "rejected", "not_parsed"), 0)
    refused = {}
    paths = shard_files(store, verify_round)
    for path in paths:
        sections = dump(slip, path)
        kind = obj(sections.get("verdict")).get("kind")
        not_waived = rows(obj(sections.get("causes")).get("not_waived"))
        if obj(sections.get("outcome")).get("status") != "ok":
            add(counts, "not_parsed")
        elif kind == "verified":
            add(counts, "verified")
        elif kind == "mismatch" and not not_waived:
            add(counts, "vbo")
        else:
            add(counts, "rejected")
            triples = set()
            for row in not_waived:
                triples.add("%s : %s : %s" % (known(NOT_WAIVED_RULES, row.get("rule")),
                                              cause_words(row.get("cause")),
                                              kind_words(row.get("kind"))))
            for triple in triples:
                add(refused, triple)
    emit(label + " verify_round", verify_round)
    emit(label + " readers", len(paths))
    emit(label + " accepted", counts["verified"] + counts["vbo"])
    for name in ("verified", "vbo", "rejected", "not_parsed"):
        emit(label + " " + name, counts[name])
    # One reader counts once under each of its triples (rule, cause, kind).
    emit_tally(label + " not_waived", refused)


# The list of causes.

def ready_steps(item):
    """The kinds of step of `item` whose line can be used as it stands."""
    found = set()
    for step in rows(item.get("resolutions")):
        line = step.get("line")
        if isinstance(line, str) and line and step.get("needs") is None:
            label = "ready_step_workaround" if step.get("workaround") is True else "ready_step"
            found.add(label + " " + known(LIST_STEPS, step.get("step")))
    return found


def count_conflicts(listed):
    items = rows(listed.get("items"))
    emit("conflicts items", len(items))
    for order, label in ((1, "root"), (2, "later_error")):
        emit("conflicts " + label, sum(number(i.get("order")) == order for i in items))
    for field, allowed in (("label", LIST_LABELS), ("class", LIST_CLASSES),
                           ("kind", LIST_KINDS), ("state", LIST_STATES)):
        emit_tally("conflicts " + field,
                   tally_field(items, field, lambda word, allowed=allowed: known(allowed, word)))

    # The roots alone: a later error can vanish with the item it comes after.
    roots = [i for i in items if number(i.get("order")) == 1]
    for field, allowed in (("label", LIST_LABELS), ("class", LIST_CLASSES)):
        emit_tally("conflicts root_" + field,
                   tally_field(roots, field, lambda word, allowed=allowed: known(allowed, word)))

    # A reader can stand under more than one item, so the sum can be larger
    # than the number of readers. The header tells them apart.
    readers = obj(listed.get("readers"))
    for field in LIST_READERS:
        emit_number("conflicts readers " + field, readers.get(field))
    blocked = [number(readers.get(field)) for field in LIST_BLOCKED]
    if None in blocked:
        emit("conflicts blocked_readers_no_total_in_file", 1)
    else:
        emit("conflicts blocked_readers_distinct", sum(blocked))
    emit("conflicts blocked_readers_summed_over_items",
         sum(number(obj(item.get("readers")).get("count")) or 0 for item in items))

    for field in LIST_DECIDED:
        emit_number("conflicts " + field, listed.get(field))
    emit_number("conflicts proposed_movers", listed.get("proposed"))
    emit_number("conflicts declared_stays", listed.get("declared_stays"))
    emit_number("conflicts look_past_plans", obj(listed.get("look_past")).get("plans"))
    emit("conflicts tool_gaps", len(rows(listed.get("tool_gaps"))))

    # An item counts once under each kind of step that it has.
    steps, without = {}, 0
    for item in items:
        found = ready_steps(item)
        for step in found:
            add(steps, step)
        without += not found
    emit_tally("conflicts", steps)
    emit("conflicts without_ready_step", without)
    count_gaps("conflicts", listed, items)


def digest_reason(text):
    """The front end's word in a digest's reason; the reason itself is never printed."""
    if text.startswith("source: "):
        return "source"
    for word in DIGEST_REASONS:
        if re.search(r"\b%s\b" % word, text):
            return word
    return "other"


def count_worse(label, holder):
    """The round that made readers worse, if the search ended on one."""
    worse = holder.get("got_worse")
    if not isinstance(worse, dict):
        return
    emit(label + " got_worse kept", int(worse.get("kept") is True))
    for field in GOT_WORSE:
        emit_number("%s got_worse %s" % (label, field), worse.get(field))


def count_gaps(label, listed, items):
    """What the list says of itself: items that no step helps, by the part of the
    tool that has no answer; the digest's reasons; readers that had no verdict."""
    for field in ("items_without_a_step", "items_total", "readers_without_a_verdict"):
        emit_number("%s %s" % (label, field), listed.get(field))
    gaps, reasons, readers = {}, {}, {}
    for item in items:
        step = item.get("step")
        if isinstance(step, str):
            found = LIST_GAP.match(step)
            add(gaps, LIST_GAPS.get(found.group(1), "other") if found else "other")
        why = item.get("digest_reason")
        if isinstance(why, str):
            word = digest_reason(why)
            add(reasons, word)
            add(readers, word, number(obj(item.get("readers")).get("count")) or 0)
    emit_tally(label + " gap_of_the_tool", gaps)
    emit_tally(label + " digest_reason", reasons)
    emit_tally(label + " digest_reason_readers", readers)
    count_worse(label, listed)


# The step times.

def step_word(name):
    """The word of the step `name`, without the number of a step taken again."""
    if not isinstance(name, str):
        return "other"
    return STEP_NAMES.get(STEP_NUMBER.sub("", name, count=1), "other")


def milliseconds(value):
    """The seconds `value` in whole milliseconds, or None if it is no such number."""
    if type(value) not in (int, float) or not 0 <= value < 1e12:
        return None
    return int(round(value * 1000))


def count_run_times(times):
    end = times.get("end")
    status = re.match(r"exit ([0-9]{1,3})\Z", end) if isinstance(end, str) else None
    if status:
        emit("run_times end exit", 1)
        emit("run_times exit_status", int(status.group(1)))
    else:
        emit("run_times end " + known(STEP_ENDS, end), 1)
    if times.get("last_step") is not None:
        emit("run_times last_step " + step_word(times["last_step"]), 1)
    emit_number("run_times wall_ms", milliseconds(times.get("wall_s")))
    emit_number("run_times top_process_peak_mib", number(times.get("top_process_peak_mib")))
    steps = rows(times.get("steps"))
    emit("run_times steps", len(steps))
    # One group of lines for each step, in the order of the run. A step that
    # the run took more than once has the sum of its times and its largest size.
    order, taken, wall, size = [], {}, {}, {}
    for step in steps:
        word = step_word(step.get("name"))
        if word not in taken:
            order.append(word)
        add(taken, word)
        add(wall, word, milliseconds(step.get("wall_s")) or 0)
        size[word] = max(size.get(word, 0), number(step.get("top_process_mib")) or 0)
    for word in order:
        emit("step %s times" % word, taken[word])
        emit("step %s wall_ms" % word, wall[word])
        emit("step %s top_process_mib" % word, size[word])


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise Stop("usage")


def main(argv):
    parser = Parser(prog="counts.py", add_help=False, allow_abbrev=False)
    for name in ("parse-out", "parse-err", "summary", "rounds-dir", "store", "slip",
                 "conflicts", "run-times"):
        parser.add_argument("--" + name)
    args = parser.parse_args(argv)
    judgment = (args.rounds_dir, args.store, args.slip)
    if (args.parse_out is None) != (args.parse_err is None) \
            or any(judgment) != all(judgment) \
            or not (args.parse_out or args.summary or args.conflicts or args.run_times
                    or all(judgment)):
        raise Stop("usage")
    if args.parse_out is not None:
        count_parse(read_text(args.parse_out, "parse_out"),
                    read_text(args.parse_err, "parse_err"))
    if args.summary is not None:
        summary = read_json(args.summary, "summary")
        if not isinstance(summary, dict):
            raise Stop("summary")
        count_summary(summary)
    if all(judgment):
        count_judgments(*judgment)
    if args.conflicts is not None:
        listed = read_json(args.conflicts, "conflicts")
        if not isinstance(listed, dict) or not isinstance(listed.get("items"), list):
            raise Stop("conflicts")
        count_conflicts(listed)
    if args.run_times is not None:
        times = read_json(args.run_times, "run_times")
        if not isinstance(times, dict) or not isinstance(times.get("steps"), list):
            raise Stop("run_times")
        count_run_times(times)


def run(argv):
    try:
        main(argv)
        sys.stdout.flush()
        return 0
    except Stop as stop:
        key = stop.key
    except KeyboardInterrupt:
        key = "internal"
    except Exception:  # the text of an exception can hold a path or a name
        key = "internal"
    sys.stderr.write(ERRORS[key] + "\n")
    return 1


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
