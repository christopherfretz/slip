template<int N> constexpr int f(){ if constexpr(N==0) return 3; else return f<N-1>(); }
template<class T> struct X{ static const int m=f<sizeof(T)*150>(); };
int main(){ return 30+int(X<int>::m); }
