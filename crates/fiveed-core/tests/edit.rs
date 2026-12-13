use fiveed_core::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn random_byte_edits_match_flat_model() {
    let mut seed = 137u64;
    let mut pick = |limit: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % limit
    };
    let mut flat = b"a\r\nb\xff".to_vec();
    let mut b = Buffer::new(flat.clone());
    for _ in 0..5000 {
        let pos = pick(flat.len() + 1);
        let end = pos + pick(flat.len() - pos + 1);
        let text = (0..pick(24))
            .map(|_| b"\x00\n\rabc\xff"[pick(7)])
            .collect::<Vec<_>>();
        let before = flat.clone();
        flat.splice(pos..end, text.iter().copied());
        b.edit(
            &[Edit {
                range: pos..end,
                text: &text,
            }],
            &mut [],
        )
        .unwrap();
        assert_eq!(b.bytes().as_ref(), flat);
        let starts = std::iter::once(0)
            .chain(
                flat.iter()
                    .enumerate()
                    .filter_map(|(i, &v)| (v == 10).then_some(i + 1)),
            )
            .collect::<Vec<_>>();
        assert_eq!(b.line_count(), starts.len());
        for (row, &start) in starts.iter().enumerate() {
            assert_eq!(b.start(row), start);
            assert_eq!(b.row(start), row);
        }
        if before != flat {
            assert!(b.undo(&mut []));
            assert_eq!(b.bytes().as_ref(), before);
            assert!(b.redo(&mut []));
            assert_eq!(b.bytes().as_ref(), flat);
        }
    }
}

#[test]
fn batch_is_atomic_and_adjusts_both_views() {
    let mut b = Buffer::new(b"a\nb\nc\nd".to_vec());
    let mut views = [
        View {
            cursor: 3,
            mark: Some(0),
        },
        View {
            cursor: 7,
            mark: Some(6),
        },
    ];
    assert!(
        b.edit(
            &[
                Edit {
                    range: 1..4,
                    text: b""
                },
                Edit {
                    range: 2..3,
                    text: b"bad"
                }
            ],
            &mut views
        )
        .is_err()
    );
    assert!(!b.is_dirty());
    b.edit(
        &[
            Edit {
                range: 1..4,
                text: b"",
            },
            Edit {
                range: 5..6,
                text: b"XX",
            },
        ],
        &mut views,
    )
    .unwrap();
    assert_eq!(&*b.bytes(), b"acXXd");
    assert_eq!(
        views,
        [
            View {
                cursor: 1,
                mark: Some(0)
            },
            View {
                cursor: 5,
                mark: Some(2)
            }
        ]
    );
    assert!(b.undo(&mut views));
    assert_eq!(&*b.bytes(), b"a\nb\nc\nd");
    assert!(!b.is_dirty());
    assert!(b.redo(&mut views));
    assert_eq!(&*b.bytes(), b"acXXd");
}

#[test]
fn boundaries_and_search() {
    let mut b = Buffer::new(b"a\xc3\xa9\r\n\xff\n".to_vec());
    b.edit(
        &[Edit {
            range: 2..3,
            text: b"\xa8",
        }],
        &mut [],
    )
    .unwrap();
    let offsets = [0, 1, 3, 5, 6, 7];
    for pair in offsets.windows(2) {
        assert_eq!(b.next(pair[0]), pair[1]);
        assert_eq!(b.prev(pair[1]), pair[0]);
    }
    assert_eq!(b.line(0), 0..3);
    assert_eq!(b.line(2), 7..7);
    assert_eq!(b.find("è".as_bytes(), 0, false), Some(1));
    assert_eq!(b.find(b"\n", 7, true), Some(6));
}

#[test]
fn preserve_clean_state_across_branching_and_reloads() {
    let mut b = Buffer::new(b"abc".to_vec());
    let mut v = [View {
        cursor: 3,
        mark: None,
    }];
    b.reload(b"aXYc", false, &mut v);
    assert_eq!(v[0].cursor, 4);
    assert!(!b.is_dirty());
    b.undo(&mut v);
    assert!(b.is_dirty());
    assert!(!b.reload(b"lost", false, &mut v));
    b.edit(
        &[Edit {
            range: 0..1,
            text: b"B",
        }],
        &mut v,
    )
    .unwrap();
    assert!(!b.redo(&mut v));
    assert!(b.is_dirty());
    assert_eq!(&*b.bytes(), b"Bbc");
}

#[test]
fn save_reload_conflicts_and_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("file");
    let mut d = Document::open(&p).unwrap();
    d.save().unwrap();
    assert!(p.exists());
    fs::remove_file(&p).unwrap();
    d.save().unwrap();
    assert!(p.exists());
    d.buffer
        .edit(
            &[Edit {
                range: 0..0,
                text: b"unsaved",
            }],
            &mut [],
        )
        .unwrap();
    fs::write(&p, b"other").unwrap();
    assert!(!d.reload(false, &mut []).unwrap());
    assert!(d.save().is_err());
    assert_eq!(fs::read(&p).unwrap(), b"other");
    d.reload(true, &mut []).unwrap();
    d.buffer.undo(&mut []);
    assert_eq!(&*d.buffer.bytes(), b"unsaved");
    assert!(d.save_new(&p).is_err());
    assert!(d.buffer.is_dirty());
    d.save().unwrap();
    assert!(!d.buffer.is_dirty());
    assert_eq!(fs::read(p).unwrap(), b"unsaved");
}

#[test]
fn regular_files_only_and_symlink_preservation() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Document::open(dir.path()).is_err());
    assert!(Document::open(std::path::Path::new("/dev/null")).is_err());
    let real = dir.path().join("data");
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert!(Document::open(&link).is_err());
    fs::write(&real, b"abc").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o750)).unwrap();
    let mut d = Document::open(&link).unwrap();
    d.buffer
        .edit(
            &[Edit {
                range: 0..3,
                text: b"\xff",
            }],
            &mut [],
        )
        .unwrap();
    d.save().unwrap();
    assert!(link.is_symlink());
    assert_eq!(fs::read(&real).unwrap(), b"\xff");
    assert_eq!(real.metadata().unwrap().permissions().mode() & 0o777, 0o750);
}

#[test]
fn line_ending_detection_matches_the_reference_sample() {
    assert_eq!(Endings::detect(b"x\nq\r\n"), Endings::Lf);
    assert_eq!(Endings::detect(b"x\r\nq\nr\r\n"), Endings::Crlf);
    assert_eq!(Endings::detect(b"\r"), Endings::Binary);
    assert_eq!(Endings::detect(b"\0\n"), Endings::Binary);
    let mut sampled = vec![b' '; 8192];
    sampled.push(0);
    assert_eq!(Endings::detect(&sampled), Endings::Lf);
}
#[test]
fn line_conversion_keeps_views_marks_and_anchors_in_sync() {
    let mut b = Buffer::new(b"0\n12\r\n3\n4".to_vec());
    let mut views = [
        View {
            cursor: 2,
            mark: Some(8),
        },
        View {
            cursor: 6,
            mark: None,
        },
    ];
    let anchor = b.anchor(6);
    b.normalize_endings(Endings::Crlf, &mut views);
    assert_eq!(b.bytes().as_ref(), b"0\r\n12\r\n3\r\n4");
    assert_eq!(
        (
            views[0].cursor,
            views[0].mark,
            views[1].cursor,
            anchor.offset()
        ),
        (3, Some(10), 7, 7)
    );
    b.normalize_endings(Endings::Crlf, &mut views);
    b.undo(&mut views);
    assert_eq!(b.bytes().as_ref(), b"0\n12\r\n3\n4");
    assert_eq!(
        (views[0].cursor, views[0].mark, anchor.offset()),
        (2, Some(8), 6)
    );
    assert!(!b.is_dirty());
    b.redo(&mut views);
    assert_eq!(anchor.offset(), 7);
    b.normalize_endings(Endings::Lf, &mut views);
    assert_eq!(b.bytes().as_ref(), b"0\n12\n3\n4");
    assert_eq!(b.start(3), 7);
    assert_eq!(anchor.offset(), 5);
}
#[test]
fn conversions_round_trip_every_short_combination_of_newline_and_raw_bytes() {
    for mut k in 0usize..4096 {
        let input: Vec<_> = (0..6)
            .map(|_| {
                let c = b"\r\n\0\xff"[k % 4];
                k /= 4;
                c
            })
            .collect();
        for mode in [Endings::Lf, Endings::Crlf, Endings::Binary] {
            let mut expected = vec![];
            for &c in &input {
                if mode != Endings::Binary && c == b'\r' {
                    continue;
                }
                if mode == Endings::Crlf && c == b'\n' {
                    expected.push(b'\r')
                }
                expected.push(c);
            }
            let mut b = Buffer::new(input.clone());
            b.normalize_endings(mode, &mut []);
            assert_eq!(b.bytes().as_ref(), expected);
            assert_eq!(b.undo(&mut []), input != expected);
            assert_eq!(b.bytes().as_ref(), input);
            b.redo(&mut []);
            assert_eq!(b.bytes().as_ref(), expected);
        }
    }
}
