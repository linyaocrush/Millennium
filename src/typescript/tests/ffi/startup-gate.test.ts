import { expect, test } from 'bun:test';

type StartupGate = typeof import('../../sdk/src/sharedjscontext/startup-gate');
const gateClass = 'millennium-startup-gate';
const readyAttribute = 'data-millennium-theme-ready';

async function withGate(name: string, run: (gate: StartupGate, main: Window, login: Window) => Promise<void>) {
	// A fresh module models a SharedJSContext without exposing a production reset API.
	const gate: StartupGate = await import(`../../sdk/src/sharedjscontext/startup-gate.ts?${name}`);
	const manager = (window as any).g_PopupManager;
	const main = { document: document.implementation.createHTMLDocument('Steam') } as Window;
	const login = { document: document.implementation.createHTMLDocument('Sign in') } as Window;
	try {
		(window as any).g_PopupManager = {
			GetPopups: () => [
				{ m_strName: 'SP Desktop_uid0', window: main },
				{ m_strName: 'SP DesktopLoginWindow_uid0', window: login },
			],
		};
		await run(gate, main, login);
	} finally {
		gate.notifyPluginFrontendLoaded('core');
		gate.notifyPluginFrontendLoaded('plugin');
		gate.notifyStartupThemeReady();
		(window as any).g_PopupManager = manager;
	}
}

function expectHidden(windowRef: Window, hidden: boolean) {
	expect(windowRef.document.documentElement.classList.contains(gateClass)).toBe(hidden);
	expect(windowRef.document.getElementById('millennium-startup-gate-style') !== null).toBe(hidden);
}

test('breadcrumbs present before arming do not skip theme or frontend waiting', async () => {
	await withGate('breadcrumb-before-arm', async (gate, main, login) => {
		main.document.documentElement.classList.add('MillenniumWindow_MainSteamWindow');
		login.document.documentElement.classList.add('MillenniumWindow_DesktopLoginWindow');
		gate.armStartupGate(['core', 'plugin']);
		expectHidden(main, true);
		expectHidden(login, true);
		let calls = 0;
		gate.afterStartup(() => calls++);
		gate.notifyPluginFrontendLoaded('core');
		gate.notifyPluginFrontendLoaded('plugin');
		await Bun.sleep(25);
		expect(calls).toBe(0);
		expectHidden(main, true);
		expectHidden(login, true);

		// One completed window must not hide an unfinished login window.
		main.document.documentElement.setAttribute(readyAttribute, 'true');
		gate.notifyStartupThemeReady(main);
		await Bun.sleep(5);
		expect(calls).toBe(0);
		expectHidden(login, true);
		login.document.documentElement.setAttribute(readyAttribute, 'true');
		gate.notifyStartupThemeReady(login);
		await Bun.sleep(5);
		expect(calls).toBe(1);
		expectHidden(main, false);
		expectHidden(login, false);
	});
});

test('breadcrumbs added during injection do not release a gate with loaded frontends', async () => {
	await withGate('breadcrumb-during-injection', async (gate, main, login) => {
		gate.armStartupGate(['core']);
		let calls = 0;
		gate.afterStartup(() => calls++);
		main.document.documentElement.classList.add('MillenniumWindow_MainSteamWindow');
		login.document.documentElement.classList.add('MillenniumWindow_DesktopLoginWindow');
		gate.notifyPluginFrontendLoaded('core');
		await Bun.sleep(25);
		expect(calls).toBe(0);
		expectHidden(main, true);
		expectHidden(login, true);
		main.document.documentElement.setAttribute(readyAttribute, 'true');
		login.document.documentElement.setAttribute(readyAttribute, 'true');
		// The polling fallback observes the actual completion attributes.
		for (let attempt = 0; !calls && attempt < 100; attempt++) await Bun.sleep(5);
		expect(calls).toBe(1);
		expectHidden(main, false);
		expectHidden(login, false);
	});
});

test('deferred work still waits for all blocking frontends after the theme settles', async () => {
	await withGate('blocking-frontends', async (gate, main, login) => {
		gate.armStartupGate(['core', 'plugin']);
		let calls = 0;
		gate.afterStartup(() => calls++);
		gate.notifyPluginFrontendLoaded('core');
		gate.notifyStartupThemeReady(main);
		gate.notifyStartupThemeReady(login);
		await Bun.sleep(5);
		expect(calls).toBe(0);
		gate.notifyPluginFrontendLoaded('plugin');
		gate.notifyPluginFrontendLoaded('plugin');
		await Bun.sleep(5);
		expect(calls).toBe(1);
	});
});

test('a SharedJSContext reload skips hiding only windows with completion attributes', async () => {
	await withGate('already-themed-reload', async (gate, main, login) => {
		main.document.documentElement.setAttribute(readyAttribute, 'true');
		login.document.documentElement.setAttribute(readyAttribute, 'true');
		gate.armStartupGate(['core']);
		expectHidden(main, false);
		expectHidden(login, false);
		let calls = 0;
		gate.afterStartup(() => calls++);
		await Bun.sleep(5);
		expect(calls).toBe(1);
	});
});
