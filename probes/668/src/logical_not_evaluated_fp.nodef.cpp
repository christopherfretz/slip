template<class T> struct X{ static const int m=(sizeof(T)==4||1e308*10>1)?3:4; };
int main(){ return 30+int(X<int>::m); }
