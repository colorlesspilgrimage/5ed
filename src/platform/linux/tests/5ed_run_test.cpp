#include "base/5ed_base.cpp"
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <time.h>
#include <string>
#include <sys/wait.h>
#include <poll.h>
#include <signal.h>
#include <stdlib.h>
#include <limits.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <pthread.h>

void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

#include "platform/linux/linux_5ed_spawn.cpp"
#include "platform/linux/tests/5ed_fake_flatpak_spawn.h"
#include "platform/linux/linux_5ed_run.cpp"

global i32 failures = 0;
#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

struct Result{
    i32 status;
    i32 code;
    std::string out;
    std::string err;
    double seconds;
};

function Result
go(const char *script, const char *cwd = 0, char **env = 0, const char *input = 0, u64 out_max = 65536, i32 timeout_ms = 5000){
    char *argv[] = { (char*)"sh", (char*)"-c", (char*)script, 0 };
    static u8 out[1 << 20];
    static u8 err[1 << 16];
    u64 out_size = 0;
    u64 err_size = 0;
    Result r = {};
    double start = run_now_seconds();
    r.status = system_run_capture((char*)cwd, argv, env, (u8*)input, input != 0 ? strlen(input) : 0,
                                  out, Min(out_max, (u64)sizeof(out)), &out_size,
                                  err, sizeof(err), &err_size, &r.code, timeout_ms);
    r.seconds = run_now_seconds() - start;
    r.out.assign((char*)out, out_size);
    r.err.assign((char*)err, err_size);
    return(r);
}

function int
open_high_descriptor(void){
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
    return(high);
}

function Result
go_argv(char **argv, const char *cwd, char **env){
    static u8 out[1 << 16];
    static u8 err[1 << 16];
    u64 out_size = 0;
    u64 err_size = 0;
    Result r = {};
    r.status = system_run_capture((char*)cwd, argv, env, 0, 0, out, sizeof(out), &out_size,
                                  err, sizeof(err), &err_size, &r.code, 5000);
    r.out.assign((char*)out, out_size);
    r.err.assign((char*)err, err_size);
    return(r);
}

int
main(void){
    {
        Result r = go("echo hello; echo oops >&2; exit 3");
        if (r.status != RUN_OK || r.code != 3){ FAIL("exit 3: status %d code %d", r.status, r.code); }
        if (r.out != "hello\n"){ FAIL("stdout: '%s'", r.out.c_str()); }
        if (r.err != "oops\n"){ FAIL("stderr: '%s'", r.err.c_str()); }
    }
    {
        Result r = go("kill -TERM $$");
        if (r.status != RUN_OK || r.code != 128 + SIGTERM){ FAIL("signal: status %d code %d", r.status, r.code); }
    }
    {
        Result r = go("cat", 0, 0, "from input\nsecond line\n");
        if (r.out != "from input\nsecond line\n"){ FAIL("input: '%s'", r.out.c_str()); }
    }
    {
        Result r = go("cat; echo done");
        if (r.out != "done\n" || r.seconds > 2.0){ FAIL("no input: '%s' %.2fs", r.out.c_str(), r.seconds); }
    }
    {
        std::string big;
        for (i32 i = 0; i < 200000; i += 1){
            big += "line of input number " + std::to_string(i) + "\n";
        }
        char *argv[] = { (char*)"cat", 0 };
        static u8 out[8 << 20];
        u64 out_size = 0;
        i32 code = -1;
        i32 status = system_run_capture(0, argv, 0, (u8*)big.data(), big.size(), out, sizeof(out), &out_size, 0, 0, 0, &code, 10000);
        if (status != RUN_OK || out_size != big.size() || memcmp(out, big.data(), big.size()) != 0){
            FAIL("big input: status %d size %llu of %llu", status, (unsigned long long)out_size, (unsigned long long)big.size());
        }
    }
    {
        Result r = go("pwd", "/tmp");
        if (r.out != "/tmp\n"){ FAIL("cwd: '%s'", r.out.c_str()); }
    }
    {
        char *env[] = { (char*)"FIVEED_RUN_TEST=value one", 0 };
        Result r = go("echo \"$FIVEED_RUN_TEST\"", 0, env);
        if (r.out != "value one\n"){ FAIL("env: '%s'", r.out.c_str()); }
    }
    {
        char *argv[] = { (char*)"fiveed-no-such-program", 0 };
        u8 out[16];
        u64 out_size = 0;
        i32 code = 0;
        i32 status = system_run_capture(0, argv, 0, 0, 0, out, sizeof(out), &out_size, 0, 0, 0, &code, 2000);
        if (status != RUN_CANNOT_START || code != 127){ FAIL("no program: status %d code %d", status, code); }
    }
    {
        Result r = go("echo hi", "/fiveed/no/such/directory");
        if (r.status != RUN_CANNOT_START || r.code != 127){ FAIL("no directory: status %d code %d", r.status, r.code); }
    }
    {
        Result r = go("head -c 3000000 /dev/zero | tr '\\0' x", 0, 0, 0, 1000);
        if (r.status != RUN_OK || r.out.size() != 1000){ FAIL("limit: status %d size %zu", r.status, r.out.size()); }
    }
    {
        std::string big(4 << 20, 'z');
        char *argv[] = { (char*)"true", 0 };
        u8 out[16];
        u64 out_size = 0;
        i32 code = -1;
        i32 status = system_run_capture(0, argv, 0, (u8*)big.data(), big.size(), out, sizeof(out), &out_size, 0, 0, 0, &code, 5000);
        if (status != RUN_OK || code != 0){ FAIL("unread input: status %d code %d", status, code); }
    }
    {
        Result r = go("echo start; sleep 30", 0, 0, 0, 65536, 300);
        if (r.status != RUN_TIMEOUT || r.seconds > 3.0){ FAIL("timeout: status %d %.2fs", r.status, r.seconds); }
        if (r.out != "start\n"){ FAIL("timeout keeps the output so far: '%s'", r.out.c_str()); }
    }
    {
        Result r = go("sleep 30 & echo parent", 0, 0, 0, 65536, 300);
        if (r.seconds > 3.0){ FAIL("child holds the pipe: %.2fs", r.seconds); }
    }
    {
        char *argv[] = { (char*)"sh", (char*)"-c", (char*)"sleep 0.3; echo job out; echo job err >&2; exit 4", 0 };
        Run_Job job = {};
        job.argv = argv;
        job.out_max = 4096;
        job.timeout_ms = 5000;
        double start = run_now_seconds();
        if (!system_run_start(&job)){ FAIL("job did not start"); }
        else{
            if (system_run_done(&job)){ FAIL("the job was done at once"); }
            while (!system_run_done(&job) && run_now_seconds() - start < 5.0){
                usleep(10000);
            }
            if (!system_run_done(&job)){ FAIL("the job did not end"); }
            else{
                if (job.status != RUN_OK || job.exit_code != 4){ FAIL("job: status %d code %d", job.status, job.exit_code); }
                if (std::string((char*)job.out, job.out_size) != "job out\n"){ FAIL("job stdout"); }
                if (std::string((char*)job.err, job.err_size) != "job err\n"){ FAIL("job stderr"); }
                system_run_free(&job);
            }
        }
        char *slow[] = { (char*)"sh", (char*)"-c", (char*)"sleep 30", 0 };
        Run_Job job2 = {};
        job2.argv = slow;
        job2.out_max = 16;
        job2.timeout_ms = 200;
        system_run_start(&job2);
        start = run_now_seconds();
        while (!system_run_done(&job2) && run_now_seconds() - start < 5.0){
            usleep(10000);
        }
        if (!system_run_done(&job2) || job2.status != RUN_TIMEOUT){ FAIL("job timeout: done %d status %d", system_run_done(&job2), job2.status); }
        system_run_free(&job2);
    }
    {
        int high = open_high_descriptor();
        if (high == -1){
            printf("SKIP: cannot open descriptor 1500\n");
        }
        else{
            Result r = go("ls /proc/self/fd");
            if (r.status != RUN_OK || r.out.find("1500") != std::string::npos){ FAIL("descriptor 1500 leaked: '%s'", r.out.c_str()); }
            close(high);
        }
    }
    {
        char *env[] = { (char*)"FIVEED_A=1", (char*)"FIVEED_B=old", (char*)"FIVEED_B=new", (char*)"HOME", 0 };
        Result r = go("echo \"$FIVEED_A:$FIVEED_B:${HOME-unset}\"", 0, env);
        if (r.out != "1:new:unset\n"){ FAIL("environment: '%s'", r.out.c_str()); }
        if (getenv("FIVEED_A") != 0){ FAIL("the parent environment changed"); }
    }
    {
        char dir[] = "/tmp/5ed-run-test.XXXXXX";
        if (mkdtemp(dir) == 0){
            FAIL("mkdtemp");
        }
        else{
            std::string mine = std::string(dir) + "/mine";
            std::string plain = std::string(dir) + "/plain";
            FILE *f = fopen(mine.c_str(), "wb");
            if (f != 0){ fputs("#!/bin/sh\necho mine\n", f); fclose(f); }
            f = fopen(plain.c_str(), "wb");
            if (f != 0){ fputs("echo plain $1\n", f); fclose(f); }
            chmod(mine.c_str(), 0755);
            chmod(plain.c_str(), 0755);
            std::string path_entry = std::string("PATH=") + dir;
            char *env[] = { (char*)path_entry.c_str(), 0 };
            char *mine_argv[] = { (char*)"mine", 0 };
            Result r = go_argv(mine_argv, 0, env);
            if (r.status != RUN_OK || r.out != "mine\n"){ FAIL("PATH from the extra environment: status %d '%s'", r.status, r.out.c_str()); }
            char *plain_argv[] = { (char*)"plain", (char*)"arg", 0 };
            r = go_argv(plain_argv, 0, env);
            if (r.status != RUN_OK || r.out != "plain arg\n"){ FAIL("script without #!: status %d '%s'", r.status, r.out.c_str()); }
            char *dot_env[] = { (char*)"PATH=.", 0 };
            r = go_argv(mine_argv, dir, dot_env);
            if (r.status != RUN_OK || r.out != "mine\n"){ FAIL("relative PATH entry: status %d '%s'", r.status, r.out.c_str()); }
            char *missing_argv[] = { (char*)"5ed-no-such-program", 0 };
            r = go_argv(missing_argv, 0, env);
            if (r.status == RUN_OK){ FAIL("a missing program ran"); }
            unlink(mine.c_str());
            unlink(plain.c_str());
            rmdir(dir);
        }
    }
    {
        char dir[] = "/tmp/5ed-host-test.XXXXXX";
        if (mkdtemp(dir) == 0){
            FAIL("mkdtemp");
        }
        else{
            std::string log = std::string(dir) + "/log";
            std::string saved_path = getenv("PATH") ? getenv("PATH") : "";
            if (!fake_flatpak_spawn_install(dir, log)){
                FAIL("could not install the fake flatpak-spawn");
            }
            char *env[] = { (char*)"FIVEED_A=1", (char*)"HOME", 0 };
            Result r = go("echo \"$FIVEED_A:${HOME-unset}:$(pwd -P)\"", dir, env);
            char real[PATH_MAX];
            std::string want = std::string("1:unset:") + (realpath(dir, real) ? real : dir) + "\n";
            if (r.status != RUN_OK || r.out != want){ FAIL("host command: status %d '%s' err '%s'", r.status, r.out.c_str(), r.err.c_str()); }
            FILE *f = fopen(log.c_str(), "rb");
            std::string args;
            if (f != 0){
                char chunk[4096];
                for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), f)) > 0;){ args.append(chunk, n); }
                fclose(f);
            }
            std::string want_args = std::string("--host\n--watch-bus\n--directory=") + dir +
                "\n--env=FIVEED_A=1\n--unset-env=HOME\nsh\n-c\n";
            if (args.compare(0, want_args.size(), want_args) != 0){ FAIL("flatpak-spawn arguments:\n%s", args.c_str()); }
            fake_flatpak_spawn_remove();
            setenv("PATH", saved_path.c_str(), 1);
            unlink(log.c_str());
            unlink((std::string(dir) + "/flatpak-spawn").c_str());
            rmdir(dir);
        }
    }
    {
        // SIGPIPE stays ignored after a run (restoring it raced between threads) and children get the
        // default action back. Big input to a child that never reads it makes the write hit EPIPE.
        signal(SIGPIPE, SIG_DFL);
        std::string big(1 << 20, 'x');
        Result r = go("exit 0", 0, 0, big.c_str());
        if (r.status != RUN_OK || r.code != 0){ FAIL("input to a child that exits: status %d code %d", r.status, r.code); }
        struct sigaction now = {};
        sigaction(SIGPIPE, 0, &now);
        if (now.sa_handler != SIG_IGN){ FAIL("SIGPIPE is no longer ignored after a run"); }
        Result c = go("sed -n 's/^SigIgn:[[:space:]]*//p' /proc/self/status");
        unsigned long long ignored = strtoull(c.out.c_str(), 0, 16);
        if (c.out.empty() || (ignored & (1ull << (SIGPIPE - 1))) != 0){ FAIL("the child inherited an ignored SIGPIPE: '%s'", c.out.c_str()); }
    }
#if !defined(__SANITIZE_ADDRESS__)
    {
        // An output buffer that cannot be allocated fails the job instead of writing through a null pointer.
        Run_Job job = {};
        char *argv[] = { (char*)"true", 0 };
        job.argv = argv;
        job.out_max = (u64)1 << 62;
        job.timeout_ms = 5000;
        if (!system_run_start(&job)){ FAIL("job with a huge buffer did not start"); }
        else{
            for (i32 i = 0; i < 500 && !system_run_done(&job); i += 1){
                struct timespec ts = {0, 10000000};
                nanosleep(&ts, 0);
            }
            if (!system_run_done(&job)){ FAIL("job with a huge buffer did not finish"); }
            else if (job.status != RUN_CANNOT_START || job.out != 0 || job.out_size != 0){
                FAIL("job with a huge buffer: status %d out %p size %llu", job.status, (void*)job.out, (unsigned long long)job.out_size);
            }
            system_run_free(&job);
        }
    }
#endif
    if (failures == 0){
        printf("run: all tests passed\n");
    }
    return(failures != 0);
}
