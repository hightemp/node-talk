// First-run wizard (T-813, FR-U7): which steps to show and in what order.
// Update mode (T-1210), 0.1.x import (T-1002) and Android permissions
// (T-1103, T-1107) add their steps here when those features exist.

export type Step = 'language' | 'name' | 'theme' | 'firewall' | 'done';

/** Set to `1` once the wizard is finished or skipped. */
export const ONBOARDED_KEY = 'ui.onboarded';

export function buildSteps(env: { platform: string }): Step[] {
	return [
		'language',
		'name',
		'theme',
		// Windows asks to allow the app on the network on first listen.
		...(env.platform === 'windows' ? (['firewall'] as const) : []),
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
