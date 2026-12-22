<script lang="ts">
	import { site } from '$lib/seo';
</script>

<footer>
	<div class="wrap">
		<p>© {new Date().getFullYear()} Launchdoor Studio</p>
		<nav aria-label="Footer">
			<a href="/support">Support</a>
			<a href="/privacy">Privacy</a>
			<a href="/terms">Terms</a>
			<a href={site.github}>GitHub</a>
		</nav>
	</div>
</footer>

<style>
	footer { border-top: 1px solid var(--line); padding-block: 1.75rem; color: var(--soft); font-size: 0.95rem; }
	.wrap { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0.75rem 2rem; }
	nav { display: flex; flex-wrap: wrap; gap: 0.5rem 1.5rem; }
	a { text-decoration: none; }
	a:hover { text-decoration: underline; }
</style>
