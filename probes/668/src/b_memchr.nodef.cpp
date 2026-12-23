template<class T> struct X{ static const int m=__builtin_memchr("abc",98,3)!=0?3+0*sizeof(T):4; };
int main(){ return 30+int(X<int>::m); }
