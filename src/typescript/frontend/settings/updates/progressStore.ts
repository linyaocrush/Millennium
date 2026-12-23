import type { InstallerProgress } from './model';

const values = new Map<string, InstallerProgress>();
const listeners = new Map<string, Set<() => void>>();
const pending = new Set<string>();

function flush() {
	const keys = [...pending];
	pending.clear();
	for (const key of keys) listeners.get(key)?.forEach((callback) => callback());
}

export const progressStore = {
	get: (key: string) => values.get(key),
	subscribe(key: string, callback: () => void) {
		const group = listeners.get(key) ?? new Set();
		group.add(callback);
		listeners.set(key, group);
		return () => {
			group.delete(callback);
			if (!group.size) listeners.delete(key);
		};
	},
	set(key: string, value: InstallerProgress | null) {
		const last = values.get(key);
		if (last?.progress === value?.progress && last?.statusText === value?.statusText) return;
		if (value) values.set(key, value);
		else values.delete(key);
		if (!listeners.has(key)) return;
		if (!pending.size) setTimeout(flush, 16);
		pending.add(key);
	},
};
