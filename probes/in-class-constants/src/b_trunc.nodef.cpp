template<class T> struct X{ static const int m=int(__builtin_trunc(0.8*sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
