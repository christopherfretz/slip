#include <cstdio>
struct A { static constexpr bool value = true; };
struct Bq { static constexpr bool value = false; };
template <class T> bool f_pre(bool y) { return T::value && y; }
template <class T> bool f_post(bool y) { return y; }   // neutral(T::value) "Proved" from f<A>
template <class T> int h_pre() { if (T::value) return 1; return 2; }
template <class T> int h_post() { return 2; }        // decided(false) "Proved" from h<Bq>
int main() { std::printf("f<Bq>: pre=%d post=%d; h<A>: pre=%d post=%d\n", f_pre<Bq>(true), f_post<Bq>(true), h_pre<A>(), h_post<A>()); }
