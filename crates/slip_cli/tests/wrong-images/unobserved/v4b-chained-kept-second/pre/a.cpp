namespace a { int ax() { return 1; } } namespace b { int y() { return 0; } int by() { return 2; } } int u() { return a::ax() + b::y() + b::by(); }
