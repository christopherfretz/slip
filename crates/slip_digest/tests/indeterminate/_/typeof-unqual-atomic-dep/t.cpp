#include "side.h"
// WP-106 FR2 (WA3 / n26 / Kiln WP-3735): dependent __typeof_unqual__(_Atomic(T)) refused until Kiln WP-3735 strips _Atomic.
template <class T> struct S { __typeof_unqual__(_Atomic(T)) *m; };
