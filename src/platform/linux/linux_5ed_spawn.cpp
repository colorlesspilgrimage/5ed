#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <stdlib.h>
#include <unistd.h>

struct Linux_Spawn_Error_Text{
    int code;
    char *text;
};

struct Linux_Spawn_Block{
    Linux_Spawn_Block *next;
};

struct Linux_Spawn{
    Linux_Spawn_Block *blocks;
    b32 failed;
    b32 host;
    char **argv;
    char *chdir_to;
    char **envp;
    char *path;
    char **sh_argv;
    int path_error;
    int close_limit;
    char *run_prefix;
    char *cwd_prefix;
    Linux_Spawn_Error_Text errors[10];
    i32 error_count;
};

function void*
linux_spawn_alloc(Linux_Spawn *spawn, size_t size){
    Linux_Spawn_Block *block = (Linux_Spawn_Block*)malloc(sizeof(Linux_Spawn_Block) + size);
    if (block == 0){
        spawn->failed = true;
        return(0);
    }
    block->next = spawn->blocks;
    spawn->blocks = block;
    return(block + 1);
}

function char*
linux_spawn_copy(Linux_Spawn *spawn, const char *text){
    size_t size = strlen(text);
    char *result = (char*)linux_spawn_alloc(spawn, sizeof(char)*(size + 1));
    if (result == 0){
        return(0);
    }
    block_copy(result, text, size + 1);
    return(result);
}

function char*
linux_spawn_concat(Linux_Spawn *spawn, const char *a, const char *b, const char *c){
    size_t sa = strlen(a);
    size_t sb = strlen(b);
    size_t sc = strlen(c);
    char *result = (char*)linux_spawn_alloc(spawn, sizeof(char)*(sa + sb + sc + 1));
    if (result == 0){
        return(0);
    }
    block_copy(result, a, sa);
    block_copy(result + sa, b, sb);
    block_copy(result + sa + sb, c, sc + 1);
    return(result);
}

function size_t
linux_spawn_name_size(const char *entry){
    const char *equals = strchr(entry, '=');
    return((equals != 0)?(size_t)(equals - entry):strlen(entry));
}

function b32
linux_spawn_same_name(const char *a, const char *b){
    size_t size = linux_spawn_name_size(a);
    return(size == linux_spawn_name_size(b) && memcmp(a, b, size) == 0);
}

function char**
linux_spawn_build_env(Linux_Spawn *spawn, char **sets, i32 set_count){
    i32 env_count = 0;
    for (char **e = environ; e != 0 && *e != 0; e += 1){
        env_count += 1;
    }
    char **result = (char**)linux_spawn_alloc(spawn, sizeof(char*)*(env_count + set_count + 1));
    if (result == 0){
        return(0);
    }
    i32 count = 0;
    for (i32 i = 0; i < env_count; i += 1){
        b32 replaced = false;
        for (i32 j = 0; j < set_count && !replaced; j += 1){
            replaced = linux_spawn_same_name(environ[i], sets[j]);
        }
        if (!replaced){
            result[count++] = environ[i];
        }
    }
    for (i32 i = 0; i < set_count; i += 1){
        b32 superseded = false;
        for (i32 j = i + 1; j < set_count && !superseded; j += 1){
            superseded = linux_spawn_same_name(sets[i], sets[j]);
        }
        if (!superseded && strchr(sets[i], '=') != 0){
            result[count++] = sets[i];
        }
    }
    result[count] = 0;
    return(result);
}

function const char*
linux_spawn_env_value(char **envp, const char *name){
    size_t size = strlen(name);
    for (char **e = envp; *e != 0; e += 1){
        if (strncmp(*e, name, size) == 0 && (*e)[size] == '='){
            return(*e + size + 1);
        }
    }
    return(0);
}

function void
linux_spawn_resolve(Linux_Spawn *spawn, char *cwd, char **argv){
    char *name = argv[0];
    spawn->path_error = 0;
    if (name == 0 || name[0] == 0){
        spawn->path_error = ENOENT;
        return;
    }
    if (strchr(name, '/') != 0){
        spawn->path = name;
        return;
    }
    const char *search = linux_spawn_env_value(spawn->envp, "PATH");
    if (search == 0){
        search = "/bin:/usr/bin";
    }
    spawn->path_error = ENOENT;
    for (const char *at = search;;){
        const char *end = strchr(at, ':');
        size_t size = (end != 0)?(size_t)(end - at):strlen(at);
        char *dir = (char*)linux_spawn_alloc(spawn, size + 1);
        if (dir == 0){
            break;
        }
        block_copy(dir, at, size);
        dir[size] = 0;
        if (dir[0] != '/' && cwd != 0 && cwd[0] != 0){
            dir = linux_spawn_concat(spawn, cwd, "/", (size == 0)?".":dir);
        }
        else if (size == 0){
            dir = (char*)".";
        }
        char *candidate = (dir != 0)?linux_spawn_concat(spawn, dir, "/", name):0;
        if (candidate == 0){
            break;
        }
        struct stat info = {};
        if (stat(candidate, &info) == 0 && S_ISREG(info.st_mode)){
            if (access(candidate, X_OK) == 0){
                spawn->path = candidate;
                spawn->path_error = 0;
                return;
            }
            spawn->path_error = EACCES;
        }
        if (end == 0){
            break;
        }
        at = end + 1;
    }
}

function void
linux_spawn_release(Linux_Spawn *spawn){
    for (Linux_Spawn_Block *block = spawn->blocks; block != 0;){
        Linux_Spawn_Block *next = block->next;
        free(block);
        block = next;
    }
    spawn->blocks = 0;
}

function b32
linux_spawn_on_host(void){
    const char *flag = getenv("FIVEED_HOST_COMMANDS");
    if (flag != 0 && flag[0] != 0){
        return(strcmp(flag, "0") != 0);
    }
    return(getenv("FLATPAK_ID") != 0 || access("/.flatpak-info", F_OK) == 0);
}

function char**
linux_spawn_host_argv(Linux_Spawn *spawn, char *cwd, char **argv, char **sets, i32 set_count, b32 terminal){
    i32 argc = 0;
    for (; argv[argc] != 0; argc += 1);
    char **result = (char**)linux_spawn_alloc(spawn, sizeof(char*)*(argc + set_count + 9));
    if (result == 0){
        return(0);
    }
    i32 n = 0;
    result[n++] = (char*)"flatpak-spawn";
    result[n++] = (char*)"--host";
    result[n++] = (char*)"--watch-bus";
    if (cwd != 0 && cwd[0] != 0){
        result[n++] = linux_spawn_concat(spawn, "--directory=", cwd, "");
    }
    for (i32 i = 0; i < set_count; i += 1){
        b32 superseded = false;
        for (i32 j = i + 1; j < set_count && !superseded; j += 1){
            superseded = linux_spawn_same_name(sets[i], sets[j]);
        }
        if (!superseded){
            b32 assign = (strchr(sets[i], '=') != 0);
            result[n++] = linux_spawn_concat(spawn, assign?"--env=":"--unset-env=", sets[i], "");
        }
    }
    if (terminal){
        result[n++] = (char*)"setsid";
        result[n++] = (char*)"--ctty";
        result[n++] = (char*)"--wait";
    }
    for (i32 i = 0; i < argc; i += 1){
        result[n++] = argv[i];
    }
    result[n] = 0;
    return(result);
}

function b32
linux_spawn_prepare(Linux_Spawn *spawn, char *cwd, char **argv, char **base_sets, char **extra_env, b32 terminal){
    block_zero_struct(spawn);

    i32 set_count = 0;
    for (char **e = base_sets; e != 0 && *e != 0; e += 1){ set_count += 1; }
    for (char **e = extra_env; e != 0 && *e != 0; e += 1){ set_count += 1; }
    char **sets = (char**)linux_spawn_alloc(spawn, sizeof(char*)*(set_count + 1));
    if (sets != 0){
        i32 at = 0;
        for (char **e = base_sets; e != 0 && *e != 0; e += 1){ sets[at++] = *e; }
        for (char **e = extra_env; e != 0 && *e != 0; e += 1){ sets[at++] = *e; }
        spawn->envp = linux_spawn_build_env(spawn, sets, set_count);
    }
    spawn->argv = argv;
    spawn->chdir_to = cwd;
    spawn->host = linux_spawn_on_host();
    if (spawn->host && sets != 0){
        spawn->argv = linux_spawn_host_argv(spawn, cwd, argv, sets, set_count, terminal);
        spawn->chdir_to = 0;
        spawn->envp = linux_spawn_build_env(spawn, 0, 0);
    }
    if (spawn->argv == 0){
        linux_spawn_release(spawn);
        return(false);
    }
    argv = spawn->argv;
    i32 argc = 0;
    for (; argv[argc] != 0; argc += 1);
    spawn->sh_argv = (char**)linux_spawn_alloc(spawn, sizeof(char*)*(argc + 2));
    if (spawn->envp == 0 || spawn->sh_argv == 0){
        linux_spawn_release(spawn);
        return(false);
    }
    linux_spawn_resolve(spawn, spawn->chdir_to, argv);
    spawn->sh_argv[0] = (char*)"/bin/sh";
    spawn->sh_argv[1] = (spawn->path != 0)?spawn->path:argv[0];
    for (i32 i = 1; i <= argc; i += 1){
        spawn->sh_argv[i + 1] = argv[i];
    }

    long limit = sysconf(_SC_OPEN_MAX);
    spawn->close_limit = (limit > 0 && limit < 65536)?(int)limit:65536;

    spawn->run_prefix = linux_spawn_concat(spawn, "5ed: cannot run ", (argv[0] != 0)?argv[0]:"", ": ");
    spawn->cwd_prefix = linux_spawn_concat(spawn, "5ed: cannot change to ", (cwd != 0)?cwd:"", ": ");
    int codes[] = {ENOENT, EACCES, ENOEXEC, ENOTDIR, ELOOP, ENAMETOOLONG, ENOMEM, E2BIG, ETXTBSY, EPERM};
    for (i32 i = 0; i < (i32)ArrayCount(codes); i += 1){
        spawn->errors[i].code = codes[i];
        spawn->errors[i].text = linux_spawn_copy(spawn, strerror(codes[i]));
    }
    spawn->error_count = ArrayCount(codes);
    if (spawn->failed){
        linux_spawn_release(spawn);
        return(false);
    }
    return(true);
}

function void
linux_child_close_from(Linux_Spawn *spawn, int first){
#if defined(SYS_close_range)
    if (syscall(SYS_close_range, (unsigned)first, ~0U, 0) == 0){
        return;
    }
#endif
    for (int fd = first; fd < spawn->close_limit; fd += 1){
        close(fd);
    }
}

function int
linux_child_exec(Linux_Spawn *spawn){
    if (spawn->path == 0){
        return(spawn->path_error);
    }
    execve(spawn->path, spawn->argv, spawn->envp);
    int code = errno;
    if (code == ENOEXEC){
        execve("/bin/sh", spawn->sh_argv, spawn->envp);
    }
    return(code);
}
