template <class T> struct box { static T get(T v) { return v; } };
template <class T> auto pass(T v) -> decltype(box<T>::get(v)) { return box<T>::get(v); }
template <class T, class = decltype(pass(T()))> struct reads {};
reads<int> x;
