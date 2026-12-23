template<class T> struct X{ static const int m=__builtin_clzg(unsigned(sizeof(T)))-26; };
int main(){ return 30+int(X<int>::m); }
