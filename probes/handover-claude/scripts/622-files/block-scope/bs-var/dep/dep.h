#pragma once
namespace legacy { extern "C" { inline int m() { extern int v; return v; } inline auto p() { extern int v; return &v; } } }
