//! What a node of the written tree is ([`Syntax`]) and which part of its
//! parent it is ([`Part`]): `slip::syntax` and `slip::part` of
//! `<slip/meta.h>` (`spec/api.md` §6.9).
//!
//! Both are open: a later version adds values at the end and never gives a
//! number a different meaning. A number a transform sends that has no name
//! here ([`Syntax::from_number`], [`Part::from_number`]) is a syntax no
//! node has and a part no node is, not an error. `tests/header.rs` checks
//! that the header's enumerations hold these names with these numbers.

macro_rules! open_enum {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $number:literal, $text:literal;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        #[non_exhaustive]
        pub enum $name { $($variant = $number,)* }

        impl $name {
            /// Every value, ascending by number (`ALL[n]` has number `n`).
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            /// The number the header gives the value.
            pub fn number(self) -> u8 {
                self as u8
            }

            /// The header's name of the value.
            pub fn name(self) -> &'static str {
                match self { $($name::$variant => $text,)* }
            }

            /// The value numbered `n`; `None` for a number this version
            /// gives no name.
            pub fn from_number(n: u64) -> Option<$name> {
                usize::try_from(n).ok().and_then(|n| $name::ALL.get(n)).copied()
            }
        }
    };
}

open_enum! {
    /// `slip::syntax`.
    Syntax {
        None = 0, "none";
        Name = 1, "name";
        MemberAccess = 2, "member_access";
        Call = 3, "call";
        Construction = 4, "construction";
        Literal = 5, "literal";
        Unary = 6, "unary";
        Binary = 7, "binary";
        Assignment = 8, "assignment";
        Conditional = 9, "conditional";
        Cast = 10, "cast";
        Subscript = 11, "subscript";
        Lambda = 12, "lambda";
        Parenthesized = 13, "parenthesized";
        BracedList = 14, "braced_list";
        NewExpression = 15, "new_expression";
        DeleteExpression = 16, "delete_expression";
        ThisExpression = 17, "this_expression";
        ThrowExpression = 18, "throw_expression";
        SizeQuery = 19, "size_query";
        OtherExpression = 20, "other_expression";
        Compound = 21, "compound";
        IfStatement = 22, "if_statement";
        SwitchStatement = 23, "switch_statement";
        CaseLabel = 24, "case_label";
        WhileStatement = 25, "while_statement";
        DoStatement = 26, "do_statement";
        ForStatement = 27, "for_statement";
        RangeForStatement = 28, "range_for_statement";
        ReturnStatement = 29, "return_statement";
        BreakStatement = 30, "break_statement";
        ContinueStatement = 31, "continue_statement";
        GotoStatement = 32, "goto_statement";
        Label = 33, "label";
        ExpressionStatement = 34, "expression_statement";
        DeclarationStatement = 35, "declaration_statement";
        TryBlock = 36, "try_block";
        Handler = 37, "handler";
        NullStatement = 38, "null_statement";
        OtherStatement = 39, "other_statement";
        NamespaceDefinition = 40, "namespace_definition";
        FunctionDeclaration = 41, "function_declaration";
        VariableDeclaration = 42, "variable_declaration";
        MemberDeclaration = 43, "member_declaration";
        ClassDefinition = 44, "class_definition";
        EnumDefinition = 45, "enum_definition";
        AliasDeclaration = 46, "alias_declaration";
        UsingDeclaration = 47, "using_declaration";
        UsingDirective = 48, "using_directive";
        NamespaceAlias = 49, "namespace_alias";
        TemplateDeclaration = 50, "template_declaration";
        ParameterDeclaration = 51, "parameter_declaration";
        Enumerator = 52, "enumerator";
        OtherDeclaration = 53, "other_declaration";
        MemberInitializer = 54, "member_initializer";
        BaseSpecifier = 55, "base_specifier";
        Capture = 56, "capture";
        TemplateArgument = 57, "template_argument";
        Attribute = 58, "attribute";
    }
}

open_enum! {
    /// `slip::part`.
    Part {
        None = 0, "none";
        Condition = 1, "condition";
        ThenBranch = 2, "then_branch";
        ElseBranch = 3, "else_branch";
        Body = 4, "body";
        Init = 5, "init";
        Increment = 6, "increment";
        Callee = 7, "callee";
        Object = 8, "object";
        Left = 9, "left";
        Right = 10, "right";
        Operand = 11, "operand";
        Initializer = 12, "initializer";
        Inner = 13, "inner";
        Variable = 14, "variable";
        Arguments = 15, "arguments";
        Parameters = 16, "parameters";
        Statements = 17, "statements";
        Members = 18, "members";
        Bases = 19, "bases";
        MemberInitializers = 20, "member_initializers";
        Enumerators = 21, "enumerators";
        Captures = 22, "captures";
        TemplateArguments = 23, "template_arguments";
        TemplateParameters = 24, "template_parameters";
        Declarators = 25, "declarators";
        Attributes = 26, "attributes";
        Handlers = 27, "handlers";
    }
}

impl Part {
    /// Whether the part is a list: a node may have any number of children
    /// in it. In every other part it has at most one.
    pub fn is_list(self) -> bool {
        self >= Part::Arguments
    }
}
