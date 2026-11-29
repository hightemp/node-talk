import { describe, expect, it } from 'vitest';
import { dateTimeFormat, formatDate } from './format.ts';

describe('dateTimeFormat', () => {
	it('reuses one formatter per locale and options (T-1302)', () => {
		const a = dateTimeFormat('en', { dateStyle: 'medium' });
		expect(dateTimeFormat('en', { dateStyle: 'medium' })).toBe(a);
		expect(dateTimeFormat('ru', { dateStyle: 'medium' })).not.toBe(a);
		expect(dateTimeFormat('en', { dateStyle: 'short' })).not.toBe(a);
	});

	it('formats unix seconds like Intl', () => {
		const opts = { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' } as const;
		expect(formatDate(1_736_900_000, 'en', opts)).toBe(
			new Intl.DateTimeFormat('en', opts).format(1_736_900_000_000)
		);
	});
});
