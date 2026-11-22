import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkCss } from '../css-logical-check.mjs';

test('physical left/right properties are flagged', () => {
	const css = '.a { margin-left: 4px; }\n.b { right: 0; }\n.c { text-align: right; }\n.d { border-top-left-radius: 2px; }';
	assert.equal(checkCss(css, 'x.css').length, 4);
});

test('logical properties, unrelated words and opt-outs pass', () => {
	const css = '.a { margin-inline-start: 4px; inset-inline-end: 0; text-align: start; }\n.highlight { color: red; }\n.x { left: 0; } /* logical-ok: drag handle */';
	assert.deepEqual(checkCss(css, 'x.css'), []);
});

test('only <style> blocks of svelte files are checked', () => {
	const svelte = '<div class="left">left: text</div>\n<style>\n.a { padding-right: 1px; }\n</style>';
	assert.equal(checkCss(svelte, 'C.svelte').length, 1);
});
