struct R{ int v; constexpr R(int n):v(0){ for(int i=0;i<n;++i) ++v; } };
template<class T> struct X{ static const int m=R(sizeof(T)/4*300000).v?3:4; };
int main(){ return 30+int(X<int>::m); }
