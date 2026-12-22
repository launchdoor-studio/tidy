# Tidy website

Marketing site for [Tidy](https://github.com/launchdoor-studio/tidy) built with **SvelteKit**, fully **prerendered** for SEO and static hosting.

## Positioning

> A calendar that runs your scripts, too.

## Develop

```bash
cd website
npm install
npm run dev
```

## Build

```bash
npm run build
npm run preview
```

Output is static under `website/build/` (via `@sveltejs/adapter-static`).

## SEO checklist

| Item | Location |
|------|----------|
| Title / description / canonical | `src/routes/+layout.svelte`, `src/lib/seo.ts` |
| Open Graph + Twitter cards | `src/routes/+layout.svelte` |
| JSON-LD (`SoftwareApplication`, FAQ, WebSite) | `src/lib/components/JsonLd.svelte` |
| `robots.txt` | `static/robots.txt` |
| `sitemap.xml` | `static/sitemap.xml` |
| Web manifest | `static/site.webmanifest` |
| Semantic HTML, skip link, FAQ details | `+page.svelte` |

## Turning on the download

The download button stays off until there is a signed build to download.

1. Attach the signed and notarized disk image to a GitHub release tagged `v<version>`.
2. In `src/lib/seo.ts`, set `version` to match and `available` to `true`.
3. Check that the `mac` link there opens the file.

## Deploy

Any static host works:

- **GitHub Pages**: publish `website/build`
- **Cloudflare Pages / Netlify / Vercel**: root `website`, build `npm run build`, output `build`
- **Custom**: serve `build/` over HTTPS with compression enabled (adapter also emits `.gz` / `.br` when supported)
