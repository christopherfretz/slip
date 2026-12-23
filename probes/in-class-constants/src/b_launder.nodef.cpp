struct P{ int a; }; constexpr P pp{3};
template<class T> struct X{ static const int m=__builtin_launder(&pp)->a+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
