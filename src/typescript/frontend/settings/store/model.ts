import type { StoreInstalled, StoreItem, StoreKind, StoreOperation } from './types';

export type StoreSort = 'popular' | 'newest' | 'name';
export type StoreFilter = 'all' | 'installed' | 'uninstalled';

export function repositoryKey(item: { owner?: string; repo?: string }): string {
	return item.owner && item.repo ? `${item.owner}/${item.repo}`.toLocaleLowerCase() : '';
}

export function matchesInstalled(item: StoreItem, installed: StoreInstalled): boolean {
	if (item.kind !== installed.kind) return false;
	if (installed.sourceId === item.id) return true;
	const repo = repositoryKey(item);
	if (repo && repo === repositoryKey(installed)) return true;
	return item.kind === 'plugin' && !!item.pluginName && item.pluginName === installed.pluginName;
}

/** Local discovery is authoritative: old catalog flags cannot keep an uninstalled card installed. */
export function reconcileStoreItems(catalog: StoreItem[], sources: StoreItem[], installed: StoreInstalled[], kind: StoreKind): StoreItem[] {
	const result: StoreItem[] = [];
	for (const item of [...catalog, ...sources]) {
		if (item.kind !== kind || result.some((entry) => entry.id === item.id || (!!repositoryKey(item) && repositoryKey(entry) === repositoryKey(item)))) continue;
		const local = installed.find((entry) => matchesInstalled(item, entry));
		const update = sources.find((entry) => entry.kind === kind && (entry.id === item.id || (!!repositoryKey(item) && repositoryKey(entry) === repositoryKey(item))));
		result.push({ ...item, installed: !!local, localName: local?.localName, enabled: local?.enabled, updateAvailable: !!local && !!update?.updateAvailable });
	}
	return result;
}

export function unlistedInstalledPlugins(catalog: StoreItem[], installed: StoreInstalled[]): StoreInstalled[] {
	return installed.filter((entry) => entry.kind === 'plugin' && entry.pluginName !== 'core' && !catalog.some((item) => item.official && matchesInstalled(item, entry)));
}

export function filterStoreItems(items: StoreItem[], query: string, filter: StoreFilter, tag: string, sort: StoreSort): StoreItem[] {
	const terms = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
	return items
		.filter((item) => {
			if (filter === 'installed' && !item.installed) return false;
			if (filter === 'uninstalled' && item.installed) return false;
			if (tag && !item.tags.includes(tag)) return false;
			const text = `${item.name} ${item.author} ${item.description} ${item.tags.join(' ')}`.toLocaleLowerCase();
			return terms.every((term) => text.includes(term));
		})
		.sort((left, right) => {
			if (sort === 'name') return left.name.localeCompare(right.name);
			if (sort === 'newest') return (Date.parse(right.updatedAt) || 0) - (Date.parse(left.updatedAt) || 0) || left.name.localeCompare(right.name);
			return right.downloads - left.downloads || left.name.localeCompare(right.name);
		});
}

export function operationForItem(item: StoreItem, operations: StoreOperation[]): StoreOperation | undefined {
	return operations.filter((operation) => operation.kind === item.kind && operation.id === item.id).sort((left, right) => right.opId - left.opId)[0];
}
