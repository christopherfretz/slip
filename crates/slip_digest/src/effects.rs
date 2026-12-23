//! The effects unit (`spec/digest.md` §2.1a): the instantiated variables
//! whose definitions do something at start-up or at exit, in the order the
//! front end instantiates them, each with its place among the unit's
//! ordinary variables.
//!
//! The initialisation of such a variable is unordered
//! ([basic.start.dynamic]/1), and what compilers do instead is read off
//! what the unit instantiates and where: clang runs them in the order of
//! their instantiations, g++ each where the unit first needs it, between
//! the variables defined before and after that point. A candidate that
//! overload resolution drops can move either without changing anything
//! that is chosen, so the list is compared as it is.
//!
//! The place is not the declaration that names the variable but the gap it
//! falls in ([`Anchor`]): moving a function across a variable changes the
//! gap and not the function, and moving the first reference to another
//! function in one gap changes nothing either compiler does.
//!
//! What the front end records is read in one function ([`recorded`]) into
//! one shape ([`Recorded`]), and an entry is written in one function
//! ([`write_entry`]).

use std::collections::HashMap;

use slip_kiln::kiln::ast::decl::TlsKind;
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::digests::GroupClass;
use slip_model::keys::Key;

use crate::Cause;
use crate::order::Step;
use crate::stream::Stream;
use crate::units::Written;
use crate::walk::Walk;

/// A recorded place the walk of the unit's written members does not meet.
const PLACE_UNKNOWN: Cause = Cause::Unaccounted("effects/place");
/// The first need is written in a default argument or default member
/// initialiser: the recorded place is g++'s, and clang's, the first use of
/// that argument or initialiser, is not recorded.
const IF_USED: Cause = Cause::Unaccounted("effects/if-used");
/// An `extern template` names the entry's variable or its class: another
/// unit may define it, and where g++ places a definition in this one is not
/// recorded.
const EXTERN_DECL: Cause = Cause::Unaccounted("effects/extern-template");
/// The front end did not decide whether the variable does anything at
/// start-up or at exit.
const UNDECIDED: Cause = Cause::Unaccounted("effects/start-up-verdict");

/// What a variable's definition does at start-up and at exit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StartUp {
    /// Nothing: static initialisation and no registered destructor.
    Nothing,
    /// Dynamic initialisation or a registered destructor.
    Runs,
    /// The front end has no verdict, which is never [`StartUp::Nothing`].
    Undecided,
}

/// The front end's verdict on variable `d`.
fn start_up(ast: &Ast, d: DeclId) -> StartUp {
    let Some(fact) = ast.static_init_fact(d) else { return StartUp::Undecided };
    match (fact.init, fact.destruction) {
        (StaticInit::Dynamic, _) | (_, Some(StaticDestruction::Registered)) => StartUp::Runs,
        (StaticInit::NotEvaluated(_), _) | (_, None) => StartUp::Undecided,
        (
            StaticInit::Constant | StaticInit::EarlyStatic,
            Some(StaticDestruction::Trivial | StaticDestruction::Constant),
        ) => StartUp::Nothing,
    }
}

/// A point of the unit, as the front end records it: by a declaration, not
/// by a location.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Point {
    /// The member of the innermost enclosing namespace that contains the
    /// point. With `after`, the member the unit completed last before the
    /// point, at any namespace depth and never a namespace; `None` if it
    /// completed none.
    pub(crate) at: Option<DeclId>,
    pub(crate) after: bool,
    /// In a class, or in one nested in it: the static data member whose
    /// initialiser contains the point; with `member_after`, the last one
    /// before it. What is parsed at the closing brace comes after them all.
    pub(crate) member: Option<DeclId>,
    pub(crate) member_after: bool,
}

/// One instantiated variable definition as the front end records it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Recorded {
    pub(crate) var: DeclId,
    /// Where the unit first needs the definition.
    pub(crate) point: Point,
    pub(crate) flags: Flags,
}

/// The marks of a [`Recorded`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent marks of one definition")]
pub(crate) struct Flags {
    /// Defined with what the unit left pending at its end.
    pub(crate) drained: bool,
    /// Needed inside another instantiation: the point is where that one was
    /// needed. A right program that changes from a direct need to one of
    /// these in the same gap is refused; that is a stated limit.
    pub(crate) chained: bool,
    /// Needed by an imported unit.
    pub(crate) imported: bool,
    /// Defined by an explicit instantiation of the variable or its class.
    pub(crate) explicit: bool,
    /// At the first need the front end was in a default argument or default
    /// member initialiser, at any depth of instantiation; what is defined
    /// for such a need has the mark too ([`IF_USED`]). A variable needed
    /// before in ordinary code does not get it.
    pub(crate) if_used: bool,
    /// An explicit instantiation declaration names the variable or its
    /// class, anywhere in the unit ([`EXTERN_DECL`]).
    pub(crate) extern_decl: bool,
}

/// The unit's instantiated variable definitions in instantiation order.
/// `None` if the front end does not record them, which is never the empty
/// list: a unit without the record promises nothing about them.
///
/// The one reader of the front end's record. It has none yet: its tables
/// `ref_var_insts` and `end_of_tu_defs` leave out a variable instantiated
/// inside another instantiation, and give the second kind no place. The
/// verdicts ([`start_up`]) have to come with it.
fn recorded(_w: &Walk<'_>) -> Option<Vec<Recorded>> {
    None
}

/// Where a variable stands among the ordinary ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Anchor {
    /// Before the first variable that counts.
    Start,
    /// Between this variable and the next that counts.
    After(DeclId),
}

/// The gap before a member of the unit and the one after it, each named by
/// the last variable that counts.
#[derive(Clone, Copy, Debug)]
struct Gap {
    before: Option<DeclId>,
    after: Option<DeclId>,
    /// The walk entered it: its members have gaps of their own.
    scope: bool,
}

/// The gaps of the unit, by each written member the walk of `<order>`
/// meets.
struct Gaps {
    of: HashMap<DeclId, Gap>,
}

/// The verdict on a variable, [`start_up`] but in tests.
type Verdict<'v> = &'v dyn Fn(&Ast, DeclId) -> StartUp;

impl Gaps {
    /// The gaps between the variables of storage `thread`. A variable
    /// counts unless it does nothing at start-up and at exit: crossing such
    /// a one changes no order. An undecided one counts, which only tells
    /// more gaps apart. The variables of a thread are initialised apart
    /// from the static ones.
    fn new(w: &mut Walk<'_>, s: &mut Stream, thread: bool, verdict: Verdict<'_>) -> Gaps {
        let mut steps = Vec::new();
        crate::order::steps(w, s, &mut steps);
        let mut last = None;
        let mut of = HashMap::with_capacity(steps.len());
        for step in steps {
            match step {
                Step::Enter(d) => {
                    of.insert(d, Gap { before: last, after: last, scope: false });
                }
                Step::Variable(d) => {
                    let before = last;
                    if thread_local(w.ast, d) == thread && verdict(w.ast, d) != StartUp::Nothing {
                        last = Some(d);
                    }
                    of.insert(d, Gap { before, after: last, scope: false });
                }
                Step::Leave(d) => {
                    if let Some(g) = of.get_mut(&d) {
                        g.after = last;
                        g.scope = true;
                    }
                }
            }
        }
        Gaps { of }
    }

    /// The gap of `p`; `None` if the walk does not meet its declaration.
    fn anchor(&self, p: Point) -> Option<Anchor> {
        let gap = |d: DeclId, after: bool| {
            self.of.get(&d).map(|g| if after { g.after } else { g.before })
        };
        let last = match (p.member, p.at) {
            (Some(m), at) => gap(m, p.member_after).or_else(|| {
                // A member of a template's pattern, which is no variable:
                // nothing that counts is inside `at`.
                let at = at.filter(|_| !p.after)?;
                self.of.get(&at).filter(|g| !g.scope).map(|g| g.before)
            })?,
            (None, Some(d)) => gap(d, p.after)?,
            (None, None) if p.after => None,
            (None, None) => return None,
        };
        Some(last.map_or(Anchor::Start, Anchor::After))
    }
}

/// Whether variable `d` has thread storage duration.
fn thread_local(ast: &Ast, d: DeclId) -> bool {
    ast.redecls_of(d).any(|x| ast.decls.var(x).is_some_and(|v| v.spec.tls() != TlsKind::None))
}

/// An entry: what is recorded, the verdict, and the place if it is known.
type Entry = (Recorded, StartUp, Option<Anchor>);

/// The entries of `list`: a definition that does nothing at start-up or at
/// exit is none, needed in a default argument or not. Its order cannot be
/// observed, and what its initialiser instantiates is recorded by itself. A
/// friend that an instantiated class defines is no entry here and not found
/// by this unit: that is open (`spec/digest.md` §2.1a "Limits"). A position
/// in the list is one among the entries: which other variables a unit
/// instantiates is no difference here.
fn entries(
    w: &mut Walk<'_>,
    s: &mut Stream,
    list: &[Recorded],
    verdict: Verdict<'_>,
) -> Vec<Entry> {
    let mut gaps: [Option<Gaps>; 2] = [None, None];
    let mut out = Vec::new();
    for &r in list {
        let v = verdict(w.ast, r.var);
        if v == StartUp::Nothing {
            continue;
        }
        let thread = thread_local(w.ast, r.var);
        let gaps =
            gaps[usize::from(thread)].get_or_insert_with(|| Gaps::new(w, s, thread, verdict));
        out.push((r, v, gaps.anchor(r.point)));
    }
    out
}

/// One entry: the variable's `key`, its anchor and its marks. The stream is
/// indeterminate if a compiler's order cannot be read off it.
fn write_entry(w: &mut Walk<'_>, s: &mut Stream, (r, verdict, anchor): Entry) {
    let Flags { drained, chained, imported, explicit, if_used, extern_decl } = r.flags;
    w.write_key(s, r.var);
    match anchor {
        Some(Anchor::Start) => {
            s.count(0);
        }
        Some(Anchor::After(v)) => {
            s.count(1);
            w.write_key(s, v);
        }
        None => {
            s.count(2).indeterminate(PLACE_UNKNOWN);
        }
    }
    s.bool(drained).bool(chained).bool(imported).bool(explicit).bool(if_used).bool(extern_decl);
    if verdict == StartUp::Undecided {
        s.indeterminate(UNDECIDED);
    }
    if if_used {
        s.indeterminate(IF_USED);
    }
    if extern_decl {
        s.indeterminate(EXTERN_DECL);
    }
}

/// The stream of the unit for `list`: `count`, then the entries in order.
/// `None` without an entry.
fn write(w: &mut Walk<'_>, list: &[Recorded], verdict: Verdict<'_>) -> Option<Stream> {
    let mut s = Stream::new();
    let entries = entries(w, &mut s, list, verdict);
    if entries.is_empty() {
        return None;
    }
    s.count(entries.len());
    for e in entries {
        write_entry(w, &mut s, e);
    }
    Some(s)
}

/// The effects unit, if the unit has an entry. An image with one and an
/// image without differ as two with different ones do (`spec/verify.md` §4
/// step 1b).
pub(crate) fn unit(w: &mut Walk<'_>) -> Option<Written> {
    let list = recorded(w)?;
    let s = write(w, &list, &start_up)?;
    Some(crate::units::unit_wide(w, Key::effects(), GroupClass::Tu, s))
}

#[cfg(test)]
mod tests;
