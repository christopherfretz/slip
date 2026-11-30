#include "side.h"
// WP-106 FR1 (W3): TypeOfOperand::Expr descends into cast operand.
template <class T> auto f(T t) -> __typeof__(static_cast<T>(t));
template <class T> auto g(T t) -> __typeof__(static_cast<__typeof_unqual__(T)>(t));
