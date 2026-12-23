template<class T> struct X{ static const int m=int(__builtin_sqrt(9.0*sizeof(T)/4)); };
int main(){ return 30+int(X<int>::m); }
