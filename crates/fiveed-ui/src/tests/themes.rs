use super::*;

#[test]
fn shipped_theme_switch_and_animation_idle() {
    use std::time::Duration;
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert_eq!(e.themes.entries.len(), 15);
    assert_eq!(e.themes.current, "theme-command-deck");
    assert_eq!(e.animation_period(Duration::ZERO), None);
    e.run(ThemeLister).unwrap();
    answer(&mut e, "NaVy");
    assert_eq!(e.themes.current, "theme-navy");
    assert!(e.animation_period(Duration::ZERO).is_some());
    assert!(e.animation_period(Duration::from_secs(120)).is_none());
    e.run(ClearAllThemes).unwrap();
    assert!(e.themes.entries.is_empty());
    e.run(LoadThemesDefaultFolder).unwrap();
    assert_eq!(e.themes.entries.len(), 15);
}

#[test]
fn custom_theme_wins_and_failed_reload_keeps_colors_and_clean_messages() {
    use std::fs;
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("themes");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("theme-command-deck.5ed");
    fs::write(&file, "defcolor_back = 0xFF123456;").unwrap();
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        temp.path().to_owned(),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert_eq!(e.theme.number("defcolor_back"), Some(0xff123456));
    fs::write(&file, "version(2); defcolor_back = 0xff112233;").unwrap();
    assert!(e.poll());
    assert!(!e.poll());
    assert_eq!(e.theme.number("defcolor_back"), Some(0xff123456));
    let messages = &e.files[1].doc.buffer;
    assert!(!messages.is_dirty());
    assert!(messages.find(b"version 2", 0, false).is_some());
    fs::write(&file, "defcolor_back = 0xFFAABBCC;").unwrap();
    assert!(e.poll());
    assert_eq!(e.theme.number("defcolor_back"), Some(0xffaabbcc));
    e.close();
    assert!(e.quit)
}

#[test]
fn deck_labels() {
    assert_eq!(crate::deck::counts(1, 1), "1 PANEL · 1 FILE");
    assert_eq!(crate::deck::counts(2, 0), "2 PANELS · 0 FILES");
    assert_eq!(crate::deck::tilde("/home/a/x", Some("/home/a/")), "~/x");
    assert_eq!(crate::deck::tilde("/home/ab", Some("/home/a")), "/home/ab");
    assert_eq!(
        crate::deck::file_kind(std::path::Path::new("a/b.cpp")).as_deref(),
        Some("C++")
    );
    assert_eq!(
        crate::deck::file_kind(std::path::Path::new("Makefile")).as_deref(),
        Some("Make")
    );
    assert_eq!(
        crate::chrome::keycap("Comma", fiveed_config::CONTROL),
        "CTRL ,"
    );
    assert_eq!(
        crate::chrome::keycap("K", fiveed_config::CONTROL | fiveed_config::SHIFT),
        "CTRL SHIFT K"
    );
}

#[test]
fn cursor_animation_eases_like_5ed() {
    use cursor::ease;
    // Ease out (cubic), even, ease in and out (quadratic), as theme_ease in 5ed_draw.cpp.
    for curve in 0..3 {
        assert_eq!(ease(curve, -1.), 0.);
        assert_eq!(ease(curve, 0.), 0.);
        assert_eq!(ease(curve, 1.), 1.);
        assert_eq!(ease(curve, 2.), 1.);
    }
    assert!((ease(0, 0.5) - 0.875).abs() < 1e-6);
    assert!((ease(1, 0.25) - 0.25).abs() < 1e-6);
    assert!((ease(2, 0.25) - 0.125).abs() < 1e-6);
    assert!((ease(2, 0.75) - 0.875).abs() < 1e-6);
    // Out of range curves fall back to ease out after the theme clamps them.
    assert_eq!(ease(7, 0.5), ease(0, 0.5));
}

#[test]
fn cursor_glides_from_drawn_place_and_stops() {
    use fiveed_render::Rect;
    use std::time::{Duration, Instant};
    let ms = |n| Duration::from_millis(n);
    let at = |x| Rect::new(x, 20, 10, 20);
    let x = |r: Rect| (r.x, r.y, r.w, r.h);
    let mut c = cursor::Cursors::default();
    let t0 = Instant::now();
    c.frame(1);
    // The first frame and a still cursor rest at the target.
    assert_eq!(x(c.place(0, 5, at(100), 100, 1, t0)), x(at(100)));
    c.frame(1);
    assert_eq!(x(c.place(0, 5, at(100), 100, 1, t0 + ms(10))), x(at(100)));
    // A new position glides evenly over 100 ms and asks for more frames meanwhile.
    c.frame(1);
    assert_eq!(x(c.place(0, 9, at(200), 100, 1, t0 + ms(20))), x(at(100)));
    c.frame(1);
    assert_eq!(x(c.place(0, 9, at(200), 100, 1, t0 + ms(70))), x(at(150)));
    assert!(c.running());
    // A move mid-way starts again from where the cursor was drawn.
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(70))), x(at(150)));
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(120))), x(at(75)));
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(170))), x(at(0)));
    assert!(!c.running());
    // 0 ms jumps.
    c.frame(1);
    assert_eq!(x(c.place(0, 4, at(300), 0, 0, t0 + ms(171))), x(at(300)));
    assert!(!c.running());
    // Shapes: bar at the left, line under the character.
    let cell = Rect::new(10, 20, 9, 18);
    assert_eq!(x(cursor::shaped(cell, 0, 3)), (10, 20, 9, 18));
    assert_eq!(x(cursor::shaped(cell, 1, 3)), (10, 20, 3, 18));
    assert_eq!(x(cursor::shaped(cell, 2, 3)), (10, 35, 9, 3));
}

#[test]
fn window_chrome_follows_the_theme() {
    let mut e = editor(b"");
    assert!(!e.window_chrome().framed);
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    let deck = e.window_chrome();
    assert!(deck.framed);
    assert_eq!(deck.ground, 0xff0d1215);
    assert_eq!(deck.ink, 0xffffb454);
    assert_eq!(deck.rule, 0x99ffb454);
    assert_eq!(deck.close, 0xffff8482);
    e.run(ThemeLister).unwrap();
    answer(&mut e, "navy");
    assert!(!e.window_chrome().framed);
}
