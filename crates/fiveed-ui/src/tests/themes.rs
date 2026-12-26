use super::*;

#[test]
fn shipped_theme_switch_and_animation_idle() {
    use std::time::Duration;
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert_eq!(theme_count(&e), 15);
    assert_eq!(theme_current(&e), "theme-command-deck");
    assert_eq!(
        e.animation_period(Duration::ZERO),
        Some(Duration::from_secs_f64(1. / 24.))
    );
    assert!(e.animation_period(Duration::from_secs(120)).is_none());
    e.run(ThemeLister).unwrap();
    answer(&mut e, "NaVy");
    assert_eq!(theme_current(&e), "theme-navy");
    assert!(e.animation_period(Duration::ZERO).is_some());
    assert!(e.animation_period(Duration::from_secs(120)).is_none());
    e.run(ClearAllThemes).unwrap();
    assert_eq!(theme_count(&e), 0);
    e.run(LoadThemesDefaultFolder).unwrap();
    assert_eq!(theme_count(&e), 15);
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
    assert_eq!(theme_number(&e, "defcolor_back"), Some(0xff123456));
    fs::write(&file, "version(2); defcolor_back = 0xff112233;").unwrap();
    assert!(e.poll());
    assert!(!e.poll());
    assert_eq!(theme_number(&e, "defcolor_back"), Some(0xff123456));
    let messages = messages_buffer(&e);
    assert!(!messages.is_dirty());
    assert!(messages.find(b"version 2", 0, false).is_some());
    fs::write(&file, "defcolor_back = 0xFFAABBCC;").unwrap();
    assert!(e.poll());
    assert_eq!(theme_number(&e, "defcolor_back"), Some(0xffaabbcc));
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
    assert_eq!(crate::deck::endings_label(Endings::Lf), "LF");
    assert_eq!(crate::deck::endings_label(Endings::Crlf), "CRLF");
    assert_eq!(crate::deck::endings_label(Endings::Binary), "BIN");
    assert_eq!(crate::deck::panel_chip(0, true), "PANEL 1 · ACTIVE");
    assert_eq!(crate::deck::panel_chip(1, false), "PANEL 2");
    assert_eq!(
        crate::deck::status_fields(4, Endings::Lf, "Rust", Some("theme-command-deck")),
        [
            "SPACES: 4".to_owned(),
            "LF".to_owned(),
            "Rust".to_owned(),
            "THEME: theme-command-deck".to_owned(),
        ]
    );
    assert_eq!(
        crate::deck::status_fields(2, Endings::Crlf, "Text", None),
        ["SPACES: 2".to_owned(), "CRLF".to_owned(), "Text".to_owned()]
    );
    let bases = [Path::new("/work")];
    assert_eq!(
        crate::deck::compact_path(Some(Path::new("/work/src/a.rs")), "a.rs", &bases, None),
        "src/a.rs"
    );
    assert_eq!(
        crate::deck::compact_path(Some(Path::new("/work/a.txt")), "a.txt", &bases, None),
        "a.txt"
    );
    assert_eq!(
        crate::deck::compact_path(None, "*scratch*", &bases, None),
        "*scratch*"
    );
    assert_eq!(
        crate::deck::compact_path(
            Some(Path::new("/home/a/x/f.rs")),
            "f.rs",
            &bases,
            Some("/home/a")
        ),
        "~/x/f.rs"
    );
    assert_eq!(
        crate::deck::header_dir(Some(Path::new("/work/src/git/a.cpp")), &bases, None),
        "src/git/"
    );
    assert_eq!(
        crate::deck::header_dir(Some(Path::new("/work/a.txt")), &bases, None),
        ""
    );
    assert_eq!(crate::deck::header_dir(None, &bases, None), "");
    assert_eq!(
        crate::deck::header_dir(Some(Path::new("/home/a/x/f.rs")), &bases, Some("/home/a")),
        "~/x/"
    );
}

#[test]
fn notepad_explainer_uses_real_commands_and_fits() {
    for name in ["set_mode_to_notepad_like", "set_mode_to_original"] {
        assert!(
            fiveed_config::COMMANDS.iter().any(|c| c.name == name),
            "{name} is a real command"
        );
    }
    let width = |s: &str| s.chars().count() as i32 * 6;
    let long = crate::deck::notepad_explainer(10_000, width);
    assert!(long.contains("selection-based"));
    assert!(long.contains("typing replaces the selection"));
    assert!(long.contains("Alt+X"));
    assert!(long.contains("set_mode_to_notepad_like"));
    assert!(long.contains("set_mode_to_original"));
    let short = crate::deck::notepad_explainer(400, width);
    assert!(short.len() < long.len());
    assert!(short.contains("Alt+X"));
    assert!(short.contains("set_mode_to_original"));
    assert!(width(short) <= 400);
}

#[test]
fn rework_palette_metrics_and_faces() {
    let mut e = editor(b"");
    let p = crate::palette::Palette::resolve(&e.theme);
    // Old themes keep their look: the new roles fall back to existing ones.
    assert_eq!(p.panel, p.bar);
    assert_eq!(p.card, p.bar);
    assert_eq!(p.ink2, p.dim);
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    let p = crate::palette::Palette::resolve(&e.theme);
    assert_eq!(p.back, 0xff0a0b0d);
    assert_eq!(p.panel, 0xff121419);
    assert_eq!(p.bar, 0xff121419);
    assert_eq!(p.card, 0xff1b1e24);
    assert_eq!(p.ink, 0xffeaeef3);
    assert_eq!(p.ink2, 0xffa2a8b3);
    assert_eq!(p.accent, 0xffffd772);
    assert_eq!(p.pop, 0xff7ff2c4);
    assert_eq!(p.pop2, 0xffff9e7c);
    assert_eq!(p.comment, 0xff666c77);
    assert_eq!(p.keyword, 0xffc8a5ff);
    assert_eq!(p.str_constant, 0xffffd772);
    assert_eq!(p.int_constant, 0xffff9e7c);
    assert_eq!(p.preproc, 0xff7fc8ff);
    assert_eq!(p.special, 0xffff7d73);
    assert_eq!(p.list_active, [0xff7ff2c4, 0xff223d36]);
    assert_eq!(p.text_cycle(0), Some(0xffffd772));
    assert_eq!(p.text_cycle(1), Some(0xff7ff2c4));
    assert_eq!(p.text_cycle(2), Some(0xff7fc8ff));
    assert_eq!(p.text_cycle(3), Some(0xffff9e7c));
    assert_eq!(e.theme.number("style_shader_fps"), Some(24));

    assert_eq!(crate::metrics::TITLE_H, 46);
    assert_eq!(crate::metrics::TITLE_STRIP_H, crate::metrics::TITLE_H);
    assert_eq!(crate::metrics::FILEBAR_H, 38);
    assert_eq!(crate::metrics::FILE_BAR_H, crate::metrics::FILEBAR_H);
    assert_eq!(crate::metrics::STATUS_H, 32);
    assert_eq!(crate::metrics::STATUS_BAR_H, crate::metrics::STATUS_H);
    assert_eq!(crate::metrics::HINT_BAR_H, 62);
    assert_eq!(crate::metrics::HINT_WAVE_H, 20);
    assert_eq!(crate::metrics::PANE_GAP, 10);
    assert_eq!(crate::metrics::PANE_RADIUS, 18);
    assert_eq!(crate::metrics::FOOTER_H, crate::metrics::HINT_BAR_H);

    use crate::faces::Mood;
    let moods = [
        (Mood::Saved, "Saved"),
        (Mood::Listening, "Listening"),
        (Mood::Thinking, "Thinking"),
        (Mood::Failed, "Failed"),
        (Mood::Idle, "Idle"),
    ];
    for (mood, label) in moods {
        assert_eq!(mood.label(), label);
        for size in [crate::faces::SMALL_PX, crate::faces::NORMAL_PX] {
            let rows = mood.bitmap(size);
            assert_eq!(rows.len() as i32, size);
            assert!(rows.iter().all(|row| row.len() as i32 == size));
        }
    }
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
fn theme_preview_lookup_swatches_and_sample_colors() {
    use crate::menus::{
        SAMPLE_LINES, SampleInk, display_theme_name, hex, preview_swatches, sample_color,
    };
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    let deck = e
        .themes
        .palette_for("theme-command-deck")
        .expect("default theme palette");
    let swatches = preview_swatches(&deck);
    assert_eq!(
        swatches,
        [
            ("ground", 0xff0a0b0d),
            ("raised", 0xff1b1e24),
            ("border", 0xff3a3d43),
            ("muted", 0xff666c77),
            ("mid", 0xffa2a8b3),
            ("ink", 0xffeaeef3),
        ]
    );
    assert_eq!(hex(swatches[0].1), "#0a0b0d");
    assert_eq!(hex(swatches[2].1), "#3a3d43");
    assert_eq!(hex(swatches[5].1), "#eaeef3");
    let navy = e.themes.palette_for("theme-navy").expect("navy palette");
    assert_eq!(navy.back, 0xff0b1025);
    assert_eq!(preview_swatches(&navy)[2], ("border", 0xff292d4e));
    assert!(e.themes.palette_for("theme-missing").is_none());
    assert_eq!(sample_color(&deck, SampleInk::Ink), deck.ink);
    assert_eq!(sample_color(&deck, SampleInk::Comment), deck.comment);
    assert_eq!(sample_color(&deck, SampleInk::Keyword), deck.keyword);
    assert_eq!(sample_color(&deck, SampleInk::Preproc), deck.preproc);
    assert_eq!(sample_color(&deck, SampleInk::Str), deck.str_constant);
    assert_eq!(sample_color(&deck, SampleInk::Int), deck.int_constant);
    assert_eq!(sample_color(&deck, SampleInk::Pop), deck.pop);
    assert_eq!(display_theme_name("theme-navy"), "navy");
    assert_eq!(display_theme_name("navy"), "navy");
    assert!((6..=10).contains(&SAMPLE_LINES.len()));
    assert!(SAMPLE_LINES.iter().all(|line| !line.is_empty()));
}

#[test]
fn theme_lister_rows_carry_swatches_and_current_badge() {
    use crate::menus::{hex, preview_swatches};
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    e.run(ThemeLister).unwrap();
    let q = e.query.as_ref().unwrap();
    let menu = e.menu(q).unwrap();
    assert!(menu.swatches);
    let current = menu
        .rows
        .iter()
        .find(|r| r.text == "theme-command-deck")
        .unwrap();
    assert!(current.current);
    assert_eq!(menus::row_badge(current), "CURRENT");
    assert_eq!(current.swatches.len(), 6);
    let navy = menu.rows.iter().find(|r| r.text == "theme-navy").unwrap();
    assert!(!navy.current);
    assert_eq!(menus::row_badge(navy), "");
    let p = e
        .themes
        .palette_for(&navy.text)
        .expect("selected theme palette");
    assert_eq!(p.back, 0xff0b1025);
    assert_eq!(hex(preview_swatches(&p)[0].1), "#0b1025");
}

#[test]
fn theme_lister_cache_refreshes_when_a_theme_entry_changes() {
    use std::fs;
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("themes");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("theme-command-deck.5ed");
    fs::write(
        &file,
        "defcolor_back = 0xFF010203; defcolor_bar = 0xFF040506;",
    )
    .unwrap();
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![temp.path().to_owned()]));
    e.run(ThemeLister).unwrap();
    let swatch = |e: &Editor| {
        let menu = e.cached_menu(e.query.as_ref().unwrap()).unwrap();
        let row = menu
            .rows
            .iter()
            .find(|r| r.text == "theme-command-deck")
            .unwrap();
        row.swatches[0]
    };
    assert_eq!(swatch(&e), 0xff010203);
    fs::write(
        &file,
        "defcolor_back = 0xFF0A0B0C; defcolor_bar = 0xFF0D0E0F;\n",
    )
    .unwrap();
    assert!(e.refresh_theme());
    assert_eq!(swatch(&e), 0xff0a0b0c);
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
    assert_eq!(deck.ground, 0xff0a0b0d);
    assert_eq!(deck.ink, 0xffffd772);
    assert_eq!(deck.rule, 0x99ffd772);
    assert_eq!(deck.close, 0xffff7d73);
    e.run(ThemeLister).unwrap();
    answer(&mut e, "navy");
    assert!(!e.window_chrome().framed);
}
