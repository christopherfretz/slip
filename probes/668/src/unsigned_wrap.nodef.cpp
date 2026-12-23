template<class T> struct X{ static const int m=4294967295u+unsigned(sizeof(T))==3?3:4; };
int main(){ return 30+int(X<int>::m); }
