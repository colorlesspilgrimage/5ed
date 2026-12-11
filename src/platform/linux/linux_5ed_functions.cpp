#include <sys/xattr.h>

global char *lnx_override_user_directory = 0;

function String_Const_u8
lnx_xdg_dir(Arena *arena, const char *env_name, const char *home_suffix){
    String_Const_u8 result = {};
    char *env_value = getenv(env_name);
    if (env_value != 0 && env_value[0] == '/'){
        result = push_u8_stringf(arena, "%s/5ed/", env_value);
    }
    else{
        char *home_cstr = getenv("HOME");
        if (home_cstr != 0 && home_cstr[0] == '/'){
            result = push_u8_stringf(arena, "%s/%s/5ed/", home_cstr, home_suffix);
        }
    }
    return(result);
}

String_Const_u8
system_get_path(Arena* arena, System_Path_Code path_code){
    String_Const_u8 result = {};

    switch (path_code){
        case SystemPath_CurrentDirectory: {
            char *working_dir = getcwd(NULL, 0);
            u64 working_dir_len = cstring_length(working_dir);
            u8 *out = push_array(arena, u8, working_dir_len + 1);
            block_copy(out, working_dir, working_dir_len);

            out[working_dir_len] = '/';

            free(working_dir);
            result = SCu8(out, working_dir_len + 1);
        } break;

        case SystemPath_Binary: {

            char* buf = push_array(arena, char, PATH_MAX);
            ssize_t n = readlink("/proc/self/exe", buf, PATH_MAX);

            if(n == -1) {
                perror("readlink");
                *buf = n = 0;
            }

            result = string_remove_last_folder(SCu8(buf, n));
        } break;

        case SystemPath_ConfigDirectory:
        {
            if (lnx_override_user_directory != 0){
                String_Const_u8 dir = SCu8((u8*)lnx_override_user_directory);
                if (dir.size > 0 && dir.str[dir.size - 1] != '/'){
                    result = push_u8_stringf(arena, "%.*s/", string_expand(dir));
                }
                else{
                    result = dir;
                }
            }
            else{
                result = lnx_xdg_dir(arena, "XDG_CONFIG_HOME", ".config");
            }
        }break;

        case SystemPath_DataDirectory:
        {
            result = lnx_xdg_dir(arena, "XDG_DATA_HOME", ".local/share");
        }break;
    }

    return(result);
}

String_Const_u8
system_get_canonical(Arena* arena, String_Const_u8 name){

    const u8* input = (u8*) strndupa((char*)name.str, name.size);
    u8* output = push_array(arena, u8, name.size + 1);

    const u8* p = input;
    u8* q = output;

    while(*p) {

        if(p[0] != '/') {
            *q++ = *p++;
            continue;
        }

        if(p[1] == '/') {
            ++p;
        }
        else if(p[1] == '.') {

            if(p[2] == '/' || p[2] == '\0') {
                p += 2;
            }

            else if(p[2] == '.' && (p[3] == '/' || p[3] == '\0')) {
                while(q > output && *--q != '/'){};
                p += 3;
            }

            else {
                *q++ = *p++;
            }
        }
        else {
            *q++ = *p++;
        }
    }

#ifdef INSO_DEBUG
    if(name.size != q - output) {
        LINUX_FN_DEBUG("[%.*s] -> [%.*s]", (int)name.size, name.str, (int)(q - output), output);
    }
#endif

    return SCu8(output, q - output);
}

File_List
system_get_file_list(Arena* arena, String_Const_u8 directory){
    File_List result = {};

    char* path = strndupa((char*)directory.str, directory.size);
    DIR* dir = opendir(path);
    if (dir == 0){
        // The user configuration and data directories are optional.
        if (errno != ENOENT){
            perror(path);
        }
        return result;
    }

    int fd = dirfd(dir);
    struct dirent* d;

    File_Info* head = NULL;
    File_Info** fip = &head;

    while((d = readdir(dir))) {
        const char* name = d->d_name;

        if(*name == '.' && (name[1] == '\0' || (name[1] == '.' && name[2] == '\0'))) {
            continue;
        }

        *fip = push_array_zero(arena, File_Info, 1);
        (*fip)->file_name = push_u8_stringf(arena, "%.*s", d->d_reclen, name);

        struct stat st;
        if (fstatat(fd, name, &st, 0) == -1){
            perror("fstatat");
        }
        else{
            (*fip)->attributes = linux_file_attributes_from_struct_stat(&st);
        }

        fip = &(*fip)->next;
        result.count++;
    }
    closedir(dir);

    if(result.count > 0) {
        result.infos = fip = push_array(arena, File_Info*, result.count);

        for(File_Info* f = head;
            f != 0;
            f = f->next) {
            *fip++ = f;
        }

        qsort(result.infos, result.count, sizeof(File_Info*), (__compar_fn_t)&linux_compare_file_infos);

        for(u32 i = 0; i < result.count - 1; ++i) {
            result.infos[i]->next = result.infos[i+1];
        }
        result.infos[result.count-1]->next = NULL;
    }

    return result;
}

File_Attributes
system_quick_file_attributes(Arena* scratch, String_Const_u8 file_name){
    Temp_Memory_Block temp(scratch);
    file_name = push_string_copy(scratch, file_name);
    File_Attributes result = {};
    struct stat file_stat;
    if (stat((const char*)file_name.str, &file_stat) == 0){
        result = linux_file_attributes_from_struct_stat(&file_stat);
    }
    return(result);
}

b32
system_load_handle(Arena* , char* file_name, Plat_Handle* out){
    LINUX_FN_DEBUG("%s", file_name);
    int fd = open(file_name, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
    if (fd == -1){
        return(false);
    }
    struct stat attributes = {};
    if (fstat(fd, &attributes) != 0 || !S_ISREG(attributes.st_mode)){
        close(fd);
        return(false);
    }
    *(int*)out = fd;
    return(true);
}

File_Attributes
system_load_attributes(Plat_Handle handle){
    LINUX_FN_DEBUG();
    File_Attributes result = {};
    struct stat file_stat;
    if (fstat(*(int*)&handle, &file_stat) == 0){
        result = linux_file_attributes_from_struct_stat(&file_stat);
    }
    return(result);
}

b32
system_load_file(Plat_Handle handle, char* buffer, u32 size){
    LINUX_FN_DEBUG("%.*s", size, buffer);
    int fd = *(int*)&handle;
    int bytes_read = read(fd, buffer, size);
    if (bytes_read >= 0 && (u32)bytes_read == size) {
        return true;
    }
    return false;
}

b32
system_load_close(Plat_Handle handle){
    LINUX_FN_DEBUG();
    int fd = *(int*)&handle;
    return close(fd) == 0;
}

File_Attributes
system_save_file(Arena *scratch, char *file_name, String_Const_u8 data){
    LINUX_FN_DEBUG("%s", file_name);
    if (file_name[0] == 0 || file_name[strlen(file_name) - 1] == '/'){
        errno = EINVAL;
        perror("save");
        return(File_Attributes{});
    }

    Temp_Memory_Block temp(scratch);
    char resolved[PATH_MAX];
    char *target = file_name;
    struct stat original = {};
    const char *acl_name = "system.posix_acl_access";
    u8 *acl = 0;
    ssize_t acl_size = 0;
    b32 exists = (realpath(file_name, resolved) != 0);
    if (exists){
        target = resolved;
        if (stat(target, &original) != 0){
            perror("save");
            return(File_Attributes{});
        }
        if (!S_ISREG(original.st_mode)){
            errno = EINVAL;
            perror("save");
            return(File_Attributes{});
        }
        int fd = open(target, O_WRONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
        if (fd == -1){
            perror("save");
            return(File_Attributes{});
        }
        if (fstat(fd, &original) != 0 || !S_ISREG(original.st_mode)){
            close(fd);
            return(File_Attributes{});
        }

        acl_size = fgetxattr(fd, acl_name, 0, 0);
        if (acl_size == -1 && (errno == ENODATA || errno == EOPNOTSUPP)){
            acl_size = 0;
        }
        else if (acl_size > 0){
            acl = push_array(scratch, u8, (u64)acl_size);
            if (acl == 0){
                errno = ENOMEM;
                acl_size = -1;
            }
            else{
                ssize_t read_size = fgetxattr(fd, acl_name, acl, (size_t)acl_size);
                if (read_size != acl_size){
                    if (read_size >= 0){
                        errno = EAGAIN;
                    }
                    acl_size = -1;
                }
            }
        }
        if (acl_size == -1){
            perror("save: read access ACL");
            close(fd);
            return(File_Attributes{});
        }
        close(fd);
    }
    else if (errno != ENOENT || lstat(file_name, &original) == 0){
        perror("save");
        return(File_Attributes{});
    }

    // Keep the replacement on the same filesystem and private until it is complete.
    char *slash = strrchr(target, '/');
    i32 prefix = (slash == 0) ? 0 : (i32)(slash + 1 - target);
    char *directory = (char*)push_u8_stringf(scratch, "%.*s.5ed-save.XXXXXX", prefix, target).str;
    if (mkdtemp(directory) == 0){
        perror("save");
        return(File_Attributes{});
    }

    char *pending = (char*)push_u8_stringf(scratch, "%s/file", directory).str;
    int fd = open(pending, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, exists ? 0600 : 0666);
    b32 ok = (fd != -1);
    struct stat saved = {};
    if (ok){
        for (u64 written = 0; written < data.size;){
            size_t remaining = (size_t)Min(data.size - written, (u64)SSIZE_MAX);
            ssize_t count = write(fd, data.str + written, remaining);
            if (count == -1 && errno == EINTR){
                continue;
            }
            if (count <= 0){
                if (count == 0){
                    errno = EIO;
                }
                ok = false;
                break;
            }
            written += (u64)count;
        }

        if (ok && exists){
            ok = (fstat(fd, &saved) == 0);
            if (ok && (saved.st_uid != original.st_uid || saved.st_gid != original.st_gid)){
                ok = (fchown(fd, original.st_uid, original.st_gid) == 0);
            }
            if (ok){
                ok = (fchmod(fd, original.st_mode & 0777) == 0);
            }
            if (ok && acl_size > 0){
                ok = (fsetxattr(fd, acl_name, acl, (size_t)acl_size, 0) == 0);
            }
            else if (ok){
                // A directory default ACL may have been inherited by the temporary file.
                ok = (fremovexattr(fd, acl_name) == 0 || errno == ENODATA || errno == EOPNOTSUPP);
            }
        }
        if (ok){
            ok = (fsync(fd) == 0 && fstat(fd, &saved) == 0);
        }

        int save_error = errno;
        if (close(fd) != 0 && ok){
            ok = false;
            save_error = errno;
        }
        errno = save_error;
    }

    if (ok && exists){
        ok = (rename(pending, target) == 0);
    }
    else if (ok){
        ok = (renameat2(AT_FDCWD, pending, AT_FDCWD, target, RENAME_NOREPLACE) == 0);
    }
    if (!ok){
        perror("save");
        unlink(pending);
    }
    rmdir(directory);
    return(ok ? linux_file_attributes_from_struct_stat(&saved) : File_Attributes{});
}

u64
system_now_time(void){
    struct timespec time;
    clock_gettime(CLOCK_MONOTONIC, &time);
    return linux_us_from_timespec(time);
}

internal void
linux_schedule_step(){
    u64 now  = system_now_time();
    u64 diff = (now - linuxvars.last_step_time);

    struct itimerspec its = {};
    timerfd_gettime(linuxvars.step_timer_fd, &its);

    if (diff > frame_useconds) {
        its.it_value.tv_nsec = 1;
        timerfd_settime(linuxvars.step_timer_fd, 0, &its, NULL);
    } else {
        if (its.it_value.tv_sec == 0 && its.it_value.tv_nsec == 0){
            its.it_value.tv_nsec = (frame_useconds - diff) * 1000UL;
            timerfd_settime(linuxvars.step_timer_fd, 0, &its, NULL);
        }
    }
}

function void
linux_date_time_from_tm(Date_Time *out, struct tm *in){
    out->year = in->tm_year + 1900;
    out->mon = in->tm_mon;
    out->day = in->tm_mday - 1;
    out->hour = in->tm_hour;
    out->min = in->tm_min;
    out->sec = in->tm_sec;
    out->msec = 0;
}

function void
linux_tm_from_date_time(struct tm *out, Date_Time *in){
    out->tm_year = in->year - 1900;
    out->tm_mon = in->mon;
    out->tm_mday = in->day + 1;
    out->tm_hour = in->hour;
    out->tm_min = in->min;
    out->tm_sec = in->sec;
}

Date_Time
system_now_date_time_universal(void){
    time_t now_time = time(0);
    struct tm *now_tm = gmtime(&now_time);
    Date_Time result = {};
    linux_date_time_from_tm(&result, now_tm);
    return(result);
}

Date_Time
system_local_date_time_from_universal(Date_Time* date_time){
    struct tm univ_tm = {};
    linux_tm_from_date_time(&univ_tm, date_time);
    time_t utc_time = timegm(&univ_tm);
    struct tm *local_tm = localtime(&utc_time);
    Date_Time result = {};
    linux_date_time_from_tm(&result, local_tm);
    return(result);
}

Plat_Handle
system_wake_up_timer_create(void){
    LINUX_FN_DEBUG();
    Linux_Object* object = linux_alloc_object(LinuxObjectKind_Timer);
    dll_insert(&linuxvars.timer_objects, &object->node);

    object->timer.fd = -1;
    object->timer.epoll_tag = EPOLL_USER_TIMER;
    return object_to_handle(object);
}

void
system_wake_up_timer_set(Plat_Handle handle, u32 time_milliseconds){
    Linux_Object* object = handle_to_object(handle);
    if (object->kind == LinuxObjectKind_Timer){
        if(object->timer.fd == -1) {
            object->timer.fd = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC);

            struct epoll_event ev;
            ev.events = EPOLLIN | EPOLLET | EPOLLONESHOT;
            ev.data.ptr = &object->timer.epoll_tag;
            epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, object->timer.fd, &ev);
        }

        struct itimerspec it = {};
        it.it_value.tv_sec = time_milliseconds / 1000;
        it.it_value.tv_nsec = (time_milliseconds % 1000) * UINT64_C(1000000);
        timerfd_settime(object->timer.fd, 0, &it, NULL);
    }

}

void
system_signal_step(u32 ){
    LINUX_FN_DEBUG("%d", code);
    linux_schedule_step();
}

void
system_sleep(u64 microseconds){
    struct timespec requested;
    struct timespec remaining;
    u64 seconds = microseconds / Million(1);
    requested.tv_sec = seconds;
    requested.tv_nsec = (microseconds - seconds * Million(1)) * Thousand(1);
    nanosleep(&requested, &remaining);
}

b32
system_cli_call(Arena*, char *path, char **argv, CLI_Handles *cli_out){
    LINUX_FN_DEBUG("%s / %s", path, argv[0]);
    int fds[2];
    if (pipe2(fds, O_CLOEXEC) != 0){
        perror("system_cli_call: pipe");
        return(false);
    }

    Linux_Spawn host = {};
    b32 on_host = linux_spawn_on_host();
    if (on_host){
        char *no_sets[] = {0};
        if (!linux_spawn_prepare(&host, path, argv, no_sets, 0, false)){
            close(fds[0]);
            close(fds[1]);
            return(false);
        }
        argv = host.argv;
    }

    // 5ed ignores SIGPIPE (see linux_ignore_sigpipe) and an ignored signal stays ignored across exec,
    // so give the command the default SIGPIPE action and an empty signal mask.
    posix_spawnattr_t attr;
    int error = posix_spawnattr_init(&attr);
    if (error == 0){
        sigset_t defaults;
        sigemptyset(&defaults);
        sigaddset(&defaults, SIGPIPE);
        sigset_t none;
        sigemptyset(&none);
        posix_spawnattr_setsigdefault(&attr, &defaults);
        posix_spawnattr_setsigmask(&attr, &none);
        error = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
    }
    posix_spawn_file_actions_t actions;
    if (error == 0){
        error = posix_spawn_file_actions_init(&actions);
    }
    pid_t pid = 0;
    if (error == 0){
        if (!on_host){
            error = posix_spawn_file_actions_addchdir_np(&actions, path);
        }
        if (error == 0){
            error = posix_spawn_file_actions_adddup2(&actions, fds[1], STDOUT_FILENO);
        }
        if (error == 0){
            error = posix_spawn_file_actions_adddup2(&actions, fds[1], STDERR_FILENO);
        }
#if defined(__GLIBC__) && (__GLIBC__ > 2 || (__GLIBC__ == 2 && __GLIBC_MINOR__ >= 34))
        if (error == 0){
            error = posix_spawn_file_actions_addclosefrom_np(&actions, STDERR_FILENO + 1);
        }
#endif
        if (error == 0){
            error = posix_spawnp(&pid, argv[0], &actions, &attr, argv, environ);
        }
        posix_spawn_file_actions_destroy(&actions);
    }
    posix_spawnattr_destroy(&attr);
    if (on_host){
        linux_spawn_release(&host);
    }
    close(fds[1]);
    if (error != 0){
        close(fds[0]);
        errno = error;
        perror("system_cli_call: spawn");
        return(false);
    }

    *(pid_t*)&cli_out->proc = pid;
    *(int*)&cli_out->out_read = fds[0];
    *(int*)&cli_out->out_write = -1;

    struct epoll_event event = {};
    event.events = EPOLLIN | EPOLLET;
    event.data.ptr = &epoll_tag_cli_pipe;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, fds[0], &event);
    return(true);
}

void
system_cli_begin_update(CLI_Handles* ){
}

b32
system_cli_update_step(CLI_Handles* cli, char* dest, u32 max, u32* amount){
    LINUX_FN_DEBUG();
    int pipe_read_fd = *(int*)&cli->out_read;

    // poll, not select: FD_SET on a descriptor at or above FD_SETSIZE (1024) writes past the fd_set.
    struct pollfd fds = {};
    fds.fd = pipe_read_fd;
    fds.events = POLLIN;

    size_t space_left = max;
    char* ptr = dest;

    while (space_left > 0 && poll(&fds, 1, 0) == 1){
        ssize_t num = read(pipe_read_fd, ptr, space_left);
        if (num == -1){
            if (errno == EINTR){
                continue;
            }
            perror("system_cli_update_step: read");
            break;
        } else if (num == 0){
            break;
        } else {
            ptr += num;
            space_left -= num;
        }
    }

    *amount = (ptr - dest);
    return((ptr - dest) > 0);
}

b32
system_cli_end_update(CLI_Handles* cli){
    LINUX_FN_DEBUG();
    pid_t pid = *(pid_t*)&cli->proc;
    b32 close_me = false;

    int status;
    if (pid && waitpid(pid, &status, WNOHANG) > 0){
        cli->exit = WEXITSTATUS(status);

        close_me = true;
        close(*(int*)&cli->out_read);
        close(*(int*)&cli->out_write);
    }

    return(close_me);
}

f32
system_get_screen_scale_factor(void){
    LINUX_FN_DEBUG();
    return(window_get_scale());
}

System_Thread
system_thread_launch(Thread_Function* proc, void* ptr){
    LINUX_FN_DEBUG();
    System_Thread result = {};

    Linux_Object* thread_info = linux_alloc_object(LinuxObjectKind_Thread);
    thread_info->thread.proc = proc;
    thread_info->thread.ptr = ptr;

    pthread_attr_t thread_attr;
    pthread_attr_init(&thread_attr);
    int create_result = pthread_create(
                                       &thread_info->thread.pthread,
                                       &thread_attr,
                                       linux_thread_proc_start,
                                       thread_info);

    pthread_attr_destroy(&thread_attr);

    if (create_result == 0) {
        static_assert(sizeof(Linux_Object*) <= sizeof(System_Thread), "Linux_Object doesn't fit inside System_Thread");
        result = object_to_handle(thread_info);
        return result;
    }

    return result;
}

i32
system_thread_get_id(void){
    pid_t id = syscall(__NR_gettid);
    return id;
}

void
system_acquire_global_frame_mutex(Thread_Context* tctx){
    if (tctx->kind == ThreadKind_AsyncTasks ||
        tctx->kind == ThreadKind_Main){
        system_mutex_acquire(linuxvars.global_frame_mutex);
    }
}

void
system_release_global_frame_mutex(Thread_Context* tctx){
    if (tctx->kind == ThreadKind_AsyncTasks ||
        tctx->kind == ThreadKind_Main){
        system_mutex_release(linuxvars.global_frame_mutex);
    }
}

System_Mutex
system_mutex_make(void){
    System_Mutex result = {};
    Linux_Object* object = linux_alloc_object(LinuxObjectKind_Mutex);
    pthread_mutexattr_t attr;
    pthread_mutexattr_init(&attr);
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE);
    pthread_mutex_init(&object->mutex, &attr);
    result = object_to_handle(object);
    return result;
}

void
system_mutex_acquire(System_Mutex mutex){
    Linux_Object* object = handle_to_object(mutex);
    Assert(object->kind == LinuxObjectKind_Mutex);
    pthread_mutex_lock(&object->mutex);
}

void
system_mutex_release(System_Mutex mutex){
    Linux_Object* object = handle_to_object(mutex);
    Assert(object->kind == LinuxObjectKind_Mutex);
    pthread_mutex_unlock(&object->mutex);
}

System_Condition_Variable
system_condition_variable_make(void){
    System_Condition_Variable result = {};
    Linux_Object* object = linux_alloc_object(LinuxObjectKind_ConditionVariable);
    pthread_cond_init(&object->condition_variable, NULL);
    result = object_to_handle(object);
    return result;
}

void
system_condition_variable_wait(System_Condition_Variable cv, System_Mutex mutex){
    Linux_Object* cv_object = handle_to_object(cv);
    Linux_Object* mutex_object = handle_to_object(mutex);
    Assert(cv_object->kind == LinuxObjectKind_ConditionVariable);
    Assert(mutex_object->kind == LinuxObjectKind_Mutex);
    pthread_cond_wait(&cv_object->condition_variable, &mutex_object->mutex);
}

void
system_condition_variable_signal(System_Condition_Variable cv){
    Linux_Object* object = handle_to_object(cv);
    Assert(object->kind == LinuxObjectKind_ConditionVariable);
    pthread_cond_signal(&object->condition_variable);
}

#define MEMORY_PREFIX_SIZE 64

void*
system_memory_allocate(u64 size, String_Const_u8 location){

    static_assert(MEMORY_PREFIX_SIZE >= sizeof(Memory_Annotation_Node), "MEMORY_PREFIX_SIZE is not enough to contain Memory_Annotation_Node");
    u64 adjusted_size = size + MEMORY_PREFIX_SIZE;

    Assert(adjusted_size > size);

    const int prot  = PROT_READ | PROT_WRITE;
    const int flags = MAP_PRIVATE | MAP_ANONYMOUS;

    void* result = mmap(NULL, adjusted_size, prot, flags, -1, 0);

    if(result == MAP_FAILED) {
        perror("mmap");
        return NULL;
    }

    Linux_Memory_Tracker_Node* node = (Linux_Memory_Tracker_Node*)result;
    node->location = location;
    node->size = size;

    pthread_mutex_lock(&linuxvars.memory_tracker_mutex);
    zdll_push_back(linuxvars.memory_tracker_head, linuxvars.memory_tracker_tail, node);
    linuxvars.memory_tracker_count++;
    pthread_mutex_unlock(&linuxvars.memory_tracker_mutex);

    return (u8*)result + MEMORY_PREFIX_SIZE;
}

void
system_memory_free(void* ptr, u64 size){
    u64 adjusted_size = size + MEMORY_PREFIX_SIZE;
    Linux_Memory_Tracker_Node* node = (Linux_Memory_Tracker_Node*)((u8*)ptr - MEMORY_PREFIX_SIZE);

    pthread_mutex_lock(&linuxvars.memory_tracker_mutex);
    zdll_remove(linuxvars.memory_tracker_head, linuxvars.memory_tracker_tail, node);
    linuxvars.memory_tracker_count--;
    pthread_mutex_unlock(&linuxvars.memory_tracker_mutex);

    if(munmap(node, adjusted_size) == -1) {
        perror("munmap");
    }
}

Memory_Annotation
system_memory_annotation(Arena* arena){
    LINUX_FN_DEBUG();

    Memory_Annotation result;
    Memory_Annotation_Node** ptr = &result.first;

    pthread_mutex_lock(&linuxvars.memory_tracker_mutex);

    for(Linux_Memory_Tracker_Node* node = linuxvars.memory_tracker_head; node; node = node->next) {
        *ptr = push_array(arena, Memory_Annotation_Node, 1);
        (*ptr)->location = node->location;
        (*ptr)->size = node->size;
        (*ptr)->address = (u8*)node + MEMORY_PREFIX_SIZE;
        ptr = &(*ptr)->next;
        result.count++;
    }

    pthread_mutex_unlock(&linuxvars.memory_tracker_mutex);

    *ptr = NULL;
    result.last = CastFromMember(Memory_Annotation_Node, next, ptr);

    return result;
}

void
system_show_mouse_cursor(i32 show){
    LINUX_FN_DEBUG("%d", show);

    linuxvars.cursor_show = show;

    window_show_cursor(show);
}

b32
system_set_fullscreen(b32 full_screen){
    return(window_set_fullscreen(full_screen));
}

b32
system_is_fullscreen(void){
    return(window_is_fullscreen());
}

Input_Modifier_Set
system_get_keyboard_modifiers(Arena* arena){
    return(copy_modifier_set(arena, &linuxvars.input.pers.modifiers));
}

void
system_set_key_mode(Key_Mode mode){
    linuxvars.key_mode = mode;
}
