---
name: cgsw
description: Build standalone web pages (`web.page`) with `cgsw` (`catalogue` tool port, `cds` design entries across 9 categories, contracted text/image/graphic parts, standalone HTML, Markdown twin, 1200x630 PNG card via `cgs-convert`, MCP answers, and host-agnostic serving manifest).
---

# cgsw: standalone web pages (`web.page`)

1. **Look at `works/` first.** Run `cgsw list --store .` and `cgsw find --store . <words>` to see past web pages and `works/<name>/notes.md`. Where derived `cds` entry fields disagree with the person's verbatim `words`, the person's words win.
2. **Code plans; `catalogue` (`cgsw-catalogue`) renders.** Identical orders and descriptions produce identical HTML, Markdown twin, 1200x630 PNG card (`cgs-convert`), prebuilt MCP answers, and host-agnostic serving manifest (`manifest.json` — zero host, provider, or account names). Whole-site builds keep using `cgsw build --site ...` unchanged.

## Kind & borders

| Use `cgsw` (`web.page`) when | Does not belong here |
|---|---|
| Output is a single-page standalone HTML document paired with Markdown twin, preview card, MCP answers, and host-agnostic manifest (`section` marks) | Multi-page blog series (`cgsb`), slide decks (`cgsd`), Markdown reports (`cgsr`), interactive demo recordings (`cgsu`), multi-step journeys (`cgsj`) |

## Brief, `cds`, parts, and `rough`

- **Schema**: `schema/web.page.brief.json` (`cgsw schema web.page`).
- **Mandatory fields**: `title` (or `project.name`), `rights` (`holder`, SPDX `license`, `territories`, `audience`), plus content in `sections`, `catalogue`, `project`, or `hero` (or `"rough": true` on the order).
- **`cds` categories (`uses.toml`)**: Pass `entries` across `brand`, `look`, `web`, `ui`, `motion`, `journey`, `image`, `graphic`, `tone`. Without entries, `cgsw` falls back to `cgsw-neutral-light` (960px content measure, light polarity `#ffffff`/`#0b0f17`/`#1877f2`, AA 4.5 contrast). Unfollowed fields are reported in `notFollowed`.
- **Contracted parts (`make.parts`)**: Attach `shortPart` (`text.short`), `textPart` (`text.passage`), `imagePart` (`image.picture`), or `graphicPart` (`graphic.chart`, `graphic.diagram`, `graphic.icon`, `graphic.card`, `graphic.markup`). Pass description names (`entries`), never retellings.
- **Checks**: Pure-Rust gate checks (`w.format`, `w.form`, `w.size`, `w.dimensions`, `w.layout`, `w.contrast`, `w.palette`, `w.brand_text`, `w.marks`) run unconditionally; `w.leak_scan`, `w.secrets` and `w.render` come from one `cwbq` run (`CGSW_CWBQ` or `cwbq` on PATH) and `w.classifier` from `CGSW_CLASSIFIER`; each reports `Unproven` when its tool is absent.
- **Rough wholes**: Set `"rough": true` on the order for a structural skeleton with `section` marks without spending. Never mark a rough version finished (`latest` stays clean).
