int gn=3;
template<class T> struct X{ static const int m=__builtin_constant_p(gn)?3:4+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
