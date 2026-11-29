namespace acme {
class Box {
  int secret = 6;
  friend constexpr int acme::peek(Box b) { return b.secret; }
};
}
static_assert(peek(acme::Box{}) == 6);
