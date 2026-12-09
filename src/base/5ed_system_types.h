#if !defined(FIVEED_SYSTEM_TYPES_H)
#define FIVEED_SYSTEM_TYPES_H

typedef i32 Key_Mode;
enum{
    KeyMode_LanguageArranged,
    KeyMode_Physical,
};

struct Plat_Handle{
    u32 d[4];
};
typedef Plat_Handle System_Thread;
typedef Plat_Handle System_Mutex;
typedef Plat_Handle System_Condition_Variable;
typedef void Thread_Function(void *ptr);
struct CLI_Handles{
    Plat_Handle proc;
    Plat_Handle out_read;
    Plat_Handle out_write;
    Plat_Handle in_read;
    Plat_Handle in_write;
    u32 scratch_space[4];
    i32 exit;
};

struct Pty_Handles{
    i32 master;
    i32 pid;
    i32 pidfd;
    i32 exit_code;
    b32 exited;
};

#define RUN_OK 0
#define RUN_CANNOT_START 1
#define RUN_TIMEOUT 2

struct Run_Job{
    char *cwd;
    char **argv;
    char **env;
    u8 *input;
    u64 input_size;
    u64 out_max;
    i32 timeout_ms;

    u8 *out;
    u64 out_size;
    u8 err[1024];
    u64 err_size;
    i32 status;
    i32 exit_code;

    i32 state;
};

struct Dir_Watch{
    b32 active;
    i32 fd;
    i32 count;
    i32 cap;
    i32 *wds;
    char **dirs;
    char **pending;
    i32 pending_first;
    i32 pending_count;
    i32 pending_cap;
    b32 truncated;
    i32 max_depth;
    u8 buf[8192];
    i64 buf_size;
    i64 buf_pos;
};

typedef i32 System_Path_Code;
enum{
    SystemPath_CurrentDirectory,
    SystemPath_Binary,
    SystemPath_ConfigDirectory,
    SystemPath_DataDirectory,
};

struct Memory_Annotation_Node{
    Memory_Annotation_Node *next;
    String_Const_u8 location;
    void *address;
    u64 size;
};

struct Memory_Annotation{
    Memory_Annotation_Node *first;
    Memory_Annotation_Node *last;
    i32 count;
};

struct Mutex_Lock{
    Mutex_Lock(System_Mutex mutex);
    ~Mutex_Lock();
    System_Mutex mutex;
};

#endif
