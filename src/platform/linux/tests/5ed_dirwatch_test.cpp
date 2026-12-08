/*
5ed_dirwatch_test.cpp - Test of the directory watch (src/platform/linux/linux_5ed_dirwatch.cpp).
*/

// Usage: test_dirwatch
// Writes files in a temporary directory and checks which of them the watch reports: new files
// at the top and in sub directories, a file in a directory that was just made, a file moved in,
// and the ones that are left out (hidden files, backup files, binary files, node_modules, the
// contents of dot directories). The platform layer needs X11 and GL, so the test provides the
// globals the watch file uses, and includes only that file.

#include "base/5ed_base.cpp"
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <time.h>
#include <string>
#include <vector>
#include <algorithm>
#include <sys/epoll.h>
#include <sys/stat.h>
#include <stdlib.h>

// The base wants these from the platform. Nothing in this test calls them.
void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

struct Test_Linux_Vars{ int epoll; };
global Test_Linux_Vars linuxvars;
global i32 epoll_tag_cli_pipe = 3;

#include "platform/linux/linux_5ed_dirwatch.cpp"

global i32 failures = 0;
#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

function void
write_file(const std::string &path, const std::string &text){
    FILE *file = fopen(path.c_str(), "wb");
    if (file == 0){
        FAIL("cannot write %s", path.c_str());
        return;
    }
    fwrite(text.data(), 1, text.size(), file);
    fclose(file);
}

function void
make_dir(const std::string &path){
    if (mkdir(path.c_str(), 0755) != 0){
        FAIL("cannot make %s", path.c_str());
    }
}

// What the watch reports now, as paths relative to root, sorted.
function std::vector<std::string>
drain(Dir_Watch *watch, const std::string &root){
    std::vector<std::string> result;
    char path[4096];
    while (system_dirwatch_next(watch, path, sizeof(path))){
        std::string full = path;
        if (full.compare(0, root.size() + 1, root + "/") == 0){
            full = full.substr(root.size() + 1);
        }
        result.push_back(full);
    }
    std::sort(result.begin(), result.end());
    result.erase(std::unique(result.begin(), result.end()), result.end());
    return(result);
}

function std::string
join(const std::vector<std::string> &list){
    std::string out;
    for (size_t i = 0; i < list.size(); i += 1){
        out += (i == 0 ? "" : " ") + list[i];
    }
    return(out);
}

function void
expect(Dir_Watch *watch, const std::string &root, const char *want, const char *what){
    // The events are queued by the kernel before write returns, but give a moment anyway.
    usleep(20*1000);
    std::string got = join(drain(watch, root));
    if (got != want){
        FAIL("%s: want [%s], got [%s]", what, want, got.c_str());
    }
    else{
        printf("ok %s\n", what);
    }
}

int
main(void){
    char templ[] = "/tmp/5ed-dirwatch-XXXXXX";
    char *made = mkdtemp(templ);
    if (made == 0){
        printf("FAIL: mkdtemp\n");
        return(1);
    }
    std::string root = made;
    make_dir(root + "/src");
    make_dir(root + "/src/deep");
    make_dir(root + "/node_modules");
    make_dir(root + "/.git");
    write_file(root + "/old.txt", "written before the watch\n");

    Dir_Watch nothing = {};
    if (system_dirwatch_open((char*)"/nonexistent-5ed-dir", &nothing) || nothing.active){
        FAIL("a directory that does not exist was watched");
    }
    char path[4096];
    if (system_dirwatch_next(&nothing, path, sizeof(path))){
        FAIL("a watch that is not open reported a file");
    }
    system_dirwatch_close(&nothing);

    Dir_Watch watch = {};
    if (!system_dirwatch_open((char*)root.c_str(), &watch)){
        FAIL("cannot watch %s", root.c_str());
        return(1);
    }
    expect(&watch, root, "", "nothing before anything is written");

    write_file(root + "/new.txt", "hello\n");
    expect(&watch, root, "new.txt", "a new file at the top");

    write_file(root + "/src/deep/a.c", "int x;\n");
    write_file(root + "/src/b.h", "#pragma once\n");
    expect(&watch, root, "src/b.h src/deep/a.c", "files in sub directories");

    write_file(root + "/old.txt", "written again\n");
    expect(&watch, root, "old.txt", "a file that existed is reported when it is written");

    write_file(root + "/.hidden", "x\n");
    write_file(root + "/backup.txt~", "x\n");
    write_file(root + "/binary.bin", std::string("ab\0cd", 5));
    write_file(root + "/node_modules/pkg.js", "x\n");
    write_file(root + "/.git/config", "x\n");
    expect(&watch, root, "", "hidden, backup, binary, node_modules and dot directory files are left out");

    // A directory that appears, with a file already in it when the watch gets there.
    make_dir(root + "/fresh");
    write_file(root + "/fresh/early.txt", "x\n");
    usleep(50*1000);
    write_file(root + "/fresh/late.txt", "x\n");
    {
        std::string got = join(drain(&watch, root));
        if (got.find("fresh/late.txt") == std::string::npos){
            FAIL("a file written in a new directory after the watch: got [%s]", got.c_str());
        }
        else{
            printf("ok files in a new directory are reported (got [%s])\n", got.c_str());
        }
    }

    // A directory moved in with files inside is scanned.
    std::string outside = root + "-outside";
    make_dir(outside);
    write_file(outside + "/moved.txt", "x\n");
    drain(&watch, root);
    if (rename(outside.c_str(), (root + "/inside").c_str()) != 0){
        FAIL("rename of a directory");
    }
    expect(&watch, root, "inside/moved.txt", "a directory moved in is scanned");

    // A file moved in.
    write_file(root + "/staging.tmp", "x\n");
    drain(&watch, root);
    if (rename((root + "/staging.tmp").c_str(), (root + "/src/final.txt").c_str()) != 0){
        FAIL("rename of a file");
    }
    expect(&watch, root, "src/final.txt", "a file moved in");

    // A file that is too large is left out.
    write_file(root + "/big.txt", std::string(3*1024*1024, 'x'));
    expect(&watch, root, "", "a file over 2 MB is left out");

    if (watch.truncated){
        FAIL("the watch says it is truncated");
    }
    system_dirwatch_close(&watch);
    if (watch.active){
        FAIL("the watch is still active after close");
    }
    system_dirwatch_close(&watch);

    std::string command = "rm -rf '" + root + "' '" + root + "-outside'";
    if (system(command.c_str()) != 0){
        printf("note: could not remove %s\n", root.c_str());
    }
    if (failures == 0){
        printf("PASS: directory watch\n");
        return(0);
    }
    printf("FAIL: directory watch: %d failures\n", failures);
    return(1);
}
