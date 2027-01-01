import { readdir, readFile, writeFile } from 'node:fs/promises';
import { basename, join, resolve } from 'node:path';

export interface TraceRow {
	schema: number;
	event: string;
	epoch_ms: number;
	monotonic_ms: number;
	data?: any;
}

export interface RunMetadata {
	schema: number;
	label: string;
	revision: string;
	cache_state: string;
	warmup: boolean;
	process_start_epoch_ms: number;
	trace_file: string;
	[key: string]: unknown;
}

interface Event extends TraceRow { context?: number; frontend_monotonic_ms?: number; native_received_epoch_ms?: number; delivery_delay_ms?: number; }

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

export function analyzeRun(metadata: RunMetadata, rows: TraceRow[]) {
	const issues: string[] = [];
	if (metadata.schema !== 1) issues.push('invalid_metadata_schema');
	if (metadata.status !== undefined && metadata.status !== 'gate_observed') issues.push(`capture_status:${metadata.status}`);
	if (metadata.configuration_changed === true) issues.push('configuration_changed');
	const events: Event[] = [];
	for (const row of rows) {
		if (!row || typeof row !== 'object' || row.schema !== 1 || !finite(row.epoch_ms) || !finite(row.monotonic_ms) || typeof row.event !== 'string') {
			issues.push('invalid_trace_row');
			continue;
		}
		if (row.event === 'frontend') {
			if (!row.data || typeof row.data.event !== 'string' || !finite(row.data.context) || !finite(row.data.frontend_epoch_ms) || !finite(row.data.frontend_monotonic_ms)) {
				issues.push('invalid_frontend_row');
				continue;
			}
			events.push({ ...row, event: row.data.event, context: row.data.context, data: row.data.data, epoch_ms: row.data.frontend_epoch_ms, frontend_monotonic_ms: row.data.frontend_monotonic_ms, native_received_epoch_ms: row.epoch_ms, delivery_delay_ms: row.epoch_ms - row.data.frontend_epoch_ms });
		} else events.push(row);
	}
	events.sort((a, b) => a.monotonic_ms - b.monotonic_ms);
	const first = (name: string) => events.find((event) => event.event === name);
	const gate = first('gate_armed');
	const contextEvents = gate ? events.filter((event) => event.context === gate.context) : [];
	const front = (name: string) => contextEvents.find((event) => event.event === name);
	const dispatch = first('backends_dispatch_started');
	const backends = events.find((event) => event.event === 'backends_settled' && dispatch && event.monotonic_ms >= dispatch.monotonic_ms);
	const sdk = front('sdk_ready');
	const released = front('gate_released');
	const attach = first('platform_attach_started');
	const engineStart = first('engine_init_started');
	const engineEnd = first('engine_init_finished');
	const sdkReceived = events.find((event) => event.event === 'sdk_ready_received' && gate && event.data?.trace_context === gate.context);
	const endpoints = { platform_attach_started: attach, engine_init_started: engineStart, engine_init_finished: engineEnd, backends_dispatch_started: dispatch, backends_settled: backends, gate_armed: gate, sdk_ready: sdk, sdk_ready_received: sdkReceived, gate_released: released };
	for (const [name, event] of Object.entries(endpoints)) if (!event) issues.push(`missing:${name}`);
	if (!finite(metadata.process_start_epoch_ms)) issues.push('missing:process_start_epoch_ms');
	if (backends?.data?.failed !== 'none') issues.push('backends_not_all_successful');
	if (released && released.data?.reason !== 'ready') issues.push(`gate_reason:${released.data?.reason ?? 'unknown'}`);
	if (sdk && (!Array.isArray(sdk.data?.api_missing) || sdk.data.api_missing.length)) issues.push('sdk_api_missing');
	if (sdkReceived && (!Array.isArray(sdkReceived.data?.api_missing) || sdkReceived.data.api_missing.length)) issues.push('sdk_native_api_missing');
	for (const event of contextEvents) {
		if (event.event === 'frontend_failed' || event.event === 'frontends_timeout') issues.push(event.event);
		if (event.event === 'theme_resource_settled' && event.data?.status !== 'load') issues.push(`theme_resource:${event.data?.status ?? 'unknown'}`);
		if (event.event === 'startup_theme_settled' && event.data?.theme_attribute !== true) issues.push('theme_not_applied');
	}
	if (released && !contextEvents.some((event) => event.event === 'theme_injection_finished')) issues.push('missing:theme_injection_finished');
	if (released && Array.isArray(released.data?.pending_plugins) && released.data.pending_plugins.length) issues.push('pending_frontends');
	const sinceProcess = (event: Event | undefined) => event && finite(metadata.process_start_epoch_ms) ? event.epoch_ms - metadata.process_start_epoch_ms : null;
	const duration = (start: Event | undefined, end: Event | undefined) => {
		if (!start || !end) return null;
		if (start.context !== undefined && start.context === end.context && finite(start.frontend_monotonic_ms) && finite(end.frontend_monotonic_ms)) return end.frontend_monotonic_ms - start.frontend_monotonic_ms;
		return end.monotonic_ms - start.monotonic_ms;
	};
	const stages = {
		process_to_platform_attach_ms: sinceProcess(attach),
		engine_constructor_ms: duration(engineStart, engineEnd),
		process_to_engine_ready_ms: sinceProcess(engineEnd),
		backends_dispatch_ms: duration(dispatch, first('backends_dispatch_finished')),
		backends_ready_ms: duration(dispatch, backends),
		process_to_backends_ready_ms: sinceProcess(backends),
		process_to_sdk_ready_ms: sinceProcess(sdk),
		process_to_sdk_ready_received_ms: sinceProcess(sdkReceived),
		gate_ms: duration(gate, released),
		process_to_gate_released_ms: sinceProcess(released),
		cdp_connect_to_shared_context_ms: duration(first('cdp_connected'), first('shared_context_attached')),
		shared_context_to_injection_ms: duration(first('shared_context_attached'), first('shims_injection_started')),
		shims_registration_ms: duration(first('shims_registration_started'), first('shims_registered')),
	};
	if (Object.values(stages).some((value) => value !== null && value < 0)) issues.push('negative_duration_or_clock_mismatch');
	const themeWindows = contextEvents.filter((event) => event.event === 'theme_injection_finished').map((end) => {
		const start = contextEvents.findLast((event) => event.event === 'theme_injection_started' && event.data?.window_id === end.data?.window_id && event.data?.window_name === end.data?.window_name && event.monotonic_ms <= end.monotonic_ms);
		return { window_id: end.data?.window_id, window_name: end.data?.window_name, injection_ms: duration(start, end), process_to_finished_ms: sinceProcess(end) };
	});
	return { metadata, valid: issues.length === 0, issues: [...new Set(issues)], stages, theme_windows: themeWindows, frontend_delivery: contextEvents.map((event) => ({ event: event.event, delivery_delay_ms: event.delivery_delay_ms, frontend_epoch_ms: event.epoch_ms, native_received_epoch_ms: event.native_received_epoch_ms })), frontend_contexts: [...new Set(events.filter((event) => event.context !== undefined).map((event) => event.context))], raw_event_count: rows.length };
}

export function statistics(values: number[]) {
	const sorted = [...values].sort((a, b) => a - b);
	if (!sorted.length) return { count: 0, median_ms: null, p95_ms: null };
	const middle = Math.floor(sorted.length / 2);
	return { count: sorted.length, median_ms: sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2, p95_ms: sorted[Math.ceil(sorted.length * 0.95) - 1] };
}

export function summarize(runs: ReturnType<typeof analyzeRun>[]) {
	const groups = new Map<string, typeof runs>();
	for (const run of runs) {
		const key = JSON.stringify([run.metadata.label, run.metadata.revision, run.metadata.cache_state, run.metadata.configuration_sha256_before ?? null, run.metadata.installed_dll_sha256 ?? null, run.metadata.steam_build ?? null, run.metadata.steam_manifest_sha256 ?? null]);
		const group = groups.get(key) ?? [];
		group.push(run);
		groups.set(key, group);
	}
	return [...groups].map(([key, group]) => {
		const included = group.filter((run) => run.valid && !run.metadata.warmup);
		const stageNames = Object.keys(group[0].stages) as (keyof (typeof group)[0]['stages'])[];
		return { group: JSON.parse(key), samples: group.length, included: included.length, warmups: group.filter((run) => run.metadata.warmup).length, failures: group.filter((run) => !run.valid).map((run) => ({ trace_file: run.metadata.trace_file, issues: run.issues })), stages: Object.fromEntries(stageNames.map((name) => [name, statistics(included.map((run) => run.stages[name]).filter(finite))])) };
	});
}

if (import.meta.main) {
	const directory = process.argv[2];
	if (!directory) throw new Error('Usage: bun scripts/benchmarks/startup-report.ts <capture-directory> [output.json]');
	const runs = [];
	for (const name of (await readdir(directory)).filter((name) => name.endsWith('.metadata.json')).sort()) {
		const metadata = JSON.parse(await readFile(join(directory, name), 'utf8')) as RunMetadata;
		const rows: TraceRow[] = [];
		const malformed: string[] = [];
		try {
			for (const [index, line] of (await readFile(join(directory, basename(metadata.trace_file)), 'utf8')).split(/\r?\n/).entries()) {
				if (!line.trim()) continue;
				try { rows.push(JSON.parse(line)); } catch { malformed.push(`malformed_json_line:${index + 1}`); }
			}
		} catch { malformed.push('missing_trace_file'); }
		const run = analyzeRun(metadata, rows);
		if (malformed.length) { run.valid = false; run.issues.push(...malformed); }
		runs.push(run);
	}
	if (!runs.length) throw new Error('No *.metadata.json captures found');
	const report = { schema: 1, note: 'Native phases use steady clock; frontend phases use their local performance clock. Process-to-stage endpoints align OS process start with native system_clock or frontend timeOrigin+now; native receipt delay is retained separately and clock alignment has not been externally calibrated. Warmups and failed runs are reported but excluded. Groups also partition config/DLL/Steam identity. Cache labels are supplied by the operator, never inferred.', summary: summarize(runs), runs };
	const output = resolve(process.argv[3] ?? join(directory, 'report.json'));
	await writeFile(output, JSON.stringify(report, null, 2) + '\n');
	console.log(JSON.stringify({ output, summary: report.summary }, null, 2));
}
