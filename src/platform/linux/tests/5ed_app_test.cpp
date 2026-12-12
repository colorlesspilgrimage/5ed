#include <algorithm>
#include <linux/posix_acl.h>
#include <linux/posix_acl_xattr.h>
#include <sys/resource.h>

#pragma GCC diagnostic ignored "-Wunused-function"
#define FIVEED_HEADLESS 1
#include "base/5ed_base.cpp"
#include "platform/linux/linux_5ed.cpp"
#include "core/5ed_app_target.cpp"
#include "custom/5ed_default_bindings.cpp"
#include "platform/linux/tests/5ed_app_harness.h"
#include "platform/linux/tests/5ed_fake_flatpak_spawn.h"

#include <stdio.h>
#include <stdlib.h>
#include <string>
#include <vector>
#include <utility>

#include "base/tests/5ed_check.h"

global std::string work;

internal std::string
read_text(const std::string &path){
    std::string result;
    FILE *f = fopen(path.c_str(), "rb");
    if (f != 0){
        char buf[4096];
        size_t n = 0;
        while ((n = fread(buf, 1, sizeof(buf), f)) > 0){
            result.append(buf, n);
        }
        fclose(f);
    }
    return(result);
}

internal void
write_text(const std::string &path, const std::string &text){
    FILE *f = fopen(path.c_str(), "wb");
    if (f != 0){
        fwrite(text.data(), 1, text.size(), f);
        fclose(f);
    }
}

internal void
keys(std::initializer_list<const char*> specs){
    for (const char *spec : specs){
        if (!headless_send(spec)){
            CHECK(false, "unknown key spec '%s'", spec);
        }
    }
    headless_settle();
}

// Sends keys without waiting for the app to go quiet. keys() settles, and the
// app stays busy while it plays an animation, so a check for a short-lived state
// that the keys set off (such as follow mode playing an edit) would only run
// after it ended.
internal void
keys_no_settle(std::initializer_list<const char*> specs){
    for (const char *spec : specs){
        if (!headless_send(spec)){
            CHECK(false, "unknown key spec '%s'", spec);
        }
    }
}

internal b32
file_becomes(const std::string &path, const std::string &text, i32 timeout_ms = 5000){
    return(headless_wait_until([&](){ return(read_text(path) == text); }, timeout_ms));
}

internal std::string
shell_output(const std::string &command){
    std::string result;
    FILE *pipe = popen(command.c_str(), "r");
    if (pipe != 0){
        char buf[4096];
        size_t n = 0;
        while ((n = fread(buf, 1, sizeof(buf), pipe)) > 0){
            result.append(buf, n);
        }
        pclose(pipe);
    }
    while (!result.empty() && result.back() == '\n'){
        result.pop_back();
    }
    return(result);
}

internal b32
shell(const std::string &command){
    return(system(command.c_str()) == 0);
}

internal Application_Links
test_app_links(void){
    Application_Links app = {};
    app.tctx = &linuxvars.tctx;
    app.cmd_context = linux_base_ptr;
    return(app);
}

internal std::string
buffer_text(const std::string &name){
    Application_Links app = test_app_links();
    Scratch_Block scratch(&app);
    std::string result;
    String_Const_u8 key = SCu8((u8*)name.c_str(), name.size());
    Buffer_ID buffer = get_buffer_by_file_name(&app, key, Access_Always);
    if (buffer == 0){
        buffer = get_buffer_by_name(&app, key, Access_Always);
    }
    if (buffer != 0){
        String_Const_u8 text = push_whole_buffer(&app, scratch, buffer);
        result.assign((char*)text.str, (size_t)text.size);
    }
    return(result);
}

internal b32
some_view_shows(const std::string &name){
    Application_Links app = test_app_links();
    Buffer_ID buffer = get_buffer_by_file_name(&app, SCu8((u8*)name.c_str(), name.size()), Access_Always);
    if (buffer == 0){
        return(false);
    }
    for (View_ID view = get_view_next(&app, 0, Access_Always); view != 0; view = get_view_next(&app, view, Access_Always)){
        if (view_get_buffer(&app, view, Access_Always) == buffer){
            return(true);
        }
    }
    return(false);
}

internal b32
buffer_becomes(const std::string &name, const std::string &text, i32 timeout_ms = 5000){
    return(headless_wait_until([&](){ return(buffer_text(name) == text); }, timeout_ms));
}

internal b32
buffer_gets(const std::string &name, const std::string &text, i32 timeout_ms = 5000){
    return(headless_wait_until([&](){ return(buffer_text(name).find(text) != std::string::npos); }, timeout_ms));
}

internal b32
command_becomes(const std::string &command, const std::string &output, i32 timeout_ms = 5000){
    return(headless_wait_until([&](){ return(shell_output(command) == output); }, timeout_ms));
}

internal std::string
build_dir(void){
    char path[4096] = {};
    ssize_t n = readlink("/proc/self/exe", path, sizeof(path) - 1);
    std::string result = (n > 0) ? std::string(path, (size_t)n) : std::string();
    size_t slash = result.rfind('/');
    return(slash == std::string::npos ? std::string(".") : result.substr(0, slash));
}

internal void
write_config(const std::vector<std::pair<std::string, std::string> > &settings, const std::string &agents){
    std::string text = read_text(build_dir() + "/config.5ed");
    size_t agents_at = text.find("\nagents = {");
    if (agents_at != std::string::npos){
        text.resize(agents_at + 1);
    }
    for (size_t i = 0; i < settings.size(); i += 1){
        std::string key = settings[i].first + " = ";
        size_t at = text.find("\n" + key);
        if (at == std::string::npos){
            CHECK(false, "config.5ed has no setting '%s'", settings[i].first.c_str());
            continue;
        }
        size_t end = text.find('\n', at + 1);
        text.replace(at + 1, end - at - 1, key + settings[i].second + ";");
    }
    text += agents;
    mkdir((work + "/config/5ed").c_str(), 0700);
    write_text(work + "/config/5ed/config.5ed", text);
}

internal void
start(const std::string &dir, const char *file, const char *second = 0){
    static char file_arg[1024];
    static char second_arg[1024];
    static char *argv[8];
    int argc = 0;
    argv[argc++] = (char*)"5ed";
    argv[argc++] = (char*)"-w";
    argv[argc++] = (char*)"800";
    argv[argc++] = (char*)"600";
    if (file != 0){
        snprintf(file_arg, sizeof(file_arg), "%s/%s", dir.c_str(), file);
        argv[argc++] = file_arg;
    }
    if (second != 0){
        snprintf(second_arg, sizeof(second_arg), "%s/%s", dir.c_str(), second);
        argv[argc++] = second_arg;
    }
    argv[argc] = 0;
    if (chdir(dir.c_str()) != 0){
        perror("chdir");
        exit(2);
    }
    headless_start(argc, argv);
}

internal void
scenario_save(void){
    write_text(work + "/hello.txt", "abc\n");
    start(work, "hello.txt");
    keys({"Z", "ctrl+s"});
    CHECK(file_becomes(work + "/hello.txt", "Zabc\n"), "hello.txt holds '%s'", read_text(work + "/hello.txt").c_str());
    CHECK(!headless_closed, "the app ended after the keys");

    std::string path = work + "/hello.txt";
    CHECK(chmod(path.c_str(), 0750) == 0, "could not set file permissions");
    keys({"Y"});
    struct rlimit before = {};
    if (getrlimit(RLIMIT_FSIZE, &before) != 0){
        CHECK(false, "could not get the file size limit");
        return;
    }
    struct rlimit limited = before;
    limited.rlim_cur = 4;
    if (setrlimit(RLIMIT_FSIZE, &limited) != 0){
        CHECK(false, "could not set the file size limit");
        return;
    }
    auto old_handler = signal(SIGXFSZ, SIG_IGN);
    keys({"ctrl+s"});
    CHECK(setrlimit(RLIMIT_FSIZE, &before) == 0, "could not restore the file size limit");
    signal(SIGXFSZ, old_handler);
    CHECK(read_text(path) == "Zabc\n", "a failed save changed the file to '%s'", read_text(path).c_str());
    CHECK(buffer_text(path) == "ZYabc\n", "a failed save lost the local edit");

    keys({"ctrl+s"});
    CHECK(file_becomes(path, "ZYabc\n"), "retry did not save the edit");
    struct stat attributes = {};
    CHECK(stat(path.c_str(), &attributes) == 0 && (attributes.st_mode & 0777) == 0750,
          "the replacement lost the existing file permissions");

    // x86-64 uses the little-endian Linux xattr ACL representation.
    struct {
        posix_acl_xattr_header header;
        posix_acl_xattr_entry entries[5];
    } acl = {
        {POSIX_ACL_XATTR_VERSION},
        {{ACL_USER_OBJ, 6, (u32)ACL_UNDEFINED_ID},
         {ACL_USER, 4, (u32)geteuid() + 1},
         {ACL_GROUP_OBJ, 0, (u32)ACL_UNDEFINED_ID},
         {ACL_MASK, 4, (u32)ACL_UNDEFINED_ID},
         {ACL_OTHER, 0, (u32)ACL_UNDEFINED_ID}},
    };
    const char *acl_name = "system.posix_acl_access";
    if (setxattr(path.c_str(), acl_name, &acl, sizeof(acl), 0) == 0){
        keys({"X", "ctrl+s"});
        CHECK(file_becomes(path, "ZYXabc\n"), "the edit to the ACL-protected file did not save");
        u8 actual[sizeof(acl)] = {};
        CHECK(getxattr(path.c_str(), acl_name, actual, sizeof(actual)) == (ssize_t)sizeof(acl) &&
              memcmp(actual, &acl, sizeof(acl)) == 0, "the replacement lost its access ACL");
    }
    else{
        CHECK(errno == EOPNOTSUPP, "could not set the test ACL: %s", strerror(errno));
    }
}

internal void
scenario_save_new_file(void){
    std::string path = work + "/fresh.txt";
    start(work, "fresh.txt");
    CHECK(access(path.c_str(), F_OK) != 0, "the file exists before the first save");
    keys({"ctrl+s"});
    CHECK(headless_wait_until([&](){ return(access(path.c_str(), F_OK) == 0); }, 5000),
          "saving an unedited buffer for a missing file did not create it");
    CHECK(read_text(path).empty(), "the new file holds '%s'", read_text(path).c_str());

    keys({"Q", "ctrl+s"});
    CHECK(file_becomes(path, "Q"), "the edit to the new file did not save: '%s'", read_text(path).c_str());

    CHECK(unlink(path.c_str()) == 0, "could not remove the new file");
    keys({"ctrl+s"});
    CHECK(headless_wait_until([&](){ return(access(path.c_str(), F_OK) == 0); }, 5000),
          "saving after the file was deleted did not create it again");
}

internal void
scenario_mark_visible(void){
    write_text(work + "/m.txt", "abc\ndef\n");
    start(work, "m.txt");
    Application_Links app = test_app_links();
    View_ID view = get_active_view(&app, Access_Always);
    CHECK(!view_mark_is_set(&app, view), "a fresh view reports a mark");
    keys({"Right", "Right", "Down"});
    CHECK(!view_mark_is_set(&app, view), "moving the cursor set the mark");
    CHECK(view_get_mark_pos(&app, view) == 0, "moving the cursor moved the mark");
    keys({"alt+x", "type:set_mark", "Return"});
    CHECK(view_mark_is_set(&app, view), "set_mark did not set the mark");
    keys({"Right"});
    CHECK(view_mark_is_set(&app, view), "moving the cursor cleared the mark");
}

internal void
scenario_duplicate_line(void){
    write_text(work + "/lines.txt", "one\ntwo\n");
    start(work, "lines.txt");
    keys({"alt+x", "type:duplicate_line", "Return", "ctrl+s"});
    CHECK(file_becomes(work + "/lines.txt", "one\none\ntwo\n"), "lines.txt holds '%s'", read_text(work + "/lines.txt").c_str());
}

// Keys inside the loops that wait for input: the word-complete menu (typing and Backspace start it again), the
// lister's Up, Down, PageUp and PageDown, and a UI command bound to a key while a search waits.
internal void
scenario_query_inputs(void){
    write_text(work + "/q.txt", "one\nalpha alphabet\nal");
    start(work, "q.txt");
    keys({"ctrl+f", "type:alpha", "alt+x", "type:duplicate_line", "Return", "ctrl+s"});
    CHECK(file_becomes(work + "/q.txt", "one\nalpha alphabet\nalpha alphabet\nal"), "q.txt holds '%s'", read_text(work + "/q.txt").c_str());

    keys({"Down", "Down", "End", "alt+x", "type:word_complete_drop_down", "Return", "BackSpace", "type:lphab", "Return", "ctrl+s"});
    CHECK(file_becomes(work + "/q.txt", "one\nalpha alphabet\nalpha alphabet\nalphabet"), "q.txt holds '%s'", read_text(work + "/q.txt").c_str());

    keys({"alt+x", "type:duplicate_line", "Down", "Up", "Page_Down", "Page_Up", "Return", "ctrl+s"});
    CHECK(file_becomes(work + "/q.txt", "one\nalpha alphabet\nalpha alphabet\nalphabet\nalphabet"), "q.txt holds '%s'", read_text(work + "/q.txt").c_str());
}

internal void
scenario_keys(void){
    write_text(work + "/keys.cpp", "abc\ndef\n");
    start(work, "keys.cpp");
    keys({"End", "type:1", "Down", "Home", "type:2", "ctrl+l", "Up", "Home", "Delete", "End", "BackSpace",
          "ctrl+semicolon", "ctrl+z", "ctrl+y", "ctrl+s"});
    CHECK(file_becomes(work + "/keys.cpp", "abc1\n//de\n2def\n"), "keys.cpp holds '%s'", read_text(work + "/keys.cpp").c_str());
}

internal void
scenario_reload(void){
    write_text(work + "/reload.txt", "abc\n");
    start(work, "reload.txt");
    std::string path = work + "/reload.txt";
    write_text(path, "changed on disk\n");
    CHECK(buffer_becomes(path, "changed on disk\n"), "the first change was not reloaded");

    std::string replacement = work + "/replacement.txt";
    write_text(replacement, "older from disk\n");
    timespec old_times[] = {{1000000000, 0}, {1000000000, 0}};
    CHECK(utimensat(AT_FDCWD, replacement.c_str(), old_times, 0) == 0, "could not set the older timestamp");
    CHECK(rename(replacement.c_str(), path.c_str()) == 0, "could not replace the file");
    CHECK(buffer_becomes(path, "older from disk\n"), "the replacement with an older timestamp was not reloaded");
    keys({"Z", "ctrl+s"});
    CHECK(file_becomes(path, "Zolder from disk\n"), "reload.txt holds '%s'", read_text(path).c_str());
}

internal void
scenario_keep_unsaved(void){
    write_text(work + "/keep.txt", "abc\n");
    start(work, "keep.txt");
    keys({"Z"});
    write_text(work + "/keep.txt", "changed on disk\n");
    headless_wait_ms(2500);
    keys({"ctrl+s"});
    CHECK(file_becomes(work + "/keep.txt", "Zabc\n"), "keep.txt holds '%s'", read_text(work + "/keep.txt").c_str());

    std::string fifo = work + "/pipe";
    CHECK(mkfifo(fifo.c_str(), 0600) == 0, "could not create a test pipe");
    // Keep both ends open so this check stays bounded even if the guard regresses.
    int peer = open(fifo.c_str(), O_RDWR | O_NONBLOCK | O_CLOEXEC);
    if (peer != -1){
        Plat_Handle handle = {};
        b32 loaded = system_load_handle(0, &fifo[0], &handle);
        CHECK(!loaded, "the regular-file loader accepted a pipe");
        if (loaded){
            system_load_close(handle);
        }
        close(peer);
    }
    else{
        CHECK(false, "could not open the test pipe");
    }
}

internal void
scenario_quit(void){
    std::string file = work + "/quit.txt";
    write_text(file, "abc\n");
    start(work, "quit.txt");
    keys({"Z"});
    CHECK(buffer_text(file) == "Zabc\n", "the buffer edit did not take");
    CHECK(chmod(file.c_str(), 0444) == 0, "could not make the file read-only");

    keys({"ctrl+shift+k", "s"});
    CHECK(some_view_shows(file), "Save closed the buffer after the write failed");
    CHECK(buffer_text(file) == "Zabc\n", "closing the buffer lost the edit");

    headless_request_close();
    headless_settle();
    keys({"s"});
    CHECK(!headless_closed, "Save all and close exited after the write failed");
    CHECK(read_text(file) == "abc\n", "the read-only file changed");
    CHECK(buffer_text(file) == "Zabc\n", "quitting lost the edit");

    CHECK(chmod(file.c_str(), 0644) == 0, "could not restore write permissions");
    headless_request_close();
    headless_settle();
    keys({"s"});
    CHECK(headless_closed, "Save all and close did not exit after a successful save");
    CHECK(read_text(file) == "Zabc\n", "the edit was not written before exit");
}

internal void
scenario_load_project(void){
    mkdir((work + "/repo").c_str(), 0700);
    write_text(work + "/repo/project.5ed",
               "version(2);\nproject_name = \"5ed\";\n"
               "commands = { .report = { .linux = \"printf approved\", .out = \"*approval*\" } };\n"
               "fkey_command = { .F1 = \"report\" };\n");
    start(work + "/repo", 0);
    keys({"alt+x", "type:load_project", "Return"});
    CHECK(strcmp(headless_title, "5ed project: 5ed") == 0, "the window title is '%s'", headless_title);
    CHECK(!headless_closed, "the app ended during load_project");
    keys({"F1", "n"});
    CHECK(buffer_text("*approval*").empty(), "the declined project command ran");
    keys({"F1", "y"});
    CHECK(buffer_gets("*approval*", "approved"), "the approved project command did not run");
    keys({"alt+x", "type:load_project", "Return", "F1", "n"});
    CHECK(!headless_closed, "the app ended when reloading the project");
}

internal void
scenario_project_reprint(void){
    std::string repo = work + "/repo";
    std::string project = repo + "/project.5ed";
    std::string victim = work + "/victim.txt";
    mkdir(repo.c_str(), 0700);
    write_text(project, "version(2);\n// a comment that reprint drops\nproject_name = \"reprint\";\n");
    write_text(victim, "keep\n");
    start(repo, 0);
    keys({"alt+x", "type:load_project", "Return"});
    CHECK(strcmp(headless_title, "5ed project: reprint") == 0, "the window title is '%s'", headless_title);

    keys({"alt+x", "type:project_reprint", "Return"});
    CHECK(headless_wait_until([&](){ return(read_text(project).find("comment") == std::string::npos); }, 5000), "project.5ed was not rewritten: '%s'", read_text(project).c_str());
    std::string text = read_text(project);
    CHECK(text.find("version(2)") != std::string::npos && text.find("reprint") != std::string::npos, "the rewritten project is '%s'", text.c_str());
    struct stat info = {};
    CHECK(lstat(project.c_str(), &info) == 0 && S_ISREG(info.st_mode), "project.5ed is no longer a regular file");

    std::string kept = repo + "/kept.5ed";
    CHECK(rename(project.c_str(), kept.c_str()) == 0 && symlink(kept.c_str(), project.c_str()) == 0, "could not link the project file");
    write_text(kept, "version(2);\n// linked\nproject_name = \"reprint\";\n");
    keys({"alt+x", "type:project_reprint", "Return"});
    CHECK(headless_wait_until([&](){ return(read_text(kept).find("linked") == std::string::npos); }, 5000), "the linked project file was not rewritten");
    CHECK(lstat(project.c_str(), &info) == 0 && S_ISLNK(info.st_mode), "rewriting replaced your own link");

    if (geteuid() == 0){
        CHECK(unlink(project.c_str()) == 0 && symlink(victim.c_str(), project.c_str()) == 0 &&
              lchown(project.c_str(), 4242, 4242) == 0, "could not make another user's link");
        keys({"alt+x", "type:project_reprint", "Return"});
        CHECK(buffer_gets("*messages*", "Not rewriting " + project + ": it is a link owned by another user."), "no refusal for another user's link");
        CHECK(read_text(victim) == "keep\n", "reprint wrote through another user's link: '%s'", read_text(victim).c_str());
    }
}

internal void
scenario_notepad_like(void){
    write_text(work + "/n.txt", "hello\n");
    write_config({{"mode", "\"notepad-like\""}}, "");
    start(work, "n.txt");
    keys({"shift+Right", "shift+Right", "X", "ctrl+s"});
    CHECK(file_becomes(work + "/n.txt", "Xllo\n"), "n.txt holds '%s'", read_text(work + "/n.txt").c_str());
}

internal void
scenario_build_jump(void){
    mkdir((work + "/proj \"quoted\"").c_str(), 0700);
    write_text(work + "/proj \"quoted\"/target.txt", "one\ntwo\nthree\n");
    write_text(work + "/proj \"quoted\"/main.txt", "main\n");
    write_text(work + "/proj \"quoted\"/build.sh", "#!/bin/sh\necho \"target.txt:2:1: error: example\"\n"
               "echo \"stdin is $(readlink /proc/self/fd/0)\"\n"
               "echo \"ignored $(sed -n 's/^SigIgn:[[:space:]]*//p' /proc/self/status) end\"\n");
    chmod((work + "/proj \"quoted\"/build.sh").c_str(), 0755);
    // Give this process a stdin that is not /dev/null, so the check below sees what the build command gets.
    int stdin_pipe[2];
    if (pipe(stdin_pipe) == 0){
        dup2(stdin_pipe[0], STDIN_FILENO);
        close(stdin_pipe[0]);
    }
    start(work + "/proj \"quoted\"", "main.txt");
    keys({"alt+m"});
    CHECK(buffer_gets("*compilation*", "target.txt:2:1: error: example"), "the build output is '%s'", buffer_text("*compilation*").c_str());
    // Build commands read /dev/null, not the terminal 5ed came from, and get SIGPIPE back (5ed ignores it).
    CHECK(buffer_gets("*compilation*", "stdin is /dev/null"), "the build output is '%s'", buffer_text("*compilation*").c_str());
    CHECK(buffer_gets("*compilation*", " end"), "the build output is '%s'", buffer_text("*compilation*").c_str());
    {
        std::string out = buffer_text("*compilation*");
        size_t at = out.find("ignored ");
        unsigned long long mask = (at != std::string::npos) ? strtoull(out.c_str() + at + 8, 0, 16) : ~0ull;
        CHECK((mask & (1ull << (SIGPIPE - 1))) == 0, "the build command inherited an ignored SIGPIPE: '%s'", out.c_str());
    }
    keys({"alt+shift+m", "Z", "ctrl+s"});
    CHECK(file_becomes(work + "/proj \"quoted\"/target.txt", "one\nZtwo\nthree\n"), "target.txt holds '%s'", read_text(work + "/proj \"quoted\"/target.txt").c_str());
}

internal i32
line_count(const std::string &path){
    std::string text = read_text(path);
    return((i32)std::count(text.begin(), text.end(), '\n'));
}

internal void
scenario_build_untrusted(void){
    std::string up = work + "/up";
    std::string script = up + "/build.sh";
    std::string runs = up + "/runs.txt";
    mkdir(up.c_str(), 0700);
    mkdir((up + "/proj").c_str(), 0700);
    write_text(up + "/proj/main.txt", "main\n");
    write_text(script, "#!/bin/sh\necho run >> runs.txt\nls -l /proc/$$/fd > fds.txt 2>&1\n");
    chmod(script.c_str(), 0777);
    start(up + "/proj", "main.txt");

    keys({"alt+m"});
    CHECK(buffer_gets("*messages*", "Ignoring " + script + ": other users can change it."), "no refusal for a world-writable script: '%s'", buffer_text("*messages*").c_str());
    CHECK(buffer_gets("*compilation*", "could not find build.sh or Makefile"), "the build output is '%s'", buffer_text("*compilation*").c_str());
    CHECK(line_count(runs) == 0, "the world-writable script ran");

    chmod(script.c_str(), 0755);
    struct rlimit limit = {};
    if (getrlimit(RLIMIT_NOFILE, &limit) == 0 && limit.rlim_cur < 1600 && limit.rlim_max >= 1600){
        limit.rlim_cur = 1600;
        setrlimit(RLIMIT_NOFILE, &limit);
    }
    int null_fd = open("/dev/null", O_RDONLY);
    int high = (null_fd != -1)?dup2(null_fd, 1500):-1;
    if (null_fd != -1 && null_fd != high){
        close(null_fd);
    }
    keys({"alt+m"});
    CHECK(headless_wait_until([&](){ return(line_count(runs) == 1); }, 5000), "the script did not run once its mode was fixed");
    if (high != -1){
        CHECK(read_text(up + "/fds.txt").find(" 1500 -> ") == std::string::npos, "the build inherited descriptor 1500");
        close(high);
    }
    std::string fds = read_text(up + "/fds.txt");
    CHECK(fds.find("eventpoll") == std::string::npos && fds.find("timerfd") == std::string::npos &&
          fds.find("eventfd") == std::string::npos && fds.find("inotify") == std::string::npos,
          "the build inherited editor descriptors:\n%s", fds.c_str());

    chmod(up.c_str(), 0777);
    keys({"alt+m"});
    CHECK(buffer_gets("*messages*", "Ignoring " + script + ": other users can replace it."), "no refusal for a script in a world-writable folder");
    chmod(up.c_str(), 01777);
    keys({"alt+m"});
    CHECK(headless_wait_until([&](){ return(line_count(runs) == 2); }, 5000), "the script in a sticky folder did not run");
    chmod(up.c_str(), 0700);

    if (geteuid() == 0){
        CHECK(chown(script.c_str(), 4242, 4242) == 0, "could not give the script to another user");
        keys({"alt+m"});
        CHECK(buffer_gets("*messages*", "Ignoring " + script + ": it is owned by another user."), "no refusal for another user's script");
        CHECK(chown(script.c_str(), 0, 0) == 0, "could not take the script back");
        CHECK(chown(up.c_str(), 4242, 4242) == 0, "could not give the folder to another user");
        keys({"alt+m"});
        CHECK(buffer_gets("*messages*", "Ignoring " + script + ": its folder is owned by another user."), "no refusal for a script in another user's folder");
        CHECK(chown(up.c_str(), 0, 0) == 0, "could not take the folder back");
        std::string real = work + "/real.sh";
        write_text(real, "#!/bin/sh\necho link >> runs.txt\n");
        chmod(real.c_str(), 0755);
        CHECK(rename(script.c_str(), (up + "/kept.sh").c_str()) == 0 && symlink(real.c_str(), script.c_str()) == 0 &&
              lchown(script.c_str(), 4242, 4242) == 0, "could not make another user's link");
        keys({"alt+m"});
        CHECK(buffer_gets("*messages*", "Ignoring " + script + ": it is a link owned by another user."), "no refusal for another user's link");
        CHECK(unlink(script.c_str()) == 0 && rename((up + "/kept.sh").c_str(), script.c_str()) == 0, "could not restore the script");
        keys({"alt+m"});
        CHECK(headless_wait_until([&](){ return(line_count(runs) == 3); }, 5000), "the script did not run once it was owned again");
    }
    CHECK(line_count(runs) == ((geteuid() == 0)?3:2), "a refused script ran: %d runs", line_count(runs));
}

internal void
scenario_host_build(void){
    std::string proj = work + "/proj";
    std::string log = work + "/flatpak.log";
    mkdir(proj.c_str(), 0700);
    mkdir((work + "/bin").c_str(), 0700);
    write_text(proj + "/main.txt", "main\n");
    write_text(proj + "/build.sh", "#!/bin/sh\necho \"built in $(basename \"$(pwd)\")\"\n");
    chmod((proj + "/build.sh").c_str(), 0755);
    CHECK(fake_flatpak_spawn_install(work + "/bin", log), "could not install the fake flatpak-spawn");
    start(proj, "main.txt");
    keys({"alt+m"});
    CHECK(buffer_gets("*compilation*", "built in proj"), "the build output is '%s', messages '%s'", buffer_text("*compilation*").c_str(), buffer_text("*messages*").c_str());
    std::string args = read_text(log);
    CHECK(args.find("--host\n--watch-bus\n--directory=" + proj) == 0, "flatpak-spawn arguments:\n%s", args.c_str());
    fake_flatpak_spawn_remove();
}

internal void
git_environment(void){
    if (system("command -v git > /dev/null 2>&1") != 0){
        printf("SKIP: git is not installed\n");
        exit(77);
    }
    setenv("HOME", work.c_str(), 1);
    setenv("GIT_CONFIG_GLOBAL", "/dev/null", 1);
    setenv("GIT_AUTHOR_NAME", "Test", 1);
    setenv("GIT_AUTHOR_EMAIL", "t@example.com", 1);
    setenv("GIT_COMMITTER_NAME", "Test", 1);
    setenv("GIT_COMMITTER_EMAIL", "t@example.com", 1);
}

internal b32
git_repo(const std::string &dir, const std::string &setup){
    git_environment();
    return(shell("mkdir -p " + dir + " && cd " + dir + " && git init -q -b main . && " + setup));
}

internal void
scenario_git_open_and_close(void){
    CHECK(git_repo(work + "/r", "printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first && printf 'two\\n' >> a.txt && printf 'bbb\\n' > b.txt && printf 'ccc\\n' > c.txt"), "could not make the repository");
    start(work + "/r", "a.txt");
    keys({"alt+g", "j", "e", "Z", "ctrl+s"});
    CHECK(file_becomes(work + "/r/b.txt", "Zbbb\n"), "b.txt holds '%s'", read_text(work + "/r/b.txt").c_str());
    CHECK(read_text(work + "/r/a.txt") == "one\ntwo\n", "a.txt changed");
    CHECK(read_text(work + "/r/c.txt") == "ccc\n", "c.txt changed");
    keys({"alt+g", "x", "q"});
    CHECK(git_panel.in_use && !git_panel.menu_open, "q should dismiss just the Git menu");
    keys({"q", "Y", "ctrl+s"});
    CHECK(file_becomes(work + "/r/b.txt", "ZYbbb\n"), "after q the editor did not get the key: b.txt holds '%s'", read_text(work + "/r/b.txt").c_str());
}

internal void
scenario_git_commit(void){
    CHECK(git_repo(work + "/r", "printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first && printf 'two\\n' >> a.txt"), "could not make the repository");
    start(work + "/r", "a.txt");
    keys({"alt+g", "space"});
    CHECK(command_becomes("cd " + work + "/r && git diff --cached --name-only", "a.txt"), "space did not stage a.txt");
    keys({"c", "type:Second commit", "Return"});
    CHECK(command_becomes("cd " + work + "/r && git log -1 --format=%s", "Second commit"), "the commit box did not commit");
    CHECK(shell_output("cd " + work + "/r && git status --porcelain").empty(), "the work tree is not clean after the commit");
}

internal void
scenario_git_branches(void){
    git_environment();
    CHECK(shell("cd " + work + " && git init -q -b main --bare remote.git && git clone -q remote.git clone 2> /dev/null && cd clone && printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first && git push -q origin main"), "could not make the repositories");
    start(work + "/clone", "a.txt");
    keys({"alt+g", "3", "n", "type:topic", "Return"});
    CHECK(command_becomes("cd " + work + "/clone && git branch --show-current", "topic"), "n and a name did not make and check out a branch");
    keys({"P", "y"});
    CHECK(command_becomes("git --git-dir=" + work + "/remote.git rev-parse --verify -q refs/heads/topic > /dev/null && echo pushed", "pushed"), "P and y did not push the branch");
}

internal void
scenario_git_drop_commit(void){
    CHECK(git_repo(work + "/r", "for n in one two three; do printf '%s\\n' $n > $n.txt; git add $n.txt; git commit -q -m $n; done"), "could not make the repository");
    start(work + "/r", "one.txt");
    keys({"alt+g", "4", "j", "d", "y"});
    CHECK(command_becomes("cd " + work + "/r && git log --format=%s | tr '\\n' ' '", "three one "), "d and y did not drop the commit");
}

internal void
scenario_git_stage_hunk(void){
    CHECK(git_repo(work + "/r", "seq 1 30 > big.txt && git add big.txt && git commit -q -m base && sed -i -e 's/^2$/two/' -e 's/^28$/twenty-eight/' big.txt"), "could not make the repository");
    start(work + "/r", "big.txt");
    keys({"alt+g", "Return", "a", "space"});
    CHECK(command_becomes("cd " + work + "/r && git diff --cached | grep -c '^+two$'", "1"), "the first hunk is not staged");
    CHECK(shell_output("cd " + work + "/r && git diff --cached | grep -c twenty-eight") == "0", "the second hunk is staged too");
}

internal void
scenario_git_worktrees(void){
    CHECK(git_repo(work + "/r", "printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first"), "could not make the repository");
    start(work + "/r", "a.txt");
    keys({"alt+g", "3", "bracketright", "bracketright", "bracketright", "n", "type:side", "Return"});
    CHECK(command_becomes("cd " + work + "/r && git worktree list | grep -c side", "1"), "n and a folder did not add a worktree");
    keys({"j", "d", "y"});
    CHECK(command_becomes("cd " + work + "/r && git worktree list | grep -c side", "0"), "d and y did not remove the worktree");
}

internal void
write_agent_script(const std::string &name, const std::string &body){
    mkdir((work + "/agent").c_str(), 0700);
    write_text(work + "/agent/" + name, body);
    chmod((work + "/agent/" + name).c_str(), 0755);
}

global const char *agent_sh =
"#!/bin/sh\n"
"stty size > \"$AGENT_OUT/size.txt\"\n"
"echo \"$$\" > \"$AGENT_OUT/pid.txt\"\n"
"printf 'ready: '\n"
"read line\n"
"echo \"$line\" > \"$AGENT_OUT/line.txt\"\n"
"echo \"edited by the agent\" > \"$AGENT_OUT/${AGENT_FILE:-notes.txt}\"\n"
"if [ -n \"${AGENT_CREATE:-}\" ]; then\n"
"    sleep 1\n"
"    echo \"made by the agent\" > \"$AGENT_OUT/$AGENT_CREATE\"\n"
"fi\n"
"sleep 300\n";

internal std::string
agents_block(const std::string &env){
    return("agents = {\n    .fake = { .command = \"" + work + "/agent/agent.sh\", .env = { .AGENT_OUT = \"" + work + "/agent\"" + env + " } },\n};\n");
}

internal void
scenario_agent_pane(void){
    write_agent_script("agent.sh", agent_sh);
    write_text(work + "/agent/notes.txt", "original\n");
    write_config({}, agents_block(""));
    start(work + "/agent", "notes.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/size.txt").empty()); }, 10000), "the program did not start");
    int rows = 0, cols = 0;
    sscanf(read_text(work + "/agent/size.txt").c_str(), "%d %d", &rows, &cols);
    CHECK(cols >= 10 && cols < 80 && rows >= 10 && rows <= 60, "the terminal is %d rows and %d columns, expected a pane of this window (fewer than 80 columns)", rows, cols);
    keys({"type:hello 5ed", "Return"});
    CHECK(file_becomes(work + "/agent/line.txt", "hello 5ed\n"), "the program read '%s'", read_text(work + "/agent/line.txt").c_str());
    CHECK(buffer_becomes(work + "/agent/notes.txt", "edited by the agent\n"), "the editor shows '%s'", buffer_text(work + "/agent/notes.txt").c_str());
    keys({"ctrl+comma", "Z", "ctrl+s"});
    CHECK(file_becomes(work + "/agent/notes.txt", "Zedited by the agent\n"), "notes.txt holds '%s'", read_text(work + "/agent/notes.txt").c_str());
    headless_request_close();
    headless_settle();
    CHECK(headless_closed, "the app did not end");
    CHECK(!agent_any_running(), "the agent was still running after closing the editor");
}

internal std::vector<View_ID> views_in_order(void);

internal void
scenario_agent_commands(void){
    write_agent_script("agent.sh", agent_sh);
    write_text(work + "/agent/notes.txt", "original\n");
    write_config({}, agents_block(""));
    start(work + "/agent", "notes.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/size.txt").empty()); }, 10000), "the program did not start");
    Application_Links app = test_app_links();
    View_ID agent_view = get_active_view(&app, Access_Always);
    size_t before = views_in_order().size();
    keys({"alt+x", "type:open_panel_vsplit", "Return"});
    CHECK(views_in_order().size() == before + 1, "Alt+X in the agent pane did not run a command (%zu panels, expected %zu)", views_in_order().size(), before + 1);
    view_set_active(&app, agent_view);
    keys({"type:hello", "Return"});
    CHECK(file_becomes(work + "/agent/line.txt", "hello\n"), "the program read '%s' after the command ran", read_text(work + "/agent/line.txt").c_str());
}

internal void
scenario_agent_follow(void){
    write_agent_script("agent.sh", agent_sh);
    write_text(work + "/agent/a.txt", "aaa\n");
    write_text(work + "/agent/b.txt", "bbb\n");
    write_config({{"agent_follow_edits", "true"}}, agents_block(", .AGENT_FILE = \"b.txt\""));
    mkdir((work + "/agent").c_str(), 0700);
    start(work + "/agent", "a.txt", "b.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/size.txt").empty()); }, 10000), "the agent did not start");
    keys({"type:hello", "Return"});
    CHECK(buffer_becomes(work + "/agent/b.txt", "edited by the agent\n"), "b.txt in the editor is '%s'", buffer_text(work + "/agent/b.txt").c_str());
    CHECK(headless_wait_until([&](){ return(some_view_shows(work + "/agent/b.txt")); }, 5000), "no panel shows b.txt");
    keys({"ctrl+comma", "Z", "ctrl+s"});
    CHECK(file_becomes(work + "/agent/b.txt", "edited by the agentZ\n"), "b.txt holds '%s' and a.txt holds '%s'", read_text(work + "/agent/b.txt").c_str(), read_text(work + "/agent/a.txt").c_str());
    CHECK(read_text(work + "/agent/a.txt") == "aaa\n", "a.txt changed");
}

internal Buffer_Cursor
cursor_of_view_showing(const std::string &name){
    Application_Links app = test_app_links();
    Buffer_ID buffer = get_buffer_by_file_name(&app, SCu8((u8*)name.c_str(), name.size()), Access_Always);
    for (View_ID view = get_view_next(&app, 0, Access_Always); view != 0; view = get_view_next(&app, view, Access_Always)){
        if (buffer != 0 && view_get_buffer(&app, view, Access_Always) == buffer){
            return(view_compute_cursor(&app, view, seek_pos(view_get_cursor_pos(&app, view))));
        }
    }
    return(Buffer_Cursor{});
}

global const char *agent_edit_sh =
"#!/bin/sh\n"
"echo \"$$\" > \"$AGENT_OUT/pid.txt\"\n"
"printf 'ready: '\n"
"read line\n"
"sed -i '20s/.*/changed twenty/' \"$AGENT_OUT/big.txt\"\n"
"echo started > \"$AGENT_OUT/step1.txt\"\n"
"read line\n"
"printf 'tail one\\ntail two\\ntail three\\n' >> \"$AGENT_OUT/big.txt\"\n"
"echo started > \"$AGENT_OUT/step2.txt\"\n"
"sleep 300\n";

internal void
scenario_agent_follow_cursor(void){
    write_agent_script("agent.sh", agent_edit_sh);
    std::string text;
    for (int i = 1; i <= 40; i += 1){
        text += "line " + std::to_string(i) + "\n";
    }
    write_text(work + "/agent/big.txt", text);
    write_config({{"agent_follow_edits", "true"}}, agents_block(""));
    start(work + "/agent", "big.txt");
    keys({"alt+a", "Return"});
    keys({"type:go", "Return"});
    CHECK(buffer_gets(work + "/agent/big.txt", "changed twenty"), "the editor did not show the first edit");
    CHECK(headless_wait_until([&](){ return(cursor_of_view_showing(work + "/agent/big.txt").line == 20); }, 5000),
          "the cursor is on line %lld after an edit of line 20", (long long)cursor_of_view_showing(work + "/agent/big.txt").line);
    keys({"type:go", "Return"});
    CHECK(buffer_gets(work + "/agent/big.txt", "tail three"), "the editor did not show the second edit");
    CHECK(headless_wait_until([&](){ return(cursor_of_view_showing(work + "/agent/big.txt").line >= 43); }, 5000),
          "the cursor is on line %lld after three lines were added at the end", (long long)cursor_of_view_showing(work + "/agent/big.txt").line);
}

global const char *agent_delete_sh =
"#!/bin/sh\n"
"printf 'ready: '\n"
"read line\n"
"sed -i '5,34d' \"$AGENT_OUT/big.txt\"\n"
"echo deleted > \"$AGENT_OUT/step1.txt\"\n"
"sleep 300\n";

internal void
scenario_agent_follow_delete(void){
    write_agent_script("agent.sh", agent_delete_sh);
    std::string text;
    for (int i = 1; i <= 40; i += 1){
        text += "line " + std::to_string(i) + "\n";
    }
    write_text(work + "/agent/big.txt", text);
    write_config({{"agent_follow_edits", "true"}},
                 "agents = {\n    .claude = { .command = \"" + work + "/agent/agent.sh\", .env = { .AGENT_OUT = \"" + work + "/agent\" } },\n};\n");
    start(work + "/agent", "big.txt");
    keys({"alt+a", "Return"});
    // The deletion plays for 2 seconds, and keys() would settle through all of
    // it when the reload lands before the app goes quiet.
    keys_no_settle({"type:go", "Return"});
    std::string expected_gone;
    for (int i = 5; i <= 34; i += 1){
        expected_gone += "line " + std::to_string(i) + "\n";
    }
    CHECK(headless_wait_until([&](){ return(agent_typing.active && agent_typing.erasing); }, 5000),
          "follow mode did not play the deletion");
    CHECK(agent_typing.deleted_len == (i64)expected_gone.size() &&
          std::string(agent_typing.deleted, (size_t)agent_typing.deleted_len) == expected_gone,
          "the deletion shows '%.*s'", (int)agent_typing.deleted_len, agent_typing.deleted ? agent_typing.deleted : "");
    CHECK(agent_typing.kind == AgentCursor_Claude, "the cursor is kind %d, not the Claude cursor", agent_typing.kind);
    CHECK(std::string(agent_typing.agent_name) == "claude", "the tag names '%s'", agent_typing.agent_name);
    CHECK(buffer_gets(work + "/agent/big.txt", "line 35"), "the editor lost the text after the deletion");
    CHECK(headless_wait_until([&](){ return(!agent_typing.active); }, 5000), "the deletion never finished");
    CHECK(cursor_of_view_showing(work + "/agent/big.txt").line == 5,
          "the cursor is on line %lld after lines 5 to 34 were deleted", (long long)cursor_of_view_showing(work + "/agent/big.txt").line);

    // New text comes in at 80 characters a second, or within 3 seconds when it
    // is long, and each character fades in over a fifth of a second or so.
    CHECK(agent_typing_speed(40) == 80.f && agent_typing_speed(600) == 200.f,
          "typing speeds %f and %f", agent_typing_speed(40), agent_typing_speed(600));
    Agent_Typing saved = agent_typing;
    agent_typing.speed = 80.f;
    agent_typing.elapsed = 0.1f;
    f32 first = agent_typing_alpha(0);
    f32 newest = agent_typing_alpha(8);
    agent_typing.elapsed = 1.f;
    f32 settled = agent_typing_alpha(0);
    agent_typing = saved;
    CHECK(first > 0.f && first < 1.f, "the first character is at %f a tenth of a second after it appeared", first);
    CHECK(newest == 0.f, "a character that is just appearing is at %f", newest);
    CHECK(settled == 1.f, "a character a second old is at %f", settled);
}

internal void
scenario_agent_follow_interrupt(void){
    write_agent_script("agent.sh", agent_sh);
    write_text(work + "/agent/a.txt", std::string(300, 'a'));
    write_text(work + "/agent/b.txt", "another buffer");
    write_config({{"agent_follow_edits", "true"}}, agents_block(""));
    start(work + "/agent", "a.txt", "b.txt");
    Application_Links app = test_app_links();
    View_ID editor = get_active_view(&app, Access_Always);
    Buffer_ID a = view_get_buffer(&app, editor, Access_Always);
    Buffer_ID b = get_buffer_by_name(&app, string_u8_litexpr("b.txt"), Access_Always);
    keys({"alt+a", "Return"});

    agent_follow_to(&app, a, Ii64(0, 300));
    CHECK(agent_typing.active, "the edit did not start playing");
    keys_no_settle({"ctrl+shift+f"});
    headless_step();
    CHECK(!agent_follow_is_on() && !agent_typing.active, "turning off follow left an edit playing");
    CHECK(view_get_cursor_pos(&app, editor) == 300, "follow did not settle at the end of the edit");

    keys({"ctrl+shift+f"});
    agent_follow_to(&app, a, Ii64(0, 300));
    CHECK(agent_typing.active, "the second edit did not start playing");
    CHECK(view_set_buffer(&app, editor, b, 0), "could not switch to b.txt");
    view_set_cursor_and_preferred_x(&app, editor, seek_pos(2));
    agent_typing_step(&app, 0.1f);
    CHECK(!agent_typing.active, "animation continued in a different buffer");
    CHECK(view_get_cursor_pos(&app, editor) == 2, "animation moved the cursor in b.txt");

    agent_follow_to(&app, a, Ii64(0, 300));
    Rect_f32 rect = view_get_screen_rect(&app, editor);
    headless_mouse_move((i32)(rect.x0 + 40), (i32)(rect.y0 + 80));
    headless_mouse_button(true);
    headless_mouse_button(false);
    CHECK(get_active_view(&app, Access_Always) == editor, "click did not activate the editor");
    CHECK(!agent_follow_is_on() && !agent_typing.active, "clicking into the editor left follow active");
}

internal void
scenario_agent_touched(void){
    write_agent_script("agent.sh", agent_sh);
    write_text(work + "/agent/a.txt", "aaa\n");
    write_config({{"agent_follow_edits", "true"}, {"agent_open_touched_files", "true"}}, agents_block(", .AGENT_FILE = \"a.txt\", .AGENT_CREATE = \"created.txt\""));
    start(work + "/agent", "a.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/size.txt").empty()); }, 10000), "the agent did not start");
    keys({"type:hello", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/created.txt").empty()); }, 10000), "the agent did not make created.txt");
    CHECK(buffer_becomes(work + "/agent/created.txt", "made by the agent\n"), "created.txt in the editor is '%s'", buffer_text(work + "/agent/created.txt").c_str());
    keys({"ctrl+comma", "Z", "ctrl+s"});
    CHECK(file_becomes(work + "/agent/created.txt", "Zmade by the agent\n"), "created.txt holds '%s'", read_text(work + "/agent/created.txt").c_str());
}

global const char *mouse_sh =
"#!/bin/sh\n"
"stty size > \"$AGENT_OUT/size.txt\"\n"
"stty raw -echo\n"
"printf '\\033[?1002h\\033[?1006h'\n"
"echo ready > \"$AGENT_OUT/mouse-ready.txt\"\n"
"while :; do\n"
"    byte=$(dd bs=1 count=1 2> /dev/null | od -An -tx1)\n"
"    echo $byte >> \"$AGENT_OUT/mouse.txt\"\n"
"done\n";

internal std::string
mouse_text(void){
    std::string raw = read_text(work + "/agent/mouse.txt");
    std::string result;
    int value = 0;
    int digits = 0;
    for (size_t i = 0; i < raw.size(); i += 1){
        char c = raw[i];
        int d = (c >= '0' && c <= '9') ? c - '0' : (c >= 'a' && c <= 'f') ? c - 'a' + 10 : -1;
        if (d < 0){
            continue;
        }
        value = value*16 + d;
        digits += 1;
        if (digits == 2){
            result += (value == 27) ? '^' : (char)value;
            value = 0;
            digits = 0;
        }
    }
    return(result);
}

internal void
scenario_agent_mouse(void){
    write_agent_script("mouse.sh", mouse_sh);
    write_text(work + "/agent/a.txt", "aaa\n");
    write_config({}, "agents = {\n    .mouse = { .command = \"" + work + "/agent/mouse.sh\", .env = { .AGENT_OUT = \"" + work + "/agent\" } },\n};\n");
    start(work + "/agent", "a.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/mouse-ready.txt").empty()); }, 10000), "the program did not start");
    headless_wait_ms(300);
    int rows = 0, cols = 0;
    sscanf(read_text(work + "/agent/size.txt").c_str(), "%d %d", &rows, &cols);
    headless_mouse_move(300, 300);
    headless_mouse_button(true);
    headless_mouse_move(340, 340);
    headless_mouse_button(false);
    headless_mouse_wheel(-15);
    CHECK(headless_wait_until([&](){ std::string text = mouse_text(); size_t wheel = text.find("^[<64;"); return(wheel != std::string::npos && text.find('M', wheel) != std::string::npos); }, 10000), "no wheel report: the program got '%s'", mouse_text().c_str());
    std::string got = mouse_text();
    size_t at = 0;
    b32 in_order = true;
    for (const char *part : {"^[<0;", "M", "^[<32;", "M", "^[<0;", "m", "^[<64;", "M"}){
        size_t found = got.find(part, at);
        if (found == std::string::npos){
            in_order = false;
            break;
        }
        at = found + strlen(part);
    }
    CHECK(in_order, "the program got '%s', expected a press, a drag, a release and a wheel step in the SGR encoding", got.c_str());
    int press_col = 0, press_row = 0;
    CHECK(sscanf(got.c_str(), "^[<0;%d;%d", &press_col, &press_row) == 2 && press_col >= 1 && press_col <= cols && press_row >= 1 && press_row <= rows,
          "the press is at column %d row %d, outside the %d by %d screen", press_col, press_row, cols, rows);

    size_t before = mouse_text().size();
    headless_mouse_move(300, 200);
    headless_mouse_button(true, true);
    headless_mouse_move(340, 200);
    headless_mouse_button(false, true);
    headless_wait_ms(500);
    CHECK(mouse_text().size() == before, "a click with Shift held reached the program ('%s')", mouse_text().c_str());
}

global const char *select_sh =
"#!/bin/sh\n"
"rows=$(stty size | cut -d' ' -f1)\n"
"printf '\\033[2J\\033[H'\n"
"i=1\n"
"while [ \"$i\" -le \"$rows\" ]; do\n"
"    printf 'abcdefghij klmnopq'\n"
"    i=$((i + 1))\n"
"    [ \"$i\" -le \"$rows\" ] && printf '\\r\\n'\n"
"done\n"
"echo ready > \"$AGENT_OUT/select-ready.txt\"\n"
"while :; do\n"
"    IFS= read -r line\n"
"    printf '%s\\n' \"$line\" >> \"$AGENT_OUT/select.txt\"\n"
"done\n";

internal std::string
select_line(int n){
    std::string text = read_text(work + "/agent/select.txt");
    size_t at = 0;
    for (int i = 1; i < n; i += 1){
        at = text.find('\n', at);
        if (at == std::string::npos){
            return(std::string());
        }
        at += 1;
    }
    size_t end = text.find('\n', at);
    return(end == std::string::npos ? std::string() : text.substr(at, end - at));
}

internal void
scenario_agent_select(void){
    write_agent_script("select.sh", select_sh);
    write_text(work + "/agent/a.txt", "aaa\n");
    write_config({}, "agents = {\n    .select = { .command = \"" + work + "/agent/select.sh\", .env = { .AGENT_OUT = \"" + work + "/agent\" } },\n};\n");
    start(work + "/agent", "a.txt");
    keys({"alt+a", "Return"});
    CHECK(headless_wait_until([&](){ return(!read_text(work + "/agent/select-ready.txt").empty()); }, 10000), "the program did not start");
    headless_wait_ms(300);

    headless_mouse_move(258, 300);
    headless_mouse_button(true);
    headless_mouse_button(false);
    headless_mouse_button(true);
    headless_mouse_button(false);
    keys({"ctrl+shift+c", "ctrl+shift+v", "Return"});
    CHECK(headless_wait_until([&](){ return(!select_line(1).empty()); }, 10000), "nothing was pasted");
    CHECK(select_line(1) == "abcdefghij", "a double click gave '%s', expected the word 'abcdefghij'", select_line(1).c_str());

    headless_mouse_move(258, 300);
    for (int i = 0; i < 3; i += 1){
        headless_mouse_button(true);
        headless_mouse_button(false);
    }
    keys({"ctrl+shift+c", "ctrl+shift+v", "Return"});
    CHECK(headless_wait_until([&](){ return(!select_line(2).empty()); }, 10000), "nothing was pasted");
    CHECK(select_line(2) == "abcdefghij klmnopq", "a triple click gave '%s', expected the whole line", select_line(2).c_str());

    headless_mouse_move(238, 300);
    headless_mouse_button(true);
    headless_mouse_move(300, 300);
    headless_mouse_move(358, 300);
    headless_mouse_button(false);
    keys({"ctrl+shift+c", "ctrl+shift+v", "Return"});
    CHECK(headless_wait_until([&](){ return(!select_line(3).empty()); }, 10000), "nothing was pasted");
    std::string part = select_line(3);
    CHECK(std::string("abcdefghij klmnopq").find(part) != std::string::npos, "a drag gave '%s', which is not part of the line", part.c_str());
    CHECK(part.find(' ') != std::string::npos, "a drag over 120 pixels gave '%s', expected text over the space of the line", part.c_str());
}

internal void
write_theme(const std::string &path, const std::string &back, const std::string &extra){
    std::string text = read_text(build_dir() + "/themes/theme-5ed.5ed");
    size_t at = text.find("\ndefcolor_back");
    size_t end = text.find('\n', at + 1);
    text.replace(at + 1, end - at - 1, "defcolor_back = " + back + ";");
    write_text(path, extra + text);
}

internal void
scenario_theme_reload(void){
    mkdir((work + "/config/5ed").c_str(), 0700);
    mkdir((work + "/config/5ed/themes").c_str(), 0700);
    mkdir((work + "/data/5ed").c_str(), 0700);
    mkdir((work + "/data/5ed/themes").c_str(), 0700);
    std::string theme = work + "/config/5ed/themes/live.5ed";
    write_config({{"default_theme_name", "\"live\""}}, "");
    write_theme(theme, "0xFF102030", "");
    write_text(work + "/t.txt", "abc\n");
    start(work, "t.txt");
    CHECK(finalize_color(defcolor_back, 0) == 0xFF102030, "the first background is %08x", finalize_color(defcolor_back, 0));
    CHECK(theme_style(style_panel_border, 0, 16, 3) == 3, "the default panel border is %d", theme_style(style_panel_border, 0, 16, 3));

    write_theme(theme, "0xFF304050", "");
    CHECK(headless_wait_until([&](){ return(finalize_color(defcolor_back, 0) == 0xFF304050); }, 5000), "after the write the background is %08x", finalize_color(defcolor_back, 0));

    write_theme(theme + ".new", "0xFF506070", "version(99);\n");
    rename((theme + ".new").c_str(), theme.c_str());
    CHECK(buffer_gets("*messages*", "this theme is version 99"), "no message about the newer version: '%s'", buffer_text("*messages*").c_str());
    CHECK(finalize_color(defcolor_back, 0) == 0xFF304050, "a theme of version 99 changed the background to %08x", finalize_color(defcolor_back, 0));

    write_theme(theme, "0xFF304050", "");
    std::string text = read_text(theme) + "style_panel_border = 12;\n";
    write_text(theme, text);
    CHECK(headless_wait_until([&](){ return(theme_style(style_panel_border, 0, 16, 3) == 12); }, 5000), "style_panel_border is %d", theme_style(style_panel_border, 0, 16, 3));
}

internal void
scenario_save_to_query(void){
    write_text(work + "/a.txt", "abc\n");
    start(work, "a.txt");
    keys({"alt+x", "type:save_to_query", "Return", "type:b.txt", "Return"});
    CHECK(file_becomes(work + "/b.txt", "abc\n"), "b.txt holds '%s'", read_text(work + "/b.txt").c_str());
    CHECK(read_text(work + "/a.txt") == "abc\n", "a.txt changed");
    CHECK(buffer_becomes(work + "/b.txt", "abc\n"), "the editor shows '%s' for b.txt", buffer_text(work + "/b.txt").c_str());
    CHECK(buffer_text(work + "/a.txt").empty(), "the buffer of a.txt is still open");

    write_text(work + "/b.txt", "first external change\n");
    CHECK(buffer_becomes(work + "/b.txt", "first external change\n"), "the first external change after Save As was not reloaded");
}

internal void
scenario_rename_file_query(void){
    write_text(work + "/r.txt", "abc\n");
    write_text(work + "/readonly.txt", "keep\n");
    CHECK(chmod((work + "/readonly.txt").c_str(), 0444) == 0, "could not make the destination read-only");
    start(work, "r.txt");
    keys({"alt+x", "type:rename_file_query", "Return", "type:readonly.txt", "Return"});
    CHECK(buffer_gets("*messages*", "Could not save"), "no save failure was reported");
    CHECK(read_text(work + "/r.txt") == "abc\n", "the failed rename deleted the source");
    CHECK(read_text(work + "/readonly.txt") == "keep\n", "the failed rename changed the destination");
    CHECK(some_view_shows(work + "/r.txt"), "the failed rename closed the source buffer");

    keys({"alt+x", "type:rename_file_query", "Return", "type:s.txt", "Return"});
    CHECK(file_becomes(work + "/s.txt", "abc\n"), "s.txt holds '%s'", read_text(work + "/s.txt").c_str());
    CHECK(headless_wait_until([&](){ return(access((work + "/r.txt").c_str(), F_OK) != 0); }, 5000), "r.txt is still on disk");
    CHECK(buffer_becomes(work + "/s.txt", "abc\n"), "the editor shows '%s' for s.txt", buffer_text(work + "/s.txt").c_str());

    keys({"alt+x", "type:make_directory_query", "Return", "type:folder with spaces", "Return"});
    struct stat folder = {};
    CHECK(stat((work + "/folder with spaces").c_str(), &folder) == 0 && S_ISDIR(folder.st_mode),
          "the folder name was not treated literally");
    keys({"alt+x", "type:rename_file_query", "Return", "type:note \"quoted\".txt", "Return"});
    CHECK(buffer_becomes(work + "/note \"quoted\".txt", "abc\n"), "the quoted filename did not open");
    keys({"alt+x", "type:delete_file_query", "Return", "y"});
    CHECK(access((work + "/note \"quoted\".txt").c_str(), F_OK) != 0, "the quoted filename was not deleted");
}

internal std::vector<View_ID>
views_in_order(void){
    Application_Links app = test_app_links();
    std::vector<View_ID> result;
    for (View_ID view = get_view_next(&app, 0, Access_Always); view != 0; view = get_view_next(&app, view, Access_Always)){
        if (!view_get_is_passive(&app, view)){
            result.push_back(view);
        }
    }
    return(result);
}

internal void
scenario_panels(void){
    write_text(work + "/a.txt", "abc\n");
    start(work, "a.txt");
    keys({"alt+x", "type:open_panel_vsplit", "Return", "alt+x", "type:open_panel_vsplit", "Return"});
    Application_Links app = test_app_links();
    std::vector<View_ID> views = views_in_order();
    CHECK(views.size() >= 3, "there are %zu primary views, expected at least 3", views.size());
    if (views.size() >= 3){
        size_t n = views.size();
        view_set_active(&app, views[0]);
        keys({"alt+x", "type:change_active_panel", "Return"});
        CHECK(get_active_view(&app, Access_Always) == views[1], "change_active_panel did not go to the next panel");
        for (size_t i = 1; i < n; i += 1){
            keys({"alt+x", "type:change_active_panel", "Return"});
        }
        CHECK(get_active_view(&app, Access_Always) == views[0], "change_active_panel did not loop to the first panel");
        keys({"alt+x", "type:change_active_panel_backwards", "Return"});
        CHECK(get_active_view(&app, Access_Always) == views[n - 1], "change_active_panel_backwards did not loop to the last panel");
        keys({"alt+x", "type:change_active_panel_backwards", "Return"});
        CHECK(get_active_view(&app, Access_Always) == views[n - 2], "change_active_panel_backwards did not go to the previous panel");
        // "close_build_panel" also matches the wildcard, but the literal name should win.
        keys({"alt+x", "type:close_panel", "Return"});
        CHECK(views_in_order().size() == n - 1, "close_panel did not close exactly one panel");
    }
}

struct Scenario{
    const char *name;
    void (*run)(void);
};

global Scenario scenarios[] = {
    {"save", scenario_save},
    {"save_new_file", scenario_save_new_file},
    {"mark_visible", scenario_mark_visible},
    {"duplicate_line", scenario_duplicate_line},
    {"keys", scenario_keys},
    {"query_inputs", scenario_query_inputs},
    {"reload", scenario_reload},
    {"keep_unsaved", scenario_keep_unsaved},
    {"quit", scenario_quit},
    {"load_project", scenario_load_project},
    {"project_reprint", scenario_project_reprint},
    {"notepad_like", scenario_notepad_like},
    {"build_jump", scenario_build_jump},
    {"build_untrusted", scenario_build_untrusted},
    {"host_build", scenario_host_build},
    {"git_open_and_close", scenario_git_open_and_close},
    {"git_commit", scenario_git_commit},
    {"git_branches", scenario_git_branches},
    {"git_drop_commit", scenario_git_drop_commit},
    {"git_stage_hunk", scenario_git_stage_hunk},
    {"git_worktrees", scenario_git_worktrees},
    {"agent_pane", scenario_agent_pane},
    {"agent_commands", scenario_agent_commands},
    {"agent_follow", scenario_agent_follow},
    {"agent_follow_cursor", scenario_agent_follow_cursor},
    {"agent_follow_delete", scenario_agent_follow_delete},
    {"agent_follow_interrupt", scenario_agent_follow_interrupt},
    {"agent_touched", scenario_agent_touched},
    {"agent_mouse", scenario_agent_mouse},
    {"agent_select", scenario_agent_select},
    {"theme_reload", scenario_theme_reload},
    {"save_to_query", scenario_save_to_query},
    {"rename_file_query", scenario_rename_file_query},
    {"panels", scenario_panels},
};

int
main(int argc, char **argv){
    if (argc != 2){
        printf("usage: test_app <scenario>\n");
        return(2);
    }
    Scenario *found = 0;
    for (i32 i = 0; i < (i32)ArrayCount(scenarios); i += 1){
        if (strcmp(scenarios[i].name, argv[1]) == 0){
            found = &scenarios[i];
        }
    }
    if (found == 0){
        printf("unknown scenario '%s'\n", argv[1]);
        return(2);
    }
    char templ[] = "/tmp/5ed-app-test.XXXXXX";
    if (mkdtemp(templ) == 0){
        perror("mkdtemp");
        return(2);
    }
    work = templ;
    mkdir((work + "/config").c_str(), 0700);
    mkdir((work + "/data").c_str(), 0700);
    setenv("XDG_CONFIG_HOME", (work + "/config").c_str(), 1);
    setenv("XDG_DATA_HOME", (work + "/data").c_str(), 1);

    found->run();

    std::string cleanup = "rm -rf " + work;
    if (system(cleanup.c_str()) != 0){
        printf("could not remove %s\n", work.c_str());
    }
    if (fail_count > 0){
        printf("%s: %d of %d checks failed\n", found->name, fail_count, check_count);
        return(1);
    }
    printf("%s: %d checks passed\n", found->name, check_count);
    return(0);
}
