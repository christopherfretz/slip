//! What a finished unit starts, as one owned answer of the front end
//! (`docs/wp/WP-674.md` §1).
//!
//! The front end's call for it decides how each variable of a unit is
//! initialised, on the tree that the parse left, and takes the unit. So it is
//! the last thing asked of a unit: whoever reads the tree reads it before
//! ([`crate::parse_observer_then`]), and the answer names declarations of a
//! tree that is gone.
//!
//! **The pinned front end has no such call.** [`StartList::of`] stands in for
//! it and is the one place to change when the pin moves: it reads the facts
//! of a parse with [`crate::ParseOptions::start_up`]. Its variables are the
//! front end's. Its order is not: the entries stand by declaration, those
//! with a priority among the others, and none is marked [`StartEntry::if_used`].

use crate::kiln::ast::decl::{DeclKind, TemplLinkKind, TlsKind};
use crate::kiln::ast::static_init::{StaticDestruction, StaticInit};
use crate::kiln::ast::templates::SpecKind;
use crate::kiln::ast::{Ast, DeclId};

/// The variables of a unit and the order of their start-up. Complete for the
/// unit: one without a row has an initialiser that is still dependent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartList {
    /// One row for each variable, by the declaration that holds its
    /// initialiser, else its definition.
    pub variables: Vec<VariableStart>,
    /// What needs code at start-up, in the order that the front end emits it.
    /// Where the standard leaves the order open, it is the front end's choice
    /// and no property of the program.
    pub order: Vec<StartEntry>,
}

/// How one variable is initialised and destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariableStart {
    pub decl: DeclId,
    pub init: StaticInit,
    /// `None`: not decided.
    pub destruction: Option<StaticDestruction>,
}

/// One action of the start-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartEntry {
    /// As [`VariableStart::decl`].
    pub decl: DeclId,
    pub phase: StartPhase,
    /// It is there only if the code of the unit uses the variable, which the
    /// front end does not know.
    pub if_used: bool,
}

/// The group that an entry starts with. The groups run in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartPhase {
    /// `init_priority(n)`, the lowest first.
    Prioritized(u32),
    /// The standard leaves the order open.
    Unordered,
    /// By definition in the unit.
    Ordered,
    /// At the first use in each thread.
    PerThread,
}

/// Why a unit has no list. Never the same as an empty one. A unit that the
/// parse did not finish is not handed out, so none of these is for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoStartList {
    /// The unit is no C++.
    NotCxx,
    /// The unit has errors.
    Errors,
    /// The parse was not asked for the facts. Only the stand-in says so.
    NotRecorded,
}

impl std::fmt::Display for NoStartList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NoStartList::NotCxx => "the unit is not C++",
            NoStartList::Errors => "the unit has errors",
            NoStartList::NotRecorded => "the parse recorded no start-up facts",
        })
    }
}

impl StartList {
    /// The list of a finished unit, from the facts of its parse.
    ///
    /// # Errors
    ///
    /// The parse did not record the facts.
    pub fn recorded(ast: &Ast) -> Result<StartList, NoStartList> {
        if !ast.static_init_facts {
            return Err(NoStartList::NotRecorded);
        }
        let mut out = StartList::default();
        for decl in ast.decls.ids() {
            let Some(var) = ast.decls.var(decl) else { continue };
            let Some(fact) = var.spec.static_init_fact() else { continue };
            let (init, destruction) = (fact.init, fact.destruction);
            out.variables.push(VariableStart { decl, init, destruction });
            let runs = !matches!(init, StaticInit::Constant | StaticInit::EarlyStatic)
                || destruction == Some(StaticDestruction::Registered);
            if runs && !ast.is_function_local(decl) {
                let phase = if var.spec.tls() != TlsKind::None {
                    StartPhase::PerThread
                } else if instantiated(ast, decl) {
                    StartPhase::Unordered
                } else {
                    StartPhase::Ordered
                };
                out.order.push(StartEntry { decl, phase, if_used: false });
            }
        }
        out.order.sort_by_key(|e| e.phase);
        Ok(out)
    }

    /// What the call answers for a unit: as [`StartList::recorded`], and
    /// nothing for one that the call refuses as a whole.
    pub(crate) fn of(ast: &Ast, cxx: bool, errors: u32) -> Result<StartList, NoStartList> {
        if !cxx {
            Err(NoStartList::NotCxx)
        } else if errors > 0 {
            Err(NoStartList::Errors)
        } else {
            StartList::recorded(ast)
        }
    }
}

fn instantiated(ast: &Ast, d: DeclId) -> bool {
    let kind = match ast.templ_link(d).get() {
        Some((TemplLinkKind::Specialization, _)) => ast.spec_info(d).map(|i| i.1.kind),
        Some((TemplLinkKind::MemberOfSpecialization, _)) => {
            ast.member_spec_info(d).map(|i| i.1.kind)
        }
        _ => None,
    };
    let of_template = ast.decls.get(d).kind() == DeclKind::VarTemplateSpecialization;
    kind.map_or(of_template, |k| k != SpecKind::ExplicitSpecialization)
}
