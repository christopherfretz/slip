struct C {
  int v;
  C() : v(1) {}
  C(const C &) = default;
  int m() const { return v + 3; }
};

int main() {
  return C{C{}}.m() + C{(C{})}.m();
}
