namespace a { int x() { return 0; } int ax() { return 1; } } namespace b { int by() { return 2; } } int u() { return a::x() + a::ax() + b::by(); }
