template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };
template <class, class U> struct snd { using type = U; };
inline int n = 7;
template <class T> const int rv = (n = 50);
template <class T> constexpr int f(bool b) { if (b) return *&rv<T>; return 1; }
template <class T> concept C = requires (T t) { hit(t); };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { template <class T> typename eif<f<T>(false) == 2>::type hit(T) { } }
