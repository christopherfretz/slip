template<class T> struct X{ static const int m=__builtin_ctz(sizeof(T)-4)==5?4:3; };
int main(){ return 30+int(X<int>::m); }
