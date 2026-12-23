template<class T> struct X{ static const int m=sizeof(T)==4?3:int(1e308*10); };
int main(){ return 30+int(X<int>::m); }
