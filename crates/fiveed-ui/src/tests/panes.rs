use super::*;

#[test]
fn splits_keep_independent_views_and_fill_the_parent() {
    use fiveed_render::Rect;
    let mut e = editor(b"one\ntwo\nthree");
    e.run(SeekEndOfLine).unwrap();
    e.run(OpenPanelHsplit).unwrap();
    e.run(ChangeActivePanel).unwrap();
    e.run(GotoEndOfFile).unwrap();
    e.run(OpenPanelVsplit).unwrap();
    let area = Rect::new(0, 43, 1001, 603);
    e.layout.arrange(&mut e.panes, area);
    assert_eq!(e.panel_at(1, 42), None);
    assert_eq!(e.panel_at(2, 43), Some(0));
    assert_eq!(e.panel_at(249, 344), Some(1));
    assert_eq!(e.panel_at(250, 344), Some(2));
    assert_eq!(e.panel_at(1000, 645), Some(3));
    assert_eq!(
        e.panes
            .iter()
            .map(|p| {
                let r = p.rect.unwrap();
                r.w * r.h
            })
            .sum::<i32>(),
        area.w * area.h
    );
    e.run(ChangeActivePanelBackwards).unwrap();
    assert_eq!(cursor(&e), 3);
    e.run(ClosePanel).unwrap();
    assert_eq!(cursor(&e), 13);
    assert_eq!(e.panes.len(), 3);
    e.layout.arrange(&mut e.panes, area);
    assert_eq!(e.panel_at(250, 43), Some(1));
    e.run(SwapPanels).unwrap();
    assert_eq!(cursor(&e), 13);
    assert_eq!(e.active, 1);
    e.run(ChangeActivePanel).unwrap();
    assert_eq!(e.file().label, "*messages*");
}

#[test]
fn split_limit_and_last_panel_are_stable() {
    let mut e = editor(b"a");
    for i in 2..layout::LIMIT {
        e.run(if i % 2 == 0 {
            OpenPanelHsplit
        } else {
            OpenPanelVsplit
        })
        .unwrap()
    }
    assert!(e.run(OpenPanelHsplit).is_err());
    for _ in 0..layout::LIMIT {
        e.run(ClosePanel).unwrap()
    }
    assert_eq!(e.panes.len(), 1);
    e.run(ViewBufferOtherPanel).unwrap();
    assert_eq!(e.panes.len(), 2);
    assert_eq!(e.panes[1].file, e.panes[0].file);
}

#[test]
fn pointer_scroll_and_click_target_the_nested_pane() {
    let mut e = editor(b"one\ntwo\nthree");
    e.run(OpenPanelHsplit).unwrap();
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 43, 1024, 640));
    e.wheel(150, 450, -1);
    assert_eq!(e.panes[0].top, 0);
    assert_eq!(e.panes[1].top, 1);
    e.click(60, 407, 10, 20);
    assert_eq!(e.active, 1);
    assert_eq!(cursor(&e), 4);
    e.input("B", ALT, None);
    assert!(e.panes[1].hide_bar);
    assert!(!e.panes[0].hide_bar)
}

#[test]
fn drag_nested_dividers_without_changing_focus_or_text() {
    let mut e = editor(b"abcdef");
    e.run(OpenPanelHsplit).unwrap();
    let rect = fiveed_render::Rect::new(0, 40, 1000, 600);
    e.layout.arrange(&mut e.panes, rect);
    assert_eq!(e.divider_direction(222, 339), Some(false));
    e.click(222, 339, 10, 20);
    assert!(e.drag(222, 189, 10, 20));
    e.end_drag();
    e.layout.arrange(&mut e.panes, rect);
    assert_eq!(e.panes[1].rect.unwrap().y, 190);
    assert_eq!(e.divider_direction(500, 350), Some(true));
    e.click(500, 350, 10, 20);
    e.drag(750, 350, 10, 20);
    e.end_drag();
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 40, 800, 400));
    assert_eq!(e.panes[0].rect.unwrap().w, 600);
    assert_eq!(e.panes[1].rect.unwrap().h, 300);
    assert_eq!(e.active, 0);
    assert_eq!(cursor(&e), 0);
    assert!(e.file().views[0].mark.is_none());
    assert!(!e.drag(0, 0, 10, 20));
    e.run(CommandLister).unwrap();
    assert_eq!(e.divider_direction(600, 60), None);
}

#[test]
fn scrollbar_tracks_the_visible_range_and_releases() {
    let mut e = editor(&b"test\n".repeat(99));
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 0, 1000, 471));
    e.panes[0].metrics = Some((10, 20));
    e.run(ShowScrollbar).unwrap();
    e.click(490, 50, 10, 20);
    assert!(e.drag(490, 500, 10, 20));
    assert_eq!(e.panes[0].top, 80);
    assert_eq!(cursor(&e), 0);
    e.end_drag();
    assert!(!e.drag(490, 60, 10, 20));
    e.run(HideScrollbar).unwrap();
    assert!(e.panes[0].scrollbar(100).is_none());
}

#[test]
fn file_zoom_is_independent_and_pointer_hits_use_pane_metrics() {
    let mut e = editor(b"abcdef");
    e.run(SetFaceSize).unwrap();
    answer(&mut e, "16");
    e.run(SetFaceSizeThisBuffer).unwrap();
    answer(&mut e, "24");
    e.run(IncreaseFaceSize).unwrap();
    assert_eq!(e.file().font_size, Some(25));
    assert_eq!(e.font_size, 16);
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 0, 800, 480));
    e.panes[0].metrics = Some((16, 24));
    e.click(98, 55, 8, 12);
    assert_eq!(cursor(&e), 2);
    e.end_drag();
    e.run(ChangeActivePanel).unwrap();
    e.run(DecreaseFaceSize).unwrap();
    assert_eq!(e.font_size, 15);
    assert_eq!(e.files[0].font_size, Some(25));
    e.run(ToggleFpsMeter).unwrap();
    assert!(e.animation_period(std::time::Duration::ZERO).is_some());
    e.run(ToggleFpsMeter).unwrap();
    assert!(e.animation_period(std::time::Duration::ZERO).is_none());
}
