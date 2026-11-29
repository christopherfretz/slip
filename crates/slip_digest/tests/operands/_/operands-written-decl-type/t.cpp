#include "side.h"
// The merge of main at Kiln `040bc36bf` (WP-173): Kiln now keeps a
// deduced declaration's type as written when it holds an expression
// (`ColdDeclData::written_decl_type`, Kiln WP-3640), and the census gives
// it a row. No stream reads it: the names written in it are ledger
// entries, unmet and written at site 9 (`make`, `x` of `p`; `Fits`,
// `make`, `x` of `v`, T4's range).
namespace lib { struct X {}; int make(X); }
lib::X x;
int arr[4];
auto (*p)[sizeof(make(x))] = &arr;
template <class T, int N> concept Fits = sizeof(T) <= N;
Fits<sizeof(make(x))> auto v = 1;
