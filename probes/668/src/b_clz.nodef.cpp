template<class T> struct X{ static const int m=__builtin_clz(sizeof(T))-26; };
int main(){ return 30+int(X<int>::m); }
