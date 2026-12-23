template<class T> struct X{ static const signed char m=300+0*sizeof(T)-297; };
int main(){ return 30+int(X<int>::m); }
