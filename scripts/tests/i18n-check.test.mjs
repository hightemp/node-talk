import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkCatalogs } from '../i18n-check.mjs';

const en = { a: 'A {name}', p: { one: '{count} x', other: '{count} xs' }, used: 'U' };

test('complete catalogs pass', () => {
	const ru = { a: 'А {name}', p: { one: '{count}', few: '{count}', many: '{count}', other: '{count}' }, used: 'У' };
	assert.deepEqual(checkCatalogs({ en, ru }, 'a p used'), []);
});

test('missing, extra, placeholder and plural problems are reported', () => {
	const ru = { a: 'А', p: { one: '{count}', other: '{count}' }, extra: 'E' };
	const problems = checkCatalogs({ en, ru }, 'a p');
	assert.ok(problems.some((p) => p.includes('ru: missing key "used"')));
	assert.ok(problems.some((p) => p.includes('ru: unknown key "extra"')));
	assert.ok(problems.some((p) => p.includes('ru.a: placeholders')));
	assert.ok(problems.some((p) => p.includes('ru.p: missing plural forms few, many')));
	assert.ok(problems.some((p) => p.includes('unused key "used"')));
});
