// Test data for scripts/compare-screens.sh. Do not edit: the screens change.
#include <stdio.h>
#include "sample.h"

#define SQUARE(x) ((x)*(x))

/* A block comment
   over two lines. */
namespace demo{
    enum Color{ Red, Green = 2, Blue };

    struct Point{
        int x;
        float y;
    };

    static const char *names[] = { "red", "green\n", "blue\t" };

    // TODO(test): a comment keyword. NOTE(test): another.
    template <typename T>
    T clamp_value(T v, T lo, T hi){
        if (v < lo){ return(lo); }
        else if (v > hi){ return(hi); }
        return(v);
    }
}

int
main(int argc, char **argv){
    demo::Point p = { 3, 4.5f };
    bool ok = true && !false;
    char c = 'q';
    unsigned long big = 0xFFul + 017 + 1e3;
    double d = SQUARE(2.5) / 3.0;
    for (int i = 0; i < argc; i += 1){
        printf("%d: %s %c\n", i, argv[i], c);
    }
    return(ok ? demo::clamp_value(p.x, 0, 10) : (int)d + (int)big);
}
