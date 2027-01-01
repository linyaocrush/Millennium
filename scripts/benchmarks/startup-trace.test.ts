import { afterEach, expect, spyOn, test } from 'bun:test';
import { startupTracingEnabled, traceStartup } from '../../src/typescript/sdk/src/sharedjscontext/startup-trace';

const previous = (globalThis as any).window;
afterEach(() => {
	(globalThis as any).window = previous;
});

test('disabled startup tracing emits nothing and handles missing window', () => {
	const consoleSpy = spyOn(console, 'debug').mockImplementation(() => {});
	try {
		(globalThis as any).window = {};
		expect(startupTracingEnabled()).toBe(false);
		traceStartup('disabled');
		(globalThis as any).window = undefined;
		traceStartup('server');
		expect(consoleSpy).not.toHaveBeenCalled();
	} finally {
		consoleSpy.mockRestore();
	}
});

test('enabled tracing uses one clock sample and catches console failures', () => {
	(globalThis as any).window = { __MILLENNIUM_STARTUP_TRACE__: true };
	const consoleSpy = spyOn(console, 'debug').mockImplementation(() => {});
	try {
		traceStartup('test', { value: 1 });
		const payload = JSON.parse(String(consoleSpy.mock.calls[0][0]).slice('[MillenniumStartup] '.length));
		expect(payload.event).toBe('test');
		expect(payload.frontend_epoch_ms).toBe(payload.context + payload.frontend_monotonic_ms);
		consoleSpy.mockImplementation(() => {
			throw new Error('console unavailable');
		});
		expect(() => traceStartup('failure')).not.toThrow();
	} finally {
		consoleSpy.mockRestore();
	}
});
