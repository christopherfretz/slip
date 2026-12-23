template<class T> struct X{ static const int m=__builtin_strchr("abc",98)!=0?3+0*sizeof(T):4; };
int main(){ return 30+int(X<int>::m); }
