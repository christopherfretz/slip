#include "../head.h"
struct H { template <class T, void_t<typename T::Nope> *P = nullptr> int g(T) { return 0; } };
int u = H{}.g(n::S{});
