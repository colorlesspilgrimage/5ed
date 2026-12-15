use super::*;
use fiveed_config::{ALT, CONTROL};

mod agents;
mod buffers;
mod command_spec;
mod editing;
mod files;
mod hints;
mod listers;
mod macros;
mod panes;
mod replace;
mod session;
mod themes;

fn editor(bytes: &[u8]) -> Editor {
    let cfg = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty());
    let mut e = Editor::new(&Config::default(), bindings, Config::default(), "");
    e.files[0].doc.buffer = Buffer::new(bytes.to_vec());
    e
}

/// Poll, then wait for the reader thread and apply what it found.
fn settle(e: &mut Editor) {
    e.poll();
    for _ in 0..5000 {
        if !e.reading() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        e.poll_index();
    }
    panic!("disk read did not finish");
}

fn cursor(e: &Editor) -> usize {
    e.file().views[e.active].cursor
}

fn check(e: &Editor, bytes: &[u8]) {
    assert_eq!(e.buffer().bytes().as_ref(), bytes);
    assert!(cursor(e) <= bytes.len());
}

fn answer(e: &mut Editor, text: &str) {
    e.input("", 0, Some(text));
    e.input("Return", 0, None);
}
