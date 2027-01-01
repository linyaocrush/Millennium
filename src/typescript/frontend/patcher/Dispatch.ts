import { pluginSelf } from '@steambrew/sdk';
import { CommonPatchTypes, ConditionalControlFlow, ConditionalPatch, ConditionalControlFlowType as ModuleType } from '../types';
import { settingsManager } from '../utils/settings-manager';
import { matchesWindow } from './window-matcher';

export { classListMatch } from './window-matcher';

const RESOURCE_LOAD_TIMEOUT_MS = 5000;
const pendingByDocument = new WeakMap<Document, Set<Promise<void>>>();
let traceByDocument: WeakMap<Document, Record<string, unknown>> | undefined;

export function setInjectionTraceContext(document: Document, data: Record<string, unknown>) {
	traceByDocument ??= new WeakMap();
	traceByDocument.set(document, data);
}

function registerInjection(document: Document, task: Promise<void>): Promise<void> {
	const pendingInjections = pendingByDocument.get(document) ?? new Set<Promise<void>>();
	pendingByDocument.set(document, pendingInjections);
	pendingInjections.add(task);
	task.then(
		() => pendingInjections.delete(task),
		() => pendingInjections.delete(task),
	);
	return task;
}

function appendResourceAndWait(document: Document, element: HTMLLinkElement | HTMLScriptElement): Promise<void> {
	return new Promise((resolve) => {
		let settled = false;
		const started = performance.now();
		const finish = (event?: Event, appendFailed = false) => {
			if (settled) return;
			settled = true;
			element.removeEventListener('load', finish);
			element.removeEventListener('error', finish);
			clearTimeout(timer);
			try {
				(window as any).__millennium_startup_mark__?.('theme_resource_settled', {
					...traceByDocument?.get(document),
					status: appendFailed ? 'append_error' : (event?.type ?? 'timeout'),
					elapsed_ms: performance.now() - started,
					resource: 'href' in element ? element.href : element.src,
				});
			} catch {
				/* Diagnostics must not affect resource completion. */
			}
			console.debug(
				'[Millennium] Theme resource',
				'href' in element ? element.href : element.src,
				event?.type ?? 'timeout',
				Math.round(performance.now() - started),
				'ms',
			);
			resolve();
		};
		const timer = setTimeout(finish, RESOURCE_LOAD_TIMEOUT_MS);

		element.addEventListener('load', finish);
		element.addEventListener('error', finish);

		try {
			(document.head ?? document.documentElement).appendChild(element);
		} catch {
			finish(undefined, true);
		}
	});
}

export const DOMModifier = {
	/**
	 * Append a StyleSheet to DOM from raw text
	 * @param document Target document to append StyleSheet to
	 * @param innerStyle string encoded CSS
	 * @param id HTMLElement id
	 */
	AddStyleSheetFromText: (document: Document, innerStyle: string, id?: string) => {
		if (id !== undefined && document.getElementById(id)?.tagName === 'STYLE') return;

		const style = document.createElement('style');
		if (id !== undefined) style.id = id;
		style.textContent = innerStyle;
		document.head.appendChild(style);
	},
	/**
	 * Append a StyleSheet to DOM from loopbackhost or absolute URI
	 * @param document Target document to append StyleSheet to
	 * @param localPath relative/absolute path to CSS module
	 */
	AddStyleSheet: (document: Document, localPath: string): Promise<void> => {
		const task = (async () => {
			if (!(await settingsManager.whenReady()).general.injectCSS) return;
			if (document.querySelector(`link[href='${localPath}']`)) return;

			const link = Object.assign(document.createElement('link'), {
				href: localPath,
				rel: 'stylesheet',
				id: 'millennium-injected',
			});
			await appendResourceAndWait(document, link);
		})();
		return registerInjection(document, task);
	},
	/**
	 * Append a JavaScript module to DOM from loopbackhost or absolute URI
	 * @param document Target document to append JavaScript to
	 * @param localPath relative/absolute path to CSS module
	 */
	AddJavaScript: (document: Document, localPath: string): Promise<void> => {
		const task = (async () => {
			if (!(await settingsManager.whenReady()).general.injectJavascript) return;
			if (document.querySelector(`script[src='${localPath}'][type='module']`)) return;

			const script = Object.assign(document.createElement('script'), {
				src: localPath,
				type: 'module',
				id: 'millennium-injected',
			});
			await appendResourceAndWait(document, script);
		})();
		return registerInjection(document, task);
	},
	/**
	 * Resolves once every theme stylesheet/script injection started so far
	 * has loaded (or hit its safety timeout).
	 */
	waitForInjections: async (document: Document): Promise<void> => {
		const pendingInjections = pendingByDocument.get(document);
		if (!pendingInjections) return;
		while (pendingInjections.size) {
			await Promise.allSettled(Array.from(pendingInjections));
		}
	},
};

export function constructThemePath(nativeName: string, relativePath: string) {
	return ['https://millennium.host/v1/themes', nativeName, relativePath].join('/');
}

export const EvaluatePatch = (type: ModuleType, modulePatch: ConditionalControlFlow, documentTitle: string, classList: string[], document: Document) => {
	if ((modulePatch as any)?.[CommonPatchTypes?.[type]] === undefined) {
		return;
	}

	const patch = (modulePatch as any)[CommonPatchTypes[type]] as ConditionalPatch;
	if (!patch.affects.some((affectee) => matchesWindow(affectee, documentTitle, classList))) return;

	switch (type) {
		case ModuleType.TargetCss: {
			DOMModifier.AddStyleSheet(document, constructThemePath(pluginSelf.activeTheme.native, patch.src));
			break;
		}
		case ModuleType.TargetJs: {
			DOMModifier.AddJavaScript(document, constructThemePath(pluginSelf.activeTheme.native, patch.src));
			break;
		}
	}
};
