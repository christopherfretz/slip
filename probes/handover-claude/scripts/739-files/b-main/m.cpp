#include "info.h"
int main() { std::optional<legacy::Frag> a(legacy::Frag{}), b(a); return std::tie(a) == std::tie(b) ? 7 : 1; }
