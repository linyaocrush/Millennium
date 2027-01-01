import { afterAll, expect, mock, test } from 'bun:test';

type ClassModule = Record<string, string>;
type VirtualModule = { view: ClassModule; values: ClassModule };
let virtualModules: VirtualModule[] = [];
const definitions = [
	{ n: 'First,Shared,Missing', v: { First: 'first_hash', Shared: 'shared_first_hash' } },
	{ n: 'Second,Shared', v: { Second: 'second_hash', Shared: 'shared_second_hash' } },
];

mock.module('../../sdk/src/sharedjscontext/class-map-data', () => ({ CLASS_MAP_MODULES: definitions }));
mock.module('../../sdk/src/sharedjscontext/module-registry', () => ({
	findAllModules: () => [],
	isClassModule: () => false,
	millenniumClassMaps: [],
	registerVirtualModules: (provider: () => VirtualModule[]) => {
		virtualModules = provider();
	},
}));

const style = document.createElement('style');
style.textContent = '.first_hash,.shared_first_hash,.second_hash,.shared_second_hash {}';
document.head.appendChild(style);
const { findClassModule } = await import('../../sdk/src/sharedjscontext/class-mapper');

afterAll(() => {
	style.remove();
	mock.restore();
});

test('class module lookup keeps first-match order and returns actual values', () => {
	expect(virtualModules).toHaveLength(2);
	for (let pass = 0; pass < 3; pass++) {
		expect(findClassModule((m) => m.Shared)).toBe(virtualModules[0].values);
		expect(findClassModule((m) => m.Second)).toBe(virtualModules[1].values);
		expect(findClassModule((m) => m.NotDeclared)).toBeUndefined();
	}
});

test('class lookup keeps declared missing names visible only to the filter', () => {
	let keys: string[] = [];
	let missingDescriptor: PropertyDescriptor | undefined;
	const found = findClassModule((module) => {
		if (!module.Missing) return false;
		expect('Missing' in module).toBe(true);
		expect(module[Symbol.iterator]).toBeUndefined();
		keys = Object.keys(module);
		missingDescriptor = Object.getOwnPropertyDescriptor(module, 'Missing');
		return true;
	});
	expect(keys).toEqual(['First', 'Shared', 'Missing']);
	expect(missingDescriptor).toEqual({ configurable: true, enumerable: true, writable: false, value: undefined });
	expect(found).toBe(virtualModules[0].values);
	expect(found).not.toHaveProperty('Missing');
});

test('lookup views continue reading live values after a returned module is changed', () => {
	const values = findClassModule((m) => m.First)!;
	const original = values.First;
	try {
		values.First = 'changed_hash';
		expect(findClassModule((m) => m.First === 'changed_hash')).toBe(values);
		expect(findClassModule((m) => m.First === original)).toBeUndefined();
		delete values.First;
		expect(findClassModule((m) => m.First === true)).toBe(values);
	} finally {
		values.First = original;
	}
});
