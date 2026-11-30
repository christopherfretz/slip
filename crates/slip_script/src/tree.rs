//! Written-tree enumerations and the normative `syntax × part` table
//! (`spec/api.md` §6.9, `docs/wp/WP-181.md`).
//!
//! Every discriminant here matches `resource/include/slip/meta.h`
//! (`enum class syntax`, `enum class part`, `enum class op`); `tests/wire.rs`
//! checks that the header and this module agree.

/// The syntactic kind of a written-tree node (`slip::syntax`, `spec/api.md` §6.9).
///
/// Open: later packages implement the statement, clause and written-type
/// enumerators already declared here (returning no nodes until then).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Syntax {
    None = 0,
    // Expressions (1..=20)
    Name = 1,
    MemberAccess = 2,
    Call = 3,
    Construction = 4,
    Literal = 5,
    Unary = 6,
    Binary = 7,
    Assignment = 8,
    Conditional = 9,
    Cast = 10,
    Subscript = 11,
    Lambda = 12,
    Parenthesized = 13,
    BracedList = 14,
    NewExpression = 15,
    DeleteExpression = 16,
    ThisExpression = 17,
    ThrowExpression = 18,
    SizeQuery = 19,
    OtherExpression = 20,
    // Statements (21..=39; API-T2)
    Compound = 21,
    IfStatement = 22,
    SwitchStatement = 23,
    CaseLabel = 24,
    WhileStatement = 25,
    DoStatement = 26,
    ForStatement = 27,
    RangeForStatement = 28,
    ReturnStatement = 29,
    BreakStatement = 30,
    ContinueStatement = 31,
    GotoStatement = 32,
    Label = 33,
    ExpressionStatement = 34,
    DeclarationStatement = 35,
    TryBlock = 36,
    Handler = 37,
    NullStatement = 38,
    OtherStatement = 39,
    // Declarations (40..=53)
    NamespaceDefinition = 40,
    FunctionDeclaration = 41,
    VariableDeclaration = 42,
    MemberDeclaration = 43,
    ClassDefinition = 44,
    EnumDefinition = 45,
    AliasDeclaration = 46,
    UsingDeclaration = 47,
    UsingDirective = 48,
    NamespaceAlias = 49,
    TemplateDeclaration = 50,
    ParameterDeclaration = 51,
    Enumerator = 52,
    OtherDeclaration = 53,
    // Clauses (54..=58; API-T3)
    MemberInitializer = 54,
    BaseSpecifier = 55,
    Capture = 56,
    TemplateArgument = 57,
    Attribute = 58,
    // Written types and declarators (59..=65; API-T4)
    TypeSpecifier = 59,
    TypeId = 60,
    PointerDeclarator = 61,
    ReferenceDeclarator = 62,
    ArrayDeclarator = 63,
    FunctionDeclarator = 64,
    NameDeclarator = 65,
}

impl Syntax {
    /// Total number of declared `Syntax` enumerators (including `None`).
    pub const COUNT: usize = 66;

    /// Every enumerator in discriminant order.
    pub const ALL: [Syntax; Self::COUNT] = [
        Syntax::None,
        Syntax::Name,
        Syntax::MemberAccess,
        Syntax::Call,
        Syntax::Construction,
        Syntax::Literal,
        Syntax::Unary,
        Syntax::Binary,
        Syntax::Assignment,
        Syntax::Conditional,
        Syntax::Cast,
        Syntax::Subscript,
        Syntax::Lambda,
        Syntax::Parenthesized,
        Syntax::BracedList,
        Syntax::NewExpression,
        Syntax::DeleteExpression,
        Syntax::ThisExpression,
        Syntax::ThrowExpression,
        Syntax::SizeQuery,
        Syntax::OtherExpression,
        Syntax::Compound,
        Syntax::IfStatement,
        Syntax::SwitchStatement,
        Syntax::CaseLabel,
        Syntax::WhileStatement,
        Syntax::DoStatement,
        Syntax::ForStatement,
        Syntax::RangeForStatement,
        Syntax::ReturnStatement,
        Syntax::BreakStatement,
        Syntax::ContinueStatement,
        Syntax::GotoStatement,
        Syntax::Label,
        Syntax::ExpressionStatement,
        Syntax::DeclarationStatement,
        Syntax::TryBlock,
        Syntax::Handler,
        Syntax::NullStatement,
        Syntax::OtherStatement,
        Syntax::NamespaceDefinition,
        Syntax::FunctionDeclaration,
        Syntax::VariableDeclaration,
        Syntax::MemberDeclaration,
        Syntax::ClassDefinition,
        Syntax::EnumDefinition,
        Syntax::AliasDeclaration,
        Syntax::UsingDeclaration,
        Syntax::UsingDirective,
        Syntax::NamespaceAlias,
        Syntax::TemplateDeclaration,
        Syntax::ParameterDeclaration,
        Syntax::Enumerator,
        Syntax::OtherDeclaration,
        Syntax::MemberInitializer,
        Syntax::BaseSpecifier,
        Syntax::Capture,
        Syntax::TemplateArgument,
        Syntax::Attribute,
        Syntax::TypeSpecifier,
        Syntax::TypeId,
        Syntax::PointerDeclarator,
        Syntax::ReferenceDeclarator,
        Syntax::ArrayDeclarator,
        Syntax::FunctionDeclarator,
        Syntax::NameDeclarator,
    ];

    /// Decodes a wire integer; `None` for any unknown value.
    pub const fn from_u64(v: u64) -> Option<Syntax> {
        if v < Self::COUNT as u64 { Some(Self::ALL[v as usize]) } else { None }
    }

    /// Decodes a stored `u8`.
    pub const fn from_u8(v: u8) -> Option<Syntax> {
        Self::from_u64(v as u64)
    }

    /// Bitmask of singular parts (`child_of`) that this syntax has.
    pub const fn singular_parts(self) -> u64 {
        use Part as P;
        const fn m(p: P) -> u64 {
            1u64 << (p as u8)
        }
        match self {
            Syntax::Name => m(P::Name),
            Syntax::MemberAccess => m(P::Object) | m(P::Name),
            Syntax::Call => m(P::Callee) | m(P::Object),
            Syntax::Unary
            | Syntax::Cast
            | Syntax::Parenthesized
            | Syntax::DeleteExpression
            | Syntax::ThrowExpression
            | Syntax::SizeQuery => m(P::Operand),
            Syntax::Binary | Syntax::Assignment => m(P::Left) | m(P::Right),
            Syntax::Conditional => m(P::Condition) | m(P::ThenBranch) | m(P::ElseBranch),
            Syntax::Subscript => m(P::Object),
            Syntax::Lambda | Syntax::FunctionDeclaration => m(P::Body),
            Syntax::NewExpression | Syntax::OtherExpression => m(P::Operand) | m(P::Initializer),
            Syntax::VariableDeclaration
            | Syntax::MemberDeclaration
            | Syntax::ParameterDeclaration
            | Syntax::Enumerator => m(P::Initializer),
            Syntax::AliasDeclaration => m(P::Type),
            Syntax::TemplateDeclaration => m(P::Pattern) | m(P::Initializer),
            Syntax::OtherDeclaration => m(P::Condition) | m(P::Operand),
            _ => 0,
        }
    }

    /// Bitmask of list parts (`children_of(node, part)`) that this syntax has.
    pub const fn list_parts(self) -> u64 {
        use Part as P;
        const fn m(p: P) -> u64 {
            1u64 << (p as u8)
        }
        match self {
            Syntax::Name | Syntax::MemberAccess => m(P::Specifiers) | m(P::TemplateArguments),
            Syntax::Call | Syntax::Subscript | Syntax::BracedList => m(P::Arguments),
            Syntax::Construction | Syntax::NewExpression | Syntax::SizeQuery => {
                m(P::Arguments) | m(P::Specifiers)
            }
            Syntax::Cast
            | Syntax::AliasDeclaration
            | Syntax::UsingDeclaration
            | Syntax::UsingDirective
            | Syntax::NamespaceAlias => m(P::Specifiers),
            Syntax::VariableDeclaration
            | Syntax::MemberDeclaration
            | Syntax::ParameterDeclaration => m(P::Specifiers) | m(P::TemplateParameters),
            Syntax::Lambda => {
                m(P::Captures)
                    | m(P::Parameters)
                    | m(P::Statements)
                    | m(P::Specifiers)
                    | m(P::TemplateParameters)
            }
            Syntax::OtherExpression => {
                m(P::Arguments)
                    | m(P::Parameters)
                    | m(P::Statements)
                    | m(P::Specifiers)
                    | m(P::TemplateArguments)
            }
            Syntax::NamespaceDefinition => m(P::Members) | m(P::Specifiers),
            Syntax::FunctionDeclaration => {
                m(P::Parameters)
                    | m(P::MemberInitializers)
                    | m(P::Statements)
                    | m(P::Specifiers)
                    | m(P::TemplateParameters)
            }
            Syntax::ClassDefinition => {
                m(P::Bases) | m(P::Members) | m(P::Specifiers) | m(P::TemplateParameters)
            }
            Syntax::EnumDefinition => {
                m(P::Enumerators) | m(P::Specifiers) | m(P::TemplateParameters)
            }
            Syntax::TemplateDeclaration => {
                m(P::TemplateParameters) | m(P::Bases) | m(P::Members) | m(P::Specifiers)
            }
            Syntax::OtherDeclaration => {
                m(P::Members) | m(P::Parameters) | m(P::Specifiers) | m(P::TemplateParameters)
            }
            _ => 0,
        }
    }

    /// Whether `part` is a singular part of this syntax.
    pub const fn has_singular_part(self, part: Part) -> bool {
        (self.singular_parts() & (1u64 << (part as u8))) != 0
    }

    /// Whether `part` is a list part of this syntax.
    pub const fn has_list_part(self, part: Part) -> bool {
        (self.list_parts() & (1u64 << (part as u8))) != 0
    }
}

/// Which slot of its parent a node fills (`slip::part`, `spec/api.md` §6.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Part {
    None = 0,
    // Singular (one-node) parts (1..=17, 32)
    Condition = 1,
    ThenBranch = 2,
    ElseBranch = 3,
    Body = 4,
    Init = 5,
    Increment = 6,
    Callee = 7,
    Object = 8,
    Left = 9,
    Right = 10,
    Operand = 11,
    Initializer = 12,
    Target = 13,
    Name = 14,
    Type = 15,
    Inner = 16,
    ReturnType = 17,
    // List parts (18..=31)
    Arguments = 18,
    Parameters = 19,
    Statements = 20,
    Members = 21,
    Bases = 22,
    MemberInitializers = 23,
    Enumerators = 24,
    Captures = 25,
    TemplateArguments = 26,
    TemplateParameters = 27,
    Declarators = 28,
    Specifiers = 29,
    Qualifiers = 30,
    Attributes = 31,
    // Singular part added for template pattern wrapper (SF3).
    Pattern = 32,
}

impl Part {
    /// Total number of declared `Part` enumerators (including `None`).
    pub const COUNT: usize = 33;

    /// Every enumerator in discriminant order.
    pub const ALL: [Part; Self::COUNT] = [
        Part::None,
        Part::Condition,
        Part::ThenBranch,
        Part::ElseBranch,
        Part::Body,
        Part::Init,
        Part::Increment,
        Part::Callee,
        Part::Object,
        Part::Left,
        Part::Right,
        Part::Operand,
        Part::Initializer,
        Part::Target,
        Part::Name,
        Part::Type,
        Part::Inner,
        Part::ReturnType,
        Part::Arguments,
        Part::Parameters,
        Part::Statements,
        Part::Members,
        Part::Bases,
        Part::MemberInitializers,
        Part::Enumerators,
        Part::Captures,
        Part::TemplateArguments,
        Part::TemplateParameters,
        Part::Declarators,
        Part::Specifiers,
        Part::Qualifiers,
        Part::Attributes,
        Part::Pattern,
    ];

    /// Decodes a wire integer; `None` for any unknown value.
    pub const fn from_u64(v: u64) -> Option<Part> {
        if v < Self::COUNT as u64 { Some(Self::ALL[v as usize]) } else { None }
    }

    /// Decodes a stored `u8`.
    pub const fn from_u8(v: u8) -> Option<Part> {
        Self::from_u64(v as u64)
    }

    /// Whether this part is a list part (18..=31).
    pub const fn is_list(self) -> bool {
        let v = self as u8;
        v >= (Part::Arguments as u8) && v <= (Part::Attributes as u8)
    }
}

/// The operator written on an operator expression (`slip::op`, `spec/api.md` §6.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Op {
    None = 0,
    LogicalNot = 1,
    LogicalAnd = 2,
    LogicalOr = 3,
    Equal = 4,
    NotEqual = 5,
    AddressOf = 6,
    Dereference = 7,
    Comma = 8,
    Assign = 9,
    Other = 10,
}

impl Op {
    /// Total number of declared `Op` enumerators (including `None`).
    pub const COUNT: usize = 11;

    /// Every enumerator in discriminant order.
    pub const ALL: [Op; Self::COUNT] = [
        Op::None,
        Op::LogicalNot,
        Op::LogicalAnd,
        Op::LogicalOr,
        Op::Equal,
        Op::NotEqual,
        Op::AddressOf,
        Op::Dereference,
        Op::Comma,
        Op::Assign,
        Op::Other,
    ];

    /// Decodes a wire integer; `None` for any unknown value.
    pub const fn from_u64(v: u64) -> Option<Op> {
        if v < Self::COUNT as u64 { Some(Self::ALL[v as usize]) } else { None }
    }

    /// Decodes a stored `u8`.
    pub const fn from_u8(v: u8) -> Option<Op> {
        Self::from_u64(v as u64)
    }
}
