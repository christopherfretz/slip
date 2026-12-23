template<class T> struct X{ static const int m=(sizeof(T),3); };
int main(){ return 30+int(X<int>::m); }
