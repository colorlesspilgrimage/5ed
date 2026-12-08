/*
5ed_pty_test.cpp - Test of the pseudo terminal functions (src/platform/linux/linux_5ed_pty.cpp).
*/

// Usage: test_pty
// Runs small shell programs on a pty: output, input, the working directory and environment, the
// window size and a resize, exit codes, a command that does not exist, a program that is closed
// while it runs, and a large burst of output. The platform layer needs X11 and GL, so the
// test provides the two globals the pty file uses, and includes only that file.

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

// The base wants these from the platform. Nothing in this test calls them.
void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

#define LINUX_FN_DEBUG(...)
struct Test_Linux_Vars{ int epoll; };
global Test_Linux_Vars linuxvars;
global i32 epoll_tag_cli_pipe = 3;

#include "platform/linux/linux_5ed_pty.cpp"

global i32 failures = 0;
#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

function double
now_seconds(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return(ts.tv_sec + ts.tv_nsec*1e-9);
}

// Reads until `until` appears in the output (if not empty), the program has exited and the
// output ended, or the time is up.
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
                // One more read, for what was written just before the exit.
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
    
    {   // Output, a size, the environment and the working directory.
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
    {   // Input, with the terminal echoing it and a program reading it, and a resize.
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
    {   // A program that does not exist, and a directory that does not exist.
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
    {   // Closing a program that is running, and one that ignores the hangup.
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
    {   // A large burst of output: all of it arrives, in order.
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
    {   // The epoll set gets an event for output, and one for the exit.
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
    
    if (failures == 0){
        printf("PASS: pty: spawn, io, size, resize, exit codes, close, burst, epoll\n");
        return(0);
    }
    return(1);
}
