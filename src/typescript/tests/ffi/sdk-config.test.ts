import { expect, test } from 'bun:test';
import { ffi, pluginConfig } from '../../sdk/src/millennium-api';

test('plugin config returns the decoded native value without serializing it again', async () => {
	const stub = globalThis.__steambrew_test_stub__;
	const value = { nested: { enabled: true }, array: [null, 3, '中文'] };
	const pending = pluginConfig.getAll('example');
	stub.respond(stub.lastCall!.call_id, value);
	// The native response already contains the parsed object.
	expect(await pending).toBe(value);
});

test('failed FFI serialization releases the pending request', async () => {
	const binder = window.MILLENNIUM_PRIVATE_INTERNAL_FOREIGN_FUNCTION_INTERFACE_DO_NOT_USE as any;
	const initialSize = binder.pendingRequests.size;
	const cyclic: any = {};
	cyclic.self = cyclic;
	await expect(ffi('example', 'serialize')(cyclic)).rejects.toBeInstanceOf(TypeError);
	expect(binder.pendingRequests.size).toBe(initialSize);
});

test('a synchronous native binding error releases the pending request', async () => {
	const binder = window.MILLENNIUM_PRIVATE_INTERNAL_FOREIGN_FUNCTION_INTERFACE_DO_NOT_USE as any;
	const initialSize = binder.pendingRequests.size;
	const bridge = (window as any).__private_millennium_ffi_do_not_use__;
	const failure = new Error('native binding unavailable');
	try {
		(window as any).__private_millennium_ffi_do_not_use__ = () => {
			throw failure;
		};
		await expect(ffi('example', 'fail')()).rejects.toBe(failure);
		expect(binder.pendingRequests.size).toBe(initialSize);
	} finally {
		(window as any).__private_millennium_ffi_do_not_use__ = bridge;
	}
});
