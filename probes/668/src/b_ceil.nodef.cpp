template<class T> struct X{ static const int m=int(__builtin_ceil(0.6*sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
