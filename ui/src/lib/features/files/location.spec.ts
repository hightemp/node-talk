import { describe, expect, it } from 'vitest';
import {
	child,
	crumbs,
	joinLocal,
	parent,
	plan,
	sortEntries,
	wantsThumb,
	type Entry,
	type Location
} from './location.ts';

const local = (path: string): Location => ({ kind: 'local', path });
const share = (path: string, rights = ['list', 'download', 'upload']): Location => ({
	kind: 'share',
	peer: 'p',
	peerName: 'Pat',
	share: 's',
	shareName: 'Docs',
	rights,
	path
});
const entry = (name: string, kind: Entry['kind'] = 'file', size = 0, mtime = 0): Entry => ({
	name,
	kind,
	size,
	mtime
});

describe('file manager locations (T-1506)', () => {
	it('joins local paths with the separator they use', () => {
		expect(joinLocal('/home/me', 'a')).toBe('/home/me/a');
		expect(joinLocal('/', 'etc')).toBe('/etc');
		expect(joinLocal('C:\\Users', 'me')).toBe('C:\\Users\\me');
		expect(joinLocal('C:\\', 'Users')).toBe('C:\\Users');
	});

	it('goes into folders and back up', () => {
		expect(child(local('/home'), entry('me', 'dir'))).toEqual(local('/home/me'));
		expect(parent(local('/home/me'))).toEqual(local('/home'));
		expect(parent(local('/'))).toBeNull();
		expect(parent(local('C:\\Users'))).toEqual(local('C:\\'));
		expect(parent(local('C:\\'))).toBeNull();

		const peer: Location = { kind: 'peer', peer: 'p', peerName: 'Pat' };
		const opened = child(peer, {
			...entry('Docs', 'share'),
			share: { id: 's', name: 'Docs', rights: ['list'] }
		});
		expect(opened).toEqual({ ...share(''), rights: ['list'] });
		expect(child(share(''), entry('a', 'dir'))).toEqual(share('a'));
		expect(child(share('a'), entry('b', 'dir'))).toEqual(share('a/b'));
		expect(parent(share('a/b'))).toEqual(share('a'));
		expect(parent(share('a'))).toEqual(share(''));
		expect(parent(share(''))).toEqual(peer);
		expect(parent(peer)).toBeNull();
	});

	it('names the way back as breadcrumbs', () => {
		expect(crumbs(local('/home/me')).map((c) => c.label)).toEqual(['/', 'home', 'me']);
		expect(crumbs(local('C:\\Users\\me')).map((c) => c.label)).toEqual(['C:', 'Users', 'me']);
		expect(crumbs(share('a/b')).map((c) => c.label)).toEqual(['Pat', 'Docs', 'a', 'b']);
		expect(crumbs(share('a/b'))[1].to).toEqual(share(''));
	});

	it('sorts folders first, then by the chosen column', () => {
		const list = [
			entry('b.txt', 'file', 5, 2),
			entry('Zed', 'dir'),
			entry('a.txt', 'file', 9, 1)
		];
		expect(sortEntries(list, 'name', 1).map((e) => e.name)).toEqual(['Zed', 'a.txt', 'b.txt']);
		expect(sortEntries(list, 'size', -1).map((e) => e.name)).toEqual(['Zed', 'a.txt', 'b.txt']);
		expect(sortEntries(list, 'mtime', 1).map((e) => e.name)).toEqual(['Zed', 'a.txt', 'b.txt']);
		expect(sortEntries(list, 'name', -1).map((e) => e.name)).toEqual(['Zed', 'b.txt', 'a.txt']);
	});

	it('plans what copying or moving between panes means', () => {
		const other = { ...share(''), peer: 'q', share: 't' };
		expect(plan(local('/a'), share('in'), 'copy')).toBe('upload');
		expect(plan(share('x'), local('/a'), 'copy')).toBe('download');
		expect(plan(share('x'), other, 'copy')).toBe('relay');
		expect(plan(share('x', ['list', 'rename']), share('y'), 'move')).toBe('rename');
		expect(plan(share('x'), share('y'), 'move')).toBeNull();
		// Two folders of this device: a local job (T-1510).
		expect(plan(local('/a'), local('/b'), 'move')).toBe('local');
		expect(plan(local('/a'), local('/b'), 'copy')).toBe('local');
		expect(plan(local('/a'), local('/a'), 'copy')).toBe('local');
		expect(plan(local('/a'), local('/a'), 'move')).toBeNull();
		expect(plan(local('/a'), share('in'), 'move')).toBe('upload');
		// Copying on this device is the system file manager's job.
		// Not into a peer's list of shares, and not without the rights.
		expect(plan(local('/a'), { kind: 'peer', peer: 'p', peerName: 'Pat' }, 'copy')).toBeNull();
		expect(plan(local('/a'), share('in', ['list']), 'copy')).toBeNull();
		expect(plan(share('x', ['list']), local('/a'), 'copy')).toBeNull();
		expect(plan(share('x', ['list', 'download']), local('/a'), 'move')).toBeNull();
	});
});

describe('wantsThumb (T-1509)', () => {
	const file = (name: string): Entry => ({ name, kind: 'file', size: 1, mtime: 1 });
	const share = (rights: string[]): Location => ({
		kind: 'share',
		peer: 'p',
		peerName: 'pat',
		share: 's',
		shareName: 'Team',
		rights,
		path: 'photos'
	});

	it('asks for pictures only', () => {
		const here: Location = { kind: 'local', path: '/home/me' };
		expect(wantsThumb(here, file('cat.JPG'))).toBe(true);
		for (const n of ['a.png', 'b.jpeg', 'c.webp', 'd.gif', 'e.bmp', 'f.jfif'])
			expect(wantsThumb(here, file(n))).toBe(true);
		expect(wantsThumb(here, file('notes.txt'))).toBe(false);
		expect(wantsThumb(here, file('jpg'))).toBe(false);
		expect(wantsThumb(here, { ...file('dir.png'), kind: 'dir' })).toBe(false);
	});

	it("needs the download right in a peer's share", () => {
		expect(wantsThumb(share(['list', 'download']), file('cat.jpg'))).toBe(true);
		expect(wantsThumb(share(['list']), file('cat.jpg'))).toBe(false);
		expect(wantsThumb({ kind: 'peer', peer: 'p', peerName: 'pat' }, file('cat.jpg'))).toBe(
			false
		);
	});
});
