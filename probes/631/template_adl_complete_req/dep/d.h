template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };
template <class, class U> struct snd { using type = U; };
template <class T> struct Sz { static constexpr int v = requires { sizeof(T); } ? 7 : 50; };
struct F;
template <class T> concept C = requires (T t) { hit(t); };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { template <class T> typename eif<Sz<typename snd<T, F>::type>::v == 99>::type hit(T) { } }
