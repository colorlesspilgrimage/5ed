// Programs on a pseudo terminal, for the agent panes. The program thinks it has a terminal;
// the custom layer feeds what it writes to the terminal emulator (base/5ed_term.cpp).
// The master side is non-blocking and is in the main epoll set, so output wakes a step.
// So does the program's exit, through a pidfd where the kernel has them.

// Starts argv[0] (looked up in PATH) in directory cwd, with the environment of this process
// plus extra_env, a null terminated list of "NAME=value". Returns false and sets nothing if it
// cannot make the terminal. If the program cannot be run, the child writes why on the terminal and
// exits with 127, so the user sees it in the pane.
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
    
    pid_t pid = fork();
    if (pid == -1){
        perror("system_pty_open: fork");
        close(master);
        return(false);
    }
    if (pid == 0){
        setsid();
        int slave = open(slave_name, O_RDWR);
        if (slave == -1){
            _exit(127);
        }
        ioctl(slave, TIOCSCTTY, 0);
        dup2(slave, STDIN_FILENO);
        dup2(slave, STDOUT_FILENO);
        dup2(slave, STDERR_FILENO);
        if (slave > STDERR_FILENO){
            close(slave);
        }
        // Everything else we hold, the X connection and the pipes of other programs, is not the child's.
        for (int fd = STDERR_FILENO + 1; fd < 1024; fd += 1){
            close(fd);
        }
        signal(SIGPIPE, SIG_DFL);
        sigset_t none;
        sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, 0);
        setenv("TERM", "xterm-256color", 1);
        setenv("COLORTERM", "truecolor", 1);
        unsetenv("TERM_PROGRAM");
        for (int i = 0; extra_env != 0 && extra_env[i] != 0; i += 1){
            putenv(extra_env[i]);
        }
        if (cwd != 0 && cwd[0] != 0 && chdir(cwd) == -1){
            fprintf(stderr, "5ed: cannot change to %s: %s\r\n", cwd, strerror(errno));
            _exit(127);
        }
        execvp(argv[0], argv);
        fprintf(stderr, "5ed: cannot run %s: %s\r\n", argv[0], strerror(errno));
        _exit(127);
    }
    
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

// Reads what the program has written, at most max bytes, without waiting.
// When this returns max, there may be more: the epoll event is edge triggered.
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
            // EAGAIN: nothing more. EIO: the program and everything it started closed the terminal.
            break;
        }
    }
    return(total);
}

// Writes without waiting. Returns how many bytes it took, which is less than n when the
// terminal is full, so the caller keeps the rest and tries again.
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

// True once the program has exited, and then exit_code is set: its code, or 128 plus the signal.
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

// Hangs up the terminal, which asks the program to quit, and waits a moment for it.
// A program that ignores that is killed. Nothing is left running or as a zombie.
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
