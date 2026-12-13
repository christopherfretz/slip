#include "a.h"
legacy::detail::Impl::~Impl() {}
int legacy::detail::Impl::f() const { return 0; }
int main() { return legacy::detail::Impl().f() + legacy::Keep().k - 1; }
