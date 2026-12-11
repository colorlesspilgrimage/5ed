// 5ed writes to pipes whose reader can go away (a git child, a clipboard client). SIGPIPE is ignored for
// the whole process and never restored: saving and restoring the handler around each write raced between
// the Git refresh worker thread and the main thread, and could leave SIGPIPE at its default (fatal) action
// while the other thread wrote. Children put SIGPIPE back to its default before exec.
function void
linux_ignore_sigpipe(void){
    struct sigaction ignore_pipe = {};
    ignore_pipe.sa_handler = SIG_IGN;
    sigemptyset(&ignore_pipe.sa_mask);
    sigaction(SIGPIPE, &ignore_pipe, 0);
}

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
    int report[2] = {-1, -1};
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

    Linux_Spawn spawn = {};
    b32 prepared = linux_spawn_prepare(&spawn, cwd, argv, 0, extra_env, false);

    pid_t pid = prepared ? fork() : -1;
    if (pid == -1){
        linux_spawn_release(&spawn);
        int fds[8] = {in_pipe[0], in_pipe[1], out_pipe[0], out_pipe[1], err_pipe[0], err_pipe[1], report[0], report[1]};
        for (int i = 0; i < 8; i += 1){
            if (fds[i] != -1){
                close(fds[i]);
            }
        }
        return(RUN_CANNOT_START);
    }
    if (pid == 0){
        setpgid(0, 0);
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
        int report_fd = STDERR_FILENO + 1;
        if (report[1] != report_fd && dup3(report[1], report_fd, O_CLOEXEC) == -1){
            _exit(127);
        }
        linux_child_close_from(&spawn, report_fd + 1);
        signal(SIGPIPE, SIG_DFL);
        sigset_t none;
        sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, 0);
        if (spawn.chdir_to != 0 && spawn.chdir_to[0] != 0 && chdir(spawn.chdir_to) == -1){
            int e = errno;
            ssize_t ignored = write(report_fd, &e, sizeof(e));
            (void)ignored;
            _exit(127);
        }
        int e = linux_child_exec(&spawn);
        ssize_t ignored = write(report_fd, &e, sizeof(e));
        (void)ignored;
        _exit(127);
    }
    linux_spawn_release(&spawn);
    close(out_pipe[1]);
    close(err_pipe[1]);
    close(report[1]);
    if (input_size > 0){
        close(in_pipe[0]);
        run_set_nonblocking(in_pipe[1]);
    }
    run_set_nonblocking(out_pipe[0]);
    run_set_nonblocking(err_pipe[0]);

    linux_ignore_sigpipe();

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
                input_sent = input_size;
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

function void*
run_job_thread(void *arg){
    Run_Job *job = (Run_Job*)arg;
    u64 err_got = 0;
    job->out = (u8*)malloc(job->out_max + 1);
    if (job->out == 0){
        job->out_size = 0;
        job->status = RUN_CANNOT_START;
        job->exit_code = 127;
    }
    else{
        job->status = system_run_capture(job->cwd, job->argv, job->env, job->input, job->input_size,
                                         job->out, job->out_max, &job->out_size,
                                         job->err, sizeof(job->err) - 1, &err_got, &job->exit_code, job->timeout_ms);
        job->out[job->out_size] = 0;
    }
    job->err_size = err_got;
    job->err[err_got] = 0;
    __atomic_store_n(&job->state, 2, __ATOMIC_RELEASE);
    return(0);
}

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
