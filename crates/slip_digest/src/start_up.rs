//! What a unit starts before `main`, as far as the publication gate asks
//! (`spec/landed/migrate/WP-631.md`).
//!
//! The order in which a compiler defines instantiated variables is its own,
//! and Slip proves nothing about it. [`start_up`] answers for one image of a
//! unit, and [`why`] says from the answers for both what is unproven. They
//! are the one place that knows where the answers come from.
//!
//! What starts, and how, is Kiln's fact (`Ast::static_init_fact`, Kiln
//! `spec/ast.md` §25). That fact is what clang does. g++ gives some of the
//! same values at run time, so it counts only where the program demands a
//! constant ([`is_fixed`]). Nothing here looks at an initialiser.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::{Ast, DeclId};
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
    let changed = no_longer_constant(pre, post);
    (!changed.is_empty()).then_some(Why::NoLongerConstant(changed))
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

/// The start-up of the unit `input`. `rule` is the run's rename.
///
/// # Errors
///
/// The parse did not record how its variables start
/// (`slip_kiln::ParseOptions::start_up`): there is no answer.
pub fn start_up(input: &Input<'_>, rule: &RuleTable) -> Result<StartUp, String> {
    let ast = input.ast;
    if !ast.static_init_facts {
        return Err("the parse recorded no start-up facts".to_owned());
    }
    let mut raw = Keys::new(input);
    let mut mapped = Keys::with_rules(input, rule, ReadOnly::NO_FILE, &[], &[], &[]);
    let mut out = StartUp::default();
    let mut seen: HashSet<DeclId> = HashSet::new();
    let mut nth: HashMap<(DeclId, String), u64> = HashMap::new();
    for d in ast.decls.ids() {
        if !matches!(ast.decls.get(d).kind(), DeclKind::Var | DeclKind::VarTemplateSpecialization) {
            continue;
        }
        if in_template(ast, d) || !seen.insert(ast.first(d)) {
            continue;
        }
        if let Some(holder) = function_of(ast, d) {
            if ast.is_static_local(d) {
                let init = init_of(ast, d);
                let short = display_name(ast, d);
                let short = short.rsplit("::").next().unwrap_or_default();
                let name = format!("{}::{short}", display_name(ast, holder));
                // A variable of a function has no key of its own: its
                // function's, its name and its place among those of the name.
                let place = nth.entry((holder, short.to_owned())).or_default();
                *place += 1;
                let key = |keys: &mut Keys<'_>| {
                    let mut e = Encoder::new();
                    e.digest(&keys.key_id(holder).ok()?).str(short).uv(*place);
                    Some(tagged_digest("slip.start_up.local", e.as_bytes()))
                };
                let keys = key(&mut raw).and_then(|a| Some([a, key(&mut mapped)?]));
                let instantiated = origin(ast, d) != Origin::Ordinary;
                out.locals.push(Variable { name, instantiated, init, keys });
            }
            continue;
        }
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
        let init = if defined { init_of(ast, d) } else { Init::Runs };
        // An ordinary variable is taken at Kiln's word.
        let fixed = !instantiated || is_fixed(ast, d);
        if !counts || (init == Init::Constant && fixed && !is_destroyed(ast, d)) {
            continue;
        }
        let keys = raw.key_id(d).and_then(|a| Ok([a, mapped.key_id(d)?])).ok();
        out.starts.push(Variable { name: display_name(ast, d), instantiated, init, keys });
    }
    out.starts.sort_by(|a, b| a.name.cmp(&b.name));
    out.locals.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// How the definition of `d` gets its value. No fact, or one that Kiln could
/// not decide, says nothing.
fn init_of(ast: &Ast, d: DeclId) -> Init {
    match ast.static_init_fact(d).map(|f| f.init) {
        Some(StaticInit::Constant) => Init::Constant,
        Some(StaticInit::EarlyStatic) => Init::Early,
        _ => Init::Runs,
    }
}

/// Whether something can run for `d` at exit. Only a type that is trivially
/// destructible says no: g++ registers a destructor that clang finds to be
/// constant ([expr.const]/7).
fn is_destroyed(ast: &Ast, d: DeclId) -> bool {
    ast.static_init_fact(d).and_then(|f| f.destruction) != Some(StaticDestruction::Trivial)
}

/// Whether every compiler gives `d` its value before anything runs: it is
/// declared `constexpr` or `constinit`, on any of its declarations, or it is
/// only zeroed, as it has no initialiser and no constructor that does
/// anything.
fn is_fixed(ast: &Ast, d: DeclId) -> bool {
    let vars = || ast.redecls_of(d).chain([d]).filter_map(|r| ast.decls.var(r));
    vars().any(|v| v.spec.is_constexpr() || v.spec.is_constinit())
        || vars().filter_map(|v| v.init).all(|e| ast.is_trivial_default_construction(e))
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
