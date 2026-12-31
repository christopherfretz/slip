#pragma once
namespace lib { template <auto F> int q() { return F(); } inline int f() { return q<[] { return 7; }>(); } }
