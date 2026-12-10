#include "base/5ed_base.cpp"
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <time.h>
#include <string>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <sys/syscall.h>
#include <poll.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/resource.h>

void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

#define LINUX_FN_DEBUG(...)
struct Test_Linux_Vars{ int epoll; };
global Test_Linux_Vars linuxvars;
global i32 epoll_tag_cli_pipe = 3;

#include "platform/linux/linux_5ed_spawn.cpp"
#include "platform/linux/linux_5ed_pty.cpp"
#include "platform/linux/tests/5ed_fake_flatpak_spawn.h"

global i32 failures = 0;
#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

function double
now_seconds(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return(ts.tv_sec + ts.tv_nsec*1e-9);
}

function std::string
collect(Pty_Handles *pty, const char *until, double seconds){
    std::string out;
    double end = now_seconds() + seconds;
    while (now_seconds() < end){
        u8 buffer[65536];
        u32 got = system_pty_read(pty, buffer, sizeof(buffer));
        out.append((char*)buffer, got);
        if (until != 0 && until[0] != 0 && out.find(until) != std::string::npos){
            break;
        }
        if (got == 0){
            if (system_pty_poll_exit(pty)){
                got = system_pty_read(pty, buffer, sizeof(buffer));
                out.append((char*)buffer, got);
                if (got == 0){
                    break;
                }
            }
            else{
                struct timespec ts = {0, 2000000};
                nanosleep(&ts, 0);
            }
        }
    }
    return(out);
}

function b32
run(const char *script, char *cwd, char **extra_env, i32 cols, i32 rows, Pty_Handles *pty){
    char *argv[] = { (char*)"sh", (char*)"-c", (char*)script, 0 };
    return(system_pty_open(cwd, argv, extra_env, cols, rows, pty));
}

function void
expect(const std::string &out, const char *needle, const char *what){
    if (out.find(needle) == std::string::npos){
        std::string shown;
        for (size_t i = 0; i < out.size() && i < 300; i += 1){
            char c = out[i];
            if (c >= 32 && c < 127){ shown += c; }
            else if (c == '\n'){ shown += "\\n"; }
            else if (c == '\r'){ shown += "\\r"; }
            else{ shown += "?"; }
        }
        FAIL("%s: expected '%s' in '%s'", what, needle, shown.c_str());
    }
}

int
main(void){
    linuxvars.epoll = epoll_create1(0);
    signal(SIGPIPE, SIG_IGN);

    {
        Pty_Handles pty = {};
        char *extra[] = { (char*)"FIVEED_PTY_TEST=yes", 0 };
        if (!run("echo out:$FIVEED_PTY_TEST:$TERM:$COLORTERM; pwd; stty size; exit 7", (char*)"/tmp", extra, 100, 30, &pty)){
            FAIL("system_pty_open failed");
            return(1);
        }
        std::string out = collect(&pty, 0, 5);
        expect(out, "out:yes:xterm-256color:truecolor", "environment");
        expect(out, "/tmp", "working directory");
        expect(out, "30 100", "window size");
        if (!system_pty_poll_exit(&pty) || pty.exit_code != 7){
            FAIL("exit code is %d, expected 7", pty.exit_code);
        }
        system_pty_close(&pty);
    }
    {
        Pty_Handles pty = {};
        run("stty size; read line; echo got:$line; trap 'stty size' WINCH; read line2; exit 0", 0, 0, 80, 24, &pty);
        std::string out = collect(&pty, "24 80", 5);
        expect(out, "24 80", "initial size");
        u8 text[] = "abc\n";
        if (system_pty_write(&pty, text, 4) != 4){
            FAIL("write did not take 4 bytes");
        }
        out = collect(&pty, "got:abc", 5);
        expect(out, "got:abc", "input reaches the program");
        system_pty_resize(&pty, 90, 33);
        out = collect(&pty, "33 90", 5);
        expect(out, "33 90", "resize reaches the program");
        u8 text2[] = "x\n";
        system_pty_write(&pty, text2, 2);
        collect(&pty, 0, 5);
        if (!system_pty_poll_exit(&pty) || pty.exit_code != 0){
            FAIL("second program did not exit with 0 (exited %d code %d)", pty.exited, pty.exit_code);
        }
        system_pty_close(&pty);
    }
    {
        Pty_Handles pty = {};
        char *argv[] = { (char*)"5ed-no-such-program", 0 };
        system_pty_open(0, argv, 0, 80, 24, &pty);
        std::string out = collect(&pty, 0, 5);
        expect(out, "cannot run 5ed-no-such-program", "missing program");
        if (!system_pty_poll_exit(&pty) || pty.exit_code != 127){
            FAIL("missing program exit code %d, expected 127", pty.exit_code);
        }
        system_pty_close(&pty);

        Pty_Handles pty2 = {};
        run("true", (char*)"/5ed-no-such-directory", 0, 80, 24, &pty2);
        out = collect(&pty2, 0, 5);
        expect(out, "cannot change to /5ed-no-such-directory", "missing directory");
        system_pty_close(&pty2);
    }
    {
        double start = now_seconds();
        Pty_Handles pty = {};
        run("sleep 100", 0, 0, 80, 24, &pty);
        system_pty_close(&pty);
        if (!pty.exited || pty.exit_code != 128 + SIGHUP){
            FAIL("closed program: exited %d code %d", pty.exited, pty.exit_code);
        }
        Pty_Handles pty2 = {};
        run("trap '' HUP; echo ready; while true; do sleep 1; done", 0, 0, 80, 24, &pty2);
        collect(&pty2, "ready", 5);
        system_pty_close(&pty2);
        if (!pty2.exited || pty2.exit_code != 128 + SIGKILL){
            FAIL("program that ignores hangup: exited %d code %d", pty2.exited, pty2.exit_code);
        }
        if (now_seconds() - start > 3){
            FAIL("closing took %.1f seconds", now_seconds() - start);
        }
        if (waitpid(-1, 0, WNOHANG) != -1 || errno != ECHILD){
            FAIL("a child process is left");
        }
    }
    {
        Pty_Handles pty = {};
        run("i=0; while [ $i -lt 3000 ]; do echo line-$i-0123456789012345678901234567890123456789; i=$((i+1)); done; echo end-of-burst", 0, 0, 80, 24, &pty);
        std::string out = collect(&pty, "end-of-burst", 10);
        expect(out, "line-0-", "burst start");
        expect(out, "line-2999-", "burst end");
        size_t at = 0;
        for (int i = 0; i < 3000; i += 1){
            char want[32];
            snprintf(want, sizeof(want), "line-%d-", i);
            size_t found = out.find(want, at);
            if (found == std::string::npos){
                FAIL("burst: line %d is missing or out of order", i);
                break;
            }
            at = found;
        }
        system_pty_close(&pty);
    }
    {
        Pty_Handles pty = {};
        run("sleep 0.2; echo late; exit 0", 0, 0, 80, 24, &pty);
        int woke = 0;
        double end = now_seconds() + 5;
        while (now_seconds() < end && woke < 2){
            struct epoll_event ev;
            int n = epoll_wait(linuxvars.epoll, &ev, 1, 200);
            if (n > 0){
                woke += 1;
            }
        }
        if (woke < 2){
            FAIL("expected an epoll event for the output and one for the exit, got %d", woke);
        }
        system_pty_close(&pty);
    }

    {
        struct rlimit limit = {};
        if (getrlimit(RLIMIT_NOFILE, &limit) == 0 && limit.rlim_cur < 1600 && limit.rlim_max >= 1600){
            limit.rlim_cur = 1600;
            setrlimit(RLIMIT_NOFILE, &limit);
        }
        int fd = open("/dev/null", O_RDONLY);
        int high = (fd != -1) ? dup2(fd, 1500) : -1;
        if (fd != -1 && fd != high){
            close(fd);
        }
        if (high == -1){
            printf("SKIP: cannot open descriptor 1500\n");
        }
        else{
            Pty_Handles pty = {};
            char *extra[] = { (char*)"TERM=dumb", (char*)"FIVEED_GONE", 0 };
            setenv("FIVEED_GONE", "here", 1);
            run("echo fds:$(ls /proc/self/fd | tr '\\n' ,); echo env:$TERM:${FIVEED_GONE-unset}:end", 0, extra, 80, 24, &pty);
            std::string out = collect(&pty, ":end", 5);
            expect(out, "env:dumb:unset:end", "environment overrides");
            if (out.find("fds:") == std::string::npos || out.find(",1500,") != std::string::npos){
                FAIL("descriptor 1500 leaked into the terminal program: '%s'", out.c_str());
            }
            unsetenv("FIVEED_GONE");
            system_pty_close(&pty);
            close(high);
        }
    }

    {
        char dir[] = "/tmp/5ed-host-pty.XXXXXX";
        if (mkdtemp(dir) == 0){
            FAIL("mkdtemp");
        }
        else{
            std::string log = std::string(dir) + "/log";
            std::string saved_path = getenv("PATH") ? getenv("PATH") : "";
            if (!fake_flatpak_spawn_install(dir, log)){
                FAIL("could not install the fake flatpak-spawn");
            }
            Pty_Handles pty = {};
            run("echo host:$(awk '{ print ($7 != 0) }' /proc/$$/stat):$TERM:$(basename \"$(pwd)\"):end", dir, 0, 80, 24, &pty);
            std::string out = collect(&pty, ":end", 5);
            std::string base = std::string(dir).substr(5);
            expect(out, ("host:1:xterm-256color:" + base + ":end").c_str(), "host terminal with a controlling terminal");
            system_pty_close(&pty);
            FILE *f = fopen(log.c_str(), "rb");
            std::string args;
            if (f != 0){
                char chunk[4096];
                for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), f)) > 0;){ args.append(chunk, n); }
                fclose(f);
            }
            if (args.find("--env=TERM=xterm-256color\n--env=COLORTERM=truecolor\n--unset-env=TERM_PROGRAM\nsetsid\n--ctty\n--wait\nsh\n") == std::string::npos){
                FAIL("flatpak-spawn arguments for a terminal:\n%s", args.c_str());
            }
            fake_flatpak_spawn_remove();
            setenv("PATH", saved_path.c_str(), 1);
            unlink(log.c_str());
            unlink((std::string(dir) + "/flatpak-spawn").c_str());
            rmdir(dir);
        }
    }

    if (failures == 0){
        printf("PASS: pty: spawn, io, size, resize, exit codes, close, burst, epoll\n");
        return(0);
    }
    return(1);
}
