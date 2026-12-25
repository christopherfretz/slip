#include "dep/dep.h"
namespace legacy { struct X { X() noexcept(noexcept(hit(0))) {} }; }
constexpr int fx() { return noexcept(legacy::X()) ? 1 : 2; }
template <class T> constexpr T v = fx();
template <class T> using R = I<v<T>>;
int a[R<int>::n];
int main() { return sizeof(a) / sizeof(int); }
