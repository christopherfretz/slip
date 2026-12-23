template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };
template <class, class U> struct snd { using type = U; };
template <class T, class = void> struct Is { static constexpr int v = 7; };
template <class T> struct Is<T, decltype(void(sizeof(T)))> { static constexpr int v = 50; };
struct F;
template <class T> concept C = requires (T t) { hit(t); };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { template <class T> typename eif<Is<typename snd<T, F>::type>::v == 99>::type hit(T) { } }
