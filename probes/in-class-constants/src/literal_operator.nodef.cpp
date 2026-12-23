constexpr int operator""_f(long double d){ return d*1e4931L*10>1?3:4; }
template<class T> struct X{ static const int m=1.0_f+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
