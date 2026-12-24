template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T mk();
template <class T> struct Z { };
template <class T> auto au(T t) { return pick(t); }
struct P { }; inline int pick(P) { return 50; }
struct Q : P { };
template <class T> struct K { char c[sizeof(au(T()))]; };
template <> struct K<int> { char c[sizeof(au(Q()))]; };
template <class T> concept C = !requires (T t) { hit(t); };
namespace legacy { }
namespace acme { inline constexpr int hit(const K<int>&) { return 1; } }
