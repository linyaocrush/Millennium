import { describe, expect, test } from 'bun:test';
import { ListSortOrder, sortListItems } from '../../frontend/utils/list-sort';

const items = [
	{ name: 'plugin 10', enabled: true },
	{ name: 'Plugin 2', enabled: false },
	{ name: 'Éclair', enabled: true },
	{ name: 'eclair', enabled: false },
	{ name: '主题', enabled: true },
];
const name = (item: (typeof items)[number]) => item.name;
const enabled = (item: (typeof items)[number]) => item.enabled;
const byName = (a: (typeof items)[number], b: (typeof items)[number]) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true });

describe('list sorting', () => {
	test('matches locale collation and numeric name ordering', () => {
		expect(sortListItems(items, ListSortOrder.Name, name, enabled)).toEqual([...items].sort(byName));
	});

	test('keeps enabled groups in the same locale order', () => {
		expect(sortListItems(items, ListSortOrder.EnabledFirst, name, enabled)).toEqual(
			[...items].sort((a, b) => Number(b.enabled) - Number(a.enabled) || byName(a, b)),
		);
	});

	test('preserves the source order and object identities', () => {
		const source = [...items];
		const sorted = sortListItems(source, ListSortOrder.Name, name, enabled);
		expect(source).toEqual(items);
		expect(sorted).not.toBe(source);
		for (const item of sorted) expect(source.includes(item)).toBe(true);
		const unchanged = sortListItems(source, ListSortOrder.Default, name, enabled);
		expect(unchanged).toEqual(source);
		expect(unchanged).not.toBe(source);
	});
});
