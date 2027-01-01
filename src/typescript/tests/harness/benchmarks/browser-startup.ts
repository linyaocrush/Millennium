/** Synthetic browser initialization benchmark; run with Bun from any directory. */
import { GlobalRegistrator } from '@happy-dom/global-registrator';

GlobalRegistrator.register({ url: 'https://steamloopback.host/' });
const { Millennium } = await import('../../../sdk/src/millennium-api');
const { appendBrowserStyles } = await import('../../../sdk/src/browser-init');
const colors = Object.fromEntries(Array.from({ length: 32 }, (_, index) => [`color${index}Rgb`, `${index}, 32, 64`]));
const quickCss = ':root { --bench: 1; }\n'.repeat(3000);
const latencyMs = 2;
let calls = 0;
let serializedResponseBytes = 0;
const stringify = JSON.stringify;
JSON.stringify = ((value: unknown, ...args: unknown[]) => {
	const result = Reflect.apply(stringify, JSON, [value, ...args]);
	if (value === colors || value === quickCss) serializedResponseBytes += Buffer.byteLength(result);
	return result;
}) as typeof JSON.stringify;

(window as any).__private_millennium_ffi_do_not_use__ = (payload: string) => {
	const request = JSON.parse(payload);
	calls++;
	const value = request.data.methodName === 'Core_GetSystemColors' ? colors : quickCss;
	setTimeout(() => {
		(window.MILLENNIUM_PRIVATE_INTERNAL_FOREIGN_FUNCTION_INTERFACE_DO_NOT_USE as any).__handleResponse(request.call_id, {
			success: true,
			returnJson: value,
		});
	}, latencyMs);
};

function resetStyles() {
	document.getElementById('SystemAccentColorInject')?.remove();
	document.getElementById('MillenniumQuickCss')?.remove();
}

function appendStyle(id: string, text: string) {
	const style = document.createElement('style');
	style.id = id;
	style.textContent = text;
	document.head.appendChild(style);
}

async function previous() {
	const values = JSON.parse(await Millennium.callServerMethod('core', 'Core_GetSystemColors'));
	const entries = Object.entries(values)
		.map(([key, value]) => `--SystemAccentColor${key.replace(/Rgb$/, '-RGB').replace(/^./, (char) => char.toUpperCase())}: ${value};`)
		.join('\n');
	appendStyle('SystemAccentColorInject', `:root {\n${entries}\n}`);
	try {
		appendStyle('MillenniumQuickCss', JSON.parse(await Millennium.callServerMethod('core', 'Core_LoadQuickCss')));
	} catch {}
}

function result() {
	return [...document.head.querySelectorAll('style')].map((style) => [style.id, style.textContent]);
}

async function measure(run: () => Promise<void>) {
	for (let warmup = 0; warmup < 2; warmup++) {
		resetStyles();
		await run();
	}
	const startCalls = calls;
	const startSerialized = serializedResponseBytes;
	const samples: number[] = [];
	for (let sample = 0; sample < 15; sample++) {
		resetStyles();
		const start = performance.now();
		await run();
		samples.push(performance.now() - start);
	}
	samples.sort((left, right) => left - right);
	return { medianMs: samples[7], p95Ms: samples[14], calls: (calls - startCalls) / 15, extraResponseSerializedBytes: (serializedResponseBytes - startSerialized) / 15 };
}

try {
	await previous();
	const expected = stringify(result());
	resetStyles();
	await appendBrowserStyles();
	if (stringify(result()) !== expected) throw new Error('Browser style results differ');
	console.log(`Bun ${Bun.version}; synthetic ${latencyMs} ms bridge delay; 15 samples after 2 warmups`);
	console.log('previous', await measure(previous));
	console.log('current', await measure(appendBrowserStyles));
	console.log('This measures simulated bridge latency and DOM application, not actual Steam startup.');
} finally {
	JSON.stringify = stringify;
	GlobalRegistrator.unregister();
}
