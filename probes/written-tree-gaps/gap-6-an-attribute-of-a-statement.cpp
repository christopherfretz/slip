// An attribute-specifier before a statement. Recorded: the attribute and its
// tokens; the statement's extent, which starts after it. Missing: an extent
// of the statement that holds it.
// Needed by: none of the reference transformations.
void f(int i) {
  [[unknown::q]] i++;
  [[unknown::l]] lab: i++;
  [[maybe_unused]] int j;
}
