namespace legacy {
struct S { static int s(); };
int operator<<(S, S);
}
template <class...> using void_t = void;
template <class T> T val();
template <class T, class = void> struct pm { static const int v = 0; };
template <class T> struct pm<T, void_t<decltype(T::s()), decltype(val<T>() << val<T>())>> { static const int v = 1; };
template <class T, class = void> constexpr int hv = 0;
template <class T> constexpr int hv<T, decltype(void(T::s()))> = 1;
int u = pm<legacy::S>::v + hv<legacy::S>;
