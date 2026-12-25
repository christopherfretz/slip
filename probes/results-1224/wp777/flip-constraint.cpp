#include "dep/dep.h"
namespace legacy { struct X { X() noexcept(noexcept(hit(0))) {} }; }
template <class T> struct Z { static constexpr int n = 1; };
template <class T> requires (noexcept(T())) struct Z<T *> {
static constexpr int n = 2; };
int a[Z<legacy::X *>::n];
int main() { return sizeof(a) / sizeof(int); }
