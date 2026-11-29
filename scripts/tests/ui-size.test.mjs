import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkBudget, measure } from '../ui-size.mjs';

test('measure sums gzipped JS and CSS and finds the largest chunk', () => {
	const dir = mkdtempSync(join(tmpdir(), 'ui-size-'));
	mkdirSync(join(dir, '_app', 'chunks'), { recursive: true });
	writeFileSync(join(dir, '_app', 'chunks', 'a.js'), 'x'.repeat(10_000));
	writeFileSync(join(dir, '_app', 'chunks', 'b.js'), 'let a = 1;');
	writeFileSync(join(dir, '_app', 'app.css'), 'body{}');
	writeFileSync(join(dir, 'index.html'), '<html></html>');
	const m = measure(dir);
	assert.equal(m.jsFiles, 2);
	assert.ok(m.jsGzip > 0 && m.jsGzip < 10_000);
	assert.ok(m.cssGzip > 0);
	assert.equal(m.largest.file, join('_app', 'chunks', 'a.js'));
});

test('checkBudget lists every exceeded limit', () => {
	const m = { jsGzip: 400_000, cssGzip: 10_000, largest: { file: 'x.js', gzip: 200_000 } };
	assert.deepEqual(checkBudget(m, { jsGzip: 500_000, cssGzip: 20_000, chunkGzip: 300_000 }), []);
	assert.equal(checkBudget(m, { jsGzip: 300_000, cssGzip: 5_000, chunkGzip: 100_000 }).length, 3);
});
