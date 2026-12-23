//! What a unit starts before `main`, as far as the publication gate asks
//! (`spec/landed/migrate/WP-631.md`).
//!
//! The order in which a compiler defines instantiated variables is its own,
//! and Slip proves nothing about it. [`Table::join`] answers for one image of
//! a unit, and [`why`] says from the answers for both what is unproven.
//!
//! What starts, and how, is the front end's list
//! (`slip_kiln::start_list::StartList`). Nothing here looks at an
//! initialiser. Asking for the list takes the unit, so what only the tree can
//! say is read before: [`Table::of`] has the name, the keys and the origin of
//! every variable, and the list is joined to it by declaration.

use std::collections::HashMap;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::start_list::{StartList, StartPhase, VariableStart};
use slip_model::Digest;
use slip_model::hash::tagged_digest;
use slip_model::keys::RuleTable;
use slip_model::wire::{Decoder, Encoder, Error, ErrorKind};

use crate::query::Keys;
use crate::{Input, ReadOnly, display_name};

/// How a variable gets its value. In the order of how much runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Init {
    Constant,
    /// A compiler may give it its value before anything runs, and need not
    /// ([basic.start.static]/3).
    Early,
    /// At run time, or Kiln could not decide.
    Runs,
}

/// A variable of static or thread storage duration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// For a person only, except where there is no key.
    pub name: String,
    /// Kiln instantiated its definition, or left it out.
    pub instantiated: bool,
    pub init: Init,
    /// Its key as it is, and with the run's rule applied. A name in either
    /// namespace has the same second key. `None`: it has no key.
    keys: Option<[Digest; 2]>,
    /// Its entry in the order of the start-up. `None`: the front end lists
    /// none, as for each variable of a function.
    place: Option<Place>,
}

/// An entry of the front end's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    phase: StartPhase,
    if_used: bool,
    /// Its position among all entries of the unit.
    at: u64,
}

impl Place {
    /// What it says besides the position.
    fn mark(self) -> (StartPhase, bool) {
        (self.phase, self.if_used)
    }

    fn encode(place: Option<Place>, e: &mut Encoder) {
        let Some(place) = place else {
            e.u8(0);
            return;
        };
        match place.phase {
            StartPhase::Prioritized(n) => e.u8(1).uv(u64::from(n)),
            StartPhase::Unordered => e.u8(2),
            StartPhase::Ordered => e.u8(3),
            StartPhase::PerThread => e.u8(4),
        };
        e.bool(place.if_used).uv(place.at);
    }

    fn decode(d: &mut Decoder<'_>) -> Result<Option<Place>, Error> {
        let bad = |d: &Decoder<'_>| Error::new(ErrorKind::Malformed, d.offset(), "start-up phase");
        let phase = match d.u8()? {
            0 => return Ok(None),
            1 => StartPhase::Prioritized(u32::try_from(d.uv()?).map_err(|_| bad(d))?),
            2 => StartPhase::Unordered,
            3 => StartPhase::Ordered,
            4 => StartPhase::PerThread,
            _ => return Err(bad(d)),
        };
        Ok(Some(Place { phase, if_used: d.bool()?, at: d.uv()? }))
    }
}

/// What one image of a unit starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartUp {
    /// The variables outside a function whose start-up is not certainly
    /// empty, by name.
    pub starts: Vec<Variable>,
    /// The variables of functions, by name. Each gets its value at the first
    /// call, under a guard of its own, so none has a place in the order.
    /// But an initializer can ask whether it is evaluated as a constant.
    pub locals: Vec<Variable>,
}

/// Why a unit's start-up is unproven.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// An instantiated variable and another one start in one of the images,
    /// and only the compiler knows in which order.
    OrderSensitive,
    /// An instantiated variable starts in one image, and none in the other.
    OneImageOnly,
    /// These start in both images, and the front end lists them in another
    /// order or with another mark.
    OrderChanged(Vec<String>),
    /// These are no longer constant. One that is outside a function may also
    /// have been absent from the pre-image.
    NoLongerConstant(Vec<String>),
}

impl StartUp {
    /// The instantiated variables, by name.
    pub fn instantiated(&self) -> impl Iterator<Item = &str> {
        self.starts.iter().filter(|v| v.instantiated).map(|v| v.name.as_str())
    }

    /// How many are not instantiated.
    pub fn ordinary(&self) -> u64 {
        self.starts.iter().filter(|v| !v.instantiated).count() as u64
    }

    fn starts_instantiated(&self) -> bool {
        self.instantiated().next().is_some()
    }

    fn order_sensitive(&self) -> bool {
        self.starts_instantiated() && self.starts.len() >= 2
    }

    pub fn encode(&self, e: &mut Encoder) {
        for list in [&self.starts, &self.locals] {
            e.count(list.len());
            for v in list {
                e.str(&v.name).bool(v.instantiated).u8(v.init as u8).bool(v.keys.is_some());
                for key in v.keys.iter().flatten() {
                    e.digest(key);
                }
                Place::encode(v.place, e);
            }
        }
    }

    /// # Errors
    ///
    /// The bytes are not those of [`StartUp::encode`].
    pub fn decode(d: &mut Decoder<'_>) -> Result<StartUp, Error> {
        let mut list = || {
            let mut out = Vec::new();
            for _ in 0..d.count()? {
                out.push(Variable {
                    name: d.str()?.to_owned(),
                    instantiated: d.bool()?,
                    init: match d.u8()? {
                        0 => Init::Constant,
                        1 => Init::Early,
                        2 => Init::Runs,
                        _ => {
                            return Err(Error::new(
                                ErrorKind::Malformed,
                                d.offset(),
                                "start-up init",
                            ));
                        }
                    },
                    keys: if d.bool()? { Some([d.digest()?, d.digest()?]) } else { None },
                    place: Place::decode(d)?,
                });
            }
            Ok(out)
        };
        Ok(StartUp { starts: list()?, locals: list()? })
    }
}

/// What the start-up of a unit leaves unproven, when the edits reach it.
pub fn why(pre: &StartUp, post: &StartUp) -> Option<Why> {
    if pre.order_sensitive() || post.order_sensitive() {
        return Some(Why::OrderSensitive);
    }
    if pre.starts_instantiated() != post.starts_instantiated() {
        return Some(Why::OneImageOnly);
    }
    let changed = order_changed(pre, post);
    if !changed.is_empty() {
        return Some(Why::OrderChanged(changed));
    }
    let changed = no_longer_constant(pre, post);
    (!changed.is_empty()).then_some(Why::NoLongerConstant(changed))
}

/// The variables that start in both images, but not in the same place. The
/// ones that one image lacks do not count: only their order among those of
/// both images is compared.
fn order_changed(pre: &StartUp, post: &StartUp) -> Vec<String> {
    let mut both: Vec<(&Variable, &Variable)> = matched(&pre.starts, &post.starts)
        .into_iter()
        .filter_map(|(before, after)| Some((before?, after)))
        .collect();
    both.sort_by_key(|(_, after)| after.place.map(|p| p.at));
    let mut last = None;
    let mut changed: Vec<String> = Vec::new();
    for (before, after) in both {
        let at = before.place.map(|p| p.at);
        if before.place.map(Place::mark) != after.place.map(Place::mark) || at < last {
            changed.push(after.name.clone());
        }
        last = last.max(at);
    }
    changed.sort_unstable();
    changed
}

/// The variables of `post` that run more to get their value than in `pre`.
/// Outside a function a variable that `pre` does not start has run nothing
/// there: it was constant or not there. A variable of a function is asked
/// only when both images have it and it was constant.
fn no_longer_constant(pre: &StartUp, post: &StartUp) -> Vec<String> {
    let mut changed: Vec<String> = matched(&pre.starts, &post.starts)
        .into_iter()
        .filter(|(before, after)| before.is_none_or(|b| b.init < after.init))
        .chain(matched(&pre.locals, &post.locals).into_iter().filter(|(before, after)| {
            before.is_some_and(|b| b.init == Init::Constant) && after.init != Init::Constant
        }))
        .map(|(_, after)| after.name.clone())
        .collect();
    changed.sort_unstable();
    changed
}

/// Each variable of `post` with its counterpart in `pre`. Each variable of
/// `pre` answers for one of `post`: the one of the same key first, else the
/// one that the rule makes the same.
fn matched<'a>(
    pre: &'a [Variable],
    post: &'a [Variable],
) -> Vec<(Option<&'a Variable>, &'a Variable)> {
    let mut left: Vec<&Variable> = pre.iter().collect();
    let mut open: Vec<&Variable> = post.iter().collect();
    let mut out = Vec::new();
    for renamed in [false, true] {
        let same = |a: &Variable, b: &Variable| match (&a.keys, &b.keys) {
            (Some(a), Some(b)) if renamed => a[1] == b[1] || a[0] == b[1],
            (Some(a), Some(b)) => a[0] == b[0],
            (None, None) => a.name == b.name,
            _ => false,
        };
        open.retain(|v| {
            let Some(i) = left.iter().position(|w| same(w, v)) else { return true };
            out.push((Some(left.swap_remove(i)), *v));
            false
        });
    }
    out.extend(open.into_iter().map(|v| (None, v)));
    out
}

/// The start-up of the unit `input`, from the facts that its parse recorded.
/// They say nothing of an order, so the answer has none and [`why`] compares
/// none. `rule` is the run's rename.
///
/// # Errors
///
/// The parse did not record how its variables start
/// (`slip_kiln::ParseOptions::start_up`): there is no answer.
pub fn start_up(input: &Input<'_>, rule: &RuleTable) -> Result<StartUp, String> {
    let mut list = StartList::recorded(input.ast).map_err(|e| e.to_string())?;
    list.order.clear();
    Table::of(input, rule).join(&list)
}

/// Every variable of a unit, with all that the tree says of it and the list
/// of what starts does not. It borrows nothing of the unit.
#[derive(Debug, Default)]
pub struct Table {
    entities: Vec<Entity>,
    /// Each declaration of a variable, with its place in `entities`. `None`:
    /// a variable that starts nothing here, such as the pattern of a template.
    by_decl: HashMap<DeclId, Option<usize>>,
}

#[derive(Debug)]
struct Entity {
    name: String,
    instantiated: bool,
    keys: Option<[Digest; 2]>,
    holds: Holds,
}

/// Where a variable is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    Function,
    /// `defined`: the unit has its definition. `counts`: that, or a definition
    /// was required here and none was made.
    Unit {
        defined: bool,
        counts: bool,
    },
}

impl Table {
    /// Reads the variables of `input`. `rule` is the run's rename.
    pub fn of(input: &Input<'_>, rule: &RuleTable) -> Table {
        let ast = input.ast;
        let mut raw = Keys::new(input);
        let mut mapped = Keys::with_rules(input, rule, ReadOnly::NO_FILE, &[], &[], &[]);
        let mut out = Table::default();
        let mut entity_of: HashMap<DeclId, usize> = HashMap::new();
        let mut nth: HashMap<(DeclId, String), u64> = HashMap::new();
        for d in ast.decls.ids().filter(|&d| ast.decls.var(d).is_some()) {
            out.by_decl.insert(d, None);
            let kind = ast.decls.get(d).kind();
            if !matches!(kind, DeclKind::Var | DeclKind::VarTemplateSpecialization)
                || in_template(ast, d)
                || entity_of.contains_key(&ast.first(d))
            {
                continue;
            }
            let entity = if let Some(holder) = function_of(ast, d) {
                if !ast.is_static_local(d) {
                    continue;
                }
                let short = display_name(ast, d);
                let short = short.rsplit("::").next().unwrap_or_default();
                // A variable of a function has no key of its own: its
                // function's, its name and its place among those of the name.
                let place = nth.entry((holder, short.to_owned())).or_default();
                *place += 1;
                let key = |keys: &mut Keys<'_>| {
                    let mut e = Encoder::new();
                    e.digest(&keys.key_id(holder).ok()?).str(short).uv(*place);
                    Some(tagged_digest("slip.start_up.local", e.as_bytes()))
                };
                Entity {
                    name: format!("{}::{short}", display_name(ast, holder)),
                    instantiated: origin(ast, d) != Origin::Ordinary,
                    keys: key(&mut raw).and_then(|a| Some([a, key(&mut mapped)?])),
                    holds: Holds::Function,
                }
            } else {
                let redecls = || ast.redecls_of(d).chain([d]);
                let defined = redecls().any(|r| ast.is_var_definition(r));
                let (instantiated, counts) = match origin(ast, d) {
                    Origin::Instantiated { declared_elsewhere } => {
                        let required = || redecls().any(|r| ast.decls.get(r).has(DeclFlags::USED));
                        // Without a definition: required here, and none was made.
                        (true, defined || (!declared_elsewhere && required()))
                    }
                    Origin::Ordinary => (false, defined),
                };
                Entity {
                    name: display_name(ast, d),
                    instantiated,
                    keys: raw.key_id(d).and_then(|a| Ok([a, mapped.key_id(d)?])).ok(),
                    holds: Holds::Unit { defined, counts },
                }
            };
            entity_of.insert(ast.first(d), out.entities.len());
            out.entities.push(entity);
        }
        for (&d, entity) in &mut out.by_decl {
            *entity = entity_of.get(&ast.first(d)).copied();
        }
        out
    }

    /// What the unit starts, by the list of the same unit.
    ///
    /// # Errors
    ///
    /// The list and the tree do not agree, so there is no answer: the list has
    /// a declaration that the table does not know, two rows or two entries for
    /// one variable, or an entry for one that cannot have any.
    pub fn join(self, list: &StartList) -> Result<StartUp, String> {
        let entity = |d: DeclId| {
            self.by_decl.get(&d).copied().ok_or_else(|| {
                "the start-up list names a declaration that is no variable of the unit".to_owned()
            })
        };
        let name = |i: usize| self.entities[i].name.as_str();
        let mut facts: Vec<Option<VariableStart>> = vec![None; self.entities.len()];
        for &row in &list.variables {
            if let Some(i) = entity(row.decl)?
                && facts[i].replace(row).is_some()
            {
                return Err(format!("the start-up list has two rows for {}", name(i)));
            }
        }
        let mut places: Vec<Option<Place>> = vec![None; self.entities.len()];
        for (at, entry) in (0..).zip(&list.order) {
            let Some(i) = entity(entry.decl)? else {
                return Err("the start-up list starts the variable of a template".to_owned());
            };
            if self.entities[i].holds == Holds::Function {
                return Err(format!("the start-up list starts {} of a function", name(i)));
            }
            let place = Place { phase: entry.phase, if_used: entry.if_used, at };
            if places[i].replace(place).is_some() {
                return Err(format!("the start-up list starts {} twice", name(i)));
            }
        }
        let mut out = StartUp::default();
        for ((entity, fact), place) in self.entities.into_iter().zip(facts).zip(places) {
            let (init, quiet) = fact.map_or((Init::Runs, false), read);
            let Entity { name, instantiated, keys, holds } = entity;
            let variable = |init| Variable { name, instantiated, init, keys, place };
            match holds {
                Holds::Function => out.locals.push(variable(init)),
                // Whatever has an entry starts.
                Holds::Unit { .. } if place.is_some() && init == Init::Constant && quiet => {
                    out.starts.push(variable(Init::Runs));
                }
                Holds::Unit { counts, .. } if !counts && place.is_none() => {}
                Holds::Unit { defined: false, .. } => out.starts.push(variable(Init::Runs)),
                Holds::Unit { .. } if init == Init::Constant && quiet => {}
                Holds::Unit { .. } => out.starts.push(variable(init)),
            }
        }
        out.starts.sort_by(|a, b| a.name.cmp(&b.name));
        out.locals.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
}

/// How a definition gets its value, and whether nothing runs for it at exit.
/// What the front end could not decide says nothing.
fn read(fact: VariableStart) -> (Init, bool) {
    let init = match fact.init {
        StaticInit::Constant => Init::Constant,
        StaticInit::EarlyStatic => Init::Early,
        _ => Init::Runs,
    };
    let quiet =
        matches!(fact.destruction, Some(StaticDestruction::Trivial | StaticDestruction::Constant));
    (init, quiet)
}

/// The function that `d` is declared in, when it is in one.
fn function_of(ast: &Ast, d: DeclId) -> Option<DeclId> {
    if !ast.is_function_local(d) {
        return None;
    }
    std::iter::successors(ast.decls.get(d).ctx(), |&x| ast.decls.get(x).ctx())
        .find(|&x| ast.decls.get(x).kind().is_function())
}

/// Whether `d` is the pattern of a template, or stands in one: such a
/// variable has no start-up of its own.
fn in_template(ast: &Ast, d: DeclId) -> bool {
    std::iter::successors(Some(d), |&x| ast.decls.get(x).ctx()).any(|x| {
        let node = ast.decls.get(x);
        node.has(DeclFlags::DEPENDENT_CTX)
            || ast.described_template(x).is_some()
            || matches!(
                node.kind(),
                DeclKind::ClassTemplatePartialSpecialization
                    | DeclKind::VarTemplatePartialSpecialization
            )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Ordinary,
    /// `declared_elsewhere`: by an explicit instantiation declaration, so
    /// another unit defines it.
    Instantiated {
        declared_elsewhere: bool,
    },
}

/// Where the definition of `d` comes from: the nearest declaration on the
/// way out that says how it was specialized. What a person wrote as an
/// explicit specialization is ordinary.
fn origin(ast: &Ast, d: DeclId) -> Origin {
    let kind = std::iter::successors(Some(d), |&x| ast.decls.get(x).ctx())
        .find_map(|x| ast.redecls_of(x).chain([x]).find_map(|r| specialized(ast, r)));
    match kind {
        None | Some(SpecKind::ExplicitSpecialization) => Origin::Ordinary,
        Some(kind) => Origin::Instantiated {
            declared_elsewhere: kind == SpecKind::ExplicitInstantiationDeclaration,
        },
    }
}

/// How `d` itself was specialized, when it was.
fn specialized(ast: &Ast, d: DeclId) -> Option<SpecKind> {
    match ast.templ_link(d).get()? {
        (TemplLinkKind::Specialization, _) => Some(ast.spec_info(d)?.1.kind),
        (TemplLinkKind::MemberOfSpecialization, _) => Some(ast.member_spec_info(d)?.1.kind),
        _ => None,
    }
}
