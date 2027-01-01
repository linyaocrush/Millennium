declare global {
	interface Window {
		MILLENNIUM_API: any;
		SP_REACTDOM: any;
		MILLENNIUM_IPC_PORT: number;
		MILLENNIUM_FRONTEND_LIB_VERSION: string;
		MILLENNIUM_BROWSER_LIB_VERSION: string;
		MILLENNIUM_LOADER_BUILD_DATE: string;
		__millennium_sdk_ready__?: (payload: string) => void;
	}
}

import { Logger } from './sharedjscontext/logger';
import { afterStartup, armStartupGate, notifyPluginsInjectionStarted, notifyPluginScriptFailed } from './sharedjscontext/startup-gate';
import { startupTracingEnabled, traceStartup } from './sharedjscontext/startup-trace';

class Bootstrap {
	logger!: Logger;
	millenniumVersionToken: string | undefined = undefined;

	init(versionToken: string) {
		try {
			if (startupTracingEnabled()) (window as any).__millennium_startup_mark__ = traceStartup;
		} catch {
			/* Diagnostic property access must not affect startup. */
		}
		traceStartup('sdk_bootstrap');
		this.millenniumVersionToken = versionToken;

		window.MILLENNIUM_FRONTEND_LIB_VERSION = process.env.MILLENNIUM_FRONTEND_LIB_VERSION || 'unknown';
		window.MILLENNIUM_BROWSER_LIB_VERSION = process.env.MILLENNIUM_FRONTEND_LIB_VERSION || 'unknown';
		window.MILLENNIUM_LOADER_BUILD_DATE = process.env.MILLENNIUM_LOADER_BUILD_DATE || 'unknown';

		this.logger = new Logger('SDK');
		this.logger.log('Loading Millennium Software Development Kit...');
	}

	async loadMillennium() {
		const steambrewClientModule = await import('./sharedjscontext/index');
		const millenniumApiModule = await import('./millennium-api');
		const localizationModule = await import('./localization');

		/** Set Auth Token */
		Object.assign((window.MILLENNIUM_API ??= {}), steambrewClientModule, millenniumApiModule, localizationModule);

		/** send some diagnostics about the state of the frontend. it gets forwards to the MEP */
		const apiEntries = Object.entries(window.MILLENNIUM_API);
		const apiMissing = apiEntries.filter(([key, value]) => key !== 'pluginSelf' && (value === '' || value == null)).map(([key]) => key);

		const params = {
			sdk_version: window.MILLENNIUM_FRONTEND_LIB_VERSION ?? 'unknown',
			millennium_version: this.millenniumVersionToken,
			api_total: apiEntries.length,
			api_missing: apiMissing,
			...(startupTracingEnabled() ? { trace_context: performance.timeOrigin } : {}),
		};

		/** send the data through the native CDP binding. */
		traceStartup('sdk_ready', { api_total: params.api_total, api_missing: apiMissing });
		window.__millennium_sdk_ready__?.(JSON.stringify(params));
	}

	async injectLegacyReactGlobals() {
		if (window.SP_REACT) return; /** we're already setup */

		const webpack = await import('./sharedjscontext/module-registry');

		window.SP_REACT = webpack.findModule((m) => m.Component && m.PureComponent && m.useLayoutEffect);
		window.SP_REACTDOM =
			/** react 18 react dom */
			webpack.findModule((m) => m.createPortal && m.createRoot) /** react 19 react dom */ || {
				...webpack.findModule((m) => m.createPortal && m.__DOM_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE),
				...webpack.findModule((m) => m.createRoot),
			};

		/* < mar 19 2026 */
		const oldJsx = webpack.findModule((m) => m.jsx && Object.keys(m).length == 1)?.jsx;
		/* >= mar 19 2026*/
		const newJsx = webpack.findModule((m) => m?.jsx && m?.Fragment && m?.jsxs);

		if (oldJsx) {
			window.SP_JSX_FACTORY = {
				Fragment: window.SP_REACT.Fragment,
				jsx: oldJsx,
				jsxs: oldJsx,
			};
		} else if (newJsx) {
			window.SP_JSX_FACTORY = newJsx;
		} else {
			this.logger.error('Failed to find JSX Factory!');
		}
	}

	waitForClientReady(): Promise<void> {
		const isReady = () => {
			// TODO: Remove the second variant, removed in the 2026-07-24 beta
			// @ts-expect-error Part of the builtin Steam Client API.
			return !!(window.App?.BFinishedInitBeforeLogin?.() ?? window.App?.BFinishedInitStageOne?.());
		};

		return new Promise((resolve) => {
			let delay = 25;
			const checkReady = async () => {
				if (!isReady()) {
					setTimeout(checkReady, delay);
					delay = Math.min(delay * 2, 100);
					return;
				}
				this.logger.log('Finished stage one of Steam startup.');
				await this.injectLegacyReactGlobals();
				this.logger.log('Finished injecting React globals');
				resolve();
			};
			checkReady();
		});
	}

	private appendScriptTag(src: string): HTMLScriptElement | null {
		if (document.querySelector(`script[src="${src}"][type="module"]`)) return null;
		const script = Object.assign(document.createElement('script'), {
			src,
			type: 'module',
			id: 'millennium-injected',
		});
		document.head.appendChild(script);
		return script;
	}

	async appendShimsToDOM(shimList: string[], pluginNames?: string[]) {
		notifyPluginsInjectionStarted();

		/** Inject the JavaScript shims into the DOM */
		shimList?.forEach((shim, index) => {
			const script = this.appendScriptTag(shim);
			const pluginName = pluginNames?.[index];
			if (script && pluginName) {
				script.addEventListener('error', () => notifyPluginScriptFailed(pluginName), { once: true });
			}
		});
	}

	async importShimsInContext(shimList: string[]) {
		/** Import the JavaScript shims in the current context */
		await Promise.all(shimList?.map((shim) => import(shim)) ?? []);
	}

	async startBrowser(enabledPlugins?: string[], legacyShimList?: string[], ctxShimList?: string[], _ftpBasePath?: string) {
		this.init('');
		const millenniumApiModule = await import('./millennium-api');
		const localizationModule = await import('./localization');

		window.MILLENNIUM_API = { ...millenniumApiModule, ...localizationModule };

		const browserUtils = await import('./browser-init');
		await browserUtils.appendBrowserStyles();
		await browserUtils.addPluginDOMBreadCrumbs(enabledPlugins);

		/** Inject the JavaScript shims into the DOM */
		await this.appendShimsToDOM(legacyShimList ?? []);

		/** Import the JavaScript shims in the current context */
		await this.importShimsInContext(ctxShimList ?? []);
	}

	async startClient(version: string, plugins: string[] = [], pluginNames: string[] = [], deferred: string[] = []) {
		this.init(version);
		const late = new Set(deferred);
		const blocking = pluginNames.filter((name) => !late.has(name));
		armStartupGate(blocking);

		await this.waitForClientReady();
		await this.loadMillennium();

		if (plugins.length)
			await this.appendShimsToDOM(
				plugins.filter((_, index) => !late.has(pluginNames[index])),
				blocking,
			);
		if (late.size)
			afterStartup(() => {
				void this.appendShimsToDOM(
					plugins.filter((_, index) => late.has(pluginNames[index])),
					pluginNames.filter((name) => late.has(name)),
				);
			});
	}
}

export default Bootstrap;
