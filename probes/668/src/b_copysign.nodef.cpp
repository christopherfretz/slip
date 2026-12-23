template<class T> struct X{ static const int m=int(__builtin_copysign(3.0,sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
