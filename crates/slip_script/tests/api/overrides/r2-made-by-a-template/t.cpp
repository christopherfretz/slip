template <class T> struct TB { virtual void t(T); };
struct TI : TB<int> { void t(int); };
template <class T> struct TD : TB<T> { void t(T); };
struct A { virtual void f(); };
template <class T> struct TE : A { void f(); };
TD<long> d;
TE<int> e;
