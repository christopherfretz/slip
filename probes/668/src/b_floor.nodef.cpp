template<class T> struct X{ static const int m=int(__builtin_floor(0.9*sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
