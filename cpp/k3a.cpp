template <class T, class U> struct Pa { static constexpr int v = 0; };
template <class T> struct Pa<T, const T> { static constexpr int v = 1; };
template <class T> struct Pa<T, const __typeof_unqual__(T)> { static constexpr int v = 2; };
template <class T> int f(T *, T) { return 1; }
template <class T> int f(T *, __typeof_unqual__(T)) { return 2; }
