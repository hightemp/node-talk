import { afterEach, describe, expect, it } from 'vitest';
import { idRange, selectedParts } from './selection.ts';

function fixture(): HTMLElement {
	const root = document.createElement('div');
	root.innerHTML = `
		<div data-msg-id="a"><span class="author">Alice</span><span class="body">first message</span><time>09:00</time></div>
		<div data-msg-id="b"><span class="body">second <a>link</a> here</span></div>
		<div data-msg-id="c"><span class="body">third</span></div>`;
	document.body.append(root);
	return root;
}

const text = (root: HTMLElement, id: string) => root.querySelector(`[data-msg-id="${id}"] .body`)!;

describe('selectedParts', () => {
	afterEach(() => (document.body.innerHTML = ''));

	it('clips a selection to message bodies', () => {
		const root = fixture();
		const r = document.createRange();
		r.setStart(text(root, 'a').firstChild!, 6); // "message"
		r.setEnd(text(root, 'b').firstChild!, 6); // "second"
		expect([...selectedParts(r, root)]).toEqual([
			['a', 'message'],
			['b', 'second']
		]);
	});

	it('takes whole bodies for a selection that covers them, chrome excluded', () => {
		const root = fixture();
		const r = document.createRange();
		r.selectNodeContents(root);
		expect([...selectedParts(r, root).values()]).toEqual([
			'first message',
			'second link here',
			'third'
		]);
	});

	it('returns one part for a selection inside one message', () => {
		const root = fixture();
		const r = document.createRange();
		r.setStart(text(root, 'c').firstChild!, 1);
		r.setEnd(text(root, 'c').firstChild!, 4);
		expect([...selectedParts(r, root)]).toEqual([['c', 'hir']]);
	});
});

describe('idRange', () => {
	it('spans both directions', () => {
		const ids = ['a', 'b', 'c', 'd'];
		expect(idRange(ids, 'b', 'd')).toEqual(['b', 'c', 'd']);
		expect(idRange(ids, 'c', 'a')).toEqual(['a', 'b', 'c']);
		expect(idRange(ids, 'x', 'c')).toEqual(['c']);
	});
});
