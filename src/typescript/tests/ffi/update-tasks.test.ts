import { expect, test } from 'bun:test';
import { latestRequest, runPluginTasks } from '../../frontend/settings/updates/tasks';
import { progressStore } from '../../frontend/settings/updates/progressStore';

test('late channel responses cannot overwrite a newer selection', async () => {
	const pending: Array<(value: string) => void> = [];
	const published: string[] = [];
	const request = latestRequest(
		(channel: string) => new Promise<string>((resolve) => pending.push(resolve)),
		(value) => published.push(value),
		() => published.push('error'),
	);
	const first = request('stable');
	expect(request('stable')).toBe(first);
	const second = request('beta');
	const last = request('stable');
	await Promise.resolve();
	pending[2]('latest');
	await last;
	pending[1]('beta');
	pending[0]('old');
	await Promise.all([first, second]);
	expect(published).toEqual(['latest']);
});

test('failed installs and exceptions do not strand the remaining plugins', async () => {
	const stopped: string[] = [];
	const restored: string[][] = [];
	const results: boolean[] = [];
	const errors: string[] = [];
	const tasks = ['a', 'b', 'c'].map((name) => ({
		name,
		label: name,
		install: async () => {
			if (name === 'a') throw new Error('transport');
			return name === 'c';
		},
		finish: (ok: boolean) => results.push(ok),
	}));
	const failures = await runPluginTasks(
		tasks,
		new Set(['a', 'c']),
		async (name) => {
			stopped.push(name);
		},
		async (names) => {
			restored.push(names);
		},
		(error) => errors.push(error.code),
	);
	expect(errors).toEqual(['UPDATE_INSTALL_FAILED']);
	expect(failures).toEqual(['a', 'b']);
	expect(stopped).toEqual(['a', 'c']);
	expect(restored).toEqual([stopped]);
	expect(results).toEqual([false, false, true]);
});

test('restoration errors report only plugins that needed restoring', async () => {
	const tasks = ['active', 'inactive'].map((name) => ({ name, label: name, install: async () => true, finish: () => {} }));
	const errors: string[] = [];
	const failed = await runPluginTasks(
		tasks,
		new Set(['active']),
		async () => {},
		async () => {
			throw new Error('reload');
		},
		(error) => errors.push(error.code),
	);
	expect(failed).toEqual(['active']);
	expect(errors).toEqual(['UPDATE_RESTORE_FAILED']);
});

test('progress notifications are scoped, coalesced and deduplicated', async () => {
	let count = 0;
	const unsubscribe = progressStore.subscribe('plugin:a', () => count++);
	const sample = { progress: 40, statusText: 'download' };
	progressStore.set('plugin:a', { ...sample, progress: 10 });
	progressStore.set('plugin:a', sample);
	await Bun.sleep(30);
	progressStore.set('plugin:a', { ...sample });
	progressStore.set('theme:a', sample);
	await Bun.sleep(30);
	expect(count).toBe(1);
	expect(progressStore.get('plugin:a')).toBe(sample);
	unsubscribe();
	progressStore.set('plugin:a', null);
	progressStore.set('theme:a', null);
});
