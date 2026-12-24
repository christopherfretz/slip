| Form | Image | cl19 17 | cl19 20 | cl19 23 | g13 17 | g13 20 | g13 23 | g14 17 | g14 20 | g14 23 | verify 17/20/23 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| class / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| class / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| class, simple friend / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| function / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| function / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | respelled without parentheses, declaration ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| function that returns a class / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| function that returns a class / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | respelled without parentheses, declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| class template / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| class template / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: derived_changed legacy::M<int> field=specialisation |
| constrained class template / declared before | before | - | 7 | 7 | - | 7 | 7 | - | 7 | 7 | |
| | respelled, its declaration moved | - | 7 | 7 | - | 7 | 7 | - | 7 | 7 | verified |
| | friend not respelled | - | **E** | **E** | - | **E** | **E** | - | **E** | **E** |  |
| constrained class template / friend is first | before | - | 7 | 7 | - | 7 | 7 | - | 7 | 7 | |
| | respelled, no declaration ahead | - | **E** | **E** | - | **E** | **E** | - | **E** | **E** |  |
| | respelled, declaration added ahead | - | 7 | 7 | - | 7 | 7 | - | 7 | 7 | not_verified: derived_changed legacy::M<int> field=specialisation |
| function template / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| function template / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: derived_changed legacy::f<int>(legacy::S &, int) field=specialisation |
| class specialization / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| function specialization f<> / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| function specialization f<int>, no parentheses / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| member function | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, the class ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | respelled, only `class M;` ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| constructor | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, the class ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | respelled, only `class M;` ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| nested class | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, the class ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | respelled, only `class M;` ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: class / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: class / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| S<T>: class template / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: class template / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| S<T>: class specialization M<T> / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| S<T>: function template / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: function template / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: changed legacy::S field=declarations; removed legacy::S::<friend template <class> int legacy::f(legacy::S<type-parameter-1-0> &)> field=no_pair; removed legacy::S::friend |
| S<T>: function specialization f<> / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| S<T>: function of S<T> / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: changed legacy::S field=declarations; removed legacy::S::<friend legacy::f(legacy::S<type-parameter-0-0> &)> field=no_pair; added legacy::S::<friend acme::f(legacy::S<typ |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: function of S<T> / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: changed legacy::S field=declarations; removed legacy::S::<friend legacy::f(legacy::S<type-parameter-0-0> &)> field=no_pair; added legacy::S::<friend acme::f(legacy::S<typ |
| S<T>: function that does not depend on T / declared before | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, its declaration moved | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | friend not respelled | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| S<T>: function that does not depend on T / friend is first | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| S<T>: member function template | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, the class ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| default argument on the later definition | before | 9 | 9 | 9 | 9 | 9 | 9 | 9 | 9 | 9 | |
| | declaration ahead without the default | 9 | 9 | 9 | 9 | 9 | 9 | 9 | 9 | 9 | verified |
| | declaration ahead with the default | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| constexpr function | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | declaration ahead with constexpr | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | declaration ahead without constexpr | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| noexcept function | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | declaration ahead with noexcept | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | declaration ahead without noexcept | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| static function | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | declaration moved with static | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | declaration ahead without static | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| C language linkage | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | declaration moved with extern "C" | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | declaration ahead without extern "C" | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| function with a moving class in its signature | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | both declared ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | verified |
| | only the class declared ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| class that only the friend declaration names | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled, declaration added ahead | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: changed legacy::M field=class |
| | friend not respelled | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: stale legacy::M |
| | respelled, no declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| friend defined in the class | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | respelled in place, declaration ahead | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | definition moved out, call qualified | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: changed legacy::f(legacy::S &) field=function |
| | definition moved out, call not qualified | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | definition stays, call as it was | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: stale legacy::f(legacy::S &) |
| legacy::acme exists | before | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | |
| | friend class acme::M | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** | **E** |  |
| | friend class ::acme::M | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | 7 | not_verified: stale legacy::acme::X |

`E`, the first error (dependency that does not open `acme`):

- class / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- class / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- function / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- function / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- function that returns a class / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- function that returns a class / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- function that returns a class / friend is first, respelled without parentheses, declaration ahead: clang++: `no member named 'acme' in 'R'; did you mean simply 'acme'?`; g++: `‘acme’ in ‘struct R’ does not name a type`
- class template / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- class template / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- constrained class template / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- constrained class template / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- function template / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S'`; g++: `‘int legacy::S::v’ is private within this context`
- function template / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- member function, respelled, only `class M;` ahead: clang++: `incomplete type 'acme::M' named in nested name specifier`; g++: `invalid use of incomplete type ‘class acme::M’`
- constructor, respelled, only `class M;` ahead: clang++: `incomplete type 'acme::M' named in nested name specifier`; g++: `invalid use of incomplete type ‘class acme::M’`
- nested class, respelled, only `class M;` ahead: clang++: `incomplete type 'acme::M' named in nested name specifier`; g++: `invalid use of incomplete type ‘class acme::M’`
- S<T>: class / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S<int>'`; g++: `‘int legacy::S<int>::v’ is private within this context`
- S<T>: class / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- S<T>: class template / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S<int>'`; g++: `‘int legacy::S<int>::v’ is private within this context`
- S<T>: class template / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- S<T>: function template / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S<int>'`; g++: `‘int legacy::S<int>::v’ is private within this context`
- S<T>: function template / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- S<T>: function of S<T> / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S<int>'`; g++: `‘int legacy::S<int>::v’ is private within this context`
- S<T>: function of S<T> / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- S<T>: function that does not depend on T / declared before, friend not respelled: clang++: `'v' is a private member of 'legacy::S<int>'`; g++: `‘int legacy::S<int>::v’ is private within this context`
- S<T>: function that does not depend on T / friend is first, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- default argument on the later definition, declaration ahead with the default: clang++: `redefinition of default argument`; g++: `default argument given for parameter 2 of ‘int acme::f(legacy::S&, int)’ [-fpermissive]`
- constexpr function, declaration ahead without constexpr: clang++: `constexpr declaration of 'f' follows non-constexpr declaration`; g++: `redeclaration ‘constexpr int acme::f(legacy::S&)’ differs in ‘constexpr’ from previous declaration`
- noexcept function, declaration ahead without noexcept: clang++: `exception specification in declaration does not match previous declaration`; g++: `declaration of ‘int acme::f(legacy::S&) noexcept’ has a different exception specifier`
- static function, declaration ahead without static: clang++: `static declaration of 'f' follows non-static declaration`; g++: `‘int acme::f(legacy::S&)’ was declared ‘extern’ and later ‘static’ [-fpermissive]`
- C language linkage, declaration ahead without extern "C": clang++: `declaration of 'f' has a different language linkage`; g++: `conflicting declaration of ‘int acme::f(legacy::S&)’ with ‘C’ linkage`
- function with a moving class in its signature, only the class declared ahead: clang++: `friend declaration of 'f' does not match any declaration in namespace 'acme'`; g++: `‘int acme::f(legacy::S&, M*)’ should have been declared inside ‘acme’`
- class that only the friend declaration names, respelled, no declaration ahead: clang++: `no member named 'acme' in the global namespace`; g++: `‘::acme’ has not been declared`
- friend defined in the class, respelled in place, declaration ahead: clang++: `friend function definition cannot be qualified with '::acme::'`; g++: `friend function definition ‘f’ cannot have a name qualified with ‘acme::’`
- friend defined in the class, definition moved out, call not qualified: clang++: `use of undeclared identifier 'f'; did you mean 'acme::f'?`; g++: `‘f’ was not declared in this scope; did you mean ‘acme::f’?`
- legacy::acme exists, friend class acme::M: clang++: `no class named 'M' in namespace 'legacy::acme'`; g++: `‘M’ in namespace ‘legacy::acme’ does not name a type`
