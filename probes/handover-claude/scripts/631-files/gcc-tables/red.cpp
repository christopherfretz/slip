#include <string>
using U = unsigned long;
constexpr U loop(const char *s) { U n = 0; while (s[n]) ++n; return n; }
constexpr U ice(const char *s) { if (__builtin_is_constant_evaluated()) return loop(s); return __builtin_strlen(s); }
constexpr U icek(const char *) { return __builtin_is_constant_evaluated() ? 1 : 2; }
template <int K> struct Str { const char *p; U n;
  constexpr Str(const char *s) : p(s), n(K == 0 ? std::char_traits<char>::length(s) : K == 1 ? __builtin_strlen(s)
     : K == 2 ? loop(s) : K == 3 ? ice(s) : K == 4 ? icek(s) : 3) {} };
template <int K> struct Row { Str<K> a; int i; };
extern const Row<0> traits_arr2[] = {{"a", 1}, {"bc", 2}};
extern const Row<0> traits_arr1[] = {{"a", 1}};
extern const Row<0> traits_sized[2] = {{"a", 1}, {"bc", 2}};
extern const Row<0> traits_one = {"a", 1};
extern const Str<0> traits_strs[] = {"a", "bc"};
extern Row<0> traits_nonconst[] = {{"a", 1}};
extern constexpr Row<0> traits_constexpr[] = {{"a", 1}, {"bc", 2}};
extern const Row<1> strlen_arr[] = {{"a", 1}, {"bc", 2}};
extern const Row<2> loop_arr[] = {{"a", 1}, {"bc", 2}};
extern const Row<3> ice_arr[] = {{"a", 1}, {"bc", 2}};
extern const Row<4> icek_arr[] = {{"a", 1}, {"bc", 2}};
extern const Row<5> three_arr[] = {{"a", 1}, {"bc", 2}};
