int fresh(long);
template<class T> struct S {
    template<class U> int m(U, int v = fresh(T{})) { return v; }
};
int use() { return S<int>{}.m(1L); }
