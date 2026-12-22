<script lang="ts">
	import Footer from '$lib/components/Footer.svelte';
	import Header from '$lib/components/Header.svelte';
	import { site } from '$lib/seo';
</script>

<Header />

<main id="main" class="wrap page">
	<h1>Terms</h1>
	<p class="soft">Last updated 22 December 2026</p>

	<h2>Licence</h2>
	<p>
		Tidy is free, open source software under the
		<a href="{site.github}/blob/master/LICENSE">MIT License</a>. Copies of version 1 from the Mac App
		Store remain under the Apple licence they came with.
	</p>

	<h2>Scripts you schedule</h2>
	<p>
		Tidy runs the scripts you give it with your own permissions, including when you are away from your
		computer. You are responsible for what they do, so only schedule scripts you trust. If you let an AI
		agent use the command line, check what it has scheduled.
	</p>

	<h2>Other services</h2>
	<p>
		If your scripts or tasks involve another service, that service’s own terms apply.
	</p>

	<h2>No warranty</h2>
	<p>
		Tidy is provided as is, without warranty, as the MIT License sets out. Jobs and reminders can be
		late or missed, for example when your computer is off, so don’t rely on Tidy where that could cause
		harm.
	</p>
</main>

<Footer />
