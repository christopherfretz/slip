namespace legacy { struct S {}; }
template <class T, class P, class E> struct F { static constexpr int v = 40; };
template <class T, class P> struct F<T, P, decltype(T::no())> { static constexpr int v = 1; };
int x = F<legacy::S, int, void>::v;
