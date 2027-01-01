#pragma once
#define SET_HELP() static int help(int v, ...) { return v; } template<class T> static int help(T, int) { return 3; }
#define HELP(x) help(x, 0)
