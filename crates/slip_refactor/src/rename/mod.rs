//! `spec/edits.md` §9: the native rename of functions, variables,
//! classes and namespaces (`docs/wp/WP-071.md`, `spec/landed/edits/WP-071.md`; classes:
//! `docs/wp/WP-944.md`; namespaces: `docs/wp/WP-998.md`).
//!
//! One run, in this order:
//!
//! 1. [`target::seeds`]: one pass over `written::decl_names` and one over
//!    `written::written_refs`. An entry is looked at only when the AST
//!    names it (the declaration, or the origin of the referent) like the
//!    old name; its entity is then matched against the target over keys
//!    (§9.1), each entity once.
//! 2. The hooks, each in a file of its own, which the packages that
//!    follow replace: [`families::collect`], [`followers::collect`],
//!    [`spec_members::collect`].
//! 3. The flags the core sets from what the unit shows
//!    ([`subjects::flag_unreachable`], [`subjects::flag_name_taken`]).
//! 4. The claims: every declaration named like the old name
//!    ([`decls::claim`]), every written reference whose referent is
//!    ([`refs::claim`]), and every dependent name ([`dependent::claim_all`]).
//!    Those in a macro's body are then proved or refused ([`bodies`]).
//! 5. The answer to the request's `free_in`, when it has one
//!    ([`free_in::answer`]), with or without a subject.
//! 6. The section: derivations joined into claims (§4.3), files indexed,
//!    `Edits::normalise`.

mod bodies;
mod claims;
mod decls;
mod dependent;
mod families;
mod followers;
mod free_in;
mod less;
mod pastes;
mod refs;
mod spec_members;
mod subjects;
mod target;

use std::collections::HashSet;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::written::{self, DeclName};
use slip_model::edits::{Changed, Edits, KeyId, Place, Report, SCHEME, Severity};
use slip_model::transform::{Rename, TargetKind, TransformKind};
use slip_model::{Digest, FileRef, Transform};

pub(crate) use claims::{Claims, Written};
pub(crate) use subjects::Subjects;

/// What one run reads and writes. The fields up to `changed` are those
/// `docs/wp/WP-071.md` fixes for the packages that follow; `named` and
/// `settled` are this package's additions (documented in the landed
/// file).
pub(crate) struct Ctx<'a, 'k, 'r> {
    pub unit: &'a Unit<'r>,
    pub keys: &'a mut Keys<'k>,
    pub sites: Sites<'a, 'r>,
    pub request: &'a Rename,
    pub old: &'a [u8],
    pub new: &'a [u8],
    pub subjects: Subjects,
    pub claims: Claims,
    pub changed: Vec<Changed>,
    /// The entries of `written::decl_names` the AST names like the old
    /// name and like the new name, in its order (one pass, `target`).
    pub named: Named,
    /// Declarations a hook has dealt with: [`decls::claim`] claims
    /// nothing for them.
    pub settled: HashSet<DeclId>,
}

impl Ctx<'_, '_, '_> {
    /// The request's kind allows a class (WP-944). A request of an older
    /// kind claims what it always did: a class of the target's name is a
    /// seed with `unsupported` (§9.1), a reference to it is
    /// `refuse(unsupported_role)`, its constructors' names are kept.
    pub fn asks_for_classes(&self) -> bool {
        matches!(self.request.kind, TargetKind::Class | TargetKind::AnyWithClass)
    }

    /// The request asks for a namespace (WP-998). Under every other kind a
    /// namespace of the target's name is a seed with `unsupported`, and a
    /// reference to it `refuse(unsupported_role)`, as before.
    pub fn asks_for_namespaces(&self) -> bool {
        self.request.kind == TargetKind::Namespace
    }

    /// The request asks for an enumeration (WP-1065), by the same rule.
    pub fn asks_for_enumerations(&self) -> bool {
        self.request.kind == TargetKind::Enumeration
    }
}

/// The declaration names of the unit that matter to the rename.
#[derive(Debug, Default)]
pub(crate) struct Named {
    /// Named like the old name: the declarations the rename claims at.
    pub old: Vec<DeclName>,
    /// Named like the new name: what `name_taken` is decided from.
    pub new: Vec<DeclName>,
}

/// `crate::run_counted`: the section, and the number of written
/// references looked at.
pub(crate) fn run(
    transform: &Transform,
    id: Digest,
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Result<(Edits, u64), String> {
    if transform.kind != TransformKind::Rename {
        return Err(format!("slip_refactor runs a rename; the request is a {:?}", transform.kind));
    }
    let Some(request) = &transform.rename else {
        return Err("the request is a rename without its rename record".to_owned());
    };
    // The §3 rules (an identifier, not a keyword, not the old name) are
    // the request's validity: a request that breaks them never reaches
    // `Keys::rename_rule`.
    transform.validate().map_err(|e| format!("the request is not valid: {e}"))?;
    if !written::recorded(unit) {
        return Err("the unit was parsed without ParseOptions::written".to_owned());
    }
    // `name_taken` asks the preprocessing record for a macro named like
    // the new name (§9.5): a guard must not depend on the caller
    // remembering an option.
    if unit.pp_record().is_none() {
        return Err("the unit was parsed without the preprocessing record \
                    (ParseOptions::pp_record)"
            .to_owned());
    }
    let main = unit.main_file().ok_or("the unit has no main file")?;
    let old = request.target.last().ok_or("the request's target is empty")?;

    let mut ctx = Ctx {
        unit,
        keys,
        sites: Sites::new(unit, &transform.ownership),
        request,
        old,
        new: &request.new_name,
        subjects: Subjects::default(),
        claims: Claims::new(old, &request.new_name),
        changed: Vec::new(),
        named: Named::default(),
        settled: HashSet::new(),
    };

    let (hits, looked) = target::seeds(&mut ctx);
    families::collect(&mut ctx);
    followers::collect(&mut ctx);
    spec_members::collect(&mut ctx, &hits);
    subjects::flag_unreachable(&mut ctx, &hits);
    subjects::flag_unnamed_class_places(&mut ctx);
    subjects::flag_name_taken(&mut ctx);

    decls::claim(&mut ctx);
    refs::claim(&mut ctx, &hits);
    dependent::claim_all(&mut ctx);
    ctx.claims.prove_bodies(unit);

    ctx.claims.note_pastes(unit);
    let free_in = free_in::answer(&ctx);
    let Ctx { subjects, claims, changed, .. } = ctx;
    let file_ref = files;
    let (mut files, claims, instances, mut reports) = claims.finish(file_ref, main)?;
    let free_in = free_in.map(|(answer, found)| {
        for f in found {
            // `Edits::normalise` joins a file listed twice.
            let place = f.at.and_then(|(file, lo, hi)| {
                files.push(file_ref(file)?);
                Some(Place { file: (files.len() - 1) as u64, lo, hi })
            });
            let severity = Severity::Note;
            reports.push(Report { place, severity, message: f.message, attached: false });
        }
        answer
    });
    let (subjects, links) = subjects.finish(unit.ast());
    let mut edits = Edits {
        scheme: SCHEME,
        transform: id,
        failure: None,
        files,
        subjects,
        links,
        claims,
        groups: Vec::new(),
        reports,
        changed,
        renamed: Vec::new(),
        instances,
        insertions: Vec::new(),
        insert_groups: Vec::new(),
        free_in,
    };
    edits.normalise();
    Ok((edits, looked))
}

/// The subject the name of `d` names, and how a replacement of the name is
/// written: `d`'s origin when it is a subject (`spelled`, §9.3), or, for a
/// constructor or a destructor, its class when that is one (WP-944: the
/// name of either is the class's, [`decls::name_of`]). The second is a
/// literal: the front end's entity at the name is the member, whose key is
/// not the class's, so an obligation with the class's key would fail there
/// (`spec/verify.md` §10.2 rule 4). What checks it is the member's key,
/// whose parent is the class.
pub(crate) fn subject_named(ctx: &mut Ctx<'_, '_, '_>, d: DeclId) -> Option<(KeyId, Written)> {
    let o = origin_of(ctx, d);
    if let Some(id) = ctx.subjects.of_decl(ctx.keys, o) {
        return Some((id, Written::Spelled(id)));
    }
    if !ctx.asks_for_classes() {
        return None;
    }
    let class = decls::special_member_class(ctx.unit.ast(), o)?;
    let class = written::origin(ctx.unit, class);
    ctx.subjects.of_decl(ctx.keys, class).map(|id| (id, Written::Literal))
}

/// The scope the AST says `d` is declared in: its semantic context, a
/// linkage specification or an `export` block skipped (neither is a
/// scope of names). `None` for the translation unit.
pub(crate) fn enclosing(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut c = ast.decls.get(d).ctx()?;
    // A chain of contexts is finite (each is a declaration that encloses
    // the last); the bound only guards a malformed tree.
    for _ in 0..CTX_LIMIT {
        match ast.decls.get(c).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => c = ast.decls.get(c).ctx()?,
            _ => return Some(c),
        }
    }
    None
}

/// `written::origin` of `d`; for a **variable** that has no link of its
/// own (origin takes no step), `written::origin` of its entity.
///
/// The one case this is for: the explicit specialisation of a static
/// data member, `template <> int S<int>::v = 1;`, is a redeclaration of
/// the member of the instantiation that the front end does not link (its
/// entity is linked). `written::origin` stops at it, so its claim named
/// the follower, while a member function's explicit specialisation,
/// which is linked, names the seed. Through the entity it names the seed
/// as well (`spec/edits.md` §9.2).
///
/// Here rename differs from `written::origin`, which the host and the
/// check share ("one function, so that the rename, the host and the check
/// cannot disagree"). Nothing they compare depends on it: the claim of a
/// declaration carries a literal piece, and a reference's spelled key is
/// only changed for a variable whose entity's origin is the seed, so the
/// key the check reads is the seed's, which maps to the same name. The
/// step is limited to variables because for a function it would make
/// the subject depend on instantiation order: a namespace-scope
/// redeclaration `void f(S<int>);` of a friend that the class template
/// defines has, as its entity, the instantiated friend when it follows
/// `S<int> s;` and itself when it precedes it
/// (`s9_3-friend-redeclared-after-instantiation`, `-before-`).
pub(crate) fn origin_of(ctx: &mut Ctx<'_, '_, '_>, d: DeclId) -> DeclId {
    let o = written::origin(ctx.unit, d);
    if o != d || ctx.unit.ast().decls.get(d).kind() != DeclKind::Var {
        return o;
    }
    written::origin(ctx.unit, ctx.keys.entity(d))
}

/// How far a chain of contexts is followed.
pub(crate) const CTX_LIMIT: u32 = 4096;
