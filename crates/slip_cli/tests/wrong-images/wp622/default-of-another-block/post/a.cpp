namespace acme {
int c(int v = 7) { return v; }
int g() {
  int c(int = 5);
  return c();
}
}
int main() { return acme::g(); }
