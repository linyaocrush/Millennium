import { expect, test } from 'bun:test';
import { filterStoreItems, operationForItem, reconcileStoreItems, unlistedInstalledPlugins } from '../../frontend/settings/store/model';
import type { StoreInstalled, StoreItem, StoreOperation } from '../../frontend/settings/store/types';

const item = (overrides: Partial<StoreItem> = {}): StoreItem => ({
	id: 'official-example',
	kind: 'plugin',
	name: 'Example',
	author: 'Author',
	description: 'A useful package',
	downloads: 15,
	tags: ['utility'],
	image: '',
	owner: 'Owner',
	repo: 'Example',
	pluginName: 'example',
	updatedAt: '2026-12-01T00:00:00Z',
	official: true,
	webUrl: '',
	githubUrl: '',
	...overrides,
});
const installed: StoreInstalled = { kind: 'plugin', localName: 'example', name: 'Example', owner: 'owner', repo: 'example', pluginName: 'example', enabled: true };

test('a local uninstall clears cached installed and update flags on the next snapshot', () => {
	const cached = item({ installed: true, updateAvailable: true });
	expect(reconcileStoreItems([cached], [item({ updateAvailable: true })], [installed], 'plugin')[0]).toMatchObject({
		installed: true,
		enabled: true,
		updateAvailable: true,
	});
	expect(reconcileStoreItems([cached], [item({ updateAvailable: true })], [], 'plugin')[0]).toMatchObject({
		installed: false,
		enabled: undefined,
		updateAvailable: false,
		localName: undefined,
	});
});

test('a previously unreviewed repository moves to its official catalog entry without duplication', () => {
	const github = item({ id: 'github:owner/example', official: false, owner: 'owner', repo: 'example', updateAvailable: true });
	const entries = reconcileStoreItems([item()], [github], [installed], 'plugin');
	expect(entries).toHaveLength(1);
	expect(entries[0]).toMatchObject({ id: 'official-example', official: true, installed: true, updateAvailable: true });
	expect(unlistedInstalledPlugins([item()], [installed])).toEqual([]);
});

test('theme cards and details follow fresh activation snapshots instead of cached flags', () => {
	const theme = item({ kind: 'theme', pluginName: '', installed: true, enabled: false });
	const local: StoreInstalled = { ...installed, kind: 'theme', pluginName: '', enabled: true };
	expect(reconcileStoreItems([theme], [], [local], 'theme')[0]).toMatchObject({ installed: true, enabled: true, localName: 'example' });
	expect(reconcileStoreItems([{ ...theme, enabled: true }], [], [{ ...local, enabled: false }], 'theme')[0]).toMatchObject({
		installed: true,
		enabled: false,
	});
	expect(reconcileStoreItems([{ ...theme, enabled: true }], [], [], 'theme')[0]).toMatchObject({ installed: false, enabled: undefined });
});

test('matching never crosses package types or uses an ambiguous display name', () => {
	expect(reconcileStoreItems([item({ kind: 'theme' })], [], [installed], 'theme')[0].installed).toBe(false);
	expect(reconcileStoreItems([item({ owner: '', repo: '', pluginName: 'different' })], [], [installed], 'plugin')[0].installed).toBe(false);
});

test('unlisted plugins remain visible without a source and core stays hidden', () => {
	expect(unlistedInstalledPlugins([], [installed, { ...installed, pluginName: 'core', localName: 'core' }])).toEqual([installed]);
});

test('search, tags, installation filters and sorting compose without mutating the catalog', () => {
	const original = [
		item({ name: 'Beta', downloads: 100, installed: true }),
		item({ id: 'alpha', name: 'Alpha', downloads: 1, installed: false, updatedAt: '2026-12-02T00:00:00Z' }),
	];
	expect(filterStoreItems(original, 'AUTHOR package', 'installed', 'utility', 'popular').map((entry) => entry.name)).toEqual(['Beta']);
	expect(filterStoreItems(original, '', 'all', '', 'newest').map((entry) => entry.name)).toEqual(['Alpha', 'Beta']);
	expect(filterStoreItems(original, '', 'uninstalled', '', 'name').map((entry) => entry.name)).toEqual(['Alpha']);
	expect(filterStoreItems(original, '', 'all', 'missing', 'name')).toEqual([]);
	expect(original.map((entry) => entry.name)).toEqual(['Beta', 'Alpha']);
});

test('the latest operation is selected by package identity instead of display name', () => {
	const op = (opId: number, id = 'official-example'): StoreOperation => ({ opId, id, kind: 'plugin', status: '', progress: 0, isComplete: false });
	expect(operationForItem(item(), [op(12), op(14, 'different'), op(9)])?.opId).toBe(12);
});
