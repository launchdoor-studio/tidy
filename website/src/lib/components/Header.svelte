<script lang="ts">
	import { release, site } from '$lib/seo';
</script>

<header>
	<div class="wrap bar">
		<a class="brand" href="/" aria-label="Tidy home"><img src="/mascot/logo.webp" width="40" height="40" alt="" />Tidy</a>
		<nav aria-label="Main">
			<a class="wide" href="/#day">How it works</a>
			<a class="wide" href="/#questions">Questions</a>
			<a class="wide" href={site.github}>GitHub</a>
			<a class="btn main" href="/#download">{release.available ? 'Download' : 'Get Tidy'}</a>
		</nav>
	</div>
</header>

<style>
	header { position: sticky; top: 0; z-index: 10; background: color-mix(in srgb, var(--canvas) 90%, transparent); backdrop-filter: blur(12px); }
	.bar { display: flex; align-items: center; justify-content: space-between; height: 4.25rem; }
	.brand { display: flex; align-items: center; gap: 0.55rem; font-size: 1.25rem; font-weight: 700; letter-spacing: -0.02em; text-decoration: none; }
	.brand:hover { color: var(--ink); }
	.brand img { width: 40px; height: 40px; object-fit: contain; }
	nav { display: flex; align-items: center; gap: 1.6rem; font-size: 0.97rem; font-weight: 500; }
	nav a { text-decoration: none; }
	.btn { min-height: 2.5rem; padding: 0.4rem 1rem; border-radius: 0.7rem; }
	@media (max-width: 680px) { .wide { display: none; } }
</style>
