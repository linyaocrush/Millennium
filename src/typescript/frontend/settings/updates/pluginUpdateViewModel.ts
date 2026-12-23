/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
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

import { formatString, locale, SteamLocale, tryResolveLocale } from '../../utils/localization-manager';
import { backend } from '../../utils/ffi';
import { Utils } from '../../utils';
import { waitForInstallerComplete } from '../../utils/installer-progress';
import { PluginUpdateInfo } from '../../types';
import type { UpdateContextProviderState } from './model';

const FindPluginByName = async (pluginName: string) => {
	const allPlugins = await backend.plugins.getPlugins();
	return allPlugins.find((plugin) => plugin.data.name === pluginName);
};

type PluginUpdateResult = {
	pluginName: string;
	displayName: string;
	wasEnabled: boolean;
	success: boolean;
};

export const PluginUpdateKey = (updateObject: PluginUpdateInfo): string => updateObject?.id ?? updateObject?.pluginDirectory;

const CanUpdatePlugin = (updateObject: PluginUpdateInfo): boolean => Boolean(updateObject?.pluginInfo?.pluginJson?.name && updateObject?.pluginInfo?.commitId);

/** Stops the plugin if it is running and downloads its update. The caller decides when to turn it back on. */
const DownloadPluginUpdate = async (ctx: UpdateContextProviderState, updateObject: PluginUpdateInfo): Promise<PluginUpdateResult> => {
	const pluginName: string = updateObject?.pluginInfo?.pluginJson?.name ?? '';
	const key = PluginUpdateKey(updateObject);
	const { setPluginProgress } = ctx;

	setPluginProgress(key, { statusText: locale.strPreparing, progress: 0 });

	const wasEnabled = Boolean((await FindPluginByName(pluginName))?.enabled);

	if (wasEnabled) {
		await backend.plugins.stop(pluginName);
	}

	const result = await backend.plugins.update(updateObject.id, updateObject.pluginDirectory, updateObject?.pluginInfo?.commitId ?? '');
	const opId: number = result?.opId ?? 0;

	const success = await waitForInstallerComplete(opId, ({ progress, status }) => {
		setPluginProgress(key, { statusText: tryResolveLocale(status), progress });
	});

	return { pluginName, displayName: updateObject?.pluginInfo?.pluginJson?.common_name ?? pluginName, wasEnabled, success };
};

export const StartPluginUpdate = async (ctx: UpdateContextProviderState, updateObject: PluginUpdateInfo) => {
	if (!CanUpdatePlugin(updateObject)) return;

	const key = PluginUpdateKey(updateObject);
	const { setUpdatingPlugin, setPluginProgress, fetchAvailableUpdates } = ctx;
	if (ctx.updatingPlugins[key]) return;

	setUpdatingPlugin(key, true);

	const { pluginName, displayName, wasEnabled, success } = await DownloadPluginUpdate(ctx, updateObject);

	if (wasEnabled) {
		if (!success) {
			await Utils.ShowMessageBox(formatString(locale.updateFailed, displayName), SteamLocale('#Generic_Error'), { bAlertDialog: true });
		}
		setPluginProgress(key, { statusText: locale.strComplete, progress: 100 });
		sessionStorage.setItem('millennium-settings-tab', '/millennium/settings/updates');
		await backend.plugins.togglePlugin(JSON.stringify([{ plugin_name: pluginName, enabled: true }]));
		return;
	}

	if (success) {
		setPluginProgress(key, { statusText: locale.strComplete, progress: 100 });
		await fetchAvailableUpdates(true);
	} else {
		Utils.ShowMessageBox(formatString(locale.updateFailed, displayName), SteamLocale('#Generic_Error'), {
			bAlertDialog: true,
		});
	}

	setUpdatingPlugin(key, false);
	setPluginProgress(key, null);
};

/**
 * Updates every plugin one after another and turns the ones that were running back on in a single call,
 * so Steam reloads once instead of once per plugin.
 */
export const StartAllPluginUpdates = async (ctx: UpdateContextProviderState, pluginUpdates: PluginUpdateInfo[]) => {
	const { setUpdatingPlugin, setPluginProgress, fetchAvailableUpdates } = ctx;
	const pending = pluginUpdates.filter((update) => CanUpdatePlugin(update) && !ctx.updatingPlugins[PluginUpdateKey(update)]);
	if (!pending.length) return;

	/** mark all of them first, so none can be started on its own while it waits for its turn */
	for (const update of pending) {
		setUpdatingPlugin(PluginUpdateKey(update), true);
		setPluginProgress(PluginUpdateKey(update), { statusText: locale.strPreparing, progress: 0 });
	}

	const toEnable: string[] = [];
	const failed: string[] = [];

	for (const update of pending) {
		const { pluginName, displayName, wasEnabled, success } = await DownloadPluginUpdate(ctx, update);

		if (wasEnabled) toEnable.push(pluginName);
		if (!success) failed.push(displayName);
		setPluginProgress(PluginUpdateKey(update), { statusText: locale.strComplete, progress: 100 });
	}

	if (failed.length) {
		await Utils.ShowMessageBox(formatString(locale.updateFailed, failed.join(', ')), SteamLocale('#Generic_Error'), { bAlertDialog: true });
	}

	if (toEnable.length) {
		sessionStorage.setItem('millennium-settings-tab', '/millennium/settings/updates');
		await backend.plugins.togglePlugin(JSON.stringify(toEnable.map((pluginName) => ({ plugin_name: pluginName, enabled: true }))));
		return;
	}

	await fetchAvailableUpdates(true);

	for (const update of pending) {
		setUpdatingPlugin(PluginUpdateKey(update), false);
		setPluginProgress(PluginUpdateKey(update), null);
	}
};
