import { expect, test } from 'bun:test';
import { analyzeRun, statistics, summarize, type RunMetadata, type TraceRow } from './startup-report';

const metadata: RunMetadata = { schema: 1, label: 'baseline', revision: 'test', cache_state: 'warm', warmup: false, process_start_epoch_ms: 1000, trace_file: 'run.jsonl' };
const native = (event: string, offset: number, data: any = null): TraceRow => ({ schema: 1, event, epoch_ms: 1000 + offset, monotonic_ms: 5000 + offset, data });
const front = (event: string, offset: number, data: any = {}, context = 50): TraceRow =>
	native('frontend', offset, { event, context, data, frontend_epoch_ms: 1000 + offset, frontend_monotonic_ms: offset });
const complete = (): TraceRow[] => [
	native('platform_attach_started', 10),
	native('engine_init_started', 20),
	native('engine_init_finished', 40),
	native('backends_dispatch_started', 45),
	native('backends_dispatch_finished', 50),
	native('backends_settled', 60, { failed: 'none', expected: 1 }),
	front('gate_armed', 80),
	front('sdk_ready', 100, { api_missing: [] }),
	native('sdk_ready_received', 105, { trace_context: 50, api_missing: [] }),
	front('theme_injection_started', 120, { window_name: 'main' }),
	front('theme_injection_finished', 150, { window_name: 'main' }),
	front('startup_theme_settled', 155, { theme_attribute: true }),
	front('gate_released', 160, { reason: 'ready', pending_plugins: [] }),
];

test('startup report uses OS start and the owning clock for independent stages', () => {
	const run = analyzeRun(metadata, complete());
	expect(run.valid).toBe(true);
	expect(run.stages.engine_constructor_ms).toBe(20);
	expect(run.stages.backends_dispatch_ms).toBe(5);
	expect(run.stages.backends_ready_ms).toBe(15);
	expect(run.stages.gate_ms).toBe(80);
	expect(run.stages.process_to_gate_released_ms).toBe(160);
	expect(run.theme_windows[0].injection_span_ms).toBe(30);
	expect(run.theme_windows[0].attempts).toBe(1);
});

test('CDP delivery delay does not inflate frontend stage durations or endpoints', () => {
	const rows = complete();
	const released = rows.find((row) => row.data?.event === 'gate_released')!;
	released.epoch_ms += 70;
	released.monotonic_ms += 70;
	const run = analyzeRun(metadata, rows);
	expect(run.stages.gate_ms).toBe(80);
	expect(run.stages.process_to_gate_released_ms).toBe(160);
	expect(run.frontend_delivery.find((event) => event.event === 'gate_released')?.delivery_delay_ms).toBe(70);
});

test('capture errors and changed configurations invalidate runs and identities partition groups', () => {
	expect(analyzeRun({ ...metadata, status: 'timeout' }, complete()).issues).toContain('capture_status:timeout');
	expect(analyzeRun({ ...metadata, configuration_changed: true }, complete()).issues).toContain('configuration_changed');
	const a = analyzeRun({ ...metadata, installed_dll_sha256: 'a' }, complete());
	const b = analyzeRun({ ...metadata, installed_dll_sha256: 'b' }, complete());
	expect(summarize([a, b])).toHaveLength(2);
});

test('null trace rows invalidate a sample without terminating analysis', () => {
	const run = analyzeRun(metadata, [...complete(), null as unknown as TraceRow]);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('invalid_trace_row');
});

test('native SDK receipt from another context cannot complete the first gate', () => {
	const rows = complete().filter((row) => row.event !== 'sdk_ready_received');
	rows.push(native('sdk_ready_received', 180, { trace_context: 99, api_missing: [] }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('missing:sdk_ready_received');
});

test('frontend clock orders overlapping window attempts despite reversed CDP receipt order', () => {
	const rows = complete();
	const later = front('theme_injection_started', 130, { window_name: 'main' });
	const earlier = rows.find((row) => row.data?.event === 'theme_injection_started')!;
	earlier.monotonic_ms += 20;
	earlier.epoch_ms += 20;
	rows.push(later, front('theme_injection_finished', 151, { window_name: 'main' }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(true);
	expect(run.theme_windows).toHaveLength(1);
	expect(run.theme_windows[0]).toMatchObject({ attempts: 2, completions: 2, injection_span_ms: 31 });
	expect(run.frontend_delivery.filter((event) => event.event === 'theme_injection_started').map((event) => event.frontend_epoch_ms)).toEqual([1120, 1130]);
});

test('completed login injections cannot hide a main window that finishes after the first gate', () => {
	const rows = complete();
	for (const row of rows.filter((row) => row.data?.data?.window_name === 'main')) row.data.data = { window_name: 'SP DesktopLoginWindow_uid0', window_id: 1 };
	rows.push(front('theme_injection_started', 130, { window_name: 'SP Desktop_uid0', window_id: 2 }));
	rows.push(front('theme_injection_finished', 170, { window_name: 'SP Desktop_uid0', window_id: 2 }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('startup_theme_incomplete:SP Desktop_uid0:2');
	expect(run.theme_windows.find((window) => window.window_id === 2)).toMatchObject({ attempts: 1, completions: 0 });
	expect(summarize([run])[0].included).toBe(0);
});

test('overlapping startup window attempts require a completion for every attempt before the gate', () => {
	const rows = complete();
	for (const row of rows.filter((row) => row.data?.data?.window_name === 'main')) row.data.data = { window_name: 'SP Desktop_uid0', window_id: 1 };
	rows.push(front('theme_injection_started', 130, { window_name: 'SP Desktop_uid0', window_id: 1 }));
	rows.push(front('theme_injection_finished', 170, { window_name: 'SP Desktop_uid0', window_id: 1 }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('startup_theme_incomplete:SP Desktop_uid0:1');
	expect(run.theme_windows[0]).toMatchObject({ attempts: 2, completions: 1 });
});

test('unfinished menus and startup windows first injected after the gate do not invalidate startup', () => {
	const rows = complete();
	for (const row of rows.filter((row) => row.data?.data?.window_name === 'main')) row.data.data = { window_name: 'SP Desktop_uid0', window_id: 1 };
	rows.push(front('theme_injection_started', 130, { window_name: 'contextmenu_1_uid0', window_id: 2 }));
	rows.push(front('theme_injection_started', 180, { window_name: 'SP Desktop_uid1', window_id: 3 }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(true);
	expect(run.theme_windows).toHaveLength(2);
	expect(run.theme_windows.find((window) => window.window_id === 2)).toMatchObject({ attempts: 1, completions: 0 });
	expect(run.post_gate_event_count).toBe(1);
});

test('all login and desktop window attempts completing before the gate remain healthy', () => {
	const rows = complete();
	for (const row of rows.filter((row) => row.data?.data?.window_name === 'main')) row.data.data = { window_name: 'SP DesktopLoginWindow_uid0', window_id: 1 };
	rows.push(front('theme_injection_started', 125, { window_name: 'SP Desktop_uid3', window_id: 2 }));
	rows.push(front('theme_injection_started', 130, { window_name: 'SP Desktop_uid3', window_id: 2 }));
	rows.push(front('theme_injection_finished', 145, { window_name: 'SP Desktop_uid3', window_id: 2 }));
	rows.push(front('theme_injection_finished', 155, { window_name: 'SP Desktop_uid3', window_id: 2 }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(true);
	expect(run.theme_windows.find((window) => window.window_id === 2)).toMatchObject({ attempts: 2, completions: 2, injection_span_ms: 30 });
});

test('an unmatched earlier finish cannot complete a later startup window attempt', () => {
	const rows = complete();
	rows.push(front('theme_injection_finished', 110, { window_name: 'SP Desktop_uid0', window_id: 2 }));
	rows.push(front('theme_injection_started', 130, { window_name: 'SP Desktop_uid0', window_id: 2 }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('startup_theme_incomplete:SP Desktop_uid0:2');
});

test('later window errors and injections remain raw but cannot change first-gate startup status', () => {
	const rows = complete();
	rows.push(front('theme_injection_started', 180, { window_name: 'later_menu' }));
	rows.push(front('theme_resource_settled', 190, { status: 'timeout' }));
	rows.push(front('frontend_failed', 195, { plugin: 'later_plugin' }));
	rows.push(front('theme_injection_finished', 200, { window_name: 'later_menu' }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(true);
	expect(run.theme_windows).toHaveLength(1);
	expect(run.theme_windows[0].window_name).toBe('main');
	expect(run.post_gate_event_count).toBe(4);
	expect(run.raw_event_count).toBe(rows.length);
	expect(run.frontend_delivery.some((event) => event.event === 'frontend_failed')).toBe(true);
});

test('first frontend gate is chosen by frontend epoch instead of delayed delivery', () => {
	const rows = complete();
	const firstGate = front('gate_armed', 70, {}, 49);
	firstGate.monotonic_ms += 200;
	firstGate.epoch_ms += 200;
	rows.push(firstGate);
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('missing:gate_released');
});

test('metadata process ID rejects foreign and missing PIDs without mixing endpoints', () => {
	const rows = complete().map((row) => ({ ...row, pid: 42 }));
	expect(analyzeRun({ ...metadata, process_id: 42 }, rows).valid).toBe(true);
	const receipt = rows.find((row) => row.event === 'sdk_ready_received')!;
	receipt.pid = 99;
	const mismatch = analyzeRun({ ...metadata, process_id: 42 }, rows);
	expect(mismatch.issues).toContain('trace_pid_mismatch');
	expect(mismatch.issues).toContain('missing:sdk_ready_received');
	delete (receipt as TraceRow).pid;
	expect(analyzeRun({ ...metadata, process_id: 42 }, rows).issues).toContain('missing_trace_pid');
});

test('dispatch completion and previous frontend contexts cannot substitute missing readiness', () => {
	const rows = complete().filter((row) => row.event !== 'backends_settled' && !(row.event === 'frontend' && row.data.event === 'sdk_ready'));
	rows.push(front('sdk_ready', 70, { api_missing: [] }, 49));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('missing:backends_settled');
	expect(run.issues).toContain('missing:sdk_ready');
});

test('timeouts, failed backends, resources and theme failures remain visible and excluded', () => {
	const rows = complete();
	rows.push(front('theme_resource_settled', 125, { status: 'timeout' }));
	rows.push(front('frontend_failed', 130, { plugin: 'failed' }));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('theme_resource:timeout');
	expect(run.issues).toContain('frontend_failed');
	expect(summarize([run])[0].included).toBe(0);
	expect(summarize([run])[0].failures).toHaveLength(1);
});

test('first gate context stays incomplete when a later reload succeeds', () => {
	const rows = complete();
	rows.unshift(front('gate_armed', 65, {}, 49));
	const run = analyzeRun(metadata, rows);
	expect(run.valid).toBe(false);
	expect(run.issues).toContain('missing:gate_released');
});

test('warmups and failed runs are excluded without being discarded', () => {
	const a = analyzeRun(metadata, complete());
	const warmup = analyzeRun({ ...metadata, warmup: true }, complete());
	const failed = analyzeRun(metadata, []);
	const [group] = summarize([a, warmup, failed]);
	expect(group.samples).toBe(3);
	expect(group.included).toBe(1);
	expect(group.warmups).toBe(1);
	expect(group.failures).toHaveLength(1);
	expect(group.stages.gate_ms).toEqual({ count: 1, median_ms: 80, p95_ms: 80 });
});

test('median and nearest-rank P95 handle even counts and never mutate raw samples', () => {
	const input = [4, 1, 3, 2];
	expect(statistics(input)).toEqual({ count: 4, median_ms: 2.5, p95_ms: 4 });
	expect(input).toEqual([4, 1, 3, 2]);
	expect(statistics([])).toEqual({ count: 0, median_ms: null, p95_ms: null });
});
