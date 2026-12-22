<script lang="ts">
	import Footer from '$lib/components/Footer.svelte';
	import Header from '$lib/components/Header.svelte';
</script>

<Header />

<main id="main" class="wrap page">
	<h1>Privacy</h1>
	<p class="soft">Last updated 22 December 2026</p>

	<h2>What Tidy collects</h2>
	<p>
		Nothing. Tidy has no account, no cloud service, no analytics and no crash reporting.
	</p>

	<h2>What stays on your computer</h2>
	<p>
		Your calendars, tasks, jobs, attached files, settings and the output of your scripts are kept in
		a folder on your computer. Variables you give a job, such as access tokens, are stored there
		without encryption. Tidy hides their values on screen and leaves them out of backups unless you
		choose to include them.
	</p>

	<h2>What your scripts do</h2>
	<p>
		Jobs run the scripts you choose, with the same access to your computer and the internet that you
		have. Anything a script sends elsewhere is between you and the service it contacts.
	</p>

	<h2>Downloads and support</h2>
	<p>
		The app’s downloads, source code and support issues are hosted by GitHub, which handles your visit
		under its own privacy policy.
	</p>

	<h2>Version 1 from the Mac App Store</h2>
	<p>
		The earlier to-do app had an optional AI assistant. If you still use it with your own API key, it
		sends your conversation and relevant lists to the AI provider you chose. The current version has
		no built-in assistant.
	</p>
</main>

<Footer />
