template<class T> struct X{ static const int m=int(__builtin_log2(sizeof(T)))+1; };
int main(){ return 30+int(X<int>::m); }
