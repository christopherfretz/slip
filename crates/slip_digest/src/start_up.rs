//! What a unit starts before `main`, as far as the publication gate asks
//! (`spec/landed/migrate/WP-631.md`).
//!
//! The order in which a compiler defines instantiated entities is its own,
//! and Slip proves nothing about it. [`start_up`] answers for one image of a
//! unit, and [`why`] says from the answers for both what is unproven. They
//! are the one place that knows where the answers come from.
//!
//! What starts, and how, is Kiln's fact (`Ast::static_init_fact`, Kiln
//! `spec/ast.md` §25), and a compiler may do otherwise. Nothing here looks at
//! an initialiser.
//!
//! - Kiln says constant, and the compiler runs it. g++ does that for more
//!   than one kind of initialiser: one that overflows, that divides by zero,
//!   or that needs more than 262144 turns of a loop. clang 19 does it for a
//!   call such as `__builtin_sqrt(2.0)`. g++ also fills an array at run time
//!   if the constructor of its elements asks whether it is evaluated as a
//!   constant. So the fact counts only where the program demands a constant
//!   ([`is_fixed`]). It is taken at its word only for a variable of a
//!   function, which has no place in the order.
//! - Kiln says that it runs, and the compiler finds a constant. An optimiser
//!   can do that ([basic.start.static]/3). Such a variable counts, so a unit
//!   can have a finding although nothing runs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_kiln::kiln::ast::AttrId;
use slip_kiln::kiln::ast::attr::AttrKind;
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

/// Why a variable or a function counts as one that starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Something runs for it, or Kiln could not decide.
    Runs,
    /// Kiln finds that nothing runs, and the program does not demand it.
    Undeclared,
    /// A function that the program marks to run at start-up or at exit.
    Function,
}

/// A variable of static or thread storage duration, or a function that runs
/// without a written call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// For a person only, except where there is no key.
    pub name: String,
    /// Kiln instantiated its definition, or left it out.
    pub instantiated: bool,
    pub init: Init,
    pub by: By,
    /// Its key as it is, and with the run's rule applied. A name in either
    /// namespace has the same second key. `None`: it has no key.
    keys: Option<[Digest; 2]>,
    /// The template or the member of one that Kiln instantiated it from, by
    /// its qualified name and its mapped key.
    pattern: Option<(String, Option<Digest>)>,
    /// The file that declares it, or what it was instantiated from: the path
    /// of `Input::subject_path`. Empty for a variable of a function.
    pub file: Vec<u8>,
}

impl Variable {
    /// The entity that a person names it by: the pattern of an instantiated
    /// one, else itself. The key is the same before and after the move.
    pub fn entity(&self) -> (&str, Option<Digest>) {
        match &self.pattern {
            Some((name, key)) => (name, *key),
            None => (&self.name, self.keys.map(|k| k[1])),
        }
    }
}

/// What one image of a unit starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartUp {
    /// The variables outside a function that count as started, and the
    /// functions that run at start-up or at exit, by name.
    pub starts: Vec<Variable>,
    /// The variables of functions, by name. Each gets its value at the first
    /// call, under a guard of its own, so none has a place in the order.
    /// But an initializer can ask whether it is evaluated as a constant.
    pub locals: Vec<Variable>,
}

/// Why a unit's start-up is unproven.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// An instantiated variable or function starts in one of the images, and
    /// so does another one. Only the compiler knows in which order.
    OrderSensitive,
    /// An instantiated one starts in one image, and none in the other.
    OneImageOnly,
    /// These are no longer constant. One that is outside a function may also
    /// have been absent from the pre-image.
    NoLongerConstant(Vec<String>),
}

impl StartUp {
    /// What is instantiated, by name.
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

    fn runs_instantiated(&self) -> bool {
        self.starts.iter().any(|v| v.instantiated && v.by != By::Undeclared)
    }

    fn order_sensitive(&self) -> bool {
        self.starts_instantiated() && self.starts.len() >= 2
    }

    pub fn encode(&self, e: &mut Encoder) {
        for list in [&self.starts, &self.locals] {
            e.count(list.len());
            for v in list {
                e.str(&v.name).bool(v.instantiated).u8(v.init as u8).u8(v.by as u8);
                e.bool(v.keys.is_some());
                for key in v.keys.iter().flatten() {
                    e.digest(key);
                }
                e.bool(v.pattern.is_some());
                if let Some((name, key)) = &v.pattern {
                    e.str(name).bool(key.is_some());
                    if let Some(key) = key {
                        e.digest(key);
                    }
                }
                e.bytes(&v.file);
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
                    by: match d.u8()? {
                        0 => By::Runs,
                        1 => By::Undeclared,
                        2 => By::Function,
                        _ => {
                            return Err(Error::new(
                                ErrorKind::Malformed,
                                d.offset(),
                                "start-up by",
                            ));
                        }
                    },
                    keys: if d.bool()? { Some([d.digest()?, d.digest()?]) } else { None },
                    pattern: if d.bool()? {
                        let name = d.str()?.to_owned();
                        Some((name, if d.bool()? { Some(d.digest()?) } else { None }))
                    } else {
                        None
                    },
                    file: d.bytes()?.to_vec(),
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
    let one_only = |f: fn(&StartUp) -> bool| f(pre) != f(post);
    if one_only(StartUp::starts_instantiated) || one_only(StartUp::runs_instantiated) {
        return Some(Why::OneImageOnly);
    }
    let changed = no_longer_constant(pre, post);
    (!changed.is_empty()).then_some(Why::NoLongerConstant(changed))
}

/// Whether the images have a finding only because of what starts for `by`.
pub fn decides(pre: &StartUp, post: &StartUp, by: By) -> bool {
    let without = |s: &StartUp| StartUp {
        starts: s.starts.iter().filter(|v| v.by != by).cloned().collect(),
        locals: s.locals.clone(),
    };
    why(pre, post).is_some() && why(&without(pre), &without(post)).is_none()
}

/// The entities that start in the images for [`By::Undeclared`] and for
/// nothing else, ordinary or in any instantiation, each with its name before
/// the move.
pub fn constants(pre: &StartUp, post: &StartUp) -> BTreeMap<Digest, String> {
    let all = || pre.starts.iter().chain(&post.starts);
    let runs: BTreeSet<Digest> =
        all().filter(|v| v.by != By::Undeclared).filter_map(|v| v.entity().1).collect();
    let mut out = BTreeMap::new();
    for (name, key) in all().filter(|v| v.by == By::Undeclared).map(Variable::entity) {
        if let Some(key) = key.filter(|k| !runs.contains(k)) {
            out.entry(key).or_insert_with(|| name.to_owned());
        }
    }
    out
}

/// `image` without what the entities `constants` start.
#[must_use]
pub fn without(image: &StartUp, constants: &BTreeSet<Digest>) -> StartUp {
    let keep = |v: &&Variable| {
        v.by != By::Undeclared || v.entity().1.is_none_or(|k| !constants.contains(&k))
    };
    StartUp {
        starts: image.starts.iter().filter(keep).cloned().collect(),
        locals: image.locals.clone(),
    }
}

/// The variables of `post` that run more to get their value than in `pre`.
/// Outside a function a variable that `pre` does not start has run nothing
/// there: it was constant or not there. The same holds in either image for
/// one that Kiln finds constant. A variable of a function is asked
/// only when both images have it and it was constant.
fn no_longer_constant(pre: &StartUp, post: &StartUp) -> Vec<String> {
    let mut changed: Vec<String> = matched(&pre.starts, &post.starts)
        .into_iter()
        .filter(|(before, after)| {
            let runs = |v: &&Variable| v.by != By::Undeclared;
            runs(after) && before.filter(runs).is_none_or(|b| b.init < after.init)
        })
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
/// A function with GNU `constructor` or `destructor` starts when the unit
/// defines it: a compiler keeps such a definition although nothing uses it.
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
    if ast.lang_c {
        // C has no dynamic initialization (C23 6.7.11), and Kiln records no
        // facts there.
        return Ok(StartUp::default());
    }
    let mut raw = Keys::new(input);
    let mut mapped = Keys::with_rules(input, rule, ReadOnly::NO_FILE, &[], &[], &[]);
    let mut out = StartUp::default();
    let mut seen: HashSet<DeclId> = HashSet::new();
    let mut nth: HashMap<(DeclId, String), u64> = HashMap::new();
    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        let is_function = kind.is_function();
        if !is_function && !matches!(kind, DeclKind::Var | DeclKind::VarTemplateSpecialization)
            || in_template(ast, d)
        {
            continue;
        }
        if is_function {
            let (instantiated, elsewhere) = match origin(ast, d) {
                Origin::Instantiated { declared_elsewhere } => (true, declared_elsewhere),
                Origin::Ordinary => (false, false),
            };
            if !elsewhere && runs_by_itself(ast, d) && seen.insert(ast.first(d)) {
                let keys = keys_of(&mut raw, &mut mapped, d);
                let (name, init, by) = (display_name(ast, d), Init::Runs, By::Function);
                let pattern = pattern_of(ast, &mut mapped, d, instantiated);
                let file = file_of(input, d, instantiated);
                out.starts.push(Variable { name, instantiated, init, by, keys, pattern, file });
            }
            continue;
        }
        let holder = function_of(ast, d);
        // An `extern` declaration in a function defines nothing. The variable
        // is one outside, and another declaration can define it.
        if (holder.is_some() && !ast.is_static_local(d)) || !seen.insert(ast.first(d)) {
            continue;
        }
        if let Some(holder) = holder {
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
            let by = By::Runs;
            let (pattern, file) = (None, Vec::new());
            out.locals.push(Variable { name, instantiated, init, by, keys, pattern, file });
            continue;
        }
        let redecls = || ast.redecls_of(d).chain([d]);
        let defined = redecls().any(|r| ast.is_var_definition(r));
        let (instantiated, counts) = match origin(ast, d) {
            Origin::Instantiated { declared_elsewhere } => {
                // g++ makes and starts a variable that is marked GNU `used` as
                // soon as its class is instantiated. clang does not. One with
                // `constinit` can still register a destructor.
                let required = || {
                    redecls().any(|r| ast.decls.get(r).has(DeclFlags::USED))
                        || ast.inherited_attr(d, AttrKind::USED).is_some() && !is_constexpr(ast, d)
                };
                // Without a definition: required here, and none was made. What
                // another unit defines can have a definition here too, made
                // to look for a constant. No compiler emits it.
                (true, !declared_elsewhere && (defined || required()))
            }
            Origin::Ordinary => (false, defined),
        };
        let init = if defined { init_of(ast, d) } else { Init::Runs };
        if !counts {
            continue;
        }
        let by = if init != Init::Constant || is_destroyed(ast, d) {
            By::Runs
        } else if !is_fixed(ast, d) {
            By::Undeclared
        } else {
            continue;
        };
        let keys = keys_of(&mut raw, &mut mapped, d);
        let pattern = pattern_of(ast, &mut mapped, d, instantiated);
        let (name, file) = (display_name(ast, d), file_of(input, d, instantiated));
        out.starts.push(Variable { name, instantiated, init, by, keys, pattern, file });
    }
    out.starts.sort_by(|a, b| a.name.cmp(&b.name));
    out.locals.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The key of `d` as it is, and with the rule applied.
fn keys_of(raw: &mut Keys<'_>, mapped: &mut Keys<'_>, d: DeclId) -> Option<[Digest; 2]> {
    raw.key_id(d).and_then(|a| Ok([a, mapped.key_id(d)?])).ok()
}

/// What the instantiated `d` was made from in the end: a member of a nested
/// class template has more than one step.
fn made_from(ast: &Ast, d: DeclId, instantiated: bool) -> Option<DeclId> {
    // An explicit specialization can name itself.
    let from = |&x: &DeclId| ast.instantiated_from(x).filter(|&f| f != x);
    std::iter::successors(from(&d).filter(|_| instantiated), from).last()
}

fn pattern_of(
    ast: &Ast,
    mapped: &mut Keys<'_>,
    d: DeclId,
    instantiated: bool,
) -> Option<(String, Option<Digest>)> {
    let last = ast.first(made_from(ast, d, instantiated)?);
    Some((display_name(ast, last), mapped.key_id(last).ok()))
}

/// The file of the first declaration of `d`, or of what it was instantiated
/// from in the end.
fn file_of(input: &Input<'_>, d: DeclId, instantiated: bool) -> Vec<u8> {
    let ast = input.ast;
    let from = made_from(ast, d, instantiated).unwrap_or(d);
    let loc = ast.decls.get(ast.first(from)).loc();
    let place = input.sm.offset_of(input.sm.expansion_loc(loc));
    place.map(|(file, _)| (input.subject_path)(file)).unwrap_or_default()
}

/// Whether the unit defines the function `d` and marks it to run at start-up
/// or at exit, on any of its declarations up to the definition: the front end
/// drops the attribute from a later one.
fn runs_by_itself(ast: &Ast, d: DeclId) -> bool {
    let marked = |r: DeclId| {
        ast.lists
            .iter::<AttrId>(ast.attrs.of_decl(r))
            .any(|a| matches!(ast.attrs.get(a).kind, AttrKind::CONSTRUCTOR | AttrKind::DESTRUCTOR))
    };
    let defined = |r: DeclId| ast.decls.function(r).is_some_and(|f| f.body.is_some());
    ast.redecls_of(d).any(defined) && ast.redecls_of(d).any(marked)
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

/// Whether `d`, which Kiln finds constant, is one with every compiler: the
/// program demands it ([`demands_constant`]), or `d` is only zeroed: it has no
/// initialiser, and no constructor that does anything.
fn is_fixed(ast: &Ast, d: DeclId) -> bool {
    let mut inits = ast.redecls_of(d).chain([d]).filter_map(|r| ast.decls.var(r)?.init);
    demands_constant(ast, d) || inits.all(|e| ast.is_trivial_default_construction(e))
}

/// Whether the program demands that `d` is initialised by a constant:
///
/// - it is declared `constexpr` or `constinit`, on any of its declarations;
/// - it is a `const` static data member of integral or enumeration type that
///   is initialised in the class and not inline ([class.static.data]/4). g++
///   does not enforce that one.
///
/// For any other variable a constant that Kiln finds is what its own
/// evaluation gives, and not what the compiler of the database does.
pub(crate) fn demands_constant(ast: &Ast, d: DeclId) -> bool {
    let mut vars = ast.redecls_of(d).chain([d]).filter_map(|r| ast.decls.var(r));
    let in_class = |r: DeclId| {
        let node = ast.decls.get(r);
        let Some((v, ty)) = ast.decls.var(r).zip(node.ty()) else { return false };
        let ty = ast.types.canonical(ty);
        ast.is_in_class_static(r)
            && v.init.is_some()
            && !v.spec.is_inline()
            && ty.quals().is_const()
            && !ty.quals().is_volatile()
            && (ast.types.is_integral(ty) || ast.types.as_enum(ty).is_some())
    };
    vars.any(|v| v.spec.is_constexpr() || v.spec.is_constinit())
        || ast.redecls_of(d).chain([d]).any(in_class)
}

/// Whether `d` is declared `constexpr`, on any of its declarations.
fn is_constexpr(ast: &Ast, d: DeclId) -> bool {
    ast.redecls_of(d).chain([d]).filter_map(|r| ast.decls.var(r)).any(|v| v.spec.is_constexpr())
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
