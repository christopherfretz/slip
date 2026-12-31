namespace legacy {
int a(){ return 1; }
int s(){return 1;}
}
using namespace legacy;
int f(){return a()+s();}
int main() { return f(); }
