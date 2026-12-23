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
