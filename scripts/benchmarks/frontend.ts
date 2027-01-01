/**
 * Run from the repository root with: bun scripts/benchmarks/frontend.ts
 * These synthetic microbenchmarks compare isolated frontend operations.
 * They do not measure Steam startup or end-to-end UI responsiveness.
 */
import { ListSortOrder, sortListItems } from '../../src/typescript/frontend/utils/list-sort';
import { enabledPluginIndices } from '../../src/typescript/frontend/utils/plugin-list';

const plugins = Array.from({ length: 5000 }, (_, index) => ({ enabled: index % 3 !== 0 }));
const items = Array.from({ length: 1000 }, (_, index) => ({ name: 'Plugin ' + ((index * 7919) % 1000), enabled: index % 3 !== 0 }));
const previousIndices = () =>
	plugins
		.map((plugin, index) => ({ plugin, index }))
		.filter(({ plugin }) => plugin.enabled)
		.reduce<Record<number, boolean>>((acc, { index }) => ({ ...acc, [index]: true }), {});
const currentIndices = () => enabledPluginIndices(plugins);
const previousSort = () => [...items].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }));
const currentSort = () =>
	sortListItems(
		items,
		ListSortOrder.Name,
		(item) => item.name,
		(item) => item.enabled,
	);

if (JSON.stringify(previousIndices()) !== JSON.stringify(currentIndices())) throw new Error('Checkbox results differ');
if (JSON.stringify(previousSort()) !== JSON.stringify(currentSort())) throw new Error('Sort results differ');

let checksum = 0;
function measure(run: () => object): number {
	for (let warmup = 0; warmup < 2; warmup++) run();
	const samples: number[] = [];
	for (let sample = 0; sample < 7; sample++) {
		const start = performance.now();
		const result = run();
		samples.push(performance.now() - start);
		checksum += Object.keys(result).length;
	}
	return samples.sort((a, b) => a - b)[3];
}

const results = [
	{ task: 'Build checked indices (5000 plugins)', previous: measure(previousIndices), current: measure(currentIndices) },
	{ task: 'Sort names (1000 plugins)', previous: measure(previousSort), current: measure(currentSort) },
];
console.log('Bun', Bun.version, '- median of 7 runs after 2 warmups; synthetic inputs; milliseconds per operation');
console.log('Microbenchmarks only; these results do not measure Steam startup or end-to-end UI responsiveness.');
for (const result of results) {
	console.log(result.task, JSON.stringify({ previous: result.previous, current: result.current, speedup: result.previous / result.current }));
}
console.log('Result checksum:', checksum);
