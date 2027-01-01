import { afterEach, beforeEach, expect, test } from 'bun:test';
import { addPluginDOMBreadCrumbs, appendAccentColor, appendBrowserStyles, appendQuickCss } from '../../sdk/src/browser-init';
import Bootstrap from '../../sdk/src/index';

const stub = globalThis.__steambrew_test_stub__;
const colorId = 'SystemAccentColorInject';
const quickId = 'MillenniumQuickCss';

function removeStyles() {
	document.getElementById(colorId)?.remove();
	document.getElementById(quickId)?.remove();
	document.documentElement.removeAttribute('data-millennium-plugin');
	document.documentElement.classList.remove('MillenniumWindow_SteamBrowser');
}

beforeEach(() => {
	stub.reset();
	removeStyles();
});
afterEach(removeStyles);

test('browser styles prefetch both routes and apply raw values in cascade order', async () => {
	const initialization = appendBrowserStyles();
	expect(stub.calls.map((call) => call.data.methodName)).toEqual(['Core_GetSystemColors', 'Core_LoadQuickCss']);
	const [colors, quick] = stub.calls;
	stub.respond(quick.call_id, ':root { --quick: 1; }');
	await Bun.sleep(1);
	expect(document.getElementById(quickId)).toBeNull();
	const rawColors = Object.defineProperty({ accentRgb: '1, 2, 3', dark: '#123456' }, 'toJSON', {
		value: () => {
			throw new Error('raw colors must not be serialized');
		},
	});
	stub.respond(colors.call_id, rawColors);
	await initialization;
	await addPluginDOMBreadCrumbs(['core', 'example']);
	expect(document.getElementById(colorId)?.textContent).toContain('--SystemAccentColorAccent-RGB: 1, 2, 3;');
	expect(document.getElementById(quickId)?.textContent).toBe(':root { --quick: 1; }');
	expect([...document.head.querySelectorAll(`#${colorId}, #${quickId}`)].map((style) => style.id)).toEqual([colorId, quickId]);
	expect(document.documentElement.getAttribute('data-millennium-plugin')).toBe('core example');
});

test('accent colors are applied while optional Quick CSS is still pending', async () => {
	const initialization = appendBrowserStyles();
	const [colors, quick] = stub.calls;
	stub.respond(colors.call_id, { accent: '#112233' });
	await Bun.sleep(1);
	expect(document.getElementById(colorId)).not.toBeNull();
	expect(document.getElementById(quickId)).toBeNull();
	stub.respond(quick.call_id, 'body { color: red; }');
	await initialization;
});

test('an early Quick CSS failure remains optional while colors are pending', async () => {
	const initialization = appendBrowserStyles();
	const [colors, quick] = stub.calls;
	stub.fail(quick.call_id, 'quick css unavailable');
	await Bun.sleep(1);
	stub.respond(colors.call_id, { accent: '#112233' });
	await initialization;
	expect(document.getElementById(colorId)).not.toBeNull();
	expect(document.getElementById(quickId)).toBeNull();
});

test('system color failures still reject initialization and leave prefetched CSS unapplied', async () => {
	const initialization = appendBrowserStyles();
	const failure = expect(initialization).rejects.toThrow('system colors unavailable');
	const [colors, quick] = stub.calls;
	stub.respond(quick.call_id, 'body { color: red; }');
	stub.fail(colors.call_id, 'system colors unavailable');
	await failure;
	expect(document.getElementById(colorId)).toBeNull();
	expect(document.getElementById(quickId)).toBeNull();
});

test('individual style helpers retain their behavior and do not add duplicate styles', async () => {
	const colors = appendAccentColor();
	stub.respond(stub.lastCall!.call_id, { accent: '#123456' });
	await colors;
	const quick = appendQuickCss();
	stub.respond(stub.lastCall!.call_id, 'body { color: red; }');
	await quick;
	const again = appendBrowserStyles();
	const calls = stub.calls.slice(-2);
	stub.respond(calls[0].call_id, { accent: '#abcdef' });
	stub.respond(calls[1].call_id, 'body { color: blue; }');
	await again;
	expect(document.head.querySelectorAll(`#${colorId}`)).toHaveLength(1);
	expect(document.head.querySelectorAll(`#${quickId}`)).toHaveLength(1);
	expect(document.getElementById(colorId)?.textContent).toContain('#123456');
	expect(document.getElementById(quickId)?.textContent).toBe('body { color: red; }');
});

test('browser bootstrap waits for ordered styles and plugin markers before loading scripts', async () => {
	const stages: string[] = [];
	class TestBootstrap extends Bootstrap {
		init() {}
		async appendShimsToDOM(shims: string[]) {
			expect(shims).toEqual(['legacy.js']);
			expect(document.getElementById(colorId)).not.toBeNull();
			expect(document.getElementById(quickId)).not.toBeNull();
			expect(document.documentElement.getAttribute('data-millennium-plugin')).toBe('example');
			stages.push('scripts');
		}
		async importShimsInContext(shims: string[]) {
			expect(shims).toEqual(['context.js']);
			stages.push('context');
		}
	}
	const initialization = new TestBootstrap().startBrowser(['example'], ['legacy.js'], ['context.js']);
	for (let attempt = 0; stub.calls.length < 2 && attempt < 100; attempt++) await Bun.sleep(1);
	expect(stub.calls).toHaveLength(2);
	const [colors, quick] = stub.calls;
	stub.respond(quick.call_id, 'body { color: red; }');
	await Bun.sleep(1);
	expect(stages).toEqual([]);
	expect(document.documentElement.hasAttribute('data-millennium-plugin')).toBe(false);
	stub.respond(colors.call_id, { accent: '#123456' });
	await initialization;
	expect(stages).toEqual(['scripts', 'context']);
});
