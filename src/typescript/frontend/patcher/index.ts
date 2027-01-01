import { notifyStartupThemeReady, pluginSelf } from '@steambrew/sdk';
import { ConditionalControlFlowType as ModuleType, Patch, ThemeItem } from '../types';
import { DOMModifier, constructThemePath, setInjectionTraceContext } from './Dispatch';
import { matchesWindow } from './window-matcher';
import { EvaluateConditions } from './v2/Conditions';
import { PatchV1, EvaluateStatements } from './v1/Conditions';
import { PatchRootMenu } from '../utils/root-menu';
import { SteamLocale } from '../utils/localization-manager';
import { Logger } from '../utils/Logger';

const EvaluateModule = (module: string, type: ModuleType, document: Document) => {
	const activeTheme: ThemeItem = pluginSelf.activeTheme;
	switch (type) {
		case ModuleType.TargetCss:
			DOMModifier.AddStyleSheet(document, constructThemePath(activeTheme.native, module));
			break;
		case ModuleType.TargetJs:
			DOMModifier.AddJavaScript(document, constructThemePath(activeTheme.native, module));
			break;
	}
};

/**
 * @brief evaluates list of; or single module
 *
 * @param module module(s) to be injected into the frame
 * @param type the type of the module
 * @returns null
 */
const SanitizeTargetModule = (module: string | Array<string> | undefined, type: ModuleType, document: Document) => {
	if (module === undefined) {
		return;
	} else if (typeof module === 'string') {
		EvaluateModule(module, type, document);
	} else if (Array.isArray(module)) {
		module.forEach((node) => EvaluateModule(node, type, document));
	}
};

const EvaluatePatches = (activeTheme: ThemeItem, documentTitle: string, classList: string[], document: Document) => {
	(activeTheme.data.Patches ?? []).forEach((patch: Patch) => {
		const match = patch.MatchRegexString;

		const alternateMatch = match === '^Steam$' ? '^Steam Games List$' : undefined;

		const isMatch = matchesWindow(match, documentTitle, classList) || (alternateMatch !== undefined && matchesWindow(alternateMatch, documentTitle, classList));

		if (!isMatch) {
			return;
		}

		SanitizeTargetModule(patch?.TargetCss, ModuleType.TargetCss, document);
		SanitizeTargetModule(patch?.TargetJs, ModuleType.TargetJs, document);

		// backwards compatibility with old millennium versions.
		const PatchV1 = patch as PatchV1;

		if (pluginSelf.conditionVersion == 1 && PatchV1?.Statement !== undefined) {
			EvaluateStatements(PatchV1, document);
		}
	});
};

/**
 * parses all classnames from a window and concatenates into one list
 * @param context window context from g_popupManager
 * @returns
 */
const getDocumentClassList = (context: any): string[] => {
	const bodyClass: string = context?.params?.body_class ?? String();
	const htmlClass: string = context?.params?.html_class ?? String();

	return `${bodyClass} ${htmlClass}`.split(' ').map((className: string) => '.' + className);
};

/**
 * This function adds helpful classes to the documentElement to help with CSS targeting.
 */
export function addWindowBreadcrumbs(windowContext: any) {
	function addBreadCrumb(breadcrumb: string) {
		windowContext.window.document.documentElement.classList.add(breadcrumb);
	}

	if (windowContext?.m_strName?.startsWith('SP DesktopLoginWindow')) {
		addBreadCrumb('MillenniumWindow_DesktopLoginWindow');
		return;
	}

	if (windowContext?.m_strName === 'SP Desktop_uid0') {
		addBreadCrumb('MillenniumWindow_MainSteamWindow');
		return;
	}

	if (windowContext?.m_strName === 'friendslist_uid0') {
		addBreadCrumb('MillenniumWindow_FriendsList');
		return;
	}

	if (windowContext?.m_strName?.includes('chat_ChatWindow_')) {
		addBreadCrumb('MillenniumWindow_FriendChatWindow');
		return;
	}

	if (windowContext?.m_strName?.includes('contextmenu')) {
		addBreadCrumb('MillenniumWindow_ContextMenu');
		addBreadCrumb((windowContext?.m_strTitle ?? '').replace(/[^a-zA-Z0-9]/g, '_'));
	}

	if (windowContext?.m_strTitle === SteamLocale('#Settings_Title')) {
		addBreadCrumb('MillenniumWindow_Settings');
		return;
	}

	/** likely the properties window of an app/game */
	if (windowContext?.m_rgParams?.minHeight === 601 && windowContext?.m_rgParams?.minWidth === 842) {
		addBreadCrumb('MillenniumWindow_GameProperties');
	}
}

let traceWindowIds: WeakMap<Window, number> | undefined;
let nextTraceWindowId = 0;

export async function patchDocumentContext(windowContext: any): Promise<void> {
	let trace: ((event: string, data: Record<string, unknown>) => void) | undefined;
	try {
		const candidate = (window as any).__millennium_startup_mark__;
		if (typeof candidate === 'function')
			trace = (event, data) => {
				try {
					candidate(event, data);
				} catch {
					/* Diagnostics must not affect window patching. */
				}
			};
	} catch {
		/* Diagnostic property access must not affect window patching. */
	}
	let traceData: Record<string, unknown> | undefined;
	if (trace) {
		try {
			traceWindowIds ??= new WeakMap();
			if (!traceWindowIds.has(windowContext.window)) traceWindowIds.set(windowContext.window, ++nextTraceWindowId);
			traceData = { window_id: traceWindowIds.get(windowContext.window), window_name: windowContext?.m_strName ?? '', title: windowContext?.title ?? '' };
			setInjectionTraceContext(windowContext.window.document, traceData);
			trace('theme_injection_started', traceData);
		} catch {
			/* Diagnostics must not affect window patching. */
		}
	}
	windowContext.window.HAS_INJECTED_THEME = true;
	addWindowBreadcrumbs(windowContext);

	const document: Document = windowContext.window.document;

	// Append Quick CSS to global document (publicly shared)
	DOMModifier.AddStyleSheetFromText(document, pluginSelf.quickCss, 'MillenniumQuickCss');

	for (const plugin of pluginSelf.enabledPlugins) {
		document.documentElement.classList.add(plugin);
	}

	document.documentElement.setAttribute('data-millennium-plugin', pluginSelf?.enabledPlugins?.join(' '));

	if (pluginSelf.isDefaultTheme) {
		await DOMModifier.waitForInjections(document);
		document.documentElement.setAttribute('data-millennium-theme-ready', 'true');
		if (trace && traceData) trace('theme_injection_finished', traceData);
		return;
	}

	const activeTheme: ThemeItem = pluginSelf.activeTheme;
	const classList: string[] = getDocumentClassList(windowContext);
	const documentTitle: string = windowContext.title;

	// Append System Accent Colors to global document (publicly shared)
	DOMModifier.AddStyleSheetFromText(document, pluginSelf.systemColor, 'SystemAccentColorInject');
	// Append old global colors struct to DOM
	pluginSelf?.GlobalsColors && DOMModifier.AddStyleSheetFromText(document, pluginSelf.GlobalsColors, 'GlobalColors');

	if (activeTheme?.data?.Conditions) {
		pluginSelf.conditionVersion = 2;
		EvaluateConditions(activeTheme, documentTitle, classList, document);
	} else {
		pluginSelf.conditionVersion = 1;
	}
	activeTheme?.data?.hasOwnProperty('Patches') && EvaluatePatches(activeTheme, documentTitle, classList, document);

	/** Inject root colors */
	pluginSelf?.RootColors && DOMModifier.AddStyleSheetFromText(document, pluginSelf.RootColors, 'RootColors');

	await DOMModifier.waitForInjections(document);
	document.documentElement.setAttribute('data-millennium-theme-ready', 'true');
	if (trace && traceData) trace('theme_injection_finished', traceData);
}

export async function patchMissedDocuments(): Promise<void> {
	await Promise.all(
		Array.from(g_PopupManager?.GetPopups?.() ?? []).map(async (popup) => {
			if ((popup as any)?.window?.HAS_INJECTED_THEME === undefined) {
				await patchDocumentContext(popup).catch((error) => Logger.Error('Failed to patch existing window', error));
			}
		}),
	);
}

let resolveConfigReady: () => void;
export const configReady: Promise<void> = new Promise((res) => {
	resolveConfigReady = res;
});

export function signalConfigReady() {
	resolveConfigReady();
}

export async function onWindowCreatedCallback(windowContext: any): Promise<void> {
	await configReady;

	const windowTitle = windowContext.m_strTitle;

	/** Patch the steam root menu to add the Millennium root menu */
	if (windowTitle === 'Steam Root Menu') {
		PatchRootMenu();
	}

	const prevMainWindow = pluginSelf.mainWindow;
	pluginSelf.mainWindow = g_PopupManager?.GetExistingPopup?.('SP Desktop_uid0')?.m_popup?.window;

	if (!prevMainWindow && pluginSelf.mainWindow) {
		window.dispatchEvent(new CustomEvent('millennium-main-window-ready'));
	}

	const windowName: string = windowContext?.m_strName ?? '';
	const isStartupWindow =
		windowName === 'SP Desktop_uid0' ||
		windowName.startsWith('SP Desktop_uid') ||
		windowName.startsWith('SP DesktopLoginWindow') ||
		(!!pluginSelf.mainWindow && windowContext?.window === pluginSelf.mainWindow);

	try {
		const current = patchDocumentContext(windowContext);
		void patchMissedDocuments().catch((error) => Logger.Error('Failed to scan existing windows', error));
		await current;
	} catch (error) {
		Logger.Error('Failed to patch window context', error);
	} finally {
		if (isStartupWindow) {
			notifyStartupThemeReady(windowContext?.window);
		}
	}
}
