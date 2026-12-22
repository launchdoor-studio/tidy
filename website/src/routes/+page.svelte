<script lang="ts">
	import { onMount } from 'svelte';
	import Footer from '$lib/components/Footer.svelte';
	import Header from '$lib/components/Header.svelte';
	import JsonLd from '$lib/components/JsonLd.svelte';
	import { faqs, release, site } from '$lib/seo';

	// The raccoon keeps time as you scroll through the day, as it does in the app.
	const day = [
		{ at: 480, pose: 'working' },
		{ at: 630, pose: 'approve' },
		{ at: 1080, pose: 'alert' },
		{ at: 1200, pose: 'failed' }
	];
	let list: HTMLElement;
	let minute = $state(480);
	const pose = $derived(day.findLast((d) => minute >= d.at - 20)!.pose);
	const clock = $derived(
		`${Math.floor((minute + 720) / 60) % 12 || 12}:${String(minute % 60).padStart(2, '0')} ${minute < 720 ? 'am' : 'pm'}`
	);

	onMount(() => {
		let frame = 0;
		const measure = () => {
			frame = 0;
			const line = innerHeight * 0.42;
			const tops = [...list.children].map((e) => e.getBoundingClientRect().top - line);
			let i = tops.findLastIndex((t) => t <= 0);
			if (i < 0) minute = day[0].at;
			else if (i === day.length - 1) minute = day[i].at;
			else {
				const part = -tops[i] / (tops[i + 1] - tops[i]);
				// Whole five-minute steps keep the clock readable while scrolling.
				minute = Math.round((day[i].at + part * (day[i + 1].at - day[i].at)) / 5) * 5;
			}
		};
		const queue = () => (frame ||= requestAnimationFrame(measure));
		measure();
		addEventListener('scroll', queue, { passive: true });
		addEventListener('resize', queue);
		return () => {
			cancelAnimationFrame(frame);
			removeEventListener('scroll', queue);
			removeEventListener('resize', queue);
		};
	});

	const details = [
		['Repeats', 'Every weekday, every two hours, the last Friday of the month. Change one, the rest, or all of them.'],
		['Retries and time limits', 'Try a flaky script again after a pause, and stop one that hangs.'],
		['Sleep and restarts', 'A job missed while your computer slept runs once when it wakes, if it isn’t too late.'],
		['Several calendars', 'Give each project a colour, and hide the ones you aren’t working on.'],
		['Timezones', 'Schedule in one timezone and see the hours for others alongside it.'],
		['Backups', 'Save events, files and history to one file, and restore it on another computer.']
	];
</script>

<JsonLd />
<Header />

<main id="main">
	<section class="wrap hero">
		<h1>A calendar that runs your scripts, too</h1>
		<div class="intro">
			<p>
				Put the things you do and the things your computer does on one timeline. Tidy reminds you about
				yours, runs its own, and keeps it all on your machine.
			</p>
			<div class="actions">
				{#if release.available}
					<a class="btn main" href={release.mac}>Download for Mac</a>
				{:else}
					<a class="btn main" href="#download">Get Tidy for Mac</a>
				{/if}
				<a class="btn" href="#day">See a day with it</a>
			</div>
		</div>
		<figure class="window">
			<span class="lights" aria-hidden="true"><i></i><i></i><i></i></span>
			<img src="/shots/week.webp" width="2360" height="1480" fetchpriority="high"
				alt="Tidy’s week view. Tasks and scheduled scripts share the same days, and a raccoon sits beside the line marking the current time." />
		</figure>
	</section>

	<section id="day" class="wrap day" aria-labelledby="day-title">
		<h2 id="day-title">One day, both kinds of work</h2>
		<div class="timeline">
			<div class="now" aria-hidden="true">
				<img src="/mascot/{pose}.webp" width="96" height="96" alt="" />
				<span>{clock}</span>
			</div>
			<div class="events" bind:this={list}>
				<article>
					<div class="copy">
						<h3><span class="glyph job"></span>8 am: a script runs itself</h3>
						<p>
							A job is any script or program on your computer: Python, shell, PowerShell, JavaScript or a
							compiled tool. Tidy starts it on time and saves everything it prints.
						</p>
					</div>
					<div class="log">
						<p><b>Publish queued posts</b><span class="ok">Finished</span></p>
						<pre>Publishing post 1 of 3
Publishing post 2 of 3
Publishing post 3 of 3
Done. 3 posts live.</pre>
					</div>
				</article>

				<article>
					<div class="copy">
						<h3>10:30 am: your agent fills the calendar</h3>
						<p>
							Everything in the app also works from the command line. Ask Codex, Claude or your own script to line
							up a post, and it can attach the video, caption and checklist in one go. Running
							<code>tidyctl guide</code> teaches it how.
						</p>
					</div>
					<div class="log">
						<pre><span class="dim">$</span> tidyctl add "Post reel: studio tour" \
    --calendar Studio --at "thu 18:00" \
    --attach studio-tour.mp4 \
    --copy caption=@caption.txt \
    --check "Upload reel" \
    --check "Paste caption"</pre>
					</div>
				</article>

				<article>
					<div class="copy">
						<h3><span class="glyph task"></span>6 pm: it’s your turn</h3>
						<p>
							A task is something only you can do. When the reminder comes, the video, the caption and the steps are
							already there. Copy, post, tick it off, or snooze it for later.
						</p>
					</div>
					<img class="panel" src="/shots/task.webp" width="724" height="1192" loading="lazy"
						alt="A task called Post reel: studio tour, with a four-step checklist, an attached video and a caption with a Copy button." />
				</article>

				<article>
					<div class="copy">
						<h3><span class="glyph job"></span>8 pm: something breaks, and you hear about it</h3>
						<p>
							When a job fails you get a notification with the reason, and the output is waiting in History. The
							raccoon can sit on your desktop and tell you, too.
						</p>
					</div>
					<div class="log">
						<p><b>Back up shop</b><span class="bad">Failed</span></p>
						<pre>Uploading site.tar.gz
Error: token expired</pre>
					</div>
				</article>
			</div>
		</div>
	</section>

	<section class="wrap details" aria-labelledby="details-title">
		<h2 id="details-title">The parts you’d otherwise script yourself</h2>
		<dl>
			{#each details as [name, text]}
				<div><dt>{name}</dt><dd>{text}</dd></div>
			{/each}
		</dl>
	</section>

	<section id="download" class="download" aria-labelledby="download-title">
		<div class="wrap">
			<div>
				<h2 id="download-title">Tidy for Mac</h2>
				{#if release.available}
					<p>Free and open source. Version {release.version} needs {release.needs}.</p>
					<div class="actions">
						<a class="btn main" href={release.mac}>Download for Mac</a>
						<a class="btn ghost" href={site.github}>View the source</a>
					</div>
				{:else}
					<p>
						The download isn’t ready yet. It will be free and open source, for {release.needs}. Until then you can
						follow along or build it yourself on GitHub.
					</p>
					<div class="actions"><a class="btn main" href={site.github}>View Tidy on GitHub</a></div>
				{/if}
			</div>
			<img src="/mascot/logo.webp" width="260" height="260" loading="lazy" alt="Tidy’s raccoon holding a mint green calendar" />
		</div>
	</section>

	<section id="questions" class="wrap questions" aria-labelledby="questions-title">
		<h2 id="questions-title">Questions</h2>
		<div>
			{#each faqs as { q, a }}
				<details><summary>{q}</summary><p>{a}</p></details>
			{/each}
		</div>
	</section>
</main>

<Footer />

<style>
	.hero { padding-block: clamp(2.5rem, 6vw, 5rem) clamp(4rem, 9vw, 7rem); }
	h1 { max-width: 13em; }
	.intro { display: flex; flex-wrap: wrap; align-items: end; justify-content: space-between; gap: 1.5rem 3rem; margin: 1.5rem 0 clamp(2.25rem, 5vw, 3.5rem); }
	.intro p { flex: 1 1 22rem; max-width: 35rem; font-size: 1.2rem; line-height: 1.55; color: var(--soft); }
	.actions { display: flex; flex-wrap: wrap; gap: 0.7rem; }

	.window { position: relative; overflow: hidden; border-radius: clamp(0.6rem, 1.4vw, 1.1rem); box-shadow: 0 0 0 1px #0b17362b, var(--shadow); background: var(--canvas); }
	.lights { position: absolute; left: 1.6%; top: 2.9%; display: flex; gap: 0.7cqw; }
	.window { container-type: inline-size; }
	.lights i { width: 1.05cqw; height: 1.05cqw; border-radius: 50%; background: #ff5f57; }
	.lights i:nth-child(2) { background: #febc2e; }
	.lights i:nth-child(3) { background: #28c840; }

	.day > h2 { max-width: 15em; margin-bottom: clamp(2rem, 5vw, 3.5rem); }
	.timeline { display: grid; grid-template-columns: 7rem minmax(0, 1fr); }
	.now { position: sticky; top: calc(42vh - 5.6rem); align-self: start; width: 6.25rem; padding-bottom: 0.35rem; border-bottom: 2.5px solid var(--coral); text-align: right; }
	.now img { width: 96px; height: 96px; object-fit: contain; }
	.now span { font-weight: 700; color: var(--coral); font-variant-numeric: tabular-nums; white-space: nowrap; }
	.events { border-left: 1px solid var(--line); }
	article { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr); gap: 1.5rem clamp(1.5rem, 4vw, 3.5rem); align-items: start; min-height: 19rem; padding: 1.75rem 0 clamp(3rem, 7vw, 5rem) clamp(1.25rem, 3vw, 2.5rem); border-top: 1px solid var(--line); }
	article h3 { display: flex; gap: 0.6rem; font-size: 1.4rem; line-height: 1.25; margin-bottom: 0.7rem; }
	.copy p { color: var(--soft); max-width: 30rem; }
	code { font: 0.9em var(--mono); color: var(--ink); }
	/* The app's own signs: a circle is something you do, a square is something Tidy runs. */
	.glyph { flex: none; width: 1.15rem; height: 1.15rem; margin-top: 0.3rem; }
	.glyph.task { border: 2.5px solid var(--violet); border-radius: 50%; }
	.glyph.job { border-radius: 0.3rem; background: var(--violet) url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'%3E%3Cpath d='M3.6 2.6v4.8L7.4 5z' fill='%23fff'/%3E%3C/svg%3E") center / contain; }

	.log { border-radius: 0.9rem; background: var(--navy); color: #dfe6f7; padding: 1.1rem 1.25rem; overflow: hidden; }
	.log p { display: flex; justify-content: space-between; gap: 1rem; margin-bottom: 0.7rem; }
	.log b { font-weight: 600; }
	.log pre { margin: 0; overflow-x: auto; font: 0.88rem/1.75 var(--mono); }
	.ok { color: var(--mint); }
	.bad { color: #ff9080; }
	.dim { color: #8e9abd; }
	.panel { width: min(100%, 21rem); border-radius: 0.9rem; box-shadow: var(--shadow); }

	.details { padding-block: clamp(3rem, 7vw, 5.5rem) clamp(4rem, 9vw, 7rem); }
	.details h2 { max-width: 15em; }
	dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 19rem), 1fr)); gap: 2rem 3rem; margin-top: 2.25rem; }
	dt { font-weight: 650; }
	dd { color: var(--soft); max-width: 24rem; }

	.download { background: var(--navy); color: #fff; }
	.download .wrap { display: flex; align-items: center; justify-content: space-between; gap: 2rem; padding-block: clamp(3rem, 7vw, 5rem); }
	.download p { max-width: 33rem; margin: 0.9rem 0 1.6rem; color: #c3cde6; font-size: 1.12rem; }
	.download img { width: clamp(8rem, 24vw, 16rem); filter: drop-shadow(0 0 1.5px #fff) drop-shadow(0 0 1.5px #fff); }
	.download .main { box-shadow: none; }
	.ghost { background: none; box-shadow: inset 0 0 0 1.5px #52618f; }
	.ghost:hover { color: #fff; background: #ffffff14; }
	.download :focus-visible { outline-color: var(--mint); }

	.questions { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 2fr); gap: 1.5rem 3rem; padding-block: clamp(4rem, 9vw, 7rem); }
	details { border-top: 1px solid var(--line); }
	details:last-child { border-bottom: 1px solid var(--line); }
	summary { display: flex; justify-content: space-between; gap: 1rem; padding: 1.05rem 0; font-weight: 600; cursor: pointer; list-style: none; }
	summary::-webkit-details-marker { display: none; }
	summary::after { content: '+'; color: var(--soft); font-weight: 400; font-size: 1.35rem; line-height: 1.2; transition: transform 0.3s var(--spring); }
	details[open] summary::after { transform: rotate(45deg); }
	details p { max-width: 38rem; padding-bottom: 1.25rem; color: var(--soft); }

	@media (max-width: 820px) {
		article { grid-template-columns: minmax(0, 1fr); min-height: 0; }
		.questions { grid-template-columns: minmax(0, 1fr); }
	}
	@media (max-width: 560px) {
		.timeline { grid-template-columns: 3.9rem minmax(0, 1fr); }
		.now { width: 3.6rem; }
		.now img { width: 56px; height: 56px; }
		.now span { font-size: 0.78rem; }
		.now { top: calc(42vh - 4rem); }
		.download .wrap { flex-direction: column-reverse; align-items: start; }
	}
</style>
