<script lang="ts">
	import Footer from '$lib/components/Footer.svelte';
	import Header from '$lib/components/Header.svelte';
	import { site } from '$lib/seo';
</script>

<Header />

<main id="main" class="wrap page">
	<h1>Support</h1>
	<p>
		<a href="{site.github}/issues">Open an issue on GitHub</a> and include your macOS version, your Tidy version, what
		you expected and what happened instead. Issues are public, so remove passwords, tokens and
		private file names from anything you paste.
	</p>

	<h2>A job didn’t run</h2>
	<p>
		Check that Tidy is in your menu bar, because quitting it stops the schedule. Then open History
		and select the run to see what the script printed.
	</p>

	<h2>Moving to another computer</h2>
	<p>
		Use Back up in Settings, copy the file across, then choose Restore on the new computer.
		Restoring replaces what is already there. Values of job variables are left out of backups unless
		you choose to include them.
	</p>

	<h2>You bought or downloaded Tidy from the Mac App Store</h2>
	<p>
		That was version 1, the to-do app, and it is no longer sold there. For a billing or refund
		question about it, <a href="https://reportaproblem.apple.com">contact Apple</a>. New versions come
		from this website instead.
	</p>
</main>

<Footer />
