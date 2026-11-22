<script lang="ts">
	import {
		Avatar,
		Badge,
		Button,
		Checkbox,
		ContextMenu,
		Dialog,
		EmptyState,
		IconButton,
		Input,
		Kbd,
		Menu,
		NumberInput,
		Popover,
		Progress,
		RadioGroup,
		Select,
		Separator,
		Slider,
		Spinner,
		Switch,
		Tabs,
		Textarea,
		VirtualList,
		ScrollArea,
		toasts,
		type MenuEntry
	} from '#lib/ui/index.ts';
	import { useTheme, BUILTIN_PALETTES } from '#lib/theme/index.ts';
	import { t } from '#lib/i18n/index.ts';

	const theme = useTheme();
	const rows = Array.from({ length: 100_000 }, (_, i) => ({
		id: i,
		text: `Message ${i + 1}`.repeat(1 + (i % 5))
	}));
	let dialog = $state(false);
	let sheet = $state(false);
	const items: MenuEntry[] = [
		{
			id: 'a',
			label: 'Rename',
			icon: 'edit',
			onSelect: () => toasts.push({ message: 'Rename' })
		},
		{
			id: 'b',
			label: 'Copy',
			icon: 'copy',
			shortcut: 'Mod+C',
			onSelect: () => toasts.push({ message: 'Copied', kind: 'success' })
		},
		{ separator: true },
		{
			id: 'c',
			label: 'Block',
			icon: 'block',
			danger: true,
			onSelect: () => toasts.push({ message: 'Blocked', kind: 'error' })
		}
	];
</script>

<main class="kit">
	<h1>UI kit</h1>
	<section>
		<Select
			label="Light palette"
			value={theme.settings.paletteLight}
			options={BUILTIN_PALETTES.filter((p) => p.kind === 'light').map((p) => ({
				value: p.id,
				label: t(p.label as never)
			}))}
			onchange={(v: string) => void theme.update({ paletteLight: v })}
		/>
		<Select
			label="Dark palette"
			value={theme.settings.paletteDark}
			options={BUILTIN_PALETTES.filter((p) => p.kind === 'dark').map((p) => ({
				value: p.id,
				label: t(p.label as never)
			}))}
			onchange={(v: string) => void theme.update({ paletteDark: v })}
		/>
		<RadioGroup
			label="Mode"
			orientation="horizontal"
			value={theme.settings.mode}
			options={[
				{ value: 'system', label: 'System' },
				{ value: 'light', label: 'Light' },
				{ value: 'dark', label: 'Dark' }
			]}
			onchange={(v) => void theme.update({ mode: v as 'system' | 'light' | 'dark' })}
		/>
		<Slider
			label="Scale"
			value={theme.settings.scale}
			min={80}
			max={150}
			step={10}
			format={(v: number) => `${v}%`}
			onchange={(v: number) => void theme.update({ scale: v })}
		/>
	</section>
	<Separator />
	<section class="row">
		<Button variant="primary" icon="send">Primary</Button>
		<Button>Secondary</Button>
		<Button variant="ghost">Ghost</Button>
		<Button variant="danger" icon="delete">Danger</Button>
		<Button loading>Busy</Button>
		<IconButton icon="search" label="Search" />
		<Spinner />
		<Badge>3</Badge>
		<Kbd shortcut="Mod+K" />
		<Avatar id="a" name="Alice Smith" online />
		<Avatar id="b" name="Борис" online={false} />
	</section>
	<section>
		<Input label="Display name" hint="Shown to peers" />
		<Textarea label="Message" maxRows={5} />
		<NumberInput label="TCP port" value={45823} min={0} max={65535} />
		<Checkbox label="Auto-accept files" />
		<Switch label="Read receipts" description="Peers see when you read messages" checked />
		<Progress value={0.4} label="Upload" />
		<Progress value={null} label="Hashing" />
	</section>
	<section class="row">
		<Button onclick={() => (dialog = true)}>Dialog</Button>
		<Button onclick={() => (sheet = true)}>Sheet</Button>
		<Menu {items} label="Actions">
			{#snippet trigger(props: Record<string, unknown>)}<Button {...props}>
					Menu
				</Button>{/snippet}
		</Menu>
		<Popover>
			{#snippet trigger(props: Record<string, unknown>)}<Button {...props}>
					Popover
				</Button>{/snippet}
			<p>Popover content</p>
		</Popover>
		<ContextMenu {items}><span class="ctx">Right-click here</span></ContextMenu>
	</section>
	<Tabs
		label="Tabs"
		tabs={[
			{ value: 'one', label: 'One' },
			{ value: 'two', label: 'Two' }
		]}
	>
		{#snippet panel(v)}<p>Panel {v}</p>{/snippet}
	</Tabs>
	<EmptyState icon="chats" title="No messages yet" description="Say hi!" />
	<section class="row">
		<div class="virtual-demo">
			<VirtualList
				items={rows}
				key={(r: { id: number; text: string }) => String(r.id)}
				stickToBottom
				label="100k messages"
			>
				{#snippet row(r: { id: number; text: string })}<p class="vrow">
						{r.text}
					</p>{/snippet}
			</VirtualList>
		</div>
		<ScrollArea label="Scroll area" style="block-size: 240px; inline-size: 240px">
			{#each rows.slice(0, 40) as r (r.id)}<p class="vrow">{r.text}</p>{/each}
		</ScrollArea>
	</section>
	<Dialog bind:open={dialog} title="Dialog" description="A focused task">
		<Input label="Address" placeholder="192.168.1.20:45823" />
		{#snippet footer()}<Button onclick={() => (dialog = false)}>Cancel</Button><Button
				variant="primary"
			>
				Connect
			</Button>{/snippet}
	</Dialog>
	<Dialog bind:open={sheet} variant="sheet" title="Peer info"><p>Side panel</p></Dialog>
</main>

<style>
	.virtual-demo {
		display: flex;
		flex-direction: column;
		block-size: 240px;
		inline-size: 360px;
		border: 1px solid var(--border);
	}
	.vrow {
		margin: 0;
		padding: var(--space-2);
		overflow-wrap: anywhere;
	}
	.kit {
		display: grid;
		gap: var(--space-6);
		max-inline-size: 760px;
		block-size: 100vh;
		margin-inline: auto;
		padding: var(--space-6);
		overflow: auto;
	}
	section {
		display: grid;
		gap: var(--space-4);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-3);
	}
	.ctx {
		padding: var(--space-3);
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius-md);
	}
</style>
