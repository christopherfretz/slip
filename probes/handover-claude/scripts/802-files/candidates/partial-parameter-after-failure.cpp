namespace legacy { struct S {}; }
template <class T, class E, class P> struct F { static constexpr int v = 40; };
template <class T, class P> struct F<T, decltype(T::no()), P> { static constexpr int v = 1; };
int x = F<legacy::S, void, int>::v;
