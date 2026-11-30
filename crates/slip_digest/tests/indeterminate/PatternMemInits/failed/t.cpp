// errors: yes
#include "side.h"
// §9.5 PatternMemInits `failed` (unsupported): a mem-initializer whose pack is not expanded ([temp.variadic]/5; clang 19: "initializer contains unexpanded parameter pack 'Ts'"). Kiln leaves it out of `inits` and the record is failed, with no `Ident`, so the cause is the `failed` row's alone.
template<class... Ts> struct V : Ts... { V() : Ts(1) {} };
