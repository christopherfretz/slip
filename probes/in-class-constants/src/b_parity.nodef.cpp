template<class T> struct X{ static const int m=__builtin_parity(sizeof(T))+2; };
int main(){ return 30+int(X<int>::m); }
