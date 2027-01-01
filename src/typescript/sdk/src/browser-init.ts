import { ffi } from './millennium-api';

function waitForDocument(): Promise<Document> {
	return new Promise((resolve) => {
		const check = () => {
			/** in the odd case the document doesn't even exist */
			if (typeof document === 'undefined') {
				setTimeout(check, 0);
				return;
			}
			if (document.readyState !== 'loading') {
				resolve(document);
			} else {
				document.addEventListener('DOMContentLoaded', () => resolve(document), { once: true });
			}
		};
		check();
	});
}

function addStyleSheetFromText(document: Document, innerStyle: string, id?: string) {
	if (id !== undefined && document.getElementById(id)?.tagName === 'STYLE') return;

	const style = document.createElement('style');
	if (id !== undefined) style.id = id;
	style.textContent = innerStyle;
	document.head.appendChild(style);
}
type SystemColors = Record<string, string>;
const getSystemColors = ffi<[], SystemColors>('core', 'Core_GetSystemColors');
const loadQuickCss = ffi<[], string>('core', 'Core_LoadQuickCss');

async function applyAccentColor(systemColors: SystemColors) {
	const entries = Object.entries(systemColors)
		.map(([key, value]) => {
			const formattedKey = formatCssVarKey(key);
			return `--SystemAccentColor${formattedKey}: ${value};`;
		})
		.join('\n');

	addStyleSheetFromText(await waitForDocument(), `:root {\n${entries}\n}`, 'SystemAccentColorInject');
}

export async function appendAccentColor() {
	await applyAccentColor(await getSystemColors());
}

async function applyQuickCss(quickCss: string) {
	addStyleSheetFromText(await waitForDocument(), quickCss, 'MillenniumQuickCss');
}

export async function appendQuickCss() {
	try {
		await applyQuickCss(await loadQuickCss());
	} catch {}
}

export async function appendBrowserStyles() {
	const colors = getSystemColors();
	// Handle Quick CSS failures immediately, even while colors or the document
	// are pending. Its optional failure must not reject browser initialization.
	const quickCss = loadQuickCss().then(
		(value) => ({ success: true, value }) as const,
		() => ({ success: false }) as const,
	);
	await applyAccentColor(await colors);
	const result = await quickCss;
	if (result.success) {
		try {
			await applyQuickCss(result.value);
		} catch {}
	}
}

export async function addPluginDOMBreadCrumbs(enabledPlugins: string[] = []) {
	const doc = await waitForDocument();
	doc.documentElement.setAttribute('data-millennium-plugin', enabledPlugins.join(' '));
	doc.documentElement.classList.add('MillenniumWindow_SteamBrowser');
}

function formatCssVarKey(key: string) {
	// Capitalize first letter and convert "Rgb" to "-RGB"
	return key.replace(/Rgb$/, '-RGB').replace(/^./, (c) => c.toUpperCase());
}
