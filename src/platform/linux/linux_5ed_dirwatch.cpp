#include <sys/inotify.h>
#include <dirent.h>
#include <sys/stat.h>

#define DIRWATCH_MAX_DIRS 4096
#define DIRWATCH_MAX_DEPTH 32
#define DIRWATCH_MAX_FILE_SIZE (2*1024*1024)

function b32
dirwatch_skip_name(char *name){
    return(name[0] == '.' || strcmp(name, "node_modules") == 0 || strcmp(name, "__pycache__") == 0);
}

function b32
dirwatch_is_text_file(char *path, char *name){
    size_t length = strlen(name);
    if (name[0] == '.' || (length > 0 && name[length - 1] == '~')){
        return(false);
    }
    struct stat st = {};
    if (lstat(path, &st) != 0 || !S_ISREG(st.st_mode) || st.st_size > DIRWATCH_MAX_FILE_SIZE){
        return(false);
    }
    int fd = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
    if (fd == -1){
        return(false);
    }
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_size > DIRWATCH_MAX_FILE_SIZE){
        close(fd);
        return(false);
    }
    char head[8192];
    ssize_t got = read(fd, head, sizeof(head));
    close(fd);
    if (got < 0){
        return(false);
    }
    return(memchr(head, 0, (size_t)got) == 0);
}

function void
dirwatch_push_pending(Dir_Watch *watch, char *path){
    if (watch->pending_first > 0 && watch->pending_first == watch->pending_count){
        watch->pending_first = 0;
        watch->pending_count = 0;
    }
    if (watch->pending_count == watch->pending_cap){
        i32 cap = (watch->pending_cap == 0) ? 64 : watch->pending_cap*2;
        watch->pending = (char**)realloc(watch->pending, sizeof(char*)*(size_t)cap);
        watch->pending_cap = cap;
    }
    watch->pending[watch->pending_count] = strdup(path);
    watch->pending_count += 1;
}

function void
dirwatch_add(Dir_Watch *watch, char *path, i32 depth, b32 report_files){
    if (watch->count >= DIRWATCH_MAX_DIRS){
        watch->truncated = true;
        return;
    }
    int wd = inotify_add_watch(watch->fd, path, IN_CLOSE_WRITE | IN_MOVED_TO | IN_CREATE | IN_ONLYDIR);
    if (wd < 0){
        return;
    }
    if (watch->count == watch->cap){
        i32 cap = (watch->cap == 0) ? 64 : watch->cap*2;
        watch->wds = (i32*)realloc(watch->wds, sizeof(i32)*(size_t)cap);
        watch->dirs = (char**)realloc(watch->dirs, sizeof(char*)*(size_t)cap);
        watch->cap = cap;
    }
    for (i32 i = 0; i < watch->count; i += 1){
        if (watch->wds[i] == wd){
            free(watch->dirs[i]);
            watch->dirs[i] = strdup(path);
            return;
        }
    }
    watch->wds[watch->count] = wd;
    watch->dirs[watch->count] = strdup(path);
    watch->count += 1;

    DIR *dir = opendir(path);
    if (dir == 0){
        return;
    }
    for (struct dirent *entry = readdir(dir); entry != 0; entry = readdir(dir)){
        char *name = entry->d_name;
        if (strcmp(name, ".") == 0 || strcmp(name, "..") == 0){
            continue;
        }
        char full[4096];
        if (snprintf(full, sizeof(full), "%s/%s", path, name) >= (int)sizeof(full)){
            continue;
        }
        struct stat st = {};
        if (lstat(full, &st) != 0){
            continue;
        }
        if (S_ISDIR(st.st_mode)){
            if (!dirwatch_skip_name(name) && depth < watch->max_depth){
                dirwatch_add(watch, full, depth + 1, report_files);
            }
        }
        else if (report_files && dirwatch_is_text_file(full, name)){
            dirwatch_push_pending(watch, full);
        }
    }
    closedir(dir);
}

function void
system_dirwatch_free_lists(Dir_Watch *watch){
    for (i32 i = 0; i < watch->count; i += 1){
        free(watch->dirs[i]);
    }
    for (i32 i = watch->pending_first; i < watch->pending_count; i += 1){
        free(watch->pending[i]);
    }
    free(watch->wds);
    free(watch->dirs);
    free(watch->pending);
}

b32
system_dirwatch_open_depth(char *root, i32 max_depth, Dir_Watch *out){
    block_zero_struct(out);
    out->max_depth = (max_depth > DIRWATCH_MAX_DEPTH)?DIRWATCH_MAX_DEPTH:max_depth;
    out->fd = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    if (out->fd < 0){
        block_zero_struct(out);
        return(false);
    }
    dirwatch_add(out, root, 0, false);
    if (out->count == 0){
        close(out->fd);
        system_dirwatch_free_lists(out);
        block_zero_struct(out);
        return(false);
    }
    out->active = true;
    struct epoll_event e = {};
    e.events = EPOLLIN | EPOLLET;
    e.data.ptr = &epoll_tag_cli_pipe;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, out->fd, &e);
    return(true);
}

b32
system_dirwatch_open(char *root, Dir_Watch *out){
    return(system_dirwatch_open_depth(root, DIRWATCH_MAX_DEPTH, out));
}

b32
system_dirwatch_next(Dir_Watch *watch, char *path, u32 max){
    if (!watch->active){
        return(false);
    }
    for (;;){
        if (watch->pending_first < watch->pending_count){
            char *next = watch->pending[watch->pending_first];
            watch->pending_first += 1;
            b32 fits = (strlen(next) < max);
            if (fits){
                strcpy(path, next);
            }
            free(next);
            if (fits){
                return(true);
            }
            continue;
        }
        if (watch->buf_pos >= watch->buf_size){
            ssize_t got = read(watch->fd, watch->buf, sizeof(watch->buf));
            if (got <= 0){
                if (got < 0 && errno == EINTR){
                    continue;
                }
                return(false);
            }
            watch->buf_size = got;
            watch->buf_pos = 0;
        }
        struct inotify_event *event = (struct inotify_event*)(watch->buf + watch->buf_pos);
        watch->buf_pos += (i64)(sizeof(struct inotify_event) + event->len);
        char *dir = 0;
        for (i32 i = 0; i < watch->count; i += 1){
            if (watch->wds[i] == event->wd){
                dir = watch->dirs[i];
                break;
            }
        }
        if (dir == 0 || event->len == 0){
            continue;
        }
        char full[4096];
        if (snprintf(full, sizeof(full), "%s/%s", dir, event->name) >= (int)sizeof(full)){
            continue;
        }
        if ((event->mask & IN_ISDIR) != 0){
            if ((event->mask & (IN_CREATE | IN_MOVED_TO)) != 0 && !dirwatch_skip_name(event->name) && watch->max_depth > 0){
                dirwatch_add(watch, full, 1, true);
            }
        }
        else if ((event->mask & (IN_CLOSE_WRITE | IN_MOVED_TO)) != 0 &&
                 dirwatch_is_text_file(full, event->name)){
            if (strlen(full) < max){
                strcpy(path, full);
                return(true);
            }
        }
    }
}

void
system_dirwatch_close(Dir_Watch *watch){
    if (watch->active){
        close(watch->fd);
    }
    system_dirwatch_free_lists(watch);
    block_zero_struct(watch);
}
