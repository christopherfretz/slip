#pragma once
#ifdef POST
namespace acme { struct HasT { int v; }; }
#else
namespace legacy { struct HasT { int v; }; }
#endif
