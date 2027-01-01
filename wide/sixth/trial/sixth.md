## 1. Images by first error

| First error | Fifth pass | This pass |
|---|---|---|
| `expected namespace name` | 624 | 0 |
| at `ASTMatchersMacros.h` | 116 | 0 |
| another that says `'clang'` is gone | 1 | 0 |
| ambiguous | 1 | 0 |
| any other | 0 | 33 |
| images not parsed | 742 | 33 |

## 2. Every stored error, by its text without the names

| Errors | Images | Form | One text |
|---|---|---|---|
| 8813 | 23 | use of undeclared identifier '…' | use of undeclared identifier 'cast' |
| 3577 | 18 | unknown type name '…' | unknown type name 'OMPAcqRelClause' |
| 560 | 2 | expected '…' | expected ')' |
| 411 | 1 | out-of-line definition of '…' does not match any declaration in '…' | out-of-line definition of 'TransformAddrLabelExpr' does not match any declaration in 'llvm::TreeTransform<Derived>' |
| 402 | 33 | invalid operands to binary expression ('…' and '…') | invalid operands to binary expression ('const SourceLocation' and 'const SourceLocation') |
| 194 | 2 | parameter declarator cannot be qualified | parameter declarator cannot be qualified |
| 25 | 11 | type '…' does not provide a call operator | type 'std::less<clang::SourceLocation>' does not provide a call operator |
| 11 | 11 | static assertion failed due to requirement '…': comparison object must be invocable with two arguments of key type | static assertion failed due to requirement 'std::__is_invocable<std::less<clang::SourceLocation> &, const clang::SourceLocation &, const clang::SourceLocation &>{{}}.operator bool()': comparison objec |
| 10 | 10 | expected unqualified-id | expected unqualified-id |
| 7 | 4 | indirection requires pointer operand ('…' invalid) | indirection requires pointer operand ('clang::Stmt::CastIterator<clang::Expr, const clang::Expr *const, const clang::Stmt *const>' invalid) |
| 7 | 2 | no matching member function for call to '…' | no matching member function for call to 'getAs' |
| 3 | 1 | '…' (aka '…') is not a class, namespace, or enumeration | 'Base' (aka 'int') is not a class, namespace, or enumeration |
| 2 | 1 | no member named '…' in '…' | no member named 'TransformType' in 'ExtractTypeForDeductionGuide' |
| 2 | 2 | no type named '…' in namespace '…' | no type named 'Requirement' in namespace 'clang::concepts' |
| 1 | 1 | constructor initializer '…' (aka '…') does not name a class | constructor initializer 'Base' (aka 'int') does not name a class |
| 1 | 1 | no template named '…' | no template named 'TreeTransform' |

## 3. Fields of the summary

- `stay_roots_total`: `626`
- `stay_followers_total`: `484`
- `stay_roots`: `[{"name": "clang::APValue", "rule": "S2", "arm": "member[virtual=0,used=15,incomplete=0]", "followers": 417}, {"name": "clang::ASTContext", "rule": "S2", "arm": "member[virtual=0,used=75,incomplete=0]", "followers": 417}, {"name": "clang::ASTTemplateArgumentListInfo", "rule": "S2", "arm": "member[virtual=0,used=1,incomplete=0]", "followers": 417}, {"name": "clang::ArrayType_clang", "rule": "S2", "arm": "member[virtual=0,used=1,incomplete=0]", "followers": 417}, {"name": "clang::AsmStmt", "rule": "S2", "arm": "member[virtual=0,used=1,incomplete=0]", "followers": 417}, {"name": "clang::AttributedType", "rule": "S2", "arm": "member[virtual=0,used=3,incomplete=0]", "followers": 417}, {"name": "clang::BaseUsingDecl", "rule": "S2", "arm": "member[virtual=1,used=0,incomplete=0]", "followers": 417}, {"name": "clang::BinaryOperator_clang", "rule": "S2", "arm": "member[virtual=0,used=4,incomplete=0]", "followers": 417}, {"name": "clang::BindingDecl", "rule": "S2", "arm": "member[virtual=1,used=0,incomplete=0]", "followers": 417}, {"name": "clang::BlockDecl", "rule": "S2", "arm": "member[virtual=1,used=1,incomplete=0]", "followers": 417}, {"name": "clang::BuiltinType", "rule": "S2", "arm": "member[virtual=0,used=1,incomplete=0]", "followers": 417}, {"name": "clang::CXXBasePaths", "rule": "S2", "arm": "member[virtual=0,used=1,incomplete=0]", "followers": 417}, {"name": "clang::CXXConstructExpr", "rule": "S2", "arm": "member[virtual=0,used=2,incomplete=0]", "followers": 417}, {"name": "cl`
- `released_by_digest`: `{"readers": 0, "rows": 0}`
- `digest_table`: `{"accepted": {"equal": 0, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 1, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 0, "equal_in_core": 0, "different": 0, "unknown": 33}}`
- `digest_unknown_reasons`: `[{"reason": "image: UnitHasErrors", "rows": 0, "readers": 33}]`

## 4. Units whose digest is different

rows: 0

## 5. Refutations by reason: readers, and those whose image parses

| Reason | Rows | Readers | Of them, the image parses |
|---|---|---|---|
| diagnostic | 14026 | 33 | 0 |

## 6. The list

| Items | Roots | Readers of the roots, most | Class | Kind | Label |
|---|---|---|---|---|---|
| 1051 | 0 | 0 | spelling | `sema_undeclared_var_use` | gap |
| 825 | 0 | 0 | spelling | `sema_unknown_typename` | gap |
| 411 | 0 | 0 | spelling | `sema_member_def_no_match` | gap |
| 338 | 338 | 10 | spelling | `place_read_two_ways` | gap |
| 231 | 231 | 0 | stay | `stay_spreads` | gap |
| 22 | 1 | 33 | spelling | `sema_invalid_operands` | gap |
| 5 | 0 | 0 | spelling | `sema_no_call_operator` | gap |
| 4 | 4 | 0 | spelling | `opening_not_written` | gap |
| 4 | 0 | 0 | spelling | `sema_ovl_no_viable_member_function_in_call` | gap |
| 3 | 0 | 0 | spelling | `sema_indirection_requires_pointer` | gap |
| 3 | 0 | 0 | spelling | `sema_expected_class_or_namespace` | gap |
| 2 | 0 | 0 | spelling | `parse_expected` | gap |
| 2 | 0 | 0 | spelling | `sema_no_member` | gap |
| 1 | 0 | 0 | spelling | `sema_static_assert_requirement_failed_msg` | gap |
| 1 | 0 | 0 | spelling | `parse_expected_unqualified_id` | gap |
| 1 | 0 | 0 | spelling | `sema_qualified_param_declarator` | gap |
| 1 | 0 | 0 | spelling | `sema_typename_nested_not_found` | gap |
| 1 | 0 | 0 | spelling | `sema_no_template_named` | gap |
| 1 | 0 | 0 | spelling | `sema_init_not_class` | gap |
