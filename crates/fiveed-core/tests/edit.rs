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

fn place_gap(b: &mut Buffer, at: usize) {
    b.edit(
        &[Edit {
            range: at..at,
            text: &[0xa5],
        }],
        &mut [],
    )
    .unwrap();
    b.edit(
        &[Edit {
            range: at..at + 1,
            text: b"",
        }],
        &mut [],
    )
    .unwrap();
}

fn naive_find(data: &[u8], query: &[u8], from: usize, reverse: bool) -> Option<usize> {
    if query.is_empty() || from > data.len() {
        return None;
    }
    let windows = data.windows(query.len());
    if reverse {
        windows.take(from).rposition(|w| w == query)
    } else {
        windows
            .skip(from)
            .position(|w| w == query)
            .map(|i| i + from)
    }
}

#[test]
fn find_matches_the_model_for_every_gap_position() {
    let text = b"abracadabra\r\nabcab\nabracadabra".to_vec();
    let queries: &[&[u8]] = &[
        b"a",
        b"ab",
        b"abc",
        b"abra",
        b"bra\r",
        b"\r\n",
        b"\n",
        b"adabra\r\nabc",
        b"za",
        b"abracadabra",
        b"abracadabra\r\nabcab\nabracadabra",
    ];
    for gap in 0..=text.len() {
        let mut b = Buffer::new(text.clone());
        place_gap(&mut b, gap);
        assert_eq!(b.bytes().as_ref(), text.as_slice());
        for &query in queries {
            for from in 0..=text.len() {
                for reverse in [false, true] {
                    assert_eq!(
                        b.find(query, from, reverse),
                        naive_find(&text, query, from, reverse),
                        "gap {gap} query {query:?} from {from} reverse {reverse}"
                    );
                }
            }
        }
    }
}

#[test]
fn find_crosses_the_gap_after_edits_and_undo() {
    let mut b = Buffer::new(b"hello world\nhello".to_vec());
    let mut views = [View::default()];
    b.edit(
        &[Edit {
            range: 5..5,
            text: b" big",
        }],
        &mut views,
    )
    .unwrap();
    assert_eq!(b.find(b"big world", 0, false), Some(6));
    assert_eq!(b.find(b"big world", 7, false), None);
    assert_eq!(b.find(b"big world", 7, true), Some(6));
    assert_eq!(b.find(b"world\nhello", 0, false), Some(10));
    b.undo(&mut views);
    assert_eq!(b.find(b"world\nhello", 0, false), Some(6));
    assert_eq!(b.find(b"world\nhello", 7, true), Some(6));
}

#[test]
fn ending_detection_crosses_the_gap_without_joining() {
    let mut b = Buffer::new(b"a\r\nb\r\n".to_vec());
    for at in 0..=b.len() {
        place_gap(&mut b, at);
        assert_eq!(
            b.detect_endings(),
            Endings::detect(b"a\r\nb\r\n"),
            "gap at {at}"
        );
    }
    place_gap(&mut b, 2);
    assert_eq!(b.detect_endings(), Endings::Crlf);
    let mut b = Buffer::new(b"a\r\nb\n".to_vec());
    place_gap(&mut b, 2);
    assert_eq!(b.detect_endings(), Endings::Lf);
    let mut b = Buffer::new(b"ab\rx".to_vec());
    place_gap(&mut b, 4);
    assert_eq!(b.detect_endings(), Endings::Binary);
    // The sample slice ends on a lone carriage return straddling the gap.
    let mut b = Buffer::new([vec![b'a'; 8191], b"\r\n".to_vec()].concat());
    place_gap(&mut b, 8192);
    assert_eq!(b.detect_endings(), Endings::Binary);
    assert_eq!(
        Endings::detect(&[vec![b'a'; 8191], b"\r\n".to_vec()].concat()),
        Endings::Binary
    );
    // Every short combination of CR, LF, NUL and text matches the slice
    // detector at every gap position.
    for k in 0..256usize {
        let mut n = k;
        let bytes: Vec<u8> = (0..4)
            .map(|_| {
                let c = b"\r\n\0a"[n % 4];
                n /= 4;
                c
            })
            .collect();
        let expected = Endings::detect(&bytes);
        let mut b = Buffer::new(bytes.clone());
        for gap in 0..=bytes.len() {
            place_gap(&mut b, gap);
            assert_eq!(b.detect_endings(), expected, "{bytes:?} gap {gap}");
        }
    }
}

#[test]
fn positions_at_edit_boundaries_follow_view_and_anchor_rules() {
    let mut b = Buffer::new(b"abcdef".to_vec());
    let start = b.anchor(1);
    let inside = b.anchor(2);
    let end = b.anchor(4);
    let after = b.anchor(5);
    let mut views = [View {
        cursor: 1,
        mark: Some(4),
    }];
    b.edit(
        &[Edit {
            range: 1..4,
            text: b"XY",
        }],
        &mut views,
    )
    .unwrap();
    assert_eq!(b.bytes().as_ref(), b"aXYef");
    assert_eq!(start.offset(), 1);
    assert_eq!(inside.offset(), 1);
    // An anchor at the end of the replaced range follows the inserted text,
    // while a view mark there collapses to the edit start.
    assert_eq!(end.offset(), 3);
    assert_eq!(after.offset(), 4);
    assert_eq!(views[0].cursor, 1);
    assert_eq!(views[0].mark, Some(1));
}

#[test]
fn normalize_endings_scans_both_gap_segments_and_skips_noops() {
    let text = b"a\r\nb\nc\r\n".to_vec();
    for mode in [Endings::Lf, Endings::Crlf] {
        let mut reference = Buffer::new(text.clone());
        reference.normalize_endings(mode, &mut []);
        for gap in 0..=text.len() {
            let mut b = Buffer::new(text.clone());
            place_gap(&mut b, gap);
            let mut views = [View {
                cursor: gap,
                mark: None,
            }];
            let anchor = b.anchor(gap);
            b.normalize_endings(mode, &mut views);
            assert_eq!(b.bytes(), reference.bytes(), "gap {gap} mode {mode:?}");
            assert_eq!(views[0].cursor, anchor.offset(), "gap {gap} mode {mode:?}");
            assert!(anchor.offset() <= b.len());
            b.undo(&mut views);
            assert_eq!(b.bytes().as_ref(), text.as_slice(), "gap {gap}");
            assert_eq!(views[0].cursor, anchor.offset(), "gap {gap} mode {mode:?}");
            assert!(anchor.offset() <= b.len());
            assert!(views[0].cursor <= b.len());
        }
    }
    // An already-LF buffer with the gap mid-buffer is a true no-op: no copy,
    // no transaction, no view or anchor movement.
    let mut b = Buffer::new(b"one\ntwo\nthree\n".to_vec());
    place_gap(&mut b, 5);
    let revision = b.revision();
    let anchor = b.anchor(6);
    let mut views = [View {
        cursor: 7,
        mark: Some(2),
    }];
    b.normalize_endings(Endings::Lf, &mut views);
    assert_eq!(b.revision(), revision);
    assert_eq!(anchor.offset(), 6);
    assert_eq!(
        views[0],
        View {
            cursor: 7,
            mark: Some(2)
        }
    );
}

#[test]
fn search_skips_non_matching_bytes_and_handles_overlaps() {
    let mut text = vec![b'x'; 100_000];
    text.extend_from_slice(b"aaab");
    text.extend_from_slice(&vec![b'y'; 50_000]);
    let b = Buffer::new(text);
    assert_eq!(b.find(b"aab", 0, false), Some(100_001));
    assert_eq!(b.find(b"aab", b.len(), true), Some(100_001));
    assert_eq!(b.find(b"aab", 100_001, true), None);
    assert_eq!(b.find(b"aab", 100_002, true), Some(100_001));
    assert_eq!(b.find(b"zzz", 0, false), None);
    assert_eq!(b.find(b"zzz", b.len(), true), None);
    // First-byte skips must not hide a match whose first byte repeats later.
    let b = Buffer::new(b"baaaaaab".to_vec());
    assert_eq!(b.find(b"aaab", 0, false), Some(4));
    assert_eq!(b.find(b"aaab", b.len(), true), Some(4));
}
