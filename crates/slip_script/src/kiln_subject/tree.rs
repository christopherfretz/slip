//! The written tree (`spec/api.md` §6.9; `docs/wp/WP-595.md`): what the
//! source says, as written, each node with one parent and one part.
//!
//! **Built once.** The first question about a node walks the written
//! declarations of the unit from the translation unit down and keeps the
//! nodes in pre-order ([`Tree`]): a node's subtree is a run of the array,
//! its children are found by skipping over subtrees, and `nodes_of` cuts a
//! run out of a list per syntax. The walk keeps its own stack, so no depth
//! of nesting in the source deepens the thread's stack.
//!
//! **Numbering** (the contract of `subject.rs`): an expression, a
//! declaration and a statement are numbered by Kiln's own index, so that a
//! node reached through the tree and the same expression reached through
//! `calls_to` or `arguments_as_written` are one value. A clause has no
//! Kiln index: it is numbered by its place in [`Tree::clauses`].
//!
//! **What is a node** is Kiln's to say: a declaration with a row in the
//! declaration-extent table, a statement, a clause of the clause-extent
//! table, and an expression that is not one of those Kiln adds
//! ([`KilnSubject::written_expr`]). What an instantiation makes is never
//! walked into.
//!
//! **Extents are Kiln's records or null.** No offset is computed here: an
//! expression's is `calls.rs`', a statement's and a clause's the range of
//! the first and last token Kiln records, a declaration's its row. Where a
//! record is known not to be the node's own tokens the node has no extent
//! (the flag [`NO_EXTENT`], [`KilnSubject::expr_range_tier`]); each such
//! case is a named gap of §6.9.

#![allow(
    clippy::many_single_char_names,
    reason = "d, e, s, n, i are a declaration, an expression, a statement, a number, an index"
)]

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use slip_kiln::kiln::ast::attr::{AttrKind, AttrNode};
use slip_kiln::kiln::ast::clause_extents::{AttrTarget, TemplateArgListId};
use slip_kiln::kiln::ast::decl::builtin::atomic;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted};
use slip_kiln::kiln::ast::decl_extents::DeclEnd;
use slip_kiln::kiln::ast::expr::{CastKind, ExprFlags, ExprKind, GenericControl, UnaryOp};
use slip_kiln::kiln::ast::expr_extent::WrittenExtents;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::stmt_extent::StmtExtents;
use slip_kiln::kiln::ast::templates::{PatternMemInitArgs, Requirement};
use slip_kiln::kiln::ast::types::ArgView;
use slip_kiln::kiln::ast::{
    ArgListId, AttrId, DeclId, ExprId, LambdaId, StmtId, TemplateParamListId,
};
use slip_kiln::kiln::source::{Loc, Span};
use slip_kiln::ranges::{self, FileRange, Tier};

use super::KilnSubject;
use super::entities::{function_kind, template_parm_kind, value_kind};
use crate::subject::{
    Clause, Declaration, Expression, PlaceOf, Range, Reference, Statement, Value,
};
use crate::syntax::{Part, Syntax};

/// No node.
const NONE: u32 = u32::MAX;

/// Kiln's record of the node's tokens is not the node's own (a named gap of §6.9).
const NO_EXTENT: u8 = 1 << 0;
/// A declaration that shares its declaration's tokens with a sibling
/// (`int a, *b;`): its extent is its own part (§6.9 rule 6).
const GROUPED: u8 = 1 << 1;
/// The class a class template declares: its extent starts after the
/// template head (§6.9 rule 8).
const INNER_CLASS: u8 = 1 << 2;

/// One node, 20 bytes.
#[derive(Clone, Copy, Debug)]
struct Node {
    number: u32,
    /// The parent's index, [`NONE`] for a node of the unit itself.
    parent: u32,
    /// The index after the last node of the subtree.
    end: u32,
    /// The sort's tag (`wire::TAG_*`).
    tag: u8,
    syntax: Syntax,
    part: Part,
    flags: u8,
}

impl Node {
    fn value(&self) -> Value {
        match Value::from_tag(self.tag, self.number) {
            Some(v) => v,
            None => unreachable!("a node has the tag of a sort"),
        }
    }
}

/// Which clause a clause's number names, by Kiln's tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClauseId {
    /// The written mem-initializer of a constructor.
    MemInit(DeclId, u32),
    /// The base-specifier of a class.
    Base(DeclId, u32),
    /// The written capture of a lambda.
    Capture(LambdaId, u32),
    /// The argument of a template argument list.
    TemplateArgument(u32, u32),
    /// The attribute of an attribute-specifier.
    Attribute(u32, u32),
}

/// What [`KilnSubject::tree_census`] counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeCensus {
    pub nodes: usize,
    /// The bytes the tree holds.
    pub bytes: usize,
    /// Nodes the walk reached a second time and left where they were.
    pub repeated: usize,
    /// Declarations of a member list with no row in Kiln's extent table,
    /// and neither implicit nor instantiated.
    pub without_row: usize,
}

/// The written tree of a unit.
#[derive(Debug)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    clauses: Vec<ClauseId>,
    /// (tag, number) → node, sorted.
    index: Vec<(u8, u32, u32)>,
    /// The nodes of each syntax, ascending: `by_syntax[starts[s]..starts[s + 1]]`.
    by_syntax: Vec<u32>,
    starts: Vec<u32>,
    census: TreeCensus,
}

impl Tree {
    fn find(&self, v: Value) -> Option<u32> {
        let key = (v.tag(), v.number());
        self.index
            .binary_search_by_key(&key, |&(tag, number, _)| (tag, number))
            .ok()
            .map(|i| self.index[i].2)
    }

    fn node(&self, v: Value) -> Option<&Node> {
        self.find(v).map(|i| &self.nodes[i as usize])
    }

    /// The indexes of the children of node `at`, in order.
    fn children(&self, at: u32) -> impl Iterator<Item = u32> + '_ {
        let end = self.nodes[at as usize].end;
        let first = Some(at + 1).filter(|&i| i < end);
        std::iter::successors(first, move |&i| {
            Some(self.nodes[i as usize].end).filter(|&n| n < end)
        })
    }
}

/// Something to visit: a node to be, under `parent` as its `part`.
#[derive(Clone, Copy, Debug)]
struct Item {
    what: What,
    parent: u32,
    part: Part,
}

#[derive(Clone, Copy, Debug)]
enum What {
    Decl(DeclId),
    /// The variable of a range-based `for`, whose initialiser is Kiln's.
    LoopVariable(DeclId),
    /// What a template declares; whether a friend declaration declares it.
    Pattern(DeclId, bool),
    /// A declaration a friend declaration declares.
    Befriended(DeclId),
    Stmt(StmtId),
    Expr(ExprId),
    /// A template argument, with its expression when it is one.
    TemplateArgument(u32, u32, Option<ExprId>),
    Clause(ClauseId),
}

/// A set of small numbers.
struct Bits(Vec<u64>);

impl Bits {
    fn new(len: usize) -> Bits {
        Bits(vec![0; len / 64 + 1])
    }

    fn contains(&self, i: u32) -> bool {
        self.0[i as usize / 64] & (1 << (i % 64)) != 0
    }

    /// Whether `i` was not in the set.
    fn insert(&mut self, i: u32) -> bool {
        let (word, bit) = (&mut self.0[i as usize / 64], 1 << (i % 64));
        let new = *word & bit == 0;
        *word |= bit;
        new
    }
}

/// The walk that makes the tree.
struct Walk<'a, 'u> {
    s: &'a KilnSubject<'u>,
    /// Kiln's written extents, to tell what Kiln made.
    extents: &'a StmtExtents<'u>,
    nodes: Vec<Node>,
    clauses: Vec<ClauseId>,
    stack: Vec<Item>,
    decls: Bits,
    stmts: Bits,
    exprs: Bits,
    argument_lists: Bits,
    /// The declarations that are not nodes where their scope lists them.
    elsewhere: HashSet<DeclId>,
    /// By alias-declaration, the class or enumeration its type defines.
    defined_in_alias: HashMap<DeclId, DeclId>,
    /// The attribute-specifiers of a declaration, a statement and a base.
    attrs_of_decl: HashMap<DeclId, Vec<u32>>,
    attrs_of_stmt: HashMap<StmtId, Vec<u32>>,
    attrs_of_base: HashMap<(DeclId, u32), Vec<u32>>,
    census: TreeCensus,
}

impl Walk<'_, '_> {
    fn push(&mut self, what: What, parent: u32, part: Part) {
        self.stack.push(Item { what, parent, part });
    }

    fn expr(&mut self, e: ExprId, parent: u32, part: Part) {
        self.push(What::Expr(e), parent, part);
    }

    fn expr_if(&mut self, e: Option<ExprId>, parent: u32, part: Part) {
        if let Some(e) = e {
            self.expr(e, parent, part);
        }
    }

    fn stmt_if(&mut self, s: Option<StmtId>, parent: u32, part: Part) {
        if let Some(s) = s {
            self.push(What::Stmt(s), parent, part);
        }
    }

    fn decls(&mut self, ds: impl Iterator<Item = DeclId>, parent: u32, part: Part) {
        let ast = self.s.ast;
        // `using I = struct J { … };`: Kiln lists `J`, then `I`; `J` stands
        // inside `I`.
        let mut ds = ds.peekable();
        while let Some(d) = ds.next() {
            if self.s.is_tag(d)
                && let Some(x) = ast.decl_extent(d)
                && x.body.is_valid()
                && let Some(&alias) = ds.peek()
                && self.s.kind(alias) == DeclKind::TypeAlias
                && (x.end == DeclEnd::Other
                    || ast.decl_extent(alias).is_some_and(|a| a.full == x.full))
            {
                self.defined_in_alias.insert(alias, d);
            } else {
                self.push(What::Decl(d), parent, part);
            }
        }
    }

    /// Fills `elsewhere`. Kiln lists a declaration in the scope it declares
    /// into, wherever it stands: what a friend declaration declares (its
    /// node is reached through the friend), and a class or enumeration an
    /// elaborated-type-specifier of another declaration declares
    /// (`struct Y *p;`), which is part of a type and not a node (§6.9
    /// rule 9). Kiln's table gives the declarations of one written
    /// declaration one `full` span.
    fn find_elsewhere(&mut self) {
        let s = self.s;
        let ast = s.ast;
        let mut tags: HashMap<Span, DeclId> = HashMap::new();
        for (d, x) in ast.decl_extents.iter() {
            if s.is_tag(d) && !x.body.is_valid() {
                if x.end == DeclEnd::Other {
                    self.elsewhere.insert(d);
                } else {
                    tags.insert(x.full, d);
                }
            }
        }
        for (d, x) in ast.decl_extents.iter() {
            if s.kind(d) == DeclKind::Friend {
                self.elsewhere.extend(s.declared_by_friend(d));
            } else if !s.is_tag(d)
                && s.kind(d) != DeclKind::ClassTemplate
                && let Some(&tag) = tags.get(&x.full)
            {
                self.elsewhere.insert(tag);
            }
        }
    }

    fn exprs(&mut self, es: impl Iterator<Item = ExprId>, parent: u32, part: Part) {
        for e in es {
            self.expr(e, parent, part);
        }
    }

    fn add(&mut self, v: Value, syntax: Syntax, parent: u32, part: Part, flags: u8) -> u32 {
        let at = self.nodes.len() as u32;
        let part = if parent == NONE { Part::None } else { part };
        self.nodes.push(Node {
            number: v.number(),
            parent,
            end: at + 1,
            tag: v.tag(),
            syntax,
            part,
            flags,
        });
        at
    }

    /// Each item pushes its children in source order; they are visited in
    /// that order, each with its subtree, before what was pushed earlier.
    fn run(&mut self) {
        let ast = self.s.ast;
        self.find_elsewhere();
        self.decls(ast.decls.members(ast.tu), NONE, Part::None);
        self.stack.reverse();
        while let Some(item) = self.stack.pop() {
            let at = self.stack.len();
            self.visit(item);
            self.stack[at..].reverse();
        }
    }

    fn visit(&mut self, Item { what, parent, part }: Item) {
        match what {
            What::Decl(d) => self.decl(d, parent, part, false),
            What::Befriended(d) => self.decl(d, parent, part, true),
            What::LoopVariable(d) => {
                if self.decls.insert(d.index()) {
                    let me = self.add_decl(d, parent, part, 0);
                    self.attributes(self.attrs_of_decl.get(&d).cloned(), me);
                } else {
                    self.census.repeated += 1;
                }
            }
            What::Pattern(d, friend) => {
                if !self.decls.insert(d.index()) {
                    self.census.repeated += 1;
                    return;
                }
                // §6.9 rule 8: only the start of a class is recorded after
                // the template head, and not of a friend's.
                let class = self.s.ast.decls.record(d).is_some();
                let flags = if class && !friend { INNER_CLASS } else { NO_EXTENT };
                let me = self.add_decl(d, parent, part, flags);
                self.attributes(self.attrs_of_decl.get(&d).cloned(), me);
                self.decl_parts(d, me);
            }
            What::Stmt(s) => self.stmt(s, parent, part),
            What::Expr(e) => self.expression(e, parent, part),
            What::TemplateArgument(list, i, e) => {
                let me = self.add_clause(ClauseId::TemplateArgument(list, i), parent, part);
                self.expr_if(e, me, Part::Operand);
            }
            What::Clause(c) => {
                let me = self.add_clause(c, parent, part);
                self.clause_parts(c, me);
            }
        }
    }

    // ---- declarations -----------------------------------------------------

    fn add_decl(&mut self, d: DeclId, parent: u32, part: Part, flags: u8) -> u32 {
        let v = Value::Declaration(Declaration(d.index()));
        self.add(v, self.s.decl_syntax(d), parent, part, flags)
    }

    fn decl(&mut self, d: DeclId, parent: u32, part: Part, friend: bool) {
        let s = self.s;
        let ast = s.ast;
        match s.kind(d) {
            // The wrapper of what it declares; a friend declaration that
            // declares nothing is a node itself.
            DeclKind::Friend => {
                if let Some(x) = s.declared_by_friend(d) {
                    self.push(What::Befriended(x), parent, part);
                    return;
                }
            }
            // Kiln's, or written as something else: a shadow of a
            // using-declaration, a label (its statement is the node), a
            // name of a structured binding or of a contract's result.
            DeclKind::TranslationUnit
            | DeclKind::UsingShadow
            | DeclKind::ConstructorUsingShadow
            | DeclKind::UsingPack
            | DeclKind::ImplicitParam
            | DeclKind::Binding
            | DeclKind::RequiresExprBody
            | DeclKind::Label
            | DeclKind::ContractResultName
            | DeclKind::LifetimeExtendedTemporary
            | DeclKind::TemplateParamObject
            | DeclKind::ImplicitConceptSpecialization => return,
            _ => {}
        }
        if ast.decls.get(d).has(DeclFlags::IMPLICIT) || !friend && self.elsewhere.contains(&d) {
            return;
        }
        let instantiated = s.instantiated_or_implicit(d);
        if ast.decl_extent(d).is_none() {
            self.census.without_row += usize::from(!instantiated);
            return;
        }
        if !self.decls.insert(d.index()) {
            self.census.repeated += 1;
            return;
        }
        if instantiated {
            // An explicit instantiation: written, but what it holds is an
            // instantiation's, except its template arguments.
            let v = Value::Declaration(Declaration(d.index()));
            let me = self.add(v, Syntax::OtherDeclaration, parent, part, 0);
            self.arguments_of_decl(d, me);
            return;
        }
        let me = self.add_decl(d, parent, part, 0);
        self.attributes(self.attrs_of_decl.get(&d).cloned(), me);
        if let Some(t) = ast.template_info(d) {
            self.template_head(t.params, me);
            self.expr_if(t.constraint, me, Part::Initializer);
            if let Some(p) = t.pattern {
                self.push(What::Pattern(p, friend), me, Part::Inner);
            }
            return;
        }
        if let Some((_, p)) = ast.partial_spec_info(d) {
            self.template_head(p.params, me);
        }
        self.arguments_of_decl(d, me);
        self.decl_parts(d, me);
    }

    /// The parameters of a template head and its requires-clause.
    fn template_head(&mut self, params: TemplateParamListId, me: u32) {
        let ast = self.s.ast;
        let list = ast.templates.param_list(params);
        self.decls(ast.lists.iter::<DeclId>(list.params), me, Part::TemplateParameters);
        self.expr_if(list.requires, me, Part::Condition);
    }

    /// What declaration `d` holds besides its attributes and its template
    /// head.
    fn decl_parts(&mut self, d: DeclId, me: u32) {
        let ast = self.s.ast;
        let decls = &ast.decls;
        if let Some(form) = decls.friend_form_row(d) {
            let heads: Vec<_> = ast.lists.iter::<TemplateParamListId>(form.heads).collect();
            if let Some(&head) = heads.last() {
                self.template_head(head, me);
            }
            self.expr_if(form.requires, me, Part::Condition);
            return;
        }
        if let Some(tag) = self.defined_in_alias.remove(&d) {
            self.push(What::Decl(tag), me, Part::Inner);
        }
        if let Some(p) = ast.template_parm(d) {
            if let Some(l) = p.params {
                self.template_head(l, me);
            }
            if let Some(a) = ast.templates.defaults.get(d)
                && let ArgView::Expr { expr, .. } = a.view()
            {
                self.expr(expr, me, Part::Initializer);
            }
            return;
        }
        if let Some(f) = decls.function(d) {
            self.expr_if(decls.cold.explicit_expr.get(d).copied(), me, Part::Operand);
            self.decls(ast.lists.iter::<DeclId>(f.params), me, Part::Parameters);
            self.expr_if(ast.templates.trailing_requires.get(d).copied(), me, Part::Condition);
            if let Some(&c) = decls.cold.contracts.get(d) {
                for c in ast.lists.iter::<StmtId>(c) {
                    self.push(What::Stmt(c), me, Part::Statements);
                }
            }
            // Those of a function-try-block stand after its `try`: they are
            // the block's ([except.pre]).
            if f.body.is_none_or(|b| ast.stmts.get(b).kind() != StmtKind::CXXTryStmt) {
                self.member_initializers(d, me);
            }
            if f.spec.defaulted() == Defaulted::No {
                self.stmt_if(f.body, me, Part::Body);
            }
            return;
        }
        if let Some(p) = decls.param(d) {
            // A redeclaration's parameter has the default argument of the
            // declaration that writes it, which comes first.
            let written = p.default_arg.and_then(|e| self.s.written_expr(e));
            self.expr_if(
                written.filter(|e| !self.exprs.contains(e.index())),
                me,
                Part::Initializer,
            );
        } else if let Some(v) = decls.var(d) {
            self.expr_if(v.init, me, Part::Initializer);
        } else if let Some(f) = decls.field(d) {
            self.expr_if(f.bit_width, me, Part::Operand);
            self.expr_if(f.init, me, Part::Initializer);
        } else if let Some(x) = decls.enumerator(d) {
            self.expr_if(x.init, me, Part::Initializer);
        } else if let Some(x) = decls.static_assert(d) {
            self.expr(x.cond, me, Part::Condition);
            self.expr_if(x.message, me, Part::Operand);
        } else if decls.member_list(d).is_some() {
            let bases = ast.clause_extents.raw_bases(d).map_or(0, |l| l.items.len());
            for i in 0..bases as u32 {
                self.push(What::Clause(ClauseId::Base(d, i)), me, Part::Bases);
            }
            let part =
                if self.s.kind(d) == DeclKind::Enum { Part::Enumerators } else { Part::Members };
            self.decls(decls.members(d), me, part);
        }
    }

    fn member_initializers(&mut self, d: DeclId, me: u32) {
        let n = self.s.ast.clause_extents.raw_mem_inits(d).map_or(0, |l| l.items.len());
        for i in 0..n as u32 {
            self.push(What::Clause(ClauseId::MemInit(d, i)), me, Part::MemberInitializers);
        }
    }

    /// The template arguments declaration `d` is written with: those of a
    /// specialisation or of an explicit instantiation.
    fn arguments_of_decl(&mut self, d: DeclId, me: u32) {
        let ast = self.s.ast;
        let list = ast.clause_extents.template_args_of_decl(ast, d);
        if list.is_none() {
            return;
        }
        let mut args: Vec<ArgListId> = ast.templates.args_as_written(d).into_iter().collect();
        if let Some(more) = ast.templates.spec_written_args_extra(ast.first(d)) {
            args.extend(more.iter().map(|&(_, l)| l));
        }
        self.template_arguments(list, &args, me);
    }

    // ---- clauses ----------------------------------------------------------

    fn add_clause(&mut self, c: ClauseId, parent: u32, part: Part) -> u32 {
        let v = Value::Clause(Clause(self.clauses.len() as u32));
        self.clauses.push(c);
        let syntax = match c {
            ClauseId::MemInit(..) => Syntax::MemberInitializer,
            ClauseId::Base(..) => Syntax::BaseSpecifier,
            ClauseId::Capture(..) => Syntax::Capture,
            ClauseId::TemplateArgument(..) => Syntax::TemplateArgument,
            ClauseId::Attribute(..) => Syntax::Attribute,
        };
        self.add(v, syntax, parent, part, 0)
    }

    fn attributes(&mut self, specifiers: Option<Vec<u32>>, me: u32) {
        for spec in specifiers.into_iter().flatten() {
            let n = self.s.ast.clause_extents.attr_specifiers()[spec as usize].items.len();
            for i in 0..n as u32 {
                self.push(What::Clause(ClauseId::Attribute(spec, i)), me, Part::Attributes);
            }
        }
    }

    /// The arguments of written list `list`. An argument's expression is
    /// that of the same place in `args`, Kiln's list as written, when the
    /// two have the same length and the expression begins with the
    /// argument's first token.
    /// Pushes the template arguments written in the list `list` as children
    /// of `me`; `args` are the argument lists Kiln keeps for what the list
    /// belongs to. An argument's expression is the one that starts where
    /// the argument does.
    fn template_arguments(&mut self, list: Option<TemplateArgListId>, args: &[ArgListId], me: u32) {
        let Some(list) = list else { return };
        if !self.argument_lists.insert(list.0) {
            return;
        }
        let ast = self.s.ast;
        let items = &ast.clause_extents.template_arg_lists()[list.0 as usize].items;
        for (i, item) in items.iter().enumerate() {
            let expr = args.iter().find_map(|&l| {
                let l = ast.types.args(l);
                let ArgView::Expr { expr, .. } =
                    l.get(i).filter(|_| l.len() == items.len())?.view()
                else {
                    return None;
                };
                let (first, _) = self.extents.exprs().get(expr)?;
                (first == item.first).then_some(expr)
            });
            self.push(What::TemplateArgument(list.0, i as u32, expr), me, Part::TemplateArguments);
        }
    }

    fn clause_parts(&mut self, c: ClauseId, me: u32) {
        let ast = self.s.ast;
        match c {
            ClauseId::MemInit(d, i) => {
                if let Some(p) = ast.pattern_mem_inits(d) {
                    match p.inits.get(i as usize).map(|x| &x.init) {
                        Some(PatternMemInitArgs::Paren { args, .. }) => {
                            self.exprs(args.iter().copied(), me, Part::Arguments);
                        }
                        Some(PatternMemInitArgs::List(e)) => self.expr(*e, me, Part::Initializer),
                        None => {}
                    }
                } else if let Some(x) =
                    ast.ctor_inits(d).find(|x| x.is_written() && u32::from(x.written_index) == i)
                {
                    self.expr(x.init, me, Part::Initializer);
                }
            }
            ClauseId::Base(d, i) => {
                self.attributes(self.attrs_of_base.get(&(d, i)).cloned(), me);
            }
            ClauseId::Capture(l, i) => {
                let lambda = ast.exprs.lambdas.get(l);
                let mut written =
                    (0..lambda.captures.len()).filter(|&j| !lambda.captures[j].implicit);
                let Some(j) = written.nth(i as usize).filter(|&j| lambda.captures[j].init) else {
                    return;
                };
                let init = lambda
                    .inits
                    .and_then(|x| ast.lists.at::<ExprId>(x, j))
                    .or_else(|| lambda.captures[j].var.and_then(|v| ast.decls.var(v)?.init));
                self.expr_if(init, me, Part::Initializer);
            }
            ClauseId::Attribute(spec, i) => {
                let item = &ast.clause_extents.attr_specifiers()[spec as usize].items[i as usize];
                if let Some(a) = item.attr {
                    self.expr_if(self.attribute_expr(a), me, Part::Operand);
                }
            }
            ClauseId::TemplateArgument(..) => {}
        }
    }

    /// The expression of attribute `a`, for the attributes Kiln keeps it of.
    fn attribute_expr(&self, a: AttrId) -> Option<ExprId> {
        let a = self.s.ast.attrs.get(a);
        let holds = match a.kind {
            // `alignas(T)` holds its type in `b`.
            AttrKind::ALIGNED => a.b == 0,
            AttrKind::ASSUME | AttrKind::ENABLE_IF | AttrKind::DIAGNOSE_IF => true,
            _ => false,
        };
        if holds && a.flags & AttrNode::IMPLICIT == 0 { ExprId::try_new(a.a) } else { None }
    }

    // ---- statements -------------------------------------------------------

    #[allow(clippy::too_many_lines, reason = "one arm per StmtKind")]
    fn stmt(&mut self, s: StmtId, parent: u32, part: Part) {
        let ast = self.s.ast;
        let stmts = &ast.stmts;
        let kind = stmts.get(s).kind();
        let syntax = match kind {
            // The body as written; the rest is Kiln's.
            StmtKind::CoroutineBodyStmt => {
                self.push(What::Stmt(stmts.coroutine_body(s).body), parent, part);
                return;
            }
            StmtKind::NullStmt => {
                // Kiln's null statement where the source has none.
                if self.extents.get(s).is_none() {
                    return;
                }
                Syntax::NullStatement
            }
            StmtKind::CompoundStmt => Syntax::Compound,
            StmtKind::DeclStmt => Syntax::DeclarationStatement,
            StmtKind::ExprStmt => Syntax::ExpressionStatement,
            StmtKind::IfStmt => Syntax::IfStatement,
            StmtKind::SwitchStmt => Syntax::SwitchStatement,
            StmtKind::CaseStmt | StmtKind::DefaultStmt => Syntax::CaseLabel,
            StmtKind::BreakStmt => Syntax::BreakStatement,
            StmtKind::ContinueStmt => Syntax::ContinueStatement,
            StmtKind::WhileStmt => Syntax::WhileStatement,
            StmtKind::DoStmt => Syntax::DoStatement,
            StmtKind::ForStmt => Syntax::ForStatement,
            StmtKind::CXXForRangeStmt => Syntax::RangeForStatement,
            StmtKind::ReturnStmt => Syntax::ReturnStatement,
            StmtKind::LabelStmt => Syntax::Label,
            StmtKind::GotoStmt | StmtKind::IndirectGotoStmt => Syntax::GotoStatement,
            StmtKind::CXXTryStmt => Syntax::TryBlock,
            StmtKind::CXXCatchStmt => Syntax::Handler,
            StmtKind::AttributedStmt
            | StmtKind::CXXExpansionStmt
            | StmtKind::CoreturnStmt
            | StmtKind::GCCAsmStmt
            | StmtKind::ContractAssertStmt => Syntax::OtherStatement,
        };
        if !self.stmts.insert(s.index()) {
            self.census.repeated += 1;
            return;
        }
        let me = self.add(Value::Statement(Statement(s.index())), syntax, parent, part, 0);
        self.attributes(self.attrs_of_stmt.get(&s).cloned(), me);
        // A condition that declares a variable: the variable, not Kiln's
        // use of it.
        match kind {
            StmtKind::CompoundStmt => {
                for c in ast.lists.iter::<StmtId>(stmts.compound_body(s)) {
                    self.push(What::Stmt(c), me, Part::Statements);
                }
            }
            StmtKind::DeclStmt => {
                self.decls(
                    ast.lists.iter::<DeclId>(stmts.decl_stmt_decls(s)),
                    me,
                    Part::Declarators,
                );
            }
            StmtKind::ExprStmt => self.expr(stmts.expr_stmt_expr(s), me, Part::Operand),
            StmtKind::IfStmt => {
                let i = *stmts.if_data(s);
                self.stmt_if(i.init, me, Part::Init);
                self.condition(i.cond_var, i.cond, me);
                self.stmt_if(i.then, me, Part::ThenBranch);
                self.stmt_if(i.els, me, Part::ElseBranch);
            }
            StmtKind::SwitchStmt => {
                let w = *stmts.switch_data(s);
                self.stmt_if(w.init, me, Part::Init);
                self.condition(w.cond_var, Some(w.cond), me);
                self.push(What::Stmt(w.body), me, Part::Body);
            }
            StmtKind::CaseStmt => {
                let c = *stmts.case_data(s);
                self.expr(c.lhs, me, Part::Left);
                self.expr_if(c.rhs, me, Part::Right);
                self.push(What::Stmt(c.sub), me, Part::Body);
            }
            StmtKind::DefaultStmt => self.push(What::Stmt(stmts.default_sub(s)), me, Part::Body),
            StmtKind::LabelStmt => self.push(What::Stmt(stmts.sub_stmt(s)), me, Part::Body),
            StmtKind::AttributedStmt => self.push(What::Stmt(stmts.sub_stmt(s)), me, Part::Inner),
            StmtKind::DoStmt => {
                let l = *stmts.loop_data(s);
                self.stmt_if(l.body, me, Part::Body);
                self.condition(l.cond_var, l.cond, me);
            }
            StmtKind::WhileStmt | StmtKind::ForStmt => {
                let l = *stmts.loop_data(s);
                self.stmt_if(l.init, me, Part::Init);
                self.condition(l.cond_var, l.cond, me);
                self.expr_if(l.inc, me, Part::Increment);
                self.stmt_if(l.body, me, Part::Body);
            }
            StmtKind::CXXForRangeStmt => {
                let r = *stmts.range_for_data(s);
                self.stmt_if(r.init, me, Part::Init);
                self.push(What::LoopVariable(r.loop_var), me, Part::Variable);
                self.expr_if(ast.decls.var(r.range).and_then(|v| v.init), me, Part::Operand);
                self.push(What::Stmt(r.body), me, Part::Body);
            }
            // The pattern as written; never the expansions.
            StmtKind::CXXExpansionStmt => {
                let x = *stmts.expansion_data(s);
                self.stmt_if(x.init, me, Part::Init);
                self.push(What::LoopVariable(x.decl), me, Part::Variable);
                self.exprs(ast.lists.iter::<ExprId>(x.exprs), me, Part::Arguments);
                self.expr_if(x.range_init, me, Part::Operand);
                self.push(What::Stmt(x.body), me, Part::Body);
            }
            StmtKind::ReturnStmt => self.expr_if(stmts.return_value(s), me, Part::Operand),
            StmtKind::IndirectGotoStmt => {
                self.expr(stmts.indirect_goto_target(s), me, Part::Operand);
            }
            StmtKind::ContractAssertStmt => self.expr(stmts.contract_cond(s), me, Part::Condition),
            StmtKind::CoreturnStmt => self.expr_if(stmts.coreturn_operand(s), me, Part::Operand),
            StmtKind::CXXTryStmt => {
                if part == Part::Body
                    && let Some(Value::Declaration(Declaration(d))) =
                        self.nodes.get(parent as usize).map(Node::value)
                    && let Some(d) = self.s.decl(d)
                {
                    self.member_initializers(d, me);
                }
                self.push(What::Stmt(stmts.try_block(s)), me, Part::Body);
                for h in ast.lists.iter::<StmtId>(stmts.try_handlers(s)) {
                    self.push(What::Stmt(h), me, Part::Handlers);
                }
            }
            StmtKind::CXXCatchStmt => {
                self.decls(stmts.catch_var(s).into_iter(), me, Part::Variable);
                self.push(What::Stmt(stmts.catch_block(s)), me, Part::Body);
            }
            StmtKind::GCCAsmStmt => {
                self.exprs(stmts.asm_operands(s).iter().map(|o| o.expr), me, Part::Arguments);
            }
            StmtKind::CoroutineBodyStmt
            | StmtKind::NullStmt
            | StmtKind::BreakStmt
            | StmtKind::ContinueStmt
            | StmtKind::GotoStmt => {}
        }
    }

    fn condition(&mut self, variable: Option<DeclId>, cond: Option<ExprId>, me: u32) {
        match variable {
            Some(d) => self.push(What::Decl(d), me, Part::Condition),
            None => self.expr_if(cond, me, Part::Condition),
        }
    }

    // ---- expressions ------------------------------------------------------

    fn expression(&mut self, e: ExprId, parent: u32, part: Part) {
        let s = self.s;
        let ast = s.ast;
        let exprs = &ast.exprs;
        let Some(e) = s.written_expr(e) else { return };
        let n = exprs.get(e);
        // A list Kiln made: a sub-aggregate whose braces were left out, a
        // designated member's.
        if n.kind() == ExprKind::InitListExpr && !s.has_written_braces(e) {
            let list = exprs.syntactic_list(e).unwrap_or(e);
            for c in ast.lists.iter::<ExprId>(exprs.init_list_inits(list)) {
                self.expr(c, parent, part);
            }
            return;
        }
        if !self.exprs.insert(e.index()) {
            self.census.repeated += 1;
            return;
        }
        let flags = if self.starts_at_the_name(e, parent, part) { NO_EXTENT } else { 0 };
        let v = Value::Expression(Expression(e.index()));
        let me = self.add(v, s.expr_syntax(e), parent, part, flags);
        self.expr_parts(e, me);
    }

    /// Whether construction `e` is the initialiser of `parent`, a
    /// declaration, a member initializer or a `new`, and Kiln's record of
    /// its tokens holds the name or the type initialised (`O a{1};` is
    /// recorded as `a{1}`, `new (O)(1)` as `O)(1)`).
    fn starts_at_the_name(&self, e: ExprId, parent: u32, part: Part) -> bool {
        let Some(p) = self.nodes.get(parent as usize) else { return false };
        let ast = self.s.ast;
        let Some((first, last)) = self.extents.exprs().get(e) else { return false };
        match p.value() {
            Value::Expression(_) => {
                p.syntax == Syntax::NewExpression
                    && part == Part::Initializer
                    && ast.exprs.get(e).kind() == ExprKind::CXXConstructExpr
            }
            Value::Declaration(Declaration(n)) => {
                self.s.decl(n).is_some_and(|d| ast.decls.get(d).loc() == first)
            }
            Value::Clause(Clause(n)) => match self.clauses[n as usize] {
                ClauseId::MemInit(d, i) => {
                    ast.exprs.get(e).kind() == ExprKind::CXXConstructExpr
                        && ast.clause_extents.raw_mem_inits(d).is_some_and(|l| {
                            let item = l.items[i as usize];
                            item.first == first || item.last == last
                        })
                }
                _ => false,
            },
            _ => false,
        }
    }

    #[allow(clippy::too_many_lines, reason = "one arm per ExprKind that has parts")]
    fn expr_parts(&mut self, e: ExprId, me: u32) {
        let s = self.s;
        let ast = s.ast;
        let exprs = &ast.exprs;
        let lists = &ast.lists;
        let n = exprs.get(e);
        match n.kind() {
            ExprKind::IntegerLiteral
            | ExprKind::FloatingLiteral
            | ExprKind::CharacterLiteral
            | ExprKind::StringLiteral
            | ExprKind::CXXBoolLiteralExpr
            | ExprKind::CXXNullPtrLiteralExpr
            | ExprKind::UserDefinedLiteral
            | ExprKind::ImaginaryLiteral
            | ExprKind::EmbedExpr
            | ExprKind::GNUNullExpr
            | ExprKind::CXXThisExpr
            | ExprKind::PredefinedExpr
            | ExprKind::SourceLocExpr
            | ExprKind::SizeOfPackExpr
            | ExprKind::FunctionParmPackExpr
            | ExprKind::CXXScalarValueInitExpr => {}
            ExprKind::DeclRefExpr
            | ExprKind::UnresolvedLookupExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::MemberExpr
            | ExprKind::UnresolvedMemberExpr
            | ExprKind::CXXDependentScopeMemberExpr => {
                self.expr_if(s.object_expr(e), me, Part::Object);
                let args = match n.kind() {
                    ExprKind::DeclRefExpr => exprs.decl_ref_extra(e).and_then(|x| x.template_args),
                    ExprKind::MemberExpr => ast.member_access_name(e).and_then(|x| x.template_args),
                    _ => ast.templates.expr_targs.get(e).copied(),
                };
                self.template_arguments(
                    ast.clause_extents.template_args_of_expr(ast, e),
                    args.as_slice(),
                    me,
                );
            }
            ExprKind::ConceptSpecializationExpr => {
                let args = ArgListId::try_new(n.b());
                self.template_arguments(
                    ast.clause_extents.template_args_of_expr(ast, e),
                    args.as_slice(),
                    me,
                );
            }
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => {
                if s.expr_syntax(e) == Syntax::Literal {
                    return;
                }
                let mut args = lists.iter::<ExprId>(exprs.call_args(e));
                // An object written before a function with an explicit
                // object parameter (`s.f(2)`) is Kiln's first argument.
                if s.has_explicit_object(e)
                    && let Some(object) = args.next()
                    && !s.is_implicit_object(object)
                {
                    self.expr(object, me, Part::Object);
                }
                self.expr(exprs.callee(e), me, Part::Callee);
                self.exprs(args, me, Part::Arguments);
            }
            ExprKind::CXXOperatorCallExpr => {
                let args: Vec<ExprId> = lists.iter::<ExprId>(exprs.call_args(e)).collect();
                let Some((&first, rest)) = args.split_first() else { return };
                match s.expr_syntax(e) {
                    Syntax::Call => {
                        self.expr(first, me, Part::Callee);
                        self.exprs(rest.iter().copied(), me, Part::Arguments);
                    }
                    Syntax::Subscript => {
                        self.expr(first, me, Part::Object);
                        self.exprs(rest.iter().copied(), me, Part::Arguments);
                    }
                    // A postfix `++` has a second argument of Kiln's.
                    Syntax::Unary => self.expr(first, me, Part::Operand),
                    _ => {
                        self.expr(first, me, Part::Left);
                        self.expr_if(rest.first().copied(), me, Part::Right);
                    }
                }
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                let mut it = lists.iter::<ExprId>(exprs.rewritten_written(e).1);
                self.expr_if(it.next(), me, Part::Left);
                self.expr_if(it.next(), me, Part::Right);
            }
            ExprKind::UnaryOperator
            | ExprKind::ParenExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => {
                self.expr(s.converted(exprs.operand(e)), me, Part::Operand);
            }
            ExprKind::CompoundLiteralExpr => {
                let Some(x) = exprs.first_child(e, lists).and_then(|x| s.written_expr(x)) else {
                    return;
                };
                match exprs.get(x).kind() {
                    ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                        self.exprs(
                            lists.iter::<ExprId>(exprs.construct_args(x)),
                            me,
                            Part::Arguments,
                        );
                    }
                    ExprKind::InitListExpr => {
                        let list = exprs.syntactic_list(x).unwrap_or(x);
                        self.exprs(
                            lists.iter::<ExprId>(exprs.init_list_inits(list)),
                            me,
                            Part::Arguments,
                        );
                    }
                    _ => self.expr(x, me, Part::Arguments),
                }
            }
            ExprKind::BinaryOperator => {
                let [l, r] = exprs.operands(e);
                self.expr(l, me, Part::Left);
                self.expr(r, me, Part::Right);
            }
            ExprKind::CompoundAssignOperator => {
                self.expr(ExprId::new(n.a()), me, Part::Left);
                self.expr(exprs.compound_assign(e).rhs, me, Part::Right);
            }
            ExprKind::ConditionalOperator => {
                let [then, els] = exprs.cond_arms(e);
                self.expr(ExprId::new(n.a()), me, Part::Condition);
                self.expr(then, me, Part::ThenBranch);
                self.expr(els, me, Part::ElseBranch);
            }
            // `a ?: b`.
            ExprKind::BinaryConditionalOperator => {
                let [common, _, _, els] = exprs.binary_conditional_operands(e, lists);
                self.expr(common, me, Part::Condition);
                self.expr(els, me, Part::ElseBranch);
            }
            // In written order: `8[q]` has the object `8`.
            ExprKind::ArraySubscriptExpr => {
                let [base, index] = exprs.operands(e);
                self.expr(base, me, Part::Object);
                self.expr(index, me, Part::Arguments);
            }
            ExprKind::CXXFunctionalCastExpr => {
                let operand = exprs.operand(e);
                match s.functional_cast_arguments(operand) {
                    _ if s.expr_syntax(e) == Syntax::Cast => self.expr(operand, me, Part::Operand),
                    Some(args) => self.exprs(args.into_iter(), me, Part::Arguments),
                    None => self.expr(operand, me, Part::Arguments),
                }
            }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                self.exprs(lists.iter::<ExprId>(exprs.construct_args(e)), me, Part::Arguments);
            }
            // Kiln's operands are in clang's order, the memory orders before
            // the values; it tells which argument each one is.
            ExprKind::AtomicExpr => {
                let subs: Vec<ExprId> = lists.iter::<ExprId>(exprs.atomic_subs(e)).collect();
                let order = atomic::form(exprs.atomic_op(e)).map_or(&[][..], |f| f.arg_to_sub());
                self.exprs(order.iter().map(|&i| subs[i]), me, Part::Arguments);
            }
            // `T{...}` of a dependent `T`: the list is not a node of its
            // own, as for a `T` that is known.
            ExprKind::CXXUnresolvedConstructExpr => {
                let args = exprs.children(e, lists);
                match args[..] {
                    [l] if exprs.get(l).kind() == ExprKind::InitListExpr
                        && exprs.end_loc(l) == exprs.end_loc(e) =>
                    {
                        self.exprs(
                            lists.iter::<ExprId>(exprs.init_list_inits(l)),
                            me,
                            Part::Arguments,
                        );
                    }
                    _ => self.exprs(args.into_iter(), me, Part::Arguments),
                }
            }
            ExprKind::InitListExpr => {
                let list = exprs.syntactic_list(e).unwrap_or(e);
                self.exprs(lists.iter::<ExprId>(exprs.init_list_inits(list)), me, Part::Arguments);
            }
            ExprKind::LambdaExpr => self.lambda(e, me),
            ExprKind::CXXNewExpr => {
                let x = exprs.new_extra(e);
                if let Some(l) = x.placement {
                    self.exprs(lists.iter::<ExprId>(l), me, Part::Arguments);
                }
                // The bound of `new int[]{1, 2}` is Kiln's: it has no
                // written extent.
                let size = x.array_size.filter(|&n| self.extents.exprs().get(n).is_some());
                self.expr_if(size, me, Part::Operand);
                self.expr_if(x.init, me, Part::Initializer);
            }
            ExprKind::CXXDeleteExpr => self.expr(exprs.delete_operand(e), me, Part::Operand),
            ExprKind::CXXThrowExpr => self.expr_if(exprs.throw_operand(e), me, Part::Operand),
            ExprKind::UnaryExprOrTypeTraitExpr => {
                if exprs.trait_type_arg(e).is_none() {
                    self.expr_if(exprs.first_child(e, lists), me, Part::Operand);
                }
            }
            ExprKind::CXXNoexceptExpr | ExprKind::PackExpansionExpr | ExprKind::CXXTypeidExpr => {
                self.expr_if(exprs.first_child(e, lists), me, Part::Operand);
            }
            ExprKind::CoawaitExpr | ExprKind::CoyieldExpr | ExprKind::DependentCoawaitExpr => {
                self.expr(exprs.coawait_operand(e, lists), me, Part::Operand);
            }
            ExprKind::StmtExpr => {
                self.push(What::Stmt(exprs.stmt_expr_body(e)), me, Part::Body);
            }
            ExprKind::RequiresExpr => {
                let Some(r) = ast.requires_of(e) else { return };
                self.decls(lists.iter::<DeclId>(r.params), me, Part::Parameters);
                for q in ast.templates.requirements(r) {
                    match *q {
                        Requirement::Simple(x)
                        | Requirement::Nested(x)
                        | Requirement::Compound { expr: x, .. } => {
                            self.expr(x, me, Part::Arguments);
                        }
                        Requirement::Type(..) => {}
                    }
                }
            }
            ExprKind::GenericSelectionExpr => {
                if let GenericControl::Expr(c) = exprs.generic_control(e, lists) {
                    self.expr(c, me, Part::Operand);
                }
                self.exprs(
                    exprs.generic_assocs(e, lists).into_iter().map(|a| a.expr),
                    me,
                    Part::Arguments,
                );
            }
            ExprKind::PackIndexingExpr => {
                self.expr_if(ExprId::try_new(n.a()), me, Part::Object);
                self.expr_if(ExprId::try_new(n.b()), me, Part::Operand);
            }
            _ => self.exprs(exprs.children(e, lists).into_iter(), me, Part::Arguments),
        }
    }

    fn lambda(&mut self, e: ExprId, me: u32) {
        let ast = self.s.ast;
        let id = ast.exprs.lambda_id(e);
        let l = ast.exprs.lambda(e);
        self.attributes(l.call_op.and_then(|d| self.attrs_of_decl.get(&d).cloned()), me);
        let captures = ast.clause_extents.lambda_captures(id).map_or(0, |c| c.items.len());
        for i in 0..captures as u32 {
            self.push(What::Clause(ClauseId::Capture(id, i)), me, Part::Captures);
        }
        if let Some(op) = l.call_op {
            // A generic lambda's operator is a template's pattern.
            let template = ast.described_template(op).unwrap_or(op);
            if let Some(t) = ast.template_info(template) {
                self.template_head(t.params, me);
            }
            let op = ast.template_info(template).and_then(|t| t.pattern).unwrap_or(op);
            if l.explicit_params
                && let Some(f) = ast.decls.function(op)
            {
                self.decls(ast.lists.iter::<DeclId>(f.params), me, Part::Parameters);
            }
            self.expr_if(ast.templates.trailing_requires.get(op).copied(), me, Part::Operand);
        }
        self.stmt_if(l.body, me, Part::Body);
    }
}

/// What a node is, by Kiln's kinds.
impl KilnSubject<'_> {
    /// Whether `d` is a class or an enumeration.
    fn is_tag(&self, d: DeclId) -> bool {
        self.ast.decls.record(d).is_some() || self.kind(d) == DeclKind::Enum
    }

    /// What friend declaration `f` declares; `None` when it names something
    /// declared elsewhere.
    fn declared_by_friend(&self, f: DeclId) -> Option<DeclId> {
        let full = self.ast.decl_extent(f)?.full;
        let d = self.befriended(f)?;
        self.ast.decl_extent(d).is_some_and(|x| x.full == full).then_some(d)
    }

    /// The syntax of written declaration `d` (or of a template's pattern).
    fn decl_syntax(&self, d: DeclId) -> Syntax {
        let ast = self.ast;
        let k = self.kind(d);
        if ast.template_info(d).is_some() {
            return Syntax::TemplateDeclaration;
        }
        if function_kind(k) {
            return Syntax::FunctionDeclaration;
        }
        if k == DeclKind::ParmVar || template_parm_kind(k) {
            return Syntax::ParameterDeclaration;
        }
        let member = || ast.decls.lexical_ctx(d).is_some_and(|c| ast.decls.record(c).is_some());
        if ast.decls.var(d).is_some() {
            return if member() { Syntax::MemberDeclaration } else { Syntax::VariableDeclaration };
        }
        // A declaration of a class or an enumeration that does not define
        // it is no `class_definition`.
        let defines = ast.definition(d) == Some(d);
        if ast.decls.record(d).is_some() {
            return if defines { Syntax::ClassDefinition } else { Syntax::OtherDeclaration };
        }
        match k {
            DeclKind::Namespace => Syntax::NamespaceDefinition,
            DeclKind::Field => Syntax::MemberDeclaration,
            DeclKind::Enum if defines => Syntax::EnumDefinition,
            DeclKind::EnumConstant => Syntax::Enumerator,
            DeclKind::Typedef | DeclKind::TypeAlias => Syntax::AliasDeclaration,
            DeclKind::Using
            | DeclKind::UsingEnum
            | DeclKind::UnresolvedUsingValue
            | DeclKind::UnresolvedUsingTypename => Syntax::UsingDeclaration,
            DeclKind::UsingDirective => Syntax::UsingDirective,
            DeclKind::NamespaceAlias => Syntax::NamespaceAlias,
            _ => Syntax::OtherDeclaration,
        }
    }

    /// The object written before `.` or `->` in the name `e`; `None` for a
    /// name without one (an implicit `this` is not written).
    fn object_expr(&self, e: ExprId) -> Option<ExprId> {
        let exprs = &self.ast.exprs;
        let base = match exprs.get(e).kind() {
            ExprKind::MemberExpr => exprs.operand(e),
            ExprKind::UnresolvedMemberExpr | ExprKind::CXXDependentScopeMemberExpr => {
                exprs.first_child(e, &self.ast.lists)?
            }
            _ => return None,
        };
        self.written_expr(base)
    }

    /// The syntax of expression `e`, a node.
    fn expr_syntax(&self, e: ExprId) -> Syntax {
        let ast = self.ast;
        let exprs = &ast.exprs;
        match exprs.get(e).kind() {
            ExprKind::IntegerLiteral
            | ExprKind::FloatingLiteral
            | ExprKind::CharacterLiteral
            | ExprKind::StringLiteral
            | ExprKind::CXXBoolLiteralExpr
            | ExprKind::CXXNullPtrLiteralExpr
            | ExprKind::UserDefinedLiteral
            | ExprKind::ImaginaryLiteral
            | ExprKind::EmbedExpr
            | ExprKind::GNUNullExpr => Syntax::Literal,
            ExprKind::DeclRefExpr
            | ExprKind::UnresolvedLookupExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::FunctionParmPackExpr => Syntax::Name,
            ExprKind::MemberExpr
            | ExprKind::UnresolvedMemberExpr
            | ExprKind::CXXDependentScopeMemberExpr => {
                if self.object_expr(e).is_some() { Syntax::MemberAccess } else { Syntax::Name }
            }
            // Kiln's call of a user-defined literal's operator.
            ExprKind::CallExpr if exprs.end_loc(e) == Some(exprs.get(e).loc()) => Syntax::Literal,
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => Syntax::Call,
            ExprKind::CXXOperatorCallExpr => {
                let written = ast
                    .lists
                    .iter::<ExprId>(exprs.call_args(e))
                    .filter(|&a| exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr)
                    .count();
                operator_syntax(exprs.operator_call_op(e), written)
            }
            ExprKind::CXXRewrittenBinaryOperator => Syntax::Binary,
            ExprKind::UnaryOperator => Syntax::Unary,
            ExprKind::BinaryOperator => {
                if exprs.binary_op(e).is_assignment() { Syntax::Assignment } else { Syntax::Binary }
            }
            ExprKind::CompoundAssignOperator => Syntax::Assignment,
            ExprKind::ConditionalOperator | ExprKind::BinaryConditionalOperator => {
                Syntax::Conditional
            }
            ExprKind::ArraySubscriptExpr => Syntax::Subscript,
            ExprKind::ParenExpr => Syntax::Parenthesized,
            ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => Syntax::Cast,
            // `T(x)` of a type that is no class is a cast; of a class,
            // `T{...}` and `T(a, b)` make an object.
            ExprKind::CXXFunctionalCastExpr => {
                let made = exprs.cast_kind(e) == CastKind::ConstructorConversion
                    || self.functional_cast_arguments(exprs.operand(e)).is_some();
                if made { Syntax::Construction } else { Syntax::Cast }
            }
            ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXUnresolvedConstructExpr
            | ExprKind::CXXScalarValueInitExpr
            | ExprKind::ParenListExpr
            | ExprKind::CXXParenListInitExpr
            // `(T){a}`.
            | ExprKind::CompoundLiteralExpr => Syntax::Construction,
            ExprKind::InitListExpr => Syntax::BracedList,
            ExprKind::LambdaExpr => Syntax::Lambda,
            ExprKind::CXXNewExpr => Syntax::NewExpression,
            ExprKind::CXXDeleteExpr => Syntax::DeleteExpression,
            ExprKind::CXXThisExpr => Syntax::ThisExpression,
            ExprKind::CXXThrowExpr => Syntax::ThrowExpression,
            ExprKind::UnaryExprOrTypeTraitExpr | ExprKind::SizeOfPackExpr => Syntax::SizeQuery,
            _ => Syntax::OtherExpression,
        }
    }

    /// What a cast that calls a constructor converts: `a` of
    /// `static_cast<T>(a)`, where Kiln has the constructor's call between
    /// the two.
    fn converted(&self, operand: ExprId) -> ExprId {
        let exprs = &self.ast.exprs;
        let Some(e) = self.written_expr(operand) else { return operand };
        if exprs.get(e).kind() != ExprKind::CXXConstructExpr || exprs.end_loc(e).is_some() {
            return e;
        }
        let args = self.ast.lists.iter::<ExprId>(exprs.construct_args(e));
        let mut args = args.filter(|&a| exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr);
        match (args.next(), args.next()) {
            (Some(a), None) => a,
            _ => e,
        }
    }

    /// The arguments of `T(...)` or `T{...}` when Kiln keeps them in a
    /// node of its own below the cast (`operand`).
    fn functional_cast_arguments(&self, operand: ExprId) -> Option<Vec<ExprId>> {
        let ast = self.ast;
        let exprs = &ast.exprs;
        let lists = &ast.lists;
        let mut e = operand;
        while let ExprKind::ImplicitCastExpr
        | ExprKind::MaterializeTemporaryExpr
        | ExprKind::CXXBindTemporaryExpr
        | ExprKind::ConstantExpr
        | ExprKind::ExprWithCleanups
        | ExprKind::CXXStdInitializerListExpr = exprs.get(e).kind()
        {
            e = exprs.first_child(e, lists)?;
        }
        match exprs.get(e).kind() {
            ExprKind::CXXConstructExpr if exprs.end_loc(e).is_none() => {
                Some(lists.iter::<ExprId>(exprs.construct_args(e)).collect())
            }
            ExprKind::InitListExpr => {
                let list = exprs.syntactic_list(e).unwrap_or(e);
                Some(lists.iter::<ExprId>(exprs.init_list_inits(list)).collect())
            }
            ExprKind::CXXParenListInitExpr | ExprKind::ParenListExpr => {
                Some(exprs.children(e, lists))
            }
            _ => None,
        }
    }

    /// Whether list `e` was written with braces of its own (Kiln's
    /// `WrittenExtents`: a designated member's list and a sub-aggregate's
    /// whose braces were left out have none).
    fn has_written_braces(&self, e: ExprId) -> bool {
        let n = self.ast.exprs.get(e);
        !n.has(ExprFlags::DESIGNATED)
            && n.loc().is_valid()
            && self.ast.exprs.end_loc(e).is_some_and(|r| r.is_valid() && r != n.loc())
    }

    /// The written expression `e` stands for (§6.9 rule 1): `e` without
    /// what Kiln wraps around it, exactly as `arguments_as_written` gives
    /// it, or `None` for an expression that is all Kiln's.
    fn written_expr(&self, mut e: ExprId) -> Option<ExprId> {
        use slip_kiln::kiln::ast::names::OverloadedOperator;
        let ast = self.ast;
        let exprs = &ast.exprs;
        loop {
            e = self.as_written_expr(e);
            let n = exprs.get(e);
            e = match n.kind() {
                ExprKind::CXXDefaultArgExpr
                | ExprKind::CXXDefaultInitExpr
                | ExprKind::ImplicitValueInitExpr
                | ExprKind::NoInitExpr
                | ExprKind::ArrayInitLoopExpr
                | ExprKind::ArrayInitIndexExpr
                | ExprKind::OpaqueValueExpr
                | ExprKind::CXXExpansionSelectExpr
                | ExprKind::CXXInheritedCtorInitExpr => return None,
                ExprKind::CXXThisExpr if exprs.this_is_implicit(e) => return None,
                ExprKind::CoawaitExpr if exprs.coawait_is_implicit(e) => return None,
                // `__begin`, a coroutine's promise.
                ExprKind::DeclRefExpr
                    if ast.decls.var(exprs.decl(e)).is_some()
                        && ast.decls.get(exprs.decl(e)).has(DeclFlags::IMPLICIT) =>
                {
                    return None;
                }
                // A constrained parameter pack's.
                ExprKind::CXXFoldExpr if exprs.end_loc(e) == Some(n.loc()) => return None,
                // Default construction with nothing written.
                ExprKind::CXXConstructExpr
                    if exprs.end_loc(e).is_none()
                        && ast
                            .lists
                            .iter::<ExprId>(exprs.construct_args(e))
                            .all(|a| exprs.get(a).kind() == ExprKind::CXXDefaultArgExpr) =>
                {
                    return None;
                }
                // A call Kiln makes; a user-defined literal is one too, and
                // written.
                ExprKind::CallExpr if exprs.end_loc(e) == Some(n.loc()) => {
                    let callee = self.strip_parens(exprs.callee(e));
                    let literal = exprs.get(callee).kind() == ExprKind::DeclRefExpr
                        && ast.decls.get(exprs.decl(callee)).name().kind()
                            == slip_kiln::kiln::ast::names::DeclNameKind::LiteralOperator;
                    return literal.then_some(e);
                }
                // The object of a call through an explicit object
                // parameter, `p->f(2)`: Kiln's `*p` stands at `p`'s first
                // token, where no written `*` can.
                ExprKind::UnaryOperator
                    if exprs.unary_op(e) == UnaryOp::Deref
                        && n.loc() == ast.begin_loc(exprs.operand(e)) =>
                {
                    exprs.operand(e)
                }
                // `o->m` with a class's `operator->`: the object is `o`.
                ExprKind::CXXOperatorCallExpr
                    if exprs.operator_call_op(e) == OverloadedOperator::Arrow =>
                {
                    ast.lists.at::<ExprId>(exprs.call_args(e), 0)?
                }
                // The unnamed member an anonymous union or class is.
                ExprKind::MemberExpr
                    if self.kind(exprs.decl(e)) == DeclKind::Field
                        && self.identifier_of(exprs.decl(e)).is_empty() =>
                {
                    exprs.operand(e)
                }
                ExprKind::DesignatedInitExpr => exprs.designated_init(e),
                ExprKind::PseudoObjectExpr => exprs.pseudo_syntactic(e, &ast.lists),
                ExprKind::SubstNonTypeTemplateParmExpr => exprs.subst_replacement(e),
                _ => return Some(e),
            };
        }
    }
}

/// The syntax of the use of overloaded operator `op` with `written`
/// operands.
fn operator_syntax(op: slip_kiln::kiln::ast::names::OverloadedOperator, written: usize) -> Syntax {
    use slip_kiln::kiln::ast::names::OverloadedOperator as O;
    match op {
        O::Call => Syntax::Call,
        O::Subscript => Syntax::Subscript,
        O::PlusPlus | O::MinusMinus | O::Tilde | O::Exclaim | O::Coawait => Syntax::Unary,
        O::Amp | O::Star | O::Plus | O::Minus if written <= 1 => Syntax::Unary,
        O::Equal
        | O::PlusEqual
        | O::MinusEqual
        | O::StarEqual
        | O::SlashEqual
        | O::PercentEqual
        | O::CaretEqual
        | O::AmpEqual
        | O::PipeEqual
        | O::LessLessEqual
        | O::GreaterGreaterEqual => Syntax::Assignment,
        _ => Syntax::Binary,
    }
}

/// The subject's answers.
impl<'u> KilnSubject<'u> {
    /// Kiln's written extents of statements, made once.
    fn stmt_extents(&self) -> &Mutex<StmtExtents<'u>> {
        self.stmt_extents.get_or_init(|| {
            Mutex::new(StmtExtents::from_exprs(self.ast, WrittenExtents::new(self.ast)))
        })
    }

    /// The tree, built by the first question that needs it.
    fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| self.build_tree())
    }

    fn build_tree(&self) -> Tree {
        let ast = self.ast;
        let extents = self.stmt_extents().lock().unwrap_or_else(PoisonError::into_inner);
        let mut walk = Walk {
            s: self,
            extents: &extents,
            nodes: Vec::new(),
            clauses: Vec::new(),
            stack: Vec::new(),
            decls: Bits::new(ast.decls.len() + 1),
            stmts: Bits::new(ast.stmts.len() + 1),
            exprs: Bits::new(ast.exprs.len() + 1),
            argument_lists: Bits::new(ast.clause_extents.template_arg_lists().len()),
            elsewhere: HashSet::new(),
            defined_in_alias: HashMap::new(),
            attrs_of_decl: HashMap::new(),
            attrs_of_stmt: HashMap::new(),
            attrs_of_base: HashMap::new(),
            census: TreeCensus::default(),
        };
        for (i, spec) in ast.clause_extents.attr_specifiers().iter().enumerate() {
            let i = i as u32;
            match spec.target {
                AttrTarget::Decl(d) => walk.attrs_of_decl.entry(d).or_default().push(i),
                AttrTarget::Stmt(s) => walk.attrs_of_stmt.entry(s).or_default().push(i),
                AttrTarget::Base(d, n) => walk.attrs_of_base.entry((d, n)).or_default().push(i),
                // Not on a node (§6.9 rule 9).
                AttrTarget::Unknown | AttrTarget::Type(_) | AttrTarget::DeclaratorPart { .. } => {}
            }
        }
        walk.run();
        let Walk { mut nodes, clauses, census, .. } = walk;
        for i in (0..nodes.len()).rev() {
            let Node { parent, end, .. } = nodes[i];
            if let Some(p) = nodes.get_mut(parent as usize) {
                p.end = p.end.max(end);
            }
        }
        self.mark_groups(&mut nodes);
        nodes.shrink_to_fit();

        let mut index: Vec<(u8, u32, u32)> =
            nodes.iter().zip(0u32..).map(|(n, i)| (n.tag, n.number, i)).collect();
        index.sort_unstable();
        let mut starts = vec![0u32; Syntax::ALL.len() + 1];
        for n in &nodes {
            starts[usize::from(n.syntax.number()) + 1] += 1;
        }
        for s in 1..starts.len() {
            starts[s] += starts[s - 1];
        }
        let mut next = starts.clone();
        let mut by_syntax = vec![0u32; nodes.len()];
        for (n, i) in nodes.iter().zip(0u32..) {
            let at = &mut next[usize::from(n.syntax.number())];
            by_syntax[*at as usize] = i;
            *at += 1;
        }
        let bytes = nodes.capacity() * size_of::<Node>()
            + clauses.capacity() * size_of::<ClauseId>()
            + index.capacity() * size_of::<(u8, u32, u32)>()
            + (by_syntax.capacity() + starts.capacity()) * size_of::<u32>();
        let census = TreeCensus { nodes: nodes.len(), bytes, ..census };
        Tree { nodes, clauses, index, by_syntax, starts, census }
    }

    /// Marks the declarations that share their tokens with the sibling
    /// before or after them: the members of `int a, *b;`, a class defined
    /// in the specifiers of `struct S {} s;` and `s`.
    fn mark_groups(&self, nodes: &mut [Node]) {
        // By parent: the last declaration seen among its children.
        let mut last: HashMap<u32, (usize, Span)> = HashMap::new();
        for i in 0..nodes.len() {
            let Value::Declaration(Declaration(n)) = nodes[i].value() else { continue };
            // A class an alias-declaration defines.
            let parent = nodes.get(nodes[i].parent as usize).map(|p| p.syntax);
            if nodes[i].part == Part::Inner && parent == Some(Syntax::AliasDeclaration) {
                nodes[i].flags |= GROUPED;
            }
            let Some(full) = self.decl(n).and_then(|d| self.ast.decl_extent(d)).map(|x| x.full)
            else {
                continue;
            };
            if let Some((before, _)) =
                last.insert(nodes[i].parent, (i, full)).filter(|&(_, f)| f == full)
            {
                nodes[before].flags |= GROUPED;
                nodes[i].flags |= GROUPED;
            }
        }
    }

    /// Whether `v` is a node of the tree, when the tree was built: a value
    /// only the tree gives cannot be asked about before.
    pub(super) fn is_node(&self, v: Value) -> bool {
        self.tree.get().is_some_and(|t| t.find(v).is_some())
    }

    pub(super) fn node_syntax(&self, v: Value) -> Syntax {
        self.tree().node(v).map_or(Syntax::None, |n| n.syntax)
    }

    pub(super) fn node_part(&self, v: Value) -> Part {
        self.tree().node(v).map_or(Part::None, |n| n.part)
    }

    pub(super) fn node_parent(&self, v: Value) -> Option<Value> {
        let tree = self.tree();
        if let Value::Reference(r) = v {
            return self.node_of_reference(r).map(|i| tree.nodes[i as usize].value());
        }
        let parent = tree.node(v)?.parent;
        tree.nodes.get(parent as usize).map(Node::value)
    }

    pub(super) fn node_children(&self, v: Value, part: Option<Part>) -> Vec<Value> {
        let tree = self.tree();
        let Some(at) = tree.find(v) else { return Vec::new() };
        tree.children(at)
            .map(|i| &tree.nodes[i as usize])
            .filter(|n| part.is_none_or(|p| n.part == p))
            .map(Node::value)
            .collect()
    }

    pub(super) fn node_child(&self, v: Value, part: Part) -> Option<Value> {
        let tree = self.tree();
        let at = tree.find(v)?;
        tree.children(at).map(|i| &tree.nodes[i as usize]).find(|n| n.part == part).map(Node::value)
    }

    pub(super) fn nodes_of(&self, syntax: Syntax, within: Option<Value>) -> Vec<Value> {
        let tree = self.tree();
        let s = usize::from(syntax.number());
        let all = &tree.by_syntax[tree.starts[s] as usize..tree.starts[s + 1] as usize];
        let run = match within {
            None => all,
            Some(v) => {
                let Some(at) = tree.find(v) else { return Vec::new() };
                let end = tree.nodes[at as usize].end;
                &all[all.partition_point(|&i| i < at)..all.partition_point(|&i| i < end)]
            }
        };
        run.iter().map(|&i| tree.nodes[i as usize].value()).collect()
    }

    /// The first node whose name reference `r` is.
    fn node_of_reference(&self, r: Reference) -> Option<u32> {
        let nodes = self.reference_nodes.get_or_init(|| {
            let mut map: HashMap<u32, u32> = HashMap::new();
            for (n, i) in self.tree().nodes.iter().zip(0u32..) {
                let Value::Expression(Expression(e)) = n.value() else { continue };
                let entry = self.expr(e).filter(|&e| {
                    matches!(
                        self.ast.exprs.get(e).kind(),
                        ExprKind::DeclRefExpr | ExprKind::MemberExpr
                    )
                });
                if let Some(entry) = entry.and_then(|e| self.reference_index(e)) {
                    map.entry(entry).or_insert(i);
                }
            }
            map
        });
        self.reference_entries(r).iter().filter_map(|j| nodes.get(j)).min().copied()
    }

    // ---- extents ----------------------------------------------------------

    /// §6.9 rule 6: the extent of a declaration, a statement or a clause,
    /// or of an expression the tree holds.
    pub(super) fn node_extent(&self, v: Value) -> Option<Range> {
        let node = *self.tree().node(v)?;
        self.extent_of_node(&node).map(|(r, _)| r)
    }

    /// Whether expression `n` is a node whose record holds more than it.
    pub(super) fn node_without_extent(&self, n: u32) -> bool {
        self.tree
            .get()
            .and_then(|t| t.node(Value::Expression(Expression(n))))
            .is_some_and(|n| n.flags & NO_EXTENT != 0)
    }

    fn extent_of_node(&self, node: &Node) -> Option<(Range, Tier)> {
        if node.flags & NO_EXTENT != 0 {
            return None;
        }
        match node.value() {
            Value::Expression(Expression(n)) => self.expr_range_tier(self.expr(n)?).ok(),
            Value::Declaration(Declaration(n)) => {
                let x = self.ast.decl_extent(self.decl(n)?)?;
                let span = match node.flags {
                    f if f & INNER_CLASS != 0 => Span::new(x.own.lo, x.full.hi),
                    f if f & GROUPED != 0 => x.own,
                    _ => x.full,
                };
                (span.lo.is_valid() && span.hi.is_valid())
                    .then(|| ranges::file_range_of_span_in(&self.tokens, span))
                    .flatten()
                    .and_then(|r| self.node_range(r))
            }
            Value::Statement(_) | Value::Clause(_) => {
                let (first, last) = self.node_tokens(node.value())?;
                ranges::file_range_of_tokens(&self.tokens, first, last)
                    .and_then(|r| self.node_range(r))
            }
            Value::Entity(_) | Value::Reference(_) => None,
        }
    }

    /// A file range as a range of the subject, at tier 0 or 1.
    fn node_range(&self, r: FileRange) -> Option<(Range, Tier)> {
        if r.tier == Tier::MacroBody {
            return None;
        }
        self.subject_range(r.file, r.lo, r.hi).map(|x| (x, r.tier))
    }

    /// The first and the last token of a statement or a clause, as Kiln
    /// records them.
    fn node_tokens(&self, v: Value) -> Option<(Loc, Loc)> {
        let clauses = &self.ast.clause_extents;
        match v {
            Value::Statement(Statement(n)) => {
                let s = StmtId::try_new(n)?;
                self.stmt_extents().lock().unwrap_or_else(PoisonError::into_inner).get(s)
            }
            Value::Clause(Clause(n)) => match *self.tree().clauses.get(n as usize)? {
                ClauseId::MemInit(d, i) => {
                    let x = clauses.raw_mem_inits(d)?.items.get(i as usize)?;
                    Some((x.first, x.last))
                }
                ClauseId::Base(d, i) => {
                    let x = clauses.raw_bases(d)?.items.get(i as usize)?;
                    Some((x.first, x.last))
                }
                ClauseId::Capture(l, i) => {
                    let x = clauses.lambda_captures(l)?.items.get(i as usize)?;
                    Some((x.first, x.last))
                }
                ClauseId::TemplateArgument(l, i) => {
                    let x = clauses.template_arg_lists().get(l as usize)?.items.get(i as usize)?;
                    Some((x.first, x.last))
                }
                ClauseId::Attribute(s, i) => {
                    let x = clauses.attr_specifiers().get(s as usize)?.items.get(i as usize)?;
                    Some((x.first, x.last))
                }
            },
            _ => None,
        }
    }

    /// §5.4: the tiers of `r` when it is the extent of a node, or the name
    /// range of a declaration only the tree gives; once the tree was built.
    pub(super) fn node_tiers(&self, r: Range) -> Option<[bool; 2]> {
        let tree = self.tree.get()?;
        self.node_tiers
            .get_or_init(|| {
                let mut map: HashMap<Range, [bool; 2]> = HashMap::new();
                for node in &tree.nodes {
                    if let Some((r, t)) = self.extent_of_node(node) {
                        map.entry(r).or_default()[t as usize] = true;
                    }
                    if let Value::Declaration(Declaration(n)) = node.value()
                        && let Some((r, t)) =
                            self.decl(n).and_then(|d| self.declaration_name(self.as_written(d)))
                    {
                        map.entry(r).or_default()[t as usize] = true;
                    }
                }
                map
            })
            .get(&r)
            .copied()
    }

    // ---- places and names --------------------------------------------------

    /// §7.4 rule 3 of a statement or a clause: its extent, or the macro
    /// invocation its first token came from.
    pub(super) fn node_place(&self, v: Value) -> PlaceOf {
        if let Some(r) = self.node_extent(v) {
            return PlaceOf::Own(r);
        }
        match self.node_tokens(v).and_then(|(first, _)| self.invocation(first)) {
            Some(r) => PlaceOf::Nearest(r),
            None => PlaceOf::Unnamed,
        }
    }

    /// A message's name for a statement or a clause.
    pub(super) fn node_display(&self, v: Value) -> String {
        match self.node_tokens(v) {
            Some((at, _)) => {
                format!("{} at {}", v.sort_name(), self.describe_loc(self.sm.expansion_loc(at)))
            }
            None => v.sort_name().to_owned(),
        }
    }

    /// The entity declaration `d` declares, if it declares one (§6.4
    /// rule 4).
    pub(super) fn declared_entity(&self, d: DeclId) -> Option<DeclId> {
        value_kind(self.kind(d)).then(|| self.entity(d)).filter(|&e| self.is_entity(e))
    }

    // ---- counts -------------------------------------------------------------

    pub(super) fn trees(&self) -> u64 {
        u64::from(self.tree.get().is_some())
    }

    /// What the tree holds. For tests and measurements; builds the tree.
    pub fn tree_census(&self) -> TreeCensus {
        self.tree().census
    }
}
