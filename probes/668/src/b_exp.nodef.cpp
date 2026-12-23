template<class T> struct X{ static const int m=int(__builtin_exp(sizeof(T)/4)+0.5); };
int main(){ return 30+int(X<int>::m); }
