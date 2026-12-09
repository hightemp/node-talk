import { describe, expect, it } from 'vitest';
import { folderName, ordered } from './rights.ts';

describe('sharing helpers', () => {
	it('orders rights like the core and drops unknown ones', () => {
		expect(ordered(['delete', 'list', 'fly', 'list'])).toEqual(['list', 'delete']);
	});

	it('names a share after its folder', () => {
		expect(folderName('/home/me/Photos')).toBe('Photos');
		expect(folderName('C:\\Users\\me\\Docs\\')).toBe('Docs');
		expect(folderName('/')).toBe('/');
	});
});
