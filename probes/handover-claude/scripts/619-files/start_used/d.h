template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
inline int n = 7;
template <class T> struct St { __attribute__((used)) static inline int v = (n = sizeof(T) == 4 ? 50 : 7); };
template <class T> struct K { St<dep_t<T, long>> s; };
struct B { };
struct R { int nope; }; constexpr R hit(const B&) { return {1}; }
template <class T> concept C = requires (T t) { hit(t).nope; };
namespace legacy { }
namespace acme { constexpr R hit(const K<int>&) { return {1}; } }
