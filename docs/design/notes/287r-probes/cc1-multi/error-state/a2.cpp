template <class T> void f() { typename T::nope v; } void g() { f<int>(); }
