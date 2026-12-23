//! What a unit starts before `main`, as far as the publication gate asks
//! (`spec/landed/migrate/WP-631.md`).
//!
//! The order in which a compiler defines instantiated variables is its own,
//! and Slip proves nothing about it. [`start_up`] answers for one image of a
//! unit, and [`why`] says from the answers for both what is unproven. They
//! are the one place that knows where the answers come from.
//!
//! What starts, and how, is Kiln's fact (`Ast::static_init_fact`, Kiln
//! `spec/ast.md` §25). Nothing here looks at an initialiser.

use std::collections::HashSet;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::keys::RuleTable;
use slip_model::wire::{Decoder, Encoder, Error};
use slip_model::Digest;

use crate::query::Keys;
use crate::{Input, ReadOnly, display_name};

/// A variable of static or thread storage duration, outside a function,
/// whose start-up is not certainly empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starts {
    /// For a person only.
    pub name: String,
    /// Kiln instantiated its definition, or left it out.
    pub instantiated: bool,
    /// A compiler may give it its value before anything runs, and need not
    /// ([basic.start.static]/3). Nothing runs for it at exit.
    pub early: bool,
    /// Its key as it is, and with the run's rule applied. A name in either
    /// namespace has the same second key. `None`: it has no key.
    keys: Option<[Digest; 2]>,
}

/// What one image of a unit starts, sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartUp(pub Vec<Starts>);

/// Why a unit's start-up is unproven.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// An instantiated variable and another one start in one of the images,
    /// and only the compiler knows in which order.
    OrderSensitive,
    /// An instantiated variable starts in one image, and none in the other.
    OneImageOnly,
    /// These start in the post-image, and were constant in the pre-image or
    /// not there.
    NoLongerConstant(Vec<String>),
}

impl StartUp {
    /// The instantiated variables, by name.
    pub fn instantiated(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter(|v| v.instantiated).map(|v| v.name.as_str())
    }

    /// How many are not instantiated.
    pub fn ordinary(&self) -> u64 {
        self.0.iter().filter(|v| !v.instantiated).count() as u64
    }

    fn starts_instantiated(&self) -> bool {
        self.instantiated().next().is_some()
    }

    fn order_sensitive(&self) -> bool {
        self.starts_instantiated() && self.0.len() >= 2
    }

    pub fn encode(&self, e: &mut Encoder) {
        e.count(self.0.len());
        for v in &self.0 {
            e.str(&v.name).bool(v.instantiated).bool(v.early).bool(v.keys.is_some());
            for key in v.keys.iter().flatten() {
                e.digest(key);
            }
        }
    }

    /// # Errors
    ///
    /// The bytes are not those of [`StartUp::encode`].
    pub fn decode(d: &mut Decoder<'_>) -> Result<StartUp, Error> {
        let mut out = Vec::new();
        for _ in 0..d.count()? {
            out.push(Starts {
                name: d.str()?.to_owned(),
                instantiated: d.bool()?,
                early: d.bool()?,
                keys: if d.bool()? { Some([d.digest()?, d.digest()?]) } else { None },
            });
        }
        Ok(StartUp(out))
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

/// The variables of `post` that start and have no counterpart in `pre` that
/// did. Each variable of `pre` answers for one of `post`: the one of the
/// same key first, else the one that the rule makes the same.
fn no_longer_constant(pre: &StartUp, post: &StartUp) -> Vec<String> {
    let mut left: Vec<&Starts> = pre.0.iter().collect();
    let mut open: Vec<&Starts> = post.0.iter().collect();
    let mut changed = Vec::new();
    let same: [fn(&[Digest; 2], &[Digest; 2]) -> bool; 2] =
        [|a, b| a[0] == b[0], |a, b| a[1] == b[1] || a[0] == b[1]];
    for same in same {
        open.retain(|v| {
            let found = left.iter().position(|w| match (&w.keys, &v.keys) {
                (Some(a), Some(b)) => same(a, b),
                (None, None) => w.name == v.name,
                _ => false,
            });
            let Some(i) = found else { return true };
            if left.swap_remove(i).early && !v.early {
                changed.push(v.name.clone());
            }
            false
        });
    }
    changed.extend(open.iter().map(|v| v.name.clone()));
    changed.sort_unstable();
    changed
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
    for d in ast.decls.ids() {
        if !matches!(
            ast.decls.get(d).kind(),
            DeclKind::Var | DeclKind::VarTemplateSpecialization
        ) {
            continue;
        }
        // A variable of a function starts at its first call, under a guard of
        // its own: it has no place in the order, and nobody can read it
        // before.
        if ast.is_function_local(d) || in_template(ast, d) {
            continue;
        }
        if !seen.insert(ast.first(d)) {
            continue;
        }
        let redecls = || ast.redecls_of(d).chain([d]);
        let defined = redecls().any(|r| ast.is_var_definition(r));
        let start = if defined { start(ast, d) } else { Start::Runs };
        let (instantiated, counts) = match origin(ast, d) {
            Origin::Instantiated { declared_elsewhere } => {
                let required = || redecls().any(|r| ast.decls.get(r).has(DeclFlags::USED));
                // Without a definition: required here, and none was made.
                (true, defined || (!declared_elsewhere && required()))
            }
            Origin::Ordinary => (false, defined),
        };
        if !counts || start == Start::Empty {
            continue;
        }
        let name = display_name(ast, d);
        let keys = raw.key_id(d).and_then(|a| Ok([a, mapped.key_id(d)?])).ok();
        out.0.push(Starts { name, instantiated, early: start == Start::Early, keys });
    }
    out.0.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    /// Kiln says that nothing runs at start-up or at exit.
    Empty,
    Early,
    Runs,
}

/// How the definition of `d` starts. No fact, or one that Kiln could not
/// decide, says nothing.
fn start(ast: &Ast, d: DeclId) -> Start {
    let Some(fact) = ast.static_init_fact(d) else { return Start::Runs };
    let quiet = matches!(
        fact.destruction,
        Some(StaticDestruction::Trivial | StaticDestruction::Constant)
    );
    match fact.init {
        StaticInit::Constant if quiet => Start::Empty,
        StaticInit::EarlyStatic if quiet => Start::Early,
        _ => Start::Runs,
    }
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
