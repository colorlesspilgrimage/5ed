use super::commits::{path_name, relative_age};
use super::state::START_ACTIONS;
use super::{chord_label, unix_now};
use crate::palette::Palette;
use crate::{ViewContext, chrome, clean_limited};
use fiveed_render::{Rect, Renderer};

fn row_height(r: &Renderer) -> i32 {
    (r.height.max(r.ui_height()) + 14).max(30)
}

fn section_header(
    r: &mut Renderer,
    region: Rect,
    title: &str,
    meta: &str,
    palette: &Palette,
) -> i32 {
    let ui_h = r.ui_height();
    let code_h = r.height;
    r.text(region.x, region.y, title, palette.ink, true);
    let meta = chrome::fit_text(r, meta, (region.w / 2 - 8).max(0), false);
    let meta_w = r.measure(&meta, false);
    if meta_w > 0 && meta_w + 16 < region.w {
        let y = region.y + (ui_h.saturating_sub(code_h)) / 2;
        let color = palette.comment;
        let meta_x = region.x + region.w - meta_w;
        r.text(meta_x, y, &meta, color, false);
    }
    let line_y = region.y + ui_h + 6;
    r.rect(Rect::new(region.x, line_y, region.w, 1), palette.margin);
    line_y + 9
}

/// The theme name shown in the start status strip, sanitized and bounded.
fn theme_label(theme_name: &str) -> String {
    clean_limited(theme_name, 256)
}

fn draw_status(r: &mut Renderer, bar: Rect, theme_name: &str, palette: &Palette) {
    if bar.h <= 0 {
        return;
    }
    let theme_name = theme_label(theme_name);
    r.rect(bar, palette.bar);
    r.rect(Rect::new(bar.x, bar.y, bar.w, 1), palette.margin);
    let inner = Rect::new(bar.x, bar.y + 1, bar.w, (bar.h - 1).max(0));
    let (_, tag_h) = chrome::tag_size(r, "START", chrome::FILLED | chrome::PILL);
    let tag_y = inner.y + (inner.h - tag_h) / 2;
    let tag = chrome::mint_pill(r, bar.x + 12, tag_y, "START", palette.pop);
    let ui_h = r.ui_height();
    let msg_y = inner.y + (inner.h - ui_h) / 2;
    let color = palette.ink2;
    r.text(tag.x + tag.w + 10, msg_y, "no project open", color, true);
    let label = "THEME: ";
    let label_w = r.measure(label, true);
    let name_w = r.measure(&theme_name, false);
    let x = bar.x + bar.w - 12 - label_w - name_w;
    if x > tag.x + tag.w + 60 {
        r.text(x, msg_y, label, palette.comment, true);
        let code_y = inner.y + (inner.h - r.height) / 2;
        r.text(x + label_w, code_y, &theme_name, palette.ink2, false);
    }
}

fn draw_chord(r: &mut Renderer, row: Rect, right: i32, tokens: &[&str], palette: &Palette) {
    let gap = 4;
    let total: i32 = tokens
        .iter()
        .map(|token| chrome::tag_size(r, token, chrome::THIN).0)
        .sum::<i32>()
        + gap * tokens.len().saturating_sub(1) as i32;
    let mut x = right - total;
    for token in tokens {
        let rect =
            chrome::pill_keycap_box(r, row, x, token, palette.hover, palette.card, palette.ink2);
        x = rect.x + rect.w + gap;
    }
}

fn draw_projects(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(
        r,
        region,
        "Recent Projects",
        "j/k select · Enter open",
        palette,
    );
    let ui_h = r.ui_height();
    let code_h = r.height;
    let row_h = row_height(r);
    let rows_fit = ((region.y + region.h - body_y) / row_h).max(0) as usize;
    let recents = &ctx.start.recents;
    if recents.is_empty() {
        let text = chrome::fit_text(
            r,
            "No recent projects yet — open a file with Ctrl+O",
            region.w,
            true,
        );
        r.text(region.x + 2, body_y + 10, &text, palette.ink2, true);
        return;
    }
    if rows_fit == 0 {
        return;
    }
    let selected = ctx.start.selected.min(recents.len().saturating_sub(1));
    let offset = selected.saturating_sub(rows_fit.saturating_sub(1));
    let home = crate::deck::home();
    let now = unix_now();
    for (index, recent) in recents.iter().enumerate().skip(offset).take(rows_fit) {
        let row_y = body_y + (index - offset) as i32 * row_h;
        let row = Rect::new(region.x, row_y, region.w, (row_h - 2).max(12));
        let active = index == selected;
        if active {
            chrome::round_rect(r, row, 10, chrome::alpha(palette.pop, 0.10));
            let bar_h = (row.h - 8).max(4);
            let bar = Rect::new(row.x, row.y + (row.h - bar_h) / 2, 3, bar_h);
            chrome::round_rect(r, bar, 1, palette.pop);
        }
        let dot_y = row.y + (row.h - 6) / 2;
        chrome::round_rect(r, Rect::new(row.x + 13, dot_y, 6, 6), 3, palette.pop);
        let name_x = row.x + 27;
        let name_w = (region.w / 4).clamp(70, 140).min((region.w / 2).max(40));
        let name = chrome::fit_text(r, &path_name(&recent.path), name_w, true);
        let y_ui = row.y + (row.h - ui_h) / 2;
        r.text(name_x, y_ui, &name, palette.ink, true);
        let age = relative_age(now, recent.opened);
        let age_w = r.measure(&age, false);
        let age_x = row.x + row.w - 12 - age_w;
        let path_x = name_x + name_w + 10;
        let path_w = age_x - 10 - path_x;
        let y_code = row.y + (row.h - code_h) / 2;
        if path_w > 8 {
            let shown = clean_limited(
                &crate::deck::tilde(&recent.path.to_string_lossy(), home),
                2048,
            );
            let shown = chrome::fit_text(r, &shown, path_w, false);
            r.text(path_x, y_code, &shown, palette.comment, false);
        }
        r.text(age_x, y_code, &age, palette.comment, false);
    }
}

fn draw_actions(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(r, region, "Actions", "no project open", palette);
    let ui_h = r.ui_height();
    let row_h = row_height(r);
    let bottom = region.y + region.h + 4;
    for (i, (label, cmd)) in START_ACTIONS.iter().enumerate() {
        let row_y = body_y + i as i32 * row_h;
        if row_y + row_h > bottom {
            break;
        }
        let row = Rect::new(region.x, row_y, region.w, (row_h - 2).max(12));
        let fallback;
        let chord: &str = match ctx
            .start
            .action_chords
            .as_ref()
            .and_then(|chords| chords.get(i))
        {
            Some(chord) => chord.as_str(),
            None => {
                fallback = ctx
                    .bindings
                    .key_for("keys_file", *cmd)
                    .map(|(key, mods)| chord_label(&key, mods))
                    .unwrap_or_default();
                &fallback
            }
        };
        let tokens: Vec<&str> = chord.split(' ').filter(|t| !t.is_empty()).collect();
        let chord_w = tokens
            .iter()
            .map(|token| chrome::tag_size(r, token, chrome::THIN).0)
            .sum::<i32>()
            + 4 * tokens.len().saturating_sub(1) as i32;
        let label_w = if tokens.is_empty() {
            region.w - 16
        } else {
            region.w - 16 - chord_w - 16
        };
        let text = chrome::fit_text(r, label, label_w.max(0), true);
        let y_ui = row.y + (row.h - ui_h) / 2;
        r.text(region.x + 8, y_ui, &text, palette.ink2, true);
        if !tokens.is_empty() && chord_w + 20 < region.w {
            draw_chord(r, row, region.x + region.w - 4, &tokens, palette);
        }
    }
}

fn draw_commits(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(
        r,
        region,
        "Recent Commits",
        "across recent repositories",
        palette,
    );
    let ui_h = r.ui_height();
    let code_h = r.height;
    let row_h = row_height(r);
    let head_h = code_h + 12;
    let hash_w = (region.w * 9 / 100).clamp(48, 90).min(region.w / 5);
    let age_w = (region.w * 8 / 100).clamp(48, 84).min(region.w / 6);
    let repo_w = (region.w * 11 / 100).clamp(48, 120).min(region.w / 5);
    let branch_w = (region.w * 20 / 100).clamp(56, 220).min(region.w / 4);
    let summary_w = (region.w - hash_w - age_w - repo_w - branch_w).max(0);
    let x0 = region.x;
    let x1 = x0 + hash_w;
    let x2 = x1 + branch_w;
    let x3 = x2 + summary_w;
    let x5 = region.x + region.w;
    let th_y = body_y;
    let hy = th_y + (head_h - ui_h) / 2;
    let heads = [
        (x0 + 12, (hash_w - 12).max(0), "Commit"),
        (x1 + 10, (branch_w - 12).max(0), "Branch"),
        (x2 + 10, (summary_w - 12).max(0), "Summary"),
        (x3 + 10, (repo_w - 12).max(0), "Repo"),
    ];
    for (x, w, label) in heads {
        if w > 0 {
            let text = chrome::fit_text(r, label, w, true);
            r.text(x, hy, &text, palette.comment, true);
        }
    }
    let age_label = chrome::fit_text(r, "Age", (age_w - 10).max(0), true);
    let age_label_w = r.measure(&age_label, true);
    r.text(x5 - 10 - age_label_w, hy, &age_label, palette.comment, true);
    let rule = Rect::new(region.x, th_y + head_h - 1, region.w, 1);
    r.rect(rule, palette.margin);
    let rows_y = th_y + head_h;
    let commits = &ctx.start.commits;
    if commits.is_empty() {
        let text = chrome::fit_text(
            r,
            "No recent commits — open a project to see its history",
            region.w,
            true,
        );
        let color = palette.ink2;
        r.text(region.x + 12, rows_y + 7, &text, color, true);
        return;
    }
    let rows_fit = ((region.y + region.h - rows_y) / row_h).max(0) as usize;
    for (i, commit) in commits.iter().take(rows_fit).enumerate() {
        let row_y = rows_y + i as i32 * row_h;
        let y_code = row_y + (row_h - code_h) / 2;
        let y_ui = row_y + (row_h - ui_h) / 2;
        if hash_w > 12 {
            let hash = chrome::fit_text(r, &commit.hash, hash_w - 12, false);
            r.text(x0 + 12, y_code, &hash, palette.preproc, false);
        }
        if branch_w > 12 {
            let branch = chrome::fit_text(r, &commit.branch, branch_w - 12, false);
            r.text(x1 + 10, y_code, &branch, palette.accent, false);
        }
        if summary_w > 12 {
            let summary = chrome::fit_text(r, &commit.summary, summary_w - 12, true);
            r.text(x2 + 10, y_ui, &summary, palette.ink2, true);
        }
        if repo_w > 12 {
            let repo = chrome::fit_text(r, &commit.repo, repo_w - 12, false);
            r.text(x3 + 10, y_code, &repo, palette.comment, false);
        }
        let age = chrome::fit_text(r, &commit.age, (age_w - 10).max(0), false);
        let age_w_px = r.measure(&age, false);
        r.text(x5 - 10 - age_w_px, y_code, &age, palette.comment, false);
        if i + 1 < rows_fit && i + 1 < commits.len() {
            let rule = Rect::new(region.x, row_y + row_h - 1, region.w, 1);
            r.rect(rule, chrome::alpha(palette.ink, 0.06));
        }
    }
}

/// Draw the start surface over `area` (the work area between the title strip
/// and the footer/build panel) for one frame.
pub(crate) fn draw(ctx: &ViewContext, r: &mut Renderer, area: Rect, palette: &Palette) {
    let saved = r.clip;
    let screen = area.intersect(saved);
    if screen.w <= 0 || screen.h <= 0 {
        return;
    }
    r.clip = screen;
    let status_h = 30.min(screen.h);
    draw_status(
        r,
        Rect::new(screen.x, screen.y + screen.h - status_h, screen.w, status_h),
        ctx.theme_name,
        palette,
    );
    let content = Rect::new(screen.x, screen.y, screen.w, (screen.h - status_h).max(0));
    let side = ((content.w - 1088) / 2).max(24);
    let inner_x = content.x + side;
    let inner_w = content.w - side * 2;
    if inner_w < 260 || content.h < 140 {
        r.clip = saved;
        return;
    }
    let ui_h = r.ui_height();
    let row_h = row_height(r);
    let header_h = ui_h + 15;
    let gap = if inner_w >= 760 { 48 } else { 24 };
    let top = content.y + 24;

    // Hero: filled 5ED tag, wordmark and the one-line promise.
    let tag = chrome::logo(r, inner_x, top, palette.pop);
    let hero_h = tag.h.max(ui_h);
    let word_x = tag.x + tag.w + 14;
    r.text(word_x, top + (hero_h - ui_h) / 2, "5ed", palette.ink, true);
    let sub_y = top + hero_h + 8;
    let subtitle = chrome::fit_text(
        r,
        "Keyboard-driven code editor with split panels, built-in git, and agent panes.",
        inner_w,
        true,
    );
    r.text(inner_x, sub_y, &subtitle, palette.ink2, true);
    let columns_y = sub_y + ui_h + 26;
    let bottom = content.y + content.h - 16;
    let avail = bottom - columns_y;
    let min_upper = header_h + 5 * row_h;
    let table_head_h = r.height + 12;
    let empty_h = ui_h + 14;
    let commit_count = ctx.start.commits.len();
    let can_show_commits = avail >= min_upper + 24 + header_h + table_head_h + row_h;
    let (upper_h, commits_region) = if can_show_commits {
        let max_rows = ((avail - min_upper - 24 - header_h - table_head_h) / row_h).max(1) as usize;
        let rows = commit_count.min(max_rows).min(6);
        let body_h = if commit_count == 0 {
            empty_h
        } else {
            rows as i32 * row_h
        };
        let commits_h = header_h + table_head_h + body_h;
        let upper = (avail - commits_h - 24).max(0);
        (
            upper,
            Some(Rect::new(
                inner_x,
                columns_y + upper + 24,
                inner_w,
                commits_h,
            )),
        )
    } else {
        (avail.max(0), None)
    };
    let left_w = ((inner_w - gap) as f32 * 1.35 / 2.35).round() as i32;
    let right_w = inner_w - gap - left_w;
    if left_w > 120 && right_w > 90 && upper_h > header_h {
        draw_projects(
            r,
            ctx,
            Rect::new(inner_x, columns_y, left_w, upper_h),
            palette,
        );
        draw_actions(
            r,
            ctx,
            Rect::new(inner_x + left_w + gap, columns_y, right_w, upper_h),
            palette,
        );
    }
    if let Some(region) = commits_region {
        draw_commits(r, ctx, region, palette);
    }
    r.clip = saved;
}

#[cfg(test)]
mod tests {
    use super::theme_label;
    use crate::start::chord_label;

    #[test]
    fn chord_and_theme_labels_drop_controls_and_are_bounded() {
        let chord = chord_label("Bad\x1b[31m\n\u{9b}Key", fiveed_config::CONTROL);
        assert!(!chord.chars().any(char::is_control), "{chord:?}");
        let long = chord_label(&"k".repeat(5000), 0);
        assert!(long.len() <= 160, "{}", long.len());
        let theme = theme_label(&format!("theme\x1b[31m\u{9b}{}", "x".repeat(1000)));
        assert!(!theme.chars().any(char::is_control), "{theme:?}");
        assert!(theme.len() <= 259, "{}", theme.len());
    }
}
