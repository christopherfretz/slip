template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class> struct W{};
template<template<class> class TT, class T> constexpr int peek(const TT<T>&);
template<class V> class S {
  static constexpr int secret = 7;
  template<template<class...> class TT, class T> friend constexpr int N::peek(const TT<T>&);
};
template<template<class> class TT, class T> constexpr int peek(const TT<T>&) { if constexpr (requires { S<int>::secret; }) return 1; else return 0; }
}
int arr[2];
N::W<int> w;
constexpr int r = N::peek(w);
static_assert(r == 42);
int main(){}
