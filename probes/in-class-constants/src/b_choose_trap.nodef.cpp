template<class T> struct X{ static const int m=sizeof(T)==4?3:(__builtin_trap(),4); };
int main(){ return 30+int(X<int>::m); }
