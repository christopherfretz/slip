#pragma once
#ifdef POST
namespace acme { struct DeepW { int v; }; }
#else
namespace legacy { struct DeepW { int v; }; }
#endif
