template<class T> struct X{ static const int m=alignof(T); };
int main(){ return 30+int(X<int>::m); }
