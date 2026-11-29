//! Pure claim-checking outcomes, reports, and `Declared` assumption validation
//! (`docs/design/08-transform-api-v1.md` §7.3, §9.3; `spec/verify.md`).
//! Work package WP-186 (API-D4a).
//!
//! Model-only: no Kiln, no `slip_script`. The Kiln-backed evaluator and AST
//! checker live in `slip_digest::claims` and return these types so that
//! API-D4b and `slip_verify`'s verdict logic can consume them without linking
//! Kiln.

use std::fmt;

use slip_model::claims::{AssumedSite, AssumedValue, BytePlace, RootShape, TypedClaim};
use slip_model::declared::Declared;

// ---------------------------------------------------------------------------
// Root site reports (08 §9.3 rule 4)

/// A call expression found inside a root site's argument expressions (or
/// receiver object expression), which will be dropped together with the root
/// call and MUST be listed in the verification report.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DroppedCall {
    /// Place of the call expression inside the root's arguments.
    pub place: BytePlace,
    /// Human-readable callee name if resolvable (e.g. `"log_flag"`).
    pub callee: Option<String>,
}

/// One root site found by the trusted base in a translation unit (`08` §9.3
/// rule 4).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RootSiteReport {
    /// Byte range of the root call expression in the pre-image file.
    pub place: BytePlace,
    /// Raw 1-based Kiln `ExprId` of the matched `CallExpr` /
    /// `CXXMemberCallExpr` (0 when constructed without a Kiln AST in pure unit
    /// tests). Keying overrides by this exact call node prevents implicit
    /// conversions wrapping the call (e.g. `IntegralToBoolean`) from masking
    /// the callee's return type (WP-186 FR1 W2).
    pub expr_id: u32,
    /// The declared root assumption shape matched at this site.
    pub shape: RootShape,
    /// The assumed value declared for `shape`.
    pub value: AssumedValue,
    /// Every call inside the root's argument expressions (dropped with it).
    pub dropped_calls: Vec<DroppedCall>,
}

// ---------------------------------------------------------------------------
// Configuration-dependence marks (08 §9.3 rule 7)

/// Why a constant read during claim evaluation depends on the build
/// configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigDepKind {
    /// The constant's initialiser holds a macro expansion.
    MacroInInitializer,
    /// A `#if` / `#ifdef` / `#ifndef` / `#elif` / `#else` chose the
    /// constant's definition.
    ConditionalDirective,
}

/// One configuration-dependence mark attached to a proved claim (`08` §9.3
/// rule 7).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConfigDep {
    /// Name of the constant entity read (or `"<unnamed>"`).
    pub constant: String,
    /// Name of the macro whose definition/value influenced the constant.
    pub macro_name: String,
    pub kind: ConfigDepKind,
}

// ---------------------------------------------------------------------------
// Claim check outcomes (WP-186 deliverable 6)

/// A claim proved by the trusted base.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProvedClaim {
    /// Place of the part the claim keeps (the other operand for `neutral`, the
    /// taken branch for `decided`, `None` for `constant` and `same_value`
    /// where the whole expression is replaced or compared), for API-D4b to
    /// match against the site.
    pub kept: Option<BytePlace>,
    /// Root sites actually used while evaluating this claim.
    pub used_roots: Vec<RootSiteReport>,
    /// Configuration-dependence marks collected during evaluation.
    pub config_deps: Vec<ConfigDep>,
}

/// Why a claim is a **Finding** (a transform error: the claim contradicts
/// `Declared` or evaluates to a different value than claimed).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FindingReason {
    /// A claim assumed a root shape that `Declared.assumptions` does not hold.
    UndeclaredAssumption { shape: RootShape },
    /// A claim assumed a value for a declared root shape that differs from
    /// `Declared.assumptions`.
    AssumptionValueMismatch { shape: RootShape, declared: AssumedValue, claimed: AssumedValue },
    /// A claim assumed a value at a place that is NOT a root site found by the
    /// checker (`08` §9.3 rule 4).
    AssumedSiteNotARoot { shape: RootShape },
    /// More than one canonical `FunctionDecl` in the translation unit has the
    /// root shape's spelled qualified name (overloads, anonymous-namespace
    /// functions, template specialisations, or instances of member templates).
    AmbiguousRootCallee { callee: String, count: usize },
    /// The declared root assumption value is of the wrong kind or out of range
    /// for the callee's return type (`08` §7.2 rule 6); never masked.
    InvalidRootValue { shape: RootShape, callee_type: String, detail: String },
    /// The claimed expression evaluated to a different value than the claim
    /// asserted (e.g. `constant(e)` got a different value, `decided(c)` got
    /// the opposite bool, `neutral(x)` got the absorbing value, or `same_value`
    /// had unequal value representations).
    ValueMismatch { expected: String, actual: String },
    /// `neutral` claim named a logical operator that disagrees with the
    /// built-in operator found in the pre-image tree.
    OperatorMismatch { claimed: &'static str, actual: &'static str },
    /// `same_value` pre-image and post-image expressions do not have the same
    /// cv-unqualified scalar non-pointer type after lvalue-to-rvalue.
    TypeMismatch { pre_type: String, landed_type: String },
}

impl fmt::Display for FindingReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindingReason::UndeclaredAssumption { shape } => {
                write!(f, "assumption `{}` is not declared in Declared", shape.callee)
            }
            FindingReason::AssumptionValueMismatch { shape, declared, claimed } => {
                write!(
                    f,
                    "assumption `{}` declares {declared:?} but claim assumed {claimed:?}",
                    shape.callee
                )
            }
            FindingReason::AssumedSiteNotARoot { shape } => {
                write!(f, "assumed site for `{}` is not a matching root site", shape.callee)
            }
            FindingReason::AmbiguousRootCallee { callee, count } => {
                write!(
                    f,
                    "root callee `{callee}` is ambiguous ({count} canonical function declarations in TU)"
                )
            }
            FindingReason::InvalidRootValue { shape, callee_type, detail } => {
                write!(
                    f,
                    "root value for `{}` is invalid for return type `{callee_type}`: {detail}",
                    shape.callee
                )
            }
            FindingReason::ValueMismatch { expected, actual } => {
                write!(f, "expected {expected}, evaluated to {actual}")
            }
            FindingReason::OperatorMismatch { claimed, actual } => {
                write!(f, "claimed operator `{claimed}`, tree has built-in `{actual}`")
            }
            FindingReason::TypeMismatch { pre_type, landed_type } => {
                write!(
                    f,
                    "same_value type mismatch: pre-image `{pre_type}` vs landed `{landed_type}`"
                )
            }
        }
    }
}

/// Why a claim is **`NotProved`** (refusal, NEVER a finding and NEVER proved):
/// not evaluable, side effect, disallowed shape, macro in dropped extent, or
/// node not found.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NotProvedReason {
    /// Claimed node could not be located uniquely in the pre-image (or
    /// post-image for `same_value`) AST.
    NodeNotFound { detail: String },
    /// Expression could not be evaluated under run-time semantics without
    /// guessing (unknown value, `is_constant_evaluated`, `if consteval`,
    /// opaque call, non-visible body, virtual/indirect call, etc.).
    NotEvaluable { detail: String },
    /// Expression (or dropped operand) has a possible side effect under the
    /// conservative check (`08` §7.2 rule 4).
    SideEffect { detail: String },
    /// AST shape is not allowed by the claim kind's rules (`08` §9.3 rule 1,
    /// §7.3): overloaded `&&`/`||`, `if` with init-statement or condition
    /// declaration, `while`/`for` decided `true`, `for` with init-statement,
    /// `do`/`while` decided `true` or with bound `break`/`continue`,
    /// non-scalar/pointer/array type for `same_value`, or landed expression
    /// not usable in constant expressions.
    DisallowedShape { detail: String },
    /// Untaken branch holds a reachable label (named label or `case`/`default`
    /// of an enclosing `switch`).
    LabelInUntakenBranch { label: String },
    /// Dropped part holds a coroutine operator (`co_await`, `co_yield`,
    /// `co_return`).
    CoroutineInDroppedPart { kind: &'static str },
    /// Dropped extent holds a macro invocation (`08` §9.3 rule 7).
    MacroInDroppedExtent { macro_name: String },
    /// Internal evaluator error (e.g. a caught panic inside Kiln's
    /// `Oven::try_fold`). Always fails closed as `NotProved`.
    InternalError { detail: String },
    /// The part the claim keeps (the other operand of `&&`/`||`, the taken
    /// branch of `?:`) does not have the type and value category of the
    /// expression it replaces, as the place sees them (`spec/verify.md`
    /// §11.5, `08` §9.2 rule 5; WP-186 FR3 WA2).
    KeptTypeDiffers { detail: String },
}

impl fmt::Display for NotProvedReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotProvedReason::NodeNotFound { detail } => write!(f, "node not found: {detail}"),
            NotProvedReason::NotEvaluable { detail } => write!(f, "not evaluable: {detail}"),
            NotProvedReason::SideEffect { detail } => write!(f, "side effect: {detail}"),
            NotProvedReason::DisallowedShape { detail } => write!(f, "disallowed shape: {detail}"),
            NotProvedReason::LabelInUntakenBranch { label } => {
                write!(f, "label `{label}` in untaken branch")
            }
            NotProvedReason::CoroutineInDroppedPart { kind } => {
                write!(f, "coroutine `{kind}` in dropped part")
            }
            NotProvedReason::MacroInDroppedExtent { macro_name } => {
                write!(f, "macro `{macro_name}` in dropped extent")
            }
            NotProvedReason::InternalError { detail } => write!(f, "internal error: {detail}"),
            NotProvedReason::KeptTypeDiffers { detail } => {
                write!(f, "kept part differs in type or value category: {detail}")
            }
        }
    }
}

/// The three-way outcome of checking one [`TypedClaim`] (WP-186 deliverable 6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ClaimOutcome {
    /// Claim is proved under the declared assumptions.
    Proved(ProvedClaim),
    /// Transform error: contradicts `Declared` or evaluates to another value.
    Finding { reason: FindingReason, place: BytePlace },
    /// Refused: not evaluable, side effect, disallowed shape, or macro in drop.
    /// NEVER a `Finding` and NEVER `Proved`.
    NotProved { reason: NotProvedReason, place: BytePlace },
}

// ---------------------------------------------------------------------------
// Pure Declared-vs-Claim validation (no Kiln needed)

/// Verify that every [`AssumedSite`] carried by `claim` names a root
/// assumption present in `declared.assumptions()` with the exact declared
/// value. Returns `Err(Box<(reason, site_place)>)` on the first violation.
pub fn validate_claim_assumptions(
    claim: &TypedClaim,
    declared: &Declared,
) -> Result<(), Box<(FindingReason, BytePlace)>> {
    let decls = declared.assumptions();
    for site in &claim.assumed {
        match decls.binary_search_by(|a| a.shape.cmp(&site.shape)) {
            Ok(idx) => {
                let d = &decls[idx];
                if d.value != site.value {
                    return Err(Box::new((
                        FindingReason::AssumptionValueMismatch {
                            shape: site.shape.clone(),
                            declared: d.value.clone(),
                            claimed: site.value.clone(),
                        },
                        site.place.clone(),
                    )));
                }
            }
            Err(_) => {
                return Err(Box::new((
                    FindingReason::UndeclaredAssumption { shape: site.shape.clone() },
                    site.place.clone(),
                )));
            }
        }
    }
    Ok(())
}

/// Verify that every assumed site of `claim` matches one of the trusted-base
/// `roots` found in the unit (same `place`, `shape`, and `value`).
pub fn match_assumed_sites<'a>(
    assumed: &[AssumedSite],
    roots: &'a [RootSiteReport],
) -> Result<Vec<&'a RootSiteReport>, Box<(FindingReason, BytePlace)>> {
    let mut matched = Vec::with_capacity(assumed.len());
    for site in assumed {
        let Some(root) = roots.iter().find(|r| r.place == site.place && r.shape == site.shape)
        else {
            return Err(Box::new((
                FindingReason::AssumedSiteNotARoot { shape: site.shape.clone() },
                site.place.clone(),
            )));
        };
        if root.value != site.value {
            return Err(Box::new((
                FindingReason::AssumptionValueMismatch {
                    shape: site.shape.clone(),
                    declared: root.value.clone(),
                    claimed: site.value.clone(),
                },
                site.place.clone(),
            )));
        }
        matched.push(root);
    }
    Ok(matched)
}
