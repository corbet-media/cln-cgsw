# `catalogue` tool (`cgsw-catalogue`)

Renders `web.page` plans using `cgsw`'s section catalogue (`catalogue/<kind>/<name>/`), `platform/` templates (`page.css`, `card.svg`), `contacts.yaml`, and `cgs-convert` (`SvgPng`) for the `1200x630` link-preview PNG card.

## Port

- `cgsw-catalogue facts` prints tool identity, version, supported formats, and catalogue section names as JSON.
- `cgsw-catalogue build --plan <plan.json> --out <dir>` reads `<plan.json>` (rejecting symlinks on `--plan`, `--out`, and outputs), writes files atomically into `<dir>`, and emits:
  - `index.html` — standalone single-file HTML5 page with inlined CSS, embedded data-URI figures, optional Open Graph tags, and optional JSON-LD
  - `twin.md` — Markdown twin
  - `card.png` — 1200x630 preview PNG drawn through `cgs-convert` in the faces the design hands over, with the brand's logo
  - `answers.json` — prebuilt MCP `Answers` (`what`, `apply`, `where`, `contact`, `facts` for project pages; `what`, `sections`, `facts` for general pages)
  - `manifest.json` — host-agnostic serving manifest (files, digests, media types, max-age TTLs, headers, redirects, and prepared answers, with no host, provider, or account)
  - `result.json` — output paths (`primary`: `index.html`, `files`) and `section` marks
