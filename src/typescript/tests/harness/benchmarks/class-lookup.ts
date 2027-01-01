/** SDK class lookup microbenchmark; run from the repository root with Bun. */
import { mock } from 'bun:test';
import { CLASS_MAP_MODULES } from '../../../sdk/src/sharedjscontext/class-map-data';

type ClassModule = Record<string, string>;
type ClassFilter = (module: any) => boolean;
type VirtualModule = { view: ClassModule; values: ClassModule };
let virtualModules: VirtualModule[] = [];

mock.module('../../../sdk/src/sharedjscontext/module-registry', () => ({
	findAllModules: () => [],
	isClassModule: () => false,
	millenniumClassMaps: [],
	registerVirtualModules: (provider: () => VirtualModule[]) => {
		virtualModules = provider();
	},
}));

// Use the checked-in map and make every mapped class visible to the CSSOM scan.
// No Steam/DOM startup, disk I/O, or CSS parsing is included in the timed region.
const hashes = new Set(CLASS_MAP_MODULES.flatMap(({ v }) => Object.values(v)));
const previousDocument = Object.getOwnPropertyDescriptor(globalThis, 'document');
Object.defineProperty(globalThis, 'document', {
	configurable: true,
	value: { styleSheets: [{ cssRules: [{ selectorText: [...hashes].map((hash) => `.${hash}`).join(',') }] }] },
});
const { findClassModule } = await import('../../../sdk/src/sharedjscontext/class-mapper');

const filters: ClassFilter[] = [
	(m) => m.Title && m.QuickAccessMenu,
	(m) => m.ScrollPanel,
	(m) => m.GamepadDialogContent && !m.BindingButtons,
	(m) => m.BatteryPercentageLabel && m.PanelSection && !m['vr-dashboard-bar-height'] && !m.QuickAccessMenu && !m.QuickAccess && !m.PerfProfileInfo,
	(m) => m.OOBEUpdateStatusContainer,
	(m) => m.PlayBarDetailLabel,
	(m) => m.SliderControlPanelGroup,
	(m) => m.TopCapsule,
	(m) => m.HeaderLoaded,
	(m) => m.BasicUiRoot,
	(m) => m.GamepadTabbedPage,
	(m) => m.BasicContextMenuModal,
	(m) => m.AchievementListItemBase && !m.Page,
	(m) => m.AchievementListItemBase && m.Page,
	(m) => m.AppRunningControls && m.OverlayAchievements,
	(m) => m.AppDetailsRoot,
	(m) => m.SpinnerLoaderContainer,
	(m) => m.QuickAccessFooter,
	(m) => m.PlayButtonContainer,
	(m) => m.LongTitles && m.GreyBackground,
	(m) => m.GamepadLibrary,
	(m) => m.FocusRingRoot,
	(m) => m.SearchAndTitleContainer,
	(m) => m.MainBrowserContainer,
	(m) => m.DeferredSettingLabel,
	(m) => m.FieldLabel && !m.GyroButtonPickerDialog && !m.ControllerOutline && !m.AwaitingEmailConfIcon,
	(m) => m.PagedSettingsDialog_PageList,
	(m) => m.SettingsTitleBar && m.SettingsDialogButton,
	(m) => m.ShortTemplate,
	(m) => m.BrowserWrapper && m.Browser,
];

const table = virtualModules.map(({ view, values }) => ({ names: new Set(Object.keys(view)), values }));
function previous(filter: ClassFilter) {
	return table.find((module) => {
		return filter(
			new Proxy(module.values, {
				get: (target, prop) => (typeof prop === 'string' ? (target[prop] ?? (module.names.has(prop) ? true : undefined)) : undefined),
				has: (_, prop) => typeof prop === 'string' && module.names.has(prop),
				ownKeys: () => [...module.names],
				getOwnPropertyDescriptor: (target, prop) =>
					typeof prop === 'string' && module.names.has(prop) ? { configurable: true, enumerable: true, value: target[prop] } : undefined,
			}),
		);
	})?.values;
}

const rounds = 101;
const warmups = 10;
const samples = { previous: [] as number[], current: [] as number[] };
type Lookup = (filter: ClassFilter) => ClassModule | void;
const run = (lookup: Lookup) => filters.map((filter) => lookup(filter));
const measure = (lookup: Lookup) => {
	const started = performance.now();
	run(lookup);
	return performance.now() - started;
};

try {
	if (!table.length) throw new Error('Expected bundled class map modules');
	let proxiesPerPass = 0;
	const expected = filters.map((filter) =>
		previous((module) => {
			proxiesPerPass++;
			return filter(module);
		}),
	);
	const current = run(findClassModule);
	if (expected.some((value, index) => value !== current[index])) throw new Error('Class lookup results differ');
	for (let round = 0; round < warmups; round++) {
		run(previous);
		run(findClassModule);
	}
	for (let round = 0; round < rounds; round++) {
		// Alternate order to reduce sustained-load or JIT ordering bias.
		for (const name of round % 2 ? (['current', 'previous'] as const) : (['previous', 'current'] as const)) {
			samples[name].push(measure(name === 'previous' ? previous : findClassModule));
		}
	}
	const summarize = (values: number[]) => {
		const sorted = [...values].sort((a, b) => a - b);
		return { medianMs: sorted[Math.floor(sorted.length / 2)], p95Ms: sorted[Math.ceil(sorted.length * 0.95) - 1] };
	};
	console.log(
		JSON.stringify(
			{
				bun: Bun.version,
				modules: table.length,
				queries: filters.length,
				rounds,
				warmups,
				matched: expected.filter(Boolean).length,
				previous: { ...summarize(samples.previous), extraLookupProxiesPerPass: proxiesPerPass },
				current: { ...summarize(samples.current), extraLookupProxiesPerPass: 0 },
				samples,
			},
			null,
			2,
		),
	);
	console.log('Microbenchmark only: this does not measure actual Steam startup or CSSOM/map initialization.');
} finally {
	if (previousDocument) Object.defineProperty(globalThis, 'document', previousDocument);
	else Reflect.deleteProperty(globalThis, 'document');
	mock.restore();
}
