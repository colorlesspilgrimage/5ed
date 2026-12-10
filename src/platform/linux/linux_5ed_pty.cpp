function void
linux_child_write(int fd, const char *text){
    size_t size = 0;
    for (; text[size] != 0; size += 1);
    ssize_t ignored = write(fd, text, size);
    (void)ignored;
}

function void
linux_child_write_error(Linux_Spawn *spawn, int fd, const char *prefix, int code){
    linux_child_write(fd, prefix);
    const char *text = "unknown error";
    for (i32 i = 0; i < spawn->error_count; i += 1){
        if (spawn->errors[i].code == code){
            text = spawn->errors[i].text;
        }
    }
    linux_child_write(fd, text);
    linux_child_write(fd, "\r\n");
}

b32
system_pty_open(char *cwd, char **argv, char **extra_env, i32 cols, i32 rows, Pty_Handles *out){
    LINUX_FN_DEBUG("%s %s", cwd, argv[0]);
    int master = posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC);
    if (master == -1){
        perror("system_pty_open: posix_openpt");
        return(false);
    }
    if (grantpt(master) == -1 || unlockpt(master) == -1){
        perror("system_pty_open: grantpt/unlockpt");
        close(master);
        return(false);
    }
    char slave_name[128];
    if (ptsname_r(master, slave_name, sizeof(slave_name)) != 0){
        perror("system_pty_open: ptsname_r");
        close(master);
        return(false);
    }
    struct winsize size = {};
    size.ws_col = (unsigned short)cols;
    size.ws_row = (unsigned short)rows;
    ioctl(master, TIOCSWINSZ, &size);

    Linux_Spawn spawn = {};
    char *term_sets[] = {(char*)"TERM=xterm-256color", (char*)"COLORTERM=truecolor", (char*)"TERM_PROGRAM", 0};
    if (!linux_spawn_prepare(&spawn, cwd, argv, term_sets, extra_env, true)){
        close(master);
        return(false);
    }

    pid_t pid = fork();
    if (pid == -1){
        perror("system_pty_open: fork");
        linux_spawn_release(&spawn);
        close(master);
        return(false);
    }
    if (pid == 0){
        setsid();
        int slave = open(slave_name, spawn.host ? (O_RDWR | O_NOCTTY) : O_RDWR);
        if (slave == -1){
            _exit(127);
        }
        if (!spawn.host){
            ioctl(slave, TIOCSCTTY, 0);
        }
        dup2(slave, STDIN_FILENO);
        dup2(slave, STDOUT_FILENO);
        dup2(slave, STDERR_FILENO);
        if (slave > STDERR_FILENO){
            close(slave);
        }
        linux_child_close_from(&spawn, STDERR_FILENO + 1);
        signal(SIGPIPE, SIG_DFL);
        sigset_t none;
        sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, 0);
        if (spawn.chdir_to != 0 && spawn.chdir_to[0] != 0 && chdir(spawn.chdir_to) == -1){
            linux_child_write_error(&spawn, STDERR_FILENO, spawn.cwd_prefix, errno);
            _exit(127);
        }
        int code = linux_child_exec(&spawn);
        linux_child_write_error(&spawn, STDERR_FILENO, spawn.run_prefix, code);
        _exit(127);
    }
    linux_spawn_release(&spawn);

    int flags = fcntl(master, F_GETFL);
    fcntl(master, F_SETFL, flags | O_NONBLOCK);

    out->master = master;
    out->pid = pid;
    out->exit_code = 0;
    out->exited = false;
    out->pidfd = (int)syscall(SYS_pidfd_open, pid, 0);

    struct epoll_event e = {};
    e.events = EPOLLIN | EPOLLET;
    e.data.ptr = &epoll_tag_cli_pipe;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, master, &e);
    if (out->pidfd != -1){
        e.events = EPOLLIN | EPOLLET;
        epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, out->pidfd, &e);
    }
    return(true);
}

u32
system_pty_read(Pty_Handles *pty, u8 *dest, u32 max){
    if (pty->master == -1){
        return(0);
    }
    u32 total = 0;
    while (total < max){
        ssize_t got = read(pty->master, dest + total, max - total);
        if (got > 0){
            total += (u32)got;
        }
        else if (got == 0){
            break;
        }
        else if (errno == EINTR){
            continue;
        }
        else{
            break;
        }
    }
    return(total);
}

u32
system_pty_write(Pty_Handles *pty, u8 *data, u32 n){
    if (pty->master == -1){
        return(0);
    }
    u32 total = 0;
    while (total < n){
        ssize_t put = write(pty->master, data + total, n - total);
        if (put > 0){
            total += (u32)put;
        }
        else if (put == -1 && errno == EINTR){
            continue;
        }
        else{
            break;
        }
    }
    return(total);
}

void
system_pty_resize(Pty_Handles *pty, i32 cols, i32 rows){
    if (pty->master == -1){
        return;
    }
    struct winsize size = {};
    size.ws_col = (unsigned short)cols;
    size.ws_row = (unsigned short)rows;
    ioctl(pty->master, TIOCSWINSZ, &size);
}

b32
system_pty_poll_exit(Pty_Handles *pty){
    if (pty->exited){
        return(true);
    }
    if (pty->pid > 0){
        int status = 0;
        pid_t got = waitpid(pty->pid, &status, WNOHANG);
        if (got == pty->pid){
            pty->exited = true;
            if (WIFEXITED(status)){
                pty->exit_code = WEXITSTATUS(status);
            }
            else if (WIFSIGNALED(status)){
                pty->exit_code = 128 + WTERMSIG(status);
            }
        }
    }
    return(pty->exited);
}

void
system_pty_close(Pty_Handles *pty){
    if (pty->master != -1){
        epoll_ctl(linuxvars.epoll, EPOLL_CTL_DEL, pty->master, 0);
        close(pty->master);
        pty->master = -1;
    }
    if (pty->pidfd != -1){
        epoll_ctl(linuxvars.epoll, EPOLL_CTL_DEL, pty->pidfd, 0);
        close(pty->pidfd);
        pty->pidfd = -1;
    }
    if (pty->pid > 0 && !system_pty_poll_exit(pty)){
        kill(-pty->pid, SIGHUP);
        kill(pty->pid, SIGHUP);
        kill(pty->pid, SIGCONT);
        for (i32 i = 0; i < 40 && !system_pty_poll_exit(pty); i += 1){
            struct timespec ts = {0, 5000000};
            nanosleep(&ts, 0);
        }
        if (!pty->exited){
            kill(-pty->pid, SIGKILL);
            kill(pty->pid, SIGKILL);
            int status = 0;
            waitpid(pty->pid, &status, 0);
            pty->exited = true;
            pty->exit_code = 128 + SIGKILL;
        }
    }
    pty->pid = 0;
}
