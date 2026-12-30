<script lang="ts">
	// Files (T-1506, PRD FR-SH4…FR-SH7): two panes, each on this device or
	// a peer's share. Copy and move go to the other pane: upload, download,
	// a relay between two peers, or a rename within one place. A move
	// deletes the source only after every transfer has arrived. Name
	// clashes ask "replace / keep both / skip" (with "apply to all").
	// Phones show one pane at a time with a switch; Android lists its
	// storage once "all files access" is granted (T-1507).
	import { onDestroy, onMount, untrack } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { Button, Checkbox, Dialog, Input } from '#lib/ui/index.ts';
	import type { Conflict, FilesApi, LocalRoot, View } from './api.ts';
	import { plan, type Entry, type Location } from './location.ts';
	import { fileError } from './errors.ts';
	import { PaneState, type PaneMemory } from './pane.svelte.ts';
	import Pane from './Pane.svelte';
	import { watchStorage, type StorageAccess } from './storage.ts';

	interface Props {
		api: FilesApi;
		/** Trusted, online peers that share folders. */
		peers: PeerView[];
		/** Resolves when the transfers end: `true` if all arrived. */
		watch: (ids: string[]) => Promise<boolean>;
		/** Resolves when a copy on this device ends: `true` if done (T-1510). */
		watchLocal?: (id: string) => Promise<boolean>;
		/** Android: access to shared storage by path. */
		storage?: StorageAccess;
		/** Local deletes go to the trash (Android has none). */
		trash?: boolean;
		/** Grows when a peer says its shares for us changed (T-1511). */
		sharesVersion?: (peerId: string) => number;
		/** Where the panes were last time (T-1614); filled on close. */
		memory?: PaneMemory;
	}

	let {
		api,
		peers,
		watch,
		watchLocal = () => Promise.resolve(true),
		storage,
		trash = true,
		sharesVersion = () => 0,
		memory = []
	}: Props = $props();

	const panes = untrack(() => [new PaneState(api), new PaneState(api)] as const);
	let activeIndex = $state<0 | 1>(0);
	const active = $derived(panes[activeIndex]);
	const other = $derived(panes[activeIndex === 0 ? 1 : 0]);
	let dragFrom = $state<0 | 1 | null>(null);
	let roots = $state<LocalRoot[]>([]);
	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);
	let width = $state(1200);
	const narrow = $derived(width < 700);
	// Unknown until checked; desktops always have it.
	let access = $state(true);

	// Dialogs.
	let naming = $state<{ mode: 'mkdir' | 'rename'; value: string; entry?: Entry } | null>(null);
	let nameError = $state<string | undefined>();
	let deleting = $state<Entry[] | null>(null);
	let asking = $state<{
		name: string;
		many: boolean;
		all: boolean;
		resolve: (r: { choice: Conflict | 'skip'; all: boolean }) => void;
	} | null>(null);

	const shown = (p: PeerView) => p.display_name || p.nickname;
	const rootLabel = (r: LocalRoot) =>
		r.kind === 'home'
			? t('files_screen.home')
			: r.kind === 'root'
				? t('files_screen.file_system')
				: r.kind === 'storage'
					? t('files_screen.storage')
					: r.kind === 'card'
						? t('files_screen.card', { name: r.name })
						: r.name;
	const sources = $derived([
		...roots.map((r) => ({ value: `local:${r.path}`, label: rootLabel(r) })),
		...peers.map((p) => ({ value: `peer:${p.id}`, label: shown(p) }))
	]);

	let thumbsOn = $state(true);

	// A pane on a peer reloads when the peer's shares for us change: it
	// trusts us now, or edited them (T-1511).
	for (const p of panes) {
		let seen: { peer: string; version: number } | null = null;
		$effect(() => {
			const peer = p.loc && p.loc.kind !== 'local' ? p.loc.peer : null;
			const version = peer ? sharesVersion(peer) : 0;
			const changed = !!peer && seen?.peer === peer && seen.version !== version;
			seen = peer ? { peer, version } : null;
			if (changed) untrack(() => void p.load());
		});
	}

	onMount(() => {
		void api.thumbsOn().then((on) => (thumbsOn = on));
		for (const [i, p] of panes.entries()) void api.view(i as 0 | 1).then((v) => (p.view = v));
		const kept = untrack(() => memory);
		void api.roots().then((r) => {
			roots = r;
			const home = r[0];
			for (const [i, p] of panes.entries()) {
				const was = kept[i];
				if (was) void p.go(was.loc, was.source);
				else if (home) void p.go({ kind: 'local', path: home.path }, `local:${home.path}`);
			}
		});
		if (storage)
			return watchStorage(storage, (on) => {
				const gained = on && !access;
				access = on;
				// Listings made before the grant failed.
				if (gained) for (const p of panes) if (p.loc?.kind === 'local') void p.load();
			});
	});

	onDestroy(() => {
		const kept = untrack(() => memory);
		for (const [i, p] of panes.entries())
			kept[i] = p.loc ? { loc: $state.snapshot(p.loc), source: p.source } : undefined;
	});

	async function allowAccess(): Promise<void> {
		try {
			await storage?.request();
		} catch (e) {
			error = message(e);
		}
	}

	function pickSource(pane: PaneState, value: string): void {
		if (value.startsWith('local:')) {
			void pane.go({ kind: 'local', path: value.slice(6) }, value);
			return;
		}
		const id = value.slice(5);
		const p = peers.find((x) => x.id === id);
		if (p) void pane.go({ kind: 'peer', peer: id, peerName: shown(p) }, value);
	}

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
	const has = (loc: Location | null, right: string) =>
		!!loc && (loc.kind === 'local' || (loc.kind === 'share' && loc.rights.includes(right)));

	const picked = $derived(active.picked());
	const canCopy = $derived(
		picked.length > 0 &&
			!!active.loc &&
			!!other.loc &&
			plan(active.loc, other.loc, 'copy') !== null
	);
	const canMove = $derived(
		picked.length > 0 &&
			!!active.loc &&
			!!other.loc &&
			plan(active.loc, other.loc, 'move') !== null
	);
	const canMkdir = $derived(has(active.loc, 'upload'));
	const canRename = $derived(picked.length === 1 && has(active.loc, 'rename'));
	const canDelete = $derived(picked.length > 0 && has(active.loc, 'delete'));

	function ask(
		name: string,
		many: boolean
	): Promise<{ choice: Conflict | 'skip'; all: boolean }> {
		return new Promise((resolve) => (asking = { name, many, all: false, resolve }));
	}

	function answer(choice: Conflict | 'skip'): void {
		const a = asking;
		asking = null;
		a?.resolve({ choice, all: a.all });
	}

	/** Copies or moves the active pane's selection into the other pane. */
	async function send(mode: 'copy' | 'move', fromIndex = activeIndex): Promise<void> {
		const from = panes[fromIndex];
		const to = panes[fromIndex === 0 ? 1 : 0];
		if (!from.loc || !to.loc) return;
		const how = plan(from.loc, to.loc, mode);
		const items = from.picked();
		if (!how || !items.length) return;
		const [src, dst] = [from.loc, to.loc];
		error = null;
		notice = null;
		let always: Conflict | 'skip' | null = null;
		const copies: Promise<void>[] = [];
		for (const e of items) {
			let conflict: Conflict = 'fail';
			if (to.entries.some((x) => x.name === e.name)) {
				if (how === 'rename') {
					error = t('files_screen.exists', { name: e.name });
					continue;
				}
				let choice = always;
				if (!choice) {
					const r = await ask(e.name, items.length > 1);
					choice = r.choice;
					if (r.all) always = r.choice;
				}
				if (choice === 'skip') continue;
				conflict = choice;
			}
			try {
				if (how === 'rename') {
					await api.rename(src, e.name, dst, e.name);
					continue;
				}
				if (how === 'local') {
					const id = await api.localCopy(src, e, dst, conflict, mode === 'move');
					void watchLocal(id).then((ok) => {
						if (!ok) error = t('files_screen.local_failed', { name: e.name });
						void from.load();
						void to.load();
					});
					continue;
				}
				const ids = (await api.transfer(how, src, e, dst, conflict)).map((x) => x.id);
				if (mode === 'move') void finishMove(ids, src, e.name, from, to);
				else
					copies.push(
						watch(ids).then((ok) => {
							if (!ok) error = t('files_screen.local_failed', { name: e.name });
						})
					);
			} catch (err) {
				error = fileError(err, e.name);
			}
		}
		void from.load();
		void to.load();
		if (copies.length) void Promise.all(copies).then(() => to.load());
	}

	/** Deletes a moved item's source once everything arrived. */
	async function finishMove(
		ids: string[],
		src: Location,
		name: string,
		from: PaneState,
		to: PaneState
	): Promise<void> {
		const ok = await watch(ids);
		void to.load();
		if (!ok) {
			notice = t('files_screen.move_kept', { name });
			return;
		}
		try {
			await api.remove(src, name);
		} catch (err) {
			error = fileError(err, name);
		}
		void from.load();
	}

	function startName(mode: 'mkdir' | 'rename'): void {
		nameError = undefined;
		const entry = mode === 'rename' ? picked[0] : undefined;
		naming = { mode, value: entry?.name ?? '', entry };
	}

	async function saveName(): Promise<void> {
		const n = naming;
		const loc = active.loc;
		if (!n || !loc) return;
		const name = n.value.trim();
		if (!name || /[\\/]/.test(name) || name === '.' || name === '..') {
			nameError = t('files_screen.bad_name');
			return;
		}
		try {
			if (n.mode === 'mkdir') await api.mkdir(loc, name);
			else if (n.entry && name !== n.entry.name)
				await api.rename(loc, n.entry.name, loc, name);
			naming = null;
			await active.load();
			active.click(name);
		} catch (err) {
			nameError = fileError(err, name);
		}
	}

	async function remove(): Promise<void> {
		const items = deleting;
		const loc = active.loc;
		deleting = null;
		if (!items || !loc) return;
		error = null;
		for (const e of items) {
			try {
				await api.remove(loc, e.name);
			} catch (err) {
				error = fileError(err, e.name);
			}
		}
		await active.load();
	}

	function onkey(e: KeyboardEvent): void {
		const keys: Record<string, [boolean, () => void]> = {
			F5: [canCopy, () => void send('copy')],
			F6: [canMove, () => void send('move')],
			F7: [canMkdir, () => startName('mkdir')],
			F2: [canRename, () => startName('rename')],
			Delete: [canDelete, () => (deleting = picked)]
		};
		const hit = keys[e.key];
		if (!hit || e.ctrlKey || e.metaKey || e.altKey) return;
		// F5 would reload the page.
		e.preventDefault();
		if (hit[0]) hit[1]();
	}
</script>

<svelte:window bind:innerWidth={width} />

<section class="files" aria-labelledby="files-title">
	<header>
		<h1 id="files-title">{t('files_screen.title')}</h1>
		<div class="toolbar" role="toolbar" aria-label={t('files_screen.actions')}>
			<Button
				size="sm"
				icon="copy"
				disabled={!canCopy}
				aria-label={t('files_screen.copy_label')}
				title="{t('files_screen.copy_label')} (F5)"
				onclick={() => void send('copy')}
			>
				{t('files_screen.copy')}
			</Button>
			<Button
				size="sm"
				icon="transfers"
				disabled={!canMove}
				aria-label={t('files_screen.move_label')}
				title="{t('files_screen.move_label')} (F6)"
				onclick={() => void send('move')}
			>
				{t('files_screen.move')}
			</Button>
			<Button size="sm" icon="add" disabled={!canMkdir} onclick={() => startName('mkdir')}>
				{t('files_screen.new_folder')}
			</Button>
			<Button size="sm" icon="edit" disabled={!canRename} onclick={() => startName('rename')}>
				{t('files_screen.rename')}
			</Button>
			<Button
				size="sm"
				icon="delete"
				disabled={!canDelete}
				onclick={() => (deleting = picked)}
			>
				{t('files_screen.delete')}
			</Button>
			<Button size="sm" variant="ghost" icon="refresh" onclick={() => void active.load()}>
				{t('files_screen.refresh')}
			</Button>
		</div>
	</header>
	{#if !access}
		<div class="access">
			<p>{t('files_screen.storage_needed')}</p>
			<Button size="sm" variant="primary" onclick={() => void allowAccess()}>
				{t('sharing.storage_allow')}
			</Button>
		</div>
	{/if}
	{#if error}<p class="message error" role="alert">{error}</p>{/if}
	{#if notice}<p class="message" role="alert">{notice}</p>{/if}
	{#if narrow}
		<div class="switch" role="group" aria-label={t('files_screen.panes')}>
			{#each [0, 1] as i (i)}
				<Button
					size="sm"
					variant={activeIndex === i ? 'primary' : 'ghost'}
					aria-pressed={activeIndex === i}
					onclick={() => (activeIndex = i as 0 | 1)}
				>
					{t(i === 0 ? 'files_screen.left' : 'files_screen.right')}
				</Button>
			{/each}
		</div>
	{/if}
	<div class="panes">
		{#each panes as pane, i (i)}
			{#if !narrow || activeIndex === i}
				<Pane
					{pane}
					label={t(i === 0 ? 'files_screen.left' : 'files_screen.right')}
					{sources}
					active={activeIndex === i}
					onactivate={() => (activeIndex = i as 0 | 1)}
					onsource={(v: string) => pickSource(pane, v)}
					{onkey}
					thumbs={thumbsOn}
					onview={(v: View) => {
						pane.view = v;
						void api.setView(i as 0 | 1, v).catch(() => {});
					}}
					ondrag={() => (dragFrom = i as 0 | 1)}
					ondropped={() => {
						const from = dragFrom;
						dragFrom = null;
						if (from !== null && from !== i) void send('copy', from);
					}}
				/>
			{/if}
		{/each}
	</div>
</section>

{#if naming}
	<Dialog
		open
		title={t(naming.mode === 'mkdir' ? 'files_screen.new_folder' : 'files_screen.rename')}
		onclose={() => (naming = null)}
	>
		<form
			id="files-name"
			onsubmit={(e) => {
				e.preventDefault();
				void saveName();
			}}
		>
			{#if naming}
				<Input
					label={t('files_screen.name_field')}
					bind:value={naming.value}
					error={nameError}
				/>
			{/if}
		</form>
		{#snippet footer()}
			<Button onclick={() => (naming = null)}>{t('common.cancel')}</Button>
			<Button variant="primary" type="submit" form="files-name">
				{t(naming?.mode === 'mkdir' ? 'files_screen.create' : 'files_screen.rename')}
			</Button>
		{/snippet}
	</Dialog>
{/if}

<Dialog
	open={deleting !== null}
	title={deleting?.length === 1
		? t('files_screen.delete_one', { name: deleting[0].name })
		: t('files_screen.delete_many', { count: deleting?.length ?? 0 })}
	description={t(
		active.loc?.kind === 'share'
			? 'files_screen.delete_remote_hint'
			: trash
				? 'files_screen.delete_hint'
				: 'files_screen.delete_hint_permanent'
	)}
	onclose={() => (deleting = null)}
>
	{#snippet footer()}
		<Button onclick={() => (deleting = null)}>{t('common.cancel')}</Button>
		<Button variant="danger" onclick={() => void remove()}>{t('files_screen.delete')}</Button>
	{/snippet}
</Dialog>

<Dialog
	open={asking !== null}
	title={t('files_screen.conflict_title', { name: asking?.name ?? '' })}
	description={t('files_screen.conflict_hint')}
	onclose={() => answer('skip')}
>
	{#if asking?.many}
		<Checkbox label={t('files_screen.apply_all')} bind:checked={asking.all} />
	{/if}
	{#snippet footer()}
		<Button onclick={() => answer('skip')}>{t('files_screen.skip')}</Button>
		<Button onclick={() => answer('keep_both')}>{t('files_screen.keep_both')}</Button>
		<Button variant="danger" onclick={() => answer('replace')}>
			{t('files_screen.replace')}
		</Button>
	{/snippet}
</Dialog>

<style>
	.files {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		block-size: 100%;
		padding: var(--space-3);
		min-block-size: 0;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
	}
	h1 {
		margin: 0;
		font-size: var(--text-xl);
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1);
	}
	.panes {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: var(--space-2);
		flex: 1;
		min-block-size: 0;
	}
	@media (max-width: 699px) {
		.panes {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.switch {
		display: flex;
		gap: var(--space-1);
	}
	.access {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
	}
	.access p {
		margin: 0;
	}
	.message {
		margin: 0;
	}
	.message.error {
		color: var(--danger);
	}
</style>
