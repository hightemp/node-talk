// First-run wizard (T-813, FR-U7): which steps to show and in what order.
// The 0.1.x import step (T-1002) follows the language; Android asks for
// its permissions near the end (T-1102). Update mode and channel follow
// the theme (T-1210, FR-UP4: "off" for air-gapped sites).

export type Step =
	'language' | 'import' | 'name' | 'theme' | 'updates' | 'firewall' | 'android' | 'done';

/** Set to `1` once the wizard is finished or skipped. */
export const ONBOARDED_KEY = 'ui.onboarded';

export function buildSteps(env: { platform: string; legacy?: boolean }): Step[] {
	return [
		'language',
		// 0.1.x data was copied in, or there is some to import.
		...(env.legacy ? (['import'] as const) : []),
		'name',
		'theme',
		'updates',
		// Windows asks to allow the app on the network on first listen.
		...(env.platform === 'windows' ? (['firewall'] as const) : []),
		// Android asks for notifications and background work (T-1102).
		...(env.platform === 'android' ? (['android'] as const) : []),
		'done'
	];
}

/** The neighbouring step, staying on the first / last one. */
export function stepAfter(steps: Step[], current: Step, dir: 1 | -1): Step {
	const i = steps.indexOf(current);
	return steps[Math.min(steps.length - 1, Math.max(0, i + dir))];
}

/** A supported system language worth offering (English is the default). */
export function suggestLocale(system: string | undefined, supported: string[]): string | null {
	const base = system?.toLowerCase().split(/[-_]/)[0];
	return base && base !== 'en' && supported.includes(base) ? base : null;
}
