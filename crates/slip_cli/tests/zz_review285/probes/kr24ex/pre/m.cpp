namespace legacy {
template<class T> struct X {
  int a(void*, int);
};
}
int u() { return legacy::X<int>().a(nullptr, 0); }
