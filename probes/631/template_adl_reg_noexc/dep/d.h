template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };
template <class, class U> struct snd { using type = U; };
inline int n = 7;
template <class T> struct Reg { static const int v; };
template <class T> const int Reg<T>::v = (n = 50);
template <class T> void ne() noexcept(noexcept(*&Reg<T>::v)) { }
template <class T> constexpr int f(bool b) { if (b) return *&Reg<T>::v; return 1; }
template <class T> concept C = requires (T t) { hit(t); };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { template <class T> typename eif<noexcept(ne<T>()) && f<T>(false) == 2>::type hit(T) { } }
