#define DEP_PUSH _Pragma("push_macro(\"DEP_WANT_Y\")")
#define DEP_POP _Pragma("pop_macro(\"DEP_WANT_Y\")")
#ifdef Y_H
DEP_PUSH
#endif
#undef DEP_WANT_Y
DEP_POP
#ifndef DEP_WANT_Y
#warning DEPINC
#endif
namespace dep_ns { void take(int); }
