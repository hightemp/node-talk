import { describe, expect, it } from 'vitest';
import { ONBOARDED_KEY, buildSteps, stepAfter, suggestLocale } from './onboarding.ts';

describe('onboarding steps', () => {
	it('adds the firewall hint on Windows only', () => {
		expect(buildSteps({ platform: 'linux' })).toEqual([
			'language',
			'name',
			'theme',
			'updates',
			'done'
		]);
		expect(buildSteps({ platform: 'windows' })).toEqual([
			'language',
			'name',
			'theme',
			'updates',
			'firewall',
			'done'
		]);
	});

	it('puts the 0.1.x import right after the language (T-1002)', () => {
		expect(buildSteps({ platform: 'linux', legacy: true })).toEqual([
			'language',
			'import',
			'name',
			'theme',
			'updates',
			'done'
		]);
	});

	it('asks for Android permissions before the end (T-1102)', () => {
		expect(buildSteps({ platform: 'android' })).toEqual([
			'language',
			'name',
			'theme',
			'updates',
			'android',
			'done'
		]);
	});

	it('moves forward and back within bounds', () => {
		const steps = buildSteps({ platform: 'linux' });
		expect(stepAfter(steps, 'language', 1)).toBe('name');
		expect(stepAfter(steps, 'language', -1)).toBe('language');
		expect(stepAfter(steps, 'done', 1)).toBe('done');
		expect(stepAfter(steps, 'theme', -1)).toBe('name');
	});

	it('suggests a supported system language other than English', () => {
		expect(suggestLocale('ru-RU', ['en', 'ru'])).toBe('ru');
		expect(suggestLocale('en-GB', ['en', 'ru'])).toBeNull();
		expect(suggestLocale('de-DE', ['en', 'ru'])).toBeNull();
		expect(suggestLocale(undefined, ['en', 'ru'])).toBeNull();
	});

	it('stores completion under one key', () => {
		expect(ONBOARDED_KEY).toBe('ui.onboarded');
	});
});
