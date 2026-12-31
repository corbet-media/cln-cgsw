# Typical mistakes with standalone web pages

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. Host, provider, or account leakage into manifest or page
- **what goes wrong**: `manifest.json` or standalone `index.html` embeds host names, provider/account IDs, Cloudflare/Netlify/Vercel domains, or uninlined external stylesheets/scripts.
- **how to spot it**: Inspect `manifest.json` `files[]`, `redirects[]`, and `answers` plus `<link>` / `<script>` tags in `index.html` for host/provider tokens or remote fetches.
- **what to do**: Keep `manifest.json` strictly host-agnostic (paths, SHA-256 digests, media types, cache TTLs, security headers, relative redirects, and public answers), inline all CSS and figure artwork, and allow `<script>` only for `application/ld+json` when `zero-js` is set.

## 2. Low contrast, missing accent ink, or broken dark-mode tokens
- **what goes wrong**: Dark banners get unreadable body ink instead of `look.accent-ink`, dark `data-theme="dark"` overrides fall back to light ground, or `border-width = 0` gets overridden to `1px`.
- **how to spot it**: Check computed contrast ratios for `--fg`/`--bg`, `--accent-text`/`--accent`, and `.s-banner` in both `:root[data-theme="light"]` and `:root[data-theme="dark"]`, and inspect `--border-w`.
- **what to do**: Emit explicit light and dark custom-property blocks honouring `look.accent-ink` and `look.border-width` (`>= 0`), and verify contrast in `w.contrast` against the emitted HTML CSS tokens.

## 3. Nested landmarks, missing section marks, or broken fragment links
- **what goes wrong**: Catalogue `<header>`/`<footer>` templates are nested inside outer `<header>`/`<footer>` elements, section IDs collide with `<main id="section">`, or `<nav>` links point to `#id` anchors absent from the DOM.
- **how to spot it**: Parse the HTML DOM for nested `header`/`footer` landmarks, duplicate `id` attributes, and every `href="#..."` and declared `Place` mark target.
- **what to do**: Emit catalogue `<header>` and `<footer>` templates at top level instead of wrapping them, reject `sections[].id == "section"`, and emit `Place` marks only for rendered `id` anchors.

## 4. Hype words, leftover markers, or source text leaked into answers
- **what goes wrong**: Template placeholders (`{{`, `TODO`, `NaN`), banned hype words (`magic`, `revolutionary`, `seamless`), unexpanded brand display names/slogans, or raw `project.readme` / `project.forbid` fields appear in served HTML or `answers.json`/`manifest.json`.
- **how to spot it**: Search visible HTML/Markdown text for `gate::FORBID` words and placeholder markers, check `brand.display-name` and `brand.slogan`, and inspect `answers.json` for `readme` or `forbid`.
- **what to do**: Strip `readme` and `forbid` from `answers.json`/`manifest.json`, pass full page/project copy to `CGSW_CLASSIFIER`, and fail `w.form` / `w.brand_text` on any hit.

## 5. Missing card bounds fit or ignored `cds` fields
- **what goes wrong**: Wide titles clip past the 1200x630 PNG card right edge or clip tagline lines silently, or derived `cds` fields disappear without being named in `notFollowed`.
- **how to spot it**: Inspect `card.png` at 1200x630 for wrapping/clipping and compare non-default `cds` fields against `uses.toml` and `CreationInfo.notFollowed`.
- **what to do**: Measure card title/tagline fit across font sizes before rasterizing via `cgs-convert` (refusing when too wide), and list every unfollowed `cds` field accurately via `uses.toml`.
