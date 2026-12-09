// Render target type definition.

#if !defined(FRED_RENDER_TARGET_H)
#define FRED_RENDER_TARGET_H

struct Render_Free_Texture{
    Render_Free_Texture *next;
    u32 tex_id;
};

struct Render_Vertex{
    Vec2_f32 xy;
    Vec3_f32 uvw;
    u32 color;
    f32 half_thickness;
};

struct Render_Vertex_Array_Node{
    Render_Vertex_Array_Node *next;
    Render_Vertex *vertices;
    i32 vertex_count;
    i32 vertex_max;
};

struct Render_Vertex_List{
    Render_Vertex_Array_Node *first;
    Render_Vertex_Array_Node *last;
    i32 vertex_count;
};

struct Render_Group{
    Render_Group *next;
    Render_Vertex_List vertex_list;
    // parameters
    Face_ID face_id;
    Rect_f32 clip_box;
};

// A fragment shader from the theme. The theme code sets text and size and raises generation
// when they change. The renderer compiles it at the next frame and then sets handled to that
// generation, and failed and log if the compile or the link failed (the plain shader is used).
struct Render_Shader{
    u8 *text;
    u64 size;
    u32 generation;
    u32 handled;
    b32 failed;
    char log[2048];
};

struct Render_Target{
    b8 clip_all;
    i32 width;
    i32 height;
    i32 bound_texture;
    u32 color;
    
    i32 frame_index;
    f32 literal_dt;
    f32 animation_dt;
    
    Render_Free_Texture *free_texture_first;
    Render_Free_Texture *free_texture_last;
    
    Arena arena;
    Render_Group *group_first;
    Render_Group *group_last;
    i32 group_count;
    
    Face_ID current_face_id;
    Rect_f32 current_clip_box;
    void *font_set;
    u32 fallback_texture_id;
    
    // Fragment shaders of the theme: the pass that draws rectangles and text, and a pass over
    // the finished frame.
    Render_Shader ui_shader;
    Render_Shader post_shader;
};

#endif
