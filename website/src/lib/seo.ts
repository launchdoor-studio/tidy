export const site = {
	name: 'Tidy',
	title: 'Tidy: a calendar that runs your scripts, too',
	description:
		'Tidy puts your own tasks and your scheduled scripts on one calendar. Everything stays on your computer, and a command line lets AI agents fill it in for you.',
	url: 'https://tidy.launchdoor.studio',
	locale: 'en_US',
	github: 'https://github.com/launchdoor-studio/tidy'
} as const;

const version = '2.0.0';

/**
 * The direct download. Set `available` to true once the signed and notarized disk image
 * is attached to the GitHub release; every button and the structured data follow it.
 */
export const release = {
	available: false as boolean,
	version,
	mac: `${site.github}/releases/download/v${version}/Tidy_${version}_aarch64.dmg`,
	needs: 'macOS 12 or later on a Mac with Apple silicon'
};

export const faqs = [
	{
		q: 'Does Tidy need to be open for jobs to run?',
		a: 'It needs to be running, but the window can be closed. Tidy stays in the menu bar and keeps the schedule going until you quit it. You can also have it start when you log in.'
	},
	{
		q: 'What happens if my computer was asleep?',
		a: 'A missed job runs once when your computer wakes, as long as it is less than an hour late. You can change that for each job, including skipping missed runs altogether.'
	},
	{
		q: 'Which scripts can it run?',
		a: 'Python, shell, PowerShell, JavaScript and any program you can start from a terminal. The language has to be installed on your computer.'
	},
	{
		q: 'Does Tidy post to Instagram or YouTube for me?',
		a: 'Not by itself. It keeps the video, caption and checklist together and reminds you when it is time to post. If you have a script that posts, Tidy can run it on schedule.'
	},
	{
		q: 'Do I need an account?',
		a: 'No. There is no sign-up and no cloud service. Your calendar is a database file on your own computer.'
	},
	{
		q: 'I used the old Tidy to-do app. Can I bring my lists?',
		a: 'Yes. If Tidy finds the old app’s data, Settings offers to import it. Your lists become calendars, and the original data is left unchanged.'
	},
	{
		q: 'Is there a Windows or Linux version?',
		a: 'Both are planned, but neither is ready to download yet.'
	}
];

export function absoluteUrl(path = ''): string {
	return site.url + (path && !path.startsWith('/') ? `/${path}` : path);
}
