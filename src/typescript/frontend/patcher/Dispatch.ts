import { pluginSelf } from '@steambrew/sdk';
import { CommonPatchTypes, ConditionalControlFlow, ConditionalPatch, ConditionalControlFlowType as ModuleType } from '../types';
import { settingsManager } from '../utils/settings-manager';

const RESOURCE_LOAD_TIMEOUT_MS = 5000;
const pendingByDocument = new WeakMap<Document, Set<Promise<void>>>();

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
		const finish = (event?: Event) => {
			if (settled) return;
			settled = true;
			element.removeEventListener('load', finish);
			element.removeEventListener('error', finish);
			clearTimeout(timer);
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
			finish();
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
		if (document.querySelectorAll(`style[id='${id}']`).length) return;

		document.head.appendChild(Object.assign(document.createElement('style'), { id: id })).innerText = innerStyle;
	},
	/**
	 * Append a StyleSheet to DOM from loopbackhost or absolute URI
	 * @param document Target document to append StyleSheet to
	 * @param localPath relative/absolute path to CSS module
	 */
	AddStyleSheet: (document: Document, localPath: string): Promise<void> => {
		const task = (async () => {
			if (!(await settingsManager.whenReady()).general.injectCSS) return;
			if (document.querySelectorAll(`link[href='${localPath}']`).length) return;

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
			if (document.querySelectorAll(`script[src='${localPath}'][type='module']`).length) return;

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

export const classListMatch = (classList: string[], affectee: string) => {
	for (const classItem in classList) {
		if (classList[classItem].includes(affectee)) {
			return true;
		}
	}
	return false;
};

export const EvaluatePatch = (type: ModuleType, modulePatch: ConditionalControlFlow, documentTitle: string, classList: string[], document: Document) => {
	if ((modulePatch as any)?.[CommonPatchTypes?.[type]] === undefined) {
		return;
	}

	((modulePatch as any)[CommonPatchTypes[type]] as ConditionalPatch).affects.forEach((affectee: string) => {
		if (!documentTitle.match(affectee) && !classListMatch(classList, affectee)) {
			return;
		}

		switch (type) {
			case ModuleType.TargetCss: {
				DOMModifier.AddStyleSheet(document, constructThemePath(pluginSelf.activeTheme.native, (modulePatch as any)[CommonPatchTypes[type]].src));
				break;
			}
			case ModuleType.TargetJs: {
				DOMModifier.AddJavaScript(document, constructThemePath(pluginSelf.activeTheme.native, (modulePatch as any)[CommonPatchTypes[type]].src));
				break;
			}
		}
	});
};
