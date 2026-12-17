#include <stdio.h>
#define MAX 3
#define SQUARE(x) ((x) * (x))

/* greet in a comment */
struct point { int x; int y; };
typedef struct point point_t;
enum mood { HAPPY, SAD };

int greet(const char *name);

int greet(const char *name) {
    return printf("greet %s\n", name);
}

static char *make_name(void) { return "x"; }

int main(void) {
    greet(make_name());
    return 0;
}
