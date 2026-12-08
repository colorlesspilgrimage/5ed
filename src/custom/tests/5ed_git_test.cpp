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
    std::string cleanup = "rm -rf '" + root_dir + "'";
    (void)!system(cleanup.c_str());
    if (failures == 0){
        printf("git: all tests passed\n");
    }
    return(failures != 0);
}
