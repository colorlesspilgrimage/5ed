#include <stdio.h>
#include <string>

function b32
read_file(const char *name, std::string *out){
    FILE *file = fopen(name, "rb");
    if (file == 0){
        return(false);
    }
    out->clear();
    char buffer[1 << 16];
    for (;;){
        size_t got = fread(buffer, 1, sizeof(buffer), file);
        if (got == 0){
            break;
        }
        out->append(buffer, got);
    }
    fclose(file);
    return(true);
}
