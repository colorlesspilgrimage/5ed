/*
5ed_run_test.cpp - Test of system_run_capture (src/platform/linux/linux_5ed_run.cpp).
*/

// Usage: test_run
// Runs small shell programs: output and error kept apart, exit codes, a signal, input, the
// working directory and environment, a program that does not exist, a directory that does not
// exist, output over the limit (read and dropped, no hang), a program that does not read its
// input, a program that does not end (killed at the time limit, and its children's pipe).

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
#include <pthread.h>

void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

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
        // No input: standard input is /dev/null, so cat ends at once instead of waiting.
        Result r = go("cat; echo done");
        if (r.out != "done\n" || r.seconds > 2.0){ FAIL("no input: '%s' %.2fs", r.out.c_str(), r.seconds); }
    }
    {
        // More input than a pipe holds, through a program that echoes it: both directions at once.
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
        // Output over the limit: the first bytes are kept, the rest is read and dropped.
        Result r = go("head -c 3000000 /dev/zero | tr '\\0' x", 0, 0, 0, 1000);
        if (r.status != RUN_OK || r.out.size() != 1000){ FAIL("limit: status %d size %zu", r.status, r.out.size()); }
    }
    {
        // A program that never reads its input and exits: no SIGPIPE for us, no hang.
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
        // The program's children can hold the pipe open: the time limit still holds.
        Result r = go("sleep 30 & echo parent", 0, 0, 0, 65536, 300);
        if (r.seconds > 3.0){ FAIL("child holds the pipe: %.2fs", r.seconds); }
    }
    {
        // A job on a thread: the caller goes on, then sees it done.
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
        // And one that times out.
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
    if (failures == 0){
        printf("run: all tests passed\n");
    }
    return(failures != 0);
}
