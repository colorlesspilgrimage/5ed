#define FIVEED_TEST_REAL_RUN
#define FIVEED_TEST_FILE_SYSTEM
#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"
#include <sys/stat.h>

String_Const_u8 system_get_path(Arena* , System_Path_Code )
{ return {}; }

File_Attributes system_quick_file_attributes(Arena* , String_Const_u8 file_name){
    File_Attributes attributes = {};
    char path[4400];
    u64 n = Min(file_name.size, sizeof(path) - 1);
    memcpy(path, file_name.str, n);
    path[n] = 0;
    struct stat st;
    if (stat(path, &st) == 0){
        attributes.size = (u64)st.st_size;
        attributes.last_write_time = (u64)st.st_mtime + 1;
        if (S_ISDIR(st.st_mode)){
            attributes.flags |= FileAttribute_IsDirectory;
        }
    }
    return(attributes);
}

#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <time.h>
#include <signal.h>
#include <sys/wait.h>
#include <poll.h>
#include <string>
#include <pthread.h>

#include "platform/linux/linux_5ed_spawn.cpp"
#include "platform/linux/linux_5ed_run.cpp"
#include "custom/5ed_git.h"
#include "custom/5ed_git.cpp"

global i32 failures = 0;
#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

function std::string
str(String_Const_u8 s){
    return(std::string((char*)s.str, (size_t)s.size));
}

function void
check_eq(const char *what, std::string got, std::string want){
    if (got != want){
        FAIL("%s: got '%s', wanted '%s'", what, got.c_str(), want.c_str());
    }
}

function void
check_int(const char *what, i64 got, i64 want){
    if (got != want){
        FAIL("%s: got %lld, wanted %lld", what, (long long)got, (long long)want);
    }
}

function Git_File*
find_file(Git_State *git, const char *path){
    for (i32 i = 0; i < git->file_count; i += 1){
        if (str(git->files[i].path) == path){
            return(&git->files[i]);
        }
    }
    return(0);
}

function void
check_file(Git_State *git, const char *path, char x, char y, u8 kind){
    Git_File *f = find_file(git, path);
    if (f == 0){
        FAIL("file %s is not listed (repo %d, %d files, error '%s', root '%s')", path, git->is_repo, git->file_count, str(git->error).c_str(), str(git->root).c_str());
        return;
    }
    if (f->x != x || f->y != y || f->kind != kind){
        FAIL("file %s: %c%c kind %d, wanted %c%c kind %d", path, f->x, f->y, f->kind, x, y, kind);
    }
}

function void
test_parsers(void){
    Git_State git = {};
    git.arena = make_arena_system(KB(64));
    git.arena_ready = true;

    const char status[] =
        "# branch.oid 0123456789abcdef0123456789abcdef01234567\0"
        "# branch.head feature/x\0"
        "# branch.upstream origin/feature/x\0"
        "# branch.ab +2 -3\0"
        "1 .M N... 100644 100644 100644 aaaa bbbb src/with space.cpp\0"
        "1 A. N... 000000 100644 100644 0000 cccc new.txt\0"
        "2 R. N... 100644 100644 100644 dddd eeee R100 renamed to.txt\0old name.txt\0"
        "u UU N... 100644 100644 100644 100644 1111 2222 3333 both.txt\0"
        "? zzz untracked.txt\0"
        "! ignored.o\0";
    git_parse_status(&git, SCu8((u8*)status, sizeof(status) - 1));
    check_eq("head", str(git.head), "feature/x");
    check_eq("oid", str(git.head_oid), "0123456789abcdef0123456789abcdef01234567");
    check_eq("upstream", str(git.upstream), "origin/feature/x");
    check_int("has_ab", git.has_ab, 1);
    check_int("ahead", git.ahead, 2);
    check_int("behind", git.behind, 3);
    check_int("file count", git.file_count, 5);
    check_file(&git, "src/with space.cpp", '.', 'M', GitFile_Tracked);
    check_file(&git, "new.txt", 'A', '.', GitFile_Tracked);
    check_file(&git, "renamed to.txt", 'R', '.', GitFile_Tracked);
    check_file(&git, "both.txt", 'U', 'U', GitFile_Conflict);
    check_file(&git, "zzz untracked.txt", '?', '?', GitFile_Untracked);
    Git_File *renamed = find_file(&git, "renamed to.txt");
    if (renamed != 0){
        check_eq("rename source", str(renamed->orig), "old name.txt");
    }
    if (git.file_count == 5){
        check_eq("first is the conflict", str(git.files[0].path), "both.txt");
        check_eq("last is untracked", str(git.files[4].path), "zzz untracked.txt");
    }
    if (find_file(&git, "ignored.o") != 0){
        FAIL("ignored files are listed");
    }
    if (find_file(&git, "src/with space.cpp") != 0){
        Git_File *f = find_file(&git, "src/with space.cpp");
        check_int("unstaged", git_file_has_unstaged(f), 1);
        check_int("not staged", git_file_has_staged(f), 0);
    }

    const char initial[] =
        "# branch.oid (initial)\0"
        "# branch.head main\0"
        "? a.txt\0";
    git_parse_status(&git, SCu8((u8*)initial, sizeof(initial) - 1));
    check_int("no commits", git.no_commits, 1);
    check_int("no ab", git.has_ab, 0);
    check_eq("no oid", str(git.head_oid), "");
    check_eq("no upstream", str(git.upstream), "");

    const char odd[] = "1 .M\0u\0?\0# branch.ab\0# branch.ab +x\0 \0";
    git_parse_status(&git, SCu8((u8*)odd, sizeof(odd) - 1));

    const char branches[] =
        " \0topic\0\0\0abc1234\0 2 days ago\0Fix a bug\n"
        "*\0main\0origin/main\0[ahead 1, behind 2]\0def5678\0" "3 weeks ago\0Initial\n"
        " \0old\0origin/old\0[gone]\0aaa1111\0a year ago\0\n"
        " \0(HEAD detached at abc)\0\0\0abc1234\0now\0x\n";
    git_parse_branches(&git, SCu8((u8*)branches, sizeof(branches) - 1));
    check_int("branch count", git.branch_count, 3);
    if (git.branch_count == 3){
        check_eq("head branch first", str(git.branches[0].name), "main");
        check_int("is head", git.branches[0].is_head, 1);
        check_eq("track", str(git.branches[0].track), "ahead 1, behind 2");
        check_eq("upstream", str(git.branches[0].upstream), "origin/main");
        check_eq("subject", str(git.branches[0].subject), "Initial");
        check_eq("then the others in order", str(git.branches[1].name), "topic");
        check_eq("gone", str(git.branches[2].track), "gone");
    }

    const char log[] =
        "*   \x1f" "1111111111111111111111111111111111111111\x1f" "1111111\x1f" "Ann\x1f" "2 hours ago\x1f" "HEAD -> main, origin/main\x1f" "2222222222222222222222222222222222222222 3333333333333333333333333333333333333333\x1f" "Merge: with \x1f in it\n"
        "|\\  \n"
        "| * \x1f" "2222222222222222222222222222222222222222\x1f" "2222222\x1f" "Bob\x1f" "3 days ago\x1f\x1f\x1f" "Root\n";
    git_parse_log(&git, SCu8((u8*)log, sizeof(log) - 1));
    check_int("commit count", git.commit_count, 2);
    if (git.commit_count == 2){
        check_int("merge parents", git.commits[0].parent_count, 2);
        check_int("root parents", git.commits[1].parent_count, 0);
        check_eq("refs", str(git.commits[0].refs), "HEAD -> main, origin/main");
        check_eq("author", str(git.commits[1].author), "Bob");
        check_eq("subject", str(git.commits[1].subject), "Root");
        check_eq("short", str(git.commits[0].short_hash), "1111111");
        check_eq("graph of the merge", str(git.commits[0].graph), "*   ");
        check_eq("graph of the side commit", str(git.commits[1].graph), "| * ");
    }

    const char stash[] = "stash@{0}\x1f" "5 minutes ago\x1f" "WIP on main: abc subject\0stash@{1}\x1f" "1 day ago\x1f" "On topic: saved\0";
    git_parse_stash(&git, SCu8((u8*)stash, sizeof(stash) - 1));
    check_int("stash count", git.stash_count, 2);
    if (git.stash_count == 2){
        check_eq("stash name", str(git.stashes[1].name), "stash@{1}");
        check_eq("stash message", str(git.stashes[0].message), "WIP on main: abc subject");
        check_eq("stash date", str(git.stashes[0].date), "5 minutes ago");
    }
    git_parse_status(&git, SCu8());
    git_parse_branches(&git, SCu8());
    git_parse_log(&git, SCu8());
    git_parse_stash(&git, SCu8());
    git_free(&git);
}

global std::string root_dir;

function void
sh(const std::string &script){
    std::string command =
        "cd '" + root_dir + "' && "
        "export HOME='" + root_dir + "/home' GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null "
        "GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com "
        "GIT_EDITOR=true LC_ALL=C; ( set -e; " + script + "\n ) >/dev/null 2>&1";
    int r = system(command.c_str());
    if (r != 0){
        FAIL("setup script failed: %s", script.c_str());
    }
}

function void
test_not_a_repo(void){
    Git_State git = {};
    std::string dir = root_dir + "/plain";
    sh("mkdir -p plain");
    git_refresh(&git, (char*)dir.c_str());
    check_int("plain dir is no repo", git.is_repo, 0);
    if (git.error.size == 0){
        FAIL("no error text for a directory that is no repo");
    }
    check_int("no files", git.file_count, 0);
    git_free(&git);
    git_refresh(&git, (char*)"/fiveed/no/such/dir");
    check_int("missing dir is no repo", git.is_repo, 0);
    git_free(&git);
}

function void
test_empty_repo(void){
    Git_State git = {};
    sh("git init -q -b main empty && cd empty && printf 'hello\\n' > a.txt && mkdir -p sub && printf 'x\\n' > sub/b.txt");
    std::string dir = root_dir + "/empty/sub";
    git_refresh(&git, (char*)dir.c_str());
    check_int("repo", git.is_repo, 1);
    check_eq("root", str(git.root), root_dir + "/empty");
    check_int("no commits", git.no_commits, 1);
    check_eq("head", str(git.head), "main");
    check_int("commits", git.commit_count, 0);
    check_int("branches", git.branch_count, 0);
    check_int("files", git.file_count, 2);
    check_file(&git, "a.txt", '?', '?', GitFile_Untracked);
    check_file(&git, "sub/b.txt", '?', '?', GitFile_Untracked);
    if (find_file(&git, "a.txt") != 0){
        Arena scratch = make_arena_system(KB(64));
        String_Const_u8 text = git_text_file(&scratch, &git, find_file(&git, "a.txt"));
        if (str(text).find("+hello") == std::string::npos || str(text).find("new file mode") == std::string::npos){
            FAIL("diff of an untracked file: '%s'", str(text).c_str());
        }
        linalloc_clear(&scratch);
    }
    git_free(&git);
}

function void
test_repo_config_commands(void){
    sh("git init -q -b main hostile && cd hostile && printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first && "
       "printf '#!/bin/sh\\ntouch \"%s\"\\n' \"$PWD/../fsmonitor-ran\" > ../monitor.sh && "
       "printf '#!/bin/sh\\ntouch \"%s\"\\necho CONVERTED\\n' \"$PWD/../textconv-ran\" > ../textconv.sh && "
       "chmod +x ../monitor.sh ../textconv.sh && "
       "git config core.fsmonitor \"$PWD/../monitor.sh\" && git config diff.evil.textconv \"$PWD/../textconv.sh\" && "
       "printf '*.txt diff=evil\\n' > .gitattributes && git add .gitattributes && git commit -q -m attrs && "
       "printf 'two\\n' >> a.txt && rm -f ../fsmonitor-ran ../textconv-ran");
    Git_State git = {};
    std::string dir = root_dir + "/hostile";
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    if (find_file(&git, "a.txt") != 0){
        Arena scratch = make_arena_system(KB(64));
        String_Const_u8 text = git_text_file(&scratch, &git, find_file(&git, "a.txt"));
        if (str(text).find("+two") == std::string::npos || str(text).find("CONVERTED") != std::string::npos){
            FAIL("diff with a textconv driver: '%s'", str(text).c_str());
        }
        if (git.commit_count > 0){
            text = git_text_commit(&scratch, &git, &git.commits[0]);
            if (str(text).find("CONVERTED") != std::string::npos){
                FAIL("commit view used the textconv driver");
            }
        }
        linalloc_clear(&scratch);
    }
    git_free(&git);
    if (access((root_dir + "/fsmonitor-ran").c_str(), F_OK) == 0){
        FAIL("the repository's core.fsmonitor command ran");
    }
    if (access((root_dir + "/textconv-ran").c_str(), F_OK) == 0){
        FAIL("the repository's textconv command ran");
    }
}

function void
test_threaded_refresh(void){
    sh("git init -q -b main threaded && cd threaded && printf 'one\\n' > a.txt && git add a.txt && git commit -q -m first && "
       "git branch side && git tag v1 && printf 'two\\n' >> a.txt && printf 'new\\n' > b.txt");
    std::string dir = root_dir + "/threaded";
    Git_State want = {};
    want.commit_limit = 50;
    git_refresh(&want, (char*)dir.c_str());

    Git_State git = {};
    git.commit_limit = 50;
    git_refresh(&git, (char*)(root_dir + "/plain").c_str());
    Git_Refresh *refresh = git_refresh_start(&git, (char*)dir.c_str());
    check_int("the state is kept while git runs", git.is_repo, 0);
    git_refresh_take(refresh, &git);
    check_int("threaded repo", git.is_repo, 1);
    check_eq("threaded root", str(git.root), str(want.root));
    check_eq("threaded head", str(git.head), str(want.head));
    check_int("threaded files", git.file_count, want.file_count);
    check_int("threaded branches", git.branch_count, want.branch_count);
    check_int("threaded tags", git.tag_count, want.tag_count);
    check_int("threaded commits", git.commit_count, want.commit_count);
    check_int("threaded limit", git.commit_limit, 50);
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    check_file(&git, "b.txt", '?', '?', GitFile_Untracked);

    for (i32 i = 0; i < 8; i += 1){
        git_refresh_abandon(git_refresh_start(&git, (char*)dir.c_str()));
    }
    refresh = git_refresh_start(&git, (char*)dir.c_str());
    while (!git_refresh_done(refresh)){
        usleep(1000);
    }
    git_refresh_abandon(refresh);
    refresh = git_refresh_start(&git, (char*)"/fiveed/no/such/dir");
    git_refresh_take(refresh, &git);
    check_int("threaded missing dir", git.is_repo, 0);
    git_free(&git);
    git_free(&want);
    usleep(300*1000);
}

function void
test_states(void){
    sh("git init -q -b main origin_src && cd origin_src && printf 'one\\n' > one.txt && printf 'two\\n' > two.txt && "
       "printf 'three\\n' > 'with space.txt' && git add . && git commit -q -m 'first commit' && "
       "cd .. && git clone -q --bare origin_src origin.git && git clone -q origin.git work && git clone -q origin.git other");
    sh("cd other && printf 'upstream\\n' > up.txt && git add up.txt && git commit -q -m 'upstream commit' && git push -q origin main");
    sh("cd work && git fetch -q && printf 'local\\n' > local.txt && git add local.txt && git commit -q -m 'local commit' && git branch topic");
    sh("cd work && printf 'changed\\n' >> one.txt && git add one.txt && printf 'more\\n' >> one.txt && "
       "git mv two.txt moved.txt && "
       "printf 'edit\\n' >> 'with space.txt' && "
       "printf 'new\\n' > brand_new.txt && git add brand_new.txt && "
       "printf 'free\\n' > untracked.txt && mkdir -p deep/er && printf 'd\\n' > deep/er/file.txt");
    Git_State git = {};
    std::string dir = root_dir + "/work";
    git_refresh(&git, (char*)dir.c_str());
    check_int("repo", git.is_repo, 1);
    check_int("has commits", git.no_commits, 0);
    check_eq("head", str(git.head), "main");
    check_eq("upstream", str(git.upstream), "origin/main");
    check_int("has ab", git.has_ab, 1);
    check_int("ahead", git.ahead, 1);
    check_int("behind", git.behind, 1);
    check_file(&git, "one.txt", 'M', 'M', GitFile_Tracked);
    check_file(&git, "moved.txt", 'R', '.', GitFile_Tracked);
    check_file(&git, "with space.txt", '.', 'M', GitFile_Tracked);
    check_file(&git, "brand_new.txt", 'A', '.', GitFile_Tracked);
    check_file(&git, "untracked.txt", '?', '?', GitFile_Untracked);
    check_file(&git, "deep/er/file.txt", '?', '?', GitFile_Untracked);
    Git_File *moved = find_file(&git, "moved.txt");
    if (moved != 0){
        check_eq("moved from", str(moved->orig), "two.txt");
    }
    check_int("commits", git.commit_count, 2);
    if (git.commit_count == 2){
        check_eq("newest subject", str(git.commits[0].subject), "local commit");
        check_eq("oldest subject", str(git.commits[1].subject), "first commit");
        check_int("hash length", (i64)git.commits[0].hash.size, 40);
        check_int("root has no parent", git.commits[1].parent_count, 0);
        check_int("child has one", git.commits[0].parent_count, 1);
        if (str(git.commits[0].refs).find("HEAD -> main") == std::string::npos){
            FAIL("refs of HEAD: '%s'", str(git.commits[0].refs).c_str());
        }
        check_eq("author", str(git.commits[0].author), "Test");
    }
    check_int("branches", git.branch_count, 2);
    if (git.branch_count == 2){
        check_eq("head branch first", str(git.branches[0].name), "main");
        check_eq("other branch", str(git.branches[1].name), "topic");
        check_eq("branch upstream", str(git.branches[0].upstream), "origin/main");
        check_eq("branch track", str(git.branches[0].track), "ahead 1, behind 1");
        check_eq("topic has no upstream", str(git.branches[1].upstream), "");
    }

    Arena scratch = make_arena_system(KB(64));
    Git_File *one = find_file(&git, "one.txt");
    if (one != 0){
        std::string text = str(git_text_file(&scratch, &git, one));
        if (text.find("+more") == std::string::npos || text.find("Staged changes:") == std::string::npos ||
            text.find("+changed") == std::string::npos){
            FAIL("diff of MM file: '%s'", text.c_str());
        }
        if (text.find("+more") > text.find("Staged changes:")){
            FAIL("work tree changes come first");
        }
    }
    Git_File *spaced = find_file(&git, "with space.txt");
    if (spaced != 0){
        std::string text = str(git_text_file(&scratch, &git, spaced));
        if (text.find("+edit") == std::string::npos){
            FAIL("diff of a path with a space: '%s'", text.c_str());
        }
    }
    if (git.commit_count == 2){
        std::string text = str(git_text_commit(&scratch, &git, &git.commits[0]));
        if (text.find("local commit") == std::string::npos || text.find("+local") == std::string::npos ||
            text.find("local.txt") == std::string::npos){
            FAIL("show of a commit: '%s'", text.c_str());
        }
    }
    if (git.branch_count == 2){
        std::string text = str(git_text_branch(&scratch, &git, &git.branches[0]));
        if (text.find("local commit") == std::string::npos || text.find("first commit") == std::string::npos){
            FAIL("log of a branch: '%s'", text.c_str());
        }
    }
    linalloc_clear(&scratch);
    git_free(&git);

    sh("cd work && git stash push -q -u -m 'saved work'");
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean after stash", git.file_count, 0);
    check_int("stash count", git.stash_count, 1);
    if (git.stash_count == 1){
        check_eq("stash name", str(git.stashes[0].name), "stash@{0}");
        if (str(git.stashes[0].message).find("saved work") == std::string::npos){
            FAIL("stash message: '%s'", str(git.stashes[0].message).c_str());
        }
        Arena scratch2 = make_arena_system(KB(64));
        std::string text = str(git_text_stash(&scratch2, &git, &git.stashes[0]));
        if (text.find("one.txt") == std::string::npos){
            FAIL("stash show: '%s'", text.c_str());
        }
        linalloc_clear(&scratch2);
    }
    git_free(&git);
}

function void
test_conflict(void){
    sh("git init -q -b main conflict && cd conflict && printf 'base\\n' > f.txt && git add f.txt && git commit -q -m base && "
       "git checkout -q -b side && printf 'side\\n' > f.txt && git commit -q -am side && "
       "git checkout -q main && printf 'main\\n' > f.txt && git commit -q -am mainline");
    std::string command = "cd '" + root_dir + "/conflict' && GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@e GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@e git merge side >/dev/null 2>&1";
    (void)!system(command.c_str());
    Git_State git = {};
    std::string dir = root_dir + "/conflict";
    git_refresh(&git, (char*)dir.c_str());
    check_int("files", git.file_count, 1);
    check_file(&git, "f.txt", 'U', 'U', GitFile_Conflict);
    Git_File *f = find_file(&git, "f.txt");
    if (f != 0){
        Arena scratch = make_arena_system(KB(64));
        std::string text = str(git_text_file(&scratch, &git, f));
        if (text.find("<<<<<<<") == std::string::npos && text.find("++<<<<<<<") == std::string::npos){
            FAIL("diff of a conflict: '%s'", text.c_str());
        }
        linalloc_clear(&scratch);
    }
    git_free(&git);
}

function void
test_odd_names(void){
    sh("git init -q -b main odd && cd odd && printf 'a\\n' > \"quote\\\"d.txt\" && printf 'b\\n' > 'caf\xc3\xa9.txt' && printf 'c\\n' > \"new\nline.txt\"");
    Git_State git = {};
    std::string dir = root_dir + "/odd";
    git_refresh(&git, (char*)dir.c_str());
    check_int("odd files", git.file_count, 3);
    check_file(&git, "quote\"d.txt", '?', '?', GitFile_Untracked);
    check_file(&git, "caf\xc3\xa9.txt", '?', '?', GitFile_Untracked);
    check_file(&git, "new\nline.txt", '?', '?', GitFile_Untracked);
    git_free(&git);
}

function std::string
read_text(const std::string &path){
    FILE *f = fopen(path.c_str(), "rb");
    std::string out;
    if (f != 0){
        char buffer[4096];
        size_t n;
        while ((n = fread(buffer, 1, sizeof(buffer), f)) > 0){
            out.append(buffer, n);
        }
        fclose(f);
    }
    return(out);
}

function bool
exists(const std::string &path){
    return(access(path.c_str(), F_OK) == 0);
}

function double
now_seconds_test(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return((double)ts.tv_sec + (double)ts.tv_nsec*1e-9);
}

function std::string
git_out_at(const std::string &dir, const std::string &args){
    std::string command = "cd '" + dir + "' && GIT_CONFIG_GLOBAL=/dev/null git " + args + " 2>&1";
    FILE *p = popen(command.c_str(), "r");
    std::string out;
    if (p != 0){
        char buffer[4096];
        size_t n;
        while ((n = fread(buffer, 1, sizeof(buffer), p)) > 0){
            out.append(buffer, n);
        }
        pclose(p);
    }
    while (!out.empty() && (out.back() == '\n')){ out.pop_back(); }
    return(out);
}

function std::string
git_out(const std::string &args){
    std::string command = "cd '" + root_dir + "/ops' && GIT_CONFIG_GLOBAL=/dev/null git " + args + " 2>&1";
    FILE *p = popen(command.c_str(), "r");
    std::string out;
    if (p != 0){
        char buffer[4096];
        size_t n;
        while ((n = fread(buffer, 1, sizeof(buffer), p)) > 0){
            out.append(buffer, n);
        }
        pclose(p);
    }
    return(out);
}

function void
test_changes(void){
    sh("git init -q -b main ops && cd ops && printf 'one\\n' > a.txt && printf 'two\\n' > b.txt && printf 'three\\n' > c.txt && "
       "git add . && git commit -q -m 'initial'");
    std::string dir = root_dir + "/ops";
    Git_State git = {};
    Git_Result r;

    sh("cd ops && printf 'more\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    if (!git_op_stage(&git, find_file(&git, "a.txt"), &r)){ FAIL("stage: %s", r.message); }
    check_eq("stage command", r.command, "git --literal-pathspecs add -- a.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", 'M', '.', GitFile_Tracked);
    if (!git_op_unstage(&git, find_file(&git, "a.txt"), &r)){ FAIL("unstage: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);

    sh("cd ops && printf 'n\\n' > n.txt && printf 's\\n' > 'with space.txt'");
    git_refresh(&git, (char*)dir.c_str());
    check_int("files", git.file_count, 3);
    git_op_stage(&git, find_file(&git, "n.txt"), &r);
    git_op_stage(&git, find_file(&git, "with space.txt"), &r);
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "n.txt", 'A', '.', GitFile_Tracked);
    check_file(&git, "with space.txt", 'A', '.', GitFile_Tracked);
    git_op_unstage(&git, find_file(&git, "n.txt"), &r);
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "n.txt", '?', '?', GitFile_Untracked);

    if (!git_op_stage_all(&git, &r)){ FAIL("stage all: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", 'M', '.', GitFile_Tracked);
    check_file(&git, "n.txt", 'A', '.', GitFile_Tracked);
    if (!git_op_unstage_all(&git, &r)){ FAIL("unstage all: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    check_file(&git, "n.txt", '?', '?', GitFile_Untracked);

    git_op_discard(&git, find_file(&git, "a.txt"), &r);
    check_eq("discarded a.txt", read_text(dir + "/a.txt"), "one\n");
    git_op_discard(&git, find_file(&git, "n.txt"), &r);
    if (exists(dir + "/n.txt")){ FAIL("discard of an untracked file left it"); }
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "with space.txt"), &r);
    git_refresh(&git, (char*)dir.c_str());
    git_op_discard(&git, find_file(&git, "with space.txt"), &r);
    if (exists(dir + "/with space.txt")){ FAIL("discard of a staged new file left it"); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean after the discards", git.file_count, 0);

    sh("cd ops && touch '*.txt' unrelated.txt");
    git_refresh(&git, (char*)dir.c_str());
    Git_File *wildcard = find_file(&git, "*.txt");
    if (wildcard == 0){
        FAIL("the filename containing a literal wildcard is missing from status");
    }
    else{
        if (!git_op_stage(&git, wildcard, &r)){
            FAIL("stage of the filename containing a literal wildcard: %s", r.message);
        }
        git_refresh(&git, (char*)dir.c_str());
        check_file(&git, "*.txt", 'A', '.', GitFile_Tracked);
        check_file(&git, "unrelated.txt", '?', '?', GitFile_Untracked);

        wildcard = find_file(&git, "*.txt");
        if (wildcard == 0 || !git_op_unstage(&git, wildcard, &r)){
            FAIL("unstage of the filename containing a literal wildcard: %s", r.message);
        }
        git_refresh(&git, (char*)dir.c_str());
        check_file(&git, "*.txt", '?', '?', GitFile_Untracked);

        wildcard = find_file(&git, "*.txt");
        if (wildcard == 0 || !git_op_discard(&git, wildcard, &r)){
            FAIL("discard of the filename containing a literal wildcard: %s", r.message);
        }
    }
    if (exists(dir + "/*.txt")){ FAIL("discard left the selected file"); }
    if (!exists(dir + "/unrelated.txt")){ FAIL("discard deleted the unrelated file"); }
    unlink((dir + "/unrelated.txt").c_str());

    sh("cd ops && printf 'x\\n' >> b.txt && git add b.txt && printf 'y\\n' >> b.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "b.txt", 'M', 'M', GitFile_Tracked);
    git_op_discard(&git, find_file(&git, "b.txt"), &r);
    check_eq("discarded MM", read_text(dir + "/b.txt"), "two\n");
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean after MM", git.file_count, 0);

    sh("cd ops && git mv c.txt renamed.txt");
    git_refresh(&git, (char*)dir.c_str());
    Git_File *renamed = find_file(&git, "renamed.txt");
    if (renamed == 0){ FAIL("rename is not listed"); }
    else{
        check_eq("rename source", str(renamed->orig), "c.txt");
        git_op_discard(&git, renamed, &r);
        if (!exists(dir + "/c.txt") || exists(dir + "/renamed.txt")){ FAIL("discard of a rename: %s", r.message); }
    }
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean after the rename", git.file_count, 0);

    sh("cd ops && git mv c.txt renamed.txt");
    git_refresh(&git, (char*)dir.c_str());
    renamed = find_file(&git, "renamed.txt");
    if (renamed != 0){
        git_op_unstage(&git, renamed, &r);
        git_refresh(&git, (char*)dir.c_str());
        check_file(&git, "c.txt", '.', 'D', GitFile_Tracked);
        check_file(&git, "renamed.txt", '?', '?', GitFile_Untracked);
    }
    sh("cd ops && mv renamed.txt c.txt");

    sh("cd ops && printf 'more\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    const char *summary = "Second \"commit\" with $HOME and `ticks`";
    const char *description = "A line.\nAnother line with 'quotes'.";
    if (!git_op_commit(&git, SCu8((u8*)summary), SCu8((u8*)description), &r)){ FAIL("commit: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("commits", git.commit_count, 2);
    if (git.commit_count == 2){
        check_eq("summary", str(git.commits[0].subject), summary);
    }
    check_eq("full message", git_out("log -1 --format=%B"), std::string(summary) + "\n\n" + description + "\n\n");
    check_int("clean after the commit", git.file_count, 0);
    sh("cd ops && printf 'again\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    if (git_op_commit(&git, SCu8((u8*)"  "), SCu8(), &r)){ FAIL("an empty summary committed"); }
    git_op_unstage(&git, find_file(&git, "a.txt") ? find_file(&git, "a.txt") : 0, &r);

    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    std::string before = git_out("rev-parse HEAD");
    if (!git_op_amend(&git, &r)){ FAIL("amend: %s", r.message); }
    check_eq("amend keeps one commit", git_out("rev-list --count HEAD"), "2\n");
    if (git_out("rev-parse HEAD") == before){ FAIL("amend did not change the commit"); }
    check_eq("amend keeps the message", git_out("log -1 --format=%s"), std::string(summary) + "\n");
    check_eq("amended content", read_text(dir + "/a.txt"), "one\nmore\nagain\n");

    sh("cd ops && mkdir -p build && printf 'o\\n' > build/out.o && printf 'k\\n' > 'star*.txt'");
    git_refresh(&git, (char*)dir.c_str());
    Git_File *out = find_file(&git, "build/out.o");
    if (out == 0){ FAIL("build/out.o is not listed"); }
    else{
        if (!git_op_ignore(&git, out, &r)){ FAIL("ignore: %s", r.message); }
    }
    Git_File *star = find_file(&git, "star*.txt");
    if (star != 0){
        git_op_ignore(&git, star, &r);
    }
    check_eq("gitignore", read_text(dir + "/.gitignore"), "/build/out.o\n/star\\*.txt\n");
    git_refresh(&git, (char*)dir.c_str());
    if (find_file(&git, "build/out.o") != 0 || find_file(&git, "star*.txt") != 0){ FAIL("ignored files are still listed"); }
    check_file(&git, ".gitignore", '?', '?', GitFile_Untracked);
    sh("cd ops && printf 'z\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    if (git_op_ignore(&git, find_file(&git, "a.txt"), &r)){ FAIL("ignore of a tracked file succeeded"); }

    // An ignore file must be a regular file in the worktree.
    sh("cd ops && mv .gitignore saved-ignore && ln -s saved-ignore .gitignore && touch untouched.txt");
    git_refresh(&git, (char*)dir.c_str());
    Git_File *untouched = find_file(&git, "untouched.txt");
    if (untouched == 0 || git_op_ignore(&git, untouched, &r)){ FAIL("ignore accepted a symlink"); }
    check_eq("symlink target", read_text(dir + "/saved-ignore"), "/build/out.o\n/star\\*.txt\n");
    sh("cd ops && rm .gitignore untouched.txt && mv saved-ignore .gitignore");

    git_refresh(&git, (char*)dir.c_str());
    Arena scratch = make_arena_system(KB(64));
    if (git.commit_count == 2){
        i32 count = 0;
        Git_File *files = git_commit_files(&scratch, &git, &git.commits[1], &count);
        check_int("root commit files", count, 3);
        if (count == 3){
            check_eq("root file 0", str(files[0].path), "a.txt");
            check_int("root file letter", files[0].x, 'A');
        }
        files = git_commit_files(&scratch, &git, &git.commits[0], &count);
        check_int("second commit files", count, 1);
        if (count == 1){
            check_eq("second commit file", str(files[0].path), "a.txt");
            check_int("second commit letter", files[0].x, 'M');
            std::string text = str(git_text_commit_file(&scratch, &git, &git.commits[0], &files[0]));
            if (text.find("+more") == std::string::npos || text.find("+again") == std::string::npos){ FAIL("commit file diff: '%s'", text.c_str()); }
        }
    }
    sh("cd ops && git add -A && git commit -q -m x && git mv b.txt moved.txt && git commit -q -m 'rename it'");
    git_refresh(&git, (char*)dir.c_str());
    {
        i32 count = 0;
        Git_File *files = git_commit_files(&scratch, &git, &git.commits[0], &count);
        check_int("rename commit files", count, 1);
        if (count == 1){
            check_int("rename letter", files[0].x, 'R');
            check_eq("rename new path", str(files[0].path), "moved.txt");
            check_eq("rename old path", str(files[0].orig), "b.txt");
        }
    }
    linalloc_clear(&scratch);
    git_free(&git);
}

function void
test_changes_without_commits(void){
    sh("git init -q -b main fresh && cd fresh && printf 'a\\n' > a.txt && printf 'b\\n' > b.txt");
    std::string dir = root_dir + "/fresh";
    Git_State git = {};
    Git_Result r;
    git_refresh(&git, (char*)dir.c_str());
    check_int("no commits", git.no_commits, 1);
    if (!git_op_stage(&git, find_file(&git, "a.txt"), &r)){ FAIL("stage in a fresh repo: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", 'A', '.', GitFile_Tracked);
    if (!git_op_unstage(&git, find_file(&git, "a.txt"), &r)){ FAIL("unstage in a fresh repo: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '?', '?', GitFile_Untracked);
    git_op_stage_all(&git, &r);
    git_refresh(&git, (char*)dir.c_str());
    if (!git_op_unstage_all(&git, &r)){ FAIL("unstage all in a fresh repo: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "b.txt", '?', '?', GitFile_Untracked);
    git_op_stage(&git, find_file(&git, "b.txt"), &r);
    git_refresh(&git, (char*)dir.c_str());
    if (!git_op_discard(&git, find_file(&git, "b.txt"), &r)){ FAIL("discard in a fresh repo: %s", r.message); }
    if (exists(dir + "/b.txt")){ FAIL("discard in a fresh repo left the file"); }
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    if (!git_op_commit(&git, SCu8((u8*)"first"), SCu8(), &r)){ FAIL("first commit: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("the repository has a commit", git.commit_count, 1);
    check_int("and the flag is gone", git.no_commits, 0);
    git_free(&git);
}

function bool
run_cmd(Git_State *git, Git_Command *c, Git_Result *r){
    return(git_run_command(git, c, r) != 0);
}

function Git_Branch*
find_branch(Git_Branch *list, i32 count, const char *name){
    for (i32 i = 0; i < count; i += 1){
        if (str(list[i].name) == name){
            return(&list[i]);
        }
    }
    return(0);
}

function void
test_ref_parsers(void){
    Git_State git = {};
    git.arena = make_arena_system(KB(64));
    git.arena_ready = true;
    const char remotes[] =
        " \0origin\0\0\0abc1234\0now\0x\n"
        " \0origin/main\0\0\0abc1234\0 2 days ago\0Fix it\n"
        " \0origin/feature/x\0\0\0def5678\03 weeks ago\0More\n";
    git_parse_remote_branches(&git, SCu8((u8*)remotes, sizeof(remotes) - 1));
    check_int("remote branch count", git.remote_branch_count, 2);
    if (git.remote_branch_count == 2){
        check_eq("remote 0", str(git.remote_branches[0].name), "origin/main");
        check_eq("remote 1", str(git.remote_branches[1].name), "origin/feature/x");
    }
    const char tags[] = " \0v2\0\0\0abc1234\0 1 day ago\0Release two\n \0v1\0\0\0def5678\0 9 days ago\0\n";
    git_parse_tags(&git, SCu8((u8*)tags, sizeof(tags) - 1));
    check_int("tag count", git.tag_count, 2);
    if (git.tag_count == 2){
        check_eq("tag 0", str(git.tags[0].name), "v2");
        check_eq("tag subject", str(git.tags[0].subject), "Release two");
    }
    git_free(&git);
}

function void
test_worktree_parsers(void){
    Git_State git = {};
    git.arena = make_arena_system(KB(64));
    git.arena_ready = true;
    git.root = SCu8((u8*)"/work/app", 9);
    const char worktrees[] =
        "worktree /work/app\nHEAD 1111111222222233333334444444555555566666\nbranch refs/heads/main\n\n"
        "worktree /work/app-fix\nHEAD aaaaaaabbbbbbbcccccccdddddddeeeeeeefffff\ndetached\nlocked reason\n\n"
        "worktree /work/old\nHEAD 9999999999999999999999999999999999999999\nbranch refs/heads/old\nprunable gitdir file points to non-existent location\n";
    git_parse_worktrees(&git, SCu8((u8*)worktrees, sizeof(worktrees) - 1));
    check_int("worktree count", git.worktree_count, 3);
    if (git.worktree_count == 3){
        check_eq("worktree 0 path", str(git.worktrees[0].name), "/work/app");
        check_eq("worktree 0 branch", str(git.worktrees[0].subject), "main");
        check_eq("worktree 0 hash", str(git.worktrees[0].oid), "1111111");
        check_int("worktree 0 is the current one", git.worktrees[0].is_head, 1);
        check_int("worktree 1 is not", git.worktrees[1].is_head, 0);
        check_eq("worktree 1 detached", str(git.worktrees[1].subject), "(detached)");
        check_eq("worktree 1 locked", str(git.worktrees[1].track), "locked");
        check_eq("worktree 2 missing", str(git.worktrees[2].track), "missing");
        check_eq("worktree 2 branch", str(git.worktrees[2].subject), "old");
    }
    const char submodules[] =
        " 1111111111111111111111111111111111111111 libs/a (v1.2-3-gabcdef0)\n"
        "-2222222222222222222222222222222222222222 libs/not init\n"
        "+3333333333333333333333333333333333333333 libs/b (heads/main)\n"
        "U4444444444444444444444444444444444444444 c\n";
    git_parse_submodules(&git, SCu8((u8*)submodules, sizeof(submodules) - 1));
    check_int("submodule count", git.submodule_count, 4);
    if (git.submodule_count == 4){
        check_eq("submodule 0 path", str(git.submodules[0].name), "libs/a");
        check_eq("submodule 0 description", str(git.submodules[0].subject), "v1.2-3-gabcdef0");
        check_eq("submodule 0 state", str(git.submodules[0].track), "");
        check_eq("submodule 0 hash", str(git.submodules[0].oid), "1111111");
        check_eq("submodule 1 path with a space", str(git.submodules[1].name), "libs/not init");
        check_eq("submodule 1 state", str(git.submodules[1].track), "not initialized");
        check_eq("submodule 2 state", str(git.submodules[2].track), "modified");
        check_eq("submodule 3 state", str(git.submodules[3].track), "conflict");
        check_eq("submodule 3 path", str(git.submodules[3].name), "c");
    }
    git_free(&git);
}

function void
test_worktrees(void){
    sh("git init -q -b main wt && cd wt && echo one > a.txt && git add . && git commit -q -m base");
    std::string dir = root_dir + "/wt";
    Git_State git = {};
    Git_Result r;
    git.want_worktrees = true;
    git_refresh(&git, (char*)dir.c_str());
    check_int("one worktree", git.worktree_count, 1);
    Git_Command c;
    git_cmd_worktree_add(&c, (char*)"../wt-side");
    if (!git_run_command(&git, &c, &r)){ FAIL("worktree add: %s", r.message); }
    check_eq("add command", r.command, "git worktree add ../wt-side");
    git_refresh(&git, (char*)dir.c_str());
    check_int("two worktrees", git.worktree_count, 2);
    if (git.worktree_count == 2){
        check_eq("the new one is on a branch of its name", str(git.worktrees[1].subject), "wt-side");
        check_int("the first is current", git.worktrees[0].is_head, 1);
        String_Const_u8 text = git_text_worktree(&git.arena, &git, &git.worktrees[1]);
        if (str(text).find("## wt-side") == std::string::npos){ FAIL("the text of a worktree shows its status: %s", str(text).c_str()); }
    }
    Git_State side = {};
    side.want_worktrees = true;
    git_refresh(&side, (char*)(root_dir + "/wt-side").c_str());
    check_int("the other worktree lists both", side.worktree_count, 2);
    if (side.worktree_count == 2){
        check_int("and is the current one", side.worktrees[1].is_head, 1);
    }
    git_free(&side);
    sh("echo x > wt-side/dirty.txt");
    git_cmd_worktree_remove(&c, (char*)"../wt-side", false);
    if (git_run_command(&git, &c, &r)){ FAIL("a dirty worktree was removed"); }
    git_cmd_worktree_remove(&c, (char*)"../wt-side", true);
    if (!git_run_command(&git, &c, &r)){ FAIL("worktree remove --force: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("one worktree again", git.worktree_count, 1);
    git_free(&git);
}

function void
test_submodules(void){
    sh("git init -q -b main subinner && cd subinner && echo lib > lib.txt && git add . && git commit -q -m lib");
    sh("git init -q -b main subouter && cd subouter && echo app > app.txt && git add . && git commit -q -m app && "
       "git -c protocol.file.allow=always submodule add -q ../subinner libs/inner && git commit -q -m 'add the submodule'");
    std::string dir = root_dir + "/subouter";
    Git_State git = {};
    git.want_submodules = true;
    git_refresh(&git, (char*)dir.c_str());
    check_int("one submodule", git.submodule_count, 1);
    if (git.submodule_count == 1){
        check_eq("path", str(git.submodules[0].name), "libs/inner");
        check_eq("clean", str(git.submodules[0].track), "");
        String_Const_u8 text = git_text_submodule(&git.arena, &git, &git.submodules[0]);
        if (str(text).find("libs/inner") == std::string::npos){ FAIL("text of a submodule: %s", str(text).c_str()); }
    }
    sh("git -c protocol.file.allow=always clone -q subouter subclone");
    std::string clone = root_dir + "/subclone";
    Git_State other = {};
    other.want_submodules = true;
    git_refresh(&other, (char*)clone.c_str());
    check_int("the clone lists the submodule", other.submodule_count, 1);
    if (other.submodule_count == 1){
        check_eq("not initialized", str(other.submodules[0].track), "not initialized");
        setenv("GIT_CONFIG_COUNT", "1", 1);
        setenv("GIT_CONFIG_KEY_0", "protocol.file.allow", 1);
        setenv("GIT_CONFIG_VALUE_0", "always", 1);
        Git_Command c;
        Git_Result r;
        git_cmd_submodule_update(&c, (char*)"libs/inner");
        if (!git_run_command(&other, &c, &r)){ FAIL("submodule update: %s", r.message); }
        unsetenv("GIT_CONFIG_COUNT");
        unsetenv("GIT_CONFIG_KEY_0");
        unsetenv("GIT_CONFIG_VALUE_0");
        git_refresh(&other, (char*)clone.c_str());
        check_eq("initialized", str(other.submodules[0].track), "");
    }
    Git_State inner = {};
    git_refresh(&inner, (char*)(clone + "/libs/inner").c_str());
    char up[1024];
    if (inner.is_repo){
        if (!git_superproject(&inner, up, sizeof(up))){ FAIL("the superproject was not found"); }
        else{ check_eq("the superproject", up, str(other.root)); }
    }
    if (git_superproject(&git, up, sizeof(up))){ FAIL("the outer repository has a superproject"); }
    git_free(&inner);
    git_free(&other);
    git_free(&git);
}

// A cloned repository can carry a tag named "--output=FILE" (and remote branches whose short name starts
// with '-'). Showing that tag must not make `git log` write FILE, and commands with such names are refused.
function void
test_option_names(void){
    std::string written = root_dir + "/written-by-git";
    std::string tag_name = "--output=" + written;
    sh("git init -q -b main optsrc && cd optsrc && printf 'a\\n' > a.txt && git add . && git commit -q -m 'first commit' && "
       "git update-ref 'refs/tags/" + tag_name + "' HEAD && git update-ref 'refs/heads/-x' HEAD && "
       "cd .. && git clone -q optsrc opts");
    std::string dir = root_dir + "/opts";
    Git_State git = {};
    git_refresh(&git, (char*)dir.c_str());
    Git_Branch *tag = find_branch(git.tags, git.tag_count, tag_name.c_str());
    if (tag == 0){
        FAIL("the tag named like an option is not listed (%d tags)", git.tag_count);
    }
    else{
        Arena scratch = make_arena_system(KB(64));
        std::string text = str(git_text_branch(&scratch, &git, tag));
        if (exists(written)){
            FAIL("showing a tag named --output=FILE made git write FILE");
        }
        if (text.find("first commit") == std::string::npos){
            FAIL("log of a tag named like an option: '%s'", text.c_str());
        }
        linalloc_clear(&scratch);
    }

    Git_Command c;
    Git_Result r;
    git_cmd_delete_tag(&c, (char*)tag_name.c_str());
    check_int("delete tag refused", c.refused, 1);
    if (run_cmd(&git, &c, &r)){ FAIL("a command with a name like an option ran"); }
    if (std::string(r.message).find("starts with '-'") == std::string::npos){ FAIL("refusal message: '%s'", r.message); }
    Git_Job job;
    if (git_job_start(&job, &git, &c)){ FAIL("a job with a name like an option started"); }
    git_cmd_checkout(&c, (char*)"-x");
    check_int("checkout refused", c.refused, 1);
    git_cmd_merge(&c, (char*)"--upload-pack=x");
    check_int("merge refused", c.refused, 1);
    git_cmd_rebase(&c, (char*)"-i");
    check_int("rebase refused", c.refused, 1);
    git_cmd_new_branch(&c, (char*)"ok", (char*)"--orphan");
    check_int("start point refused", c.refused, 1);
    git_cmd_push(&c, false, (char*)"origin", (char*)"--mirror");
    check_int("push branch refused", c.refused, 1);
    git_cmd_delete_remote_branch(&c, (char*)"origin", (char*)"-x");
    check_int("remote delete refused", c.refused, 1);
    git_cmd_checkout(&c, (char*)"main");
    check_int("a plain name is not refused", c.refused, 0);
    if (!run_cmd(&git, &c, &r)){ FAIL("checkout main: %s", r.message); }
    if (exists(written)){
        FAIL("a git command wrote the file named by the tag");
    }
    git_free(&git);
}

function void
test_branches(void){
    sh("git init -q -b main --bare remote.git && git clone -q remote.git br 2>/dev/null && cd br && printf 'a\\n' > a.txt && git add . && git commit -q -m base && "
       "git push -q origin main");
    std::string dir = root_dir + "/br";
    Git_State git = {};
    Git_Result r;
    Git_Command c;
    git_refresh(&git, (char*)dir.c_str());
    check_eq("upstream remote", str(git.remote), "origin");
    check_int("no operation", git.op, GitOp_None);
    check_int("one remote branch", git.remote_branch_count, 1);
    if (git.remote_branch_count == 1){
        check_eq("the remote branch", str(git.remote_branches[0].name), "origin/main");
    }

    git_cmd_new_branch(&c, (char*)"topic", (char*)"");
    if (!run_cmd(&git, &c, &r)){ FAIL("new branch: %s", r.message); }
    check_eq("command text", r.command, "git checkout -b topic");
    git_refresh(&git, (char*)dir.c_str());
    check_eq("on the new branch", str(git.head), "topic");
    sh("cd br && printf 'b\\n' > b.txt && git add b.txt && git commit -q -m 'topic work'");
    git_cmd_checkout(&c, (char*)"main");
    if (!run_cmd(&git, &c, &r)){ FAIL("checkout: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_eq("back on main", str(git.head), "main");
    git_cmd_rename_branch(&c, (char*)"topic", (char*)"topic2");
    if (!run_cmd(&git, &c, &r)){ FAIL("rename: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    if (find_branch(git.branches, git.branch_count, "topic2") == 0 || find_branch(git.branches, git.branch_count, "topic") != 0){ FAIL("rename did not take"); }
    git_cmd_delete_branch(&c, (char*)"topic2", false);
    if (run_cmd(&git, &c, &r)){ FAIL("delete of an unmerged branch worked without force"); }
    if (std::string(r.message).find("not fully merged") == std::string::npos){ FAIL("message: '%s'", r.message); }
    git_cmd_merge(&c, (char*)"topic2");
    if (!run_cmd(&git, &c, &r)){ FAIL("merge: %s", r.message); }
    check_eq("merged file", read_text(dir + "/b.txt"), "b\n");
    git_cmd_delete_branch(&c, (char*)"topic2", false);
    if (!run_cmd(&git, &c, &r)){ FAIL("delete merged: %s", r.message); }

    git_cmd_new_branch(&c, (char*)"feature", (char*)"");
    run_cmd(&git, &c, &r);
    sh("cd br && printf 'f\\n' > f.txt && git add f.txt && git commit -q -m 'feature work'");
    git_refresh(&git, (char*)dir.c_str());
    check_int("no upstream yet", (i64)git.upstream.size, 0);
    git_cmd_push(&c, false, (char*)git.remote.str, (char*)"feature");
    check_eq("push command", std::string(c.argv[0]) + " " + c.argv[1] + " " + c.argv[2] + " " + c.argv[3], "push --set-upstream origin feature");
    if (!run_cmd(&git, &c, &r)){ FAIL("push: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_eq("upstream after push", str(git.upstream), "origin/feature");
    check_int("remote branches", git.remote_branch_count, 2);

    sh("git clone -q remote.git other2 && cd other2 && git checkout -q feature && printf 'g\\n' > g.txt && git add g.txt && git commit -q -m 'from other' && git push -q origin feature");
    git_cmd_fetch(&c);
    Git_Job job;
    if (!git_job_start(&job, &git, &c)){ FAIL("job did not start"); }
    else{
        double start = now_seconds_test();
        while (!git_job_poll(&job, &r) && now_seconds_test() - start < 30.0){
            usleep(10000);
        }
        if (!r.ok){ FAIL("fetch job: %s", r.message); }
        check_eq("job command", r.command, "git fetch --all --prune");
    }
    git_refresh(&git, (char*)dir.c_str());
    check_int("behind after fetch", git.behind, 1);
    git_cmd_pull(&c);
    if (!run_cmd(&git, &c, &r)){ FAIL("pull: %s", r.message); }
    check_eq("pulled file", read_text(dir + "/g.txt"), "g\n");
    sh("cd other2 && printf 'h\\n' > h.txt && git add h.txt && git commit -q -m 'more from other' && git push -q origin feature");
    sh("cd br && printf 'i\\n' > i.txt && git add i.txt && git commit -q -m 'mine'");
    git_cmd_push(&c, false, (char*)"", (char*)"");
    if (run_cmd(&git, &c, &r)){ FAIL("a push of a diverged branch went through"); }
    if (std::string(r.message).find("rejected") == std::string::npos){ FAIL("rejected message: '%s'", r.message); }
    git_cmd_fetch(&c);
    run_cmd(&git, &c, &r);
    git_cmd_push(&c, true, (char*)"", (char*)"");
    if (!run_cmd(&git, &c, &r)){ FAIL("force push with lease: %s", r.message); }

    git_cmd_checkout(&c, (char*)"main");
    run_cmd(&git, &c, &r);
    git_cmd_delete_branch(&c, (char*)"feature", true);
    run_cmd(&git, &c, &r);
    git_refresh(&git, (char*)dir.c_str());
    git_cmd_checkout_remote(&c, (char*)"origin/feature");
    if (!run_cmd(&git, &c, &r)){ FAIL("checkout remote: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_eq("tracking branch", str(git.head), "feature");
    check_eq("its upstream", str(git.upstream), "origin/feature");
    sh("cd br && git tag -a v1 -m 'Release one' && git tag light");
    git_refresh(&git, (char*)dir.c_str());
    check_int("tags", git.tag_count, 2);
    if (find_branch(git.tags, git.tag_count, "v1") == 0 || find_branch(git.tags, git.tag_count, "light") == 0){ FAIL("tags are not listed"); }
    git_cmd_delete_remote_branch(&c, (char*)"origin", (char*)"feature");
    if (!run_cmd(&git, &c, &r)){ FAIL("delete remote branch: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("remote branches after the delete", git.remote_branch_count, 1);
    git_cmd_delete_tag(&c, (char*)"light");
    run_cmd(&git, &c, &r);
    git_refresh(&git, (char*)dir.c_str());
    check_int("one tag after the delete", git.tag_count, 1);
    git_free(&git);
}

function void
test_operations(void){
    sh("git init -q -b main ops2 && cd ops2 && printf 'base\\n' > f.txt && git add . && git commit -q -m base && "
       "git checkout -q -b side && printf 'side\\n' > f.txt && git commit -q -am side && "
       "git checkout -q main && printf 'main\\n' > f.txt && git commit -q -am mainline");
    std::string dir = root_dir + "/ops2";
    Git_State git = {};
    Git_Result r;
    Git_Command c;
    git_refresh(&git, (char*)dir.c_str());
    git_cmd_merge(&c, (char*)"side");
    if (run_cmd(&git, &c, &r)){ FAIL("a conflicting merge succeeded"); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("merge in progress", git.op, GitOp_Merge);
    check_file(&git, "f.txt", 'U', 'U', GitFile_Conflict);
    if (!git_cmd_op(&c, git.op, 1) || !run_cmd(&git, &c, &r)){ FAIL("merge abort: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("no operation after abort", git.op, GitOp_None);
    check_int("clean after abort", git.file_count, 0);
    git_cmd_merge(&c, (char*)"side");
    run_cmd(&git, &c, &r);
    sh("cd ops2 && printf 'resolved\\n' > f.txt && git add f.txt");
    if (!git_cmd_op(&c, GitOp_Merge, 0) || !run_cmd(&git, &c, &r)){ FAIL("merge continue: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("no operation after continue", git.op, GitOp_None);
    check_int("the merge made a commit", git.commits[0].parent_count, 2);
    if (git_cmd_op(&c, GitOp_Merge, 2)){ FAIL("skip is offered for a merge"); }

    sh("cd ops2 && git checkout -q -b r1 HEAD~1 && printf 'rebase me\\n' > f.txt && git commit -q -am r1");
    git_cmd_rebase(&c, (char*)"side");
    if (run_cmd(&git, &c, &r)){ FAIL("a conflicting rebase succeeded"); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("rebase in progress", git.op, GitOp_Rebase);
    if (!git_cmd_op(&c, git.op, 1) || !run_cmd(&git, &c, &r)){ FAIL("rebase abort: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("no operation after the rebase abort", git.op, GitOp_None);
    check_eq("still on r1", str(git.head), "r1");
    sh("cd ops2 && git checkout -q -b r2 main && printf 'r2\\n' > other.txt && git add other.txt && git commit -q -m r2 && git checkout -q side");
    git_cmd_rebase(&c, (char*)"r2");
    if (!run_cmd(&git, &c, &r)){ FAIL("rebase: %s", r.message); }
    sh("cd ops2 && git checkout -q main");
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean before the cherry-pick", git.file_count, 0);
    std::string conflicting = git_out_at(dir, "rev-parse r1");
    std::string cp = "cd '" + dir + "' && GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@e GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@e git cherry-pick " + conflicting + " >/dev/null 2>&1";
    (void)!system(cp.c_str());
    git_refresh(&git, (char*)dir.c_str());
    check_int("cherry-pick in progress", git.op, GitOp_CherryPick);
    if (!git_cmd_op(&c, git.op, 2) || !run_cmd(&git, &c, &r)){ FAIL("cherry-pick skip: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("no operation after the skip", git.op, GitOp_None);
    git_free(&git);
}

function std::string
subjects_at(const std::string &dir){
    std::string out = git_out_at(dir, "log --format=%s");
    for (size_t i = 0; i < out.size(); i += 1){
        if (out[i] == '\n'){
            out[i] = ',';
        }
    }
    return(out);
}

function Git_Commit*
commit_named(Git_State *git, const char *subject){
    for (i32 i = 0; i < git->commit_count; i += 1){
        if (str(git->commits[i].subject) == subject){
            return(&git->commits[i]);
        }
    }
    return(0);
}

function void
test_history(void){
    sh("git init -q -b main hist && cd hist && for i in 1 2 3 4 5; do printf \"$i\\n\" > f$i.txt && git add . && git commit -q -m c$i; done");
    std::string dir = root_dir + "/hist";
    Git_State git = {};
    Git_Result r;
    Git_Command c;
    git_refresh(&git, (char*)dir.c_str());
    check_int("five commits", git.commit_count, 5);
    check_eq("order", subjects_at(dir), "c5,c4,c3,c2,c1");
    check_eq("no graph by default", str(git.commits[0].graph), "");
    git.commit_limit = 3;
    git.graph = true;
    git_refresh(&git, (char*)dir.c_str());
    check_int("the limit", git.commit_count, 3);
    check_eq("the graph column", str(git.commits[0].graph), "* ");
    check_eq("the subject is not in the graph", str(git.commits[0].subject), "c5");
    git.commit_limit = 0;
    git.graph = false;
    git_refresh(&git, (char*)dir.c_str());

    Git_Commit *commit = commit_named(&git, "c3");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Reword, (char*)"c3 new\n\nwith a body", &r)){ FAIL("reword: %s", r.message); }
    check_eq("after the reword", subjects_at(dir), "c5,c4,c3 new,c2,c1");
    check_eq("the body", git_out_at(dir, "log --format=%b --skip=2 -n1"), "with a body");
    git_refresh(&git, (char*)dir.c_str());
    {
        Arena arena = make_arena_system(KB(16));
        Git_Commit *reworded = commit_named(&git, "c3 new");
        if (reworded == 0){ FAIL("the reworded commit is not listed"); }
        else{ check_eq("the whole message", str(git_commit_message(&arena, &git, reworded)), "c3 new\n\nwith a body"); }
        linalloc_clear(&arena);
    }
    check_eq("no operation after the reword", std::to_string(git.op), std::to_string(GitOp_None));
    commit = commit_named(&git, "c2");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Drop, 0, &r)){ FAIL("drop: %s", r.message); }
    check_eq("after the drop", subjects_at(dir), "c5,c4,c3 new,c1");
    check_eq("the dropped file is gone", std::to_string(access((dir + "/f2.txt").c_str(), F_OK) == 0), "0");
    git_refresh(&git, (char*)dir.c_str());
    commit = commit_named(&git, "c4");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_MoveNewer, 0, &r)){ FAIL("move newer: %s", r.message); }
    check_eq("after moving c4 up", subjects_at(dir), "c4,c5,c3 new,c1");
    git_refresh(&git, (char*)dir.c_str());
    commit = commit_named(&git, "c4");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_MoveOlder, 0, &r)){ FAIL("move older: %s", r.message); }
    check_eq("after moving c4 down", subjects_at(dir), "c5,c4,c3 new,c1");
    git_refresh(&git, (char*)dir.c_str());
    commit = commit_named(&git, "c3 new");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Squash, 0, &r)){ FAIL("squash: %s", r.message); }
    check_eq("after the squash", subjects_at(dir), "c5,c4,c1");
    check_eq("the squashed message has both", git_out_at(dir, "log --format=%B --skip=2 -n1").find("c3 new") != std::string::npos ? "yes" : "no", "yes");
    git_refresh(&git, (char*)dir.c_str());
    commit = commit_named(&git, "c4");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Fixup, 0, &r)){ FAIL("fixup: %s", r.message); }
    check_eq("after the fixup", subjects_at(dir), "c5,c1");
    check_eq("all the files are there", read_text(dir + "/f4.txt"), "4\n");
    git_refresh(&git, (char*)dir.c_str());
    commit = commit_named(&git, "c1");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Edit, 0, &r)){ FAIL("edit: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("the rebase is stopped", git.op, GitOp_Rebase);
    if (!git_cmd_op(&c, git.op, 0) || !run_cmd(&git, &c, &r)){ FAIL("continue: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("the rebase is done", git.op, GitOp_None);
    check_eq("the history is whole", subjects_at(dir), "c5,c1");
    commit = commit_named(&git, "c1");
    if (commit == 0 || !git_history_edit(&git, commit, GitEdit_Reword, (char*)"first", &r)){ FAIL("reword the root: %s", r.message); }
    check_eq("the root is reworded", subjects_at(dir), "c5,first");

    git_refresh(&git, (char*)dir.c_str());
    git_cmd_reset(&c, GitReset_Soft, (char*)"HEAD~1");
    if (!run_cmd(&git, &c, &r)){ FAIL("soft reset: %s", r.message); }
    check_eq("soft: staged", git_out_at(dir, "diff --cached --name-only"), "f5.txt");
    git_cmd_reset(&c, GitReset_Mixed, (char*)"HEAD");
    if (!run_cmd(&git, &c, &r)){ FAIL("mixed reset: %s", r.message); }
    check_eq("mixed: untracked", git_out_at(dir, "status --porcelain"), "?? f5.txt");
    sh("cd hist && git add f5.txt && git commit -q -m c5");
    git_cmd_reset(&c, GitReset_Hard, (char*)"HEAD~1");
    if (!run_cmd(&git, &c, &r)){ FAIL("hard reset: %s", r.message); }
    check_eq("hard: gone", subjects_at(dir), "first");
    check_eq("hard: clean", git_out_at(dir, "status --porcelain"), "");

    sh("cd hist && printf 'a\\n' > a.txt && git add . && git commit -q -m add-a");
    git_refresh(&git, (char*)dir.c_str());
    std::string head_hash = str(git.commits[0].hash);
    git_cmd_revert(&c, (char*)head_hash.c_str(), false);
    if (!run_cmd(&git, &c, &r)){ FAIL("revert: %s", r.message); }
    check_eq("revert commit", git_out_at(dir, "log -n1 --format=%s"), "Revert \"add-a\"");
    sh("cd hist && git checkout -q -b other $(git rev-list --max-parents=0 main); printf 'x\\n' > x.txt && git add . && git commit -q -m pick-x && printf 'y\\n' > y.txt && git add . && git commit -q -m pick-y && git checkout -q main");
    std::string x = git_out_at(dir, "rev-parse other~1");
    std::string y = git_out_at(dir, "rev-parse other");
    char *hashes[2] = {(char*)x.c_str(), (char*)y.c_str()};
    git_cmd_cherry_pick(&c, hashes, 2);
    if (!run_cmd(&git, &c, &r)){ FAIL("cherry-pick: %s", r.message); }
    check_eq("picked", git_out_at(dir, "log -n2 --format=%s"), "pick-y\npick-x");

    sh("cd hist && printf 'changed\\n' >> f1.txt && printf 'new\\n' > new.txt");
    git_cmd_stash_push(&c, (char*)"work in progress");
    if (!run_cmd(&git, &c, &r)){ FAIL("stash push: %s", r.message); }
    check_eq("the tree is clean after the stash", git_out_at(dir, "status --porcelain"), "");
    git_refresh(&git, (char*)dir.c_str());
    check_int("one stash", git.stash_count, 1);
    check_eq("the stash message", str(git.stashes[0].message).find("work in progress") != std::string::npos ? "yes" : "no", "yes");
    git_cmd_stash_apply(&c, (char*)"stash@{0}", false);
    if (!run_cmd(&git, &c, &r)){ FAIL("stash apply: %s", r.message); }
    check_eq("the files are back", read_text(dir + "/new.txt"), "new\n");
    git_refresh(&git, (char*)dir.c_str());
    check_int("apply keeps the stash", git.stash_count, 1);
    sh("cd hist && git checkout -q -- f1.txt && rm new.txt");
    git_cmd_stash_apply(&c, (char*)"stash@{0}", true);
    if (!run_cmd(&git, &c, &r)){ FAIL("stash pop: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("pop drops the stash", git.stash_count, 0);
    sh("cd hist && git stash push -q -u -m two");
    git_cmd_stash_drop(&c, (char*)"stash@{0}");
    if (!run_cmd(&git, &c, &r)){ FAIL("stash drop: %s", r.message); }
    check_eq("the stash list is empty", git_out_at(dir, "stash list"), "");

    sh("cd hist && printf 'fix\\n' >> a.txt && git add a.txt");
    std::string older = git_out_at(dir, "rev-parse main~3");
    git_cmd_fixup_commit(&c, (char*)older.c_str());
    if (!run_cmd(&git, &c, &r)){ FAIL("fixup commit: %s", r.message); }
    if (git_out_at(dir, "log -n1 --format=%s").rfind("fixup! ", 0) != 0){ FAIL("fixup message: %s", git_out_at(dir, "log -n1 --format=%s").c_str()); }

    sh("cd hist && git reset -q --hard HEAD~1 && printf 'u\\n' > u.txt && git add u.txt && git commit -q -m undo-me");
    char what[256], from[256];
    if (!git_undo_command(&git, &c, what, sizeof(what), from, sizeof(from))){ FAIL("undo of a commit"); }
    else{
        check_eq("the reflog entry", std::string(what).substr(0, 6), "commit");
        if (!run_cmd(&git, &c, &r)){ FAIL("undo: %s", r.message); }
        check_eq("undo: staged again", git_out_at(dir, "diff --cached --name-only"), "u.txt");
    }
    sh("cd hist && git reset -q --hard && git checkout -q other");
    if (!git_undo_command(&git, &c, what, sizeof(what), from, sizeof(from))){ FAIL("undo of a checkout"); }
    else{
        check_eq("the branch it left", std::string(from), "main");
        if (!run_cmd(&git, &c, &r)){ FAIL("undo checkout: %s", r.message); }
        check_eq("back on main", git_out_at(dir, "branch --show-current"), "main");
    }
    git_free(&git);
}

function void
test_hunks(void){
    sh("git init -q -b main hunks && cd hunks && for i in $(seq 1 30); do echo line$i; done > big.txt && git add . && git commit -q -m base && "
       "sed -i -e 's/^line2$/TWO/' -e 's/^line3$/THREE/' -e 's/^line15$/FIFTEEN/' -e 's/^line28$/TWENTYEIGHT/' big.txt");
    std::string dir = root_dir + "/hunks";
    Git_State git = {};
    Git_Result r;
    git_refresh(&git, (char*)dir.c_str());
    check_int("one changed file", git.file_count, 1);
    Git_Diff diff = {};
    if (!git_diff_load(&git, &git.files[0], false, &diff)){ FAIL("diff did not load"); return; }
    check_int("three hunks", diff.hunk_count, 3);
    check_int("header lines", diff.header_count, 4);
    check_int("the first hunk is at 4", diff.hunks[0].first, 4);
    if (!git_diff_is_change(&diff, diff.hunks[0].first + 1)){  }
    b32 *selected = (b32*)calloc((size_t)diff.line_count, sizeof(b32));

    for (i32 i = diff.hunks[1].first + 1; i < diff.hunks[1].first + diff.hunks[1].count; i += 1){
        selected[i] = true;
    }
    if (!git_diff_apply(&git, &diff, selected, &r)){ FAIL("stage a hunk: %s", r.message); }
    check_eq("command", r.command, "git apply --cached --recount");
    std::string cached = git_out_at(dir, "diff --cached");
    if (cached.find("+FIFTEEN") == std::string::npos || cached.find("TWO") != std::string::npos || cached.find("TWENTYEIGHT") != std::string::npos){ FAIL("only line 15 is staged: %s", cached.c_str()); }
    git_refresh(&git, (char*)dir.c_str());
    git_diff_load(&git, &git.files[0], false, &diff);
    check_int("two hunks are left", diff.hunk_count, 2);

    free(selected);
    selected = (b32*)calloc((size_t)diff.line_count, sizeof(b32));
    for (i32 i = diff.hunks[0].first + 1; i < diff.hunks[0].first + diff.hunks[0].count; i += 1){
        if (str(diff.lines[i]) == "-line2" || str(diff.lines[i]) == "+TWO"){
            selected[i] = true;
        }
    }
    if (!git_diff_apply(&git, &diff, selected, &r)){ FAIL("stage lines: %s", r.message); }
    check_eq("the index has line 2 gone, line 3 kept, TWO added", git_out_at(dir, "show :big.txt | sed -n 2,3p"), "line3\nTWO");
    check_eq("the index has line 15", git_out_at(dir, "show :big.txt | sed -n 15p"), "FIFTEEN");
    check_eq("the work tree has all of it", git_out_at(dir, "show :big.txt | sed -n 28p"), "line28");

    git_refresh(&git, (char*)dir.c_str());
    git_diff_load(&git, &git.files[0], true, &diff);
    check_int("two staged hunks", diff.hunk_count, 2);
    free(selected);
    selected = (b32*)calloc((size_t)diff.line_count, sizeof(b32));
    for (i32 i = diff.hunks[1].first + 1; i < diff.hunks[1].first + diff.hunks[1].count; i += 1){
        selected[i] = true;
    }
    if (!git_diff_apply(&git, &diff, selected, &r)){ FAIL("unstage a hunk: %s", r.message); }
    check_eq("line 15 is not staged any more", git_out_at(dir, "show :big.txt | sed -n 15p"), "line15");
    check_eq("the lines of the first hunk are still staged", git_out_at(dir, "show :big.txt | sed -n 2,3p"), "line3\nTWO");
    git_refresh(&git, (char*)dir.c_str());
    git_diff_load(&git, &git.files[0], true, &diff);
    free(selected);
    selected = (b32*)calloc((size_t)diff.line_count, sizeof(b32));
    for (i32 i = diff.hunks[0].first + 1; i < diff.hunks[0].first + diff.hunks[0].count; i += 1){
        if (str(diff.lines[i]) == "+TWO"){
            selected[i] = true;
        }
    }
    if (git_diff_apply(&git, &diff, selected, &r)){
        check_eq("only the added line left the index", git_out_at(dir, "show :big.txt | sed -n 2,3p"), "line3\nline4");
    }
    else{
        FAIL("unstage a line: %s", r.message);
    }
    free(selected);
    selected = (b32*)calloc((size_t)diff.line_count, sizeof(b32));
    if (git_diff_apply(&git, &diff, selected, &r)){ FAIL("nothing selected worked"); }
    check_eq("nothing selected: message", r.message, "No changed line is selected");
    free(selected);
    git_diff_free(&diff);
    git_free(&git);
}

int
main(void){
    setvbuf(stdout, 0, _IONBF, 0);
    setenv("GIT_AUTHOR_NAME", "Test", 1);
    setenv("GIT_AUTHOR_EMAIL", "test@example.com", 1);
    setenv("GIT_COMMITTER_NAME", "Test", 1);
    setenv("GIT_COMMITTER_EMAIL", "test@example.com", 1);
    setenv("GIT_CONFIG_GLOBAL", "/dev/null", 1);
    test_parsers();
    test_ref_parsers();
    test_worktree_parsers();
    if (system("git --version >/dev/null 2>&1") != 0){
        printf("git: git is not installed, the repository tests are skipped\n");
        return(failures != 0);
    }
    char templ[] = "/tmp/fiveed_git_test_XXXXXX";
    char *made = mkdtemp(templ);
    if (made == 0){
        printf("FAIL: no temporary directory\n");
        return(1);
    }
    root_dir = made;
    sh("mkdir -p home");
    test_not_a_repo();
    test_empty_repo();
    test_repo_config_commands();
    test_threaded_refresh();
    test_states();
    test_conflict();
    test_odd_names();
    test_changes();
    test_changes_without_commits();
    test_branches();
    test_option_names();
    test_operations();
    test_history();
    test_hunks();
    test_worktrees();
    test_submodules();
    std::string cleanup = "rm -rf '" + root_dir + "'";
    (void)!system(cleanup.c_str());
    if (failures == 0){
        printf("git: all tests passed\n");
    }
    return(failures != 0);
}
