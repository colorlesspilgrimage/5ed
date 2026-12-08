Recorded output of real programs, to test the terminal emulator (../5ed_term_test.cpp).
NAME.bin is the raw bytes a program wrote to its pty (TERM=xterm-256color, the size in
manifest.txt), recorded with a pty and keys sent by a script. NAME.txt is what tmux shows after
it reads the same bytes: its capture-pane text with trailing spaces removed, then the cursor
"x y". The emulator must give the same text and cursor. The expected files come from tmux, not
from the emulator.

To add a stream: record it, run
    tmux -f /dev/null new-session -d -x COLS -y ROWS "stty -echo; cat NAME.bin; sleep 60"
    tmux set -g status off; sleep 1
    tmux capture-pane -p -t 0 | sed 's/[ ]*$//'; tmux display-message -p -t 0 '#{cursor_x} #{cursor_y}'
(in one session), save the output as NAME.txt and add a line "NAME COLS ROWS" to manifest.txt.
