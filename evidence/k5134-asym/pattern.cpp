namespace n {
template <class T> int f(T);
template <class T> struct S {
#ifdef QUALIFIED
    template <class U> friend int n::f(U);
#else
    template <class U> friend int f(U);
#endif
};
S<int> s;
}
