#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 2: macro expansion):
// Exercises WA1 (DependentBitInt), WA2 (_Generic, __builtin_choose_expr, StmtExpr),
// and WA3 (_Atomic, address_space) generated through macro expansion including
// dependent type arguments.
#define UNQUAL(X) __typeof_unqual__(X)
template <class T> using MacU = UNQUAL(T);
#define GEN_EXPR(E, TY) _Generic((E), UNQUAL(TY): 1, default: 2.0)
#define GEN_TYPE(TY) _Generic(MacU<TY>, int: 1, default: 2.0)
#define CHOOSE_TY(C, TY) __builtin_choose_expr((C), static_cast<UNQUAL(TY) *>(0), 0)
#define STMT_TY(TY) ({ static_cast<UNQUAL(TY) *>(0); 0; })
#define BITINT_TY(TY) _BitInt(8 + __is_same(UNQUAL(TY), int))
#define ATOMIC_U UNQUAL(_Atomic int)
#define AS_U UNQUAL(__attribute__((address_space(1))) int)

template <class T> auto mac_gen_expr(T t) -> decltype(GEN_EXPR(t, T));
template <class T> auto mac_gen_type(T t) -> decltype(GEN_TYPE(T));
auto mac_choose() -> decltype(CHOOSE_TY(0, _Atomic int));
int mac_stmt() { using X = decltype(STMT_TY(_Atomic int)); return (int)sizeof(X); }
template <class T> void mac_bitint(T, BITINT_TY(T));
ATOMIC_U *mac_atomic;
AS_U *mac_as;
template <class T> struct MacClean { UNQUAL(T *) p; };
