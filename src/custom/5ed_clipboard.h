#ifndef FIVEED_CLIPBOARD_H
#define FIVEED_CLIPBOARD_H

struct Clipboard{
    Arena arena;
    Heap heap;
    String_Const_u8 *clips;
    u32 clip_index;
    u32 clip_capacity;
};

#endif
