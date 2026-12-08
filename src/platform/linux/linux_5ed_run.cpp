// Runs a program to its end and returns what it wrote: for the git panel, which runs `git`
// and reads its output. The program has no terminal: its standard input is a pipe holding
// `input` (or /dev/null), its output and error are pipes. A program that does not end within
// the time limit is killed, so a command can never block the editor for long.

function double
run_now_seconds(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return((double)ts.tv_sec + (double)ts.tv_nsec*1e-9);
}

function void
run_set_nonblocking(int fd){
    int flags = fcntl(fd, F_GETFL);
    if (flags != -1){
        fcntl(fd, F_SETFL, flags | O_NONBLOCK);
    }
}

// Runs argv[0] (looked up in PATH) in directory cwd, with the environment of this process plus
// extra_env, a null terminated list of "NAME=value" (it can be null). Writes at most out_max
// bytes of its output to out and at most err_max bytes of its error output to err (either can be
// null); more is read and dropped, so the program never blocks on a full pipe. *out_size and
// *err_size get the sizes. *exit_code gets its exit status, or 128 plus the signal. Returns
// RUN_OK, RUN_CANNOT_START (no pipe, no fork, or the program or directory does not exist: then
// *exit_code is 127) or RUN_TIMEOUT (the program was killed after timeout_ms).
i32
system_run_capture(char *cwd, char **argv, char **extra_env,
                   u8 *input, u64 input_size,
                   u8 *out, u64 out_max, u64 *out_size,
                   u8 *err, u64 err_max, u64 *err_size,
                   i32 *exit_code, i32 timeout_ms){
    u64 out_got = 0;
    u64 err_got = 0;
    *out_size = 0;
    if (err_size != 0){
        *err_size = 0;
    }
    *exit_code = 127;
    
    int in_pipe[2] = {-1, -1};
    int out_pipe[2] = {-1, -1};
    int err_pipe[2] = {-1, -1};
    int report[2] = {-1, -1}; // the child writes errno here when exec fails; it closes on exec
    if (pipe2(out_pipe, O_CLOEXEC) == -1 || pipe2(err_pipe, O_CLOEXEC) == -1 ||
        pipe2(report, O_CLOEXEC) == -1 || (input_size > 0 && pipe2(in_pipe, O_CLOEXEC) == -1)){
        int fds[8] = {in_pipe[0], in_pipe[1], out_pipe[0], out_pipe[1], err_pipe[0], err_pipe[1], report[0], report[1]};
        for (int i = 0; i < 8; i += 1){
            if (fds[i] != -1){
                close(fds[i]);
            }
        }
        return(RUN_CANNOT_START);
    }
    
    pid_t pid = fork();
    if (pid == -1){
        int fds[8] = {in_pipe[0], in_pipe[1], out_pipe[0], out_pipe[1], err_pipe[0], err_pipe[1], report[0], report[1]};
        for (int i = 0; i < 8; i += 1){
            if (fds[i] != -1){
                close(fds[i]);
            }
        }
        return(RUN_CANNOT_START);
    }
    if (pid == 0){
        setpgid(0, 0); // its own group, so a timeout can end the program and what it started
        int devnull = -1;
        if (input_size > 0){
            dup2(in_pipe[0], STDIN_FILENO);
        }
        else{
            devnull = open("/dev/null", O_RDONLY);
            if (devnull != -1){
                dup2(devnull, STDIN_FILENO);
            }
        }
        dup2(out_pipe[1], STDOUT_FILENO);
        dup2(err_pipe[1], STDERR_FILENO);
        // The pipes are close on exec, and the dup2 copies are not. Close what else we hold
        // (the X connection, pipes of other programs) from the descriptor after the report.
        for (int fd = STDERR_FILENO + 1; fd < 1024; fd += 1){
            if (fd != report[1]){
                close(fd);
            }
        }
        signal(SIGPIPE, SIG_DFL);
        sigset_t none;
        sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, 0);
        for (int i = 0; extra_env != 0 && extra_env[i] != 0; i += 1){
            putenv(extra_env[i]);
        }
        if (cwd != 0 && cwd[0] != 0 && chdir(cwd) == -1){
            int e = errno;
            ssize_t ignored = write(report[1], &e, sizeof(e));
            (void)ignored;
            _exit(127);
        }
        execvp(argv[0], argv);
        int e = errno;
        ssize_t ignored = write(report[1], &e, sizeof(e));
        (void)ignored;
        _exit(127);
    }
    close(out_pipe[1]);
    close(err_pipe[1]);
    close(report[1]);
    if (input_size > 0){
        close(in_pipe[0]);
        run_set_nonblocking(in_pipe[1]);
    }
    run_set_nonblocking(out_pipe[0]);
    run_set_nonblocking(err_pipe[0]);
    
    // A write to a program that does not read its input must not end the editor.
    struct sigaction ignore_pipe = {};
    struct sigaction old_pipe = {};
    ignore_pipe.sa_handler = SIG_IGN;
    sigemptyset(&ignore_pipe.sa_mask);
    sigaction(SIGPIPE, &ignore_pipe, &old_pipe);
    
    u64 input_sent = 0;
    int in_fd = (input_size > 0) ? in_pipe[1] : -1;
    int out_fd = out_pipe[0];
    int err_fd = err_pipe[0];
    double end = run_now_seconds() + (double)timeout_ms*0.001;
    b32 timed_out = false;
    
    while (out_fd != -1 || err_fd != -1 || in_fd != -1){
        double left = end - run_now_seconds();
        if (left <= 0.0){
            timed_out = true;
            break;
        }
        struct pollfd fds[3];
        int n = 0;
        int out_index = -1;
        int err_index = -1;
        int in_index = -1;
        if (out_fd != -1){
            out_index = n;
            fds[n].fd = out_fd;
            fds[n].events = POLLIN;
            fds[n].revents = 0;
            n += 1;
        }
        if (err_fd != -1){
            err_index = n;
            fds[n].fd = err_fd;
            fds[n].events = POLLIN;
            fds[n].revents = 0;
            n += 1;
        }
        if (in_fd != -1){
            in_index = n;
            fds[n].fd = in_fd;
            fds[n].events = POLLOUT;
            fds[n].revents = 0;
            n += 1;
        }
        int wait_ms = (int)Min(left*1000.0 + 1.0, 1000.0);
        int ready = poll(fds, n, wait_ms);
        if (ready < 0){
            if (errno == EINTR){
                continue;
            }
            break;
        }
        if (out_index >= 0 && fds[out_index].revents != 0){
            u8 buffer[8192];
            ssize_t got = read(out_fd, buffer, sizeof(buffer));
            if (got > 0){
                u64 room = (out_got < out_max) ? out_max - out_got : 0;
                u64 take = Min((u64)got, room);
                if (take > 0 && out != 0){
                    block_copy(out + out_got, buffer, take);
                    out_got += take;
                }
            }
            else if (got == 0 || (errno != EAGAIN && errno != EINTR)){
                close(out_fd);
                out_fd = -1;
            }
        }
        if (err_index >= 0 && fds[err_index].revents != 0){
            u8 buffer[8192];
            ssize_t got = read(err_fd, buffer, sizeof(buffer));
            if (got > 0){
                u64 room = (err_got < err_max) ? err_max - err_got : 0;
                u64 take = Min((u64)got, room);
                if (take > 0 && err != 0){
                    block_copy(err + err_got, buffer, take);
                    err_got += take;
                }
            }
            else if (got == 0 || (errno != EAGAIN && errno != EINTR)){
                close(err_fd);
                err_fd = -1;
            }
        }
        if (in_index >= 0 && fds[in_index].revents != 0){
            ssize_t put = write(in_fd, input + input_sent, (size_t)(input_size - input_sent));
            if (put > 0){
                input_sent += (u64)put;
            }
            else if (put < 0 && errno != EAGAIN && errno != EINTR){
                input_sent = input_size; // the program does not read it: stop
            }
            if (input_sent >= input_size){
                close(in_fd);
                in_fd = -1;
            }
        }
    }
    if (timed_out){
        kill(-pid, SIGKILL);
        kill(pid, SIGKILL);
    }
    if (in_fd != -1){
        close(in_fd);
    }
    if (out_fd != -1){
        close(out_fd);
    }
    if (err_fd != -1){
        close(err_fd);
    }
    
    sigaction(SIGPIPE, &old_pipe, 0);
    
    int status = 0;
    for (;;){
        pid_t r = waitpid(pid, &status, 0);
        if (r == -1 && errno == EINTR){
            continue;
        }
        break;
    }
    int child_errno = 0;
    ssize_t report_got = read(report[0], &child_errno, sizeof(child_errno));
    close(report[0]);
    
    *out_size = out_got;
    if (err_size != 0){
        *err_size = err_got;
    }
    if (timed_out){
        *exit_code = 128 + SIGKILL;
        return(RUN_TIMEOUT);
    }
    if (report_got == (ssize_t)sizeof(child_errno)){
        *exit_code = 127;
        return(RUN_CANNOT_START);
    }
    if (WIFEXITED(status)){
        *exit_code = WEXITSTATUS(status);
    }
    else if (WIFSIGNALED(status)){
        *exit_code = 128 + WTERMSIG(status);
    }
    return(RUN_OK);
}

////////////////////////////////
// A program run on a thread of its own, for the commands that can take long (git push, git
// fetch): the editor goes on while it runs and asks if it is done. The caller fills the first
// part, calls system_run_start, and polls system_run_done each frame. When it is done the result
// part is valid and the caller frees `out` with free() (system_run_free).

function void*
run_job_thread(void *arg){
    Run_Job *job = (Run_Job*)arg;
    u64 err_got = 0;
    job->out = (u8*)malloc(job->out_max + 1);
    job->status = system_run_capture(job->cwd, job->argv, job->env, job->input, job->input_size,
                                     job->out, job->out_max, &job->out_size,
                                     job->err, sizeof(job->err) - 1, &err_got, &job->exit_code, job->timeout_ms);
    job->out[job->out_size] = 0;
    job->err_size = err_got;
    job->err[err_got] = 0;
    __atomic_store_n(&job->state, 2, __ATOMIC_RELEASE);
    return(0);
}

// Starts the job on a detached thread. Returns false if the thread cannot be made.
b32
system_run_start(Run_Job *job){
    job->out = 0;
    job->out_size = 0;
    job->err_size = 0;
    job->status = RUN_CANNOT_START;
    job->exit_code = 127;
    __atomic_store_n(&job->state, 1, __ATOMIC_RELEASE);
    pthread_t thread;
    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    int r = pthread_create(&thread, &attr, run_job_thread, job);
    pthread_attr_destroy(&attr);
    if (r != 0){
        __atomic_store_n(&job->state, 0, __ATOMIC_RELEASE);
        return(false);
    }
    return(true);
}

b32
system_run_done(Run_Job *job){
    return(__atomic_load_n(&job->state, __ATOMIC_ACQUIRE) == 2);
}

void
system_run_free(Run_Job *job){
    free(job->out);
    job->out = 0;
    job->out_size = 0;
    __atomic_store_n(&job->state, 0, __ATOMIC_RELEASE);
}
