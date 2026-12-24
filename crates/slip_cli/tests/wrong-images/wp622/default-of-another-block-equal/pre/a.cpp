namespace legacy {
int c(int v = 7) { return v; }
int g() {
  int c(int = 7);
  return legacy::c();
}
}
int main() { return legacy::g(); }
