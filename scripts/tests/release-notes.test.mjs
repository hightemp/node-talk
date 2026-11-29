import { test } from 'node:test';
import assert from 'node:assert/strict';
import { changelogSection } from '../release-notes.mjs';

const changelog = `# Changelog

## [Unreleased]

## [1.0.0] - 2026-11-29

Stable.

### Added
- Everything.

## [1.0.0-alpha.2] - 2026-11-29

Second preview.

## [1.0.0-alpha.1] - 2026-11-28

First preview.
`;

test('takes exactly the section of the version, not its pre-releases', () => {
	assert.equal(changelogSection(changelog, '1.0.0'), 'Stable.\n\n### Added\n- Everything.');
});

test('a pre-release gets its own section only', () => {
	assert.equal(changelogSection(changelog, '1.0.0-alpha.2'), 'Second preview.');
	assert.equal(changelogSection(changelog, '1.0.0-alpha.1'), 'First preview.');
});

test('no section: null; dots are not wildcards', () => {
	assert.equal(changelogSection(changelog, '2.0.0'), null);
	assert.equal(changelogSection(changelog, '1x0x0'), null);
});
