<script lang="ts">
	import { absoluteUrl, faqs, release, site } from '$lib/seo';

	const graph = {
		'@context': 'https://schema.org',
		'@graph': [
			{
				'@type': 'SoftwareApplication',
				name: site.name,
				applicationCategory: 'ProductivityApplication',
				operatingSystem: 'macOS',
				description: site.description,
				url: site.url,
				image: absoluteUrl('/og.png'),
				license: 'https://opensource.org/licenses/MIT',
				...(release.available && {
					softwareVersion: release.version,
					downloadUrl: release.mac,
					offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }
				})
			},
			{ '@type': 'WebSite', name: site.name, url: site.url, description: site.description, inLanguage: 'en' },
			{
				'@type': 'FAQPage',
				mainEntity: faqs.map(({ q, a }) => ({
					'@type': 'Question',
					name: q,
					acceptedAnswer: { '@type': 'Answer', text: a }
				}))
			}
		]
	};
</script>

<svelte:head>
	{@html `<script type="application/ld+json">${JSON.stringify(graph)}</script>`}
</svelte:head>
