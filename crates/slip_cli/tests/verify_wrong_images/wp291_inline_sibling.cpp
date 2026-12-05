namespace N {
template<class T> int vt = 13;
template<class T> int g(T);
inline namespace I {
template<class T> extern int vt;
template<class T> int g(T);
}
template<class T> int I::vt = 7;
class S {
    static constexpr int secret = 7;
    template<class T> friend int I::g(T);
};
template<class T> int I::g(T) {
    if constexpr (requires { T::secret; }) return T::secret;
    return 0;
}
}
int main() { return N::I::vt<int> == 7 && N::I::g(N::S{}) == 7 ? 0 : 1; }
