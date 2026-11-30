template <class T> using U = __typeof_unqual__(T);
template <class T> void hdr_param(const __typeof_unqual__(T) *);
template <class T> __typeof_unqual__(T) hdr_ret(T);
void hdr_atomic(const __typeof_unqual__(_Atomic int) *);
template <class T> auto hdr_profile(T t) -> decltype(static_cast<U<T>>(t));
template <class T> struct HdrBitInt { _BitInt(8 + __is_same(U<T>, int)) m; };
auto hdr_generic(int t) -> decltype(_Generic(t, __typeof_unqual__(__attribute__((address_space(1))) int): 1, default: 2.0));
int hdr_stmtexpr() {
    using X = decltype(({ static_cast<__typeof_unqual__(_Atomic int) *>(0); 0; }));
    return (int)sizeof(X);
}
template <class T> void hdr_clean(T *);
