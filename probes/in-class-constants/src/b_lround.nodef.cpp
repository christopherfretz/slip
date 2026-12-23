template<class T> struct X{ static const int m=int(__builtin_lround(0.7*sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
