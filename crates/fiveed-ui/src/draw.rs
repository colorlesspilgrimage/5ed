//! Frame orchestrator: palette, layout, panes and chrome in draw order.
use super::*;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};
use fiveed_syntax::Category;

mod bars;
mod build_panel;
pub(super) mod markers;
mod panes;
pub(crate) use panes::rim_framed;

pub(super) fn gutter(numbers: bool, b: &Buffer, cell: i32) -> i32 {
    if numbers {
        (b.line_count().ilog10() as i32 + 1).max(2) * cell + metrics::GUTTER_RULE
    } else {
        metrics::GUTTER_MIN
    }
}
fn keep_visible(top: &mut usize, pos: usize, size: usize) {
    *top = (*top).min(pos).max((pos + 1).saturating_sub(size));
}
pub(super) struct Meter {
    start: std::time::Instant,
    frames: u32,
    fps: u32,
}
impl Meter {
    pub fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
            frames: 0,
            fps: 0,
        }
    }
    fn update(&mut self) -> String {
        self.frames += 1;
        let elapsed = self.start.elapsed().as_secs_f32();
        if elapsed >= 0.5 {
            self.fps = (self.frames as f32 / elapsed).round() as u32;
            self.frames = 0;
            self.start = std::time::Instant::now()
        }
        format!("{} FPS", self.fps)
    }
}

/// One pane's deferred Command Deck file/status bar.
pub(super) type Bar = (usize, Rect, bool, Option<(usize, usize, usize)>);

/// Per-frame drawing state shared by the pane and marker helpers.
pub(super) struct Frame<'a> {
    pub palette: &'a Palette,
    pub deck: bool,
    pub follow: Option<usize>,
    pub query_height: i32,
    pub colors: [(Category, u32); 6],
    pub roundness: i32,
    pub stroke: i32,
    pub cursor_style: cursor::Style,
    pub cursor_shape: u32,
}

impl Editor {
    /// Queue geometry. The application calls Renderer::finish before presenting.
    pub fn draw(&mut self, r: &mut Renderer, w: i32, h: i32) {
        self.prepare_theme(r);
        // Move the resolved palette out for this frame instead of cloning it.
        let palette = self
            .themes
            .palette
            .take()
            .unwrap_or_else(|| Palette::resolve(&self.theme));
        let back = palette.back;
        let margin = palette.margin;
        let cursor_style = cursor::Style::new(&self.theme);
        let cursor_shape = cursor_style.shape;
        let roundness = self.style("cursor_roundness", 0, 100) as i32;
        let stroke = self
            .style("mark_thickness", 1, 16)
            .min((r.cell / 2).max(0) as u32) as i32;
        r.begin(w, h, back);
        let screen = r.clip;
        let base_size = r.current_size();
        r.rect(screen, back);
        let deck = self.chrome_style().is_framed();
        let start_screen = self.start_visible();
        if start_screen {
            self.prepare_start();
        }
        // The framed git panel owns the whole work area: panes are not drawn under it.
        let git_surface = deck && !start_screen && self.git.as_ref().is_some_and(|g| g.focus);
        let footer =
            h - if self.view.hints || self.query.is_some() || !self.session.message.is_empty() {
                metrics::FOOTER_H
            } else {
                0
            };
        let build_height = if self.build.visible {
            (h / metrics::BUILD_DIVISOR).min(metrics::BUILD_MAX_H)
        } else {
            0
        };
        let area = Rect::new(
            0,
            metrics::TITLE_STRIP_H,
            w,
            (footer - build_height - metrics::TITLE_STRIP_H).max(0),
        );
        if deck {
            // Rework frame: panes are rounded cards floating on the ground with a gap.
            r.rect(area, back);
            let work = Rect::new(
                area.x + metrics::WINDOW_PAD,
                area.y + metrics::WINDOW_PAD,
                (area.w - metrics::WINDOW_PAD * 2).max(0),
                (area.h - metrics::WINDOW_PAD * 2).max(0),
            );
            if start_screen || git_surface {
                // The start surface (or the framed git panel) fills the work area; give
                // the active slot the same region so a lister opened over it still has
                // somewhere to draw.
                for pane in &mut self.panes {
                    pane.rect = None;
                }
                self.panes[self.active].rect = Some(work);
            } else {
                self.layout
                    .arrange_gapped(&mut self.panes, work, metrics::PANE_GAP);
            }
        } else {
            self.layout.arrange(&mut self.panes, area);
            r.rect(area, margin);
        }
        let follow = self.agents.destination(self.panes.len());
        let colors = [
            (Category::Comment, palette.comment),
            (Category::LiteralString, palette.str_constant),
            (Category::Keyword, palette.keyword),
            (Category::LiteralInteger, palette.int_constant),
            (Category::LiteralFloat, palette.float_constant),
            (Category::Preprocessor, palette.preproc),
        ];
        self.cursors.frame(self.panes.len());
        let query_height = self.query_bar_height(r);
        self.refresh_indents();
        let frame = Frame {
            palette: &palette,
            deck,
            follow,
            query_height,
            colors,
            roundness,
            stroke,
            cursor_style,
            cursor_shape,
        };
        // Command Deck bars, drawn once the panes no longer borrow the editor.
        // A framed lister replaces its pane inside the pane's slot: skip that
        // pane's rim so the card's margin does not show a ghost frame around it.
        let lister_open =
            self.chrome_style().is_framed() && self.query.as_ref().is_some_and(Query::is_lister);
        let mut bars = vec![];
        {
            let mut ctx = ViewContext {
                files: &self.files,
                panes: &mut self.panes,
                active: self.active,
                view: &self.view,
                session: &mut self.session,
                replay: &self.replay,
                font_size: self.font_size,
                build: &self.build,
                agents: &mut self.agents,
                git: self.git.as_ref(),
                cursors: &mut self.cursors,
                theme: &self.theme,
                start: &self.start,
                bindings: &self.bindings,
                theme_name: &self.themes.current,
            };
            bars::draw_title(&mut ctx, r, w, &palette, deck);
            if start_screen {
                if let Err(e) = r.code_size(base_size) {
                    ctx.session.message = e;
                }
                start::draw(&ctx, r, area, &palette);
            } else if git_surface {
                // The framed git panel draws over the whole work area after the
                // footer; nothing of the panes is painted under it.
                if let Err(e) = r.code_size(base_size) {
                    ctx.session.message = e;
                }
            } else {
                for i in 0..ctx.panes.len() {
                    if let Some(bar) = panes::draw(&mut ctx, i, r, &frame, &mut self.wrap_scratch) {
                        bars.push(bar);
                    }
                }
                if let Err(e) = r.code_size(base_size) {
                    ctx.session.message = e;
                }
                bars::draw_deck_bars(&ctx, r, &bars, follow, &palette);
                r.clip = screen;
                if deck {
                    let covered = lister_open.then_some(ctx.active);
                    panes::finish_framed(r, ctx.panes, ctx.active, covered, &palette, screen);
                }
            }
            build_panel::draw(&ctx, r, w, footer, build_height, screen, &palette);
        }
        bars::draw_footer(self, r, w, h, footer, deck, &palette);
        if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
            let bottom = if deck { footer - build_height } else { footer };
            g.draw(r, w, bottom, &palette, deck)
        }
        self.themes.palette = Some(palette);
    }
}
