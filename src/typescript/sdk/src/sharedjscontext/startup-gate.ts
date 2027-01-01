/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     | |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

declare const g_PopupManager: any;
import { startupTracingEnabled, traceStartup } from './startup-trace';

const DESKTOP_POPUP = 'SP Desktop_uid0';
const LOGIN_POPUP_PREFIX = 'SP DesktopLoginWindow';
const GATE_CLASS = 'millennium-startup-gate';
const GATE_STYLE_ID = 'millennium-startup-gate-style';
const THEME_APPLIED_CLASSES = ['MillenniumWindow_MainSteamWindow', 'MillenniumWindow_DesktopLoginWindow'];
const THEME_READY_ATTRIBUTE = 'data-millennium-theme-ready';
const POLL_INTERVAL_MS = 10;
const PLUGIN_LOAD_TIMEOUT_MS = 8000;
const OVERALL_TIMEOUT_MS = 20000;

interface StartupGateState {
	started: number;
	injectionStarted: number;
	pluginTimes: Map<string, number>;
	expectedPlugins: Set<string>;
	loadedPlugins: Set<string>;
	pluginsReady: boolean;
	themeReady: boolean;
	revealed: boolean;
	popupHookInstalled: boolean;
	pluginTimer: ReturnType<typeof setTimeout> | null;
	overallTimer: ReturnType<typeof setTimeout> | null;
	pollTimer: ReturnType<typeof setTimeout> | null;
	hiddenWindows: Set<Window>;
	themedWindows: Set<Window>;
}

let state: StartupGateState | null = null;

export function afterStartup(callback: () => void) {
	const schedule = () => setTimeout(callback, 0);
	if (!state || state.revealed) schedule();
	else window.addEventListener('millennium-startup-ready', schedule, { once: true });
}

function getPopupManager(): any {
	try {
		if (typeof g_PopupManager !== 'undefined') return g_PopupManager;
	} catch {
		/* not available yet */
	}
	try {
		return (window as any).g_PopupManager;
	} catch {
		return undefined;
	}
}

function isStartupPopupName(name: string): boolean {
	return name === DESKTOP_POPUP || name.startsWith('SP Desktop_uid') || name.startsWith(LOGIN_POPUP_PREFIX);
}

function resolveStartupWindows(): Window[] {
	const popupManager = getPopupManager();
	if (!popupManager) return [];

	const windows = new Set<Window>();

	try {
		for (const popup of Array.from(popupManager.GetPopups?.() ?? [])) {
			const context = (popup as any)?.m_popup ?? popup;
			const name = (popup as any)?.m_strName ?? (context as any)?.m_strName ?? '';
			if (isStartupPopupName(name)) {
				const windowRef = (context as any)?.window ?? (popup as any)?.window;
				if (windowRef) windows.add(windowRef);
			}
		}
	} catch {
		/* ignore while Steam is still creating popups */
	}

	try {
		const existing = popupManager.GetExistingPopup?.(DESKTOP_POPUP);
		const existingWindow = existing?.m_popup?.window ?? existing?.window;
		if (existingWindow) windows.add(existingWindow);
	} catch {
		/* popup manager may not be ready yet */
	}

	return Array.from(windows);
}

function getDocument(windowRef: Window | null | undefined): Document | null {
	try {
		return windowRef?.document ?? null;
	} catch {
		return null;
	}
}

function hasThemeApplied(document: Document | null): boolean {
	try {
		const root = document?.documentElement;
		if (!root) return false;
		if (root.getAttribute(THEME_READY_ATTRIBUTE) === 'true') return true;
		return THEME_APPLIED_CLASSES.some((className) => root.classList.contains(className));
	} catch {
		return false;
	}
}

function applyGateToWindow(windowRef: Window | null | undefined): boolean {
	const document = getDocument(windowRef);
	const root = document?.documentElement;
	if (!document || !root) return false;

	try {
		root.classList.add(GATE_CLASS);
		if (!document.getElementById(GATE_STYLE_ID)) {
			const style = document.createElement('style');
			style.id = GATE_STYLE_ID;
			style.textContent = `html.${GATE_CLASS}{background-color:#171a21!important;}html.${GATE_CLASS} body{opacity:0!important;pointer-events:none!important;}`;
			(document.head ?? root).appendChild(style);
		}
		return true;
	} catch {
		return false;
	}
}

function removeGateFromWindow(windowRef?: Window | null) {
	const document = getDocument(windowRef);
	if (!document) return;

	try {
		document.documentElement?.classList.remove(GATE_CLASS);
		document.getElementById(GATE_STYLE_ID)?.remove();
	} catch {
		/* the window may already be torn down */
	}
}

function clearTimers(current: StartupGateState) {
	if (current.pollTimer) clearTimeout(current.pollTimer);
	if (current.overallTimer) clearTimeout(current.overallTimer);
	if (current.pluginTimer) clearTimeout(current.pluginTimer);
	current.pollTimer = null;
	current.overallTimer = null;
	current.pluginTimer = null;
}

function finishGate(reason: string) {
	if (!state || state.revealed) return;

	const current = state;
	current.revealed = true;
	clearTimers(current);

	const windows = new Set<Window>(current.hiddenWindows);
	resolveStartupWindows().forEach((windowRef) => windows.add(windowRef));
	windows.forEach((windowRef) => removeGateFromWindow(windowRef));
	current.hiddenWindows.clear();
	current.themedWindows.clear();
	const elapsed = Math.round(performance.now() - current.started);
	if (startupTracingEnabled()) {
		traceStartup('gate_released', {
			reason,
			elapsed_ms: performance.now() - current.started,
			pending_plugins: [...current.expectedPlugins].filter((name) => !current.loadedPlugins.has(name)),
		});
	}
	console.debug('[Millennium] Startup', { reason, elapsed, pluginReadyMs: Object.fromEntries(current.pluginTimes) });
	try {
		const key = 'millennium.startup.times';
		const history: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
		const times = (Array.isArray(history) ? history.filter(Number.isFinite) : []).slice(-9);
		times.push(elapsed);
		localStorage.setItem(key, JSON.stringify(times));
		const sorted = [...times].sort((a, b) => a - b);
		console.debug('[Millennium] Startup ms', {
			previous: times.at(-2),
			mean: times.reduce((sum, value) => sum + value, 0) / times.length,
			p95: sorted[Math.ceil(times.length * 0.95) - 1],
		});
	} catch {
		/* Storage may be unavailable during login. */
	}

	if (reason.endsWith('timeout')) {
		console.warn(`[Millennium] Startup gate finished via ${reason}; revealing Steam UI.`);
	}

	if (typeof window !== 'undefined') {
		try {
			window.dispatchEvent(new CustomEvent('millennium-startup-ready', { detail: { reason } }));
		} catch {
			/* ignore */
		}
	}
}

function checkReadyToReveal(resolvedWindows?: Window[]) {
	if (!state || state.revealed || !state.pluginsReady) return;

	const windows = resolvedWindows ?? resolveStartupWindows();
	if (windows.length === 0) return;
	if (!windows.every((windowRef) => state?.themedWindows.has(windowRef) || hasThemeApplied(getDocument(windowRef)))) return;

	state.themeReady = true;
	finishGate('ready');
}

function markPluginsReady() {
	if (!state || state.revealed || state.pluginsReady) return;

	state.pluginsReady = true;
	if (startupTracingEnabled()) {
		const current = state;
		traceStartup('frontends_settled', { pending_plugins: [...current.expectedPlugins].filter((name) => !current.loadedPlugins.has(name)) });
	}
	if (state.pluginTimer) {
		clearTimeout(state.pluginTimer);
		state.pluginTimer = null;
	}
	checkReadyToReveal();
}

function checkAllPluginsLoaded() {
	if (!state || state.revealed || state.pluginsReady) return;

	for (const pluginName of state.expectedPlugins) {
		if (!state.loadedPlugins.has(pluginName)) return;
	}
	markPluginsReady();
}

function installPopupManagerHook() {
	if (!state || state.popupHookInstalled) return;

	const popupManager = getPopupManager();
	if (!popupManager?.AddPopupCreatedCallback) return;

	try {
		popupManager.AddPopupCreatedCallback(() => {
			if (!state || state.revealed) return;
			scanAndHideStartupWindows();
		});
		state.popupHookInstalled = true;
	} catch {
		/* fall back to polling */
	}
}

function scanAndHideStartupWindows() {
	if (!state || state.revealed) return;

	if (!state.popupHookInstalled) installPopupManagerHook();
	const windows = resolveStartupWindows();
	checkReadyToReveal(windows);
	if (!state || state.revealed) return;

	for (const windowRef of windows) {
		if (applyGateToWindow(windowRef)) {
			state.hiddenWindows.add(windowRef);
		}
	}
}

/**
 * Hide the startup Steam window (login or main desktop) as early as possible.
 * The window stays hidden until both the active theme and all expected plugin
 * frontends have finished loading (or a safety timeout expires).
 */
export function armStartupGate(expectedPluginNames: string[] = []) {
	if (typeof window === 'undefined' || state) return;

	const existingWindows = resolveStartupWindows();
	if (existingWindows.length > 0 && existingWindows.every((windowRef) => hasThemeApplied(getDocument(windowRef)))) {
		/* SharedJSContext reloaded while the UI is already themed (e.g. plugin toggle). */
		return;
	}

	const expectedPlugins = new Set(expectedPluginNames.filter(Boolean));
	state = {
		started: performance.now(),
		injectionStarted: performance.now(),
		pluginTimes: new Map(),
		expectedPlugins,
		loadedPlugins: new Set(),
		pluginsReady: expectedPlugins.size === 0,
		themeReady: false,
		revealed: false,
		popupHookInstalled: false,
		pluginTimer: null,
		overallTimer: null,
		pollTimer: null,
		hiddenWindows: new Set(),
		themedWindows: new Set(),
	};
	if (startupTracingEnabled()) traceStartup('gate_armed', { expected_plugins: [...expectedPlugins] });

	state.overallTimer = setTimeout(() => finishGate('startup-timeout'), OVERALL_TIMEOUT_MS);

	/* Event-driven first: the popup callback above catches new windows as they appear.
	   Keep a backed-off polling fallback for when the popup manager API is not ready yet. */
	installPopupManagerHook();
	let pollDelay = POLL_INTERVAL_MS;
	const schedulePoll = () => {
		if (!state || state.revealed) return;
		state.pollTimer = setTimeout(() => {
			if (!state || state.revealed) return;
			scanAndHideStartupWindows();
			if (!state || state.revealed) return;
			pollDelay = Math.min(pollDelay * 2, 100);
			schedulePoll();
		}, pollDelay);
	};
	scanAndHideStartupWindows();
	if (state && !state.revealed) schedulePoll();
}

export function notifyPluginsInjectionStarted() {
	if (!state || state.revealed || state.pluginsReady) return;

	if (state.expectedPlugins.size === 0) {
		markPluginsReady();
		return;
	}

	state.injectionStarted = performance.now();
	traceStartup('frontends_injection_started');
	if (state.pluginTimer) clearTimeout(state.pluginTimer);
	state.pluginTimer = setTimeout(() => {
		if (!state || state.revealed || state.pluginsReady) return;
		const current = state;
		const pending = Array.from(current.expectedPlugins).filter((name) => !current.loadedPlugins.has(name));
		traceStartup('frontends_timeout', { pending_plugins: pending });
		console.warn(`[Millennium] Timed out waiting for plugin frontends: ${pending.join(', ')}`);
		markPluginsReady();
	}, PLUGIN_LOAD_TIMEOUT_MS);
}

export function notifyPluginFrontendLoaded(pluginName: string) {
	if (!state || state.revealed || !pluginName) return;
	if (!state.expectedPlugins.has(pluginName)) return;

	if (!state.loadedPlugins.has(pluginName)) state.pluginTimes.set(pluginName, Math.round(performance.now() - state.injectionStarted));
	traceStartup('frontend_loaded', { plugin: pluginName });
	state.loadedPlugins.add(pluginName);
	checkAllPluginsLoaded();
}

export function notifyPluginScriptFailed(pluginName: string) {
	if (!state || state.revealed || !pluginName) return;
	if (!state.expectedPlugins.has(pluginName)) return;

	console.warn(`[Millennium] Plugin frontend '${pluginName}' failed to load; continuing startup.`);
	traceStartup('frontend_failed', { plugin: pluginName });
	state.loadedPlugins.add(pluginName);
	checkAllPluginsLoaded();
}

export function notifyStartupThemeReady(windowRef?: Window) {
	if (!state || state.revealed) return;
	if (startupTracingEnabled()) {
		try {
			traceStartup('startup_theme_settled', { theme_attribute: getDocument(windowRef)?.documentElement?.getAttribute(THEME_READY_ATTRIBUTE) === 'true' });
		} catch {
			/* A torn-down window must not affect the original gate notification. */
		}
	}

	if (windowRef) {
		state.themedWindows.add(windowRef);
	} else {
		resolveStartupWindows().forEach((startupWindow) => state?.themedWindows.add(startupWindow));
	}
	checkReadyToReveal();
}
