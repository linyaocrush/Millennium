import { expect, test } from 'bun:test';
import { afterStartup, armStartupGate, notifyPluginFrontendLoaded, notifyStartupThemeReady } from '../../sdk/src/sharedjscontext/startup-gate';

test('deferred work waits for both the startup window and blocking frontends', async () => {
	const manager = (window as any).g_PopupManager;
	try {
		(window as any).g_PopupManager = { GetPopups: () => [{ m_strName: 'SP Desktop_uid0', window }] };
		armStartupGate(['core', 'plugin']);
		let calls = 0;
		afterStartup(() => calls++);
		notifyPluginFrontendLoaded('core');
		notifyStartupThemeReady(window);
		await Bun.sleep(5);
		expect(calls).toBe(0);
		notifyPluginFrontendLoaded('plugin');
		notifyPluginFrontendLoaded('plugin');
		await Bun.sleep(5);
		expect(calls).toBe(1);
	} finally {
		(window as any).g_PopupManager = manager;
	}
});
