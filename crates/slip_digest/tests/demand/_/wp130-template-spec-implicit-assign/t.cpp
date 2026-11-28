#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130, Kiln WP-3146 `690711450`): in a class template specialization, `using Base::operator=;` causes Kiln to declare the implicit copy/move assignment at `}` so adding copy/move assignment uses on side B adds only u and changes neither D<int> nor its shadows (checked as a demand pair so derived units D<int> and its shadows are strictly compared).
template <class T> struct D;
struct Base { Base& operator=(const D<int>&); Base& operator=(D<int>&&); Base& operator=(int); };
template <class T> struct D : Base { using Base::operator=; };
int n = sizeof(D<int>);
#ifdef B
void u(D<int>& a, D<int>& b) { a = b; a = static_cast<D<int>&&>(b); }
#endif
