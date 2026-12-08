/*
5ed_layout_lookup_test.cpp - Headless checks of the layout lookup routines.
*/

// TOP

// Usage: test_layout_lookup
// Builds random layout item lists (lines of items in y order, some ghost
// items, several blocks) and checks layout_nearest_pos_to_xy against a
// reference copy of its earlier three-loop form for points inside, around
// and outside the items, including x at 0, below 0, max_f32, infinity and NaN.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <math.h>
#include <stdio.h>
#include <vector>

global i32 fail_count = 0;
global i32 check_count = 0;

function u64
next_random(u64 *state){
    *state = *state*6364136223846793005ull + 1442695040888963407ull;
    return(*state >> 33);
}

function f32
random_f32(u64 *state, f32 lo, f32 hi){
    f32 t = (f32)(next_random(state) % 100001)/100000.f;
    return(lo + (hi - lo)*t);
}

// NOTE: The layout_nearest_pos_to_xy of before the merge of its three loops.
function i64
ref_nearest_pos_to_xy(Layout_Item_List list, Vec2_f32 p){
    i64 closest_match = 0;
    if (p.y < 0.f){
        closest_match = list.manifested_index_range.min;
    }
    else if (p.y >= list.height){
        closest_match = list.manifested_index_range.max;
    }
    else{
        if (0.f < p.x && p.x < max_f32){
            f32 closest_x = -max_f32;
            for (Layout_Item_Block *block = list.first; block != 0; block = block->next){
                i64 count = block->item_count;
                Layout_Item *item = block->items;
                for (i32 i = 0; i < count; i += 1, item += 1){
                    if (HasFlag(item->flags, LayoutItemFlag_Ghost_Character)){
                        continue;
                    }
                    if (p.y < item->rect.y0){
                        goto double_break;
                    }
                    if (item->padded_y1 <= p.y){
                        continue;
                    }
                    f32 dist0 = p.x - item->rect.x0;
                    f32 dist1 = item->rect.x1 - p.x;
                    if (dist0 >= 0.f && dist1 > 0.f){
                        closest_match = item->index;
                        goto double_break;
                    }
                    f32 neg_dist = Min(dist0, dist1);
                    if (closest_x < neg_dist){
                        closest_x = neg_dist;
                        closest_match = item->index;
                    }
                }
            }
            double_break:;
        }
        else if (p.x == max_f32){
            Layout_Item *prev_item = 0;
            for (Layout_Item_Block *block = list.first; block != 0; block = block->next){
                i64 count = block->item_count;
                Layout_Item *item = block->items;
                for (i32 i = 0; i < count; i += 1, item += 1){
                    if (HasFlag(item->flags, LayoutItemFlag_Ghost_Character)){
                        continue;
                    }
                    if (p.y < item->rect.y0){
                        goto double_break_2;
                    }
                    prev_item = item;
                }
            }
            double_break_2:;
            closest_match = (prev_item != 0)?prev_item->index:list.manifested_index_range.max;
        }
        else{
            Layout_Item *closest_item = 0;
            for (Layout_Item_Block *block = list.first; block != 0; block = block->next){
                i64 count = block->item_count;
                Layout_Item *item = block->items;
                for (i32 i = 0; i < count; i += 1, item += 1){
                    if (HasFlag(item->flags, LayoutItemFlag_Ghost_Character)){
                        continue;
                    }
                    if (p.y < item->rect.y0){
                        goto double_break_3;
                    }
                    if (item->padded_y1 <= p.y){
                        continue;
                    }
                    closest_item = item;
                    goto double_break_3;
                }
            }
            double_break_3:;
            closest_match = (closest_item != 0)?closest_item->index:list.manifested_index_range.min;
        }
    }
    return(closest_match);
}

struct Test_Layout{
    std::vector<Layout_Item> items;
    std::vector<Layout_Item_Block> blocks;
    Layout_Item_List list;
};

function void
make_layout(Test_Layout *layout, u64 *state){
    layout->items.clear();
    layout->blocks.clear();
    i32 line_count = (i32)(next_random(state) % 6);
    i64 index = 100;
    f32 y = 0.f;
    for (i32 line = 0; line < line_count; line += 1){
        f32 line_height = 10.f;
        f32 x = random_f32(state, 0.f, 8.f);
        i32 item_count = (i32)(next_random(state) % 7);
        for (i32 i = 0; i < item_count; i += 1){
            Layout_Item item = {};
            item.index = index;
            index += 1 + (i64)(next_random(state) % 2);
            item.codepoint = 'a';
            if (next_random(state) % 6 == 0){
                item.flags = LayoutItemFlag_Ghost_Character;
            }
            f32 width = random_f32(state, 0.f, 9.f);
            if (next_random(state) % 5 == 0){
                x += random_f32(state, 0.f, 6.f);
            }
            item.rect = Rf32(x, y + random_f32(state, 0.f, 2.f), x + width, y + line_height);
            item.padded_y1 = y + line_height + random_f32(state, 0.f, 3.f);
            x += width;
            layout->items.push_back(item);
        }
        y += line_height;
    }

    Layout_Item_List list = {};
    list.height = y;
    list.manifested_index_range = Ii64(100, index + 1);
    list.input_index_range = list.manifested_index_range;
    list.item_count = (i64)layout->items.size();

    // NOTE: Split the items into blocks of random sizes.
    size_t at = 0;
    while (at < layout->items.size()){
        size_t size = 1 + (size_t)(next_random(state) % 4);
        size = Min(size, layout->items.size() - at);
        Layout_Item_Block block = {};
        block.items = layout->items.data() + at;
        block.item_count = (i64)size;
        block.character_count = (i64)size;
        layout->blocks.push_back(block);
        at += size;
    }
    for (size_t i = 0; i < layout->blocks.size(); i += 1){
        layout->blocks[i].next = (i + 1 < layout->blocks.size())?&layout->blocks[i + 1]:0;
    }
    if (layout->blocks.size() > 0){
        list.first = &layout->blocks[0];
        list.last = &layout->blocks[layout->blocks.size() - 1];
    }
    list.node_count = (i32)layout->blocks.size();
    list.character_count = list.item_count;
    layout->list = list;
}

function void
check_point(Test_Layout *layout, Vec2_f32 p, u64 seed){
    i64 expected = ref_nearest_pos_to_xy(layout->list, p);
    i64 actual = layout_nearest_pos_to_xy(layout->list, p);
    check_count += 1;
    if (expected != actual){
        fail_count += 1;
        printf("FAIL: seed %llu: p=(%g, %g): expected %lld, got %lld\n",
               (unsigned long long)seed, (double)p.x, (double)p.y,
               (long long)expected, (long long)actual);
    }
}

int
main(void){
    f32 special_x[] = {
        0.f, -0.f, -1.f, -max_f32, max_f32, INFINITY, -INFINITY, NAN,
    };
    for (u64 seed = 1; seed <= 3000; seed += 1){
        u64 state = seed;
        Test_Layout layout = {};
        make_layout(&layout, &state);
        f32 height = layout.list.height;
        for (i32 k = 0; k < 40; k += 1){
            f32 y = random_f32(&state, -5.f, height + 5.f);
            if (k % 10 == 0){
                y = (f32)(i32)y;
            }
            check_point(&layout, V2f32(random_f32(&state, -5.f, 80.f), y), seed);
            for (i32 s = 0; s < ArrayCount(special_x); s += 1){
                check_point(&layout, V2f32(special_x[s], y), seed);
            }
            for (size_t i = 0; i < layout.items.size(); i += 1){
                Rect_f32 r = layout.items[i].rect;
                check_point(&layout, V2f32(r.x0, y), seed);
                check_point(&layout, V2f32(r.x1, y), seed);
                check_point(&layout, V2f32(r.x0, r.y0), seed);
                check_point(&layout, V2f32(r.x1, layout.items[i].padded_y1), seed);
            }
        }
    }

    if (fail_count == 0){
        printf("PASS: layout lookup (%d checks)\n", check_count);
    }
    else{
        printf("FAIL: layout lookup: %d of %d checks failed\n", fail_count, check_count);
    }
    return(fail_count == 0?0:1);
}

// BOTTOM
