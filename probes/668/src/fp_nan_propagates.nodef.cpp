template<class T> struct X{ static const int m=__builtin_nan("")*sizeof(T)==1?4:3; };
int main(){ return 30+int(X<int>::m); }
