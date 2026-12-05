namespace N {
template<class T> int vt = 13;
inline namespace I {
template<class T> extern int vt;
}
template<class T> int N::vt = 7;
}
int main() { return N::I::vt<int> == 7 ? 0 : 1; }
