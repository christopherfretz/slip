template <class T> struct V { V(T); };
V(char *) -> V<int>;
template <class T> V(T *) -> V<T>;
