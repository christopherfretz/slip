template<class T> struct X{ static const int m=__builtin_object_size("ab",0)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
