// Template arguments written on a declaration.
constexpr int f(int a) { return a; }
template <class T, int N> struct P { int m; };
template <class T> struct P<T, f(1)> { int n; };
template <int N> struct P<int[N], N + 1> {};
template <> struct P<char, 1 + 2> {};
template struct P<long, 4 + 5>;
extern template struct P<long, 6>;
template <int N> int g(int a) { return a; }
template <> int g<f(2)>(int a) { return 0; }
template <> int g<9>(int a);
template int g<3 + 4>(int);
template <int N> int v = N;
template <> int v<5 + 6> = 7;
template int v<8 + 9>;
template <class T, int N> int w = N;
template <class T> int w<T *, sizeof(T)> = 1;
template <template <class, int> class C, class... Ts> struct Q;
template <class T, int... Ns> struct Q<P, P<T, Ns>...> {};
