namespace n { template <class T, class U> struct S2 { void f(); }; }
class X { template <class T> friend void n::S2<T, int>::f(); };
