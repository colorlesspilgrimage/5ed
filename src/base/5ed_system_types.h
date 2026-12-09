// Types relating to the system api.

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

// A program running on a pseudo terminal, for the agent panes. The fields are the platform's.
struct Pty_Handles{
    i32 master;
    i32 pid;
    i32 pidfd;
    i32 exit_code;
    b32 exited;
};

// system_run_capture results.
#define RUN_OK 0
#define RUN_CANNOT_START 1
#define RUN_TIMEOUT 2

// A program run on a thread of its own (system_run_start). See linux_5ed_run.cpp.
struct Run_Job{
    // The caller sets these. The strings are not copied: they must live until the job is done.
    char *cwd;
    char **argv;
    char **env;
    u8 *input;
    u64 input_size;
    u64 out_max;
    i32 timeout_ms;
    
    // The result.
    u8 *out;
    u64 out_size;
    u8 err[1024];
    u64 err_size;
    i32 status;    // RUN_OK, RUN_CANNOT_START, RUN_TIMEOUT
    i32 exit_code;
    
    i32 state;     // 0 not started, 1 running, 2 done (read with __atomic_load_n)
};

// A recursive watch for files written under a directory, for the agent panes. The fields are the
// platform's.
struct Dir_Watch{
    b32 active; // system_dirwatch_open succeeded and system_dirwatch_close has not run
    i32 fd;
    i32 count;
    i32 cap;
    i32 *wds;
    char **dirs;
    char **pending; // text files found in a directory that was created, not reported yet
    i32 pending_first;
    i32 pending_count;
    i32 pending_cap;
    b32 truncated; // some directories are not watched: there were too many
    i32 max_depth; // how many levels of directories below the root are watched (0: the root only)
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
