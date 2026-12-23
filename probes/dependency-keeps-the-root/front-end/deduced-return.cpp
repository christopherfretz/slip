template <class T> struct box { static T get(T v) { return v; } };
template <class T> decltype(auto) pass(T v) { return box<T>::get(v); }
template <class T, class = decltype(pass(T()))> struct reads {};
reads<int> x;
