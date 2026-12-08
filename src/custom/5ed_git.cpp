// Git panel model. See 5ed_git.h.

////////////////////////////////
// Running git

// The environment of every git command: no prompt can wait for input, and the messages are
// in C so the parsers and the user see the same text everywhere.
global char *git_env_common[] = {
    (char*)"LC_ALL=C",
    (char*)"GIT_TERMINAL_PROMPT=0",
    (char*)"GIT_PAGER=cat",
    (char*)"GIT_EDITOR=true",
    (char*)"GIT_SEQUENCE_EDITOR=true",
    (char*)"GIT_MERGE_AUTOEDIT=no",
    0,
};
// Read commands do not take the index lock, so the panel does not fight a build or another git.
global char *git_env_read[] = {
    (char*)"LC_ALL=C",
    (char*)"GIT_TERMINAL_PROMPT=0",
    (char*)"GIT_PAGER=cat",
    (char*)"GIT_OPTIONAL_LOCKS=0",
    (char*)"GIT_EDITOR=true",
    0,
};

struct Git_Output{
    u8 *data;     // malloc'd, null terminated; the caller frees it with git_output_free
    u64 size;
    u8 err[1024]; // the first part of what git wrote on its error output, null terminated
    u64 err_size;
};

function void
git_output_free(Git_Output *output){
    free(output->data);
    output->data = 0;
    output->size = 0;
}

function String_Const_u8
git_output_text(Git_Output *output){
    return(SCu8(output->data, output->size));
}

function String_Const_u8
git_output_error(Git_Output *output){
    String_Const_u8 error = SCu8(output->err, output->err_size);
    // The first line says what is wrong ("fatal: not a git repository ...").
    u64 line = string_find_first(error, '\n');
    if (line < error.size){
        error = string_prefix(error, line);
    }
    return(error);
}

// Runs `git` with the null terminated arguments in dir. `env` is git_env_read or git_env_common.
// Returns true if git ran and exited with
// 0 or `ok_code`. The output buffer is malloc'd at its full size, which costs only the pages
// git writes to.
function b32
git_run_env(char *dir, char **args, char **env, u8 *input, u64 input_size,
            i32 timeout_ms, u64 max_output, i32 ok_code, Git_Output *output){
    block_zero_struct(output);
    i32 count = 0;
    while (args[count] != 0){
        count += 1;
    }
    char **argv = (char**)malloc(sizeof(char*)*(count + 2));
    argv[0] = (char*)"git";
    for (i32 i = 0; i < count; i += 1){
        argv[i + 1] = args[i];
    }
    argv[count + 1] = 0;
    output->data = (u8*)malloc(max_output + 1);
    u64 err_size = 0;
    i32 code = 0;
    i32 status = system_run_capture(dir, argv, env, input, input_size, output->data, max_output, &output->size,
                                    output->err, sizeof(output->err) - 1, &err_size, &code, timeout_ms);
    free(argv);
    output->data[output->size] = 0;
    output->err_size = err_size;
    output->err[err_size] = 0;
    b32 result = false;
    if (status == RUN_OK){
        result = (code == 0 || code == ok_code);
    }
    else{
        char *message = (status == RUN_TIMEOUT) ? (char*)"git took too long" : (char*)"cannot run git";
        output->err_size = cstring_length(message);
        block_copy(output->err, message, output->err_size + 1);
    }
    return(result);
}

function b32
git_run(char *dir, char **args, i32 timeout_ms, u64 max_output, i32 ok_code, Git_Output *output){
    return(git_run_env(dir, args, git_env_read, 0, 0, timeout_ms, max_output, ok_code, output));
}

////////////////////////////////
// Parsing helpers

// Takes the text up to the next `sep` (or the end) off the front of *rest.
function String_Const_u8
git_take(String_Const_u8 *rest, u8 sep){
    u64 i = string_find_first(*rest, sep);
    String_Const_u8 field = string_prefix(*rest, i);
    *rest = string_skip(*rest, i + 1);
    return(field);
}

function String_Const_u8
git_trim_end(String_Const_u8 string){
    while (string.size > 0 && (string.str[string.size - 1] == '\n' || string.str[string.size - 1] == '\r' ||
                               string.str[string.size - 1] == ' ')){
        string.size -= 1;
    }
    return(string);
}

function i32
git_int(String_Const_u8 string){
    i32 value = 0;
    for (u64 i = 0; i < string.size; i += 1){
        if (string.str[i] < '0' || string.str[i] > '9'){
            break;
        }
        value = value*10 + (string.str[i] - '0');
    }
    return(value);
}

function b32
git_starts_with(String_Const_u8 string, const char *prefix){
    u64 n = cstring_length(prefix);
    return(string.size >= n && block_match(string.str, (void*)prefix, n));
}

////////////////////////////////
// Files

function b32
git_file_has_staged(Git_File *file){
    return(file->kind == GitFile_Tracked && file->x != '.');
}

function b32
git_file_has_unstaged(Git_File *file){
    return(file->kind == GitFile_Untracked || (file->kind == GitFile_Tracked && file->y != '.') || file->kind == GitFile_Conflict);
}

function int
git_file_compare(const void *a, const void *b){
    Git_File *fa = (Git_File*)a;
    Git_File *fb = (Git_File*)b;
    // Conflicts first, then tracked changes, then untracked, each by path.
    i32 ra = (fa->kind == GitFile_Conflict) ? 0 : (fa->kind == GitFile_Tracked) ? 1 : 2;
    i32 rb = (fb->kind == GitFile_Conflict) ? 0 : (fb->kind == GitFile_Tracked) ? 1 : 2;
    if (ra != rb){
        return(ra < rb ? -1 : 1);
    }
    u64 n = Min(fa->path.size, fb->path.size);
    int c = memcmp(fa->path.str, fb->path.str, n);
    if (c != 0){
        return(c);
    }
    return(fa->path.size < fb->path.size ? -1 : (fa->path.size > fb->path.size ? 1 : 0));
}

// `git status --porcelain=v2 --branch -z`: records end in NUL. A header starts with "# ". A
// record "1" is an ordinary change, "2" a rename or copy (the old path is the next record), "u"
// a conflict, "?" an untracked file.
function void
git_parse_status(Git_State *git, String_Const_u8 text){
    Arena *arena = &git->arena;
    git->head = string_u8_litexpr("");
    git->head_oid = string_u8_litexpr("");
    git->upstream = string_u8_litexpr("");
    git->has_ab = false;
    git->ahead = 0;
    git->behind = 0;
    git->no_commits = false;
    
    // First count the records, so the array has its size.
    i32 cap = 0;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == 0){
            cap += 1;
        }
    }
    cap += 1;
    git->files = push_array_zero(arena, Git_File, cap);
    git->file_count = 0;
    
    String_Const_u8 rest = text;
    while (rest.size > 0){
        String_Const_u8 record = git_take(&rest, 0);
        if (record.size < 2){
            continue;
        }
        u8 type = record.str[0];
        if (type == '#'){
            String_Const_u8 line = string_skip(record, 2);
            if (git_starts_with(line, "branch.oid ")){
                String_Const_u8 oid = string_skip(line, 11);
                if (string_match(oid, string_u8_litexpr("(initial)"))){
                    git->no_commits = true;
                }
                else{
                    git->head_oid = push_string_copy(arena, oid);
                }
            }
            else if (git_starts_with(line, "branch.head ")){
                git->head = push_string_copy(arena, string_skip(line, 12));
            }
            else if (git_starts_with(line, "branch.upstream ")){
                git->upstream = push_string_copy(arena, string_skip(line, 16));
            }
            else if (git_starts_with(line, "branch.ab ")){
                String_Const_u8 ab = string_skip(line, 10);
                String_Const_u8 plus = git_take(&ab, ' ');
                String_Const_u8 minus = ab;
                if (plus.size > 1 && minus.size > 1 && plus.str[0] == '+' && minus.str[0] == '-'){
                    git->ahead = git_int(string_skip(plus, 1));
                    git->behind = git_int(string_skip(minus, 1));
                    git->has_ab = true;
                }
            }
            continue;
        }
        
        Git_File file = {};
        i32 skip_fields = 0; // the space separated fields between XY and the path
        if (type == '1'){
            skip_fields = 6;
        }
        else if (type == '2'){
            skip_fields = 7;
        }
        else if (type == 'u'){
            skip_fields = 8;
        }
        else if (type == '?'){
            file.kind = GitFile_Untracked;
            file.x = '?';
            file.y = '?';
            file.path = push_string_copy(arena, string_skip(record, 2));
            git->files[git->file_count] = file;
            git->file_count += 1;
            continue;
        }
        else{
            // '!' (ignored) or something newer than this parser: not shown.
            continue;
        }
        String_Const_u8 fields = string_skip(record, 2); // after "T "
        String_Const_u8 xy = git_take(&fields, ' ');
        if (xy.size < 2){
            continue;
        }
        file.x = xy.str[0];
        file.y = xy.str[1];
        file.kind = (type == 'u') ? GitFile_Conflict : GitFile_Tracked;
        for (i32 i = 0; i < skip_fields && fields.size > 0; i += 1){
            git_take(&fields, ' ');
        }
        file.path = push_string_copy(arena, fields);
        if (type == '2'){
            file.orig = push_string_copy(arena, git_take(&rest, 0));
        }
        git->files[git->file_count] = file;
        git->file_count += 1;
    }
    if (git->file_count > 1){
        qsort(git->files, (size_t)git->file_count, sizeof(Git_File), git_file_compare);
    }
}

////////////////////////////////
// Branches, commits, stashes

// `for-each-ref` with fields separated by NUL and records by a new line. The same format reads
// local branches, remote branches and tags. With require_slash, names with no '/' are dropped
// (git shortens refs/remotes/origin/HEAD to "origin").
function Git_Branch*
git_parse_ref_list(Git_State *git, String_Const_u8 text, i32 *count, b32 require_slash, b32 head_first){
    Arena *arena = &git->arena;
    i32 cap = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == '\n'){
            cap += 1;
        }
    }
    Git_Branch *list = push_array_zero(arena, Git_Branch, cap);
    *count = 0;
    String_Const_u8 rest = text;
    while (rest.size > 0){
        String_Const_u8 line = git_take(&rest, '\n');
        if (line.size == 0){
            continue;
        }
        Git_Branch branch = {};
        String_Const_u8 head = git_take(&line, 0);
        branch.is_head = (head.size > 0 && head.str[0] == '*');
        branch.name = push_string_copy(arena, git_take(&line, 0));
        branch.upstream = push_string_copy(arena, git_take(&line, 0));
        String_Const_u8 track = git_take(&line, 0); // "[ahead 1, behind 2]", "[gone]" or ""
        if (track.size >= 2 && track.str[0] == '['){
            track = string_skip(string_chop(track, 1), 1);
        }
        branch.track = push_string_copy(arena, track);
        branch.oid = push_string_copy(arena, git_take(&line, 0));
        branch.date = push_string_copy(arena, git_take(&line, 0));
        branch.subject = push_string_copy(arena, line);
        if (branch.name.size == 0 || git_starts_with(branch.name, "(")){
            continue; // "(HEAD detached at ...)"
        }
        if (require_slash && string_find_first(branch.name, '/') >= branch.name.size){
            continue;
        }
        list[*count] = branch;
        *count += 1;
    }
    // The branch that is checked out first, then the most recent: the order of for-each-ref
    // with --sort=-committerdate is kept for the rest.
    if (head_first){
        for (i32 i = 1; i < *count; i += 1){
            if (list[i].is_head){
                Git_Branch head = list[i];
                for (i32 j = i; j > 0; j -= 1){
                    list[j] = list[j - 1];
                }
                list[0] = head;
                break;
            }
        }
    }
    return(list);
}

function void
git_parse_branches(Git_State *git, String_Const_u8 text){
    git->branches = git_parse_ref_list(git, text, &git->branch_count, false, true);
}

function void
git_parse_remote_branches(Git_State *git, String_Const_u8 text){
    git->remote_branches = git_parse_ref_list(git, text, &git->remote_branch_count, true, false);
}

function void
git_parse_tags(Git_State *git, String_Const_u8 text){
    git->tags = git_parse_ref_list(git, text, &git->tag_count, false, false);
}

// `git worktree list --porcelain`: blocks of "worktree <path>", "HEAD <hash>", "branch <ref>" (or
// "detached", "bare"), "locked", "prunable", separated by an empty line.
function void
git_parse_worktrees(Git_State *git, String_Const_u8 text){
    Arena *arena = &git->arena;
    i32 cap = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == '\n'){
            cap += 1;
        }
    }
    git->worktrees = push_array_zero(arena, Git_Branch, cap);
    git->worktree_count = 0;
    Git_Branch *current = 0;
    String_Const_u8 rest = text;
    while (rest.size > 0){
        String_Const_u8 line = git_take(&rest, '\n');
        line = git_trim_end(line);
        if (line.size == 0){
            current = 0;
            continue;
        }
        if (string_match(string_prefix(line, 9), string_u8_litexpr("worktree "))){
            if (git->worktree_count >= cap){
                break;
            }
            current = &git->worktrees[git->worktree_count++];
            current->name = push_string_copy(arena, string_skip(line, 9));
            current->subject = string_u8_litexpr("");
            current->track = string_u8_litexpr("");
            current->is_head = string_match(current->name, git->root);
        }
        else if (current == 0){
            continue;
        }
        else if (string_match(string_prefix(line, 5), string_u8_litexpr("HEAD "))){
            String_Const_u8 hash = string_skip(line, 5);
            current->oid = push_string_copy(arena, string_prefix(hash, 7));
        }
        else if (string_match(string_prefix(line, 7), string_u8_litexpr("branch "))){
            String_Const_u8 ref = string_skip(line, 7);
            String_Const_u8 heads = string_u8_litexpr("refs/heads/");
            if (string_match(string_prefix(ref, heads.size), heads)){
                ref = string_skip(ref, heads.size);
            }
            current->subject = push_string_copy(arena, ref);
        }
        else if (string_match(line, string_u8_litexpr("detached"))){
            current->subject = string_u8_litexpr("(detached)");
        }
        else if (string_match(line, string_u8_litexpr("bare"))){
            current->subject = string_u8_litexpr("(bare)");
        }
        else if (string_match(string_prefix(line, 6), string_u8_litexpr("locked"))){
            current->track = string_u8_litexpr("locked");
        }
        else if (string_match(string_prefix(line, 8), string_u8_litexpr("prunable"))){
            current->track = string_u8_litexpr("missing");
        }
    }
}

// `git submodule status`: "<state><hash> <path> (<description>)", where the state is a space, "-"
// (not initialized), "+" (another commit than the one that the repository records) or "U" (a conflict).
function void
git_parse_submodules(Git_State *git, String_Const_u8 text){
    Arena *arena = &git->arena;
    i32 cap = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == '\n'){
            cap += 1;
        }
    }
    git->submodules = push_array_zero(arena, Git_Branch, cap);
    git->submodule_count = 0;
    String_Const_u8 rest = text;
    while (rest.size > 0 && git->submodule_count < cap){
        String_Const_u8 line = git_take(&rest, '\n');
        line = git_trim_end(line);
        if (line.size < 43){
            continue;
        }
        u8 state = line.str[0];
        String_Const_u8 hash = string_prefix(string_skip(line, 1), 40);
        String_Const_u8 after = string_skip(line, 42);
        String_Const_u8 path = after;
        String_Const_u8 described = {};
        u64 paren = string_find_first(after, (u8)'(');
        if (paren > 0 && paren < after.size && after.str[paren - 1] == ' '){
            path = string_prefix(after, paren - 1);
            described = string_skip(after, paren + 1);
            if (described.size > 0 && described.str[described.size - 1] == ')'){
                described.size -= 1;
            }
        }
        Git_Branch *submodule = &git->submodules[git->submodule_count++];
        submodule->name = push_string_copy(arena, path);
        submodule->oid = push_string_copy(arena, string_prefix(hash, 7));
        submodule->subject = push_string_copy(arena, described);
        submodule->track = string_u8_litexpr("");
        if (state == '-'){
            submodule->track = string_u8_litexpr("not initialized");
        }
        else if (state == '+'){
            submodule->track = string_u8_litexpr("modified");
        }
        else if (state == 'U'){
            submodule->track = string_u8_litexpr("conflict");
        }
    }
}

// `git log [--graph] --format=%x1f...`: one record per line, the fields separated by 0x1f. A graph
// puts its columns in front of the first 0x1f, and lines with no 0x1f are only the lines that join
// the columns (they are dropped).
function void
git_parse_log(Git_State *git, String_Const_u8 text){
    Arena *arena = &git->arena;
    i32 cap = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == '\n'){
            cap += 1;
        }
    }
    git->commits = push_array_zero(arena, Git_Commit, cap);
    git->commit_count = 0;
    String_Const_u8 rest = text;
    while (rest.size > 0){
        String_Const_u8 record = git_take(&rest, '\n');
        u64 first = string_find_first(record, 0x1f);
        if (first >= record.size){
            continue;
        }
        Git_Commit commit = {};
        commit.graph = push_string_copy(arena, string_prefix(record, first));
        record = string_skip(record, first + 1);
        commit.hash = push_string_copy(arena, git_take(&record, 0x1f));
        commit.short_hash = push_string_copy(arena, git_take(&record, 0x1f));
        commit.author = push_string_copy(arena, git_take(&record, 0x1f));
        commit.date = push_string_copy(arena, git_take(&record, 0x1f));
        commit.refs = push_string_copy(arena, git_take(&record, 0x1f));
        String_Const_u8 parents = git_take(&record, 0x1f);
        commit.subject = push_string_copy(arena, record);
        if (parents.size > 0){
            commit.parent_count = 1;
            for (u64 i = 0; i < parents.size; i += 1){
                if (parents.str[i] == ' '){
                    commit.parent_count += 1;
                }
            }
        }
        if (commit.hash.size == 0){
            continue;
        }
        git->commits[git->commit_count] = commit;
        git->commit_count += 1;
    }
}

// `git stash list -z --format=%gd 0x1f %ar 0x1f %s`.
function void
git_parse_stash(Git_State *git, String_Const_u8 text){
    Arena *arena = &git->arena;
    i32 cap = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == 0){
            cap += 1;
        }
    }
    git->stashes = push_array_zero(arena, Git_Stash, cap);
    git->stash_count = 0;
    String_Const_u8 rest = text;
    while (rest.size > 0){
        String_Const_u8 record = git_take(&rest, 0);
        while (record.size > 0 && record.str[0] == '\n'){
            record = string_skip(record, 1);
        }
        if (record.size == 0){
            continue;
        }
        Git_Stash stash = {};
        stash.name = push_string_copy(arena, git_take(&record, 0x1f));
        stash.date = push_string_copy(arena, git_take(&record, 0x1f));
        stash.message = push_string_copy(arena, record);
        git->stashes[git->stash_count] = stash;
        git->stash_count += 1;
    }
}

////////////////////////////////
// Refresh

function void
git_free(Git_State *git){
    if (git->arena_ready){
        linalloc_clear(&git->arena);
    }
}

function void
git_reset_lists(Git_State *git){
    git->files = 0;
    git->file_count = 0;
    git->branches = 0;
    git->branch_count = 0;
    git->commits = 0;
    git->commit_count = 0;
    git->stashes = 0;
    git->stash_count = 0;
    git->remote_branches = 0;
    git->remote_branch_count = 0;
    git->tags = 0;
    git->tag_count = 0;
    git->worktrees = 0;
    git->worktree_count = 0;
    git->submodules = 0;
    git->submodule_count = 0;
    git->remote = string_u8_litexpr("");
    git->op = GitOp_None;
    git->head = string_u8_litexpr("");
    git->head_oid = string_u8_litexpr("");
    git->upstream = string_u8_litexpr("");
    git->has_ab = false;
    git->ahead = 0;
    git->behind = 0;
    git->no_commits = false;
}

// Reads the whole state of the repository that holds `dir`. After it, is_repo says if there is
// one; the lists are rebuilt from git every time, so the panel never shows state it made up.
function void
git_refresh(Git_State *git, char *dir){
    if (!git->arena_ready){
        git->arena = make_arena_system(KB(64));
        git->arena_ready = true;
    }
    linalloc_clear(&git->arena);
    Arena *arena = &git->arena;
    git->is_repo = false;
    git->error = string_u8_litexpr("");
    git->root = string_u8_litexpr("");
    git_reset_lists(git);
    
    Git_Output output = {};
    {
        char *args[] = {(char*)"rev-parse", (char*)"--show-toplevel", 0};
        b32 ok = git_run(dir, args, GIT_READ_TIMEOUT_MS, KB(8), 0, &output);
        if (!ok){
            git->error = push_string_copy(arena, git_output_error(&output));
            git_output_free(&output);
            return;
        }
        git->root = push_string_copy(arena, git_trim_end(git_output_text(&output)));
        git_output_free(&output);
    }
    git->is_repo = true;
    char *root = (char*)git->root.str;
    
    // Status: the head, the upstream and the files.
    {
        char *args[] = {(char*)"status", (char*)"--porcelain=v2", (char*)"--branch", (char*)"-z",
                        (char*)"--untracked-files=all", 0};
        if (git_run(root, args, GIT_STATUS_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_status(git, git_output_text(&output));
        }
        else{
            git->error = push_string_copy(arena, git_output_error(&output));
        }
        git_output_free(&output);
    }
    // Branches.
    {
        char *args[] = {(char*)"for-each-ref", (char*)"--sort=-committerdate",
                        (char*)"--format=%(HEAD)%00%(refname:short)%00%(upstream:short)%00%(upstream:track)%00%(objectname:short)%00%(committerdate:relative)%00%(contents:subject)",
                        (char*)"refs/heads", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_branches(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    // Commits. A repository with no commit has none: git log fails then.
    if (!git->no_commits){
        char limit[24];
        snprintf(limit, sizeof(limit), "-n%d", (git->commit_limit > 0) ? git->commit_limit : 300);
        char *args[] = {(char*)"log", limit, git->graph ? (char*)"--graph" : (char*)"--no-color", (char*)"--no-color",
                        (char*)"--format=%x1f%H%x1f%h%x1f%an%x1f%ar%x1f%D%x1f%P%x1f%s", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_log(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    // Stashes.
    {
        char *args[] = {(char*)"stash", (char*)"list", (char*)"-z", (char*)"--format=%gd%x1f%ar%x1f%gs", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_stash(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    // Remote branches and tags.
    {
        char *args[] = {(char*)"for-each-ref", (char*)"--sort=-committerdate",
                        (char*)"--format=%(HEAD)%00%(refname:short)%00%(upstream:short)%00%(upstream:track)%00%(objectname:short)%00%(committerdate:relative)%00%(contents:subject)",
                        (char*)"refs/remotes", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_remote_branches(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    {
        char *args[] = {(char*)"for-each-ref", (char*)"--sort=-creatordate",
                        (char*)"--format=%(HEAD)%00%(refname:short)%00%00%00%(objectname:short)%00%(creatordate:relative)%00%(contents:subject)",
                        (char*)"refs/tags", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_tags(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    if (git->want_worktrees){
        char *args[] = {(char*)"worktree", (char*)"list", (char*)"--porcelain", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_worktrees(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    if (git->want_submodules){
        char *args[] = {(char*)"submodule", (char*)"status", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
            git_parse_submodules(git, git_output_text(&output));
        }
        git_output_free(&output);
    }
    // The remote that push and fetch use: the one of the upstream ("origin/main" is on "origin"),
    // else the first one that `git remote` lists.
    if (git->upstream.size > 0){
        u64 slash = string_find_first(git->upstream, '/');
        if (slash < git->upstream.size){
            git->remote = push_string_copy(arena, string_prefix(git->upstream, slash));
        }
    }
    if (git->remote.size == 0){
        char *args[] = {(char*)"remote", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, KB(64), 0, &output)){
            String_Const_u8 text = git_output_text(&output);
            git->remote = push_string_copy(arena, git_take(&text, '\n'));
        }
        git_output_free(&output);
    }
    // An unfinished merge, rebase, cherry-pick or revert.
    {
        char *args[] = {(char*)"rev-parse", (char*)"--absolute-git-dir", 0};
        if (git_run(root, args, GIT_READ_TIMEOUT_MS, KB(8), 0, &output)){
            String_Const_u8 dir = git_trim_end(git_output_text(&output));
            char path[4200];
            struct{ const char *name; i32 op; } marks[] = {
                {"rebase-merge", GitOp_Rebase},
                {"rebase-apply", GitOp_Rebase},
                {"MERGE_HEAD", GitOp_Merge},
                {"CHERRY_PICK_HEAD", GitOp_CherryPick},
                {"REVERT_HEAD", GitOp_Revert},
            };
            for (u64 i = 0; i < ArrayCount(marks); i += 1){
                snprintf(path, sizeof(path), "%.*s/%s", (int)dir.size, dir.str, marks[i].name);
                Temp_Memory temp = begin_temp(arena);
                File_Attributes attributes = system_quick_file_attributes(arena, SCu8((u8*)path, cstring_length(path)));
                end_temp(temp);
                if (attributes.last_write_time > 0){
                    git->op = marks[i].op;
                    break;
                }
            }
        }
        git_output_free(&output);
    }
}

////////////////////////////////
// Text for the main box

// Runs a read command and returns its output copied into `arena`, or the error text if it failed.
function String_Const_u8
git_text_run(Arena *arena, Git_State *git, char **args, i32 ok_code){
    Git_Output output = {};
    String_Const_u8 result = {};
    if (git_run((char*)git->root.str, args, GIT_READ_TIMEOUT_MS, GIT_DIFF_MAX_OUTPUT, ok_code, &output)){
        result = push_string_copy(arena, git_output_text(&output));
    }
    else{
        String_Const_u8 error = git_output_error(&output);
        result = push_u8_stringf(arena, "git: %.*s", string_expand(error));
    }
    git_output_free(&output);
    return(result);
}

function String_Const_u8
git_text_join(Arena *arena, String_Const_u8 a, const char *middle, String_Const_u8 b){
    return(push_u8_stringf(arena, "%.*s%s%.*s", string_expand(a), middle, string_expand(b)));
}

// The changes of a file: the work tree changes, then the staged ones. A new file is shown as
// all added.
function String_Const_u8
git_text_file(Arena *arena, Git_State *git, Git_File *file){
    String_Const_u8 path = push_string_copy(arena, file->path);
    char *path_c = (char*)path.str;
    if (file->kind == GitFile_Untracked){
        // git diff --no-index exits with 1 when the files differ.
        char *args[] = {(char*)"diff", (char*)"--no-index", (char*)"--no-ext-diff", (char*)"--no-color",
                        (char*)"--", (char*)"/dev/null", path_c, 0};
        return(git_text_run(arena, git, args, 1));
    }
    String_Const_u8 result = {};
    if (file->kind == GitFile_Conflict || file->y != '.'){
        char *args[] = {(char*)"diff", (char*)"--no-ext-diff", (char*)"--no-color", (char*)"--", path_c, 0};
        result = git_text_run(arena, git, args, 0);
    }
    if (git_file_has_staged(file)){
        char *args[] = {(char*)"diff", (char*)"--cached", (char*)"--no-ext-diff", (char*)"--no-color", (char*)"--", path_c, 0};
        String_Const_u8 staged = git_text_run(arena, git, args, 0);
        if (result.size == 0){
            result = staged;
        }
        else{
            result = git_text_join(arena, result, "\nStaged changes:\n", staged);
        }
    }
    return(result);
}

function String_Const_u8
git_text_commit(Arena *arena, Git_State *git, Git_Commit *commit){
    String_Const_u8 hash = push_string_copy(arena, commit->hash);
    char *args[] = {(char*)"show", (char*)"--stat", (char*)"--patch", (char*)"--no-ext-diff", (char*)"--no-color",
                    (char*)hash.str, (char*)"--", 0};
    return(git_text_run(arena, git, args, 0));
}

function String_Const_u8
git_text_branch(Arena *arena, Git_State *git, Git_Branch *branch){
    String_Const_u8 name = push_string_copy(arena, branch->name);
    char *args[] = {(char*)"log", (char*)"--graph", (char*)"--oneline", (char*)"--decorate", (char*)"--no-color",
                    (char*)"-n200", (char*)name.str, (char*)"--", 0};
    return(git_text_run(arena, git, args, 0));
}

function String_Const_u8
git_text_worktree(Arena *arena, Git_State */*git*/, Git_Branch *worktree){
    String_Const_u8 head = push_u8_stringf(arena, "%.*s\n%.*s  %.*s%s%.*s\n\n", string_expand(worktree->name), string_expand(worktree->subject),
                                           string_expand(worktree->oid), (worktree->track.size > 0) ? "  (" : "", string_expand(worktree->track));
    char *path = (char*)push_string_copy(arena, worktree->name).str;
    Git_Output output = {};
    String_Const_u8 status = {};
    char *args[] = {(char*)"status", (char*)"--short", (char*)"--branch", 0};
    if (git_run(path, args, GIT_READ_TIMEOUT_MS, GIT_DIFF_MAX_OUTPUT, 0, &output)){
        status = push_string_copy(arena, git_output_text(&output));
    }
    else{
        status = push_u8_stringf(arena, "git: %.*s\n", string_expand(git_output_error(&output)));
    }
    git_output_free(&output);
    return(git_text_join(arena, head, "", status));
}

function String_Const_u8
git_text_submodule(Arena *arena, Git_State *git, Git_Branch *submodule){
    if (submodule->track.size > 0 && string_match(submodule->track, string_u8_litexpr("not initialized"))){
        return(push_u8_stringf(arena, "%.*s\nNot initialized. Press u to fetch and check out its commit.\n", string_expand(submodule->name)));
    }
    String_Const_u8 head = push_u8_stringf(arena, "%.*s\n%.*s  %.*s%s%.*s\n\n", string_expand(submodule->name), string_expand(submodule->subject),
                                           string_expand(submodule->oid), (submodule->track.size > 0) ? "  (" : "", string_expand(submodule->track));
    char *path = (char*)push_u8_stringf(arena, "%.*s/%.*s", string_expand(git->root), string_expand(submodule->name)).str;
    Git_Output output = {};
    String_Const_u8 status = {};
    char *args[] = {(char*)"status", (char*)"--short", (char*)"--branch", 0};
    if (git_run(path, args, GIT_READ_TIMEOUT_MS, GIT_DIFF_MAX_OUTPUT, 0, &output)){
        status = push_string_copy(arena, git_output_text(&output));
    }
    else{
        status = push_u8_stringf(arena, "git: %.*s\n", string_expand(git_output_error(&output)));
    }
    git_output_free(&output);
    return(git_text_join(arena, head, "", status));
}

function b32
git_superproject(Git_State *git, char *out, i32 max){
    Git_Output output = {};
    char *args[] = {(char*)"rev-parse", (char*)"--show-superproject-working-tree", 0};
    b32 found = false;
    if (git_run((char*)git->root.str, args, GIT_READ_TIMEOUT_MS, KB(8), 0, &output)){
        String_Const_u8 text = git_trim_end(git_output_text(&output));
        if (text.size > 0 && text.size < (u64)max){
            block_copy(out, text.str, text.size);
            out[text.size] = 0;
            found = true;
        }
    }
    git_output_free(&output);
    return(found);
}

function String_Const_u8
git_text_stash(Arena *arena, Git_State *git, Git_Stash *stash){
    String_Const_u8 name = push_string_copy(arena, stash->name);
    char *args[] = {(char*)"stash", (char*)"show", (char*)"--patch", (char*)"--stat", (char*)"--no-ext-diff",
                    (char*)"--no-color", (char*)name.str, 0};
    return(git_text_run(arena, git, args, 0));
}

////////////////////////////////
// Changes

#define GIT_WRITE_TIMEOUT_MS 60000

function void
git_result_command(Git_Result *result, char **args){
    u64 used = 0;
    const char *head = "git";
    for (u64 i = 0; head[i] != 0 && used + 1 < sizeof(result->command); i += 1){
        result->command[used++] = head[i];
    }
    for (i32 a = 0; args[a] != 0; a += 1){
        if (used + 2 >= sizeof(result->command)){
            break;
        }
        result->command[used++] = ' ';
        for (u64 i = 0; args[a][i] != 0 && used + 1 < sizeof(result->command); i += 1){
            result->command[used++] = args[a][i];
        }
    }
    result->command[used] = 0;
}

// Runs a command that changes the repository. The message is what git wrote: output on success,
// the error text on failure.
function b32
git_write_env(Git_State *git, char **args, char **env, u8 *input, u64 input_size, Git_Result *result){
    block_zero_struct(result);
    git_result_command(result, args);
    Git_Output output = {};
    b32 ok = git_run_env((char*)git->root.str, args, env, input, input_size,
                         GIT_WRITE_TIMEOUT_MS, KB(1024), 0, &output);
    String_Const_u8 text = ok ? SCu8(output.data, output.size) : SCu8(output.err, output.err_size);
    if (!ok && text.size == 0){
        text = SCu8(output.data, output.size);
    }
    text = git_trim_end(text);
    u64 n = Min(text.size, sizeof(result->message) - 1);
    block_copy(result->message, text.str, n);
    result->message[n] = 0;
    result->ok = ok;
    git_output_free(&output);
    return(ok);
}

function b32
git_write(Git_State *git, char **args, u8 *input, u64 input_size, Git_Result *result){
    return(git_write_env(git, args, git_env_common, input, input_size, result));
}

// The paths in the lists are null terminated copies, so they can go to git as they are.
function char*
git_path_arg(Git_File *file){
    return((char*)file->path.str);
}

function b32
git_op_stage(Git_State *git, Git_File *file, Git_Result *result){
    char *args[] = {(char*)"add", (char*)"--", git_path_arg(file), 0};
    return(git_write(git, args, 0, 0, result));
}

function b32
git_op_unstage(Git_State *git, Git_File *file, Git_Result *result){
    if (git->no_commits){
        // No HEAD to restore from: take the path out of the index.
        char *args[] = {(char*)"rm", (char*)"--cached", (char*)"-q", (char*)"--", git_path_arg(file), 0};
        return(git_write(git, args, 0, 0, result));
    }
    char *args[] = {(char*)"restore", (char*)"--staged", (char*)"--", git_path_arg(file), 0};
    if (file->orig.size > 0){
        // A rename is two paths in the index.
        char *both[] = {(char*)"restore", (char*)"--staged", (char*)"--", (char*)file->orig.str, git_path_arg(file), 0};
        return(git_write(git, both, 0, 0, result));
    }
    return(git_write(git, args, 0, 0, result));
}

function b32
git_op_stage_all(Git_State *git, Git_Result *result){
    char *args[] = {(char*)"add", (char*)"-A", 0};
    return(git_write(git, args, 0, 0, result));
}

function b32
git_op_unstage_all(Git_State *git, Git_Result *result){
    if (git->no_commits){
        char *args[] = {(char*)"rm", (char*)"-r", (char*)"--cached", (char*)"-q", (char*)".", 0};
        return(git_write(git, args, 0, 0, result));
    }
    char *args[] = {(char*)"reset", (char*)"-q", 0};
    return(git_write(git, args, 0, 0, result));
}

function b32
git_op_discard(Git_State *git, Git_File *file, Git_Result *result){
    if (file->kind == GitFile_Untracked){
        char *args[] = {(char*)"clean", (char*)"-f", (char*)"-q", (char*)"--", git_path_arg(file), 0};
        return(git_write(git, args, 0, 0, result));
    }
    if (git->no_commits){
        // Nothing to go back to: the staged new file is removed.
        char *args[] = {(char*)"rm", (char*)"-f", (char*)"-q", (char*)"--", git_path_arg(file), 0};
        return(git_write(git, args, 0, 0, result));
    }
    if (file->kind == GitFile_Conflict){
        // Take the version of HEAD, as `git checkout HEAD -- path`.
        char *args[] = {(char*)"checkout", (char*)"HEAD", (char*)"--", git_path_arg(file), 0};
        return(git_write(git, args, 0, 0, result));
    }
    if (file->x == 'A' || file->x == 'C' || (file->x == 'R' && file->orig.size > 0)){
        // A file that is new in the index (or a rename target): HEAD has no such path. Remove the new
        // one, and put a renamed one back at its old path.
        char *rm[] = {(char*)"rm", (char*)"-f", (char*)"-q", (char*)"--", git_path_arg(file), 0};
        b32 ok = git_write(git, rm, 0, 0, result);
        if (ok && file->orig.size > 0){
            char *back[] = {(char*)"restore", (char*)"--source=HEAD", (char*)"--staged", (char*)"--worktree", (char*)"--", (char*)file->orig.str, 0};
            ok = git_write(git, back, 0, 0, result);
        }
        return(ok);
    }
    char *args[] = {(char*)"restore", (char*)"--source=HEAD", (char*)"--staged", (char*)"--worktree", (char*)"--", git_path_arg(file), 0};
    return(git_write(git, args, 0, 0, result));
}

function b32
git_op_ignore(Git_State *git, Git_File *file, Git_Result *result){
    block_zero_struct(result);
    snprintf(result->command, sizeof(result->command), "append %s to .gitignore", git_path_arg(file));
    if (file->kind != GitFile_Untracked){
        snprintf(result->message, sizeof(result->message), "%s is tracked. Remove it from git first.", git_path_arg(file));
        return(false);
    }
    char path[4096];
    snprintf(path, sizeof(path), "%.*s/.gitignore", (int)git->root.size, git->root.str);
    // Does the file end with a new line? If not, start with one.
    b32 needs_newline = false;
    FILE *existing = fopen(path, "rb");
    if (existing != 0){
        if (fseek(existing, -1, SEEK_END) == 0){
            int last = fgetc(existing);
            needs_newline = (last != '\n' && last != EOF);
        }
        fclose(existing);
    }
    FILE *out = fopen(path, "ab");
    if (out == 0){
        snprintf(result->message, sizeof(result->message), "cannot write .gitignore at the top of the repository");
        return(false);
    }
    // A leading slash anchors the pattern to the top of the repository. Characters that mean
    // something in a pattern are escaped.
    if (needs_newline){
        fputc('\n', out);
    }
    fputc('/', out);
    for (u64 i = 0; i < file->path.size; i += 1){
        u8 c = file->path.str[i];
        if (c == '*' || c == '?' || c == '[' || c == '\\' || c == '#' || c == '!' ||
            (c == ' ' && i + 1 == file->path.size)){
            fputc('\\', out);
        }
        fputc(c, out);
    }
    fputc('\n', out);
    fclose(out);
    result->ok = true;
    return(true);
}

function b32
git_op_commit(Git_State *git, String_Const_u8 summary, String_Const_u8 description, Git_Result *result){
    block_zero_struct(result);
    summary = git_trim_end(summary);
    description = git_trim_end(description);
    if (summary.size == 0){
        snprintf(result->command, sizeof(result->command), "git commit");
        snprintf(result->message, sizeof(result->message), "A commit needs a summary line.");
        return(false);
    }
    // The message goes in on standard input, so no character of it is special to a shell or to git.
    u64 size = summary.size + description.size + 4;
    u8 *message = (u8*)malloc(size);
    u64 used = 0;
    block_copy(message, summary.str, summary.size);
    used += summary.size;
    message[used++] = '\n';
    if (description.size > 0){
        message[used++] = '\n';
        block_copy(message + used, description.str, description.size);
        used += description.size;
        message[used++] = '\n';
    }
    char *args[] = {(char*)"commit", (char*)"-q", (char*)"-F", (char*)"-", 0};
    b32 ok = git_write(git, args, message, used, result);
    free(message);
    return(ok);
}

function b32
git_op_amend(Git_State *git, Git_Result *result){
    char *args[] = {(char*)"commit", (char*)"-q", (char*)"--amend", (char*)"--no-edit", 0};
    return(git_write(git, args, 0, 0, result));
}

// `git diff-tree -z` prints "M\0path\0" and, for a rename or copy, "R100\0old\0new\0".
function Git_File*
git_commit_files(Arena *arena, Git_State *git, Git_Commit *commit, i32 *count){
    *count = 0;
    String_Const_u8 hash = push_string_copy(arena, commit->hash);
    char *args[] = {(char*)"diff-tree", (char*)"-r", (char*)"-z", (char*)"--name-status", (char*)"--no-commit-id",
                    (char*)"--root", (char*)"-m", (char*)"-M", (char*)"--first-parent", (char*)hash.str, 0};
    Git_Output output = {};
    Git_File *files = 0;
    if (git_run((char*)git->root.str, args, GIT_READ_TIMEOUT_MS, GIT_MAX_OUTPUT, 0, &output)){
        String_Const_u8 text = git_output_text(&output);
        i32 cap = 1;
        for (u64 i = 0; i < text.size; i += 1){
            if (text.str[i] == 0){
                cap += 1;
            }
        }
        files = push_array_zero(arena, Git_File, cap);
        String_Const_u8 rest = text;
        while (rest.size > 0){
            String_Const_u8 status = git_take(&rest, 0);
            if (status.size == 0){
                continue;
            }
            Git_File file = {};
            file.x = status.str[0];
            file.y = '.';
            file.kind = GitFile_Tracked;
            String_Const_u8 first = git_take(&rest, 0);
            if (status.str[0] == 'R' || status.str[0] == 'C'){
                String_Const_u8 second = git_take(&rest, 0);
                file.orig = push_string_copy(arena, first);
                file.path = push_string_copy(arena, second);
            }
            else{
                file.path = push_string_copy(arena, first);
            }
            if (file.path.size > 0){
                files[*count] = file;
                *count += 1;
            }
        }
    }
    git_output_free(&output);
    return(files);
}

function String_Const_u8
git_text_commit_file(Arena *arena, Git_State *git, Git_Commit *commit, Git_File *file){
    String_Const_u8 hash = push_string_copy(arena, commit->hash);
    String_Const_u8 path = push_string_copy(arena, file->path);
    char *args[] = {(char*)"show", (char*)"--no-ext-diff", (char*)"--no-color", (char*)"--format=", (char*)"-m",
                    (char*)"--first-parent", (char*)hash.str, (char*)"--", (char*)path.str, 0};
    return(git_text_run(arena, git, args, 0));
}

////////////////////////////////
// Commands of the branches box

function void
git_cmd_begin(Git_Command *c){
    block_zero_struct(c);
}

function void
git_cmd_add(Git_Command *c, char *arg){
    if (c->count < (i32)ArrayCount(c->argv) - 1){
        c->argv[c->count] = arg;
        c->count += 1;
        c->argv[c->count] = 0;
    }
}

function void
git_cmd_checkout(Git_Command *c, char *ref){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"checkout");
    git_cmd_add(c, ref);
    git_cmd_add(c, (char*)"--");
}

function void
git_cmd_checkout_remote(Git_Command *c, char *remote_branch){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"checkout");
    git_cmd_add(c, (char*)"--track");
    git_cmd_add(c, remote_branch);
}

function void
git_cmd_new_branch(Git_Command *c, char *name, char *start){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"checkout");
    git_cmd_add(c, (char*)"-b");
    git_cmd_add(c, name);
    if (start != 0 && start[0] != 0){
        git_cmd_add(c, start);
    }
}

function void
git_cmd_rename_branch(Git_Command *c, char *old_name, char *new_name){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"branch");
    git_cmd_add(c, (char*)"-m");
    git_cmd_add(c, old_name);
    git_cmd_add(c, new_name);
}

function void
git_cmd_delete_branch(Git_Command *c, char *name, b32 force){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"branch");
    git_cmd_add(c, force ? (char*)"-D" : (char*)"-d");
    git_cmd_add(c, name);
}

function void
git_cmd_delete_remote_branch(Git_Command *c, char *remote, char *branch){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"push");
    git_cmd_add(c, remote);
    git_cmd_add(c, (char*)"--delete");
    git_cmd_add(c, branch);
}

function void
git_cmd_worktree_add(Git_Command *c, char *path){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"worktree");
    git_cmd_add(c, (char*)"add");
    git_cmd_add(c, path);
}

function void
git_cmd_worktree_remove(Git_Command *c, char *path, b32 force){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"worktree");
    git_cmd_add(c, (char*)"remove");
    if (force){
        git_cmd_add(c, (char*)"--force");
    }
    git_cmd_add(c, (char*)"--");
    git_cmd_add(c, path);
}

function void
git_cmd_submodule_update(Git_Command *c, char *path){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"submodule");
    git_cmd_add(c, (char*)"update");
    git_cmd_add(c, (char*)"--init");
    git_cmd_add(c, (char*)"--");
    git_cmd_add(c, path);
}

function void
git_cmd_delete_tag(Git_Command *c, char *name){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"tag");
    git_cmd_add(c, (char*)"-d");
    git_cmd_add(c, name);
}

function void
git_cmd_merge(Git_Command *c, char *name){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"merge");
    git_cmd_add(c, (char*)"--no-edit");
    git_cmd_add(c, name);
}

function void
git_cmd_rebase(Git_Command *c, char *onto){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"rebase");
    git_cmd_add(c, onto);
}

function void
git_cmd_fetch(Git_Command *c){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"fetch");
    git_cmd_add(c, (char*)"--all");
    git_cmd_add(c, (char*)"--prune");
}

function void
git_cmd_pull(Git_Command *c){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"pull");
    git_cmd_add(c, (char*)"--no-edit");
}

function void
git_cmd_push(Git_Command *c, b32 force, char *set_upstream_remote, char *branch){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"push");
    if (force){
        git_cmd_add(c, (char*)"--force-with-lease");
    }
    if (set_upstream_remote != 0 && set_upstream_remote[0] != 0){
        git_cmd_add(c, (char*)"--set-upstream");
        git_cmd_add(c, set_upstream_remote);
        git_cmd_add(c, branch);
    }
}

function b32
git_cmd_op(Git_Command *c, i32 op, i32 action){
    char *name = 0;
    switch (op){
        case GitOp_Merge: name = (char*)"merge"; break;
        case GitOp_Rebase: name = (char*)"rebase"; break;
        case GitOp_CherryPick: name = (char*)"cherry-pick"; break;
        case GitOp_Revert: name = (char*)"revert"; break;
    }
    if (name == 0){
        return(false);
    }
    char *flag = (action == 0) ? (char*)"--continue" : (action == 1) ? (char*)"--abort" : (char*)"--skip";
    if (action == 2 && (op == GitOp_Merge || op == GitOp_Revert)){
        return(false); // no skip for these
    }
    git_cmd_begin(c);
    git_cmd_add(c, name);
    git_cmd_add(c, flag);
    return(true);
}

function b32
git_run_command(Git_State *git, Git_Command *c, Git_Result *result){
    return(git_write(git, c->argv, 0, 0, result));
}

// The result of a finished run, in the form of git_write.
function void
git_result_from_run(Git_Result *result, Run_Job *run){
    b32 ok = (run->status == RUN_OK && run->exit_code == 0);
    String_Const_u8 text = ok ? SCu8(run->out, run->out_size) : SCu8(run->err, run->err_size);
    if (!ok && text.size == 0){
        text = SCu8(run->out, run->out_size);
    }
    if (run->status == RUN_TIMEOUT){
        text = string_u8_litexpr("git took too long");
    }
    else if (run->status == RUN_CANNOT_START){
        text = string_u8_litexpr("cannot run git");
    }
    text = git_trim_end(text);
    u64 n = Min(text.size, sizeof(result->message) - 1);
    block_copy(result->message, text.str, n);
    result->message[n] = 0;
    result->ok = ok;
}

function b32
git_job_start(Git_Job *job, Git_State *git, Git_Command *c){
    block_zero_struct(job);
    git_result_command(&job->result, c->argv);
    job->argv[0] = strdup("git");
    for (i32 i = 0; i < c->count; i += 1){
        job->argv[i + 1] = strdup(c->argv[i]);
    }
    job->cwd = strdup((char*)git->root.str);
    job->run.cwd = job->cwd;
    job->run.argv = job->argv;
    job->run.env = git_env_common;
    job->run.out_max = KB(1024);
    job->run.timeout_ms = GIT_NETWORK_TIMEOUT_MS;
    job->active = system_run_start(&job->run);
    if (!job->active){
        for (i32 i = 0; job->argv[i] != 0; i += 1){
            free(job->argv[i]);
        }
        free(job->cwd);
    }
    return(job->active);
}

// True when the command has ended: *result has what git_write would give. Call it each frame.
function b32
git_job_poll(Git_Job *job, Git_Result *result){
    if (!job->active || !system_run_done(&job->run)){
        return(false);
    }
    *result = job->result;
    git_result_from_run(result, &job->run);
    system_run_free(&job->run);
    for (i32 i = 0; job->argv[i] != 0; i += 1){
        free(job->argv[i]);
    }
    free(job->cwd);
    job->active = false;
    return(true);
}

////////////////////////////////
// History

function void
git_cmd_reset(Git_Command *c, i32 mode, char *ref){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"reset");
    git_cmd_add(c, (mode == GitReset_Soft) ? (char*)"--soft" : (mode == GitReset_Hard) ? (char*)"--hard" : (char*)"--mixed");
    git_cmd_add(c, ref);
}

function void
git_cmd_revert(Git_Command *c, char *hash, b32 is_merge){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"revert");
    git_cmd_add(c, (char*)"--no-edit");
    if (is_merge){
        git_cmd_add(c, (char*)"-m");
        git_cmd_add(c, (char*)"1");
    }
    git_cmd_add(c, hash);
}

function void
git_cmd_cherry_pick(Git_Command *c, char **hashes, i32 count){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"cherry-pick");
    for (i32 i = 0; i < count; i += 1){
        git_cmd_add(c, hashes[i]);
    }
}

function void
git_cmd_fixup_commit(Git_Command *c, char *hash){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"commit");
    git_cmd_add(c, (char*)"-q");
    git_cmd_add(c, (char*)"--fixup");
    git_cmd_add(c, hash);
}

function void
git_cmd_stash_push(Git_Command *c, char *message){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"stash");
    git_cmd_add(c, (char*)"push");
    git_cmd_add(c, (char*)"--include-untracked");
    if (message != 0 && message[0] != 0){
        git_cmd_add(c, (char*)"-m");
        git_cmd_add(c, message);
    }
}

function void
git_cmd_stash_apply(Git_Command *c, char *name, b32 drop){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"stash");
    git_cmd_add(c, drop ? (char*)"pop" : (char*)"apply");
    git_cmd_add(c, name);
}

function void
git_cmd_stash_drop(Git_Command *c, char *name){
    git_cmd_begin(c);
    git_cmd_add(c, (char*)"stash");
    git_cmd_add(c, (char*)"drop");
    git_cmd_add(c, name);
}

function b32
git_undo_command(Git_State *git, Git_Command *c, char *what, i32 what_max, char *from_branch, i32 from_max){
    char *args[] = {(char*)"reflog", (char*)"-n", (char*)"1", (char*)"--format=%gs", 0};
    Git_Output output = {};
    b32 ok = git_run((char*)git->root.str, args, GIT_READ_TIMEOUT_MS, KB(8), 0, &output);
    String_Const_u8 text = ok ? git_trim_end(git_output_text(&output)) : SCu8();
    if (!ok || text.size == 0){
        git_output_free(&output);
        return(false);
    }
    i32 n = (i32)Min(text.size, (u64)(what_max - 1));
    block_copy(what, text.str, n);
    what[n] = 0;
    git_output_free(&output);
    git_cmd_begin(c);
    const char *prefix = "checkout: moving from ";
    u64 prefix_length = cstring_length((char*)prefix);
    if (strncmp(what, prefix, prefix_length) == 0){
        // "checkout: moving from main to topic": back to main.
        char *from = what + prefix_length;
        char *space = strstr(from, " to ");
        i32 length = (space != 0) ? (i32)(space - from) : (i32)cstring_length(from);
        length = Min(length, from_max - 1);
        memcpy(from_branch, from, (size_t)length);
        from_branch[length] = 0;
        git_cmd_add(c, (char*)"checkout");
        git_cmd_add(c, from_branch);
        git_cmd_add(c, (char*)"--");
    }
    else{
        // A commit goes back to staged changes. Other moves of the branch go back with --keep, which stops
        // instead of losing changes.
        git_cmd_add(c, (char*)"reset");
        git_cmd_add(c, (strncmp(what, "commit", 6) == 0) ? (char*)"--soft" : (char*)"--keep");
        git_cmd_add(c, (char*)"HEAD@{1}");
        from_branch[0] = 0;
    }
    return(true);
}

function String_Const_u8
git_commit_message(Arena *arena, Git_State *git, Git_Commit *commit){
    char hash[64];
    i32 n = (i32)Min(commit->hash.size, (u64)sizeof(hash) - 1);
    block_copy(hash, commit->hash.str, n);
    hash[n] = 0;
    char *args[] = {(char*)"log", (char*)"-n", (char*)"1", (char*)"--format=%B", hash, 0};
    Git_Output output = {};
    String_Const_u8 result = {};
    if (git_run((char*)git->root.str, args, GIT_READ_TIMEOUT_MS, KB(64), 0, &output)){
        result = push_string_copy(arena, git_trim_end(git_output_text(&output)));
    }
    git_output_free(&output);
    return(result);
}

// The rebase todo is edited by a command that git runs with the path of the todo file: sed for
// one line, awk for a swap. "pick" and the first seven characters of the hash find the line.
function b32
git_history_edit(Git_State *git, Git_Commit *commit, i32 action, char *message, Git_Result *result){
    block_zero_struct(result);
    if (commit->hash.size < 40){
        snprintf(result->message, sizeof(result->message), "no commit");
        return(false);
    }
    char short_hash[8];
    block_copy(short_hash, commit->hash.str, 7);
    short_hash[7] = 0;
    char hash[48];
    block_copy(hash, commit->hash.str, 40);
    hash[40] = 0;

    char sequence_editor[1024];
    char *name = 0;
    switch (action){
        case GitEdit_Drop: name = (char*)"drop"; break;
        case GitEdit_Squash: name = (char*)"squash"; break;
        case GitEdit_Fixup: name = (char*)"fixup"; break;
        case GitEdit_Edit: name = (char*)"edit"; break;
        case GitEdit_Reword: name = (char*)"reword"; break;
    }
    if (name != 0){
        snprintf(sequence_editor, sizeof(sequence_editor), "GIT_SEQUENCE_EDITOR=sed -i -e 's/^pick %s/%s %s/'", short_hash, name, short_hash);
    }
    else{
        // Swap the line with the one after it (newer: the todo is oldest first) or before it.
        if (action == GitEdit_MoveNewer){
            snprintf(sequence_editor, sizeof(sequence_editor),
                     "GIT_SEQUENCE_EDITOR=sed -i -e '/^pick %s/{N;s/^\\(pick [^\\n]*\\)\\n\\(pick [^\\n]*\\)$/\\2\\n\\1/}'", short_hash);
        }
        else{
            snprintf(sequence_editor, sizeof(sequence_editor),
                     "GIT_SEQUENCE_EDITOR=sed -i -e '$!N;s/^\\(pick [^\\n]*\\)\\n\\(pick %s[^\\n]*\\)$/\\2\\n\\1/;P;D'", short_hash);
        }
    }
    char message_env[2*GIT_PROMPT_MAX + 64];
    char editor[] = "GIT_EDITOR=true";
    char reword_editor[] = "GIT_EDITOR=sh -c 'printf \"%s\\n\" \"$GIT_PANEL_MESSAGE\" > \"$1\"' sh";
    char *env[16];
    i32 env_count = 0;
    for (i32 i = 0; git_env_common[i] != 0; i += 1){
        env[env_count++] = git_env_common[i];
    }
    env[env_count++] = sequence_editor;
    env[env_count++] = editor;
    if (action == GitEdit_Reword){
        snprintf(message_env, sizeof(message_env), "GIT_PANEL_MESSAGE=%s", (message != 0) ? message : "");
        env[env_count++] = reword_editor;
        env[env_count++] = message_env;
    }
    env[env_count] = 0;

    // Everything from the commit's parent, or for a squash, a fixup and a move to an older place,
    // from the parent's parent: the todo needs the older commit as a line. No such commit: --root.
    b32 needs_older = (action == GitEdit_Squash || action == GitEdit_Fixup || action == GitEdit_MoveOlder);
    if (needs_older && commit->parent_count == 0){
        snprintf(result->message, sizeof(result->message), "There is no older commit");
        char *shown[] = {(char*)"rebase", (char*)"-i", 0};
        git_result_command(result, shown);
        return(false);
    }
    char base[64];
    b32 from_root = (commit->parent_count == 0);
    if (!from_root){
        snprintf(base, sizeof(base), needs_older ? "%s^^" : "%s^", hash);
        if (needs_older){
            char check[64];
            snprintf(check, sizeof(check), "%s^^", hash);
            char *probe[] = {(char*)"rev-parse", (char*)"--verify", (char*)"-q", check, 0};
            Git_Output output = {};
            from_root = !git_run((char*)git->root.str, probe, GIT_READ_TIMEOUT_MS, KB(8), 0, &output);
            git_output_free(&output);
        }
    }
    char *args[] = {(char*)"rebase", (char*)"-i", (char*)"--autostash", (char*)"--no-autosquash",
                    from_root ? (char*)"--root" : base, 0};
    return(git_write_env(git, args, env, 0, 0, result));
}

////////////////////////////////
// Staging by hunk and by line

function void
git_diff_free(Git_Diff *diff){
    if (diff->ready){
        linalloc_clear(&diff->arena);
    }
    block_zero_struct(diff);
}

function b32
git_diff_load(Git_State *git, Git_File *file, b32 staged, Git_Diff *diff){
    git_diff_free(diff);
    diff->arena = make_arena_system(KB(64));
    diff->ready = true;
    diff->staged = staged;
    String_Const_u8 path = push_string_copy(&diff->arena, file->path);
    char *args_cached[] = {(char*)"diff", (char*)"--cached", (char*)"-U3", (char*)"--no-renames", (char*)"--no-ext-diff",
                           (char*)"--no-color", (char*)"--", (char*)path.str, 0};
    char *args_tree[] = {(char*)"diff", (char*)"-U3", (char*)"--no-renames", (char*)"--no-ext-diff",
                         (char*)"--no-color", (char*)"--", (char*)path.str, 0};
    Git_Output output = {};
    b32 ok = git_run((char*)git->root.str, staged ? args_cached : args_tree, GIT_READ_TIMEOUT_MS, GIT_DIFF_MAX_OUTPUT, 0, &output);
    if (ok){
        String_Const_u8 text = push_string_copy(&diff->arena, git_output_text(&output));
        i32 count = 0;
        for (u64 i = 0; i < text.size; i += 1){
            if (text.str[i] == '\n'){
                count += 1;
            }
        }
        if (text.size > 0 && text.str[text.size - 1] != '\n'){
            count += 1;
        }
        diff->lines = push_array(&diff->arena, String_Const_u8, count + 1);
        diff->hunks = push_array(&diff->arena, Git_Hunk, count + 1);
        u64 at = 0;
        i32 n = 0;
        while (at < text.size && n < count){
            u64 end = at;
            while (end < text.size && text.str[end] != '\n'){
                end += 1;
            }
            diff->lines[n] = SCu8(text.str + at, end - at);
            n += 1;
            at = end + 1;
        }
        diff->line_count = n;
        diff->header_count = n;
        for (i32 i = 0; i < n; i += 1){
            if (git_starts_with(diff->lines[i], "@@ ")){
                if (diff->hunk_count == 0){
                    diff->header_count = i;
                }
                else{
                    Git_Hunk *prev = &diff->hunks[diff->hunk_count - 1];
                    prev->count = i - prev->first;
                }
                diff->hunks[diff->hunk_count].first = i;
                diff->hunks[diff->hunk_count].count = n - i;
                diff->hunk_count += 1;
            }
        }
    }
    git_output_free(&output);
    return(ok);
}

function i32
git_diff_hunk_of(Git_Diff *diff, i32 line){
    for (i32 h = 0; h < diff->hunk_count; h += 1){
        if (line >= diff->hunks[h].first && line < diff->hunks[h].first + diff->hunks[h].count){
            return(h);
        }
    }
    return(-1);
}

function b32
git_diff_is_change(Git_Diff *diff, i32 line){
    if (line < 0 || line >= diff->line_count || git_diff_hunk_of(diff, line) < 0){
        return(false);
    }
    String_Const_u8 text = diff->lines[line];
    return(text.size > 0 && (text.str[0] == '+' || text.str[0] == '-'));
}

function b32
git_diff_apply(Git_State *git, Git_Diff *diff, b32 *selected, Git_Result *result){
    u64 total = 16;
    for (i32 i = 0; i < diff->line_count; i += 1){
        total += diff->lines[i].size + 2;
    }
    char *patch = (char*)malloc(total);
    u64 n = 0;
    #define GIT_PATCH_LINE(prefix, text) do{ \
        if ((prefix) != 0){ patch[n++] = (prefix); } \
        block_copy(patch + n, (text).str, (text).size); n += (text).size; patch[n++] = '\n'; \
    } while(0)
    for (i32 i = 0; i < diff->header_count; i += 1){
        GIT_PATCH_LINE(0, diff->lines[i]);
    }
    i32 used = 0;
    for (i32 h = 0; h < diff->hunk_count; h += 1){
        Git_Hunk *hunk = &diff->hunks[h];
        b32 any = false;
        for (i32 i = hunk->first + 1; i < hunk->first + hunk->count; i += 1){
            if (selected[i] && git_diff_is_change(diff, i)){
                any = true;
                break;
            }
        }
        if (!any){
            continue;
        }
        used += 1;
        GIT_PATCH_LINE(0, diff->lines[hunk->first]);
        b32 last_kept = false;
        for (i32 i = hunk->first + 1; i < hunk->first + hunk->count; i += 1){
            String_Const_u8 line = diff->lines[i];
            u8 c = (line.size > 0) ? line.str[0] : ' ';
            String_Const_u8 rest = (line.size > 0) ? string_skip(line, 1) : line;
            if (c == '+' || c == '-'){
                if (selected[i]){
                    GIT_PATCH_LINE(0, line);
                    last_kept = true;
                }
                else if ((c == '-') != (diff->staged != 0)){
                    // Not chosen, and it is in the old side (a removed line when staging, an added line when
                    // unstaging): it stays, as context.
                    GIT_PATCH_LINE(' ', rest);
                    last_kept = true;
                }
                else{
                    last_kept = false;
                }
            }
            else if (c == '\\'){
                if (last_kept){
                    GIT_PATCH_LINE(0, line);
                }
            }
            else{
                GIT_PATCH_LINE(' ', rest);
                last_kept = true;
            }
        }
    }
    #undef GIT_PATCH_LINE
    b32 ok = false;
    if (used == 0){
        block_zero_struct(result);
        snprintf(result->message, sizeof(result->message), "No changed line is selected");
        snprintf(result->command, sizeof(result->command), "git apply --cached");
    }
    else{
        char *args_forward[] = {(char*)"apply", (char*)"--cached", (char*)"--recount", 0};
        char *args_reverse[] = {(char*)"apply", (char*)"--cached", (char*)"--recount", (char*)"--reverse", 0};
        ok = git_write(git, diff->staged ? args_reverse : args_forward, (u8*)patch, n, result);
    }
    free(patch);
    return(ok);
}
