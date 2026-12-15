# Design skills

Agent Skills (SKILL.md format) that Claude Code loads when working in this repo. They give UI/UX design guidance for the 5ed interface: visual direction, critique, design tokens, interaction, UX copy and accessibility.

Each skill is copied unchanged from its source, with its license kept in its folder. The only change is that `ux-writing/docs/figma-integration.md` was left out, because it is about setting up a Figma MCP server, which this project doesn't use.

| Skill | What it's for | Source | License |
|---|---|---|---|
| `frontend-design` | Picking a distinctive visual direction (palette, type, layout, motion) and avoiding generic, templated-looking UI | [anthropics/skills](https://github.com/anthropics/skills/tree/c82f95bc9d46711013adb11f692bcd915f559ce0/skills/frontend-design) | Apache-2.0 (`LICENSE.txt`) |
| `design-critique` | Structured reviews of screens: Nielsen heuristics, UX laws, hierarchy, posture, patterns | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/design-critique) | MIT (`LICENSE`) |
| `design-elevation` | Raising visual quality: color systems, type scales, spacing, grids, references from mature design systems | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/design-elevation) | MIT (`LICENSE`) |
| `design-systems` | Design tokens, component hierarchy, specs and audits | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/design-systems) | MIT (`LICENSE`) |
| `interaction-design` | States, transitions, microinteractions, motion and error prevention | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/interaction-design) | MIT (`LICENSE`) |
| `ux-writing` | Labels, errors, empty states, onboarding and voice | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/ux-writing) | MIT (`LICENSE`) |
| `accessibility-audit` | WCAG checks: contrast, keyboard access, focus, reduced motion | [cuellarfr/design-skills](https://github.com/cuellarfr/design-skills/tree/7e25e66e87f64f9d3dea22198f9e29937e7c48f5/skills/accessibility-audit) | MIT (`LICENSE`) |

## Notes for using them in 5ed

- 5ed draws its own UI in Rust (winit on Wayland, custom renderer), not HTML. The CSS, ARIA, React and npm examples in these skills are illustrations: apply the principle through 5ed's theme, layout and render code instead.
- `accessibility-audit/templates/accessibility-rules-file.md` suggests pasting a rules block into CLAUDE.md or AGENTS.md. Don't do that unless asked.
- `design-elevation/SKILL.md` and its `design-exemplars.md` describe Shopify Polaris slightly differently from `references/polaris-design-system.md`. Trust the reference file.
- Existing 5ed design work lives in `docs/design/command-deck/` and `docs/design/taste/`; read it before proposing a new direction.
