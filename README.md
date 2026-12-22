# Owner of a closure in a declaration's head

Each program places the lambda `[] { return k(); }()` in one position of a namespace-scope declaration.
`closure_owner` and `enclosing` are the front end's two answers at pin ec5500e907; `enclosing` was read for the same position with the plain call `k()`.
"Wanted" is the owner expected of `closure_owner`. Compilers: Clang 19 and GCC 14.2, `-std=c++20 -fsyntax-only`.

## Wrong today

| Program | `closure_owner` | `enclosing` | Wanted | Clang | GCC |
|---|---|---|---|---|---|
| [enum-base-plain](programs/enum-base-plain.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-base-scoped](programs/enum-base-scoped.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-base-opaque](programs/enum-base-opaque.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-base-opaque-scoped](programs/enum-base-opaque-scoped.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-base-unnamed](programs/enum-base-unnamed.cpp) | Namespace legacy | Namespace legacy | the enumeration (both records give the namespace) | yes | yes |
| [enum-base-member-out](programs/enum-base-member-out.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-head-aligned](programs/enum-head-aligned.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [class-alignas](programs/class-alignas.cpp) | Namespace legacy | CXXRecord A | CXXRecord A | yes | yes |
| [class-aligned](programs/class-aligned.cpp) | Namespace legacy | CXXRecord A | CXXRecord A | yes | yes |
| [class-declspec-align](programs/class-declspec-align.cpp) | Namespace legacy | CXXRecord A | CXXRecord A | yes | yes |
| [class-alignas-forward](programs/class-alignas-forward.cpp) | Namespace legacy | CXXRecord A | CXXRecord A | yes | yes |
| [class-alignas-union](programs/class-alignas-union.cpp) | Namespace legacy | CXXRecord A | CXXRecord A | yes | yes |
| [class-alignas-explicit-spec](programs/class-alignas-explicit-spec.cpp) | Namespace legacy | CXXRecord A spec | CXXRecord A spec | yes | yes |
| [class-alignas-member-out](programs/class-alignas-member-out.cpp) | Namespace legacy | CXXRecord I | CXXRecord I | yes | yes |
| [class-explicit-spec-arg](programs/class-explicit-spec-arg.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | yes |
| [class-explicit-spec-forward](programs/class-explicit-spec-forward.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | yes |
| [class-member-of-spec-out](programs/class-member-of-spec-out.cpp) | Namespace legacy | CXXRecord I | CXXRecord I | yes | yes |
| [enum-member-of-spec-out](programs/enum-member-of-spec-out.cpp) | Namespace legacy | Enum E | Enum E | yes | no |
| [inst-class](programs/inst-class.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | no |
| [inst-class-extern](programs/inst-class-extern.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | no |
| [inst-class-nested-arg](programs/inst-class-nested-arg.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | no |
| [inst-class-member](programs/inst-class-member.cpp) | Namespace legacy | CXXRecord I | CXXRecord I | yes | no |
| [inst-class-alignas](programs/inst-class-alignas.cpp) | Namespace legacy | CXXRecord Q spec | CXXRecord Q spec | yes | no |
| [inst-function](programs/inst-function.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-function-extern](programs/inst-function-extern.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-function-return](programs/inst-function-return.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-function-trailing-return](programs/inst-function-trailing-return.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-function-member](programs/inst-function-member.cpp) | Namespace legacy | CXXMethod m | CXXMethod m | yes | no |
| [inst-variable](programs/inst-variable.cpp) | Namespace legacy | Var vt spec | Var vt spec | yes | no |
| [inst-variable-extern](programs/inst-variable-extern.cpp) | Namespace legacy | Var vt spec | Var vt spec | yes | no |
| [inst-variable-type](programs/inst-variable-type.cpp) | Namespace legacy | Var vt spec | Var vt spec | yes | no |
| [inst-variable-member](programs/inst-variable-member.cpp) | Namespace legacy | Var m | Var m | yes | no |
| [alias-attribute](programs/alias-attribute.cpp) | Namespace legacy | Namespace legacy | the alias (both records give the namespace) | yes | yes |
| [linkage-block-class-alignas](programs/linkage-block-class-alignas.cpp) | LinkageSpec - | CXXRecord A | CXXRecord A | yes | yes |
| [inst-function-noexcept](programs/inst-function-noexcept.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-function-attribute](programs/inst-function-attribute.cpp) | Namespace legacy | Function ft spec | Function ft spec | yes | no |
| [inst-class-member-template](programs/inst-class-member-template.cpp) | Namespace legacy | CXXRecord R spec | CXXRecord R spec | yes | no |
| [linkage-single-class-alignas](programs/linkage-single-class-alignas.cpp) | LinkageSpec - | CXXRecord A | CXXRecord A | yes | yes |
| [class-member-template-spec-out](programs/class-member-template-spec-out.cpp) | Namespace legacy | CXXRecord R spec | CXXRecord R spec | yes | yes |
| [class-template-member-out](programs/class-template-member-out.cpp) | Namespace legacy | CXXRecord I | CXXRecord I | yes | yes |
| [enum-template-member-out](programs/enum-template-member-out.cpp) | Namespace legacy | Enum E | Enum E | yes | no |
| [enum-scoped-aligned](programs/enum-scoped-aligned.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-opaque-aligned](programs/enum-opaque-aligned.cpp) | Namespace legacy | Enum E | Enum E | yes | yes |
| [enum-explicit-spec-member-base](programs/enum-explicit-spec-member-base.cpp) | Namespace legacy | Enum E | Enum E | yes | no |
| [nested-namespace-class-alignas](programs/nested-namespace-class-alignas.cpp) | Namespace deep | CXXRecord A | CXXRecord A | yes | yes |
| [unnamed-namespace-class-alignas](programs/unnamed-namespace-class-alignas.cpp) | Namespace - | CXXRecord A | CXXRecord A | yes | yes |

## Right today, or no enclosing declaration

| Program | `closure_owner` | `enclosing` | Wanted | Clang | GCC |
|---|---|---|---|---|---|
| [enum-base-with-variable](programs/enum-base-with-variable.cpp) | Var ev | Enum E | as today | yes | yes |
| [enum-tail-aligned](programs/enum-tail-aligned.cpp) | Enum E | Enum E | as today | yes | yes |
| [enumerator-value](programs/enumerator-value.cpp) | Enum E | EnumConstant e | as today | yes | yes |
| [enumerator-attribute](programs/enumerator-attribute.cpp) | Enum E | EnumConstant e | as today | yes | yes |
| [class-aligned-tail](programs/class-aligned-tail.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [class-alignas-with-variable](programs/class-alignas-with-variable.cpp) | Var a | CXXRecord A | as today | yes | yes |
| [class-alignas-unnamed-variable](programs/class-alignas-unnamed-variable.cpp) | Var a | Var a | as today | yes | yes |
| [class-alignas-typedef](programs/class-alignas-typedef.cpp) | Typedef A | Typedef A | as today | yes | yes |
| [class-alignas-template](programs/class-alignas-template.cpp) | CXXRecord A,CXXRecord A spec | CXXRecord A | as today | yes | yes |
| [class-alignas-template-uninst](programs/class-alignas-template-uninst.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [class-alignas-partial-spec](programs/class-alignas-partial-spec.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [class-base](programs/class-base.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [class-base-template](programs/class-base-template.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [class-partial-spec-arg](programs/class-partial-spec-arg.cpp) | CXXRecord Q | CXXRecord Q | as today | yes | yes |
| [class-elaborated-arg](programs/class-elaborated-arg.cpp) | Var p | Var p | as today | yes | yes |
| [member-bit-field](programs/member-bit-field.cpp) | Field v | Field v | as today | yes | yes |
| [member-alignas](programs/member-alignas.cpp) | Field v | Field v | as today | yes | yes |
| [member-type](programs/member-type.cpp) | Field v | Field v | as today | yes | yes |
| [member-array-bound](programs/member-array-bound.cpp) | Field v | Field v | as today | yes | yes |
| [member-static-assert](programs/member-static-assert.cpp) | CXXRecord A | StaticAssert - | as today | yes | yes |
| [member-enum-base](programs/member-enum-base.cpp) | CXXRecord A | Enum E | as today | yes | yes |
| [member-nested-alignas](programs/member-nested-alignas.cpp) | CXXRecord A | CXXRecord B | as today | yes | yes |
| [member-noexcept](programs/member-noexcept.cpp) | CXXMethod m | CXXMethod m | as today | yes | yes |
| [member-explicit](programs/member-explicit.cpp) | CXXConstructor - | CXXConstructor - | as today | yes | yes |
| [member-using](programs/member-using.cpp) | TypeAlias T | TypeAlias T | as today | yes | yes |
| [member-explicit-spec](programs/member-explicit-spec.cpp) | CXXRecord A | CXXRecord Q spec | as today | yes | no |
| [friend-class](programs/friend-class.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [friend-type](programs/friend-type.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [friend-function-parameter](programs/friend-function-parameter.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [friend-function-return](programs/friend-function-return.cpp) | Friend - | Friend - | as today | yes | yes |
| [friend-function-spec](programs/friend-function-spec.cpp) | Friend - | Friend - | as today | yes | yes |
| [friend-function-noexcept](programs/friend-function-noexcept.cpp) | Function ff | Function ff | as today | yes | yes |
| [variable-type](programs/variable-type.cpp) | Var v | Var v | as today | yes | yes |
| [variable-initializer](programs/variable-initializer.cpp) | Var v | Var v | as today | yes | yes |
| [variable-second](programs/variable-second.cpp) | Var v | Var v | as today | yes | yes |
| [variable-array-bound](programs/variable-array-bound.cpp) | Var v | Var v | as today | yes | yes |
| [variable-alignas](programs/variable-alignas.cpp) | Var v | Var v | as today | yes | yes |
| [variable-aligned-tail](programs/variable-aligned-tail.cpp) | Var v | Var v | as today | yes | yes |
| [variable-second-aligned](programs/variable-second-aligned.cpp) | Var v | Var v | as today | yes | yes |
| [variable-explicit-spec-arg](programs/variable-explicit-spec-arg.cpp) | Var vt spec | Var vt spec | as today | yes | yes |
| [variable-partial-spec-arg](programs/variable-partial-spec-arg.cpp) | Var vt | Var vt | as today | yes | yes |
| [variable-member-of-spec-out](programs/variable-member-of-spec-out.cpp) | Var m | Var m | as today | yes | yes |
| [variable-binding](programs/variable-binding.cpp) | Var - | Var - | as today | yes | yes |
| [function-return](programs/function-return.cpp) | Function f | Function f | as today | yes | yes |
| [function-trailing-return](programs/function-trailing-return.cpp) | Function f | Function f | as today | yes | yes |
| [function-trailing-return-definition](programs/function-trailing-return-definition.cpp) | Function f | Function f | as today | yes | yes |
| [function-parameter-type](programs/function-parameter-type.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [function-default-argument](programs/function-default-argument.cpp) | ParmVar v | ParmVar v | as today | yes | yes |
| [function-noexcept](programs/function-noexcept.cpp) | Function f | Function f | as today | yes | yes |
| [function-noexcept-definition](programs/function-noexcept-definition.cpp) | Function f | Function f | as today | yes | yes |
| [function-requires](programs/function-requires.cpp) | Function f | Function f | as today | yes | yes |
| [function-aligned](programs/function-aligned.cpp) | Function f | Function f | as today | yes | yes |
| [function-aligned-tail](programs/function-aligned-tail.cpp) | Function f | Function f | as today | yes | yes |
| [function-enable-if](programs/function-enable-if.cpp) | Function f | Function f | as today | yes | yes |
| [function-parameter-attribute](programs/function-parameter-attribute.cpp) | ParmVar v | ParmVar v | as today | yes | yes |
| [function-explicit-spec-arg](programs/function-explicit-spec-arg.cpp) | Function ft spec | Function ft spec | as today | yes | yes |
| [function-explicit-spec-parameter](programs/function-explicit-spec-parameter.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [function-member-of-spec-out](programs/function-member-of-spec-out.cpp) | CXXMethod m | CXXMethod m | as today | yes | no |
| [function-body](programs/function-body.cpp) | Function f | Function f | as today | yes | yes |
| [function-body-enum-base](programs/function-body-enum-base.cpp) | Function f | Enum E | as today | yes | yes |
| [function-body-alignas](programs/function-body-alignas.cpp) | Function f | CXXRecord L | as today | yes | yes |
| [function-body-block-declaration](programs/function-body-block-declaration.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [function-abbreviated](programs/function-abbreviated.cpp) | ParmVar v | ParmVar v | as today | yes | no |
| [template-default-value](programs/template-default-value.cpp) | NonTypeTemplateParm N | Function f | as today | yes | yes |
| [template-default-type](programs/template-default-type.cpp) | TemplateTypeParm T | Function f | as today | yes | yes |
| [template-default-template](programs/template-default-template.cpp) | TemplateTemplateParm T | Function f | as today | yes | no |
| [template-default-class](programs/template-default-class.cpp) | NonTypeTemplateParm N | CXXRecord A | as today | yes | yes |
| [template-parameter-type](programs/template-parameter-type.cpp) | NonTypeTemplateParm N | Function f | as today | yes | no |
| [template-type-constraint](programs/template-type-constraint.cpp) | TemplateTypeParm T | Function f | as today | yes | no |
| [template-requires-function](programs/template-requires-function.cpp) | Function f | Function f | as today | yes | yes |
| [template-requires-class](programs/template-requires-class.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [template-requires-variable](programs/template-requires-variable.cpp) | Var v | Var v | as today | yes | yes |
| [template-requires-alias](programs/template-requires-alias.cpp) | TypeAlias A | TypeAlias A | as today | yes | yes |
| [template-requires-partial-spec](programs/template-requires-partial-spec.cpp) | CXXRecord A | CXXRecord A | as today | yes | yes |
| [concept](programs/concept.cpp) | Concept C | Concept C | as today | yes | yes |
| [concept-requires-expression](programs/concept-requires-expression.cpp) | Concept C | Concept C | as today | yes | yes |
| [guide-parameter](programs/guide-parameter.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [guide-parameter-own](programs/guide-parameter-own.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [guide-target](programs/guide-target.cpp) | CXXDeductionGuide - | CXXDeductionGuide - | as today | yes | yes |
| [guide-target-nontemplate](programs/guide-target-nontemplate.cpp) | CXXDeductionGuide - | CXXDeductionGuide - | as today | yes | yes |
| [guide-parameter-nontemplate](programs/guide-parameter-nontemplate.cpp) | ParmVar - | ParmVar - | as today | yes | yes |
| [guide-explicit](programs/guide-explicit.cpp) | CXXDeductionGuide - | CXXDeductionGuide - | as today | yes | yes |
| [guide-requires](programs/guide-requires.cpp) | CXXDeductionGuide - | CXXDeductionGuide - | as today | yes | yes |
| [guide-default](programs/guide-default.cpp) | NonTypeTemplateParm N | CXXDeductionGuide - | as today | yes | yes |
| [inst-function-parameter](programs/inst-function-parameter.cpp) | ParmVar - | ParmVar - | as today | yes | no |
| [alias](programs/alias.cpp) | TypeAlias A | TypeAlias A | as today | yes | yes |
| [alias-template](programs/alias-template.cpp) | TypeAlias A | TypeAlias A | as today | yes | yes |
| [alias-type-attribute](programs/alias-type-attribute.cpp) | TypeAlias A | TypeAlias A | as today | yes | yes |
| [typedef](programs/typedef.cpp) | Typedef A | Typedef A | as today | yes | yes |
| [typedef-array](programs/typedef-array.cpp) | Typedef A | Typedef A | as today | yes | yes |
| [typedef-attribute](programs/typedef-attribute.cpp) | Typedef A | Typedef A | as today | yes | yes |
| [typedef-parameter](programs/typedef-parameter.cpp) | ParmVar - | Typedef A | as today | yes | yes |
| [alias-class](programs/alias-class.cpp) | TypeAlias A | CXXRecord AS | as today | yes | yes |
| [using-enum](programs/using-enum.cpp) | UsingEnum Z | UsingEnum Z | as today | yes | yes |
| [static-assert](programs/static-assert.cpp) | Namespace legacy | StaticAssert - | none: no declaration encloses it | yes | yes |
| [namespace-attribute](programs/namespace-attribute.cpp) | Namespace legacy | Namespace legacy | none: no declaration encloses it | yes | yes |
| [using-enumerator](programs/using-enumerator.cpp) | Using z | Using z | as today | yes | yes |
| [enum-base-typedef](programs/enum-base-typedef.cpp) | Typedef E | Typedef E | as today | yes | yes |
| [alias-template-attribute](programs/alias-template-attribute.cpp) | TypeAlias A | TypeAlias A | as today | yes | yes |
| [class-member-template-out](programs/class-member-template-out.cpp) | CXXRecord R | CXXRecord R | as today | no | no |

`enum-template-member-out`: Clang accepts it by deferring the comparison of the underlying types; the front end and GCC reject it. It is no front-end defect.

"no" under GCC is GCC 14.2 with `-std=c++20`; the programs that GCC rejects matter less for code built with GCC.
