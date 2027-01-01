/** Internal, opt-in startup measurements, forwarded by the native console capture. */
export function startupTracingEnabled(): boolean {
	try {
		return typeof window !== 'undefined' && (window as any).__MILLENNIUM_STARTUP_TRACE__ === true;
	} catch {
		return false;
	}
}

export function traceStartup(event: string, data?: Record<string, unknown>) {
	try {
		if (!startupTracingEnabled()) return;
		const now = performance.now();
		console.debug(
			'[MillenniumStartup] ' +
				JSON.stringify({
					event,
					context: performance.timeOrigin,
					frontend_epoch_ms: performance.timeOrigin + now,
					frontend_monotonic_ms: now,
					data: data ?? {},
				}),
		);
	} catch {
		/* Diagnostic failures must never change startup. */
	}
}
