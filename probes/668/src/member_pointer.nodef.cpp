struct P{ int a; };
template<class T> struct X{ static const int m=&P::a!=nullptr?3+0*sizeof(T):4; };
int main(){ return 30+int(X<int>::m); }
