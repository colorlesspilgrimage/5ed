> **Point-in-time audit (Blood tree).** Base: `master` @ `353af58`. Findings are routed to the fix streams in [the audit pass plan](../plans/audit-pass-plan.md).

# Idiomatic-Blood audit of the 5ed workspace

Read-only audit of `blood/pkg/*` (non-test sources, 36,381 lines across 11 packages)
against Blood 0.0.30's own guidance (`share/guide/{style,naming,language,ownership,
bytes,traps,effects,concurrency,ffi,testing}.md`, `share/skill/SKILL.md`,
`share/skill/std.sig`, `blood guide list`, `blood guide std`, `blood show --docs`).

Repo: master @ 353af58. Every `path:line` below was read from that tree; every std
signature quoted was confirmed in `std.sig` / `blood show --docs` (not guessed).

The port is largely clean of Rust *syntax* (no `let mut`, no `.unwrap()`, no
`unwrap_or`, no `fn f(mut x) -> X` value-returning mutators, no `std.os.exit`).
What survives is Rust *shape*: match trees where Blood has `is`/`else`/`??`,
hand-rolled std, and long capability lists.

## Findings (ordered by code affected: sites x lines)

### IDM-01 — High — Two-arm `match` on `Option` everywhere (247 sites, 1,863 lines)

Files: `fiveed.app/keys.blood:1159,3344`, `fiveed.app/git_panel.blood:2127,2372,2393,2414`,
`fiveed.app/agent_panel.blood:138,152,241,298,730,782,825,839,859,880`,
`fiveed.app/app.blood:907,975,1085,1185`, `fiveed.app/session.blood:662,733`,
`fiveed.app/build_panel.blood:281,305`, `fiveed.app/jobs.blood:1493,1565`,
`fiveed.app/jumps.blood:449,655,664,1173`, `fiveed.app/editor.blood:459`,
`fiveed.app/draw.blood:375`, `fiveed.app/gfx.blood:246`, `fiveed.git/history.blood:381,521,529,540`,
`fiveed.config/bindings.blood:156,173,210`, `fiveed.config/parse.blood:257`,
`fiveed.core/buffer.blood:758,814`, `fiveed.core/file.blood:234,253`,
`fiveed.project/diagnostics.blood:277,289` … (247 total; per package: app 128, git 65,
core 16, project 16, config 10, syntax 6, agentterm 5, gfx 1). All verified by scan.

Evidence (`fiveed.config/bindings.blood:173-179`, inside the bindings parser loop):

```blood
            let key = match fields[1].1.string() {
                .Some(k) => k,
                .None => {
                    errors.push("${name}: missing key")
                    continue
                }
            }
```

Evidence (`fiveed.app/agent_panel.blood:138-147`, the empty-arm form — 143 sites):

```blood
    match s.configured.get_view(i) {
        .Some(a) => {
            if a.name == name {
                return Option.Some(i)
            }
        }
        .None => (),
    }
```

Evidence (`fiveed.config/bindings.blood:210-213`, the `??` form):

```blood
            let chords = match key_map.lookup_str(key) {
                .Some(v) => v,
                .None => Vec.new(),
            }
```

Idiom:

```blood
            let .Some(key) = fields[1].1.string() else {
                errors.push("${name}: missing key")
                continue
            }
            ...
            if s.configured.get_view(i) is .Some(a) {
                if a.name == name { return Option.Some(i) }
            }
            ...
            let chords = key_map.lookup_str(key) ?? Vec.new()
```

Why: `blood guide language` — "`if x is .Some(v)`, `k is .A | .B`,
`let .Some(v) = x else { return }`"; `blood guide style` — "Name every variant in a
match; for one case write `if x is .Some(v) { use(v) }`"; `blood guide naming` —
"`m.get(k) ?? fallback` defaults a miss". `SKILL.md` "Write this / Not" table:
`if x is .Some(v)`, `let .Some(v) = x else { return }` and `f() ?? v` instead of
`match`. The codebase uses `if … is .Some(` 45 times and `??` 18 times, so the
forms are known — but `let .Some(` occurs **zero** times in the whole tree while
100 sites are `let x = match o { .Some(v) => v, .None => return … }`, 154 are
`.None => return …`, and 143 are `.None => ()`.

LOC impact: ~1,863 lines involved; ~900 removed (≈4 lines per site).

Risk: none behaviourally — same control flow, same early exits. Covering tests are
broad: `fiveed.config/tests/bindings_test.blood`, `fiveed.app/tests/keys_test.blood`,
`git_panel_test.blood`, `agent_panel_test.blood`, `fiveed.git/tests/*_test.blood`.
The one subtlety is `let .Some(v) = … else { … }` on an owned `Option<str>`:
it borrows a local unless `move` is used (`blood guide ownership`), so bind from
the call directly (`let .Some(key) = x.string() else …`) rather than from a stored
local you also need later.

### IDM-02 — High — UTF-8 decode/validation hand-rolled five times

Files: `fiveed.core/text.blood:18` (`char_len`, 60 lines),
`fiveed.syntax/indent.blood:152` (`utf8_valid`, 40 lines) and `:195` (`next_char`),
`fiveed.config/parse.blood:323` (`char_at`) + `:379` (`utf8_len`),
`fiveed.project/diagnostics.blood:45` (`char_at`) + `:32` (`utf8_len`),
`fiveed.project/reprint.blood:14` (`utf8_len`) — all verified.
(`fiveed.core/buffer.blood:758` `Buffer.valid_utf8_seq` is the one justified copy:
its bytes live either side of a gap, so it cannot pass a contiguous `[u8]`.)

Evidence (`fiveed.project/reprint.blood:14-23`; identical text in
`fiveed.config/parse.blood:379-388` and `fiveed.project/diagnostics.blood:32-41`):

```blood
priv fn utf8_len(b: u8) -> u64 {
    if b < 128u8 {
        1u64
    } else if b < 224u8 {
        2u64
    } else if b < 240u8 {
        3u64
    } else {
        4u64
    }
}
```

Evidence (`fiveed.core/text.blood:18-32`, the validating copy):

```blood
pub fn char_len(data: [u8], pos: u64) -> u64 {
    if pos >= data.len() {
        return 1
    }
    let b0 = data[pos]
    if b0 < 128 {
        return 1
    }
    if b0 >= 194 && b0 <= 223 {
        if pos + 2 <= data.len() && is_cont(data[pos + 1]) {
            return 2
        }
        return 1
    }
```

Idiom:

```blood
// core.text: one call, same "invalid -> 1 byte" rule
pub fn char_len(data: [u8], pos: u64) -> u64 {
    if pos >= data.len() { return 1 }
    std.bytes.utf8_step(data, pos) ?? 1
}

// parse.blood / diagnostics.blood: decode a str in place
let d = std.text.decode_char(s, pos)          // Decoded { c: Char, len: u64 }
(d.c.to_u32(), d.len)

// indent.blood
priv fn utf8_valid(bytes: [u8], at: u64, width: u64) -> bool {
    at + width <= bytes.len() && std.bytes.is_valid_utf8_range(bytes, at, at + width)
}
```

Why: `std.bytes.utf8_step(bytes, i) -> u64 fails { std.Malformed }` — "Validates one
UTF-8 scalar starting at `bytes[i]` … returns its byte width (1..=4), refusing a
surrogate, an overlong form, a value past U+10FFFF and a cut-off sequence. The one
UTF-8 validator every decoder shares"; `std.bytes.is_valid_utf8_range(bytes, from,
to) -> bool`; `std.text.decode_char(s, at) -> std.text.Decoded { c, len }`;
`std.bytes.decode_utf8_at(bytes, i)`. `blood guide bytes` §"Bytes and UTF-8" names
`validate_utf8` as the shared validator; `blood guide naming` — do not re-spell a
std word.

LOC impact: ~250 lines involved; ~200 removed (the three `utf8_len` copies and the
two `char_at` copies disappear entirely).

Risk: low but non-zero. `char_len` is permissive (invalid → 1) and `?? 1` keeps
that; `utf8_step` **requires `i` in bounds**, so keep the `pos >= len` guard. In
`indent.blood`, `next_char` uses `first >= 194 && <= 223` while `char_len` uses
`>= 194 && <= 223` too — `is_valid_utf8_range` is stricter than the current
`utf8_valid` for lone continuation bytes, so run `fiveed.core/tests/text_test.blood`,
`fiveed.syntax` indent tests, `fiveed.project/tests/{diagnostics,reprint}_test.blood`.
`std.text.decode_char` **requires** `at` on a char boundary (`requires` traps) —
`Parser.space_len` only calls `char_at` on a byte `>= 128`, so add
`if !p.src.is_char_boundary(p.pos) { return 0u64 }` or use
`std.text.decode_char_bounded(s, at, limit)`.

### IDM-03 — Medium — Hand-rolled byte/substring scans duplicated across 9 files

Files (all verified, all pure std replacements):
`fiveed.git/process.blood:1099` `find_byte` (also `fiveed.git/refs.blood:1217` — two
copies), `:1088` `find_nul`, `:1110` `last_dot`, `:1077` `contains_str`, `:1065`
`find_entry`; `fiveed.git/refs.blood:1228` `matches_at`, `:1245` `last_sub_index`;
`fiveed.git/ops.blood:202` `last_slash`; `fiveed.project/diagnostics.blood:141`
`find_last_byte`, `:154` `find_pair`, `:219` `find_first_byte`;
`fiveed.project/project.blood:169` `find_segment`; `fiveed.app/jumps.blood:780`
`same_bytes`, `:1191` `last_dot`; `fiveed.core/buffer.blood:1166` `same_offsets`;
`fiveed.app/draw.blood:371` `status_title` (reverse `/` scan).

Evidence (`fiveed.project/diagnostics.blood:141-152` and `:219-228`):

```blood
priv fn find_last_byte(s: str, needle: u8) -> Option<u64> {
    let found: Option<u64> = Option.None
    let i: u64 = 0u64
    while i < s.len() {
        if s.byte(i) == needle {
            found = Option.Some(i)
        }
        i += 1u64
    }
    found
}

priv fn find_first_byte(s: str, needle: u8) -> Option<u64> {
    let i: u64 = 0u64
    while i < s.len() {
        if s.byte(i) == needle {
            return Option.Some(i)
        }
        i += 1u64
    }
    Option.None
}
```

Evidence (`fiveed.git/process.blood:1088-1097`, `:1099-1109`):

```blood
priv fn find_nul(data: [u8], from: u64) -> u64 {
    let i: u64 = from
    while i < data.len() {
        if data[i] == 0u8 {
            return i
        }
        i = i + 1u64
    }
    data.len()
}
```

Idiom:

```blood
let at = std.bytes.rfind_byte(s, needle)            // was find_last_byte / last_dot / last_slash
let at = std.bytes.find_byte_opt(s, needle)          // was find_first_byte / find_byte
let end = std.bytes.find_byte(data, from, data.len(), 0u8)   // was find_nul (returns to == len)
let ok = std.bytes.eq(a, b)                          // was same_bytes
let same = std.slice.eq(a, b)                        // was same_offsets
let ok = std.slice.any(items, { it => it == needle })        // was contains_str
let ix = entries.find_index { e => e.starts_with(key) && e.len() > key.len() && e.byte(key.len()) == 61u8 }
let pos = std.bytes.find(name, start, end, seg)      // was find_segment; pos == end means absent
```

Why: `std.bytes.find_byte(buf, from, to, needle) -> u64` (returns `to` when absent),
`std.bytes.find_byte_opt(haystack, needle) -> Option<u64>`,
`std.bytes.rfind_byte(d, c) -> Option<u64>`, `std.bytes.rfind(d, needle)`,
`std.bytes.find(buf, from, to, needle) -> u64`, `std.bytes.eq(a, b)`,
`std.slice.eq(a, b)`, `std.slice.any(s, pred) -> bool`,
`std.slice.find_index(s, pred) -> Option<u64>`, `std.text.find_sub_in(s, from, to,
needle) -> Option<u64>`, `std.text.matches_at(s, at, needle) -> bool`,
`std.text.rfind(s, needle) fails { NotFound }` (use `let at: Option<u64> = try
std.text.rfind(s, needle)`). `blood guide bytes` §"Scan and compare" names
`find_byte`/`find` explicitly. Note the tree already calls `std.text.find_sub_in`
10 times and `std.bytes.find_byte` elsewhere — the helpers are leftovers.

LOC impact: ~200 lines involved; ~170 removed (16 helpers → 0).

Risk: low. `find_nul` and `find_byte` on `[u8]` are exact; `last_dot` in
`jumps.blood:1191` treats a leading `.` as `None` — keep that test on the result.
`std.bytes.find_byte` **requires** `from <= to <= buf.len()` (`requires` traps), so
pass `data.len()` rather than an unchecked bound. Tests:
`fiveed.git/tests/{process,refs,ops,repo}_test.blood`,
`fiveed.project/tests/{diagnostics,project}_test.blood`,
`fiveed.app/tests/{jumps,app}_test.blood`, `fiveed.core/tests/buffer_test.blood`.

### IDM-04 — Medium — Hand-rolled KMP search in `Buffer.find` (~200 lines)

Files: `fiveed.core/buffer.blood:874` `reverse_bytes`, `:884` `prefix_table`,
`:928` `Buffer.find_with`, `:1000` `find_match` — verified (874–1076 contiguous).

Evidence (`fiveed.core/buffer.blood:1030-1047`, inside `find_match`):

```blood
        let i: u64 = 0
        while i < hay_part.len() {
            if k == 0 {
                let pos = std.bytes.find_byte(hay_part, i, hay_part.len(), pattern[0])
                if pos >= hay_part.len() {
                    break
                }
                i = pos
            }
            let byte = hay_part[i]
            while k > 0 && byte != pattern[k] {
                k = table[k - 1].to_u64()
            }
            if byte == pattern[k] {
                k += 1
            }
```

Idiom:

```blood
priv fn Buffer.find_with(b: Buffer, pattern: [u8], from: u64, reverse: bool) -> Option<u64> {
    let lo = b.gap_start
    let left = b.storage.view_range(0, lo)
    let right = b.storage.view_range(b.gap_end, b.storage.len())
    let at = std.bytes.find(left, from, lo, pattern)     // or std.bytes.rfind(left, pattern)
    if at < lo { return Option.Some(at) }
    // second side (from == 0, overlap already covered by starting at 0)
    let hit = std.bytes.find(right, 0, right.len(), pattern)
    if hit < right.len() { Option.Some(lo + hit) } else { Option.None }
}
```

Why: `std.bytes.find(buf, from, to, needle) -> u64` and `std.bytes.rfind(d, needle)
-> Option<u64>` are the std SIMD search (`std.bytes.mask64*` probes in the same
file). `blood guide style` §"Tuned kernels" allows keeping a scalar kernel **only**
with the three-line `Kernel:`/`Reference:`/`Test:` banner — `buffer.blood` has none
(see IDM-11), and the forward path already delegates its inner loop to
`std.bytes.find_byte`.

LOC impact: ~200 lines involved; ~170 removed (the table, the reverse helper and the
two-direction state machine go).

Risk: medium. The reverse path must still return "last match starting before
`from`" and the two-sides-of-the-gap overlap must keep the current
`hi2 = min(hi, len - q + 1)` clamping. Tests: `fiveed.core/tests/buffer_test.blood`
(search forward/reverse, `MAX_QUERY_BYTES` refusal) and the app's search tests
(`fiveed.app/tests/keys_test.blood`). If the KMP is kept for a measured reason,
add the `Kernel:` banner instead.

### IDM-05 — Medium — Hand-rolled decimal/hex parsing where `std.num` / `std.enc` exist

Files: `fiveed.project/diagnostics.blood:232` `parse_usize` (24 lines),
`fiveed.config/parse.blood:405` `parse_number` (40 lines), `:392` `hex_digit`,
`fiveed.project/diagnostics.blood:126` `all_digits`, `:28` `is_ascii_digit`.

Evidence (`fiveed.project/diagnostics.blood:232-256`):

```blood
priv fn parse_usize(s: str) -> Option<u64> {
    if s.len() == 0u64 {
        return Option.None
    }
    let i: u64 = 0u64
    if s.byte(0u64) == 43u8 {
        if s.len() == 1u64 {
            return Option.None
        }
        i = 1u64
    }
    let acc: u64 = 0u64
    while i < s.len() {
        let b = s.byte(i)
        if !is_ascii_digit(b) {
            return Option.None
        }
        let d: u64 = (b - 48u8).to_u64()
        if acc > (18_446_744_073_709_551_615u64 - d) / 10u64 {
            return Option.None
        }
```

Idiom:

```blood
priv fn parse_usize(s: str) -> Option<u64> {
    let n: Option<u64> = try std.num.parse_u64(s)
    n
}

priv fn parse_number(word: str) -> Option<u32> {
    if word.starts_with("0x") || word.starts_with("0X") {
        let n: Option<u64> = try std.num.parse_u64_radix(word[2..], 16u8)
        if n > 4_294_967_295u64 { Option.None } else { Option.Some(n.to_u32()) }
    } else {
        let n: Option<u32> = try std.num.parse_u32(word)
        n
    }
}

// hex_digit(b) -> Option<u32>  is  std.enc.hex_nibble(b).map { d => d.to_u32() }
// all_digits(s)  is  s.len() > 0u64 && std.text.skip_bytes(s, 0u64, std.text.is_ascii_digit) == s.len()
```

Why: `std.num.parse_u64(s) -> u64 fails { std.Malformed, std.Overflow }` — "`s` in
decimal, with an optional leading `+`" (exactly the documented contract of
`parse_usize`); `std.num.parse_u64_radix(s, radix)`,
`std.num.parse_u32(s)`, `std.enc.hex_nibble(b) -> std.Option<u8>`,
`std.text.is_ascii_digit`, `std.text.skip_bytes(s, from, pred) -> u64`.
`blood guide effects` — "`try f()` with expected `Option<T>` … maps 1+ concrete
errors to `.None`".

LOC impact: ~90 lines involved; ~75 removed.

Risk: low. `parse_number` currently rejects `0x` with no digits and >u32 — keep the
`> 4_294_967_295` check (`parse_u64_radix` only bounds u64) and check whether
`parse_u64_radix` accepts a `0x` prefix before stripping it (strip explicitly as
above). `std.num.parse_u32` rejects a leading `+`? — its sibling `parse_u64`
accepts one, `parse_usize` only feeds location digits. Tests:
`fiveed.config/tests/parse_test.blood`, `fiveed.project/tests/diagnostics_test.blood`
(`split_location`, `Diagnostic.parse`), `fiveed.app/tests/jumps_test.blood`.

### IDM-06 — Medium — 147 `needs` clauses repeat the same 4-5-capability list

Files: 74 × `{ fiveed.proc.ProcSys, std.sys.Clock, std.sys.Env, std.sys.Fs, std.sys.Process }`
+ 61 × the same without `Fs` + 12 × the same with `std.tasks.Tasks` = 147 of 321
`needs` clauses (counted by script over non-test files). Concentrated in
`fiveed.git/{process,repo,history,refs,ops,pkgread}.blood` and
`fiveed.project/{jobs,project}.blood`.

Evidence (`fiveed.git/process.blood:757-762` and `:784-797`, verified):

```blood
priv fn run_query(
    mut runner: Runner,
    dir: str,
    vars: [str],
    mut out: std.bytes.Bytes,
) needs { std.sys.Env, std.sys.Process, std.sys.Clock, fiveed.proc.ProcSys } fails { GitError } {
```

Idiom:

```blood
/// Every capability a git read or write needs.
layer fiveed.git.GitSys = {
    fiveed.proc.ProcSys, std.sys.Clock, std.sys.Env, std.sys.Process,
}

priv fn run_query(...) needs { fiveed.git.GitSys } fails { GitError } {
```

Why: `blood guide effects` — "`needs { .. }`: services/composite layers";
"`layer B = { A, C }` groups layers". `blood guide style` §"Build DSLs" and
`blood guide naming` §"Nouns, companions, and services" both push a capability
group to one named noun. The tree already does this once
(`fiveed.gl.GlSys` is a composite used by 7 signatures), so the pattern is proven
in this repo.

LOC impact: ~0–40 lines (most clauses are one line; ~20 are wrapped). The payoff is
147 signatures that stop listing four capabilities each, and one place to edit when
a dependency's caps change.

Risk: none at runtime. Wiring risk only: a composite layer must be installed by the
root `provide` (or resolve through the existing `std.sys.Host` + `ProcSys` +
`PoolTasks` provides) — verify with `blood check` after the first package converts
and only then cascade. Start with `fiveed.git` (135 of the 147).

### IDM-07 — Low — `0 = never` clock sentinels standing in for `Option<u64>`

Files: `fiveed.app/state.blood:417-421` (`mode_ns`, `leader_ns`, `saved_ns`,
`lister_ns`, `toast_ns`), read as `!= 0` in `fiveed.app/agent_panel.blood:880`,
`fiveed.app/motion.blood`, `fiveed.app/draw.blood` — verified (`/// … (0 = never)`).

Evidence (`fiveed.app/state.blood:414-421`):

```blood
    /// Clock stamps for the stepped motion: when the mode changed, when the
    /// space leader opened, when the last save landed, when the lister opened
    /// and when the toast appeared (0 = never).
    pub mode_ns: u64,
    pub leader_ns: u64,
    pub saved_ns: u64,
    pub lister_ns: u64,
    pub toast_ns: u64,
```

Evidence (`fiveed.app/agent_panel.blood:880`):

```blood
    match st.agents.replay {
        .Some(r) => {
            if now_ns == 0u64 || r.started_ns == 0u64 || now_ns < r.started_ns + replay_total_ns(r) {
```

Idiom:

```blood
    pub mode_ns: Option<u64>,
    ...
    if r.started_ns is .Some(start) && now_ns < start + replay_total_ns(r) { ... }
```

Why: `blood guide style` §"Which states are possible?" — a `0` that means "never"
is a second state crammed into `u64`; `Option<u64>` is already used in the same
state struct family (`View.mark: Option<u64>`, `GitPanelState.stage_anchor:
Option<u64>`), so it is `Storable`. `blood guide traps` §"Clone and ownership" and
the `0 = never` comment are the only documentation of the sentinel.

LOC impact: ~10 lines (fields + 6-8 comparisons); no size win.

Risk: **medium, golden-visible.** Headless frames use `clock_ns == 0` to mean
"render settled" (`fiveed.app/tests/motion_test.blood`, `app_test.blood` goldens
under `fiveed.app/tests/golden/`), so this is load-bearing. Do it only together
with the golden re-bless, or leave it and keep the comment. Recommend leaving it
unless the fix wave is already touching motion.

### IDM-08 — Low — Capability misuse: `std.os.Libc` where a `std.sys` service exists

Files: `fiveed.app/gfx.blood:199` (`write_all` → `std.os.Libc.write(1, …)` at `:202`),
`fiveed.app/main.blood:85,89,96` (`std.os.print`/`eprint` with `?? ()`).

Evidence (`fiveed.app/gfx.blood:199-208`):

```blood
priv fn write_all(bytes: [u8]) needs { std.os.Libc } {
    let at = 0u64
    while at < bytes.len() {
        let n: i64 = std.os.Libc.write(1, bytes[at..bytes.len()]) ?? -1
        if n <= 0i64 {
            return
        }
        at += n.to_u64()
    }
}
```

Evidence (`fiveed.app/main.blood:85`):

```blood
                std.os.print("${fiveed.app.USAGE}\n") ?? ()
```

Idiom:

```blood
priv fn write_all(bytes: [u8]) needs { std.sys.Stdio } {
    std.sys.Stdio.write_out(bytes) ?? ()
}
...
                std.sys.Stdio.write_out(b"${fiveed.app.USAGE}\n".view_of()) ?? ()
                std.sys.Stdio.eprintln("5ed: could not load config")   // infallible
```

Why: `SKILL.md` "Write this / Not" — "`std.sys.Stdio.write_out(s)?` (in `Host`) |
Not `std.os.print` (FFI)"; `blood guide bytes` §"Raw I/O" — "`Stdio.write_out(out)?
`/ `write_err_bytes(out)?` write raw, no newline; those fail `std.sys.IoError`".
`std.sys.Stdio` is a `shareable service` (`std.sig:5775`), so the gfx worker thread
can hold it. `std.sys.Stdio.eprintln(s: str)` is infallible, so the `?? ()` on
`eprint` disappears. This is also the only `Libc.` call in the whole tree — the
other 32 `needs { std.os.Libc }` declarations are pure cascade (see the gap below).

LOC impact: ~12 lines involved; ~5 removed. Needs `.Stdio` added to
`fiveed.app/package.blood` `caps` (present in `test_caps` only).

Risk: low-medium. `write_out` must be equivalent to the raw fd-1 write for the
graphics protocol (no buffering/line translation) — check one sprite frame under a
graphics terminal before deleting `write_all`'s loop. `std.sys.Stdio.write_out` has
no partial-write loop, so keep `write_all` as a thin wrapper if it fails short.
Tests: `fiveed.app/tests/{app,golden}_test.blood` (stdout is captured through
`Stdio.Capture` in tests), `fiveed.gfx/tests/gfx_test.blood` is pure.

### IDM-09 — Low — `else if x == "…"` chains where Blood has `match` on `str`

Files: 20 sites — `fiveed.config/bindings.blood:186-197` (Control/Alt/Shift/Command),
`fiveed.config/parse.blood:627` (`"true"`/`"false"`),
`fiveed.git/process.blood:322`, `fiveed.git/refs.blood:437,1148,1150`,
`fiveed.git/repo.blood:957,959`, `fiveed.app/git_panel.blood:1221`,
`fiveed.app/app.blood:891-897`, `fiveed.app/keys.blood:2194,2197`. Verified count.
`match` with string-literal arms occurs **zero** times in the tree.

Evidence (`fiveed.config/bindings.blood:185-199`):

```blood
                    match fields[i].1.string() {
                        .Some(m) => {
                            if m == "Control" {
                                mods = mods | CONTROL
                            } else if m == "Alt" {
                                mods = mods | ALT
                            } else if m == "Shift" {
                                mods = mods | SHIFT
                            } else if m == "Command" {
                                mods = mods | SUPER
                            } else {
                                bad_mod = true
                                break
                            }
                        }
```

Idiom:

```blood
                    let .Some(m) = fields[i].1.string() else {
                        bad_mod = true
                        break
                    }
                    match m {
                        "Control" => mods = mods | CONTROL,
                        "Alt" => mods = mods | ALT,
                        "Shift" => mods = mods | SHIFT,
                        "Command" => mods = mods | SUPER,
                        _ => {
                            bad_mod = true
                            break
                        },
                    }
```

Why: `SKILL.md` — "`match` on `str` (with `|`)"; `blood guide language` —
"`match` is exhaustive". A literal match also lets the compiler warn on a missing
arm when a modifier is added.

LOC impact: ~60 lines involved; ~20 removed.

Risk: none. Tests: `fiveed.config/tests/bindings_test.blood` (modifier parsing),
`fiveed.config/tests/parse_test.blood` (bool words),
`fiveed.app/tests/keys_test.blood`.

### IDM-10 — Low — Duplicated ASCII predicates and trim helpers

Files: `is_space` ×4 (`fiveed.config/parse.blood:318`, `fiveed.syntax/lex.blood:107`,
`fiveed.app/scopes.blood:295`, `fiveed.app/editor.blood:924` `is_ascii_space`);
`is_word` ×3 (`fiveed.core/text.blood:111`, `fiveed.syntax/lex.blood:102`,
`fiveed.config/parse.blood:374`, `fiveed.app/editor.blood:919`);
`is_digit` ×2 (`fiveed.syntax/lex.blood:86`, `fiveed.project/diagnostics.blood:28`);
`is_hex` (`fiveed.syntax/lex.blood:94`); `trim_trailing_slash` ×3
(`fiveed.git/ops.blood:213`, `fiveed.git/refs.blood:1444` `trim_end_slashes`,
`fiveed.git/repo.blood:461`); `folder_of` (`fiveed.git/refs.blood:1455`);
`trim_*_ws` ×3 (`fiveed.git/pkgread.blood:62,70,78`);
`find_pane` ×2 (`fiveed.app/build_panel.blood:251`, `fiveed.app/jumps.blood:383`);
`unborn`/`head_is_unborn` ×2 (`fiveed.git/model.blood:434`, `fiveed.git/repo.blood:717`).
All verified.

Evidence (`fiveed.git/refs.blood:1444-1452`):

```blood
priv fn trim_end_slashes(s: str) -> str {
    let end: u64 = s.len()
    while end > 0u64 && s.byte(end - 1u64) == 47u8 {
        end = end - 1u64
    }
    s[0u64..end].clone()
}
```

Evidence (`fiveed.project/diagnostics.blood:109-114`, doc says "Owned `str::trim()`"):

```blood
priv fn trim_both(s: str) -> str {
    let start = trim_start_pos(s)
    let end: u64 = start
    let pos: u64 = start
    while pos < s.len() {
```

Idiom:

```blood
// folder_of(path)  is  std.path.file_name(path) ?? ""
// trim_both(s)     is  std.text.trim(s)      (ASCII-only, see gap below)
// is_word(c)       is  std.text.is_ascii_alnum(c) || c == 95u8
// is_space(c)      is  std.text.is_ascii_space(c) || c == 11u8   (VT is deliberate)
// find_pane / unborn: keep one, delete the other
```

Why: `std.text.is_ascii_space/is_ascii_digit/is_ascii_alnum/is_ascii_hexdigit(b: u8)
-> bool`; `std.text.trim/trim_start/trim_end`; `std.path.file_name(p) -> str fails
{ NotFound }` — "the owned final POSIX component without trailing '/', or NotFound
for an empty path, a '/' root, or a final '.' or '..'" (exactly `folder_of`);
`blood guide naming` §"Lookup, failure, and predicates" (`contains`, `is_empty`);
`blood guide traps` §"Not here yet" (no duplicate predicates).
Note `is_space` in this tree includes `0x0B`; `std.text.is_ascii_space` does not
(doc: "Space, tab, line feed, form feed or carriage return, as Rust's
`u8.is_ascii_whitespace`"), so the replacement must keep `|| c == 11u8`.

LOC impact: ~150 lines involved; ~120 removed (13 helpers collapse to std calls or
one shared copy).

Risk: low. `std.path.file_name` splits on `/` only and returns `NotFound` for `.`
/ `..` — `folder_of` maps both to `""`, so `?? ""` matches. `pkgread`'s `is_ws`
excludes `\n` while `std.text.trim` would strip it — check `subject_of` (per-line
input) before switching. Tests: `fiveed.git/tests/{refs,repo,ops}_test.blood`,
`fiveed.git/tests/process_test.blood` (pkgread config parsing),
`fiveed.project/tests/diagnostics_test.blood`,
`fiveed.app/tests/{build_panel,jumps}_test.blood`,
`fiveed.core/tests/text_test.blood`.

### IDM-11 — Low — Tuned-kernel headers missing on the hand-tuned helpers

Files: `fiveed.core/buffer.blood:1-7` (KMP search, no banner),
`fiveed.project/reprint.blood:1-8` (has `//! Kernel: fiveed.project.reprint` but no
`Reference`/`Test` lines in the documented form).

Evidence (`fiveed.project/reprint.blood:1-8`):

```blood
//! Canonical `project.5ed` reprinting (`config.5ed` round-trip).
//!
//! M5.3 port of `crates/fiveed-project/src/reprint.rs`.
//!
//! Kernel: fiveed.project.reprint
//! Reference: crates/fiveed-project/src/reprint.rs
//! Test: blood/pkg/fiveed.project/tests/reprint_test.blood
namespace fiveed.project.reprint
```

Idiom (per `blood guide style` §"Tuned kernels", three `//` lines after any license,
above `namespace`):

```blood
// Kernel: find_match scans with a prefix table so a miss costs one byte compare.
// Reference: fiveed.core.buffer#ref_find_match
// Test: fiveed.core.buffer tests: find_match matches std.bytes.find across gap straddles
```

Why: `blood guide style` §"Tuned kernels" — "When tuning obscures the operation in a
dedicated file, add exactly three `//` lines after any license above `namespace`";
`Kernel` names the technique, `Reference` gives the scalar implementation as
`path#symbol`, `Test` the exact comparing test title. `grep -rn "^// Kernel:"`
returns nothing in the tree, so no hand-tuned helper is marked. This matters only
if IDM-04 keeps the KMP; if it is deleted, drop the banner requirement with it.

LOC impact: +6 lines.

Risk: none (comments).

### IDM-12 — Low — `priv fn` aliases that only forward to one call

Files: 47 single-statement forwarders found; the pure aliases (no composition, no
naming gain) are `fiveed.git/repo.blood:457` `join_path` → `std.path.join`,
`fiveed.git/repo.blood:453` `byte_char` → `std.text.from_scalar`,
`fiveed.git/pkgread.blood:187` `is_key_byte` → `is_section_byte`,
`fiveed.git/repo.blood:717` `head_is_unborn` → duplicate of `model.blood:434`
`unborn`, `fiveed.core/text.blood:140` `width` → `std.text.str_width`,
`fiveed.app/keys.blood:652` `active_ix` → `State.active_index`,
`fiveed.app/jumps.blood:316` `one` → `single`, `fiveed.project/project.blood:292`
`enabled` → `value.flag`.

Evidence (`fiveed.git/repo.blood:457-459`):

```blood
priv fn join_path(base: str, child: str) -> str {
    std.path.join(base, child)
}
```

Idiom: delete the alias and call `std.path.join(base, child)` at the 3-4 call sites.

Why: `blood guide naming` §"What goes in a name" — "Name it `parse_row`, not
`parse_csv_row` (callers write `csv.parse_row`)"; a second name for one call makes
grep and `blood map` show two symbols for one operation.

LOC impact: ~30 lines involved; ~25 removed.

Risk: none. (`pub fn Buffer.len`, `Document.id`, `Token.kind`, `Buffer.revision`,
`Project.path`, `Group.pid` are one-line accessors but are **idiomatic** —
`blood guide naming` §"Mutation, removal, and lifecycle": "Getters are bare nouns
like `timeout()`". Keep those; only the std aliases go.)

## Keep as is — do not churn

- **Copy-into out-params** `Buffer.copy_to(b, mut out: Bytes)`,
  `Buffer.slice_into(b, lo, hi, mut out: Bytes)`, `gfx.transmit(mut out: Bytes, …)`,
  `gl.Context.render(…, mut out: [u8])`: this is Blood's documented split for the
  missing `Cow` — `blood-lang` skill and `blood guide ownership` §"Clone ladder":
  "split an API into a single-segment view plus a copy-into form". Keep.
- **`mut out: str` + `s.push(…)`** (`fiveed.project/reprint.blood:114,127`):
  `SKILL.md` — "`str`: `s.push(t)` (not `.push_str`)"; `std.text.Builder` is for
  byte-level work, not needed here (it is used exactly once in the tree).
- **`T.new()` constructors** (13, incl. the 43-line `GitPanelState.new`):
  `blood guide language` — "Constructors: `T.new`, `T.from_*`, `T.open`". Keep the
  name; only the `for _i in 0..5u64 { cursors.push(0u64) }` body is
  `std.Vec.filled(5u64, 0u64)`.
- **`Lists.get(lists, kind) -> [Row]`** (`fiveed.git/model.blood:235`) returns a
  `[Row]` slice from `view_of()` — that is a view, not a clone; `[T]` borrows
  (`blood guide ownership` §"Words"). Keep.
- **`clean()`** (`fiveed.git/model.blood:379`) already uses `std.text.chars` +
  `push_char`; the missing `is_control` is a logged gap.
- **`line_end` / `Preview.hunks`** via `find_byte` (`fiveed.git/model.blood:419`):
  the missing `split_inclusive` is a logged gap; `next_line` strips CR/LF so it
  cannot return exact offsets.
- **`Worker`'s `fn(...)` field** (`fiveed.syntax/index.blood:495,563`): the
  "struct with a fn pointer is not `Shareable`" limitation is logged; the extra
  `indenter` argument is the documented workaround.
- **No `fn f(mut x) -> X` value-returning mutators** (0 sites), no `unwrap_or`
  (0), no `.unwrap()`, no `let mut`, no `std.os.exit` — the port did not carry those
  Rust habits over.
- **`std.text.find_sub_in`, `std.bytes.find_byte`, `std.bytes.starts_with`,
  `std.text.matches_at`** calls already in the tree (133 std scan calls) — leave them.

## New upstream gaps (not in `docs/plans/blood/upstream-gaps.md`)

1. **`needs { std.os.Libc }` leaks from first-party service ops into every caller.**
   33 non-test signatures declare `std.os.Libc`; exactly one (`fiveed.app/gfx.blood:202`)
   calls `std.os.Libc.*`. The rest (`fiveed.agentterm/term.blood:130,205,222,229,240,
   265,342,350`, `fiveed.agentterm/watch.blood:51,85,96,107,127,159`,
   `fiveed.app/session.blood:164,274,372,462,513,600,706`, `fiveed.app/app.blood:434,469,699`)
   only call `pty.PtySys`/`watch`/`terminal` ops whose own signatures need `Libc`, so
   the FFI capability cascades into pure code and into every `package.blood` `caps`
   ceiling. Elsewhere: Rust/Go hide syscalls behind safe APIs. Hit in:
   `fiveed.agentterm`, `fiveed.app`. Suggested shape: `std.sys`-only ops on `pty`/
   `watch`/`terminal` (or let a service op declare its own `needs` without
   propagating to callers). Triage: core `std.sys`/first-party-package ergonomics.
   Distinct from the ledger's `allow_ffi` row (line 106) and the test `ffi: Ffi {}`
   row (line 117).
2. **No flavor-free `std.path.trim_dir`.** `std.path` exposes flavor-free `join`,
   `parent`, `file_name`, `extension`, `normalize`, `relative`, `is_abs`,
   `split_paths`, but the trailing-separator trimmer exists only as
   `std.path.trim_dir_in(flavor, p)` (`std.sig:3889`; `blood show --docs
   std.path.trim_dir` → "not found … did you mean: std.path.trim_dir_in").
   `std.path.normalize` is not a substitute (it folds `..` and `.`). Hit in:
   `fiveed.git/ops.blood:213`, `fiveed.git/refs.blood:1444`,
   `fiveed.git/repo.blood:461` — three copies of `trim_trailing_slash(es)`.
   Suggested shape: `std.path.trim_dir(p: str) -> str` beside the `_in` form.
   Triage: core `std.path` API.
3. **`std.text.trim`/`trim_start`/`trim_end` are ASCII-only; Rust `str::trim` is
   Unicode `White_Space`.** `blood show --docs std.text.trim` — "without leading or
   trailing ASCII whitespace". A Rust-parity config/diagnostic parser therefore
   hand-rolls the U+0085/U+00A0/U+2000–200A/U+2028/U+2029/U+202F/U+205F/U+3000 set
   twice: `fiveed.config/parse.blood:345-372` (`Parser.space_len`, 28 lines) and
   `fiveed.project/diagnostics.blood:109-123` (`trim_both`, doc: "Owned `str::trim()`
   (Unicode whitespace on both ends)"). Hit in: `fiveed.config`, `fiveed.project`.
   Suggested shape: `std.text.trim_unicode`/`trim_start_unicode` (or a `pred`-taking
   `trim_with`). Triage: core `std.text` API (the ledger has no trim row; its
   `is_control` row is a different predicate).

## Totals

- Sites found: 247 Option match trees, 16 hand-rolled scan helpers, 5 UTF-8
  decoders, 4 numeric/hex parsers, 13 duplicated predicates/trims, 147 repeated
  `needs` lists, 20 string if-chains, 4 capability-misuse sites, 8 pure aliases.
- Estimated LOC affected: **~2,900 lines** read/rewritten; net removal **~1,600
  lines** (IDM-01 ~900, IDM-02 ~200, IDM-03 ~170, IDM-04 ~170, IDM-10 ~120,
  IDM-05 ~75, IDM-12 ~25, IDM-09 ~20, IDM-08 ~5).
- Suggested order for a fix wave: IDM-01 (largest, mechanical, safest) → IDM-02 →
  IDM-03 → IDM-05 → IDM-10 → IDM-06 (signature-only, needs `blood check` after the
  first package) → IDM-04 (needs a perf check) → IDM-08 → IDM-09 → IDM-12 →
  IDM-11; IDM-07 only with a golden re-bless.
- All work is `blood check` + `blood test` per package; `fiveed.app` goldens
  (`BLESS_GOLDEN=1`) are the only behaviour-sensitive surface (IDM-07, IDM-08).
