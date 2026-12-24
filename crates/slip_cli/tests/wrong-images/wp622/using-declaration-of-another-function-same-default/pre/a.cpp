namespace legacy {
int c(int v = 7) { return v; }
int e(int);
int g() {
  int c(int = 7);
  {
    using legacy::c;
    return c();
  }
}
}
int main() { return legacy::g(); }
