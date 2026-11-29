import { describe, expect, it } from 'vitest';
import { demoSeed } from './api.ts';

describe('demoSeed', () => {
	it('skips the wizard by default and seeds ui.* and i18n.* query parameters', () => {
		expect(demoSeed('?ui.theme_mode=dark&ui.density=compact&i18n.language=ru&other=1')).toEqual(
			{
				'ui.onboarded': '1',
				'ui.theme_mode': 'dark',
				'ui.density': 'compact',
				'i18n.language': 'ru'
			}
		);
	});

	it('keeps the wizard with ?onboarding', () => {
		expect(demoSeed('?onboarding&ui.palette_light=sepia')).toEqual({
			'ui.palette_light': 'sepia'
		});
	});

	it('ignores everything outside ui.* and i18n.*', () => {
		expect(demoSeed('?net.tcp_port=1&legacy=found')).toEqual({ 'ui.onboarded': '1' });
	});
});
