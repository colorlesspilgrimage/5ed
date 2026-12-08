/*
5ed_git_test.cpp - Test of the git panel model (src/custom/5ed_git.cpp).
*/

// Usage: test_git
// Feeds the parsers canned git output (paths with spaces, renames, conflicts, no upstream), then
// builds real repositories in a temporary directory with the `git` program and reads them back
// through git_refresh: files in every state, branches with upstream counts, commits, stashes,
// a merge conflict, an empty repository, and a directory that is no repository. Then the text
// for the main box. The test is skipped (and passes) when `git` is not installed.

#define FIVEED_TEST_REAL_RUN
#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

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
        FAIL("file %s is not listed", path);
        return;
    }
    if (f->x != x || f->y != y || f->kind != kind){
        FAIL("file %s: %c%c kind %d, wanted %c%c kind %d", path, f->x, f->y, f->kind, x, y, kind);
    }
}

////////////////////////////////
// Canned output

function void
test_parsers(void){
    Git_State git = {};
    git.arena = make_arena_system(KB(64));
    git.arena_ready = true;

    // Status. Note the path with spaces, the rename (old path in the next record), the conflict
    // and the untracked file.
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
    // The order: conflicts, then tracked, then untracked.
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

    // No commits, no upstream.
    const char initial[] =
        "# branch.oid (initial)\0"
        "# branch.head main\0"
        "? a.txt\0";
    git_parse_status(&git, SCu8((u8*)initial, sizeof(initial) - 1));
    check_int("no commits", git.no_commits, 1);
    check_int("no ab", git.has_ab, 0);
    check_eq("no oid", str(git.head_oid), "");
    check_eq("no upstream", str(git.upstream), "");

    // A truncated or odd record does not crash.
    const char odd[] = "1 .M\0u\0?\0# branch.ab\0# branch.ab +x\0 \0";
    git_parse_status(&git, SCu8((u8*)odd, sizeof(odd) - 1));

    // Branches.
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

    // Log.
    const char log[] =
        "1111111111111111111111111111111111111111\x1f" "1111111\x1f" "Ann\x1f" "2 hours ago\x1f" "HEAD -> main, origin/main\x1f" "2222222222222222222222222222222222222222 3333333333333333333333333333333333333333\x1f" "Merge: with \x1f in it\0"
        "2222222222222222222222222222222222222222\x1f" "2222222\x1f" "Bob\x1f" "3 days ago\x1f\x1f\x1f" "Root\0";
    git_parse_log(&git, SCu8((u8*)log, sizeof(log) - 1));
    check_int("commit count", git.commit_count, 2);
    if (git.commit_count == 2){
        check_int("merge parents", git.commits[0].parent_count, 2);
        check_int("root parents", git.commits[1].parent_count, 0);
        check_eq("refs", str(git.commits[0].refs), "HEAD -> main, origin/main");
        check_eq("author", str(git.commits[1].author), "Bob");
        check_eq("subject", str(git.commits[1].subject), "Root");
        check_eq("short", str(git.commits[0].short_hash), "1111111");
    }

    // Stash.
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

////////////////////////////////
// Real repositories

global std::string root_dir;

function void
sh(const std::string &script){
    // A clean environment for git: no user config, fixed identity and dates.
    std::string command =
        "cd '" + root_dir + "' && "
        "export HOME='" + root_dir + "/home' GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null "
        "GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com "
        "GIT_EDITOR=true LC_ALL=C; set -e; " + script + " >/dev/null 2>&1";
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
    // A directory that does not exist: no crash, no repo.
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
test_states(void){
    // A remote, a clone with local commits (ahead), a behind count, every file state, a stash.
    sh("git init -q -b main origin_src && cd origin_src && printf 'one\\n' > one.txt && printf 'two\\n' > two.txt && "
       "printf 'three\\n' > 'with space.txt' && git add . && git commit -q -m 'first commit' && "
       "cd .. && git clone -q --bare origin_src origin.git && git clone -q origin.git work && git clone -q origin.git other");
    sh("cd other && printf 'upstream\\n' > up.txt && git add up.txt && git commit -q -m 'upstream commit' && git push -q origin main");
    sh("cd work && git fetch -q && printf 'local\\n' > local.txt && git add local.txt && git commit -q -m 'local commit' && git branch topic");
    sh("cd work && printf 'changed\\n' >> one.txt && git add one.txt && printf 'more\\n' >> one.txt && "   // MM
       "git mv two.txt moved.txt && "                                                                      // R.
       "printf 'edit\\n' >> 'with space.txt' && "                                                          // .M
       "printf 'new\\n' > brand_new.txt && git add brand_new.txt && "                                      // A.
       "printf 'free\\n' > untracked.txt && mkdir -p deep/er && printf 'd\\n' > deep/er/file.txt");        // ??
    Git_State git = {};
    std::string dir = root_dir + "/work";
    git_refresh(&git, (char*)dir.c_str());
    check_int("repo", git.is_repo, 1);
    check_int("has commits", git.no_commits, 0);
    check_eq("head", str(git.head), "main");
    check_eq("upstream", str(git.upstream), "origin/main");
    check_int("has ab", git.has_ab, 1);
    check_int("ahead", git.ahead, 1);
    check_int("behind", git.behind, 1); // fetched the upstream commit, not merged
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

    // The text for the main box.
    Arena scratch = make_arena_system(KB(64));
    Git_File *one = find_file(&git, "one.txt");
    if (one != 0){
        std::string text = str(git_text_file(&scratch, &git, one));
        if (text.find("+more") == std::string::npos || text.find("Staged changes:") == std::string::npos ||
            text.find("+changed") == std::string::npos){
            FAIL("diff of MM file: '%s'", text.c_str());
        }
        // The work tree part comes before the staged part.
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

    // A stash, and the files go away from the status.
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
    // The merge fails with a conflict, which makes the script fail: ignore that.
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
    // A path with a newline, a quote and non ASCII text comes back whole (the -z format).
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


////////////////////////////////
// Changes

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

    // Stage and unstage a modified file.
    sh("cd ops && printf 'more\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    if (!git_op_stage(&git, find_file(&git, "a.txt"), &r)){ FAIL("stage: %s", r.message); }
    check_eq("stage command", r.command, "git add -- a.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", 'M', '.', GitFile_Tracked);
    if (!git_op_unstage(&git, find_file(&git, "a.txt"), &r)){ FAIL("unstage: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);

    // A new file, and a file with a space.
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

    // Everything.
    if (!git_op_stage_all(&git, &r)){ FAIL("stage all: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", 'M', '.', GitFile_Tracked);
    check_file(&git, "n.txt", 'A', '.', GitFile_Tracked);
    if (!git_op_unstage_all(&git, &r)){ FAIL("unstage all: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "a.txt", '.', 'M', GitFile_Tracked);
    check_file(&git, "n.txt", '?', '?', GitFile_Untracked);

    // Discard: a modified file goes back, a new file goes away, a staged new file goes away.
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

    // A file with staged and work tree changes: discard takes both.
    sh("cd ops && printf 'x\\n' >> b.txt && git add b.txt && printf 'y\\n' >> b.txt");
    git_refresh(&git, (char*)dir.c_str());
    check_file(&git, "b.txt", 'M', 'M', GitFile_Tracked);
    git_op_discard(&git, find_file(&git, "b.txt"), &r);
    check_eq("discarded MM", read_text(dir + "/b.txt"), "two\n");
    git_refresh(&git, (char*)dir.c_str());
    check_int("clean after MM", git.file_count, 0);

    // A staged rename: discard puts the old file back.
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

    // Unstage of a rename restores both paths in the index.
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

    // Commit: a summary and a description, with characters that a shell would eat.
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
    // An empty summary does not commit.
    sh("cd ops && printf 'again\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    if (git_op_commit(&git, SCu8((u8*)"  "), SCu8(), &r)){ FAIL("an empty summary committed"); }
    // Nothing staged: git says so.
    git_op_unstage(&git, find_file(&git, "a.txt") ? find_file(&git, "a.txt") : 0, &r);

    // Amend keeps the message and takes the staged change.
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    std::string before = git_out("rev-parse HEAD");
    if (!git_op_amend(&git, &r)){ FAIL("amend: %s", r.message); }
    check_eq("amend keeps one commit", git_out("rev-list --count HEAD"), "2\n");
    if (git_out("rev-parse HEAD") == before){ FAIL("amend did not change the commit"); }
    check_eq("amend keeps the message", git_out("log -1 --format=%s"), std::string(summary) + "\n");
    check_eq("amended content", read_text(dir + "/a.txt"), "one\nmore\nagain\n");

    // Ignore.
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
    // A tracked file is refused.
    sh("cd ops && printf 'z\\n' >> a.txt");
    git_refresh(&git, (char*)dir.c_str());
    if (git_op_ignore(&git, find_file(&git, "a.txt"), &r)){ FAIL("ignore of a tracked file succeeded"); }

    // The files of a commit.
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
    // A rename in a commit.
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
    // The first commit.
    git_refresh(&git, (char*)dir.c_str());
    git_op_stage(&git, find_file(&git, "a.txt"), &r);
    if (!git_op_commit(&git, SCu8((u8*)"first"), SCu8(), &r)){ FAIL("first commit: %s", r.message); }
    git_refresh(&git, (char*)dir.c_str());
    check_int("the repository has a commit", git.commit_count, 1);
    check_int("and the flag is gone", git.no_commits, 0);
    git_free(&git);
}

int
main(void){
    test_parsers();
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
    test_states();
    test_conflict();
    test_odd_names();
    test_changes();
    test_changes_without_commits();
    std::string cleanup = "rm -rf '" + root_dir + "'";
    (void)!system(cleanup.c_str());
    if (failures == 0){
        printf("git: all tests passed\n");
    }
    return(failures != 0);
}
