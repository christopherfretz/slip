namespace acme {
int c(int v = 7) { return v; }
int e(int);
int g() {
  int c(int = 7);
  {
    using acme::e;
    return c();
  }
}
}
int main() { return acme::g(); }
