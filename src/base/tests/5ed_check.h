#include <stdio.h>

global i32 fail_count = 0;
global i32 check_count = 0;

#define CHECK(cond, ...) do{ \
check_count += 1; \
if (!(cond)){ \
fail_count += 1; \
printf("FAIL: %s:%d: %s: ", __FILE__, __LINE__, #cond); \
printf(__VA_ARGS__); \
printf("\n"); \
} } while(0)
