struct X{ static const int m=[]{ int r=0; for(int i=0;i<int(sizeof(int))/4*300000;++i) ++r; return r?3:4; }(); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
