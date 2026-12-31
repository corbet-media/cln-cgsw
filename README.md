# cgsw: generation, web

**Pages and sites as generated content.** One platform, many generators: a page is a prefab house built from sections of a catalogue, arranged by a meta-design, filled with a few texts and decisions, and checked by a gate before anything is published.

| Part | Lives in | What it is |
|---|---|---|
| Catalogue | `catalogue/<kind>/<name>/` here | One section of a page each: `section.toml` (kind, label, one-line about, the fields it needs), `page.html` (markup only), `section.css` (look tokens only, no literal colours) |
| Field vocabulary | `fields.toml` here | Every field once: `derive` (read by machine), `decide` (a closed choice), `fill` (text by the volume model), with its hard rules |
| Contacts | `contacts.yaml` here, or `contacts.example.yaml` where there is none | The ONE contacts declaration (`header`: phone, mail, place; `social`: channel kind to URL; `project.email` per project, `proj+<project>@<domain>`). Every contact section and the MCP `contact` answer render it; labels and icons of the kinds come from `cdsw` |
| Platform | `crates/` here | Rust: facts, seeded variation, rendering, outputs, MCP answers, the gate, the skill |
| Meta-designs and looks | `cdsw` (design) | Which sections a group of pages takes, in which order, and the uniformity bounds (hue range, chroma, shapes); context and exemplar for the volume model |
| Data | the repository of each site | `site.toml` (toggles, meta per page, pinned design) and `pages/<name>.yaml` (only the decide and fill fields) |

## What a build produces, per page

`index.html` (a top with the navigation and header, a `main` with the other sections, a bottom with the footer), `index.md` (the plain-text twin), `project.json` (the machine form), `mcp/answers.json` (prebuilt MCP answers), `llms.txt`, `robots.txt` (AI crawlers named and admitted), `sitemap.xml`, `card.png` (the 1200 x 630 link preview, drawn by resvg from `platform/card.svg` with the fonts of `platform/fonts/`, from the name, tagline, family and host only, after every gate layer passed, so the same text always gives the same bytes), and the page's own `assets/look.css`. Where the look or the brand names a family there is a file of, the page brings it: its faces cut to the page's characters, in `fonts/` beside the page with `@font-face` rules, unless the design says `web.font-loading = "system-only"`. A family front gets `llms.txt` and an MCP `find` over its projects.

The MCP answers are a superset of the page: `what` (what it is and why use it), `apply` (how to install and use it; steps are served only with a passing proof at the same commit), `where`, `contact`, `facts`.

## The gate (fails closed)

Every layer must pass for a page to be published; any finding refuses it, and the last good version stays in place. A missing tool is a finding: there is no skip flag.

| Layer | What it judges | Tools |
|---|---|---|
| a. form (`cgsw check`) | the page file: missing, unknown or derived fields, lengths, options, item counts, evidence copied verbatim from the README, code spans and versions and links that must come from the README or the facts, project names, forbidden words | none |
| a. output | every output file: placeholders, forbidden words | none |
| a + c. the built page | `cwbq check` on each built host folder, with the design when the order has one. It holds internal links, private strings and secrets (layer a), and the page rendered in a browser (layer c): overflow, content off the screen, empty sections, images, axe-core, console errors, failed requests, the security policy, the design's values. A check `cwbq` could not decide stays open and never passes | `cwbq` (`CGSW_CWBQ`, default `cwbq` on PATH), `CGSW_LEAK_PATTERNS`; `cwbq` finds Chromium, axe-core, `leak-scan` and `gitleaks` itself (its `CWBQ_*` variables) |
| b. classifier | every text a model wrote, six closed yes/no questions (a person, a private detail, tone, a claim beyond the README, the wrong language, hype); only a confident "no" passes. With no classifier the page is HELD | `CGSW_CLASSIFIER`, a command (see `classify.rs` for its protocol) |

A page is judged by the layers in this order, and a layer runs only when the ones before it found nothing. `cgsw build` exits 0 when every page passed, 1 when a page was refused, 3 when no page was refused but some are held for the classifier, 2 when the command itself failed.

`cgsw render --dir DIR` reports only layer c of `cwbq` for one built host folder. `gate/corpus/` holds deliberately bad pages and bad outputs; the test suite requires every one of them to be refused for its own reason. What `cwbq` holds a rendered page to is tested in `cwbq`.

## Commands

```
cgsw facts --site DIR --state DIR                  # read the forge (CGSW_FORGE_TOKEN_FILE)
cgsw prove --site DIR --state DIR [--wrap CMD]     # run each page's proof commands, record exit codes
cgsw check --site DIR --state DIR --design DIR --catalogue DIR --page NAME [--file FILE]
cgsw build --site DIR --state DIR --design DIR --catalogue DIR --out DIR [--metrics FILE]   # CGSW_CWBQ, CGSW_LEAK_PATTERNS, CGSW_CLASSIFIER
cgsw render --dir DIR                              # layer c on one built host folder
cgsw skill --design DIR --catalogue DIR --meta NAME --check CMD            # the volume model's skill
cgsw index --catalogue DIR                         # the catalogue as a top model reads it
cgsw serve --dir DIR --port N [--host NAME]        # local preview: files and POST /mcp
```

## Root generator interface (`web.page`)

Beside whole-site builds (`cgsw build`), `cgsw` also serves the root `cgs` generator contract for individual `web.page` orders (`crates/cgswgen` + `tools/catalogue` binary `cgsw-catalogue`):

- `cgsw declaration` / `cgsw schema [--write | --check | web.page]` / `cgsw run --order <file> --store <dir> --door <cds|bundle.json>`
- Five deterministic outputs per order: standalone single-file `page` (`text/html`), `twin` (`text/markdown`), `card` (`image/png`, 1200x630 via `cgs-convert`), prebuilt `answers` (`application/json`), and host-agnostic `manifest` (`application/json` — file digests, media types, cache TTLs, security headers, redirects, and MCP answers, with no host, provider, or account).
- Faces and logo come with the design. The card is drawn in the page's `look.display-face` (headline) and `look.body-face` (other lines), with no font of the system and none kept here; a family without a file is replaced for the card and told in `adjustments`. The page goes on naming the look's lists. Where the brand entry has a logo, it stands at the card's top right, its square form takes the place of the placeholder mark on the page, and a brand with a wide form only shows that in place of mark and name. A saved answer (`--door <file.json>`) needs its files beside it. Site builds (`cgsw build`) read no design answer and still draw with `platform/fonts/`.
- Pure-Rust gate checks (`w.format`, `w.form`, `w.size`, `w.dimensions`, `w.layout`, `w.contrast`, `w.palette`, `w.brand_text`, `w.marks`) run in code; `w.leak_scan`, `w.secrets` and `w.render` are answered by one `cwbq` run on the page, handed the design the order follows; `w.classifier` asks the classifier. Each records `Unproven` when its tool is absent.

## Serving

`crates/cgswserve` is the Worker: Workers Static Assets hold one folder per host; the Worker picks the folder by the Host header, answers `POST /mcp` with `cgswedge` over the host's prebuilt answers (both MCP eras: the current stateless revision and the older `initialize` revisions), and turns each request into one counter event without personal data. When the Worker has the variable `OTLP_URL` (https only) and the secret `OTLP_TOKEN`, it sends that event as one small OTLP body in `waitUntil`; without both it sends nothing. The counters are `pages.requests` (project, output form, visitor class), `pages.mcp.calls` (project, tool, visitor class) and, per build and written to the file named by `cgsw build --metrics`, `pages.gate.refusals` (layer, reason). Each name needs its cprm row before anything is sent. It builds with `worker-build --release`; `wrangler dev --local --assets DIR` previews it.

`experiments/mcpclient` is the official MCP Rust SDK (`rmcp`) as a client: it lists and calls every tool in modern, legacy and automatic mode.

## Tests

`cargo test --workspace` needs [`cwbq`](https://git.corbet.ch/corbet-web/cln-cwbq) (`CGSW_CWBQ` or on PATH) with what it needs itself: the `leak-scan` of [nixtest](https://git.corbet.ch/corbet-nix/nixtest) (`CWBQ_LEAKSCAN`), the axe-core file (`CWBQ_AXE`), `gitleaks` and `chromium` on PATH.

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception; see `LICENSE` and `REUSE.toml`.
