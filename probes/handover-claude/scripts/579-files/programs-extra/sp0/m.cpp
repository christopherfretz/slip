namespace legacy {
template<class T> struct V { };
template<class T> struct V<T *> { };
int other();
}
