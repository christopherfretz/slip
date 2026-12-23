template<class T> struct X{ static const int m=int(__builtin_fmod(7.0,sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
