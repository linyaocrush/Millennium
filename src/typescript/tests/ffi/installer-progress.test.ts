import { expect, test } from 'bun:test';
import { InstallerMessageEmitter, waitForInstallerComplete } from '../../frontend/utils/installer-progress';

test('replays only the latest pending sample and isolates concurrent operations', async () => {
	const samples: number[] = [];
	InstallerMessageEmitter('start', 0, false, true, 7);
	InstallerMessageEmitter('download', 40, false, true, 7);
	const first = waitForInstallerComplete(7, ({ progress }) => samples.push(progress));
	InstallerMessageEmitter('failed', 80, true, false, 8);
	const second = waitForInstallerComplete(8, () => {});
	InstallerMessageEmitter('done', 100, true, true, 7);
	expect(await Promise.all([first, second])).toEqual([true, false]);
	expect(samples).toEqual([40, 100]);
});

test('legacy self-updater events default to operation zero and success', async () => {
	const result = waitForInstallerComplete(0, () => {});
	InstallerMessageEmitter('done', 100, true);
	expect(await result).toBe(true);
});

test('an idle installer releases its listener and a duplicate cannot replace it', async () => {
	const result = waitForInstallerComplete(21, () => {}, 10);
	await expect(waitForInstallerComplete(21, () => {})).rejects.toThrow('UPDATE_INVALID_OPERATION');
	await expect(result).rejects.toThrow('UPDATE_PROGRESS_TIMEOUT');
	const next = waitForInstallerComplete(21, () => {});
	InstallerMessageEmitter('done', 100, true, true, 21);
	expect(await next).toBe(true);
});
