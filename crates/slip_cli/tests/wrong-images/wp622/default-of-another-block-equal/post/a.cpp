namespace acme {
int c(int v = 7) { return v; }
int g() {
  int c(int = 7);
  return c();
}
}
int main() { return acme::g(); }
