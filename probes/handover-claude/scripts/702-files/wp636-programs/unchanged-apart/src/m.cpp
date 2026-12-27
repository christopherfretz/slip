namespace legacy {
struct A { int x; operator int() const { return x; } };
int h(...) { return 50; }
int h(int) { return 7; }
}
template <class T> int c(T a) { return h(a); }
int other();
int main() { return c(legacy::A{1}) + other(); }
