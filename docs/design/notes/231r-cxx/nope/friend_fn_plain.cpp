#include "../head.h"
template <class T> struct FH2 { friend int fg(FH2, void_t<typename T::Nope> * = nullptr) { return 0; } };
int u = fg(FH2<n::S>{});
