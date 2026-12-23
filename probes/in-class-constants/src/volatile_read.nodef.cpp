constexpr volatile int gv=3;
template<class T> struct X{ static const int m=gv+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
