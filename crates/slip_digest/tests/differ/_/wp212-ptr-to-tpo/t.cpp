#include "side.h"
// WP-212: pointer to TemplateParamObject (&S{1} vs &S{2}).
struct S { int i; };
template <S V> struct Bt { static constexpr const S* p = &V; };
template <auto V> int ei() { return 0; }
#ifdef B
template int ei<Bt<S{2}>::p>();
#else
template int ei<Bt<S{1}>::p>();
#endif
