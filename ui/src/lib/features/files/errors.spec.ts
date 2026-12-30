import { describe, expect, it } from 'vitest';
import { ApiErrorException } from '#lib/ipc/index.ts';
import { fileError } from './errors.ts';

const err = (kind: ConstructorParameters<typeof ApiErrorException>[0]['kind'], message = 'x') =>
	new ApiErrorException({ kind, message });

describe('fileError (T-1612)', () => {
	it('says what went wrong with the item, in words', () => {
		expect(fileError(err('exists', 'the peer answered: Exists'), 'd.txt')).toBe(
			'd.txt already exists there'
		);
		expect(fileError(err('denied'), 'd.txt')).toBe('You may not do this with d.txt');
		expect(fileError(err('not_found'), 'd.txt')).toBe('d.txt is no longer there');
		expect(fileError(err('network'), 'd.txt')).toBe(
			'The peer did not answer. Check that it is online.'
		);
	});

	it('keeps the details of other errors', () => {
		expect(fileError(err('io', 'disk full'), 'd.txt')).toBe('disk full');
		expect(fileError(new Error('boom'))).toBe('boom');
		expect(fileError(err('exists'))).toBe('An item with this name already exists there');
	});
});
