template <class T> struct B { B(T); };
template <class T> B(T) -> B<T> ;
template <class T> requires (sizeof(T) == 4) B(T*) -> B<T>;
int i; void k() { B b(&i); }
