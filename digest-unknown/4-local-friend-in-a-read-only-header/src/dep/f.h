#pragma once
namespace lib { struct X {}; inline int l() { struct L { friend struct X; int v = 3; }; return L().v; } }
