#ifdef ALT
#define ATTR namespace hidden {
#define END }
#else
#define ATTR
#define END
#endif

ATTR
namespace legacy {
int move();
int stay();
}
END
