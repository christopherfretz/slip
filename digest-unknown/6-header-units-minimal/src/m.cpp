namespace legacy {
int a() { return 1; }
int s() { return 1; }
}
int main() { return legacy::a() + legacy::s(); }
