template <class T> T dv();
struct Agg { Agg(void *); };
template <class T, class = void> struct news { static constexpr bool v = false; };
template <class T> struct news<T, decltype(dv<void (*)(T)>()(dv<void *>()))> { static constexpr bool v = true; };
int main() { return news<Agg>::v + news<int>::v; }
