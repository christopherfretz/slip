namespace other { enum class E { a, b }; }
namespace ns {
namespace A = other;
using enum other::E;
template <class T> struct W { W(T) {} };
W(const char*) -> W<int>;
template <class T> int vt = 0;
template <class T> int vt<T*> = 1;
template <class T> struct Tp {};
extern template struct Tp<int>;
template struct Tp<long>;
template <class T> void tf(T) {}
template void tf<int>(int);
extern template void tf<char>(char);
}
