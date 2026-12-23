template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };
template <class, class U> struct snd { using type = U; };
template <class T> struct Ov { static constexpr int v = sizeof(ov(T{})) == 1 ? 7 : 50; };
struct G { }; char (&ov(...))[2];
template <class T> concept C = requires (T t) { hit(t); };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { template <class T> typename eif<Ov<typename snd<T, G>::type>::v == 99>::type hit(T) { } }
