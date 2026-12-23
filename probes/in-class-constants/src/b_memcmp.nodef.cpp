template<class T> struct X{ static const int m=__builtin_memcmp("abc","abd",sizeof(T)/2)==0?3:4; };
int main(){ return 30+int(X<int>::m); }
