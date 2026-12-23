#include "side.h"
// §10.1 AttrNode: `flags-from-spec-match`: the primary template's attribute against the same one written on the explicit specialisation (WP-616).
#ifdef B
template <class T> int h(T);
template <> [[nodiscard]] int h<int>(int);
#else
template <class T> [[nodiscard]] int h(T);
template <> int h<int>(int);
#endif
